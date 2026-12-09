//! F-25.1: entradas del reflog tal como las entrega el adaptador de git.

use arka_contract::{LostCommitDto, ReflogActionDto, ReflogEntryDto};

use crate::shared::{AppResult, fail};

/// Una entrada de `git reflog` ya interpretada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReflogEntry {
    pub selector: String,
    pub hash: String,
    pub action: ReflogActionDto,
    pub message: String,
    /// ISO 8601.
    pub date: String,
}

impl ReflogEntry {
    pub fn to_dto(&self) -> ReflogEntryDto {
        ReflogEntryDto {
            selector: self.selector.clone(),
            short_hash: self.hash.get(..7).unwrap_or(&self.hash).to_string(),
            hash: self.hash.clone(),
            action: self.action,
            message: self.message.clone(),
            date: self.date.clone(),
        }
    }
}

/// F-25.4: máximo de commits perdidos que se muestran.
pub const LOST_COMMITS_LIMIT: usize = 100;
/// F-25.3: tamaño máximo del diff que viaja a la UI (bytes).
pub const REF_DIFF_MAX_BYTES: usize = 400_000;
/// F-25.5: antigüedad máxima aceptada para `reflog expire` (10 años).
pub const REFLOG_EXPIRE_MAX_DAYS: u32 = 3650;

/// F-25.4: commit inalcanzable tal como lo entrega el adaptador (`git fsck` + `git show`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreachableCommit {
    pub hash: String,
    pub summary: String,
    pub author: String,
    /// ISO 8601 estricto (ordenable como texto dentro de la misma zona).
    pub date: String,
}

/// F-25.4: commits perdidos, más recientes primero, sin duplicados y con límite.
pub fn lost_commits(mut commits: Vec<UnreachableCommit>) -> Vec<LostCommitDto> {
    commits.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.hash.cmp(&b.hash)));
    commits.dedup_by(|a, b| a.hash == b.hash);
    commits
        .into_iter()
        .take(LOST_COMMITS_LIMIT)
        .map(|c| LostCommitDto {
            short_hash: c.hash.get(..7).unwrap_or(&c.hash).to_string(),
            hash: c.hash,
            summary: c.summary,
            author_name: c.author,
            date: c.date,
        })
        .collect()
}

/// F-25.3: recorta el diff en un límite de línea; devuelve si se ha recortado.
pub fn truncate_patch(patch: &str, max_bytes: usize) -> (String, bool) {
    if patch.len() <= max_bytes {
        return (patch.to_string(), false);
    }
    let mut cut = max_bytes;
    while !patch.is_char_boundary(cut) {
        cut -= 1;
    }
    let cut = patch[..cut].rfind('\n').map_or(cut, |i| i + 1);
    (patch[..cut].to_string(), true)
}

/// F-25.5: valor de `--expire` para `git reflog expire` (`0` = `now`).
pub fn reflog_expire_arg(days: u32) -> AppResult<String> {
    match days {
        0 => Ok("now".into()),
        d if d <= REFLOG_EXPIRE_MAX_DAYS => Ok(format!("{d}.days.ago")),
        _ => fail(
            "reflog.invalid-days",
            format!("La antigüedad debe estar entre 0 y {REFLOG_EXPIRE_MAX_DAYS} días"),
        ),
    }
}

/// Nombre de la carpeta del repositorio (último segmento de la ruta).
pub fn repo_folder_name(repo: &str) -> &str {
    repo.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
}

/// F-25.5: la confirmación escrita debe ser exactamente el nombre de la carpeta.
pub fn check_expire_confirmation(repo: &str, confirm: &str) -> AppResult<()> {
    let name = repo_folder_name(repo);
    if name.is_empty() || confirm.trim() != name {
        return fail(
            "reflog.confirm-mismatch",
            format!("Escribe «{name}» para confirmar la limpieza del reflog"),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lost(hash: &str, date: &str) -> UnreachableCommit {
        UnreachableCommit {
            hash: hash.into(),
            summary: format!("s {hash}"),
            author: "Ana".into(),
            date: date.into(),
        }
    }

    #[test]
    fn f_25_4_perdidos_ordenados_sin_duplicados_y_con_limite() {
        let out = lost_commits(vec![
            lost("aaaaaaaaaa", "2026-12-01T10:00:00+01:00"),
            lost("bbbbbbbbbb", "2026-12-08T10:00:00+01:00"),
            lost("bbbbbbbbbb", "2026-12-08T10:00:00+01:00"),
        ]);
        assert_eq!(
            out.iter()
                .map(|c| c.short_hash.as_str())
                .collect::<Vec<_>>(),
            vec!["bbbbbbb", "aaaaaaa"]
        );
        let many = (0..150)
            .map(|i| lost(&format!("{i:010}"), "2026-12-08T10:00:00+01:00"))
            .collect();
        assert_eq!(lost_commits(many).len(), LOST_COMMITS_LIMIT);
    }

    #[test]
    fn f_25_3_recorta_el_diff_en_un_salto_de_linea() {
        assert_eq!(truncate_patch("a\nb\n", 10), ("a\nb\n".into(), false));
        assert_eq!(
            truncate_patch("linea1\nlinea2\n", 9),
            ("linea1\n".into(), true)
        );
        // Sin saltos de línea corta en un límite de carácter válido.
        let (s, cut) = truncate_patch("ñññ", 3);
        assert!(cut);
        assert_eq!(s, "ñ");
    }

    #[test]
    fn f_25_5_antiguedad_de_reflog_expire() {
        assert_eq!(reflog_expire_arg(0).unwrap(), "now");
        assert_eq!(reflog_expire_arg(30).unwrap(), "30.days.ago");
        assert_eq!(
            reflog_expire_arg(REFLOG_EXPIRE_MAX_DAYS + 1)
                .unwrap_err()
                .code,
            "reflog.invalid-days"
        );
    }

    #[test]
    fn f_25_5_la_confirmacion_es_el_nombre_de_la_carpeta() {
        assert_eq!(repo_folder_name("/home/ana/arka/"), "arka");
        assert_eq!(repo_folder_name(r"C:\src\arka"), "arka");
        assert!(check_expire_confirmation("/home/ana/arka", "arka").is_ok());
        assert!(check_expire_confirmation("/home/ana/arka", " arka ").is_ok());
        let e = check_expire_confirmation("/home/ana/arka", "Arka").unwrap_err();
        assert_eq!(e.code, "reflog.confirm-mismatch");
        assert!(check_expire_confirmation("/", "").is_err());
    }

    #[test]
    fn f_25_el_dto_lleva_el_hash_corto() {
        let e = ReflogEntry {
            selector: "HEAD@{0}".into(),
            hash: "0123456789abcdef".into(),
            action: ReflogActionDto::Commit,
            message: "feat: x".into(),
            date: "2026-12-08T10:00:00+01:00".into(),
        };
        let dto = e.to_dto();
        assert_eq!(dto.short_hash, "0123456");
        assert_eq!(dto.selector, "HEAD@{0}");
    }
}
