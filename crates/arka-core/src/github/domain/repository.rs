//! F-01.3/F-13.6: repositorios remotos de GitHub y validación de su creación.

use crate::shared::{AppResult, fail};

/// Repositorio que ya existe en GitHub y puede clonarse (F-01.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteRepository {
    pub name: String,
    pub name_with_owner: String,
    pub owner: String,
    pub description: Option<String>,
    /// URL web (`https://github.com/owner/repo`).
    pub url: String,
    /// URL de clonado (`sshUrl` si `gh` la ofrece; si no, la web).
    pub clone_url: String,
    pub is_private: bool,
    pub updated_at: String,
    pub language: Option<String>,
}

/// Visibilidad del repositorio remoto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepositoryVisibility {
    Public,
    Private,
}

impl RepositoryVisibility {
    pub fn flag(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Public => "Público",
            Self::Private => "Privado",
        }
    }
}

/// Datos validados para `gh repo create`.
///
/// Si `local_path` está presente se publica ese repositorio y se hace push con el `GitRunner`
/// configurado (respeta la ruta de git de Ajustes). Sin ruta local se crea un repositorio vacío.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateRepositoryOptions {
    /// Vacío = usuario autenticado; con valor, usuario u organización.
    pub owner: String,
    pub name: String,
    pub description: String,
    pub visibility: RepositoryVisibility,
    pub with_readme: bool,
    pub local_path: Option<String>,
    pub push: bool,
}

/// Resultado de crear el repositorio remoto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedRepository {
    pub name_with_owner: String,
    pub url: String,
    pub pushed: bool,
}

impl CreateRepositoryOptions {
    #[allow(clippy::too_many_arguments)]
    pub fn validated(
        owner: &str,
        name: &str,
        description: &str,
        private: bool,
        with_readme: bool,
        local_path: Option<&str>,
        push: bool,
    ) -> AppResult<Self> {
        let owner = owner.trim();
        if !owner.is_empty() && !repository_owner_ok(owner) {
            return fail(
                "gh.invalid-owner",
                "El propietario no es válido: usa un usuario u organización de GitHub",
            );
        }
        let name = name.trim();
        if !repository_name_ok(name) {
            return fail(
                "gh.invalid-repository-name",
                "El nombre solo admite letras, números, punto, guion y guion bajo (máx. 100)",
            );
        }
        let description = description.trim();
        if description.chars().count() > 350 {
            return fail(
                "gh.description-too-long",
                "La descripción no puede superar los 350 caracteres",
            );
        }
        let local_path = local_path.map(str::trim).filter(|p| !p.is_empty());
        Ok(Self {
            owner: owner.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            visibility: if private {
                RepositoryVisibility::Private
            } else {
                RepositoryVisibility::Public
            },
            with_readme,
            local_path: local_path.map(str::to_string),
            push: push && local_path.is_some(),
        })
    }

    pub fn name_with_owner(&self) -> String {
        if self.owner.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.owner, self.name)
        }
    }
}

/// Reglas de GitHub para el nombre de un repositorio.
pub fn repository_name_ok(name: &str) -> bool {
    let len = name.chars().count();
    (1..=100).contains(&len)
        && !name.starts_with(['.', '-'])
        && !name.ends_with('.')
        && !name.contains("..")
        && !name.eq_ignore_ascii_case(".git")
        && !name.to_ascii_lowercase().ends_with(".git")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Reglas de GitHub para un usuario u organización.
pub fn repository_owner_ok(owner: &str) -> bool {
    let len = owner.chars().count();
    (1..=39).contains(&len)
        && !owner.starts_with('-')
        && !owner.ends_with('-')
        && !owner.contains("--")
        && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_01_3_valida_nombre_owner_descripcion_y_normaliza_la_ruta_local() {
        let options = CreateRepositoryOptions::validated(
            " Arka-Labs ",
            " arka-git ",
            " Cliente git ",
            true,
            true,
            Some(" /tmp/arka "),
            true,
        )
        .unwrap();
        assert_eq!(options.owner, "Arka-Labs");
        assert_eq!(options.name, "arka-git");
        assert_eq!(options.description, "Cliente git");
        assert_eq!(options.visibility, RepositoryVisibility::Private);
        assert_eq!(options.local_path.as_deref(), Some("/tmp/arka"));
        assert!(options.push);
        assert_eq!(options.name_with_owner(), "Arka-Labs/arka-git");

        let empty =
            CreateRepositoryOptions::validated("", "demo", "", false, false, Some("   "), true)
                .unwrap();
        assert_eq!(empty.name_with_owner(), "demo");
        assert_eq!(empty.visibility, RepositoryVisibility::Public);
        assert_eq!(empty.local_path, None);
        assert!(!empty.push, "sin ruta local no hay push");

        let long = "x".repeat(351);
        let cases = [
            ("es un nombre", "repo", "", "gh.invalid-owner"),
            ("", "repo.git", "", "gh.invalid-repository-name"),
            ("", "-repo", "", "gh.invalid-repository-name"),
            ("", "repo..x", "", "gh.invalid-repository-name"),
            ("", "", "", "gh.invalid-repository-name"),
            ("owner", "repo", long.as_str(), "gh.description-too-long"),
        ];
        for (owner, name, description, code) in cases {
            let e = CreateRepositoryOptions::validated(
                owner,
                name,
                description,
                false,
                false,
                None,
                false,
            )
            .unwrap_err();
            assert_eq!(e.code, code, "{owner} {name}");
        }
    }

    #[test]
    fn f_01_3_las_reglas_de_github_son_estables() {
        let hundred = "x".repeat(100);
        for name in ["repo", "arka-git", "a_b.c", "R2D2", hundred.as_str()] {
            assert!(repository_name_ok(name), "{name}");
        }
        for name in [
            "",
            "-repo",
            ".repo",
            "repo.",
            "repo.git",
            "a..b",
            "repo name",
            "ñ",
        ] {
            assert!(!repository_name_ok(name), "{name}");
        }
        for owner in ["monalisa", "Arka-Labs", "a1"] {
            assert!(repository_owner_ok(owner), "{owner}");
        }
        for owner in ["", "-a", "a-", "a--b", "a b", "a/b"] {
            assert!(!repository_owner_ok(owner), "{owner}");
        }
    }
}
