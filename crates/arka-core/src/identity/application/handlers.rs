//! Casos de uso de `identity` (F-20).

use std::sync::Arc;

use arka_contract::{
    AppliedRuleDto, ApplyProfile, AutoApplyIdentity, CurrentIdentity, CurrentIdentityDto,
    DeleteProfile, DeleteRule, IdDto, IdentityScope, ImportGlobalIdentity, ListProfiles,
    ProfileRuleDto, ProfilesDto, SaveProfile, SaveRule,
};
use async_trait::async_trait;

use super::ports::{IdGenerator, IdentityConfigGateway};
use crate::identity::domain::{
    IdentityProfile, IdentityProfiles, ProfilesSnapshot, stable_profile_color,
};
use crate::shared::{AppResult, Ctx, DocumentStore, Handler, fail};

/// Persistencia de perfiles y reglas.
pub type ProfilesStore = dyn DocumentStore<ProfilesSnapshot>;

async fn load(store: &ProfilesStore) -> AppResult<IdentityProfiles> {
    Ok(IdentityProfiles::from_snapshot(store.load().await?))
}

async fn persist(store: &ProfilesStore, profiles: &IdentityProfiles) -> AppResult<()> {
    store.save(&profiles.to_snapshot()).await
}

fn unknown_profile<T>() -> AppResult<T> {
    fail("identity.unknown-profile", "El perfil no existe")
}

fn has_value(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(|v| !v.is_empty())
}

// ─────────────── Queries ───────────────

/// F-20.1: perfiles y reglas.
pub struct ListProfilesHandler {
    store: Arc<ProfilesStore>,
}

impl ListProfilesHandler {
    pub fn new(store: Arc<ProfilesStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<ListProfiles> for ListProfilesHandler {
    async fn handle(&self, _p: ListProfiles, _ctx: &Ctx) -> AppResult<ProfilesDto> {
        let p = load(self.store.as_ref()).await?;
        Ok(ProfilesDto {
            profiles: p.list(),
            rules: p.rules().to_vec(),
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
        let next = load(self.store.as_ref()).await?.save(profile)?;
        persist(self.store.as_ref(), &next).await?;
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
        let next = load(self.store.as_ref()).await?.remove(&p.id);
        persist(self.store.as_ref(), &next).await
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
        let profiles = load(self.store.as_ref()).await?;
        if profiles.get(&p.rule.profile_id).is_none() {
            return unknown_profile();
        }
        let pattern = p.rule.pattern.trim();
        if pattern.is_empty() {
            return fail("identity.empty-pattern", "Escribe un patrón");
        }
        let next = profiles.add_rule(ProfileRuleDto {
            pattern: pattern.to_string(),
            ..p.rule
        });
        persist(self.store.as_ref(), &next).await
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
        let next = load(self.store.as_ref())
            .await?
            .remove_rule(p.kind, &p.pattern);
        persist(self.store.as_ref(), &next).await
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
            persist(self.store.as_ref(), &profiles.mark_imported()).await?;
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
        let next = profiles.save(profile)?.mark_imported();
        persist(self.store.as_ref(), &next).await?;
        Ok(next.list().into_iter().find(|p| p.id == id))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arka_contract::*;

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
        run(&ListProfilesHandler::new(store.clone()), ListProfiles).unwrap()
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
            },
        }));
        assert_eq!(import(&s, &ids, &git).unwrap(), None);
        assert!(list(&s).profiles.is_empty());
    }

    use crate::identity::application::ports as identity_ports;
}
