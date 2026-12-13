use std::sync::Mutex;

use async_trait::async_trait;

use super::error::{AppResult, DomainError};

/// Puerto de persistencia de documentos (recientes, perfiles, ajustes…).
#[async_trait]
pub trait DocumentStore<T>: Send + Sync
where
    T: Clone + Send + Sync + 'static,
{
    async fn load(&self) -> AppResult<T>;
    async fn save(&self, value: &T) -> AppResult<()>;

    /// Lee, muta y guarda como una sola operación para no perder escrituras concurrentes.
    async fn update(
        &self,
        f: Box<dyn for<'a> FnOnce(&'a mut T) -> AppResult<()> + Send>,
    ) -> AppResult<T> {
        let mut value = self.load().await?;
        f(&mut value)?;
        self.save(&value).await?;
        Ok(value)
    }
}

fn poisoned() -> DomainError {
    DomainError::new(
        "store.poisoned",
        "El almacén en memoria quedó inconsistente tras un fallo previo",
    )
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
        Ok(self.0.lock().map_err(|_| poisoned())?.clone())
    }
    async fn save(&self, value: &T) -> AppResult<()> {
        *self.0.lock().map_err(|_| poisoned())? = value.clone();
        Ok(())
    }
    async fn update(
        &self,
        f: Box<dyn for<'a> FnOnce(&'a mut T) -> AppResult<()> + Send>,
    ) -> AppResult<T> {
        let mut value = self.0.lock().map_err(|_| poisoned())?;
        f(&mut value)?;
        Ok(value.clone())
    }
}
