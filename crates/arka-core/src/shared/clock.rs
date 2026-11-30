use chrono::{DateTime, Utc};

/// Reloj inyectable: el dominio nunca lee la hora del sistema directamente.
pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

/// Reloj fijo para tests.
#[derive(Debug, Clone)]
pub struct FixedClock(pub DateTime<Utc>);

impl FixedClock {
    /// `FixedClock::at("2026-11-29T10:00:00Z")`
    pub fn at(iso: &str) -> Self {
        Self(
            DateTime::parse_from_rfc3339(iso)
                .expect("fecha RFC3339 válida")
                .with_timezone(&Utc),
        )
    }
}

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}
