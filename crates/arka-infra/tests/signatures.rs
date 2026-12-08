//! F-31: verificación de firmas con git, gpg y ssh-keygen reales, sin red.
//!
//! Las claves se generan en un `GNUPGHOME` temporal (`gpg --batch --quick-gen-key`, sin
//! passphrase) y, para SSH, con `ssh-keygen` y un `allowed_signers` temporal. Si `gpg` o
//! `ssh-keygen` no están instalados, el test correspondiente se salta con un aviso en stderr:
//! no se puede firmar sin ellos y no es un fallo de Arka.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use arka_contract::{
    AppSettingsDto, SignatureKindDto, SignatureLevelDto, SignatureStatusDto, VcCommitSignature,
    VcCommitSignatures, VcTagSignatures, VcTrustedKeys,
};
use arka_core::shared::{Ctx, Handler, InMemoryDocumentStore};
use arka_core::version_control::application::{
    CommitSignatureQueryHandler, CommitSignaturesQueryHandler, SignatureCache,
    TagSignaturesQueryHandler, TrustedKeysQueryHandler,
};
use arka_infra::{GitOptions, GitRunner, GitSignatures};
use tempfile::TempDir;

fn installed(program: &str, arg: &str) -> bool {
    Command::new(program).arg(arg).output().is_ok()
}

fn skip(tool: &str) {
    eprintln!("F-31: «{tool}» no está instalado; se omite el test de firmas que lo necesita.");
}

fn canonical(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).expect("canonicalize");
    let s = c.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => c,
    }
}

struct Sandbox {
    _tmp: TempDir,
    base: PathBuf,
    gnupg: PathBuf,
    repo: String,
    git: GitRunner,
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        // El agente que arranca gpg vive en el GNUPGHOME temporal: se detiene al terminar.
        let _ = Command::new("gpgconf")
            .arg("--homedir")
            .arg(&self.gnupg)
            .args(["--kill", "gpg-agent"])
            .output();
    }
}

impl Sandbox {
    fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("arka-sig-")
            .tempdir()
            .expect("tempdir");
        let base = canonical(tmp.path());
        let gnupg = base.join("gnupg");
        std::fs::create_dir(&gnupg).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&gnupg, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let global = base.join(".gitconfig-global");
        std::fs::write(&global, "").unwrap();
        let git = GitRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global.to_string_lossy())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GNUPGHOME", gnupg.to_string_lossy())
            .with_env("GIT_AUTHOR_NAME", "Arka Test")
            .with_env("GIT_AUTHOR_EMAIL", "arka@test.local")
            .with_env("GIT_COMMITTER_NAME", "Arka Test")
            .with_env("GIT_COMMITTER_EMAIL", "arka@test.local");
        let repo = base.join("repo").to_string_lossy().into_owned();
        std::fs::create_dir(&repo).unwrap();
        Self {
            _tmp: tmp,
            base,
            gnupg,
            repo,
            git,
        }
    }

    async fn git(&self, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        match self.git.exec(&self.repo, &args).await {
            Ok(out) => out.trim().to_string(),
            Err(e) => panic!("git {}: {e}", args.join(" ")),
        }
    }

    /// Clave ed25519 sin passphrase en el GNUPGHOME temporal; devuelve la huella.
    fn gpg_key(&self) -> String {
        let out = Command::new("gpg")
            .env("GNUPGHOME", &self.gnupg)
            .args([
                "--batch",
                "--pinentry-mode",
                "loopback",
                "--passphrase",
                "",
                "--quick-gen-key",
                "Arka Test <arka@test.local>",
                "ed25519",
                "sign",
                "never",
            ])
            .output()
            .expect("gpg --quick-gen-key");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let list = Command::new("gpg")
            .env("GNUPGHOME", &self.gnupg)
            .args(["--batch", "--with-colons", "--list-keys"])
            .output()
            .expect("gpg --list-keys");
        String::from_utf8_lossy(&list.stdout)
            .lines()
            .find_map(|l| l.strip_prefix("fpr:"))
            .and_then(|l| l.split(':').nth(8))
            .expect("huella")
            .to_string()
    }

    async fn init(&self) {
        self.git(&["init", "-q", "-b", "main"]).await;
    }

    async fn commit(&self, file: &str, message: &str, sign: bool) -> String {
        std::fs::write(Path::new(&self.repo).join(file), message).unwrap();
        self.git(&["add", file]).await;
        let flag = if sign { "-S" } else { "--no-gpg-sign" };
        self.git(&["commit", "-q", flag, "-m", message]).await;
        self.git(&["rev-parse", "HEAD"]).await
    }

    /// Copia de un commit firmado con otro mensaje: la firma ya no cuadra con el contenido.
    async fn tampered(&self, hash: &str) -> String {
        let raw = self.git(&["cat-file", "commit", hash]).await;
        let forged = raw.replacen("firmado", "manipulado", 1) + "\n";
        let args: Vec<String> = ["hash-object", "-t", "commit", "-w", "--stdin"]
            .iter()
            .map(|a| a.to_string())
            .collect();
        self.git
            .exec_with(
                Some(&self.repo),
                &args,
                &GitOptions {
                    input: Some(forged),
                    ..Default::default()
                },
            )
            .await
            .unwrap()
            .trim()
            .to_string()
    }

    fn settings(&self, home: Option<&Path>) -> Arc<InMemoryDocumentStore<AppSettingsDto>> {
        Arc::new(InMemoryDocumentStore::new(AppSettingsDto {
            gnupg_home: home.map(|h| h.to_string_lossy().into_owned()),
            ..Default::default()
        }))
    }
}

#[tokio::test]
async fn f_31_gpg_valido_manipulado_sin_firma_y_clave_desconocida() {
    // El gpg de Git for Windows (MSYS) no entiende rutas `C:\…` en GNUPGHOME: en Windows
    // se cubre con los tests de parser y con SSH.
    if cfg!(windows) || !installed("gpg", "--version") {
        return skip("gpg");
    }
    let sb = Sandbox::new();
    sb.init().await;
    let fpr = sb.gpg_key();
    sb.git(&["config", "user.signingkey", &fpr]).await;
    let signed = sb.commit("a.txt", "firmado", true).await;
    let plain = sb.commit("b.txt", "sin firma", false).await;
    let forged = sb.tampered(&signed).await;

    let gateway = Arc::new(GitSignatures::new(sb.git.clone()));
    let settings = sb.settings(Some(&sb.gnupg));
    let cache = Arc::new(SignatureCache::default());
    let list = CommitSignaturesQueryHandler::new(gateway.clone(), settings.clone(), cache.clone());
    let out = list
        .handle(
            VcCommitSignatures {
                repo: sb.repo.clone(),
                hashes: vec![signed.clone(), plain.clone(), forged.clone()],
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].signature.status, SignatureStatusDto::Good);
    assert_eq!(out[0].signature.kind, Some(SignatureKindDto::Gpg));
    assert_eq!(
        out[0].signature.signer.as_deref(),
        Some("Arka Test <arka@test.local>")
    );
    assert_eq!(out[0].signature.fingerprint.as_deref(), Some(fpr.as_str()));
    assert_eq!(out[1].signature.status, SignatureStatusDto::Unsigned);
    assert_eq!(out[2].signature.status, SignatureStatusDto::Bad);
    assert_eq!(out[2].signature.level, SignatureLevelDto::Invalid);

    // Detalle: `verify-commit --raw` añade la fecha de la firma.
    let detail = CommitSignatureQueryHandler::new(gateway.clone(), settings, cache);
    let sig = detail
        .handle(
            VcCommitSignature {
                repo: sb.repo.clone(),
                hash: signed.clone(),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert_eq!(sig.level, SignatureLevelDto::Verified);
    assert!(sig.date.is_some(), "{sig:?}");
    assert_eq!(sig.primary_fingerprint.as_deref(), Some(fpr.as_str()));

    // Otro GNUPGHOME (vacío): cambia la configuración de confianza y la clave es desconocida.
    let empty = sb.base.join("vacio");
    std::fs::create_dir(&empty).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&empty, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let unknown = CommitSignaturesQueryHandler::new(
        gateway,
        sb.settings(Some(&empty)),
        Arc::new(SignatureCache::default()),
    )
    .handle(
        VcCommitSignatures {
            repo: sb.repo.clone(),
            hashes: vec![signed],
        },
        &Ctx::default(),
    )
    .await
    .unwrap();
    assert_eq!(unknown[0].signature.status, SignatureStatusDto::CannotCheck);
    assert_eq!(unknown[0].signature.level, SignatureLevelDto::Unverified);
    let _ = Command::new("gpgconf")
        .arg("--homedir")
        .arg(&empty)
        .args(["--kill", "gpg-agent"])
        .output();
}

#[tokio::test]
async fn f_31_tag_gpg_firmado_y_anotado_sin_firma_y_claves_del_llavero() {
    // El gpg de Git for Windows (MSYS) no entiende rutas `C:\…` en GNUPGHOME: en Windows
    // se cubre con los tests de parser y con SSH.
    if cfg!(windows) || !installed("gpg", "--version") {
        return skip("gpg");
    }
    let sb = Sandbox::new();
    sb.init().await;
    let fpr = sb.gpg_key();
    sb.git(&["config", "user.signingkey", &fpr]).await;
    sb.commit("a.txt", "base", false).await;
    sb.git(&["tag", "-s", "-m", "firmado", "v1"]).await;
    sb.git(&["tag", "-a", "-m", "anotado", "v2"]).await;
    sb.git(&["tag", "ligero"]).await;

    let gateway = Arc::new(GitSignatures::new(sb.git.clone()));
    let settings = sb.settings(Some(&sb.gnupg));
    let tags = TagSignaturesQueryHandler::new(
        gateway.clone(),
        settings.clone(),
        Arc::new(SignatureCache::default()),
    )
    .handle(
        VcTagSignatures {
            repo: sb.repo.clone(),
        },
        &Ctx::default(),
    )
    .await
    .unwrap();
    assert_eq!(tags.len(), 2, "solo los tags anotados: {tags:?}");
    let v1 = tags.iter().find(|t| t.name == "v1").unwrap();
    assert_eq!(v1.signature.status, SignatureStatusDto::Good);
    assert_eq!(v1.signature.fingerprint.as_deref(), Some(fpr.as_str()));
    assert!(v1.signature.date.is_some());
    let v2 = tags.iter().find(|t| t.name == "v2").unwrap();
    assert_eq!(v2.signature.status, SignatureStatusDto::Unsigned);

    let keys = TrustedKeysQueryHandler::new(gateway, settings)
        .handle(
            VcTrustedKeys {
                repo: Some(sb.repo.clone()),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert!(keys.gpg_available);
    assert_eq!(keys.gpg_keys.len(), 1);
    assert_eq!(keys.gpg_keys[0].id, fpr);
    assert_eq!(
        keys.gpg_keys[0].user_ids,
        vec!["Arka Test <arka@test.local>"]
    );
}

#[tokio::test]
async fn f_31_ssh_valido_y_firmante_fuera_de_allowed_signers() {
    if !installed("ssh-keygen", "-?") {
        return skip("ssh-keygen");
    }
    let sb = Sandbox::new();
    sb.init().await;
    let key = sb.base.join("id_ed25519");
    let out = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "arka", "-f"])
        .arg(&key)
        .output()
        .expect("ssh-keygen");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    let allowed = sb.base.join("allowed_signers");
    std::fs::write(&allowed, format!("arka@test.local {}", public.trim())).unwrap();
    let allowed_path = allowed.to_string_lossy().into_owned();
    let public_path = key.with_extension("pub").to_string_lossy().into_owned();
    sb.git(&["config", "gpg.format", "ssh"]).await;
    sb.git(&["config", "user.signingkey", &public_path]).await;
    sb.git(&["config", "gpg.ssh.allowedSignersFile", &allowed_path])
        .await;
    let signed = sb.commit("a.txt", "firmado ssh", true).await;

    let gateway = Arc::new(GitSignatures::new(sb.git.clone()));
    let settings = sb.settings(None);
    let cache = Arc::new(SignatureCache::default());
    let list = CommitSignaturesQueryHandler::new(gateway.clone(), settings.clone(), cache.clone());
    let query = || VcCommitSignatures {
        repo: sb.repo.clone(),
        hashes: vec![signed.clone()],
    };
    let out = list.handle(query(), &Ctx::default()).await.unwrap();
    let sig = &out[0].signature;
    assert_eq!(sig.status, SignatureStatusDto::Good);
    assert_eq!(sig.kind, Some(SignatureKindDto::Ssh));
    assert_eq!(sig.signer.as_deref(), Some("arka@test.local"));
    assert!(
        sig.key
            .as_deref()
            .unwrap_or_default()
            .starts_with("SHA256:")
    );

    let keys = TrustedKeysQueryHandler::new(gateway.clone(), settings.clone())
        .handle(
            VcTrustedKeys {
                repo: Some(sb.repo.clone()),
            },
            &Ctx::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        keys.allowed_signers_file.as_deref(),
        Some(allowed_path.as_str())
    );
    assert_eq!(keys.ssh_keys[0].user_ids, vec!["arka@test.local"]);

    // allowed_signers solo autoriza otra clave: la configuración de confianza cambia (token
    // nuevo) y la misma caché vuelve a verificar; la firma es correcta pero de clave no autorizada.
    let other = sb.base.join("otra_ed25519");
    let out = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "otra", "-f"])
        .arg(&other)
        .output()
        .expect("ssh-keygen");
    assert!(out.status.success());
    let other_public = std::fs::read_to_string(other.with_extension("pub")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&allowed, format!("otra@test.local {}", other_public.trim())).unwrap();
    let out = list.handle(query(), &Ctx::default()).await.unwrap();
    assert_eq!(out[0].signature.status, SignatureStatusDto::Untrusted);
    assert_eq!(out[0].signature.level, SignatureLevelDto::Unverified);
}
