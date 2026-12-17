//! Bus CQRS en memoria (ADR-0003). Un handler por mensaje; despacho tipado o por JSON (IPC).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use arka_contract::{Message, MessageKind};
use async_trait::async_trait;
use serde_json::Value;

use super::error::{AppResult, DomainError};

/// Canal de progreso/streaming (texto de la IA, líneas de progreso de git…).
pub type Progress = Arc<dyn Fn(String) + Send + Sync>;

/// Contexto de ejecución de un mensaje: streaming opcional y cancelación cooperativa.
#[derive(Clone, Default)]
pub struct Ctx {
    pub sink: Option<Progress>,
    pub cancelled: Arc<AtomicBool>,
    /// Razonamiento del modelo (nunca forma parte del texto): solo para mostrar que sigue trabajando.
    pub thinking: Option<Progress>,
}

impl Ctx {
    pub fn with_sink(sink: Progress) -> Self {
        Self {
            sink: Some(sink),
            cancelled: Arc::default(),
            thinking: None,
        }
    }
    /// Añade el canal de razonamiento.
    pub fn with_thinking(mut self, thinking: Progress) -> Self {
        self.thinking = Some(thinking);
        self
    }
    /// Fragmento de razonamiento del modelo (no visible como respuesta).
    pub fn emit_thinking(&self, chunk: impl Into<String>) {
        if let Some(s) = &self.thinking {
            s(chunk.into());
        }
    }
    pub fn emit(&self, chunk: impl Into<String>) {
        if let Some(s) = &self.sink {
            s(chunk.into());
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
    /// #224: mismo flag de cancelación pero sin streaming (p. ej. llamadas internas al modelo
    /// cuyo texto no debe mezclarse con el progreso que emite el handler).
    pub fn silent(&self) -> Self {
        Self {
            sink: None,
            cancelled: self.cancelled.clone(),
            thinking: None,
        }
    }
}

/// Handler de un caso de uso (constitución V-S: un handler = un caso de uso).
#[async_trait]
pub trait Handler<M: Message>: Send + Sync {
    async fn handle(&self, msg: M, ctx: &Ctx) -> AppResult<M::Output>;
}

#[async_trait]
trait ErasedHandler: Send + Sync {
    async fn handle_json(&self, payload: Value, ctx: &Ctx) -> AppResult<Value>;
}

struct Typed<M, H> {
    handler: H,
    _m: std::marker::PhantomData<fn() -> M>,
}

#[async_trait]
impl<M, H> ErasedHandler for Typed<M, H>
where
    M: Message,
    H: Handler<M>,
{
    async fn handle_json(&self, payload: Value, ctx: &Ctx) -> AppResult<Value> {
        // Los mensajes unitarios (`struct X;`) llegan como null u objeto vacío.
        let payload = if payload.is_null() {
            Value::Object(Default::default())
        } else {
            payload
        };
        // #338: se deserializa por referencia (sin clonar el payload) y, si el reintento con
        // `null` para mensajes unitarios también falla, se informa del error original.
        let msg: M = M::deserialize(&payload)
            .or_else(|first| M::deserialize(&Value::Null).map_err(|_| first))
            .map_err(|e| {
                DomainError::new(
                    "ipc.invalid-payload",
                    format!("Datos no válidos para {}: {e}", M::TYPE),
                )
            })?;
        let out = self.handler.handle(msg, ctx).await?;
        serde_json::to_value(out).map_err(|e| DomainError::new("ipc.serialize", e.to_string()))
    }
}

/// Observa cada despacho (auditoría F-15). El núcleo no lee el reloj del sistema: quien necesite
/// tiempos los mide en el adaptador (IPC de `src-tauri`) alrededor de `dispatch_json`.
pub type Middleware = Arc<dyn Fn(&str, &AppResult<Value>) + Send + Sync>;

#[derive(Default)]
pub struct Bus {
    handlers: HashMap<&'static str, (MessageKind, Arc<dyn ErasedHandler>)>,
    middlewares: Vec<Middleware>,
}

impl Bus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_middleware(mut self, m: Middleware) -> Self {
        self.middlewares.push(m);
        self
    }

    /// Registra el handler de `M`. Registrar dos veces el mismo mensaje es un error de programación.
    pub fn register<M, H>(mut self, handler: H) -> Self
    where
        M: Message,
        H: Handler<M> + 'static,
    {
        let erased: Arc<dyn ErasedHandler> = Arc::new(Typed::<M, H> {
            handler,
            _m: std::marker::PhantomData,
        });
        assert!(
            self.handlers.insert(M::TYPE, (M::KIND, erased)).is_none(),
            "handler duplicado para {}",
            M::TYPE
        );
        self
    }

    pub fn knows(&self, message_type: &str) -> bool {
        self.handlers.contains_key(message_type)
    }

    pub fn registered(&self) -> Vec<&'static str> {
        let mut v: Vec<_> = self.handlers.keys().copied().collect();
        v.sort_unstable();
        v
    }

    /// Despacho desde el IPC: valida tipo y clase y trabaja con JSON.
    pub async fn dispatch_json(
        &self,
        kind: MessageKind,
        message_type: &str,
        payload: Value,
        ctx: &Ctx,
    ) -> AppResult<Value> {
        let result = match self.handlers.get(message_type) {
            None => Err(DomainError::new(
                "bus.no-handler",
                format!("No hay handler para \"{message_type}\""),
            )),
            Some((k, _)) if *k != kind => Err(DomainError::new(
                "bus.wrong-kind",
                format!("\"{message_type}\" no es un {kind:?}"),
            )),
            Some((_, h)) => h.handle_json(payload, ctx).await,
        };
        for m in &self.middlewares {
            m(message_type, &result);
        }
        result
    }

    /// Despacho tipado (tests y uso interno).
    pub async fn dispatch<M: Message>(&self, msg: M, ctx: &Ctx) -> AppResult<M::Output> {
        let payload = serde_json::to_value(msg)
            .map_err(|e| DomainError::new("ipc.serialize", e.to_string()))?;
        let out = self.dispatch_json(M::KIND, M::TYPE, payload, ctx).await?;
        serde_json::from_value(out).map_err(|e| DomainError::new("ipc.deserialize", e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{GetSettings, ValidateBranchName, ValidationDto};
    use futures::executor::block_on;
    use std::sync::Mutex;

    struct Echo;
    #[async_trait]
    impl Handler<ValidateBranchName> for Echo {
        async fn handle(&self, m: ValidateBranchName, ctx: &Ctx) -> AppResult<ValidationDto> {
            ctx.emit(m.name.clone());
            if m.name == "boom" {
                return Err(DomainError::new("x.boom", "boom"));
            }
            Ok(ValidationDto {
                valid: true,
                error: Some(m.name),
                warnings: vec![],
            })
        }
    }

    #[test]
    fn el_razonamiento_va_por_su_canal_y_nunca_al_texto() {
        let text = Arc::new(Mutex::new(Vec::<String>::new()));
        let thinking = Arc::new(Mutex::new(Vec::<String>::new()));
        let (t, th) = (text.clone(), thinking.clone());
        let ctx = Ctx::with_sink(Arc::new(move |c| t.lock().unwrap().push(c)))
            .with_thinking(Arc::new(move |c| th.lock().unwrap().push(c)));
        ctx.emit("hola");
        ctx.emit_thinking("pienso");
        assert_eq!(*text.lock().unwrap(), vec!["hola"]);
        assert_eq!(*thinking.lock().unwrap(), vec!["pienso"]);
        // Sin canal de razonamiento no pasa nada; `silent` tampoco lo conserva.
        Ctx::default().emit_thinking("nada");
        ctx.silent().emit_thinking("nada");
        assert_eq!(thinking.lock().unwrap().len(), 1);
    }

    #[test]
    fn despacha_al_handler_registrado_con_tipos() {
        let bus = Bus::new().register::<ValidateBranchName, _>(Echo);
        let out = block_on(bus.dispatch(
            ValidateBranchName {
                name: "main".into(),
            },
            &Ctx::default(),
        ))
        .unwrap();
        assert_eq!(out.error.as_deref(), Some("main"));
    }

    #[test]
    fn falla_sin_handler_y_con_clase_equivocada() {
        let bus = Bus::new().register::<ValidateBranchName, _>(Echo);
        let e = block_on(bus.dispatch(GetSettings, &Ctx::default())).unwrap_err();
        assert_eq!(e.code, "bus.no-handler");
        let e = block_on(bus.dispatch_json(
            MessageKind::Command,
            "vc.validateBranchName",
            serde_json::json!({"name":"x"}),
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "bus.wrong-kind");
    }

    #[test]
    fn rechaza_payload_invalido() {
        let bus = Bus::new().register::<ValidateBranchName, _>(Echo);
        let e = block_on(bus.dispatch_json(
            MessageKind::Query,
            "vc.validateBranchName",
            serde_json::json!({"nope":1}),
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "ipc.invalid-payload");
        // #338: se conserva el error real del payload, no el del intento con `null`.
        assert!(e.message.contains("name"), "{}", e.message);
        assert!(!e.message.contains("null"), "{}", e.message);
    }

    #[test]
    fn emite_streaming_y_notifica_middlewares() {
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let chunks = Arc::new(Mutex::new(Vec::<String>::new()));
        let s = seen.clone();
        let bus = Bus::new()
            .with_middleware(Arc::new(move |t, r| {
                s.lock().unwrap().push(format!("{t}:{}", r.is_ok()))
            }))
            .register::<ValidateBranchName, _>(Echo);
        let c = chunks.clone();
        let ctx = Ctx::with_sink(Arc::new(move |x| c.lock().unwrap().push(x)));
        let _ = block_on(bus.dispatch(
            ValidateBranchName {
                name: "boom".into(),
            },
            &ctx,
        ));
        assert_eq!(*chunks.lock().unwrap(), vec!["boom"]);
        assert_eq!(*seen.lock().unwrap(), vec!["vc.validateBranchName:false"]);
    }

    #[test]
    fn i_224_un_contexto_silencioso_no_emite_pero_comparte_la_cancelacion() {
        let chunks = Arc::new(Mutex::new(Vec::<String>::new()));
        let c = chunks.clone();
        let ctx = Ctx::with_sink(Arc::new(move |x| c.lock().unwrap().push(x)));
        let silent = ctx.silent();
        silent.emit("oculto");
        ctx.emit("visible");
        assert_eq!(*chunks.lock().unwrap(), vec!["visible"]);
        ctx.cancel();
        assert!(silent.is_cancelled());
    }

    #[test]
    #[should_panic(expected = "handler duplicado")]
    fn impide_handlers_duplicados() {
        let _ = Bus::new()
            .register::<ValidateBranchName, _>(Echo)
            .register::<ValidateBranchName, _>(Echo);
    }

    #[test]
    fn knows_indica_si_un_tipo_esta_registrado() {
        let bus = Bus::new().register::<ValidateBranchName, _>(Echo);
        assert!(bus.knows("vc.validateBranchName"));
        assert!(!bus.knows("settings.get"));
        assert_eq!(bus.registered(), vec!["vc.validateBranchName"]);
    }

    #[test]
    fn cancelacion_cooperativa() {
        let ctx = Ctx::default();
        assert!(!ctx.is_cancelled());
        ctx.clone().cancel();
        assert!(ctx.is_cancelled());
    }
}
