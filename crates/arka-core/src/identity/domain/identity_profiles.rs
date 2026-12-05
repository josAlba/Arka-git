//! Value objects y agregado de perfiles de identidad (F-20).

use arka_contract::{IdentityProfileDto, ProfileRuleDto, RuleKind};
use serde::{Deserialize, Serialize};

use super::matching::{expand_home, glob_match, normalize_remote};
use crate::shared::{AppResult, fail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailAddress(String);

impl EmailAddress {
    /// Equivale a `^[^\s@]+@[^\s@]+\.[^\s@]{2,}$`.
    pub fn new(raw: &str) -> AppResult<Self> {
        let v = raw.trim();
        if is_email(v) {
            Ok(Self(v.to_string()))
        } else {
            fail("identity.invalid-email", "Introduce un email válido")
        }
    }

    pub fn value(&self) -> &str {
        &self.0
    }
}

fn is_email(v: &str) -> bool {
    if v.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = v.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.contains('@') {
        return false;
    }
    // Algún punto con al menos un carácter delante y dos detrás.
    let chars: Vec<char> = domain.chars().collect();
    chars
        .iter()
        .enumerate()
        .any(|(i, c)| *c == '.' && i >= 1 && chars.len() - i > 2)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityProfile(IdentityProfileDto);

impl IdentityProfile {
    pub fn new(p: IdentityProfileDto) -> AppResult<Self> {
        let label = p.label.trim();
        if label.is_empty() {
            return fail("identity.empty-label", "Pon un nombre al perfil");
        }
        let user_name = p.user_name.trim();
        if user_name.is_empty() {
            return fail(
                "identity.empty-name",
                "El nombre de autor no puede estar vacío",
            );
        }
        let email = EmailAddress::new(&p.email)?;
        let signing_key = p
            .signing_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_string);
        if signing_key.is_some() && p.signing_format.is_none() {
            return fail(
                "identity.signing-format-required",
                "Indica si la clave de firma es GPG o SSH",
            );
        }
        Ok(Self(IdentityProfileDto {
            label: label.to_string(),
            user_name: user_name.to_string(),
            email: email.value().to_string(),
            signing_format: signing_key.as_ref().and(p.signing_format),
            signing_key,
            ..p
        }))
    }

    pub fn id(&self) -> &str {
        &self.0.id
    }

    pub fn email(&self) -> &str {
        &self.0.email
    }

    pub fn props(&self) -> &IdentityProfileDto {
        &self.0
    }
}

/// Documento persistido (JSON camelCase, compatible con la versión TypeScript).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesSnapshot {
    #[serde(default)]
    pub profiles: Vec<IdentityProfileDto>,
    #[serde(default)]
    pub rules: Vec<ProfileRuleDto>,
    /// F-20.6: marca de importación para no repetirla aunque se borren los perfiles.
    #[serde(default, rename = "importedGlobal")]
    pub imported_global: bool,
    /// F-20.1: perfil cuya identidad se escribió en `git config --global`.
    #[serde(default, rename = "activeProfileId")]
    pub active_profile_id: Option<String>,
}

/// Color estable (0..8) para un perfil importado o creado sin color explícito.
pub fn stable_profile_color(seed: &str) -> u8 {
    let mut h: u32 = 0;
    for c in seed.chars() {
        h = h.wrapping_mul(31).wrapping_add(u32::from(c));
    }
    (h % 8) as u8
}

/// Agregado inmutable: perfiles con etiqueta única y reglas que siempre apuntan a un perfil existente.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdentityProfiles {
    profiles: Vec<IdentityProfile>,
    rules: Vec<ProfileRuleDto>,
    imported_global: bool,
    active_profile_id: Option<String>,
}

fn same_rule(r: &ProfileRuleDto, kind: RuleKind, pattern: &str) -> bool {
    r.kind == kind && r.pattern == pattern
}

impl IdentityProfiles {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Reconstruye descartando perfiles inválidos y reglas huérfanas.
    pub fn from_snapshot(s: ProfilesSnapshot) -> Self {
        let profiles: Vec<IdentityProfile> = s
            .profiles
            .into_iter()
            .filter_map(|p| IdentityProfile::new(p).ok())
            .collect();
        let rules = s
            .rules
            .into_iter()
            .filter(|r| profiles.iter().any(|p| p.id() == r.profile_id))
            .collect();
        let active_profile_id = s
            .active_profile_id
            .filter(|id| profiles.iter().any(|p| p.id() == id));
        Self {
            profiles,
            rules,
            imported_global: s.imported_global,
            active_profile_id,
        }
    }

    pub fn to_snapshot(&self) -> ProfilesSnapshot {
        ProfilesSnapshot {
            profiles: self.list(),
            rules: self.rules.clone(),
            imported_global: self.imported_global,
            active_profile_id: self.active_profile_id.clone(),
        }
    }

    pub fn imported_global(&self) -> bool {
        self.imported_global
    }

    pub fn active_profile_id(&self) -> Option<&str> {
        self.active_profile_id.as_deref()
    }

    pub fn active(&self) -> Option<&IdentityProfile> {
        self.active_profile_id
            .as_deref()
            .and_then(|id| self.get(id))
    }

    /// F-20.1: marca un perfil existente como activo para la identidad global.
    pub fn set_active(&self, id: &str) -> AppResult<Self> {
        if self.get(id).is_none() {
            return fail("identity.unknown-profile", "El perfil no existe");
        }
        Ok(Self {
            profiles: self.profiles.clone(),
            rules: self.rules.clone(),
            imported_global: self.imported_global,
            active_profile_id: Some(id.to_string()),
        })
    }

    /// F-20.6: marca que la identidad global ya se intentó importar.
    pub fn mark_imported(&self) -> Self {
        Self {
            profiles: self.profiles.clone(),
            rules: self.rules.clone(),
            imported_global: true,
            active_profile_id: self.active_profile_id.clone(),
        }
    }

    pub fn list(&self) -> Vec<IdentityProfileDto> {
        self.profiles.iter().map(|p| p.props().clone()).collect()
    }

    pub fn rules(&self) -> &[ProfileRuleDto] {
        &self.rules
    }

    pub fn get(&self, id: &str) -> Option<&IdentityProfile> {
        self.profiles.iter().find(|p| p.id() == id)
    }

    /// Crea o actualiza (por id) un perfil; la etiqueta es única sin distinguir mayúsculas.
    pub fn save(&self, profile: IdentityProfile) -> AppResult<Self> {
        let label = profile.props().label.to_lowercase();
        if let Some(clash) = self
            .profiles
            .iter()
            .find(|p| p.id() != profile.id() && p.props().label.to_lowercase() == label)
        {
            return fail(
                "identity.duplicate-label",
                format!("Ya existe un perfil llamado \"{}\"", clash.props().label),
            );
        }
        let mut profiles = self.profiles.clone();
        match profiles.iter_mut().find(|p| p.id() == profile.id()) {
            Some(existing) => *existing = profile,
            None => profiles.push(profile),
        }
        Ok(Self {
            profiles,
            rules: self.rules.clone(),
            imported_global: self.imported_global,
            active_profile_id: self.active_profile_id.clone(),
        })
    }

    /// Borra el perfil y sus reglas; si era el activo, deja de haberlo.
    pub fn remove(&self, id: &str) -> Self {
        Self {
            profiles: self
                .profiles
                .iter()
                .filter(|p| p.id() != id)
                .cloned()
                .collect(),
            rules: self
                .rules
                .iter()
                .filter(|r| r.profile_id != id)
                .cloned()
                .collect(),
            imported_global: self.imported_global,
            active_profile_id: self.active_profile_id.clone().filter(|active| active != id),
        }
    }

    /// Añade una regla (sustituye la que tenga el mismo tipo y patrón).
    pub fn add_rule(&self, rule: ProfileRuleDto) -> Self {
        let mut next = self.remove_rule(rule.kind, &rule.pattern);
        next.rules.push(rule);
        next
    }

    pub fn remove_rule(&self, kind: RuleKind, pattern: &str) -> Self {
        Self {
            profiles: self.profiles.clone(),
            rules: self
                .rules
                .iter()
                .filter(|r| !same_rule(r, kind, pattern))
                .cloned()
                .collect(),
            imported_global: self.imported_global,
            active_profile_id: self.active_profile_id.clone(),
        }
    }

    /// Perfil aplicable: reglas de remoto antes que de ruta; dentro de cada tipo, gana el patrón más largo.
    pub fn resolve_for(&self, path: &str, remotes: &[String]) -> Option<&IdentityProfile> {
        self.resolve_for_with_home(path, remotes, None)
    }

    /// Igual que [`Self::resolve_for`], expandiendo `~` en las reglas de ruta con el home indicado.
    pub fn resolve_for_with_home(
        &self,
        path: &str,
        remotes: &[String],
        home: Option<&str>,
    ) -> Option<&IdentityProfile> {
        let remotes: Vec<String> = remotes.iter().map(|r| normalize_remote(r)).collect();
        let rank = |k: RuleKind| match k {
            RuleKind::Remote => 0,
            RuleKind::Path => 1,
        };
        let mut candidates: Vec<(&ProfileRuleDto, usize)> = self
            .rules
            .iter()
            .filter_map(|r| {
                let pattern = expand_home(&r.pattern, home);
                let matches = match r.kind {
                    RuleKind::Path => glob_match(&pattern, path),
                    RuleKind::Remote => remotes.iter().any(|rm| glob_match(&pattern, rm)),
                };
                matches.then(|| (r, pattern.chars().count()))
            })
            .collect();
        candidates.sort_by(|a, b| {
            rank(a.0.kind)
                .cmp(&rank(b.0.kind))
                .then_with(|| b.1.cmp(&a.1))
        });
        candidates
            .first()
            .and_then(|(winner, _)| self.get(&winner.profile_id))
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::SigningFormat;

    use super::*;

    fn dto(id: &str, label: &str, email: &str) -> IdentityProfileDto {
        IdentityProfileDto {
            id: id.into(),
            label: label.into(),
            user_name: "Ana".into(),
            email: email.into(),
            signing_key: None,
            signing_format: None,
            sign_by_default: false,
            color: 0,
        }
    }

    fn profile(id: &str, email: &str) -> IdentityProfile {
        IdentityProfile::new(dto(id, id, email)).unwrap()
    }

    fn rule(profile_id: &str, kind: RuleKind, pattern: &str) -> ProfileRuleDto {
        ProfileRuleDto {
            profile_id: profile_id.into(),
            kind,
            pattern: pattern.into(),
        }
    }

    #[test]
    fn f_20_1_email_acepta_direcciones_validas() {
        for e in ["ana@x.com", "a.b+c@sub.dominio.es", " ana@x.co "] {
            assert!(EmailAddress::new(e).is_ok(), "{e}");
        }
        assert_eq!(EmailAddress::new(" ana@x.co ").unwrap().value(), "ana@x.co");
    }

    #[test]
    fn f_20_1_email_rechaza_direcciones_invalidas() {
        for e in [
            "",
            "ana@",
            "@x.com",
            "ana x@y.com",
            "ana@x",
            "ana@x.c",
            "a@b@c.com",
            "ana@.com",
        ] {
            let err = EmailAddress::new(e).expect_err(e);
            assert_eq!(err.code, "identity.invalid-email", "{e}");
            assert_eq!(err.message, "Introduce un email válido");
        }
    }

    #[test]
    fn f_20_1_el_perfil_exige_etiqueta_y_nombre() {
        assert_eq!(
            IdentityProfile::new(dto("1", " ", "a@b.co"))
                .unwrap_err()
                .code,
            "identity.empty-label"
        );
        let sin_nombre = IdentityProfileDto {
            user_name: " ".into(),
            ..dto("1", "L", "a@b.co")
        };
        assert_eq!(
            IdentityProfile::new(sin_nombre).unwrap_err().code,
            "identity.empty-name"
        );
    }

    #[test]
    fn f_20_1_el_perfil_exige_formato_si_hay_clave_de_firma() {
        let p = IdentityProfileDto {
            signing_key: Some("ABC".into()),
            sign_by_default: true,
            ..dto("1", "L", "a@b.co")
        };
        assert_eq!(
            IdentityProfile::new(p).unwrap_err().code,
            "identity.signing-format-required"
        );
    }

    #[test]
    fn f_20_1_el_perfil_normaliza_sus_campos() {
        let p = IdentityProfileDto {
            label: " Trabajo ".into(),
            user_name: " Ana ".into(),
            email: " a@b.co ".into(),
            signing_key: Some("  ".into()),
            signing_format: Some(SigningFormat::Ssh),
            ..dto("1", "", "")
        };
        let p = IdentityProfile::new(p).unwrap();
        let props = p.props();
        assert_eq!(
            (props.label.as_str(), props.user_name.as_str(), p.email()),
            ("Trabajo", "Ana", "a@b.co")
        );
        assert_eq!(
            (props.signing_key.clone(), props.signing_format),
            (None, None)
        );
        let firmado = IdentityProfileDto {
            signing_key: Some(" K ".into()),
            signing_format: Some(SigningFormat::Gpg),
            ..dto("2", "L", "a@b.co")
        };
        let firmado = IdentityProfile::new(firmado).unwrap();
        assert_eq!(firmado.props().signing_key.as_deref(), Some("K"));
        assert_eq!(firmado.props().signing_format, Some(SigningFormat::Gpg));
    }

    #[test]
    fn f_20_1_las_etiquetas_son_unicas_sin_distinguir_mayusculas() {
        let set = IdentityProfiles::empty()
            .save(IdentityProfile::new(dto("work", "Trabajo", "a@empresa.com")).unwrap())
            .unwrap();
        let dup = IdentityProfile::new(dto("otro", "trabajo", "b@c.co")).unwrap();
        let e = set.save(dup).unwrap_err();
        assert_eq!(e.code, "identity.duplicate-label");
        assert_eq!(e.message, "Ya existe un perfil llamado \"Trabajo\"");
    }

    #[test]
    fn f_20_1_save_actualiza_un_perfil_existente_por_id() {
        let a = IdentityProfiles::empty()
            .save(profile("p1", "a@x.com"))
            .unwrap();
        let b = a.save(profile("p1", "nuevo@x.com")).unwrap();
        assert_eq!(b.list().len(), 1);
        assert_eq!(b.list()[0].email, "nuevo@x.com");
        assert_eq!(b.get("p1").unwrap().id(), "p1");
    }

    #[test]
    fn f_20_snapshot_descarta_perfiles_invalidos_y_reglas_huerfanas() {
        let snap = ProfilesSnapshot {
            profiles: vec![dto("ok", "Ok", "a@x.com"), dto("bad", "Bad", "nope")],
            rules: vec![
                rule("ok", RuleKind::Path, "/a/**"),
                rule("bad", RuleKind::Path, "/b/**"),
            ],
            ..Default::default()
        };
        let p = IdentityProfiles::from_snapshot(snap);
        assert_eq!(p.list().len(), 1);
        assert_eq!(p.rules(), [rule("ok", RuleKind::Path, "/a/**")]);
        let json = serde_json::to_value(p.to_snapshot()).unwrap();
        assert_eq!(json["profiles"][0]["userName"], "Ana");
        assert_eq!(json["rules"][0]["profileId"], "ok");
        assert!(!json["importedGlobal"].as_bool().unwrap_or(true));
        assert_eq!(
            IdentityProfiles::from_snapshot(serde_json::from_str("{}").unwrap()),
            IdentityProfiles::empty()
        );
    }

    #[test]
    fn f_20_6_la_marca_de_importacion_sobrevive_al_snapshot() {
        let p = IdentityProfiles::empty().mark_imported();
        assert!(p.imported_global());
        let json = serde_json::to_value(p.to_snapshot()).unwrap();
        assert_eq!(json["importedGlobal"], true);
        let restored = IdentityProfiles::from_snapshot(serde_json::from_value(json).unwrap());
        assert!(restored.imported_global());
        let legacy: ProfilesSnapshot =
            serde_json::from_str(r#"{"profiles":[],"rules":[]}"#).unwrap();
        assert!(!IdentityProfiles::from_snapshot(legacy).imported_global());
    }

    #[test]
    fn f_20_1_el_perfil_activo_se_persiste_y_es_compatible_con_json_antiguo() {
        let s = IdentityProfiles::empty()
            .save(profile("work", "a@empresa.com"))
            .unwrap()
            .save(profile("oss", "a@personal.com"))
            .unwrap()
            .set_active("oss")
            .unwrap();
        assert_eq!(s.active_profile_id(), Some("oss"));
        assert_eq!(s.active().map(IdentityProfile::id), Some("oss"));
        let json = serde_json::to_value(s.to_snapshot()).unwrap();
        assert_eq!(json["activeProfileId"], "oss");
        let restored = IdentityProfiles::from_snapshot(serde_json::from_value(json).unwrap());
        assert_eq!(restored.active_profile_id(), Some("oss"));

        let legacy: ProfilesSnapshot =
            serde_json::from_str(r#"{"profiles":[],"rules":[]}"#).unwrap();
        assert_eq!(legacy.active_profile_id, None);
    }

    #[test]
    fn f_20_1_activar_un_perfil_inexistente_falla_y_borrarlo_limpia_el_activo() {
        let s = IdentityProfiles::empty()
            .save(profile("work", "a@empresa.com"))
            .unwrap()
            .set_active("work")
            .unwrap();
        assert_eq!(
            s.set_active("nope").unwrap_err().code,
            "identity.unknown-profile"
        );
        assert_eq!(s.remove("work").active_profile_id(), None);

        let invalid = ProfilesSnapshot {
            profiles: vec![dto("ok", "Ok", "a@x.com")],
            active_profile_id: Some("fuera".into()),
            ..Default::default()
        };
        assert_eq!(
            IdentityProfiles::from_snapshot(invalid).active_profile_id(),
            None,
            "un id activo huérfano se descarta al cargar"
        );
    }

    #[test]
    fn f_20_1_guardar_una_regla_conserva_el_perfil_activo() {
        let s = IdentityProfiles::empty()
            .save(profile("work", "a@empresa.com"))
            .unwrap()
            .set_active("work")
            .unwrap()
            .add_rule(rule("work", RuleKind::Path, "/w/**"))
            .remove_rule(RuleKind::Path, "/w/**");
        assert_eq!(s.active_profile_id(), Some("work"));
    }

    fn build() -> IdentityProfiles {
        let mut s = IdentityProfiles::empty();
        for p in [
            profile("work", "a@empresa.com"),
            profile("oss", "a@personal.com"),
            profile("client", "a@cliente.com"),
        ] {
            s = s.save(p).unwrap();
        }
        s.add_rule(rule("work", RuleKind::Path, "/Users/ana/work/**"))
            .add_rule(rule("client", RuleKind::Path, "/Users/ana/work/cliente/**"))
            .add_rule(rule("oss", RuleKind::Remote, "github.com/ana/*"))
    }

    fn resolved(s: &IdentityProfiles, path: &str, remotes: &[&str]) -> Option<String> {
        let remotes: Vec<String> = remotes.iter().map(|r| r.to_string()).collect();
        s.resolve_for(path, &remotes).map(|p| p.id().to_string())
    }

    #[test]
    fn f_20_3_gana_el_patron_de_ruta_mas_especifico() {
        assert_eq!(
            resolved(&build(), "/Users/ana/work/cliente/api", &[]).as_deref(),
            Some("client")
        );
        assert_eq!(
            resolved(&build(), "/Users/ana/work/web", &[]).as_deref(),
            Some("work")
        );
    }

    #[test]
    fn f_20_3_las_reglas_de_remoto_tienen_prioridad_sobre_las_de_ruta() {
        assert_eq!(
            resolved(
                &build(),
                "/Users/ana/work/web",
                &["git@github.com:ana/lib.git"]
            )
            .as_deref(),
            Some("oss")
        );
    }

    #[test]
    fn f_20_3_devuelve_none_si_nada_coincide() {
        assert_eq!(resolved(&build(), "/tmp/x", &[]), None);
    }

    #[test]
    fn f_20_3_resuelve_reglas_con_home_expandido() {
        let s = build().add_rule(rule("work", RuleKind::Path, "~/work/**"));
        let remotes: Vec<String> = vec![];
        assert_eq!(
            s.resolve_for_with_home("/home/ana/work/api", &remotes, Some("/home/ana"))
                .map(|p| p.id().to_string())
                .as_deref(),
            Some("work")
        );
        assert_eq!(
            s.resolve_for_with_home("/home/ana/work/api", &remotes, None),
            None,
            "sin home no se puede resolver ~"
        );
    }

    #[test]
    fn f_20_6_el_color_del_perfil_importado_es_estable() {
        let a = stable_profile_color("ana@empresa.com");
        assert_eq!(a, stable_profile_color("ana@empresa.com"));
        assert!(a < 8);
        assert_eq!(stable_profile_color("ana@empresa.com"), 0);
    }

    #[test]
    fn f_20_3_add_rule_reemplaza_la_del_mismo_tipo_y_patron() {
        let s = build().add_rule(rule("oss", RuleKind::Path, "/Users/ana/work/**"));
        assert_eq!(s.rules().len(), 3);
        assert_eq!(
            resolved(&s, "/Users/ana/work/web", &[]).as_deref(),
            Some("oss")
        );
        assert_eq!(
            s.remove_rule(RuleKind::Path, "/Users/ana/work/**")
                .rules()
                .len(),
            2
        );
    }

    #[test]
    fn f_20_1_borrar_un_perfil_elimina_sus_reglas() {
        let s = build().remove("work");
        assert!(s.rules().iter().all(|r| r.profile_id != "work"));
        assert!(s.get("work").is_none());
    }
}
