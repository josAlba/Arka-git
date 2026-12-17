//! Persistencia y utilidades del sistema: documentos JSON, llavero, reloj e identificadores.

use std::marker::PhantomData;
use std::path::PathBuf;

use arka_core::assistant::application::ports::{ChatIdGenerator, SecretStore};
use arka_core::identity::application::ports::IdGenerator;
use arka_core::shared::{AppResult, Clock, DocumentStore, DomainError};
use arka_core::workspace::application::ports::GroupIdGenerator;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde::de::DeserializeOwned;

// ───────────────────────────── Documentos JSON ─────────────────────────────

/// Documento JSON con escritura atómica (tmp + rename). Si falta o está corrupto, devuelve el valor por defecto.
pub struct JsonDocumentStore<T> {
    file: PathBuf,
    defaults: T,
    _t: PhantomData<fn() -> T>,
}

impl<T> JsonDocumentStore<T> {
    pub fn new(file: impl Into<PathBuf>, defaults: T) -> Self {
        Self {
            file: file.into(),
            defaults,
            _t: PhantomData,
        }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.file
    }
}

#[async_trait]
impl<T> DocumentStore<T> for JsonDocumentStore<T>
where
    T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static,
{
    async fn load(&self) -> AppResult<T> {
        match tokio::fs::read(&self.file).await {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(value) => Ok(value),
                Err(e) => {
                    let backup = self.backup_corrupt(&bytes).await;
                    Err(DomainError::new(
                        "store.corrupt",
                        format!(
                            "El documento {} está dañado: {e}. Se guardó una copia en {}",
                            self.file.display(),
                            backup
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| "(no se pudo copiar)".into())
                        ),
                    ))
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(self.defaults.clone()),
            Err(e) => Err(DomainError::new(
                "store.read-failed",
                format!("No se pudo leer {}: {e}", self.file.display()),
            )),
        }
    }

    async fn save(&self, value: &T) -> AppResult<()> {
        let lock = lock_for(&self.file);
        let _guard = lock.lock().await;
        self.save_unlocked(value).await
    }

    async fn update<'f>(
        &self,
        f: Box<dyn for<'a> FnOnce(&'a mut T) -> AppResult<()> + Send + 'f>,
    ) -> AppResult<T> {
        let lock = lock_for(&self.file);
        let _guard = lock.lock().await;
        let mut value = match tokio::fs::read(&self.file).await {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
                DomainError::new(
                    "store.corrupt",
                    format!("El documento {} está dañado: {e}", self.file.display()),
                )
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => self.defaults.clone(),
            Err(e) => {
                return Err(DomainError::new(
                    "store.read-failed",
                    format!("No se pudo leer {}: {e}", self.file.display()),
                ));
            }
        };
        f(&mut value)?;
        self.save_unlocked(&value).await?;
        Ok(value)
    }
}

/// Un lock por documento: `load`/`save` de instancias distintas del mismo archivo no se pisan.
fn lock_for(path: &std::path::Path) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    use std::collections::HashMap;
    use std::sync::{Arc, LazyLock, Mutex};
    static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut locks = LOCKS.lock().unwrap_or_else(|p| p.into_inner());
    locks.entry(path.to_path_buf()).or_default().clone()
}

impl<T> JsonDocumentStore<T>
where
    T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static,
{
    async fn save_unlocked(&self, value: &T) -> AppResult<()> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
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
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let tmp = PathBuf::from(tmp);
        let result = async {
            let mut file = tokio::fs::File::create(&tmp).await.map_err(|e| fail(&e))?;
            tokio::io::AsyncWriteExt::write_all(&mut file, &json)
                .await
                .map_err(|e| fail(&e))?;
            file.sync_all().await.map_err(|e| fail(&e))?;
            drop(file);
            tokio::fs::rename(&tmp, &self.file)
                .await
                .map_err(|e| fail(&e))
        }
        .await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&tmp).await;
        }
        result
    }

    /// Conserva los bytes dañados para poder recuperarlos a mano.
    ///
    /// #415: el nombre deriva del contenido (`.corrupt-<sha256 corto>`), así cada lectura de un
    /// documento que sigue dañado reutiliza la misma copia en vez de crear otra.
    async fn backup_corrupt(&self, bytes: &[u8]) -> Option<PathBuf> {
        use sha2::{Digest, Sha256};
        let digest = hex::encode(Sha256::digest(bytes));
        let mut name = self.file.clone().into_os_string();
        name.push(format!(".corrupt-{}", &digest[..16]));
        let path = PathBuf::from(name);
        if tokio::fs::read(&path)
            .await
            .is_ok_and(|existing| existing == bytes)
        {
            return Some(path);
        }
        tokio::fs::write(&path, bytes).await.ok().map(|()| path)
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
    async fn updates_concurrentes_no_pierden_escrituras() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.json");
        let a = JsonDocumentStore::new(&file, String::new());
        let b = JsonDocumentStore::new(&file, String::new());
        let (first, second) = tokio::join!(
            a.update(Box::new(|v: &mut String| {
                v.push('a');
                Ok(())
            })),
            b.update(Box::new(|v: &mut String| {
                v.push('b');
                Ok(())
            }))
        );
        first.unwrap();
        second.unwrap();
        let mut saved: Vec<char> = a.load().await.unwrap().chars().collect();
        saved.sort_unstable();
        assert_eq!(saved, ['a', 'b']);
    }

    #[tokio::test]
    async fn un_json_corrupto_da_error_y_conserva_los_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.json");
        std::fs::write(&file, "{ no es json").unwrap();
        let store = JsonDocumentStore::new(&file, defaults());
        assert!(store.load().await.is_err());
        let backup = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("doc.json.corrupt-")
            })
            .unwrap();
        assert_eq!(
            std::fs::read(backup.path()).unwrap(),
            std::fs::read(file).unwrap()
        );
    }

    /// #415 (auditoría, hallazgo 8): leer varias veces un documento dañado no llena la carpeta
    /// de copias; otro contenido dañado sí tiene su propia copia.
    #[tokio::test]
    async fn audit_415_un_json_corrupto_se_copia_una_sola_vez() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.json");
        std::fs::write(&file, "{ no es json").unwrap();
        let store = JsonDocumentStore::new(&file, defaults());
        let backups = || {
            std::fs::read_dir(dir.path())
                .unwrap()
                .flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("doc.json.corrupt-")
                })
                .count()
        };
        for _ in 0..3 {
            assert_eq!(store.load().await.unwrap_err().code, "store.corrupt");
        }
        assert_eq!(backups(), 1);
        std::fs::write(&file, "{ otro daño").unwrap();
        assert!(store.load().await.is_err());
        assert_eq!(backups(), 2);
    }

    #[tokio::test]
    async fn error_de_lectura_no_devuelve_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            JsonDocumentStore::new(dir.path(), defaults())
                .load()
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn saves_concurrentes_dejan_un_documento_integro() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.json");
        let a = JsonDocumentStore::new(&file, String::new());
        let b = JsonDocumentStore::new(&file, String::new());
        let (x, y) = ("x".repeat(65536), "y".repeat(65536));
        let (first, second) = tokio::join!(a.save(&x), b.save(&y));
        first.unwrap();
        second.unwrap();
        let saved = a.load().await.unwrap();
        assert!(saved == x || saved == y);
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
