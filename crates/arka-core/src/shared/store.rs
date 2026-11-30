use std::sync::Mutex;

use async_trait::async_trait;

use super::error::AppResult;

/// Puerto de persistencia de documentos (recientes, perfiles, ajustes…).
#[async_trait]
pub trait DocumentStore<T>: Send + Sync
where
    T: Clone + Send + Sync + 'static,
{
    async fn load(&self) -> AppResult<T>;
    async fn save(&self, value: &T) -> AppResult<()>;
}

/// Implementación en memoria para tests y valores por defecto.
pub struct InMemoryDocumentStore<T>(Mutex<T>);

impl<T> InMemoryDocumentStore<T> {
    pub fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }
}

#[async_trait]
impl<T> DocumentStore<T> for InMemoryDocumentStore<T>
where
    T: Clone + Send + Sync + 'static,
{
    async fn load(&self) -> AppResult<T> {
        Ok(self.0.lock().expect("mutex").clone())
    }
    async fn save(&self, value: &T) -> AppResult<()> {
        *self.0.lock().expect("mutex") = value.clone();
        Ok(())
    }
}
