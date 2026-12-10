//! F-30: lógica pura de la vista «Comparar» (filtros, recientes, sugerencias y acciones).
//!
//! El cálculo de ahead/behind, estado y merge base vive en `arka-core`; aquí solo se decide qué
//! se pinta y con qué valores se precargan los wizards. Se prueba en nativo.

use arka_contract::{
    BranchesDto, CommitFileDto, CompareCommitDto, CompareStateDto, MergeStrategyDto,
    RefsComparisonDto, TagInfoDto,
};

use crate::i18n::t;

/// Máximo de comparaciones recientes que se recuerdan por repositorio.
pub const MAX_RECENT: usize = 6;

/// Clase CSS estable del estado (la usan los E2E).
pub fn state_class(state: CompareStateDto) -> &'static str {
    match state {
        CompareStateDto::Identical => "identical",
        CompareStateDto::FastForward => "fast-forward",
        CompareStateDto::Behind => "behind",
        CompareStateDto::Diverged => "diverged",
    }
}

/// Nombre visible del estado.
pub fn state_label(state: CompareStateDto) -> String {
    match state {
        CompareStateDto::Identical => t("compare.state_identical"),
        CompareStateDto::FastForward => t("compare.state_fast_forward"),
        CompareStateDto::Behind => t("compare.state_behind"),
        CompareStateDto::Diverged => t("compare.state_diverged"),
    }
}

fn path_matches(path: &str, query: &str) -> bool {
    query.is_empty() || path.to_lowercase().contains(query)
}

/// Commits de un lado que pasan los filtros de autor (nombre exacto) y ruta (subcadena).
pub fn filter_commits(
    commits: &[CompareCommitDto],
    path: &str,
    author: Option<&str>,
) -> Vec<CompareCommitDto> {
    let query = path.trim().to_lowercase();
    commits
        .iter()
        .filter(|c| author.is_none_or(|a| c.author_name == a))
        .filter(|c| query.is_empty() || c.files.iter().any(|f| path_matches(f, &query)))
        .cloned()
        .collect()
}

/// Archivos del diff agregado según autor y «solo cambiados en ambos lados».
///
/// El filtro de ruta lo aplica el árbol de archivos reutilizado (`FilesPanel`).
pub fn filter_files(
    dto: &RefsComparisonDto,
    author: Option<&str>,
    both_sides: bool,
) -> Vec<CommitFileDto> {
    let touched_by_author = |file: &CommitFileDto| {
        let Some(author) = author else {
            return true;
        };
        dto.ahead_commits
            .iter()
            .filter(|c| c.author_name == author)
            .any(|c| {
                c.files
                    .iter()
                    .any(|f| *f == file.path || file.original_path.as_deref() == Some(f.as_str()))
            })
    };
    let changed_in_base = |file: &CommitFileDto| {
        dto.base_paths
            .iter()
            .any(|p| *p == file.path || file.original_path.as_deref() == Some(p.as_str()))
    };
    dto.files
        .iter()
        .filter(|f| touched_by_author(f))
        .filter(|f| !both_sides || changed_in_base(f))
        .cloned()
        .collect()
}

/// Autores de los commits exclusivos (ambos lados), sin repetir y ordenados.
pub fn authors(dto: &RefsComparisonDto) -> Vec<String> {
    let mut out: Vec<String> = dto
        .ahead_commits
        .iter()
        .chain(&dto.behind_commits)
        .map(|c| c.author_name.clone())
        .collect();
    out.sort_by_key(|a| a.to_lowercase());
    out.dedup();
    out
}

/// Sugerencias del selector: ramas locales, remotas y tags, sin repetir.
pub fn ref_suggestions(branches: Option<&BranchesDto>, tags: &[TagInfoDto]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |name: &str| {
        if !name.is_empty() && !out.iter().any(|x| x == name) {
            out.push(name.to_string());
        }
    };
    if let Some(b) = branches {
        b.local.iter().for_each(|x| push(&x.short_name));
        b.remote
            .iter()
            .filter(|x| !x.short_name.ends_with("/HEAD"))
            .for_each(|x| push(&x.short_name));
        b.tags.iter().for_each(|x| push(&x.name));
    }
    tags.iter().for_each(|x| push(&x.name));
    out
}

/// Base por defecto: `main`, `master` o `develop` si existen; si no, la primera local.
pub fn default_base(branches: &BranchesDto) -> Option<String> {
    ["main", "master", "develop"]
        .into_iter()
        .find(|n| branches.local.iter().any(|b| b.short_name == *n))
        .map(str::to_string)
        .or_else(|| branches.local.first().map(|b| b.short_name.clone()))
}

/// Comparada por defecto: la rama actual si no es la base.
pub fn default_compared(branches: &BranchesDto, base: &str) -> Option<String> {
    branches
        .local
        .iter()
        .find(|b| b.is_current && b.short_name != base)
        .or_else(|| branches.local.iter().find(|b| b.short_name != base))
        .map(|b| b.short_name.clone())
}

/// Serializa los recientes (`base\x1fcomparada` por línea) para `localStorage`.
pub fn encode_recent(list: &[(String, String)]) -> String {
    list.iter()
        .map(|(b, c)| format!("{b}\x1f{c}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn decode_recent(raw: &str) -> Vec<(String, String)> {
    raw.lines()
        .filter_map(|l| l.split_once('\x1f'))
        .filter(|(b, c)| !b.is_empty() && !c.is_empty())
        .map(|(b, c)| (b.to_string(), c.to_string()))
        .take(MAX_RECENT)
        .collect()
}

/// Añade una comparación al principio de los recientes, sin duplicados y con tope.
pub fn push_recent(list: &[(String, String)], base: &str, compared: &str) -> Vec<(String, String)> {
    let mut out = vec![(base.to_string(), compared.to_string())];
    out.extend(
        list.iter()
            .filter(|(b, c)| !(b == base && c == compared))
            .cloned(),
    );
    out.truncate(MAX_RECENT);
    out
}

/// Merge que precarga el wizard: `(origen, destino, estrategia)`.
///
/// - Fast-forward: la comparada entra en la base con `--ff-only`.
/// - Comparada contenida en la base: la base entra en la comparada con `--ff-only`.
/// - Divergidas: la comparada entra en la base con `--no-ff`.
/// - Iguales: no hay nada que integrar.
pub fn merge_preset(dto: &RefsComparisonDto) -> Option<(String, String, MergeStrategyDto)> {
    match dto.state {
        CompareStateDto::Identical => None,
        CompareStateDto::FastForward => Some((
            dto.compared.clone(),
            dto.base.clone(),
            MergeStrategyDto::FfOnly,
        )),
        CompareStateDto::Behind => Some((
            dto.base.clone(),
            dto.compared.clone(),
            MergeStrategyDto::FfOnly,
        )),
        CompareStateDto::Diverged => Some((
            dto.compared.clone(),
            dto.base.clone(),
            MergeStrategyDto::NoFf,
        )),
    }
}

/// Rama local equivalente a una ref (`origin/x` → `x` si `origin` es un remoto).
fn local_name(reference: &str, branches: &BranchesDto) -> Option<String> {
    if branches.local.iter().any(|b| b.short_name == reference) {
        return Some(reference.to_string());
    }
    branches.remotes.iter().find_map(|r| {
        reference
            .strip_prefix(&format!("{}/", r.name))
            .filter(|rest| !rest.is_empty() && *rest != "HEAD")
            .map(str::to_string)
    })
}

/// Ramas `(base, head)` para crear una PR desde la comparación; `None` si no son ramas.
pub fn pr_branches(dto: &RefsComparisonDto, branches: &BranchesDto) -> Option<(String, String)> {
    if dto.state == CompareStateDto::Identical || dto.ahead == 0 {
        return None;
    }
    let base = local_name(&dto.base, branches)?;
    let head = local_name(&dto.compared, branches)?;
    (base != head).then_some((base, head))
}

/// Referencia del adjunto del asistente (`ChatAttachmentKind::Branch`).
pub fn assistant_reference(dto: &RefsComparisonDto) -> String {
    format!("{}...{}", dto.base, dto.compared)
}

#[cfg(test)]
mod tests {
    use arka_contract::{BranchDto, BranchKind, RemoteDto, TagDto};

    use super::*;

    fn commit(hash: &str, author: &str, files: &[&str]) -> CompareCommitDto {
        CompareCommitDto {
            hash: hash.into(),
            short_hash: hash.into(),
            summary: format!("commit {hash}"),
            author_name: author.into(),
            author_email: format!("{author}@x.com"),
            date: "2026-01-01T00:00:00Z".into(),
            files: files.iter().map(|f| f.to_string()).collect(),
        }
    }

    fn file(path: &str, status: &str) -> CommitFileDto {
        CommitFileDto {
            path: path.into(),
            original_path: None,
            status: status.into(),
            additions: 1,
            deletions: 0,
        }
    }

    fn dto(state: CompareStateDto) -> RefsComparisonDto {
        RefsComparisonDto {
            base: "main".into(),
            compared: "origin/feature/x".into(),
            base_hash: "b".into(),
            compared_hash: "c".into(),
            merge_base: Some("m".into()),
            ahead: 2,
            behind: 1,
            state,
            ahead_commits: vec![
                commit("a1", "Ana", &["src/a.rs", "README.md"]),
                commit("a2", "Luis", &["src/b.rs"]),
            ],
            behind_commits: vec![commit("b1", "Eva", &["src/a.rs"])],
            files: vec![
                file("src/a.rs", "M"),
                file("src/b.rs", "A"),
                file("README.md", "M"),
            ],
            base_paths: vec!["src/a.rs".into()],
            truncated: false,
        }
    }

    fn branch(name: &str, current: bool, kind: BranchKind) -> BranchDto {
        BranchDto {
            name: name.into(),
            short_name: name.into(),
            kind,
            remote: None,
            head: "h".into(),
            is_current: current,
            upstream: None,
            ahead: 0,
            behind: 0,
            counterpart: false,
        }
    }

    fn branches() -> BranchesDto {
        BranchesDto {
            local: vec![
                branch("feature/x", true, BranchKind::Local),
                branch("main", false, BranchKind::Local),
            ],
            remote: vec![
                branch("origin/HEAD", false, BranchKind::Remote),
                branch("origin/feature/x", false, BranchKind::Remote),
            ],
            tags: vec![TagDto {
                name: "v1.0".into(),
                head: "h".into(),
            }],
            remotes: vec![RemoteDto {
                name: "origin".into(),
                fetch_url: "u".into(),
                push_url: "u".into(),
            }],
        }
    }

    #[test]
    fn el_estado_tiene_clase_y_clave_estables() {
        assert_eq!(state_class(CompareStateDto::FastForward), "fast-forward");
        assert_eq!(state_class(CompareStateDto::Diverged), "diverged");
        assert_eq!(
            state_label(CompareStateDto::FastForward),
            "Avance rápido posible"
        );
        assert_eq!(state_label(CompareStateDto::Diverged), "Divergidas");
    }

    #[test]
    fn los_commits_se_filtran_por_autor_y_ruta() {
        let d = dto(CompareStateDto::Diverged);
        assert_eq!(filter_commits(&d.ahead_commits, "", None).len(), 2);
        let ana = filter_commits(&d.ahead_commits, "", Some("Ana"));
        assert_eq!(ana.len(), 1);
        assert_eq!(ana[0].hash, "a1");
        let b = filter_commits(&d.ahead_commits, " SRC/B ", None);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].hash, "a2");
        assert!(filter_commits(&d.ahead_commits, "src/b", Some("Ana")).is_empty());
    }

    #[test]
    fn los_archivos_se_filtran_por_autor_y_por_ambos_lados() {
        let d = dto(CompareStateDto::Diverged);
        assert_eq!(filter_files(&d, None, false).len(), 3);
        let luis: Vec<String> = filter_files(&d, Some("Luis"), false)
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(luis, vec!["src/b.rs"]);
        let both: Vec<String> = filter_files(&d, None, true)
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(both, vec!["src/a.rs"]);
        assert!(filter_files(&d, Some("Luis"), true).is_empty());
    }

    #[test]
    fn ambos_lados_reconoce_la_ruta_original_de_un_renombrado() {
        let mut d = dto(CompareStateDto::Diverged);
        d.files = vec![CommitFileDto {
            original_path: Some("src/a.rs".into()),
            ..file("src/c.rs", "R")
        }];
        assert_eq!(filter_files(&d, None, true).len(), 1);
    }

    #[test]
    fn los_autores_salen_de_ambos_lados_sin_repetir() {
        let mut d = dto(CompareStateDto::Diverged);
        d.behind_commits.push(commit("b2", "Ana", &[]));
        assert_eq!(authors(&d), vec!["Ana", "Eva", "Luis"]);
    }

    #[test]
    fn las_sugerencias_incluyen_locales_remotas_y_tags_sin_head() {
        let extra = vec![TagInfoDto {
            name: "v2.0".into(),
            head: "h".into(),
            annotated: false,
            date: String::new(),
            message: None,
            published: false,
        }];
        assert_eq!(
            ref_suggestions(Some(&branches()), &extra),
            vec!["feature/x", "main", "origin/feature/x", "v1.0", "v2.0"]
        );
        assert!(ref_suggestions(None, &[]).is_empty());
    }

    #[test]
    fn por_defecto_compara_la_rama_actual_con_main() {
        let b = branches();
        assert_eq!(default_base(&b).as_deref(), Some("main"));
        assert_eq!(default_compared(&b, "main").as_deref(), Some("feature/x"));
        assert_eq!(default_compared(&b, "feature/x").as_deref(), Some("main"));
    }

    #[test]
    fn los_recientes_van_primero_sin_duplicados_y_con_tope() {
        let mut list = Vec::new();
        for i in 0..10 {
            list = push_recent(&list, "main", &format!("f{i}"));
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], ("main".to_string(), "f9".to_string()));
        let list = push_recent(&list, "main", "f5");
        assert_eq!(list[0].1, "f5");
        assert_eq!(list.iter().filter(|(_, c)| c == "f5").count(), 1);
        assert_eq!(decode_recent(&encode_recent(&list)), list);
        assert!(decode_recent("basura\n\x1fx").is_empty());
    }

    #[test]
    fn el_merge_se_precarga_segun_el_estado() {
        assert_eq!(
            merge_preset(&dto(CompareStateDto::FastForward)),
            Some((
                "origin/feature/x".into(),
                "main".into(),
                MergeStrategyDto::FfOnly
            ))
        );
        assert_eq!(
            merge_preset(&dto(CompareStateDto::Behind)),
            Some((
                "main".into(),
                "origin/feature/x".into(),
                MergeStrategyDto::FfOnly
            ))
        );
        assert_eq!(
            merge_preset(&dto(CompareStateDto::Diverged)).map(|p| p.2),
            Some(MergeStrategyDto::NoFf)
        );
        assert_eq!(merge_preset(&dto(CompareStateDto::Identical)), None);
    }

    #[test]
    fn la_pr_usa_ramas_locales_equivalentes() {
        let b = branches();
        assert_eq!(
            pr_branches(&dto(CompareStateDto::Diverged), &b),
            Some(("main".into(), "feature/x".into()))
        );
        let mut tag = dto(CompareStateDto::Diverged);
        tag.compared = "v1.0".into();
        assert_eq!(pr_branches(&tag, &b), None);
        let mut nothing = dto(CompareStateDto::Behind);
        nothing.ahead = 0;
        assert_eq!(pr_branches(&nothing, &b), None);
    }

    #[test]
    fn el_asistente_recibe_la_comparacion_como_rango() {
        assert_eq!(
            assistant_reference(&dto(CompareStateDto::Diverged)),
            "main...origin/feature/x"
        );
    }
}
