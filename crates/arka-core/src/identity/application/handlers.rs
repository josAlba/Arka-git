//! Casos de uso de `identity` (F-20).

use std::sync::Arc;

use arka_contract::{
    AppliedRuleDto, ApplyProfile, AutoApplyIdentity, CurrentIdentity, CurrentIdentityDto,
    DeleteProfile, DeleteRule, GlobalIdentityDto, IdDto, IdentityProfileDto, IdentityScope,
    ImportGlobalIdentity, ListProfiles, ProfileRuleDto, ProfilesDto, SaveProfile, SaveRule,
    SetGlobalProfile, SyncGlobalIdentity, SyncGlobalResultDto,
};
use async_trait::async_trait;

use super::ports::{GitIdentity, IdGenerator, IdentityConfigGateway};
use crate::identity::domain::{
    IdentityProfile, IdentityProfiles, ProfilesSnapshot, stable_profile_color,
};
use crate::shared::{AppResult, Ctx, DocumentStore, DocumentStoreExt, Handler, fail};

/// Persistencia de perfiles y reglas.
pub type ProfilesStore = dyn DocumentStore<ProfilesSnapshot>;

async fn load(store: &ProfilesStore) -> AppResult<IdentityProfiles> {
    Ok(IdentityProfiles::from_snapshot(store.load().await?))
}

/// `load → f → save` atómico (#321): `f` devuelve los perfiles nuevos y un resultado.
async fn mutate<R: Send>(
    store: &ProfilesStore,
    f: impl FnOnce(IdentityProfiles) -> AppResult<(IdentityProfiles, R)> + Send,
) -> AppResult<R> {
    store
        .modify(|snapshot| {
            let (next, out) = f(IdentityProfiles::from_snapshot(snapshot.clone()))?;
            *snapshot = next.to_snapshot();
            Ok(out)
        })
        .await
}

fn unknown_profile<T>() -> AppResult<T> {
    fail("identity.unknown-profile", "El perfil no existe")
}

fn has_value(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(|v| !v.is_empty())
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.trim().is_empty())
}

fn global_dto(identity: &GitIdentity) -> GlobalIdentityDto {
    GlobalIdentityDto {
        user_name: identity.user_name.clone(),
        email: identity.email.clone(),
        signing_key: identity.signing_key.clone(),
        signing_format: identity.signing_format,
        sign_by_default: identity.sign_by_default,
    }
}

/// Un perfil "es" la identidad global cuando coinciden nombre y email.
fn same_identity(profile: &IdentityProfileDto, identity: &GitIdentity) -> bool {
    match (identity.user_name.as_deref(), identity.email.as_deref()) {
        (Some(name), Some(email)) => {
            profile.user_name == name && profile.email.eq_ignore_ascii_case(email)
        }
        _ => false,
    }
}

/// Compara también la firma para detectar cambios hechos fuera de Arka.
fn same_full_identity(profile: &IdentityProfileDto, identity: &GitIdentity) -> bool {
    same_identity(profile, identity)
        && profile.signing_key == identity.signing_key
        && profile.signing_format == identity.signing_format
        && profile.sign_by_default == identity.sign_by_default
}

fn unique_label(profiles: &[IdentityProfileDto], base: &str) -> String {
    let mut label = base.to_string();
    let mut n = 2;
    while profiles
        .iter()
        .any(|p| p.label.eq_ignore_ascii_case(&label))
    {
        label = format!("{base} {n}");
        n += 1;
    }
    label
}

// ─────────────── Queries ───────────────

/// F-20.1: perfiles, reglas, perfil activo y estado de la identidad global.
pub struct ListProfilesHandler {
    store: Arc<ProfilesStore>,
    git: Arc<dyn IdentityConfigGateway>,
}

impl ListProfilesHandler {
    pub fn new(store: Arc<ProfilesStore>, git: Arc<dyn IdentityConfigGateway>) -> Self {
        Self { store, git }
    }
}

#[async_trait]
impl Handler<ListProfiles> for ListProfilesHandler {
    async fn handle(&self, _p: ListProfiles, _ctx: &Ctx) -> AppResult<ProfilesDto> {
        let (profiles, global) = futures::join!(load(self.store.as_ref()), self.git.read_global());
        let profiles = profiles?;
        // Leer la global es informativo: si git falla, los perfiles siguen disponibles.
        let global = global.ok();
        let list = profiles.list();
        // Si no hay activo persistido pero la global coincide con un perfil, se marca sin escribir.
        let active_profile_id = profiles
            .active_profile_id()
            .map(str::to_string)
            .or_else(|| {
                global
                    .as_ref()
                    .and_then(|g| list.iter().find(|p| same_identity(p, g)))
                    .map(|p| p.id.clone())
            });
        let global_profile_id = global.as_ref().and_then(|g| {
            let by_email = g
                .email
                .as_deref()
                .and_then(|email| list.iter().find(|p| p.email.eq_ignore_ascii_case(email)));
            // Mismo criterio que al sincronizar: el nombre solo identifica al perfil activo.
            let by_name = g.user_name.as_deref().and_then(|name| {
                list.iter().find(|p| {
                    active_profile_id.as_deref() == Some(p.id.as_str())
                        && p.user_name.eq_ignore_ascii_case(name)
                })
            });
            by_email.or(by_name).map(|p| p.id.clone())
        });
        let global_differs = match &global {
            Some(g) if has_value(&g.email) && has_value(&g.user_name) => {
                let active = active_profile_id
                    .as_deref()
                    .and_then(|id| list.iter().find(|p| p.id == id));
                match active {
                    Some(profile) => !same_full_identity(profile, g),
                    None => !list.is_empty(),
                }
            }
            Some(_) => true,
            None => false,
        };
        Ok(ProfilesDto {
            profiles: list,
            rules: profiles.rules().to_vec(),
            active_profile_id,
            global: global.as_ref().map(global_dto),
            global_profile_id,
            global_differs,
        })
    }
}

/// F-20.4, F-20.5: identidad efectiva del repo, perfil que coincide y perfil sugerido por reglas.
pub struct CurrentIdentityHandler {
    store: Arc<ProfilesStore>,
    git: Arc<dyn IdentityConfigGateway>,
}

impl CurrentIdentityHandler {
    pub fn new(store: Arc<ProfilesStore>, git: Arc<dyn IdentityConfigGateway>) -> Self {
        Self { store, git }
    }
}

#[async_trait]
impl Handler<CurrentIdentity> for CurrentIdentityHandler {
    async fn handle(&self, p: CurrentIdentity, _ctx: &Ctx) -> AppResult<CurrentIdentityDto> {
        let (cfg, remotes, profiles) = futures::join!(
            self.git.read(&p.repo),
            self.git.remote_urls(&p.repo),
            load(self.store.as_ref())
        );
        let cfg = cfg?;
        let profiles = profiles?;
        let scope = if has_value(&cfg.local.email) {
            IdentityScope::Local
        } else if has_value(&cfg.global.email) {
            IdentityScope::Global
        } else {
            IdentityScope::None
        };
        let active = if scope == IdentityScope::Local {
            cfg.local
        } else {
            cfg.global
        };
        let profile_id = active.email.as_deref().and_then(|email| {
            let email = email.to_lowercase();
            profiles
                .list()
                .into_iter()
                .find(|x| {
                    x.email.to_lowercase() == email
                        && Some(x.user_name.as_str()) == active.user_name.as_deref()
                })
                .map(|x| x.id)
        });
        let suggested_profile_id = profiles
            .resolve_for_with_home(
                &p.repo,
                &remotes.unwrap_or_default(),
                self.git.home_dir().as_deref(),
            )
            .map(|x| x.id().to_string());
        Ok(CurrentIdentityDto {
            user_name: active.user_name,
            email: active.email,
            scope,
            profile_id,
            suggested_profile_id,
        })
    }
}

// ─────────────── Commands ───────────────

/// F-20.1: crear o editar un perfil (asigna id si viene vacío).
pub struct SaveProfileHandler {
    store: Arc<ProfilesStore>,
    ids: Arc<dyn IdGenerator>,
}

impl SaveProfileHandler {
    pub fn new(store: Arc<ProfilesStore>, ids: Arc<dyn IdGenerator>) -> Self {
        Self { store, ids }
    }
}

#[async_trait]
impl Handler<SaveProfile> for SaveProfileHandler {
    async fn handle(&self, p: SaveProfile, _ctx: &Ctx) -> AppResult<IdDto> {
        let id = if p.profile.id.is_empty() {
            self.ids.next_id()
        } else {
            p.profile.id.clone()
        };
        let profile = IdentityProfile::new(arka_contract::IdentityProfileDto {
            id: id.clone(),
            ..p.profile
        })?;
        mutate(self.store.as_ref(), |profiles| {
            Ok((profiles.save(profile)?, ()))
        })
        .await?;
        Ok(IdDto { id })
    }
}

/// F-20.1: borrar un perfil (y sus reglas).
pub struct DeleteProfileHandler {
    store: Arc<ProfilesStore>,
}

impl DeleteProfileHandler {
    pub fn new(store: Arc<ProfilesStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<DeleteProfile> for DeleteProfileHandler {
    async fn handle(&self, p: DeleteProfile, _ctx: &Ctx) -> AppResult<()> {
        mutate(self.store.as_ref(), |profiles| {
            Ok((profiles.remove(&p.id), ()))
        })
        .await
    }
}

/// F-20.3: guardar una regla automática.
pub struct SaveRuleHandler {
    store: Arc<ProfilesStore>,
}

impl SaveRuleHandler {
    pub fn new(store: Arc<ProfilesStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<SaveRule> for SaveRuleHandler {
    async fn handle(&self, p: SaveRule, _ctx: &Ctx) -> AppResult<()> {
        let rule = p.rule.clone();
        let profile_id = rule.profile_id.clone();
        let pattern = rule.pattern.trim().to_string();
        self.store
            .update(Box::new(move |snapshot: &mut ProfilesSnapshot| {
                let profiles = IdentityProfiles::from_snapshot(snapshot.clone());
                if profiles.get(&profile_id).is_none() {
                    return unknown_profile();
                }
                if pattern.is_empty() {
                    return fail("identity.empty-pattern", "Escribe un patrón");
                }
                *snapshot = profiles
                    .add_rule(ProfileRuleDto {
                        pattern: pattern.clone(),
                        ..rule.clone()
                    })
                    .to_snapshot();
                Ok(())
            }))
            .await?;
        Ok(())
    }
}

/// F-20.3: borrar una regla.
pub struct DeleteRuleHandler {
    store: Arc<ProfilesStore>,
}

impl DeleteRuleHandler {
    pub fn new(store: Arc<ProfilesStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<DeleteRule> for DeleteRuleHandler {
    async fn handle(&self, p: DeleteRule, _ctx: &Ctx) -> AppResult<()> {
        mutate(self.store.as_ref(), |profiles| {
            Ok((profiles.remove_rule(p.kind, &p.pattern), ()))
        })
        .await
    }
}

/// F-20.2: aplicar un perfil a la configuración local del repo.
pub struct ApplyProfileHandler {
    store: Arc<ProfilesStore>,
    git: Arc<dyn IdentityConfigGateway>,
}

impl ApplyProfileHandler {
    pub fn new(store: Arc<ProfilesStore>, git: Arc<dyn IdentityConfigGateway>) -> Self {
        Self { store, git }
    }
}

#[async_trait]
impl Handler<ApplyProfile> for ApplyProfileHandler {
    async fn handle(&self, p: ApplyProfile, _ctx: &Ctx) -> AppResult<()> {
        let profiles = load(self.store.as_ref()).await?;
        match profiles.get(&p.profile_id) {
            Some(profile) => self.git.write_local(&p.repo, profile.props()).await,
            None => unknown_profile(),
        }
    }
}

/// F-20.3: al abrir un repo sin identidad local aplica la regla más específica y avisa a la UI.
pub struct AutoApplyIdentityHandler {
    store: Arc<ProfilesStore>,
    git: Arc<dyn IdentityConfigGateway>,
}

impl AutoApplyIdentityHandler {
    pub fn new(store: Arc<ProfilesStore>, git: Arc<dyn IdentityConfigGateway>) -> Self {
        Self { store, git }
    }
}

#[async_trait]
impl Handler<AutoApplyIdentity> for AutoApplyIdentityHandler {
    async fn handle(&self, p: AutoApplyIdentity, _ctx: &Ctx) -> AppResult<Option<AppliedRuleDto>> {
        let (cfg, remotes, profiles) = futures::join!(
            self.git.read(&p.repo),
            self.git.remote_urls(&p.repo),
            load(self.store.as_ref())
        );
        let cfg = cfg?;
        // Solo sin identidad local: no pisamos nada que el usuario haya configurado.
        if has_value(&cfg.local.user_name) || has_value(&cfg.local.email) {
            return Ok(None);
        }
        let profiles = profiles?;
        let Some(profile) = profiles.resolve_for_with_home(
            &p.repo,
            &remotes.unwrap_or_default(),
            self.git.home_dir().as_deref(),
        ) else {
            return Ok(None);
        };
        let props = profile.props().clone();
        self.git.write_local(&p.repo, &props).await?;
        Ok(Some(AppliedRuleDto {
            profile_id: props.id,
            label: props.label,
            email: props.email,
        }))
    }
}

/// F-20.6: importa la identidad global como primer perfil, una única vez.
pub struct ImportGlobalIdentityHandler {
    store: Arc<ProfilesStore>,
    ids: Arc<dyn IdGenerator>,
    git: Arc<dyn IdentityConfigGateway>,
}

impl ImportGlobalIdentityHandler {
    pub fn new(
        store: Arc<ProfilesStore>,
        ids: Arc<dyn IdGenerator>,
        git: Arc<dyn IdentityConfigGateway>,
    ) -> Self {
        Self { store, ids, git }
    }
}

#[async_trait]
impl Handler<ImportGlobalIdentity> for ImportGlobalIdentityHandler {
    async fn handle(
        &self,
        _p: ImportGlobalIdentity,
        _ctx: &Ctx,
    ) -> AppResult<Option<arka_contract::IdentityProfileDto>> {
        let profiles = load(self.store.as_ref()).await?;
        if profiles.imported_global() {
            return Ok(None);
        }
        // Con perfiles propios no se importa; la marca evita reimportar si luego los borra.
        if !profiles.list().is_empty() {
            mutate(self.store.as_ref(), |current| {
                Ok((current.mark_imported(), ()))
            })
            .await?;
            return Ok(None);
        }
        let global = self.git.read_global().await?;
        let (Some(user_name), Some(email)) = (global.user_name, global.email) else {
            return Ok(None);
        };
        let id = self.ids.next_id();
        let profile = IdentityProfile::new(arka_contract::IdentityProfileDto {
            id: id.clone(),
            label: "Global".into(),
            user_name,
            email: email.clone(),
            signing_key: None,
            signing_format: None,
            sign_by_default: false,
            color: stable_profile_color(&email),
        })?;
        // Se revalida bajo el lock: otro comando pudo importar o crear perfiles mientras se leía git.
        mutate(self.store.as_ref(), |current| {
            if current.imported_global() {
                return Ok((current, None));
            }
            if !current.list().is_empty() {
                return Ok((current.mark_imported(), None));
            }
            let next = current.save(profile)?.mark_imported();
            let created = next.list().into_iter().find(|p| p.id == id);
            Ok((next, created))
        })
        .await
    }
}

/// F-20.1: escribe el perfil en `git config --global` y lo marca como activo.
pub struct SetGlobalProfileHandler {
    store: Arc<ProfilesStore>,
    git: Arc<dyn IdentityConfigGateway>,
}

impl SetGlobalProfileHandler {
    pub fn new(store: Arc<ProfilesStore>, git: Arc<dyn IdentityConfigGateway>) -> Self {
        Self { store, git }
    }
}

#[async_trait]
impl Handler<SetGlobalProfile> for SetGlobalProfileHandler {
    async fn handle(&self, p: SetGlobalProfile, _ctx: &Ctx) -> AppResult<()> {
        let profiles = load(self.store.as_ref()).await?;
        let Some(profile) = profiles.get(&p.profile_id) else {
            return unknown_profile();
        };
        self.git.write_global(profile.props()).await?;
        mutate(self.store.as_ref(), |current| {
            Ok((current.set_active(&p.profile_id)?, ()))
        })
        .await
    }
}

/// F-20.1/F-20.3: importa o actualiza la identidad global sin duplicar perfiles.
pub struct SyncGlobalIdentityHandler {
    store: Arc<ProfilesStore>,
    ids: Arc<dyn IdGenerator>,
    git: Arc<dyn IdentityConfigGateway>,
}

impl SyncGlobalIdentityHandler {
    pub fn new(
        store: Arc<ProfilesStore>,
        ids: Arc<dyn IdGenerator>,
        git: Arc<dyn IdentityConfigGateway>,
    ) -> Self {
        Self { store, ids, git }
    }
}

#[async_trait]
impl Handler<SyncGlobalIdentity> for SyncGlobalIdentityHandler {
    async fn handle(&self, _p: SyncGlobalIdentity, _ctx: &Ctx) -> AppResult<SyncGlobalResultDto> {
        let global = self.git.read_global().await?;
        let (Some(user_name), Some(email)) = (
            non_empty(global.user_name.clone()),
            non_empty(global.email.clone()),
        ) else {
            return fail(
                "identity.no-global",
                "No hay una identidad global configurada en git",
            );
        };
        mutate(self.store.as_ref(), |profiles| {
            let list = profiles.list();
            // Con otro email, el mismo nombre solo identifica al perfil que ya era el global: los
            // demás son de la misma persona con otra cuenta y su email no se toca.
            let active = profiles.active_profile_id();
            let existing = list
                .iter()
                .find(|p| p.email.eq_ignore_ascii_case(&email))
                .or_else(|| {
                    list.iter().find(|p| {
                        active == Some(p.id.as_str())
                            && p.user_name.eq_ignore_ascii_case(&user_name)
                    })
                });
            let (id, label, color, created, updated) = match existing {
                Some(p) => {
                    let updated = p.user_name != user_name
                        || !p.email.eq_ignore_ascii_case(&email)
                        || p.signing_key != global.signing_key
                        || p.signing_format != global.signing_format
                        || p.sign_by_default != global.sign_by_default;
                    (p.id.clone(), p.label.clone(), p.color, false, updated)
                }
                None => (
                    self.ids.next_id(),
                    unique_label(&list, "Global"),
                    stable_profile_color(&email),
                    true,
                    false,
                ),
            };
            let profile = IdentityProfile::new(IdentityProfileDto {
                id: id.clone(),
                label,
                user_name,
                email,
                signing_key: non_empty(global.signing_key),
                signing_format: global.signing_format,
                sign_by_default: global.sign_by_default,
                color,
            })?;
            let next = profiles.save(profile)?.set_active(&id)?;
            let saved = next.get(&id).map(|p| p.props().clone()).ok_or_else(|| {
                crate::shared::DomainError::new("identity.unknown-profile", "El perfil no existe")
            })?;
            let result = SyncGlobalResultDto {
                profile: saved,
                created,
                updated,
                active_profile_id: id,
            };
            Ok((next, result))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arka_contract::*;
    use futures::executor::block_on;

    use super::*;
    use crate::identity::application::fakes::{FakeGitIdentity, SeqIds};
    use crate::identity::domain::ProfilesSnapshot;
    use crate::shared::testing::run;
    use crate::shared::{AppResult, DomainError, InMemoryDocumentStore};

    fn store() -> Arc<InMemoryDocumentStore<ProfilesSnapshot>> {
        Arc::new(InMemoryDocumentStore::new(ProfilesSnapshot::default()))
    }

    fn dto() -> IdentityProfileDto {
        IdentityProfileDto {
            id: String::new(),
            label: "Trabajo".into(),
            user_name: "Ana G.".into(),
            email: "ana@empresa.com".into(),
            signing_key: None,
            signing_format: None,
            sign_by_default: false,
            color: 2,
        }
    }

    fn save(
        store: &Arc<InMemoryDocumentStore<ProfilesSnapshot>>,
        ids: &Arc<SeqIds>,
        profile: IdentityProfileDto,
    ) -> AppResult<IdDto> {
        run(
            &SaveProfileHandler::new(store.clone(), ids.clone()),
            SaveProfile { profile },
        )
    }

    fn current(
        store: &Arc<InMemoryDocumentStore<ProfilesSnapshot>>,
        git: &Arc<FakeGitIdentity>,
        repo: &str,
    ) -> AppResult<CurrentIdentityDto> {
        run(
            &CurrentIdentityHandler::new(store.clone(), git.clone()),
            CurrentIdentity { repo: repo.into() },
        )
    }

    fn list(store: &Arc<InMemoryDocumentStore<ProfilesSnapshot>>) -> ProfilesDto {
        list_with(store, &Arc::new(FakeGitIdentity::new()))
    }

    fn list_with(
        store: &Arc<InMemoryDocumentStore<ProfilesSnapshot>>,
        git: &Arc<FakeGitIdentity>,
    ) -> ProfilesDto {
        run(
            &ListProfilesHandler::new(store.clone(), git.clone()),
            ListProfiles,
        )
        .unwrap()
    }

    fn rule(profile_id: &str, pattern: &str) -> SaveRule {
        SaveRule {
            rule: ProfileRuleDto {
                profile_id: profile_id.into(),
                kind: RuleKind::Path,
                pattern: pattern.into(),
            },
        }
    }

    #[test]
    fn f_20_2_crea_aplica_a_un_repo_y_detecta_el_perfil_activo() {
        let (s, ids, git) = (
            store(),
            Arc::new(SeqIds::default()),
            Arc::new(FakeGitIdentity::new()),
        );
        let id = save(&s, &ids, dto()).unwrap().id;
        assert_eq!(id, "p1");

        let before = current(&s, &git, "/w/api").unwrap();
        assert_eq!(before.email.as_deref(), Some("ana@personal.com"));
        assert_eq!(
            (before.scope, before.profile_id),
            (IdentityScope::Global, None)
        );

        run(
            &ApplyProfileHandler::new(s.clone(), git.clone()),
            ApplyProfile {
                repo: "/w/api".into(),
                profile_id: id.clone(),
            },
        )
        .unwrap();
        assert_eq!(git.written.lock().unwrap()[0].email, "ana@empresa.com");
        let after = current(&s, &git, "/w/api").unwrap();
        assert_eq!(after.email.as_deref(), Some("ana@empresa.com"));
        assert_eq!(after.user_name.as_deref(), Some("Ana G."));
        assert_eq!(
            (after.scope, after.profile_id),
            (IdentityScope::Local, Some(id))
        );
    }

    #[test]
    fn f_20_4_reconoce_el_perfil_sin_distinguir_mayusculas_en_el_email() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let id = save(&s, &ids, dto()).unwrap().id;
        let git = Arc::new(FakeGitIdentity::with(identity_ports::IdentityConfig {
            local: identity_ports::GitIdentity {
                user_name: Some("Ana G.".into()),
                email: Some("ANA@Empresa.com".into()),
                ..Default::default()
            },
            global: identity_ports::GitIdentity::default(),
        }));
        assert_eq!(current(&s, &git, "/r").unwrap().profile_id, Some(id));
    }

    #[test]
    fn f_20_3_sugiere_perfil_por_regla() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let id = save(&s, &ids, dto()).unwrap().id;
        run(&SaveRuleHandler::new(s.clone()), rule(&id, " /w/** ")).unwrap();
        assert_eq!(list(&s).rules[0].pattern, "/w/**");
        let r = current(&s, &Arc::new(FakeGitIdentity::new()), "/w/api").unwrap();
        assert_eq!(r.suggested_profile_id, Some(id));
    }

    #[test]
    fn f_20_1_rechaza_email_invalido() {
        let e = save(
            &store(),
            &Arc::new(SeqIds::default()),
            IdentityProfileDto {
                email: "ana@".into(),
                ..dto()
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "identity.invalid-email");
    }

    #[test]
    fn f_20_2_aplicar_un_perfil_inexistente_falla() {
        let h = ApplyProfileHandler::new(store(), Arc::new(FakeGitIdentity::new()));
        let e = run(
            &h,
            ApplyProfile {
                repo: "/r".into(),
                profile_id: "nope".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "identity.unknown-profile");
    }

    #[test]
    fn f_20_1_lista_borra_reglas_y_perfiles() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        save(&s, &ids, dto()).unwrap();
        assert_eq!(
            run(&SaveRuleHandler::new(s.clone()), rule("nope", "/x"))
                .unwrap_err()
                .code,
            "identity.unknown-profile"
        );
        assert_eq!(
            run(&SaveRuleHandler::new(s.clone()), rule("p1", "  "))
                .unwrap_err()
                .code,
            "identity.empty-pattern"
        );
        run(&SaveRuleHandler::new(s.clone()), rule("p1", "/w/**")).unwrap();
        assert_eq!(list(&s).rules.len(), 1);
        run(
            &DeleteRuleHandler::new(s.clone()),
            DeleteRule {
                kind: RuleKind::Path,
                pattern: "/w/**".into(),
            },
        )
        .unwrap();
        assert!(list(&s).rules.is_empty());
        run(
            &DeleteProfileHandler::new(s.clone()),
            DeleteProfile { id: "p1".into() },
        )
        .unwrap();
        assert!(list(&s).profiles.is_empty());
    }

    #[test]
    fn f_20_1_las_etiquetas_duplicadas_se_rechazan_y_editar_conserva_el_id() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        save(&s, &ids, dto()).unwrap();
        let e = save(
            &s,
            &ids,
            IdentityProfileDto {
                email: "otro@x.com".into(),
                ..dto()
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "identity.duplicate-label");
        let edited = save(
            &s,
            &ids,
            IdentityProfileDto {
                id: "p1".into(),
                email: "nuevo@x.com".into(),
                ..dto()
            },
        )
        .unwrap();
        assert_eq!(edited.id, "p1");
        assert_eq!(list(&s).profiles[0].email, "nuevo@x.com");
    }

    #[test]
    fn f_20_5_identidad_sin_configurar_y_errores_de_git() {
        let s = store();
        let none = Arc::new(FakeGitIdentity::with(
            identity_ports::IdentityConfig::default(),
        ));
        let r = current(&s, &none, "/r").unwrap();
        assert_eq!(
            (r.scope, r.email, r.profile_id, r.suggested_profile_id),
            (IdentityScope::None, None, None, None)
        );
        let mut broken = FakeGitIdentity::new();
        broken.read_error = Some(DomainError::new("git.failed", "x"));
        assert_eq!(
            current(&s, &Arc::new(broken), "/r").unwrap_err().code,
            "git.failed"
        );
    }

    fn auto_apply(
        store: &Arc<InMemoryDocumentStore<ProfilesSnapshot>>,
        git: &Arc<FakeGitIdentity>,
        repo: &str,
    ) -> AppResult<Option<AppliedRuleDto>> {
        run(
            &AutoApplyIdentityHandler::new(store.clone(), git.clone()),
            AutoApplyIdentity { repo: repo.into() },
        )
    }

    fn import(
        store: &Arc<InMemoryDocumentStore<ProfilesSnapshot>>,
        ids: &Arc<SeqIds>,
        git: &Arc<FakeGitIdentity>,
    ) -> AppResult<Option<IdentityProfileDto>> {
        run(
            &ImportGlobalIdentityHandler::new(store.clone(), ids.clone(), git.clone()),
            ImportGlobalIdentity,
        )
    }

    fn work_git() -> Arc<FakeGitIdentity> {
        let mut git = FakeGitIdentity::new();
        git.home = Some("/home/ana".into());
        Arc::new(git)
    }

    #[test]
    fn f_20_3_aplica_una_sola_vez_la_regla_sin_identidad_local() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let id = save(&s, &ids, dto()).unwrap().id;
        run(&SaveRuleHandler::new(s.clone()), rule(&id, "~/work/**")).unwrap();
        let git = work_git();

        let applied = auto_apply(&s, &git, "/home/ana/work/api")
            .unwrap()
            .expect("debe aplicar la regla");
        assert_eq!(
            applied,
            AppliedRuleDto {
                profile_id: id,
                label: "Trabajo".into(),
                email: "ana@empresa.com".into(),
            }
        );
        assert_eq!(git.written.lock().unwrap()[0].email, "ana@empresa.com");
        assert_eq!(
            git.config.lock().unwrap().local.email.as_deref(),
            Some("ana@empresa.com")
        );

        assert_eq!(auto_apply(&s, &git, "/home/ana/work/api").unwrap(), None);
        assert_eq!(
            git.written.lock().unwrap().len(),
            1,
            "la segunda apertura es idempotente"
        );
    }

    #[test]
    fn f_20_3_no_aplica_si_ya_hay_identidad_local_ni_sin_regla() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let id = save(&s, &ids, dto()).unwrap().id;
        run(&SaveRuleHandler::new(s.clone()), rule(&id, "~/work/**")).unwrap();

        let local = Arc::new(FakeGitIdentity::with(identity_ports::IdentityConfig {
            local: identity_ports::GitIdentity {
                user_name: Some("Otra".into()),
                email: Some("otra@personal.com".into()),
                ..Default::default()
            },
            global: identity_ports::GitIdentity::default(),
        }));
        assert_eq!(auto_apply(&s, &local, "/home/ana/work/api").unwrap(), None);
        assert!(local.written.lock().unwrap().is_empty());

        let empty = store();
        let git = work_git();
        assert_eq!(
            auto_apply(&empty, &git, "/home/ana/work/api").unwrap(),
            None
        );
        assert!(git.written.lock().unwrap().is_empty());
    }

    #[test]
    fn f_20_3_current_identity_sugiere_una_regla_con_home() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let id = save(&s, &ids, dto()).unwrap().id;
        run(&SaveRuleHandler::new(s.clone()), rule(&id, "~/work/**")).unwrap();
        let git = work_git();
        let r = current(&s, &git, "/home/ana/work/api").unwrap();
        assert_eq!(r.suggested_profile_id, Some(id));
    }

    #[test]
    fn f_20_6_importa_la_global_una_sola_vez_y_no_pisa_perfiles() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let git = Arc::new(FakeGitIdentity::new());
        let p = import(&s, &ids, &git)
            .unwrap()
            .expect("debe importar la identidad global");
        assert_eq!(
            (p.label.as_str(), p.user_name.as_str(), p.email.as_str()),
            ("Global", "Ana", "ana@personal.com")
        );
        assert!(p.color < 8);
        assert_eq!(list(&s).profiles.len(), 1);
        assert_eq!(import(&s, &ids, &git).unwrap(), None);
        assert_eq!(list(&s).profiles.len(), 1);
    }

    #[test]
    fn f_20_6_no_importa_si_ya_hay_perfiles_ni_tras_borrarlos() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        save(&s, &ids, dto()).unwrap();
        let git = Arc::new(FakeGitIdentity::new());
        assert_eq!(import(&s, &ids, &git).unwrap(), None);
        assert_eq!(list(&s).profiles[0].label, "Trabajo");

        run(
            &DeleteProfileHandler::new(s.clone()),
            DeleteProfile { id: "p1".into() },
        )
        .unwrap();
        assert_eq!(list(&s).profiles.len(), 0);
        assert_eq!(
            import(&s, &ids, &git).unwrap(),
            None,
            "la marca impide reimportar al borrar todos los perfiles"
        );
    }

    #[test]
    fn f_20_6_tolera_una_identidad_global_incompleta() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let git = Arc::new(FakeGitIdentity::with(identity_ports::IdentityConfig {
            local: identity_ports::GitIdentity::default(),
            global: identity_ports::GitIdentity {
                user_name: Some("Ana".into()),
                email: None,
                ..Default::default()
            },
        }));
        assert_eq!(import(&s, &ids, &git).unwrap(), None);
        assert!(list(&s).profiles.is_empty());
    }

    fn set_global(
        store: &Arc<InMemoryDocumentStore<ProfilesSnapshot>>,
        git: &Arc<FakeGitIdentity>,
        profile_id: &str,
    ) -> AppResult<()> {
        run(
            &SetGlobalProfileHandler::new(store.clone(), git.clone()),
            SetGlobalProfile {
                profile_id: profile_id.into(),
            },
        )
    }

    fn sync_global(
        store: &Arc<InMemoryDocumentStore<ProfilesSnapshot>>,
        ids: &Arc<SeqIds>,
        git: &Arc<FakeGitIdentity>,
    ) -> AppResult<SyncGlobalResultDto> {
        run(
            &SyncGlobalIdentityHandler::new(store.clone(), ids.clone(), git.clone()),
            SyncGlobalIdentity,
        )
    }

    #[test]
    fn f_20_1_aplicar_como_global_escribe_gitconfig_y_persiste_el_activo() {
        let (s, ids, git) = (
            store(),
            Arc::new(SeqIds::default()),
            Arc::new(FakeGitIdentity::new()),
        );
        let id = save(&s, &ids, dto()).unwrap().id;
        set_global(&s, &git, &id).unwrap();
        let written = git.global_written.lock().unwrap();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].email, "ana@empresa.com");
        assert_eq!(
            git.config.lock().unwrap().global.email.as_deref(),
            Some("ana@empresa.com")
        );
        assert_eq!(
            list_with(&s, &git).active_profile_id.as_deref(),
            Some(id.as_str())
        );
        assert_eq!(
            block_on(s.load()).unwrap().active_profile_id.as_deref(),
            Some(id.as_str())
        );
    }

    #[test]
    fn f_20_1_marcar_como_global_un_perfil_inexistente_falla_sin_escribir() {
        let git = Arc::new(FakeGitIdentity::new());
        let e = set_global(&store(), &git, "nope").unwrap_err();
        assert_eq!(e.code, "identity.unknown-profile");
        assert!(git.global_written.lock().unwrap().is_empty());
    }

    #[test]
    fn f_20_1_listar_marca_la_global_coincidente_sin_escribir() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let id = save(
            &s,
            &ids,
            IdentityProfileDto {
                label: "Personal".into(),
                user_name: "Ana".into(),
                email: "ana@personal.com".into(),
                ..dto()
            },
        )
        .unwrap()
        .id;
        let git = Arc::new(FakeGitIdentity::new());
        let dto = list_with(&s, &git);
        assert_eq!(dto.active_profile_id.as_deref(), Some(id.as_str()));
        assert_eq!(dto.global_profile_id.as_deref(), Some(id.as_str()));
        assert!(!dto.global_differs);
        assert_eq!(
            dto.global.as_ref().and_then(|g| g.email.as_deref()),
            Some("ana@personal.com")
        );
        assert_eq!(
            block_on(s.load()).unwrap().active_profile_id,
            None,
            "marcar en la lectura no debe persistir nada"
        );
        assert!(git.written.lock().unwrap().is_empty());
        assert!(git.global_written.lock().unwrap().is_empty());
    }

    #[test]
    fn f_20_1_detecta_cambios_de_la_global_fuera_de_arka() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let id = save(
            &s,
            &ids,
            IdentityProfileDto {
                label: "Trabajo".into(),
                user_name: "Ana".into(),
                email: "ana@personal.com".into(),
                ..dto()
            },
        )
        .unwrap()
        .id;
        set_global(&s, &Arc::new(FakeGitIdentity::new()), &id).unwrap();
        let git = FakeGitIdentity::new();
        git.config.lock().unwrap().global.email = Some("ana@nueva.com".into());
        let dto = list_with(&s, &Arc::new(git));
        assert!(dto.global_differs);
        assert_eq!(
            dto.global_profile_id.as_deref(),
            Some(id.as_str()),
            "se actualizaría por nombre al haber cambiado el email"
        );
        assert_eq!(dto.active_profile_id.as_deref(), Some(id.as_str()));
    }

    #[test]
    fn f_20_1_sincronizar_crea_un_perfil_y_no_duplica_al_repetir() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let git = Arc::new(FakeGitIdentity::new());
        let first = sync_global(&s, &ids, &git).unwrap();
        assert!(first.created && !first.updated);
        assert_eq!(
            (first.profile.label.as_str(), first.profile.email.as_str()),
            ("Global", "ana@personal.com")
        );
        assert_eq!(first.active_profile_id, first.profile.id);
        assert_eq!(list_with(&s, &git).profiles.len(), 1);

        let second = sync_global(&s, &ids, &git).unwrap();
        assert!(!second.created && !second.updated);
        assert_eq!(second.profile.id, first.profile.id);
        assert_eq!(list_with(&s, &git).profiles.len(), 1);
        assert_eq!(
            list_with(&s, &git).active_profile_id.as_deref(),
            Some(first.profile.id.as_str())
        );
    }

    #[test]
    fn f_20_1_sincronizar_actualiza_por_email_sin_duplicar() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let id = save(&s, &ids, dto()).unwrap().id;
        let git = FakeGitIdentity::new();
        {
            let mut config = git.config.lock().unwrap();
            config.global.user_name = Some("Ana Actualizada".into());
            config.global.email = Some("ANA@EMPRESA.COM".into());
        }
        let result = sync_global(&s, &ids, &Arc::new(git)).unwrap();
        assert!(!result.created && result.updated);
        assert_eq!(result.profile.id, id);
        assert_eq!(result.profile.label, "Trabajo");
        assert_eq!(result.profile.user_name, "Ana Actualizada");
        assert_eq!(result.profile.email, "ANA@EMPRESA.COM");
        assert_eq!(list(&s).profiles.len(), 1);
    }

    #[test]
    fn f_20_1_sincronizar_no_cambia_el_email_de_otro_perfil_con_el_mismo_nombre() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let work = save(&s, &ids, dto()).unwrap();
        let git = FakeGitIdentity::new();
        git.config.lock().unwrap().global = identity_ports::GitIdentity {
            user_name: Some("Ana G.".into()),
            email: Some("ana@personal.com".into()),
            ..Default::default()
        };
        let git = Arc::new(git);
        assert_eq!(list_with(&s, &git).global_profile_id, None);
        let result = sync_global(&s, &ids, &git).unwrap();
        assert!(result.created);
        assert_ne!(result.profile.id, work.id);
        let profiles = list(&s).profiles;
        assert_eq!(profiles.len(), 2);
        assert!(
            profiles
                .iter()
                .any(|p| p.id == work.id && p.email == dto().email)
        );
    }

    #[test]
    fn f_20_1_sincronizar_actualiza_por_nombre_el_perfil_activo_si_cambia_el_email() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let id = save(&s, &ids, dto()).unwrap().id;
        set_global(&s, &Arc::new(FakeGitIdentity::new()), &id).unwrap();
        let git = FakeGitIdentity::new();
        git.config.lock().unwrap().global = identity_ports::GitIdentity {
            user_name: Some("Ana G.".into()),
            email: Some("ana@nueva.com".into()),
            ..Default::default()
        };
        let result = sync_global(&s, &ids, &Arc::new(git)).unwrap();
        assert!(!result.created && result.updated);
        assert_eq!(result.profile.id, id);
        assert_eq!(result.profile.email, "ana@nueva.com");
        assert_eq!(list(&s).profiles.len(), 1);
    }

    #[test]
    fn f_20_1_sincronizar_exige_identidad_global_completa() {
        let (s, ids) = (store(), Arc::new(SeqIds::default()));
        let git = FakeGitIdentity::new();
        git.config.lock().unwrap().global.user_name = None;
        let e = sync_global(&s, &ids, &Arc::new(git)).unwrap_err();
        assert_eq!(e.code, "identity.no-global");
        assert!(list(&s).profiles.is_empty());
    }

    use crate::identity::application::ports as identity_ports;
}
