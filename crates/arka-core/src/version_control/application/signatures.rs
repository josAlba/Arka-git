//! F-31: verificación de firmas GPG/SSH de commits y tags (consultas; un handler por mensaje).
//!
//! Comprobar una firma lanza `gpg` o `ssh-keygen` por cada commit firmado (~15 ms), así que nunca
//! va dentro del `git log` del grafo: la UI pide en segundo plano solo los commits visibles y aquí
//! se cachea el resultado por hash. La caché se vacía cuando cambia la configuración de confianza
//! (llavero GPG, `allowed_signers` o `GNUPGHOME`), que el adaptador resume en un «token».

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use arka_contract::{
    CommitSignatureDto, SignatureDto, TagSignatureDto, TrustedKeysDto, VcCommitSignature,
    VcCommitSignatures, VcTagSignatures, VcTrustedKeys,
};
use async_trait::async_trait;

use super::ports::{SignatureEnv, SignatureGateway};
use crate::settings::application::SettingsStore;
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{
    CommitHash, Signature, parse_allowed_signers, parse_gpg_keys, parse_signature_log,
    parse_verify_output,
};

/// Máximo de commits por lote (los visibles del grafo caben de sobra).
pub const MAX_SIGNATURE_BATCH: usize = 200;
/// Cota de entradas en memoria; al superarla se vacía (se recalculan solo las visibles).
const MAX_CACHED: usize = 50_000;

type Key = (String, String);

#[derive(Default)]
struct CacheState {
    token: Option<String>,
    /// Resultado de `%G?` por (repo, hash).
    commits: HashMap<Key, Signature>,
    /// Resultado completo (con fecha) por (repo, hash).
    verified: HashMap<Key, Signature>,
    /// Firma de tags por (repo, id del objeto tag).
    tags: HashMap<Key, Signature>,
}

impl CacheState {
    fn len(&self) -> usize {
        self.commits.len() + self.verified.len() + self.tags.len()
    }
}

/// Caché compartida por los handlers de firmas.
#[derive(Default)]
pub struct SignatureCache {
    state: Mutex<CacheState>,
}

impl SignatureCache {
    fn with<R>(&self, f: impl FnOnce(&mut CacheState) -> R) -> R {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard)
    }

    /// Vacía la caché si la configuración de confianza ha cambiado (o si ha crecido demasiado).
    fn sync(&self, token: &str) {
        self.with(|s| {
            if s.token.as_deref() != Some(token) || s.len() > MAX_CACHED {
                *s = CacheState {
                    token: Some(token.to_string()),
                    ..Default::default()
                };
            }
        });
    }
}

async fn env_of(settings: &SettingsStore) -> SignatureEnv {
    SignatureEnv {
        gnupg_home: settings.load().await.ok().and_then(|s| s.gnupg_home),
    }
}

fn key(repo: &str, id: &str) -> Key {
    (repo.to_string(), id.to_string())
}

/// `%G?` de los hashes que falten en la caché (un único proceso de git para todo el lote).
async fn quick_signatures(
    gateway: &dyn SignatureGateway,
    cache: &SignatureCache,
    repo: &str,
    hashes: &[String],
    env: &SignatureEnv,
) -> AppResult<Vec<(String, Signature)>> {
    let missing: Vec<String> = cache.with(|s| {
        hashes
            .iter()
            .filter(|h| !s.commits.contains_key(&key(repo, h)))
            .cloned()
            .collect()
    });
    if !missing.is_empty() {
        let parsed = parse_signature_log(&gateway.signature_log(repo, &missing, env).await?);
        cache.with(|s| {
            for (hash, sig) in parsed {
                s.commits.insert(key(repo, &hash), sig);
            }
        });
    }
    Ok(cache.with(|s| {
        hashes
            .iter()
            .filter_map(|h| {
                s.commits
                    .get(&key(repo, h))
                    .map(|sig| (h.clone(), sig.clone()))
            })
            .collect()
    }))
}

fn normalize_hashes(raw: &[String]) -> AppResult<Vec<String>> {
    if raw.len() > MAX_SIGNATURE_BATCH {
        return fail(
            "signature.batch-too-large",
            format!("Como mucho se verifican {MAX_SIGNATURE_BATCH} commits a la vez"),
        );
    }
    let mut out: Vec<String> = Vec::with_capacity(raw.len());
    for h in raw {
        let h = CommitHash::new(h)?.value().to_string();
        if !out.contains(&h) {
            out.push(h);
        }
    }
    Ok(out)
}

/// F-31.2: estado de firma de un lote de commits (los visibles del grafo), en segundo plano.
pub struct CommitSignaturesQueryHandler {
    gateway: Arc<dyn SignatureGateway>,
    settings: Arc<SettingsStore>,
    cache: Arc<SignatureCache>,
}

impl CommitSignaturesQueryHandler {
    pub fn new(
        gateway: Arc<dyn SignatureGateway>,
        settings: Arc<SettingsStore>,
        cache: Arc<SignatureCache>,
    ) -> Self {
        Self {
            gateway,
            settings,
            cache,
        }
    }
}

#[async_trait]
impl Handler<VcCommitSignatures> for CommitSignaturesQueryHandler {
    async fn handle(
        &self,
        p: VcCommitSignatures,
        _ctx: &Ctx,
    ) -> AppResult<Vec<CommitSignatureDto>> {
        let hashes = normalize_hashes(&p.hashes)?;
        if hashes.is_empty() {
            return Ok(Vec::new());
        }
        let env = env_of(&*self.settings).await;
        self.cache
            .sync(&self.gateway.trust_token(Some(&p.repo), &env).await);
        let found = quick_signatures(&*self.gateway, &self.cache, &p.repo, &hashes, &env).await?;
        Ok(found
            .into_iter()
            .map(|(hash, sig)| CommitSignatureDto {
                hash,
                signature: sig.to_dto(),
            })
            .collect())
    }
}

/// Completa el resultado de `%G?` (el mismo que pinta el badge) con lo que solo da
/// `verify-commit --raw`: la fecha de la firma y, si faltan, huellas y firmante.
fn merge_verified(quick: Signature, full: Signature) -> Signature {
    if !full.is_signed() {
        return quick;
    }
    Signature {
        kind: quick.kind.or(full.kind),
        signer: quick.signer.or(full.signer),
        key: quick.key.or(full.key),
        fingerprint: quick.fingerprint.or(full.fingerprint),
        primary_fingerprint: quick.primary_fingerprint.or(full.primary_fingerprint),
        trust: quick.trust.or(full.trust),
        date: full.date,
        status: quick.status,
    }
}

/// F-31.3: verificación completa de un commit para el panel de detalle.
pub struct CommitSignatureQueryHandler {
    gateway: Arc<dyn SignatureGateway>,
    settings: Arc<SettingsStore>,
    cache: Arc<SignatureCache>,
}

impl CommitSignatureQueryHandler {
    pub fn new(
        gateway: Arc<dyn SignatureGateway>,
        settings: Arc<SettingsStore>,
        cache: Arc<SignatureCache>,
    ) -> Self {
        Self {
            gateway,
            settings,
            cache,
        }
    }
}

#[async_trait]
impl Handler<VcCommitSignature> for CommitSignatureQueryHandler {
    async fn handle(&self, p: VcCommitSignature, _ctx: &Ctx) -> AppResult<SignatureDto> {
        let hash = CommitHash::new(&p.hash)?.value().to_string();
        let env = env_of(&*self.settings).await;
        self.cache
            .sync(&self.gateway.trust_token(Some(&p.repo), &env).await);
        if let Some(sig) = self
            .cache
            .with(|s| s.verified.get(&key(&p.repo, &hash)).cloned())
        {
            return Ok(sig.to_dto());
        }
        let quick = quick_signatures(
            &*self.gateway,
            &self.cache,
            &p.repo,
            std::slice::from_ref(&hash),
            &env,
        )
        .await?
        .into_iter()
        .next()
        .map(|(_, sig)| sig)
        .unwrap_or_else(Signature::unsigned);
        // Sin firma no hay nada que verificar: no se lanza ningún proceso más.
        let result = if quick.is_signed() {
            let raw = self.gateway.verify_commit(&p.repo, &hash, &env).await?;
            merge_verified(quick, parse_verify_output(&raw))
        } else {
            quick
        };
        self.cache.with(|s| {
            s.verified.insert(key(&p.repo, &hash), result.clone());
        });
        Ok(result.to_dto())
    }
}

/// F-31.4: firma de los tags anotados (solo se verifican los que llevan firma).
pub struct TagSignaturesQueryHandler {
    gateway: Arc<dyn SignatureGateway>,
    settings: Arc<SettingsStore>,
    cache: Arc<SignatureCache>,
}

impl TagSignaturesQueryHandler {
    pub fn new(
        gateway: Arc<dyn SignatureGateway>,
        settings: Arc<SettingsStore>,
        cache: Arc<SignatureCache>,
    ) -> Self {
        Self {
            gateway,
            settings,
            cache,
        }
    }
}

#[async_trait]
impl Handler<VcTagSignatures> for TagSignaturesQueryHandler {
    async fn handle(&self, p: VcTagSignatures, _ctx: &Ctx) -> AppResult<Vec<TagSignatureDto>> {
        let env = env_of(&*self.settings).await;
        self.cache
            .sync(&self.gateway.trust_token(Some(&p.repo), &env).await);
        let mut out = Vec::new();
        for tag in self.gateway.annotated_tags(&p.repo).await? {
            let cached = self
                .cache
                .with(|s| s.tags.get(&key(&p.repo, &tag.object)).cloned());
            let signature = match cached {
                _ if !tag.signed => Signature::unsigned(),
                Some(sig) => sig,
                None => {
                    let raw = self.gateway.verify_tag(&p.repo, &tag.name, &env).await?;
                    let sig = parse_verify_output(&raw);
                    self.cache.with(|s| {
                        s.tags.insert(key(&p.repo, &tag.object), sig.clone());
                    });
                    sig
                }
            };
            out.push(TagSignatureDto {
                name: tag.name,
                signature: signature.to_dto(),
            });
        }
        Ok(out)
    }
}

/// F-31.5: claves de confianza conocidas (solo lectura).
pub struct TrustedKeysQueryHandler {
    gateway: Arc<dyn SignatureGateway>,
    settings: Arc<SettingsStore>,
}

impl TrustedKeysQueryHandler {
    pub fn new(gateway: Arc<dyn SignatureGateway>, settings: Arc<SettingsStore>) -> Self {
        Self { gateway, settings }
    }
}

#[async_trait]
impl Handler<VcTrustedKeys> for TrustedKeysQueryHandler {
    async fn handle(&self, p: VcTrustedKeys, _ctx: &Ctx) -> AppResult<TrustedKeysDto> {
        let env = env_of(&*self.settings).await;
        let gpg = self.gateway.gpg_keys(&env).await;
        let allowed = self.gateway.allowed_signers(p.repo.as_deref()).await;
        Ok(TrustedKeysDto {
            gnupg_home: self.gateway.gnupg_home(&env).await,
            gpg_available: gpg.is_some(),
            gpg_keys: gpg.as_deref().map(parse_gpg_keys).unwrap_or_default(),
            ssh_keys: allowed
                .as_ref()
                .map(|(_, content)| parse_allowed_signers(content))
                .unwrap_or_default(),
            allowed_signers_file: allowed.map(|(path, _)| path),
        })
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::{SignatureLevelDto, SignatureStatusDto};

    use super::*;
    use crate::shared::InMemoryDocumentStore;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeSignatures;
    use crate::version_control::application::ports::AnnotatedTag;

    const GOOD: &str = "aaaaaaa1";
    const PLAIN: &str = "bbbbbbb2";
    const BAD: &str = "ccccccc3";

    fn line(hash: &str, code: &str, signer: &str, key: &str) -> String {
        format!("{hash}\x1f{code}\x1f{signer}\x1f{key}\x1fFPR\x1fFPR\x1fultimate\x1e")
    }

    fn fake() -> FakeSignatures {
        let mut log = HashMap::new();
        log.insert(GOOD.into(), line(GOOD, "G", "Ana <ana@x>", "ABCD"));
        log.insert(PLAIN.into(), line(PLAIN, "N", "", ""));
        log.insert(BAD.into(), line(BAD, "B", "Ana <ana@x>", "ABCD"));
        let mut verify = HashMap::new();
        verify.insert(
            GOOD.to_string(),
            "[GNUPG:] GOODSIG ABCD Ana <ana@x>\n[GNUPG:] VALIDSIG FPR 2026-12-08 1796762380 0 4 0 22 10 00 PRIMARY\n"
                .to_string(),
        );
        verify.insert(
            "v1".to_string(),
            "[GNUPG:] GOODSIG ABCD Ana <ana@x>\n".to_string(),
        );
        FakeSignatures {
            token: Mutex::new("t1".into()),
            log,
            verify,
            tags: vec![
                AnnotatedTag {
                    name: "v1".into(),
                    object: "o1".into(),
                    signed: true,
                },
                AnnotatedTag {
                    name: "v2".into(),
                    object: "o2".into(),
                    signed: false,
                },
            ],
            gpg: Some(
                "pub:u:255:22:ABCD:1::::::::::\nfpr:::::::::FPR:\nuid:u::::1::H::Ana <ana@x>::::\n"
                    .into(),
            ),
            allowed: Some((
                "/home/ana/.ssh/allowed_signers".into(),
                "ana@x ssh-ed25519 AAAAKEY".into(),
            )),
            ..Default::default()
        }
    }

    fn settings(home: Option<&str>) -> Arc<SettingsStore> {
        Arc::new(InMemoryDocumentStore::new(arka_contract::AppSettingsDto {
            gnupg_home: home.map(str::to_string),
            ..Default::default()
        }))
    }

    fn batch(h: &CommitSignaturesQueryHandler, hashes: &[&str]) -> Vec<CommitSignatureDto> {
        run(
            h,
            VcCommitSignatures {
                repo: "/r".into(),
                hashes: hashes.iter().map(|h| h.to_string()).collect(),
            },
        )
        .unwrap()
    }

    #[test]
    fn f_31_el_lote_devuelve_estado_por_hash_y_se_cachea() {
        let gw = Arc::new(fake());
        let cache = Arc::new(SignatureCache::default());
        let h = CommitSignaturesQueryHandler::new(gw.clone(), settings(Some("/k")), cache);
        let out = batch(&h, &[GOOD, PLAIN, BAD]);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].signature.level, SignatureLevelDto::Verified);
        assert_eq!(out[0].signature.signer.as_deref(), Some("Ana <ana@x>"));
        assert_eq!(out[1].signature.status, SignatureStatusDto::Unsigned);
        assert_eq!(out[2].signature.level, SignatureLevelDto::Invalid);
        // Segunda vez: todo sale de la caché, sin procesos.
        batch(&h, &[GOOD, PLAIN, BAD]);
        assert_eq!(gw.calls(), vec![format!("log:{GOOD},{PLAIN},{BAD}")]);
        assert_eq!(gw.envs.lock().unwrap()[0].gnupg_home.as_deref(), Some("/k"));
    }

    #[test]
    fn f_31_cambiar_la_configuracion_de_confianza_invalida_la_cache() {
        let gw = Arc::new(fake());
        let cache = Arc::new(SignatureCache::default());
        let h = CommitSignaturesQueryHandler::new(gw.clone(), settings(None), cache);
        batch(&h, &[GOOD]);
        batch(&h, &[GOOD]);
        *gw.token.lock().unwrap() = "t2".into();
        batch(&h, &[GOOD]);
        assert_eq!(gw.calls().len(), 2);
    }

    #[test]
    fn f_31_el_lote_valida_hashes_y_tamano() {
        let h = CommitSignaturesQueryHandler::new(
            Arc::new(fake()),
            settings(None),
            Arc::new(SignatureCache::default()),
        );
        let e = run(
            &h,
            VcCommitSignatures {
                repo: "/r".into(),
                hashes: vec!["--all".into()],
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "commit.invalid-hash");
        let e = run(
            &h,
            VcCommitSignatures {
                repo: "/r".into(),
                hashes: vec![GOOD.to_string(); MAX_SIGNATURE_BATCH + 1],
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "signature.batch-too-large");
        assert!(batch(&h, &[]).is_empty());
    }

    #[test]
    fn f_31_detalle_completa_fecha_y_huella_primaria_con_verify_commit() {
        let gw = Arc::new(fake());
        let cache = Arc::new(SignatureCache::default());
        let list = CommitSignaturesQueryHandler::new(gw.clone(), settings(None), cache.clone());
        let detail = CommitSignatureQueryHandler::new(gw.clone(), settings(None), cache);
        batch(&list, &[GOOD]);
        let q = || VcCommitSignature {
            repo: "/r".into(),
            hash: GOOD.into(),
        };
        let sig = run(&detail, q()).unwrap();
        assert_eq!(sig.status, SignatureStatusDto::Good);
        assert_eq!(sig.fingerprint.as_deref(), Some("FPR"));
        assert_eq!(sig.primary_fingerprint.as_deref(), Some("FPR"));
        assert!(sig.date.is_some());
        assert!(!sig.explanation.is_empty());
        run(&detail, q()).unwrap();
        assert_eq!(
            gw.calls(),
            vec![format!("log:{GOOD}"), format!("verify-commit:{GOOD}")]
        );
    }

    #[test]
    fn f_31_un_commit_sin_firma_no_lanza_verificacion() {
        let gw = Arc::new(fake());
        let detail = CommitSignatureQueryHandler::new(
            gw.clone(),
            settings(None),
            Arc::new(SignatureCache::default()),
        );
        let sig = run(
            &detail,
            VcCommitSignature {
                repo: "/r".into(),
                hash: PLAIN.into(),
            },
        )
        .unwrap();
        assert_eq!(sig.status, SignatureStatusDto::Unsigned);
        assert_eq!(gw.calls(), vec![format!("log:{PLAIN}")]);
    }

    #[test]
    fn f_31_tags_anotados_solo_verifican_los_firmados_y_se_cachean() {
        let gw = Arc::new(fake());
        let h = TagSignaturesQueryHandler::new(
            gw.clone(),
            settings(None),
            Arc::new(SignatureCache::default()),
        );
        let q = || VcTagSignatures { repo: "/r".into() };
        let out = run(&h, q()).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].name, "v1");
        assert_eq!(out[0].signature.status, SignatureStatusDto::Good);
        assert_eq!(out[1].signature.status, SignatureStatusDto::Unsigned);
        run(&h, q()).unwrap();
        assert_eq!(gw.calls(), vec!["verify-tag:v1"]);
    }

    #[test]
    fn f_31_claves_de_confianza_de_gpg_y_allowed_signers() {
        let h = TrustedKeysQueryHandler::new(Arc::new(fake()), settings(Some("/k")));
        let keys = run(&h, VcTrustedKeys { repo: None }).unwrap();
        assert!(keys.gpg_available);
        assert_eq!(keys.gnupg_home.as_deref(), Some("/k"));
        assert_eq!(keys.gpg_keys[0].id, "FPR");
        assert_eq!(keys.gpg_keys[0].user_ids, vec!["Ana <ana@x>"]);
        assert_eq!(
            keys.allowed_signers_file.as_deref(),
            Some("/home/ana/.ssh/allowed_signers")
        );
        assert_eq!(keys.ssh_keys[0].user_ids, vec!["ana@x"]);

        let none =
            TrustedKeysQueryHandler::new(Arc::new(FakeSignatures::default()), settings(None));
        let keys = run(&none, VcTrustedKeys { repo: None }).unwrap();
        assert!(!keys.gpg_available);
        assert!(keys.gpg_keys.is_empty() && keys.ssh_keys.is_empty());
    }
}
