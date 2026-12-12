//! Árbol de archivos cambiados (#94): lógica pura, sin DOM.
//!
//! Es la base del panel unificado del Historial: agrupa los archivos de un commit o del
//! working tree por carpetas, conserva la ruta completa y calcula los contadores de cada
//! directorio. La UI decide qué carpetas están colapsadas y qué filtro aplica; este módulo
//! devuelve las filas ya aplanadas en el mismo orden en que deben pintarse.

use std::collections::HashSet;

use crate::i18n::{t, tf};
use arka_contract::{CommitFileDto, FileChangeDto, FileState, StatusDto};

/// Estado de un archivo en el panel (A/M/D/R/C/T/U).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    Typechange,
    Untracked,
    Conflicted,
}

impl ChangeStatus {
    /// Código de una letra de `CommitFileDto.status` (`A`, `M`, `D`, `R`, `C`, `T`, `U`).
    pub fn from_commit_code(code: &str) -> Self {
        match code.trim().chars().next() {
            Some('A') => Self::Added,
            Some('D') => Self::Deleted,
            Some('R') => Self::Renamed,
            Some('C') => Self::Copied,
            Some('T') => Self::Typechange,
            Some('U') => Self::Conflicted,
            Some('?') | Some('+') => Self::Untracked,
            _ => Self::Modified,
        }
    }

    /// Estado de `git status` (`FileState`). `fallback` cubre los estados sin representación
    /// propia (`Unmodified`, `Ignored`).
    pub fn from_file_state(state: FileState, fallback: Self) -> Self {
        match state {
            FileState::Added => Self::Added,
            FileState::Modified => Self::Modified,
            FileState::Deleted => Self::Deleted,
            FileState::Renamed => Self::Renamed,
            FileState::Copied => Self::Copied,
            FileState::Typechange => Self::Typechange,
            FileState::Untracked => Self::Untracked,
            FileState::Conflicted => Self::Conflicted,
            FileState::Unmodified | FileState::Ignored => fallback,
        }
    }

    /// Letra que se muestra en el badge (los no rastreados cuentan como añadidos).
    pub fn code(self) -> &'static str {
        match self {
            Self::Added | Self::Untracked => "A",
            Self::Modified => "M",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Copied => "C",
            Self::Typechange => "T",
            Self::Conflicted => "U",
        }
    }

    /// Clase CSS que entiende `ui::StatusIcon`.
    pub fn css(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Modified => "modified",
            Self::Deleted => "deleted",
            Self::Renamed => "renamed",
            Self::Copied => "copied",
            Self::Typechange => "typechange",
            Self::Untracked => "untracked",
            Self::Conflicted => "conflicted",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Added => crate::i18n::ts("files.added"),
            Self::Modified => crate::i18n::ts("files.modified"),
            Self::Deleted => crate::i18n::ts("files.deleted"),
            Self::Renamed => crate::i18n::ts("files.renamed"),
            Self::Copied => crate::i18n::ts("files.copied"),
            Self::Typechange => crate::i18n::ts("files.typechange"),
            Self::Untracked => crate::i18n::ts("files.untracked"),
            Self::Conflicted => crate::i18n::ts("files.conflicted"),
        }
    }
}

/// Archivo listo para pintar en el árbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeFile {
    /// Ruta completa tal como la devuelve git.
    pub path: String,
    /// Ruta anterior en renombrados/copias.
    pub original_path: Option<String>,
    pub status: ChangeStatus,
    pub additions: u32,
    pub deletions: u32,
    /// `None` en commits; `Some(true)` preparado y `Some(false)` sin preparar en WIP.
    pub staged: Option<bool>,
}

impl TreeFile {
    pub fn new(path: impl Into<String>, status: ChangeStatus) -> Self {
        Self {
            path: path.into(),
            original_path: None,
            status,
            additions: 0,
            deletions: 0,
            staged: None,
        }
    }

    pub fn with_counts(mut self, additions: u32, deletions: u32) -> Self {
        self.additions = additions;
        self.deletions = deletions;
        self
    }

    pub fn with_original(mut self, original: Option<String>) -> Self {
        self.original_path = original;
        self
    }

    pub fn with_staged(mut self, staged: Option<bool>) -> Self {
        self.staged = staged;
        self
    }

    /// Nombre visible dentro del árbol. Los renombrados se muestran como `viejo → nuevo`.
    pub fn display_name(&self) -> String {
        match self
            .original_path
            .as_deref()
            .filter(|original| *original != self.path)
        {
            Some(original) => format!("{} → {}", file_name(original), file_name(&self.path)),
            None => file_name(&self.path).to_string(),
        }
    }

    fn matches(&self, query: &str) -> bool {
        self.path.to_lowercase().contains(query)
            || file_name(&self.path).to_lowercase().contains(query)
            || self
                .original_path
                .as_deref()
                .is_some_and(|original| original.to_lowercase().contains(query))
    }
}

/// Último segmento de la ruta. Ignora la barra final con la que `git status` lista los
/// directorios no rastreados (`.worktrees/rama/`).
fn file_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['/', '\\']);
    trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed)
}

fn path_segments(path: &str) -> Vec<String> {
    path.split(['/', '\\'])
        .filter(|segment| !segment.is_empty() && *segment != ".")
        .map(str::to_string)
        .collect()
}

fn lower(name: &str) -> String {
    name.to_lowercase()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Dir(DirNode),
    File { name: String, file: TreeFile },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DirNode {
    name: String,
    /// Ruta normalizada con `/` (solo para claves internas).
    path: String,
    children: Vec<Node>,
    /// #333: totales del subárbol, precalculados en `FileTree::build` (ver `DirNode::totals`).
    files: usize,
    additions: u32,
    deletions: u32,
}

impl Node {
    fn file_count(&self) -> usize {
        match self {
            Self::Dir(dir) => dir.files,
            Self::File { .. } => 1,
        }
    }

    fn additions(&self) -> u32 {
        match self {
            Self::Dir(dir) => dir.additions,
            Self::File { file, .. } => file.additions,
        }
    }

    fn deletions(&self) -> u32 {
        match self {
            Self::Dir(dir) => dir.deletions,
            Self::File { file, .. } => file.deletions,
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Dir(dir) => &dir.name,
            Self::File { name, .. } => name,
        }
    }
}

impl DirNode {
    fn new(name: String, path: String) -> Self {
        Self {
            name,
            path,
            children: Vec::new(),
            files: 0,
            additions: 0,
            deletions: 0,
        }
    }

    /// Calcula los totales de abajo arriba en una sola pasada (O(nodos)).
    fn totals(&mut self) {
        let (mut files, mut additions, mut deletions) = (0, 0u32, 0u32);
        for child in &mut self.children {
            if let Node::Dir(dir) = child {
                dir.totals();
            }
            files += child.file_count();
            additions = additions.saturating_add(child.additions());
            deletions = deletions.saturating_add(child.deletions());
        }
        self.files = files;
        self.additions = additions;
        self.deletions = deletions;
    }

    fn keys(&self, out: &mut Vec<String>) {
        out.push(self.path.clone());
        for child in &self.children {
            if let Node::Dir(dir) = child {
                dir.keys(out);
            }
        }
    }
}

/// Árbol de archivos. Se construye una vez por cambio de lista (memoizado en la UI).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileTree {
    roots: Vec<Node>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Dir,
    File,
}

/// Fila aplanada lista para renderizar con `role="treeitem"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    /// Clave estable dentro del árbol (`d:ruta` o `f:ruta`).
    pub key: String,
    pub name: String,
    /// Ruta completa: la del archivo o la del directorio.
    pub path: String,
    pub depth: usize,
    pub kind: RowKind,
    /// Solo para directorios.
    pub expanded: bool,
    /// Solo para archivos.
    pub file: Option<TreeFile>,
    pub files: usize,
    pub additions: u32,
    pub deletions: u32,
}

impl TreeRow {
    pub fn is_dir(&self) -> bool {
        self.kind == RowKind::Dir
    }
}

impl FileTree {
    pub fn build(files: impl IntoIterator<Item = TreeFile>) -> Self {
        let mut roots = Vec::new();
        for file in files {
            let segments = path_segments(&file.path);
            if !segments.is_empty() {
                insert(&mut roots, "", &segments, file);
            }
        }
        sort_nodes(&mut roots);
        for node in &mut roots {
            if let Node::Dir(dir) = node {
                dir.totals();
            }
        }
        Self { roots }
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    pub fn file_count(&self) -> usize {
        self.roots.iter().map(Node::file_count).sum()
    }

    pub fn additions(&self) -> u32 {
        self.roots.iter().map(Node::additions).sum()
    }

    pub fn deletions(&self) -> u32 {
        self.roots.iter().map(Node::deletions).sum()
    }

    /// Rutas de todas las carpetas, para «Contraer todo».
    pub fn dir_keys(&self) -> Vec<String> {
        let mut out = Vec::new();
        for node in &self.roots {
            if let Node::Dir(dir) = node {
                dir.keys(&mut out);
            }
        }
        out
    }

    /// Aplana el árbol respetando las carpetas colapsadas y el filtro.
    ///
    /// Con filtro activo se muestran solo los archivos que coinciden y sus carpetas
    /// antecesoras, forzando la expansión para que el resultado sea visible.
    pub fn rows(&self, collapsed: &HashSet<String>, filter: &str) -> Vec<TreeRow> {
        self.rows_counted(collapsed, filter).0
    }

    /// `rows` más el número de nodos visitados (#333: cada nodo se visita como mucho una vez).
    fn rows_counted(&self, collapsed: &HashSet<String>, filter: &str) -> (Vec<TreeRow>, usize) {
        let query = filter.trim().to_lowercase();
        let mut walker = Walker {
            collapsed,
            query: (!query.is_empty()).then_some(query.as_str()),
            out: Vec::new(),
            visits: 0,
        };
        walker.walk(&self.roots, 0);
        (walker.out, walker.visits)
    }
}

fn insert(nodes: &mut Vec<Node>, prefix: &str, segments: &[String], file: TreeFile) {
    let Some((head, rest)) = segments.split_first() else {
        return;
    };
    let path = if prefix.is_empty() {
        head.clone()
    } else {
        format!("{prefix}/{head}")
    };
    if rest.is_empty() {
        nodes.push(Node::File {
            name: head.clone(),
            file,
        });
        return;
    }
    let index = nodes
        .iter()
        .position(|node| matches!(node, Node::Dir(dir) if dir.path == path))
        .unwrap_or_else(|| {
            nodes.push(Node::Dir(DirNode::new(head.clone(), path.clone())));
            nodes.len() - 1
        });
    if let Node::Dir(dir) = &mut nodes[index] {
        insert(&mut dir.children, &path, rest, file);
    }
}

fn sort_nodes(nodes: &mut [Node]) {
    nodes.sort_by(|a, b| {
        let rank = |node: &Node| match node {
            Node::Dir(_) => 0,
            Node::File { .. } => 1,
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| lower(a.name()).cmp(&lower(b.name())))
            .then_with(|| a.name().cmp(b.name()))
    });
    for node in nodes.iter_mut() {
        if let Node::Dir(dir) = node {
            sort_nodes(&mut dir.children);
        }
    }
}

/// Recorrido en profundidad que aplana el árbol (#333: O(filas) sin filtro, O(nodos) con él).
struct Walker<'a> {
    collapsed: &'a HashSet<String>,
    /// Filtro ya normalizado; `None` sin filtro.
    query: Option<&'a str>,
    out: Vec<TreeRow>,
    visits: usize,
}

impl Walker<'_> {
    /// Pinta `nodes` y devuelve si alguno coincide con el filtro (siempre `true` sin filtro).
    ///
    /// Con filtro, la fila de cada carpeta se reserva antes de recorrer sus hijos y se
    /// descarta si ninguno coincide: así no hace falta una pasada previa de coincidencias.
    fn walk(&mut self, nodes: &[Node], depth: usize) -> bool {
        let mut any = false;
        for node in nodes {
            self.visits += 1;
            match node {
                Node::Dir(dir) => {
                    let expanded = self.query.is_some() || !self.collapsed.contains(&dir.path);
                    let at = self.out.len();
                    self.out.push(TreeRow {
                        key: format!("d:{}", dir.path),
                        name: dir.name.clone(),
                        path: dir.path.clone(),
                        depth,
                        kind: RowKind::Dir,
                        expanded,
                        file: None,
                        files: dir.files,
                        additions: dir.additions,
                        deletions: dir.deletions,
                    });
                    let matched = if expanded {
                        self.walk(&dir.children, depth + 1)
                    } else {
                        true
                    };
                    if matched {
                        any = true;
                    } else {
                        self.out.truncate(at);
                    }
                }
                Node::File { name, file } => {
                    if self.query.is_some_and(|query| !file.matches(query)) {
                        continue;
                    }
                    any = true;
                    self.out.push(TreeRow {
                        key: format!("f:{}", file.path),
                        name: name.clone(),
                        path: file.path.clone(),
                        depth,
                        kind: RowKind::File,
                        expanded: false,
                        file: Some(file.clone()),
                        files: 1,
                        additions: file.additions,
                        deletions: file.deletions,
                    });
                }
            }
        }
        any
    }
}

/// Archivos de un commit listos para el árbol.
pub fn commit_tree_files(files: &[CommitFileDto]) -> Vec<TreeFile> {
    files
        .iter()
        .map(|file| TreeFile {
            path: file.path.clone(),
            original_path: file.original_path.clone(),
            status: ChangeStatus::from_commit_code(&file.status),
            additions: file.additions,
            deletions: file.deletions,
            staged: None,
        })
        .collect()
}

/// Grupos del working tree que pinta la fila WIP (#94).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WipGroups {
    pub conflicted: Vec<TreeFile>,
    pub unstaged: Vec<TreeFile>,
    pub untracked: Vec<TreeFile>,
    pub staged: Vec<TreeFile>,
}

impl WipGroups {
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// Suma de las listas de `git status` (misma fórmula que la fila WIP de la spec).
    pub fn total(&self) -> usize {
        self.conflicted.len() + self.unstaged.len() + self.untracked.len() + self.staged.len()
    }

    pub fn pending(&self) -> usize {
        self.conflicted.len() + self.unstaged.len() + self.untracked.len()
    }

    pub fn summary(&self) -> String {
        let pending = self.pending();
        let staged = self.staged.len();
        match (pending, staged) {
            (0, 0) => t("files.no_pending"),
            (0, 1) => t("files.one_staged"),
            (0, n) => tf("files.n_staged", &[("n", n.to_string())]),
            (1, 0) => t("files.one_unstaged"),
            (n, 0) => tf("files.n_unstaged", &[("n", n.to_string())]),
            (1, 1) => t("files.one_each"),
            (1, n) => tf("files.one_n", &[("n", n.to_string())]),
            (n, 1) => tf("files.n_one", &[("n", n.to_string())]),
            (n, m) => tf("files.n_m", &[("n", n.to_string()), ("m", m.to_string())]),
        }
    }
}

/// Compone los grupos del panel WIP a partir de `VcStatus`.
pub fn wip_groups(status: &StatusDto) -> WipGroups {
    let conflicted = status
        .conflicted
        .iter()
        .map(|file| from_change(file, ChangeStatus::Conflicted, None))
        .collect();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();
    for file in &status.unstaged {
        if file.worktree == FileState::Untracked {
            untracked.push(from_change(file, ChangeStatus::Untracked, Some(false)));
        } else {
            unstaged.push(from_change(
                file,
                ChangeStatus::from_file_state(file.worktree, ChangeStatus::Modified),
                Some(false),
            ));
        }
    }
    let staged = status
        .staged
        .iter()
        .map(|file| {
            from_change(
                file,
                ChangeStatus::from_file_state(file.index, ChangeStatus::Modified),
                Some(true),
            )
        })
        .collect();
    WipGroups {
        conflicted,
        unstaged,
        untracked,
        staged,
    }
}

fn from_change(file: &FileChangeDto, status: ChangeStatus, staged: Option<bool>) -> TreeFile {
    TreeFile {
        path: file.path.clone(),
        original_path: file.original_path.clone(),
        status,
        additions: 0,
        deletions: 0,
        staged,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(path: &str, status: ChangeStatus) -> TreeFile {
        TreeFile::new(path, status)
    }

    fn change(
        path: &str,
        index: FileState,
        worktree: FileState,
        original: Option<&str>,
    ) -> FileChangeDto {
        FileChangeDto {
            path: path.into(),
            original_path: original.map(str::to_string),
            index,
            worktree,
        }
    }

    #[test]
    fn agrupa_rutas_anidadas_y_conserva_la_ruta_completa() {
        let tree = FileTree::build(vec![
            f("src/app.rs", ChangeStatus::Modified),
            f("src/components/ui.rs", ChangeStatus::Added),
            f("README.md", ChangeStatus::Modified),
        ]);
        assert_eq!(tree.file_count(), 3);
        let rows = tree.rows(&HashSet::new(), "");
        let paths: Vec<&str> = rows.iter().map(|row| row.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "src",
                "src/components",
                "src/components/ui.rs",
                "src/app.rs",
                "README.md"
            ]
        );
        assert_eq!(
            rows.iter().map(|row| row.depth).collect::<Vec<_>>(),
            vec![0, 1, 2, 1, 0]
        );
        assert_eq!(rows[0].files, 2);
        assert_eq!(rows[0].kind, RowKind::Dir);
        assert_eq!(rows[2].file.as_ref().unwrap().path, "src/components/ui.rs");
    }

    #[test]
    fn soporta_separadores_de_windows_y_mixtos() {
        let tree = FileTree::build(vec![
            f(r"src\windows\lib.rs", ChangeStatus::Modified),
            f("src/web/index.ts", ChangeStatus::Added),
        ]);
        let rows = tree.rows(&HashSet::new(), "");
        assert_eq!(
            rows.iter().map(|row| row.path.as_str()).collect::<Vec<_>>(),
            vec![
                "src",
                "src/web",
                "src/web/index.ts",
                "src/windows",
                r"src\windows\lib.rs"
            ]
        );
        assert_eq!(
            rows.last().unwrap().file.as_ref().unwrap().path,
            r"src\windows\lib.rs",
            "la ruta original no se reescribe"
        );
    }

    #[test]
    fn los_archivos_de_la_raiz_van_al_final_despues_de_las_carpetas() {
        let tree = FileTree::build(vec![
            f("z.txt", ChangeStatus::Modified),
            f("a/b.txt", ChangeStatus::Modified),
            f("a.txt", ChangeStatus::Added),
        ]);
        let rows = tree.rows(&HashSet::new(), "");
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            vec!["a", "b.txt", "a.txt", "z.txt"]
        );
        assert_eq!(rows[0].depth, 0);
        assert_eq!(rows[1].depth, 1);
    }

    #[test]
    fn orden_estable_e_insensible_a_mayusculas() {
        let tree = FileTree::build(vec![
            f("Zeta.rs", ChangeStatus::Modified),
            f("alpha.rs", ChangeStatus::Modified),
            f("Beta.rs", ChangeStatus::Modified),
        ]);
        let rows = tree.rows(&HashSet::new(), "");
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            vec!["alpha.rs", "Beta.rs", "Zeta.rs"]
        );
    }

    #[test]
    fn renombrados_muestran_origen_y_destino() {
        let mut file = f("nuevo.ts", ChangeStatus::Renamed);
        file.original_path = Some("viejo.ts".into());
        assert_eq!(file.display_name(), "viejo.ts → nuevo.ts");
        let tree = FileTree::build(vec![file]);
        let row = &tree.rows(&HashSet::new(), "")[0];
        assert_eq!(row.name, "nuevo.ts");
        assert_eq!(
            row.file.as_ref().unwrap().original_path.as_deref(),
            Some("viejo.ts")
        );
    }

    #[test]
    fn directorios_no_rastreados_con_barra_final_conservan_el_nombre() {
        // `git status` lista los directorios no rastreados (p. ej. worktrees anidados)
        // con barra final: el nombre visible no puede quedar vacío.
        let file = f(".worktrees/ci-limpieza/", ChangeStatus::Untracked);
        assert_eq!(file.display_name(), "ci-limpieza");
        let windows = f(r"carpeta\sub\", ChangeStatus::Untracked);
        assert_eq!(windows.display_name(), "sub");
        let tree = FileTree::build(vec![file]);
        let rows = tree.rows(&HashSet::new(), "");
        assert_eq!(rows[1].name, "ci-limpieza");
        assert_eq!(rows[1].file.as_ref().unwrap().display_name(), "ci-limpieza");
    }

    #[test]
    fn colision_entre_carpeta_y_archivo_no_pierde_ninguno() {
        let tree = FileTree::build(vec![
            f("src", ChangeStatus::Modified),
            f("src/lib.rs", ChangeStatus::Added),
        ]);
        let rows = tree.rows(&HashSet::new(), "");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].kind, RowKind::Dir);
        assert_eq!(rows[0].name, "src");
        assert_eq!(rows[1].name, "lib.rs");
        assert_eq!(rows[2].kind, RowKind::File);
        assert_eq!(rows[2].name, "src");
        assert_eq!(rows[2].key, "f:src");
        assert_eq!(rows[0].key, "d:src");
    }

    #[test]
    fn colapsar_y_expandir_carpetas() {
        let tree = FileTree::build(vec![
            f("a/b/c.rs", ChangeStatus::Modified),
            f("a/d.rs", ChangeStatus::Modified),
        ]);
        let all = tree.dir_keys();
        assert_eq!(all, vec!["a".to_string(), "a/b".to_string()]);
        let collapsed = HashSet::from(["a".to_string()]);
        let rows = tree.rows(&collapsed, "");
        assert_eq!(
            rows.iter().map(|row| row.path.as_str()).collect::<Vec<_>>(),
            vec!["a"]
        );
        assert!(!rows[0].expanded);
        let collapsed_all: HashSet<String> = all.into_iter().collect();
        assert!(tree.rows(&collapsed_all, "").iter().all(|row| row.is_dir()));
    }

    #[test]
    fn el_filtro_conserva_ancestros_y_expande() {
        let tree = FileTree::build(vec![
            f("src/app.rs", ChangeStatus::Modified),
            f("docs/guia.md", ChangeStatus::Added),
            f("tests/app_test.rs", ChangeStatus::Modified),
        ]);
        let collapsed = HashSet::from(["src".to_string()]);
        let rows = tree.rows(&collapsed, "APP");
        assert_eq!(
            rows.iter().map(|row| row.path.as_str()).collect::<Vec<_>>(),
            vec!["src", "src/app.rs", "tests", "tests/app_test.rs"]
        );
        assert!(rows[0].expanded, "el filtro fuerza la expansión");
        // También coincide por nombre aunque la ruta no contenga la consulta.
        let by_name = tree.rows(&HashSet::new(), "guia.md");
        assert_eq!(
            by_name
                .iter()
                .map(|row| row.path.as_str())
                .collect::<Vec<_>>(),
            vec!["docs", "docs/guia.md"]
        );
        let renamed = FileTree::build(vec![TreeFile {
            path: "nuevo.ts".into(),
            original_path: Some("viejo.ts".into()),
            status: ChangeStatus::Renamed,
            additions: 1,
            deletions: 0,
            staged: None,
        }]);
        assert_eq!(renamed.rows(&HashSet::new(), "viejo").len(), 1);
    }

    #[test]
    fn contadores_agregados_por_carpeta() {
        let tree = FileTree::build(vec![
            f("src/a.rs", ChangeStatus::Modified)
                .with_counts(3, 1)
                .with_staged(None),
            f("src/b.rs", ChangeStatus::Added).with_counts(7, 0),
            f("docs/x.md", ChangeStatus::Deleted).with_counts(0, 2),
        ]);
        assert_eq!(tree.file_count(), 3);
        assert_eq!(tree.additions(), 10);
        assert_eq!(tree.deletions(), 3);
        let rows = tree.rows(&HashSet::new(), "");
        let src = rows.iter().find(|row| row.path == "src").unwrap();
        assert_eq!((src.files, src.additions, src.deletions), (2, 10, 1));
    }

    #[test]
    fn mapea_codigos_y_estados_de_git() {
        assert_eq!(
            ChangeStatus::from_commit_code("R100"),
            ChangeStatus::Renamed
        );
        assert_eq!(ChangeStatus::from_commit_code("?"), ChangeStatus::Untracked);
        assert_eq!(ChangeStatus::from_commit_code(""), ChangeStatus::Modified);
        assert_eq!(ChangeStatus::Untracked.code(), "A");
        assert_eq!(ChangeStatus::Conflicted.css(), "conflicted");
        for status in [
            ChangeStatus::Added,
            ChangeStatus::Modified,
            ChangeStatus::Deleted,
            ChangeStatus::Renamed,
            ChangeStatus::Copied,
            ChangeStatus::Typechange,
            ChangeStatus::Untracked,
            ChangeStatus::Conflicted,
        ] {
            assert!(!status.label().is_empty());
            assert!(!status.css().is_empty());
        }
        assert_eq!(
            ChangeStatus::from_file_state(FileState::Untracked, ChangeStatus::Modified),
            ChangeStatus::Untracked
        );
        assert_eq!(
            ChangeStatus::from_file_state(FileState::Unmodified, ChangeStatus::Modified),
            ChangeStatus::Modified
        );
    }

    #[test]
    fn commit_y_wip_comparten_el_mismo_modelo() {
        let commit = commit_tree_files(&[
            CommitFileDto {
                path: "src/a.rs".into(),
                original_path: None,
                status: "R100".into(),
                additions: 2,
                deletions: 1,
            },
            CommitFileDto {
                path: "img.png".into(),
                original_path: None,
                status: "M".into(),
                additions: 0,
                deletions: 0,
            },
        ]);
        assert_eq!(commit.len(), 2);
        assert_eq!(commit[0].status, ChangeStatus::Renamed);
        assert_eq!(commit[0].staged, None);
        let tree = FileTree::build(commit);
        assert_eq!(tree.file_count(), 2);

        let status = StatusDto {
            branch: Some("main".into()),
            detached: false,
            head: None,
            upstream: None,
            ahead: 0,
            behind: 0,
            staged: vec![change(
                "src/a.rs",
                FileState::Modified,
                FileState::Unmodified,
                None,
            )],
            unstaged: vec![
                change("src/a.rs", FileState::Modified, FileState::Modified, None),
                change(
                    "nuevo.txt",
                    FileState::Untracked,
                    FileState::Untracked,
                    None,
                ),
            ],
            conflicted: vec![change(
                "conflicto.rs",
                FileState::Conflicted,
                FileState::Conflicted,
                None,
            )],
            operation: None,
            can_commit: true,
            submodules: Vec::new(),
        };
        let groups = wip_groups(&status);
        assert_eq!(
            groups.total(),
            4,
            "el archivo parcialmente preparado cuenta en ambos grupos"
        );
        assert_eq!(groups.staged.len(), 1);
        assert_eq!(groups.unstaged.len(), 1);
        assert_eq!(groups.untracked.len(), 1);
        assert_eq!(groups.conflicted.len(), 1);
        assert_eq!(groups.staged[0].staged, Some(true));
        assert_eq!(groups.untracked[0].status, ChangeStatus::Untracked);
        assert!(groups.summary().contains("preparado"));
        assert!(!groups.is_empty());
        assert!(WipGroups::default().is_empty());
    }

    /// Árbol profundo: `n` carpetas anidadas (`d0/d1/…`) con `per_dir` archivos en cada una.
    fn deep_tree(n: usize, per_dir: usize) -> (FileTree, usize) {
        let mut files = Vec::new();
        let mut prefix = String::new();
        for depth in 0..n {
            prefix.push_str(&format!("d{depth}/"));
            for i in 0..per_dir {
                files.push(f(
                    &format!("{prefix}f{depth}_{i}.rs"),
                    ChangeStatus::Modified,
                ));
            }
        }
        let nodes = n + n * per_dir;
        (FileTree::build(files), nodes)
    }

    #[test]
    fn f_04_filtrar_visita_cada_nodo_una_sola_vez() {
        // #333: los agregados vienen precalculados de `build`; `rows` no rescanea subárboles.
        let (tree, nodes) = deep_tree(200, 10);
        let (rows, visits) = tree.rows_counted(&HashSet::new(), "f199_");
        assert_eq!(rows.iter().filter(|r| !r.is_dir()).count(), 10);
        assert!(visits <= nodes, "{visits} visitas para {nodes} nodos");
        let (_, visits) = tree.rows_counted(&HashSet::new(), "");
        assert!(visits <= nodes, "{visits} visitas para {nodes} nodos");
    }

    #[test]
    fn f_04_los_agregados_precalculados_no_cambian_con_el_filtro() {
        let (tree, _) = deep_tree(3, 2);
        let rows = tree.rows(&HashSet::new(), "f2_");
        let root = rows.first().expect("carpeta raíz");
        assert_eq!(root.path, "d0");
        // La carpeta muestra sus totales reales aunque el filtro oculte archivos.
        assert_eq!(root.files, 6);
        assert_eq!(rows.iter().filter(|r| !r.is_dir()).count(), 2);
        assert_eq!(tree.file_count(), 6);
    }

    #[test]
    fn f_04_una_carpeta_colapsada_no_se_recorre() {
        let (tree, _) = deep_tree(50, 4);
        let collapsed: HashSet<String> = ["d0".to_string()].into();
        let (rows, visits) = tree.rows_counted(&collapsed, "");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].files, 200);
        assert_eq!(visits, 1);
    }
}
