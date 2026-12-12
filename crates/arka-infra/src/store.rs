//! Persistencia y utilidades del sistema: documentos JSON, llavero, reloj e identificadores.

use std::collections::HashMap;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};

use arka_core::assistant::application::ports::{ChatIdGenerator, SecretStore};
use arka_core::identity::application::ports::IdGenerator;
use arka_core::shared::{AppResult, Clock, DocumentStore, DomainError, Mutation};
use arka_core::workspace::application::ports::GroupIdGenerator;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::io::AsyncWriteExt;

// ───────────────────────────── Documentos JSON ─────────────────────────────

/// Locks por ruta compartidos por todas las instancias del proceso: dos stores sobre el mismo
/// fichero se serializan igual que uno solo (#321).
fn lock_for(file: &Path) -> Arc<tokio::sync::Mutex<()>> {
    type Locks = StdMutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>;
    static LOCKS: OnceLock<Locks> = OnceLock::new();
    let mut locks = LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    locks.entry(file.to_path_buf()).or_default().clone()
}

/// Documento JSON con escritura atómica (temporal único + `sync_all` + rename).
///
/// - Si el fichero no existe, `load` devuelve el valor por defecto.
/// - Si está corrupto, `load` falla con `store.corrupt` y lo aparta a `<fichero>.corrupt-<ts>`
///   para no perder los datos; la siguiente lectura parte de los valores por defecto.
/// - Cualquier otro error de E/S falla con `store.read-failed` (nunca se sustituye por defaults).
/// - `load`, `save` y `update` se serializan por ruta: sin temporales compartidos ni lost updates.
pub struct JsonDocumentStore<T> {
    file: PathBuf,
    defaults: T,
    lock: Arc<tokio::sync::Mutex<()>>,
    _t: PhantomData<fn() -> T>,
}

impl<T> JsonDocumentStore<T> {
    pub fn new(file: impl Into<PathBuf>, defaults: T) -> Self {
        let file = file.into();
        Self {
            lock: lock_for(&file),
            file,
            defaults,
            _t: PhantomData,
        }
    }

    pub fn path(&self) -> &Path {
        &self.file
    }
}

impl<T> JsonDocumentStore<T>
where
    T: Serialize + DeserializeOwned + Clone,
{
    /// Lectura; el llamante debe tener el lock.
    async fn read_locked(&self) -> AppResult<T> {
        let bytes = match tokio::fs::read(&self.file).await {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(self.defaults.clone());
            }
            Err(e) => {
                return Err(DomainError::new(
                    "store.read-failed",
                    format!("No se pudo leer {}: {e}", self.file.display()),
                ));
            }
        };
        match serde_json::from_slice(&bytes) {
            Ok(value) => Ok(value),
            Err(parse) => Err(self.quarantine(&parse).await),
        }
    }

    /// Aparta un documento corrupto a `<fichero>.corrupt-<ts>` y devuelve el error a mostrar.
    async fn quarantine(&self, parse: &serde_json::Error) -> DomainError {
        let mut backup = self.file.clone().into_os_string();
        backup.push(format!(
            ".corrupt-{}",
            Utc::now().format("%Y%m%dT%H%M%S%.3fZ")
        ));
        let backup = PathBuf::from(backup);
        let message = match tokio::fs::rename(&self.file, &backup).await {
            Ok(()) => format!(
                "{} está dañado ({parse}). Se ha guardado una copia en {} y se usarán los valores por defecto.",
                self.file.display(),
                backup.display()
            ),
            Err(e) => format!(
                "{} está dañado ({parse}) y no se pudo apartar ({e}).",
                self.file.display()
            ),
        };
        DomainError::new("store.corrupt", message)
    }

    /// Escritura atómica con temporal único; el llamante debe tener el lock.
    async fn write_locked(&self, value: &T) -> AppResult<()> {
        let fail = |e: &dyn std::fmt::Display| {
            DomainError::new(
                "store.write-failed",
                format!("No se pudo guardar {}: {e}", self.file.display()),
            )
        };
        if let Some(dir) = self.file.parent().filter(|d| !d.as_os_str().is_empty()) {
            tokio::fs::create_dir_all(dir).await.map_err(|e| fail(&e))?;
        }
        let json = serde_json::to_vec_pretty(value).map_err(|e| fail(&e))?;
        let mut tmp = self.file.clone().into_os_string();
        tmp.push(format!(
            ".{}.{}.tmp",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let tmp = PathBuf::from(tmp);
        let written = async {
            let mut file = tokio::fs::File::create(&tmp).await?;
            file.write_all(&json).await?;
            file.sync_all().await?;
            drop(file);
            tokio::fs::rename(&tmp, &self.file).await
        }
        .await;
        if let Err(e) = written {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(fail(&e));
        }
        Ok(())
    }
}

#[async_trait]
impl<T> DocumentStore<T> for JsonDocumentStore<T>
where
    T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static,
{
    async fn load(&self) -> AppResult<T> {
        let _guard = self.lock.lock().await;
        self.read_locked().await
    }

    async fn save(&self, value: &T) -> AppResult<()> {
        let _guard = self.lock.lock().await;
        self.write_locked(value).await
    }

    async fn update<'a>(&'a self, f: Mutation<'a, T>) -> AppResult<()> {
        let _guard = self.lock.lock().await;
        let mut doc = self.read_locked().await?;
        f(&mut doc)?;
        self.write_locked(&doc).await
    }
}

// ───────────────────────────── Llavero del sistema ─────────────────────────────

/// Servicio con el que se guardan las claves en el llavero.
pub const KEYRING_SERVICE: &str = "Arka Git";

/// Claves en el llavero del sistema (Keychain, Credential Manager, Secret Service).
#[derive(Debug, Clone)]
pub struct KeyringSecretStore {
    service: String,
}

impl Default for KeyringSecretStore {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyringSecretStore {
    pub fn new() -> Self {
        Self::with_service(KEYRING_SERVICE)
    }

    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    async fn blocking<R: Send + 'static>(
        &self,
        key: &str,
        f: impl FnOnce(keyring::Entry) -> keyring::Result<R> + Send + 'static,
    ) -> AppResult<R> {
        let (service, key) = (self.service.clone(), key.to_string());
        tokio::task::spawn_blocking(move || keyring::Entry::new(&service, &key).and_then(f))
            .await
            .map_err(|e| unavailable(&e))?
            .map_err(|e| unavailable(&e))
    }
}

fn unavailable(e: &dyn std::fmt::Display) -> DomainError {
    DomainError::new(
        "secrets.unavailable",
        format!(
            "No se puede acceder al llavero del sistema: {e}. En Linux necesitas un llavero compatible con Secret Service (GNOME Keyring o KWallet) desbloqueado."
        ),
    )
}

#[async_trait]
impl SecretStore for KeyringSecretStore {
    async fn get(&self, key: &str) -> AppResult<Option<String>> {
        self.blocking(key, |entry| match entry.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e),
        })
        .await
    }

    async fn set(&self, key: &str, value: &str) -> AppResult<()> {
        let value = value.to_string();
        self.blocking(key, move |entry| entry.set_password(&value))
            .await
    }

    async fn delete(&self, key: &str) -> AppResult<()> {
        self.blocking(key, |entry| match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e),
        })
        .await
    }
}

// ───────────────────────────── Reloj e identificadores ─────────────────────────────

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UuidIdGenerator;

impl IdGenerator for UuidIdGenerator {
    fn next_id(&self) -> String {
        uuid::Uuid::new_v4().to_string()
    }
}

/// F-19.2: los grupos usan el mismo generador de ids opacos que los perfiles.
impl GroupIdGenerator for UuidIdGenerator {
    fn next_id(&self) -> String {
        <Self as IdGenerator>::next_id(self)
    }
}

/// F-24.1: conexiones SSH.
impl arka_core::ssh::application::SshIdGenerator for UuidIdGenerator {
    fn next_id(&self) -> String {
        <Self as IdGenerator>::next_id(self)
    }
}

/// F-12.8/F-12.10: prompts e historial también usan ids opacos.
impl ChatIdGenerator for UuidIdGenerator {
    fn next_id(&self) -> String {
        <Self as IdGenerator>::next_id(self)
    }
}

/// F-33.3: ids de los borradores de revisión.
impl arka_core::review::application::DraftIdGenerator for UuidIdGenerator {
    fn next_id(&self) -> String {
        <Self as IdGenerator>::next_id(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_core::version_control::domain::WorktreeColors;
    use serde::Deserialize;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Doc {
        items: Vec<String>,
    }

    fn defaults() -> Doc {
        Doc {
            items: vec!["por-defecto".into()],
        }
    }

    #[tokio::test]
    async fn devuelve_el_valor_por_defecto_si_no_existe() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonDocumentStore::new(dir.path().join("no-existe.json"), defaults());
        assert_eq!(store.load().await.unwrap(), defaults());
    }

    #[tokio::test]
    async fn guarda_creando_carpetas_y_relee() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a").join("b").join("doc.json");
        let store = JsonDocumentStore::new(&file, defaults());
        let doc = Doc {
            items: vec!["ñ".into(), "✨".into()],
        };
        store.save(&doc).await.unwrap();
        assert_eq!(store.load().await.unwrap(), doc);
        // sobrescribe un fichero existente (rename sobre destino también en Windows)
        let doc2 = Doc { items: vec![] };
        store.save(&doc2).await.unwrap();
        assert_eq!(store.load().await.unwrap(), doc2);
        let leftovers: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "no quedan temporales");
    }

    #[tokio::test]
    async fn un_json_corrupto_falla_y_se_aparta_a_una_copia() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.json");
        std::fs::write(&file, "{ no es json").unwrap();
        let store = JsonDocumentStore::new(&file, defaults());

        let err = store.load().await.unwrap_err();
        assert_eq!(err.code, "store.corrupt");

        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.to_string_lossy().contains("doc.json.corrupt-"))
            .collect();
        assert_eq!(backups.len(), 1, "{backups:?}");
        assert_eq!(
            std::fs::read_to_string(&backups[0]).unwrap(),
            "{ no es json"
        );
        assert!(err.message.contains(&*backups[0].to_string_lossy()));

        // Ya apartado, la siguiente lectura parte de los valores por defecto.
        assert_eq!(store.load().await.unwrap(), defaults());
    }

    #[tokio::test]
    async fn un_update_sobre_un_json_corrupto_no_escribe_defaults_encima() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.json");
        std::fs::write(&file, "{ no es json").unwrap();
        let store = JsonDocumentStore::new(&file, defaults());
        let err = store
            .update(Box::new(|d: &mut Doc| {
                d.items.push("x".into());
                Ok(())
            }))
            .await
            .unwrap_err();
        assert_eq!(err.code, "store.corrupt");
        assert!(!file.exists(), "no se escribieron defaults encima");
    }

    #[tokio::test]
    async fn un_error_de_lectura_no_se_confunde_con_ausencia() {
        let dir = tempfile::tempdir().unwrap();
        // Un directorio en lugar del fichero: error de E/S distinto de NotFound.
        let file = dir.path().join("doc.json");
        std::fs::create_dir(&file).unwrap();
        let err = JsonDocumentStore::new(&file, defaults())
            .load()
            .await
            .unwrap_err();
        assert_eq!(err.code, "store.read-failed");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn saves_concurrentes_dejan_un_json_integro_sin_temporales() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.json");
        let docs: Vec<Doc> = (0..20)
            .map(|i| Doc {
                items: (0..200).map(|j| format!("{i}-{j}")).collect(),
            })
            .collect();
        let tasks: Vec<_> = docs
            .iter()
            .cloned()
            .map(|doc| {
                // Instancias distintas sobre la misma ruta, como dos handlers.
                let store = JsonDocumentStore::new(&file, defaults());
                tokio::spawn(async move { store.save(&doc).await })
            })
            .collect();
        for t in tasks {
            t.await.unwrap().unwrap();
        }
        let raw = std::fs::read(&file).unwrap();
        let saved: Doc = serde_json::from_slice(&raw).expect("JSON íntegro");
        assert!(docs.contains(&saved));
        let entries: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(entries.len(), 1, "no quedan temporales");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn updates_concurrentes_no_pierden_cambios() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.json");
        let a = Arc::new(JsonDocumentStore::new(&file, Doc { items: vec![] }));
        let b = Arc::new(JsonDocumentStore::new(&file, Doc { items: vec![] }));
        let tasks: Vec<_> = (0..40)
            .map(|i| {
                let store = if i % 2 == 0 { a.clone() } else { b.clone() };
                tokio::spawn(async move {
                    store
                        .update(Box::new(move |d: &mut Doc| {
                            d.items.push(i.to_string());
                            Ok(())
                        }))
                        .await
                })
            })
            .collect();
        for t in tasks {
            t.await.unwrap().unwrap();
        }
        let mut items = a.load().await.unwrap().items;
        items.sort_by_key(|s| s.parse::<u32>().unwrap());
        assert_eq!(items, (0..40).map(|i| i.to_string()).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn un_update_que_falla_no_guarda() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.json");
        let store = JsonDocumentStore::new(&file, defaults());
        store.save(&defaults()).await.unwrap();
        let err = store
            .update(Box::new(|d: &mut Doc| {
                d.items.clear();
                Err(DomainError::new("x.y", "no"))
            }))
            .await
            .unwrap_err();
        assert_eq!(err.code, "x.y");
        assert_eq!(store.load().await.unwrap(), defaults());
    }

    #[tokio::test]
    async fn f_16_6_los_colores_de_worktree_se_persisten_por_ruta() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("worktree-colors.json");
        let store = JsonDocumentStore::new(&file, WorktreeColors::default());
        let mut colors = WorktreeColors::default();
        colors.set("/repos/app", 5);
        colors.set("/repos/app.worktrees/feature", 2);
        store.save(&colors).await.unwrap();
        assert_eq!(store.load().await.unwrap(), colors);

        // Reinicio: un store nuevo sobre el mismo fichero conserva ruta → color.
        let reopened = JsonDocumentStore::new(&file, WorktreeColors::default());
        let loaded = reopened.load().await.unwrap();
        assert_eq!(loaded.color_of("/repos/app"), Some(5));
        assert_eq!(loaded.color_of("/repos/app.worktrees/feature"), Some(2));
    }

    #[tokio::test]
    async fn f_16_7_la_carpeta_base_por_repositorio_se_persiste() {
        use arka_core::version_control::domain::WorktreeLocations;

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("worktree-locations.json");
        let store = JsonDocumentStore::new(&file, WorktreeLocations::default());
        let mut locations = WorktreeLocations::default();
        locations.set("/repos/app", "/Volumes/Externo");
        store.save(&locations).await.unwrap();
        assert_eq!(store.load().await.unwrap(), locations);

        let reopened = JsonDocumentStore::new(&file, WorktreeLocations::default());
        assert_eq!(
            reopened.load().await.unwrap().override_for("/repos/app"),
            Some("/Volumes/Externo")
        );
        assert_eq!(
            reopened.load().await.unwrap().override_for("/repos/otro"),
            None
        );
    }

    #[tokio::test]
    async fn f_19_2_los_grupos_y_asignaciones_se_persisten_por_ruta() {
        use arka_core::workspace::domain::ProjectGroups;

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("workspace-groups.json");
        let store = JsonDocumentStore::new(&file, ProjectGroups::empty());
        let groups = ProjectGroups::empty()
            .add("g1", "Trabajo")
            .unwrap()
            .add("g2", "Personal")
            .unwrap()
            .assign("/repos/app", Some("g1"))
            .unwrap();
        store.save(&groups).await.unwrap();

        // Reinicio: un store nuevo sobre el mismo fichero conserva grupos y asignaciones.
        let reopened = JsonDocumentStore::new(&file, ProjectGroups::empty());
        let loaded = reopened.load().await.unwrap();
        assert_eq!(loaded.find("g1").unwrap().name, "Trabajo");
        assert_eq!(loaded.group_of("/repos/app").unwrap().id, "g1");
        assert!(loaded.group_of("/repos/otro").is_none());

        let raw = tokio::fs::read_to_string(&file).await.unwrap();
        assert!(raw.contains(r#""groupId": "g1""#), "{raw}");
    }

    #[tokio::test]
    async fn llavero_sin_entrada_devuelve_none_y_borrar_no_falla() {
        // Credenciales simuladas: el test no toca el llavero real (en CI puede no haberlo).
        keyring::set_default_credential_builder(keyring::mock::default_credential_builder());
        let store = KeyringSecretStore::with_service("Arka Git (tests)");
        assert_eq!(store.get("ai.openrouter.apiKey").await.unwrap(), None);
        store.delete("ai.openrouter.apiKey").await.unwrap();
        store.set("ai.openrouter.apiKey", "sk-x").await.unwrap();
    }

    #[test]
    fn ids_unicos_y_reloj_actual() {
        let ids = UuidIdGenerator;
        assert_ne!(
            <UuidIdGenerator as IdGenerator>::next_id(&ids),
            <UuidIdGenerator as IdGenerator>::next_id(&ids)
        );
        assert_eq!(<UuidIdGenerator as IdGenerator>::next_id(&ids).len(), 36);
        let before = Utc::now();
        assert!(SystemClock.now() >= before);
    }
}
