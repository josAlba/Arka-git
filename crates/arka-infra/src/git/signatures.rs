//! F-31: verificación de firmas GPG/SSH con la CLI de git y lectura de las claves de confianza.
//!
//! El estado se pide con `%G?` en lotes (`git log --no-walk`), nunca dentro del `git log` del
//! grafo: cada commit firmado lanza `gpg`/`ssh-keygen` (~15 ms) y el historial se volvería lento.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use arka_core::shared::AppResult;
use arka_core::version_control::application::ports::{
    AnnotatedTag, SignatureEnv, SignatureGateway,
};
use arka_core::version_control::domain::SIGNATURE_LOG_FORMAT;
use async_trait::async_trait;

use super::runner::{GitOptions, GitRunner};
use crate::git_args;
use crate::process::{self, RunOptions};

/// Formato de `for-each-ref` para los tags: tipo, nombre, objeto y bloque de firma.
const TAG_FORMAT: &str =
    "%(objecttype)%1f%(refname:strip=2)%1f%(objectname)%1f%(contents:signature)%1e";

/// Interpreta la salida de `for-each-ref` con [`TAG_FORMAT`]: solo los tags anotados.
pub fn parse_annotated_tags(stdout: &str) -> Vec<AnnotatedTag> {
    stdout
        .split('\x1e')
        .filter_map(|record| {
            let record = record.trim_start_matches(['\n', '\r']);
            let mut f = record.splitn(4, '\x1f');
            let kind = f.next()?;
            let name = f.next()?.trim();
            let object = f.next()?.trim();
            let signature = f.next().unwrap_or_default();
            (kind == "tag" && !name.is_empty()).then(|| AnnotatedTag {
                name: name.to_string(),
                object: object.to_string(),
                signed: !signature.trim().is_empty(),
            })
        })
        .collect()
}

/// `GNUPGHOME` efectivo: el de Ajustes, el del entorno o el de la plataforma.
fn effective_gnupg_home(env: &SignatureEnv) -> Option<PathBuf> {
    if let Some(home) = env.gnupg_home.as_deref().filter(|h| !h.trim().is_empty()) {
        return Some(PathBuf::from(home));
    }
    if let Some(home) = std::env::var_os("GNUPGHOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(home));
    }
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("gnupg"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".gnupg"))
}

/// Fecha de modificación (en segundos) o `-` si no existe: forma parte del token de confianza.
fn mtime(path: &Path) -> String {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or_else(|| "-".into(), |d| d.as_millis().to_string())
}

#[derive(Clone)]
pub struct GitSignatures {
    git: GitRunner,
    gpg_program: String,
}

impl GitSignatures {
    pub fn new(git: GitRunner) -> Self {
        Self {
            git,
            gpg_program: "gpg".into(),
        }
    }

    /// Binario de `gpg` para listar claves (por defecto, `gpg` del `PATH`).
    pub fn with_gpg_program(mut self, program: impl Into<String>) -> Self {
        self.gpg_program = program.into();
        self
    }

    fn options(env: &SignatureEnv) -> GitOptions {
        GitOptions {
            env: env
                .gnupg_home
                .as_ref()
                .filter(|h| !h.trim().is_empty())
                .map(|h| vec![("GNUPGHOME".to_string(), h.clone())])
                .unwrap_or_default(),
            ..Default::default()
        }
    }

    /// Ejecuta un `verify-*` y devuelve stdout y stderr juntos, sea cual sea el código.
    async fn verify(&self, repo: &str, args: Vec<String>, env: &SignatureEnv) -> String {
        let out = self
            .git
            .run_raw(Some(repo), &args, &Self::options(env))
            .await;
        format!("{}\n{}", out.stdout, out.stderr)
    }

    async fn config(&self, repo: Option<&str>, args: Vec<String>) -> Option<String> {
        let opts = GitOptions {
            ok_codes: Some(vec![0, 1]),
            ..Default::default()
        };
        self.git
            .exec_with(repo, &args, &opts)
            .await
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    async fn allowed_signers_path(&self, repo: Option<&str>) -> Option<String> {
        self.config(
            repo,
            git_args!["config", "--path", "--get", "gpg.ssh.allowedSignersFile"],
        )
        .await
    }
}

#[async_trait]
impl SignatureGateway for GitSignatures {
    async fn trust_token(&self, repo: Option<&str>, env: &SignatureEnv) -> String {
        // Toda la configuración `gpg.*` (formato, programa, minTrustLevel, allowedSignersFile…)
        // y la fecha de los archivos del llavero: si algo cambia, se vuelve a verificar.
        let config = self
            .config(repo, git_args!["config", "--get-regexp", "^gpg\\."])
            .await
            .unwrap_or_default();
        let home = effective_gnupg_home(env);
        let mut token = format!(
            "{}|{config}",
            home.as_deref()
                .map(Path::to_string_lossy)
                .unwrap_or_default()
        );
        if let Some(home) = &home {
            for file in ["pubring.kbx", "pubring.gpg", "trustdb.gpg"] {
                token.push('|');
                token.push_str(&mtime(&home.join(file)));
            }
        }
        if let Some(allowed) = self.allowed_signers_path(repo).await {
            token.push('|');
            token.push_str(&mtime(Path::new(&allowed)));
        }
        token
    }

    async fn signature_log(
        &self,
        repo: &str,
        hashes: &[String],
        env: &SignatureEnv,
    ) -> AppResult<String> {
        let opts = Self::options(env);
        let args = |hashes: &[String]| {
            let mut args = git_args![
                "log",
                "--no-walk=unsorted",
                format!("--format={SIGNATURE_LOG_FORMAT}")
            ];
            args.extend(hashes.iter().cloned());
            args.push("--".into());
            args
        };
        match self.git.exec_with(Some(repo), &args(hashes), &opts).await {
            Ok(out) => Ok(out),
            // Un hash desconocido hace fallar el lote entero: se reintenta uno a uno y se omiten
            // los que no existen (p. ej. tras un rebase mientras la UI pedía el lote).
            Err(e) if hashes.len() > 1 => {
                let mut out = String::new();
                for hash in hashes {
                    if let Ok(chunk) = self
                        .git
                        .exec_with(Some(repo), &args(std::slice::from_ref(hash)), &opts)
                        .await
                    {
                        out.push_str(&chunk);
                    }
                }
                if out.is_empty() { Err(e) } else { Ok(out) }
            }
            Err(e) => Err(e),
        }
    }

    async fn verify_commit(&self, repo: &str, hash: &str, env: &SignatureEnv) -> AppResult<String> {
        Ok(self
            .verify(repo, git_args!["verify-commit", "--raw", hash], env)
            .await)
    }

    async fn annotated_tags(&self, repo: &str) -> AppResult<Vec<AnnotatedTag>> {
        let out = self
            .git
            .exec(
                repo,
                &git_args![
                    "for-each-ref",
                    format!("--format={TAG_FORMAT}"),
                    "refs/tags"
                ],
            )
            .await?;
        Ok(parse_annotated_tags(&out))
    }

    async fn verify_tag(&self, repo: &str, name: &str, env: &SignatureEnv) -> AppResult<String> {
        // Con la referencia completa el argumento nunca empieza por `-`.
        Ok(self
            .verify(
                repo,
                git_args!["verify-tag", "--raw", format!("refs/tags/{name}")],
                env,
            )
            .await)
    }

    async fn gpg_keys(&self, env: &SignatureEnv) -> Option<String> {
        let mut vars = vec![("LC_ALL".to_string(), "C".to_string())];
        if let Some(home) = env.gnupg_home.as_ref().filter(|h| !h.trim().is_empty()) {
            vars.push(("GNUPGHOME".into(), home.clone()));
        }
        let out = process::run(
            &crate::binary::resolve_program(&self.gpg_program),
            &git_args!["--batch", "--with-colons", "--list-keys"],
            RunOptions {
                env: vars,
                timeout: Some(std::time::Duration::from_secs(15)),
                ..Default::default()
            },
        )
        .await;
        // `-1`: no arrancó (gpg no instalado). Con otro error hay gpg, pero sin llavero legible.
        (out.code != -1).then_some(out.stdout)
    }

    async fn gnupg_home(&self, env: &SignatureEnv) -> Option<String> {
        effective_gnupg_home(env).map(|p| p.to_string_lossy().into_owned())
    }

    async fn allowed_signers(&self, repo: Option<&str>) -> Option<(String, String)> {
        let path = self.allowed_signers_path(repo).await?;
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        Some((path, content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_31_solo_los_tags_anotados_y_si_llevan_firma() {
        let out = "tag\x1fv1\x1fo1\x1f-----BEGIN PGP SIGNATURE-----\nabc\n-----END PGP SIGNATURE-----\n\x1e\n\
                   tag\x1fv2\x1fo2\x1f\x1e\n\
                   commit\x1fligero\x1fc3\x1f\x1e\n";
        let tags = parse_annotated_tags(out);
        assert_eq!(
            tags,
            vec![
                AnnotatedTag {
                    name: "v1".into(),
                    object: "o1".into(),
                    signed: true
                },
                AnnotatedTag {
                    name: "v2".into(),
                    object: "o2".into(),
                    signed: false
                },
            ]
        );
    }

    #[test]
    fn f_31_gnupghome_de_ajustes_tiene_prioridad() {
        let env = SignatureEnv {
            gnupg_home: Some("/k".into()),
        };
        assert_eq!(effective_gnupg_home(&env), Some(PathBuf::from("/k")));
        assert_eq!(mtime(Path::new("/no/existe/arka")), "-");
    }
}
