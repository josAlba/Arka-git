//! Utilidades de test compartidas (solo `cfg(test)`).

use arka_contract::Message;
use futures::executor::block_on;

use super::{AppResult, Ctx, Handler};

/// Ejecuta un handler de forma síncrona con un contexto vacío.
pub fn run<M: Message, H: Handler<M>>(h: &H, msg: M) -> AppResult<M::Output> {
    block_on(h.handle(msg, &Ctx::default()))
}

/// Ejecuta un handler con un contexto concreto (streaming, cancelación…).
pub fn run_with<M: Message, H: Handler<M>>(h: &H, msg: M, ctx: &Ctx) -> AppResult<M::Output> {
    block_on(h.handle(msg, ctx))
}

/// Contexto que acumula lo emitido en `chunks`.
pub fn capturing_ctx() -> (Ctx, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let chunks = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let c = chunks.clone();
    (
        Ctx::with_sink(std::sync::Arc::new(move |x| c.lock().unwrap().push(x))),
        chunks,
    )
}
