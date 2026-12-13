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
    /// La mutación puede tomar prestado del llamador (`'f`): se ejecuta antes de volver.
    async fn update<'f>(
        &self,
        f: Box<dyn for<'a> FnOnce(&'a mut T) -> AppResult<()> + Send + 'f>,
    ) -> AppResult<T> {
        let mut value = self.load().await?;
        f(&mut value)?;
        self.save(&value).await?;
        Ok(value)
    }
}

/// Azúcar sobre [`DocumentStore::update`] que devuelve un valor calculado dentro del lock, para
/// que todos los commands de documentos muten de forma atómica (#321).
#[async_trait]
pub trait DocumentStoreExt<T>: DocumentStore<T>
where
    T: Clone + Send + Sync + 'static,
{
    async fn modify<R, F>(&self, f: F) -> AppResult<R>
    where
        R: Send,
        F: FnOnce(&mut T) -> AppResult<R> + Send,
    {
        let mut out = None;
        self.update(Box::new(|doc: &mut T| {
            out = Some(f(doc)?);
            Ok(())
        }))
        .await?;
        out.ok_or_else(|| {
            DomainError::new(
                "store.update-skipped",
                "El almacén no aplicó la modificación",
            )
        })
    }
}

impl<T, S> DocumentStoreExt<T> for S
where
    T: Clone + Send + Sync + 'static,
    S: DocumentStore<T> + ?Sized,
{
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
    async fn update<'f>(
        &self,
        f: Box<dyn for<'a> FnOnce(&'a mut T) -> AppResult<()> + Send + 'f>,
    ) -> AppResult<T> {
        let mut value = self.0.lock().map_err(|_| poisoned())?;
        f(&mut value)?;
        Ok(value.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;

    #[test]
    fn modify_devuelve_el_valor_calculado_bajo_el_lock() {
        let store: &dyn DocumentStore<Vec<i32>> = &InMemoryDocumentStore::new(vec![1]);
        let len = block_on(store.modify(|v| {
            v.push(5);
            Ok(v.len())
        }))
        .unwrap();
        assert_eq!(len, 2);
        assert_eq!(block_on(store.load()).unwrap(), vec![1, 5]);
    }

    #[test]
    fn modify_que_falla_propaga_el_error() {
        let store = InMemoryDocumentStore::new(vec![1]);
        let err =
            block_on(store.modify(|_: &mut Vec<i32>| -> AppResult<()> {
                Err(DomainError::new("x.y", "falla"))
            }))
            .unwrap_err();
        assert_eq!(err.code, "x.y");
        assert_eq!(block_on(store.load()).unwrap(), vec![1]);
    }
}
