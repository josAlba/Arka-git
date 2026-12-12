use std::sync::Mutex;

use async_trait::async_trait;

use super::error::{AppResult, DomainError};

/// Mutación de un documento dentro de [`DocumentStore::update`].
pub type Mutation<'a, T> = Box<dyn FnOnce(&mut T) -> AppResult<()> + Send + 'a>;

/// Puerto de persistencia de documentos (recientes, perfiles, ajustes…).
///
/// Los commands que modifican un documento usan [`DocumentStore::update`] (o
/// [`DocumentStoreExt::modify`]): `load → mutar → save` bajo un mismo lock, para que dos
/// comandos concurrentes no se pisen (#321).
#[async_trait]
pub trait DocumentStore<T>: Send + Sync
where
    T: Clone + Send + Sync + 'static,
{
    async fn load(&self) -> AppResult<T>;
    async fn save(&self, value: &T) -> AppResult<()>;
    /// Lee, aplica `f` y guarda de forma atómica respecto a otros `update`/`save` del mismo
    /// documento. Si `f` falla no se guarda nada.
    async fn update<'a>(&'a self, f: Mutation<'a, T>) -> AppResult<()>;
}

/// Azúcar sobre [`DocumentStore::update`] que permite devolver un valor calculado dentro del lock.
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
    async fn update<'a>(&'a self, f: Mutation<'a, T>) -> AppResult<()> {
        let mut guard = self.0.lock().map_err(|_| poisoned())?;
        let mut next = guard.clone();
        f(&mut next)?;
        *guard = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;

    #[test]
    fn update_aplica_la_mutacion_y_la_guarda() {
        let store = InMemoryDocumentStore::new(vec![1]);
        block_on(store.update(Box::new(|v: &mut Vec<i32>| {
            v.push(2);
            Ok(())
        })))
        .unwrap();
        assert_eq!(block_on(store.load()).unwrap(), vec![1, 2]);
    }

    #[test]
    fn update_que_falla_no_guarda_nada() {
        let store = InMemoryDocumentStore::new(vec![1]);
        let err = block_on(store.update(Box::new(|v: &mut Vec<i32>| {
            v.push(2);
            Err(DomainError::new("x.y", "falla"))
        })))
        .unwrap_err();
        assert_eq!(err.code, "x.y");
        assert_eq!(block_on(store.load()).unwrap(), vec![1]);
    }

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
}
