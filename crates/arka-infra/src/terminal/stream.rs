//! Flujo de salida del PTY hacia la UI (F-18.2): decodificación UTF-8 incremental, agrupado de
//! trozos y control de flujo con acuses de la UI.

use std::io::Read;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Decodificador UTF-8 incremental.
#[derive(Debug, Default)]
pub struct Utf8Decoder {
    pending: Vec<u8>,
}

impl Utf8Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Decodifica `bytes` y guarda el sufijo de un carácter incompleto para la siguiente lectura.
    pub fn decode(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut out = String::with_capacity(self.pending.len());
        let mut rest = self.pending.as_slice();
        loop {
            match std::str::from_utf8(rest) {
                Ok(valid) => {
                    out.push_str(valid);
                    rest = &[];
                    break;
                }
                Err(e) => {
                    let (valid, after) = rest.split_at(e.valid_up_to());
                    out.push_str(std::str::from_utf8(valid).unwrap_or_default());
                    match e.error_len() {
                        // Secuencia inválida: se sustituye y se sigue con el resto.
                        Some(len) => {
                            out.push(char::REPLACEMENT_CHARACTER);
                            rest = &after[len..];
                        }
                        // Carácter incompleto al final: espera a la siguiente lectura.
                        None => {
                            rest = after;
                            break;
                        }
                    }
                }
            }
        }
        self.pending = rest.to_vec();
        out
    }

    /// Fin del flujo: un carácter que quedó a medias se emite como U+FFFD.
    pub fn finish(&mut self) -> String {
        let rest = std::mem::take(&mut self.pending);
        String::from_utf8_lossy(&rest).into_owned()
    }
}

/// Agrupa la salida del PTY.
#[derive(Debug)]
pub struct OutputBatcher {
    buffer: String,
    since: Option<Instant>,
    max_bytes: usize,
    max_delay: Duration,
}

impl OutputBatcher {
    pub fn new(max_bytes: usize, max_delay: Duration) -> Self {
        Self {
            buffer: String::new(),
            since: None,
            max_bytes,
            max_delay,
        }
    }

    pub fn push(&mut self, text: &str, now: Instant) {
        if text.is_empty() {
            return;
        }
        self.since.get_or_insert(now);
        self.buffer.push_str(text);
    }

    /// El lote debe enviarse: alcanzó el tamaño máximo o lleva `max_delay` esperando.
    pub fn is_ready(&self, now: Instant) -> bool {
        self.buffer.len() >= self.max_bytes || self.deadline().is_some_and(|d| now >= d)
    }

    /// Momento en que el lote pendiente debe enviarse aunque no llegue más salida.
    pub fn deadline(&self) -> Option<Instant> {
        self.since.map(|since| since + self.max_delay)
    }

    pub fn take(&mut self) -> Option<String> {
        self.since = None;
        if self.buffer.is_empty() {
            return None;
        }
        Some(std::mem::take(&mut self.buffer))
    }
}

/// Control de flujo entre el PTY y xterm.
#[derive(Debug)]
pub struct FlowControl {
    state: Mutex<FlowState>,
    changed: Condvar,
    high_water: usize,
    stall: Duration,
}

#[derive(Debug, Default)]
struct FlowState {
    in_flight: usize,
    closed: bool,
}

impl FlowControl {
    pub fn new(high_water: usize, stall: Duration) -> Self {
        Self {
            state: Mutex::new(FlowState::default()),
            changed: Condvar::new(),
            high_water,
            stall,
        }
    }

    /// Se enviaron `bytes` a la UI y aún no los ha pintado.
    pub fn sent(&self, bytes: usize) {
        if let Ok(mut state) = self.state.lock() {
            state.in_flight = state.in_flight.saturating_add(bytes);
        }
    }

    /// xterm terminó de procesar `bytes` (callback de `term.write`).
    pub fn ack(&self, bytes: usize) {
        if let Ok(mut state) = self.state.lock() {
            state.in_flight = state.in_flight.saturating_sub(bytes);
        }
        self.changed.notify_all();
    }

    /// La sesión se cierra: libera a quien espere y no deja enviar más.
    pub fn close(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.closed = true;
        }
        self.changed.notify_all();
    }

    pub fn is_closed(&self) -> bool {
        self.state.lock().map(|s| s.closed).unwrap_or(true)
    }

    /// Espera a que xterm vaya por debajo del umbral. Devuelve `false` si la sesión se cerró.
    ///
    /// Si la UI deja de acusar durante `stall` (pestaña destruida, acuse perdido) se da el
    /// contador por bueno y se sigue: mejor que dejar la terminal congelada para siempre.
    pub fn wait_for_room(&self) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        let started = Instant::now();
        while !state.closed && state.in_flight >= self.high_water {
            let left = self.stall.saturating_sub(started.elapsed());
            if left.is_zero() {
                state.in_flight = 0;
                break;
            }
            state = match self.changed.wait_timeout(state, left) {
                Ok((state, _)) => state,
                Err(_) => return false,
            };
        }
        !state.closed
    }
}

/// Parámetros del bombeo de salida.
#[derive(Debug, Clone, Copy)]
pub struct PumpConfig {
    pub read_size: usize,
    pub batch_bytes: usize,
    pub batch_delay: Duration,
}

/// Hilos que bombean la salida del PTY hacia la UI.
#[derive(Debug)]
pub struct OutputPump {
    reader: JoinHandle<()>,
    forwarder: JoinHandle<()>,
}

impl OutputPump {
    pub fn is_finished(&self) -> bool {
        self.reader.is_finished() && self.forwarder.is_finished()
    }
}

/// Trozos decodificados que caben entre el lector y el reenviador. Si se llena, el lector deja de
/// leer y el kernel frena al programa (contrapresión hasta el proceso).
const PUMP_QUEUE: usize = 64;

/// Cada cuánto mira el reenviador si la sesión se cerró mientras no llega salida.
const CLOSE_POLL: Duration = Duration::from_millis(100);

/// Lo que el bombeo entrega a la UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputEvent {
    /// Un lote de texto ya decodificado.
    Data(String),
    /// Fin del flujo: EOF del PTY o sesión cerrada. Es siempre el último evento.
    End,
}

/// Tiempo máximo que se sigue leyendo un PTY que ya no interesa a nadie.
const DISCARD_LIMIT: Duration = Duration::from_secs(2);

/// Lee y descarta hasta EOF. En macOS un proceso no termina mientras quede salida suya sin leer. El
/// límite evita seguir leyendo para siempre a un programa que sobrevive al cierre y no calla.
pub(super) fn discard_output(mut reader: Box<dyn Read + Send>) {
    let limit = Instant::now() + DISCARD_LIMIT;
    let mut buf = [0u8; 8192];
    while Instant::now() < limit {
        match reader.read(&mut buf) {
            Ok(0) => return,
            Err(e) if e.kind() != std::io::ErrorKind::Interrupted => return,
            _ => {}
        }
    }
}

/// Lanza el bombeo de salida: un hilo lee y decodifica el PTY y otro agrupa y entrega lotes a
/// `sink` respetando el control de flujo. `sink` devuelve `false` si la UI ya no escucha.
///
/// El reenviador termina al llegar EOF, al cerrarse `flow` o cuando `sink` falla; el lector, en
/// cuanto el PTY da EOF (todos los procesos que lo tenían abierto han muerto). Si el reenviador ya
/// no está, descarta lo que quede ([`discard_output`]).
pub fn spawn_output_pump(
    mut reader: Box<dyn Read + Send>,
    flow: Arc<FlowControl>,
    config: PumpConfig,
    mut sink: impl FnMut(OutputEvent) -> bool + Send + 'static,
) -> OutputPump {
    let (tx, rx) = mpsc::sync_channel::<String>(PUMP_QUEUE);

    let reader = thread::spawn(move || {
        let mut decoder = Utf8Decoder::new();
        let mut buf = vec![0u8; config.read_size.max(1)];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let text = decoder.decode(&buf[..n]);
                    if !text.is_empty() && tx.send(text).is_err() {
                        discard_output(reader);
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let tail = decoder.finish();
        if !tail.is_empty() {
            let _ = tx.send(tail);
        }
    });

    let forwarder = thread::spawn(move || {
        let mut batcher = OutputBatcher::new(config.batch_bytes, config.batch_delay);
        loop {
            let wait = batcher
                .deadline()
                .map_or(CLOSE_POLL, |d| d.saturating_duration_since(Instant::now()))
                .min(CLOSE_POLL);
            let eof = match rx.recv_timeout(wait) {
                Ok(text) => {
                    batcher.push(&text, Instant::now());
                    false
                }
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => true,
            };
            if flow.is_closed() {
                break;
            }
            if (eof || batcher.is_ready(Instant::now()))
                && let Some(chunk) = batcher.take()
            {
                if !flow.wait_for_room() {
                    break;
                }
                flow.sent(chunk.len());
                if !sink(OutputEvent::Data(chunk)) {
                    return;
                }
            }
            if eof {
                break;
            }
        }
        sink(OutputEvent::End);
    });

    OutputPump { reader, forwarder }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_18_2_un_caracter_partido_entre_lecturas_se_reconstruye() {
        let mut decoder = Utf8Decoder::new();
        let text = "añ€😀";
        let bytes = text.as_bytes();
        // Corta en mitad de «ñ» (2 bytes), «€» (3 bytes) y «😀» (4 bytes).
        let mut out = String::new();
        out.push_str(&decoder.decode(&bytes[..2]));
        out.push_str(&decoder.decode(&bytes[2..5]));
        out.push_str(&decoder.decode(&bytes[5..8]));
        out.push_str(&decoder.decode(&bytes[8..]));
        out.push_str(&decoder.finish());
        assert_eq!(out, text);
        assert!(!out.contains('\u{FFFD}'));
    }

    #[test]
    fn f_18_2_cada_byte_por_separado_tambien_se_reconstruye() {
        let mut decoder = Utf8Decoder::new();
        let text = "ñandú → 漢字 🦀";
        let out: String = text
            .as_bytes()
            .iter()
            .map(|b| decoder.decode(std::slice::from_ref(b)))
            .collect();
        assert_eq!(out, text);
        assert_eq!(decoder.finish(), "");
    }

    #[test]
    fn f_18_2_los_bytes_invalidos_se_sustituyen_sin_bloquear_el_resto() {
        let mut decoder = Utf8Decoder::new();
        assert_eq!(decoder.decode(b"a\xFFb"), "a\u{FFFD}b");
        // Un prefijo incompleto al final del flujo se emite como sustituto al terminar.
        assert_eq!(decoder.decode(&"€".as_bytes()[..2]), "");
        assert_eq!(decoder.finish(), "\u{FFFD}");
    }

    #[test]
    fn f_18_2_la_salida_se_agrupa_por_tiempo() {
        let start = Instant::now();
        let mut batcher = OutputBatcher::new(64 * 1024, Duration::from_millis(16));
        assert!(batcher.deadline().is_none());
        batcher.push("ab", start);
        batcher.push("cd", start + Duration::from_millis(5));
        assert!(!batcher.is_ready(start + Duration::from_millis(10)));
        assert_eq!(batcher.deadline(), Some(start + Duration::from_millis(16)));
        assert!(batcher.is_ready(start + Duration::from_millis(16)));
        assert_eq!(batcher.take().as_deref(), Some("abcd"));
        assert_eq!(batcher.take(), None);
        assert!(batcher.deadline().is_none());
    }

    #[test]
    fn f_18_2_la_salida_se_agrupa_por_tamano() {
        let now = Instant::now();
        let mut batcher = OutputBatcher::new(8, Duration::from_secs(60));
        batcher.push("1234", now);
        assert!(!batcher.is_ready(now));
        batcher.push("5678", now);
        assert!(batcher.is_ready(now), "8 bytes alcanzan el tope del lote");
        assert_eq!(batcher.take().as_deref(), Some("12345678"));
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(5), "{what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn f_18_2_el_acuse_de_xterm_libera_al_emisor_bloqueado() {
        let flow = Arc::new(FlowControl::new(10, Duration::from_secs(30)));
        flow.sent(10);
        let waiter = {
            let flow = Arc::clone(&flow);
            thread::spawn(move || flow.wait_for_room())
        };
        thread::sleep(Duration::from_millis(50));
        assert!(!waiter.is_finished(), "con 10 bytes sin acuse debe esperar");
        flow.ack(4);
        wait_until("el acuse libera la espera", || waiter.is_finished());
        assert!(waiter.join().unwrap());
    }

    #[test]
    fn f_18_2_cerrar_desbloquea_la_espera_del_control_de_flujo() {
        let flow = Arc::new(FlowControl::new(1, Duration::from_secs(30)));
        flow.sent(5);
        let waiter = {
            let flow = Arc::clone(&flow);
            thread::spawn(move || flow.wait_for_room())
        };
        flow.close();
        wait_until("cerrar libera la espera", || waiter.is_finished());
        assert!(!waiter.join().unwrap(), "cerrada no hay hueco");
        assert!(flow.is_closed());
    }

    #[test]
    fn f_18_2_si_la_ui_deja_de_acusar_el_flujo_no_se_congela_para_siempre() {
        let flow = FlowControl::new(1, Duration::from_millis(30));
        flow.sent(5);
        assert!(flow.wait_for_room(), "tras el plazo se reanuda");
        // Los acuses tardíos no dejan el contador por debajo de cero.
        flow.ack(100);
        assert!(flow.wait_for_room());
    }

    /// Lector que entrega un byte por llamada: fuerza caracteres partidos entre lecturas.
    struct ByteByByte(std::io::Cursor<Vec<u8>>);

    impl Read for ByteByByte {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let len = buf.len().min(1);
            self.0.read(&mut buf[..len])
        }
    }

    #[test]
    fn f_18_2_el_bombeo_decodifica_agrupa_y_termina_al_llegar_eof() {
        let text = "ñandú 漢字 🦀 ".repeat(50);
        let reader = Box::new(ByteByByte(std::io::Cursor::new(text.clone().into_bytes())));
        let flow = Arc::new(FlowControl::new(usize::MAX, Duration::from_secs(30)));
        let chunks = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = {
            let chunks = Arc::clone(&chunks);
            move |event: OutputEvent| {
                if let OutputEvent::Data(chunk) = event {
                    chunks.lock().unwrap().push(chunk);
                }
                true
            }
        };
        let pump = spawn_output_pump(
            reader,
            Arc::clone(&flow),
            PumpConfig {
                read_size: 8192,
                batch_bytes: 256,
                batch_delay: Duration::from_millis(16),
            },
            sink,
        );
        wait_until("el bombeo termina con EOF", || pump.is_finished());
        let chunks = chunks.lock().unwrap();
        assert_eq!(chunks.concat(), text);
        assert!(
            chunks.len() < text.len() / 64,
            "{} lotes para {} bytes: debe agrupar",
            chunks.len(),
            text.len()
        );
    }

    #[test]
    fn f_18_2_el_bombeo_para_si_la_ui_ya_no_escucha() {
        let reader = Box::new(std::io::repeat(b'x'));
        let flow = Arc::new(FlowControl::new(usize::MAX, Duration::from_secs(30)));
        let pump = spawn_output_pump(
            reader,
            flow,
            PumpConfig {
                read_size: 1024,
                batch_bytes: 1024,
                batch_delay: Duration::from_millis(1),
            },
            |_| false,
        );
        wait_until("los dos hilos terminan", || pump.is_finished());
    }

    /// Lector que entrega `left` trozos y después EOF, y cuenta los que faltan por leer.
    struct Chunks(Arc<std::sync::atomic::AtomicUsize>);

    impl Read for Chunks {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            use std::sync::atomic::Ordering;
            let left = self.0.load(Ordering::SeqCst);
            if left == 0 {
                return Ok(0);
            }
            self.0.store(left - 1, Ordering::SeqCst);
            buf[0] = b'x';
            Ok(1)
        }
    }

    #[test]
    fn f_18_2_al_cerrar_se_descarta_la_salida_pendiente_hasta_el_final() {
        let left = Arc::new(std::sync::atomic::AtomicUsize::new(10_000));
        let flow = Arc::new(FlowControl::new(1024, Duration::from_secs(60)));
        flow.close();
        let pump = spawn_output_pump(
            Box::new(Chunks(Arc::clone(&left))),
            flow,
            PumpConfig {
                read_size: 16,
                batch_bytes: 16,
                batch_delay: Duration::from_millis(1),
            },
            |_| true,
        );
        wait_until("los dos hilos terminan", || pump.is_finished());
        assert_eq!(
            left.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "la salida sin leer retiene en macOS al proceso que termina"
        );
    }
}
