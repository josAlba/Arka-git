//! F-53: catálogo de comandos, filtrado por contexto y búsqueda difusa (lógica pura).
//!
//! La paleta solo pinta y ejecuta; el ranking y la disponibilidad viven aquí para poder
//! probarlos sin navegador.

use crate::i18n::{t, tf, ts};
use crate::shortcuts::ShortcutAction;

/// Acción que ejecutará la UI al elegir un comando.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandId {
    Shortcuts,
    Settings,
    ToggleTheme,
    Projects,
    OpenRepo,
    CloseRepo,
    ViewHistory,
    GraphFocus,
    ViewChanges,
    ViewActivity,
    ViewGitHub,
    ViewHealth,
    ToggleTerminal,
    ToggleAudit,
    ToggleAssistant,
    Fetch,
    Pull,
    Push,
    Commit,
    NewBranch,
    Stash,
    StashPop,
    NewTag,
    NewWorktree,
    Optimize,
    /// F-25.2: deshacer la última operación hecha desde Arka.
    Undo,
    /// F-25.1: vista Reflog.
    ViewReflog,
    /// F-30: comparar dos ramas, tags o commits.
    CompareRefs,
    /// #280: revelar el tip de una rama en el grafo (proveedor de ramas).
    RevealBranch,
    /// #280: revelar un commit ya cargado en el grafo (proveedor de commits).
    RevealCommit,
    /// #280: abrir un archivo con cambios en la vista Cambios (proveedor de archivos).
    OpenFile,
    /// #372: abrir la vista central del historial de un archivo (proveedor de archivos).
    FileHistory,
    /// #361: «Añadir repositorio» (abrir, clonar, crear…).
    AddRepository,
    /// #363: aplica al Historial el filtro de los chips de la paleta.
    ShowInGraph,
    /// #375: editor de `.gitignore`/`.gitattributes` (F-27.3), también con el repo limpio,
    /// cuando la pestaña Cambios está oculta.
    IgnoreRules,
}

/// #280: destino concreto de los resultados que aportan los proveedores dinámicos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandTarget {
    Branch {
        name: String,
        head: String,
    },
    Commit {
        hash: String,
    },
    File {
        path: String,
        staged: bool,
    },
    /// #372: historial de un archivo concreto.
    FileHistory {
        path: String,
    },
    /// #363: filtro del historial que equivale a los chips de la paleta.
    Filter(arka_contract::HistoryFilterDto),
}

/// Comando visible en la paleta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub id: CommandId,
    pub title: String,
    pub section: &'static str,
    pub keywords: Vec<&'static str>,
    pub shortcut: Option<ShortcutAction>,
    /// Ruta destino para los comandos dinámicos «abrir/cerrar repositorio».
    pub repo: Option<String>,
    pub requires_staged: bool,
    /// #280: rama, commit o archivo al que apunta un resultado dinámico.
    pub target: Option<CommandTarget>,
    /// #280: texto secundario visible y buscable (hash corto, autor, estado…).
    pub detail: Option<String>,
}

impl CommandSpec {
    pub fn new(
        id: CommandId,
        title: impl Into<String>,
        section: &'static str,
        keywords: &[&'static str],
    ) -> Self {
        Self {
            id,
            title: title.into(),
            section,
            keywords: keywords.to_vec(),
            shortcut: None,
            repo: None,
            requires_staged: false,
            target: None,
            detail: None,
        }
    }

    pub fn with_target(mut self, target: CommandTarget) -> Self {
        self.target = Some(target);
        self
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// #280: los resultados de ramas, commits y archivos solo salen al buscar.
    pub fn is_dynamic(&self) -> bool {
        self.target.is_some()
    }

    pub fn with_shortcut(mut self, shortcut: ShortcutAction) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    pub fn with_repo(mut self, repo: impl Into<String>) -> Self {
        self.repo = Some(repo.into());
        self
    }

    pub fn staged_only(mut self) -> Self {
        self.requires_staged = true;
        self
    }
}

/// Contexto mínimo para decidir qué comandos tiene sentido ofrecer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommandContext {
    pub has_repo: bool,
    pub has_staged: bool,
}

fn requires_repo(id: CommandId) -> bool {
    !matches!(
        id,
        CommandId::Shortcuts
            | CommandId::Settings
            | CommandId::ToggleTheme
            | CommandId::Projects
            | CommandId::OpenRepo
            | CommandId::CloseRepo
            | CommandId::AddRepository
    )
}

/// Catálogo completo. El orden es el que se muestra con la búsqueda vacía.
pub fn catalog() -> Vec<CommandSpec> {
    use CommandId as C;
    use ShortcutAction as S;

    vec![
        CommandSpec::new(
            C::Projects,
            t("commands.projects"),
            ts("commands.section_general"),
            &[
                "repositorios",
                "inicio",
                "tarjetas",
                "dashboard",
                "projects",
                "home",
                "cards",
            ],
        ),
        CommandSpec::new(
            C::AddRepository,
            t("shortcuts.add_repository"),
            ts("commands.section_general"),
            &[
                "clonar",
                "nuevo",
                "abrir",
                "crear",
                "inicializar",
                "clone",
                "new",
                "open",
                "create",
                "init",
            ],
        )
        .with_shortcut(S::AddRepository),
        CommandSpec::new(
            C::Settings,
            t("commands.settings"),
            ts("commands.section_general"),
            &[
                "preferencias",
                "configuración",
                "opciones",
                "settings",
                "preferences",
                "options",
            ],
        )
        .with_shortcut(S::Settings),
        CommandSpec::new(
            C::ToggleTheme,
            t("commands.theme"),
            ts("commands.section_general"),
            &[
                "apariencia",
                "tema",
                "dark",
                "light",
                "colores",
                "appearance",
                "theme",
                "colors",
            ],
        ),
        CommandSpec::new(
            C::ViewHistory,
            t("commands.history"),
            ts("commands.section_navigation"),
            &["grafo", "commits", "log", "historial", "graph", "history"],
        )
        .with_shortcut(S::ViewHistory),
        CommandSpec::new(
            C::GraphFocus,
            t("commands.graph_focus"),
            ts("commands.section_navigation"),
            &[
                "grafo",
                "metro",
                "mapa",
                "inmersivo",
                "expandir",
                "graph",
                "map",
                "immersive",
                "expand",
            ],
        )
        .with_shortcut(S::GraphFocus),
        CommandSpec::new(
            C::ViewChanges,
            t("commands.changes"),
            ts("commands.section_navigation"),
            &[
                "staging",
                "staged",
                "diff",
                "working tree",
                "archivos",
                "changes",
                "files",
            ],
        )
        .with_shortcut(S::ViewChanges),
        CommandSpec::new(
            C::ViewActivity,
            t("commands.activity"),
            ts("commands.section_navigation"),
            &[
                "heatmap",
                "calendario",
                "mapa",
                "contribuciones",
                "activity",
                "calendar",
                "contributions",
            ],
        )
        .with_shortcut(S::ViewActivity),
        CommandSpec::new(
            C::ViewGitHub,
            t("commands.github"),
            ts("commands.section_navigation"),
            &["prs", "issues", "pull requests", "repos", "github"],
        )
        .with_shortcut(S::ViewGitHub),
        CommandSpec::new(
            C::ViewHealth,
            t("commands.health"),
            ts("commands.section_navigation"),
            &[
                "mantenimiento",
                "tamaño",
                "objetos",
                "gc",
                "fsck",
                "optimizar",
                "health",
                "maintenance",
                "size",
                "objects",
                "optimize",
            ],
        )
        .with_shortcut(S::ViewHealth),
        CommandSpec::new(
            C::ToggleTerminal,
            t("commands.terminal"),
            ts("commands.section_panels"),
            &["pty", "shell", "consola", "terminal", "console", "panel"],
        )
        .with_shortcut(S::Terminal),
        CommandSpec::new(
            C::ToggleAudit,
            t("commands.audit"),
            ts("commands.section_panels"),
            &[
                "comandos",
                "log",
                "auditoría",
                "historial de comandos",
                "audit",
                "commands",
            ],
        ),
        CommandSpec::new(
            C::ToggleAssistant,
            t("commands.assistant"),
            ts("commands.section_panels"),
            &["ia", "chat", "ai", "asistente", "assistant"],
        )
        .with_shortcut(S::Assistant),
        CommandSpec::new(
            C::Commit,
            t("commands.commit"),
            ts("commands.section_repository"),
            &[
                "commit",
                "guardar cambios",
                "mensaje",
                "staged",
                "save changes",
                "message",
            ],
        )
        .with_shortcut(S::Commit)
        .staged_only(),
        CommandSpec::new(
            C::Fetch,
            t("commands.fetch"),
            ts("commands.section_repository"),
            &[
                "traer",
                "descargar",
                "remoto",
                "fetch",
                "download",
                "update",
                "remote",
            ],
        )
        .with_shortcut(S::Fetch),
        CommandSpec::new(
            C::Pull,
            t("commands.pull"),
            ts("commands.section_repository"),
            &[
                "actualizar",
                "bajar",
                "fusionar",
                "merge",
                "rebase",
                "pull",
                "update",
                "remote",
            ],
        )
        .with_shortcut(S::Pull),
        CommandSpec::new(
            C::Push,
            t("commands.push"),
            ts("commands.section_repository"),
            &[
                "subir", "publicar", "remoto", "push", "upload", "publish", "remote",
            ],
        )
        .with_shortcut(S::Push),
        CommandSpec::new(
            C::NewBranch,
            t("commands.new_branch"),
            ts("commands.section_repository"),
            &[
                "branch",
                "crear rama",
                "cambiar rama",
                "new branch",
                "switch branch",
            ],
        ),
        CommandSpec::new(
            C::Stash,
            t("commands.stash"),
            ts("commands.section_repository"),
            &["aparcar", "guardar", "stash", "save", "park"],
        ),
        CommandSpec::new(
            C::StashPop,
            t("commands.stash_pop"),
            ts("commands.section_repository"),
            &["sacar", "aplicar", "pop", "stash", "restore", "apply"],
        ),
        CommandSpec::new(
            C::NewTag,
            t("commands.new_tag"),
            ts("commands.section_repository"),
            &["etiqueta", "release", "versión", "tag", "label", "version"],
        ),
        CommandSpec::new(
            C::NewWorktree,
            t("commands.new_worktree"),
            ts("commands.section_repository"),
            &[
                "árbol de trabajo",
                "worktree",
                "carpeta",
                "rama",
                "working tree",
                "folder",
                "branch",
            ],
        ),
        CommandSpec::new(
            C::Optimize,
            t("commands.optimize"),
            ts("commands.section_repository"),
            &[
                "gc",
                "limpiar",
                "comprimir",
                "mantenimiento",
                "optimizar",
                "clean",
                "compress",
                "optimize",
            ],
        ),
        CommandSpec::new(
            C::Undo,
            t("commands.undo"),
            ts("commands.section_repository"),
            &[
                "deshacer",
                "revertir",
                "recuperar",
                "reflog",
                "undo",
                "revert",
                "recover",
            ],
        ),
        CommandSpec::new(
            C::IgnoreRules,
            t("commands.ignore_rules"),
            ts("commands.section_repository"),
            &[
                "gitignore",
                "gitattributes",
                "ignorar",
                "reglas",
                "ignore",
                "rules",
                "attributes",
            ],
        ),
        CommandSpec::new(
            C::ViewReflog,
            t("commands.reflog"),
            ts("commands.section_navigation"),
            &[
                "reflog",
                "historial de head",
                "recuperar",
                "restaurar",
                "head history",
                "recover",
                "restore",
            ],
        ),
        CommandSpec::new(
            C::CompareRefs,
            t("commands.compare"),
            ts("commands.section_navigation"),
            &[
                "comparar",
                "diferencias",
                "ramas",
                "tags",
                "ahead",
                "behind",
                "merge base",
                "compare",
                "diff",
                "branches",
            ],
        ),
        CommandSpec::new(
            C::Shortcuts,
            t("commands.shortcuts"),
            ts("commands.section_help"),
            &["shortcuts", "ayuda", "teclas", "keyboard", "help", "keys"],
        )
        .with_shortcut(S::Help),
    ]
}

/// Filtra el catálogo según el contexto (repo abierto y cambios preparados).
pub fn available_commands(context: &CommandContext) -> Vec<CommandSpec> {
    catalog()
        .into_iter()
        .filter(|spec| {
            (!requires_repo(spec.id) || context.has_repo)
                && (!spec.requires_staged || context.has_staged)
        })
        .collect()
}

/// Comando + puntuación de la búsqueda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandMatch {
    pub spec: CommandSpec,
    pub score: i32,
}

/// Grupo de resultados para pintar secciones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandGroup {
    pub section: &'static str,
    pub items: Vec<CommandMatch>,
}

/// Minúsculas, sin acentos y con espacios normalizados.
pub fn normalize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        for lower in c.to_lowercase() {
            let mapped = match lower {
                'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
                'é' | 'è' | 'ë' | 'ê' => 'e',
                'í' | 'ì' | 'ï' | 'î' => 'i',
                'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
                'ú' | 'ù' | 'ü' | 'û' => 'u',
                'ñ' => 'n',
                'ç' => 'c',
                other => other,
            };
            out.push(mapped);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Tipo de coincidencia, de más débil a más fuerte (#280).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchKind {
    Subsequence,
    Tokens,
    Substring,
    WordStart,
    Prefix,
    Exact,
}

/// Campo del comando en el que se ha encontrado la consulta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchField {
    Title,
    Keyword,
    Section,
}

/// #280: banda de puntuación por campo y tipo. El título gana a los sinónimos cuando la
/// consulta empieza una de sus palabras («rama» → «Nueva rama» antes que «Nuevo worktree»,
/// que solo la tiene como sinónimo). Dentro de una banda, la penalización (< 50) desempata.
fn band(field: MatchField, kind: MatchKind) -> i32 {
    use MatchField as F;
    use MatchKind as K;
    match (field, kind) {
        (F::Title, K::Exact) => 1000,
        (F::Title, K::Prefix) => 950,
        (F::Title, K::WordStart) => 900,
        (F::Keyword, K::Exact) => 850,
        (F::Keyword, K::Prefix) => 800,
        (F::Keyword, K::WordStart) => 750,
        (F::Title, K::Substring) => 700,
        (F::Section, K::Exact) => 650,
        (F::Section, K::Prefix | K::WordStart) => 620,
        (F::Keyword, K::Substring) => 600,
        (F::Title, K::Tokens) => 550,
        (F::Keyword, K::Tokens) => 500,
        (F::Section, K::Substring) => 450,
        (F::Section, K::Tokens) => 400,
        (F::Title, K::Subsequence) => 300,
        (F::Keyword, K::Subsequence) => 200,
        (F::Section, K::Subsequence) => 100,
    }
}

const MAX_PENALTY: i32 = 49;

fn is_separator(c: char) -> bool {
    matches!(c, ' ' | '-' | '_' | '/' | '.' | '(' | ':' | '·')
}

/// Clasifica una coincidencia entre textos ya normalizados (puro, #280).
pub fn classify(haystack: &str, needle: &str) -> Option<(MatchKind, i32)> {
    if needle.is_empty() || haystack == needle {
        return Some((MatchKind::Exact, 0));
    }
    if let Some(rest) = haystack.strip_prefix(needle) {
        return Some((
            MatchKind::Prefix,
            (rest.chars().count() as i32).min(MAX_PENALTY),
        ));
    }
    let mut first: Option<usize> = None;
    for (byte, _) in haystack.match_indices(needle) {
        let before = &haystack[..byte];
        let position = (before.chars().count() as i32).min(MAX_PENALTY);
        if before.chars().next_back().is_some_and(is_separator) {
            return Some((MatchKind::WordStart, position));
        }
        first.get_or_insert(position as usize);
    }
    if let Some(position) = first {
        return Some((MatchKind::Substring, position as i32));
    }
    let tokens: Vec<&str> = needle.split_whitespace().collect();
    if tokens.len() > 1
        && tokens
            .iter()
            .all(|token| classify(haystack, token).is_some_and(|(k, _)| k > MatchKind::Tokens))
    {
        return Some((MatchKind::Tokens, 0));
    }
    subsequence_score(haystack, needle).map(|score| {
        (
            MatchKind::Subsequence,
            (MAX_PENALTY - score / 10).clamp(0, MAX_PENALTY),
        )
    })
}

/// Puntuación difusa de un texto suelto: exacto > prefijo > palabra > subcadena > subsecuencia.
pub fn fuzzy_score(haystack: &str, needle: &str) -> Option<i32> {
    let haystack = normalize(haystack);
    let needle = normalize(needle);
    classify(&haystack, &needle).map(|(kind, penalty)| band(MatchField::Title, kind) - penalty)
}

fn subsequence_score(haystack: &str, needle: &str) -> Option<i32> {
    let hay: Vec<char> = haystack.chars().collect();
    let needle: Vec<char> = needle.chars().collect();
    if needle.is_empty() {
        return Some(0);
    }
    let mut indices = Vec::with_capacity(needle.len());
    let mut cursor = 0usize;
    for wanted in needle {
        let found = hay
            .iter()
            .enumerate()
            .skip(cursor)
            .find_map(|(i, c)| (*c == wanted).then_some(i))?;
        indices.push(found);
        cursor = found + 1;
    }
    let mut score = 300i32;
    let mut previous: Option<usize> = None;
    for &index in &indices {
        if let Some(prev) = previous {
            if index == prev + 1 {
                score += 25;
            } else {
                score -= (index - prev - 1) as i32 * 3;
            }
        }
        let word_start = index == 0 || is_separator(hay[index - 1]);
        if word_start {
            score += 15;
        }
        previous = Some(index);
    }
    let extra = hay.len().saturating_sub(indices.len()) as i32;
    Some((score - extra / 4).max(1))
}

fn field_score(text: &str, query: &str, field: MatchField) -> Option<i32> {
    classify(&normalize(text), query).map(|(kind, penalty)| band(field, kind) - penalty)
}

fn command_score(spec: &CommandSpec, query: &str) -> Option<i32> {
    let title = field_score(&spec.title, query, MatchField::Title);
    let keyword = spec
        .keywords
        .iter()
        .copied()
        .chain(spec.detail.as_deref())
        .filter_map(|keyword| field_score(keyword, query, MatchField::Keyword))
        .max();
    let section = field_score(spec.section, query, MatchField::Section);
    title.max(keyword).max(section)
}

/// Ordena por relevancia. Con la consulta vacía conserva el orden del catálogo.
pub fn rank_commands(commands: &[CommandSpec], query: &str) -> Vec<CommandMatch> {
    let query = normalize(query);
    if query.is_empty() {
        return commands
            .iter()
            .cloned()
            .map(|spec| CommandMatch { spec, score: 0 })
            .collect();
    }
    let mut matches: Vec<CommandMatch> = commands
        .iter()
        .filter_map(|spec| {
            command_score(spec, &query).map(|score| CommandMatch {
                spec: spec.clone(),
                score,
            })
        })
        .collect();
    // `sort_by_key` es estable: a igual puntuación se respeta el orden del catálogo.
    matches.sort_by_key(|item| std::cmp::Reverse(item.score));
    matches
}

/// Resultados de cada proveedor dinámico (ramas, commits, archivos) que caben en la paleta.
pub const DYNAMIC_LIMIT: usize = 8;

/// #280: ranking de la paleta. Con la consulta vacía solo salen los comandos (no cientos de
/// commits); al buscar, los resultados dinámicos exigen algo más que una subsecuencia suelta
/// y cada proveedor aporta como mucho `limit` resultados.
pub fn rank_palette(commands: &[CommandSpec], query: &str, limit: usize) -> Vec<CommandMatch> {
    if normalize(query).is_empty() {
        let fixed: Vec<CommandSpec> = commands
            .iter()
            .filter(|spec| !spec.is_dynamic())
            .cloned()
            .collect();
        return rank_commands(&fixed, query);
    }
    let weak = band(MatchField::Title, MatchKind::Subsequence);
    let mut per_section: Vec<(&'static str, usize)> = Vec::new();
    rank_commands(commands, query)
        .into_iter()
        .filter(|item| {
            if !item.spec.is_dynamic() {
                return true;
            }
            if item.score <= weak {
                return false;
            }
            let section = item.spec.section;
            let index = match per_section.iter().position(|(s, _)| *s == section) {
                Some(index) => index,
                None => {
                    per_section.push((section, 0));
                    per_section.len() - 1
                }
            };
            per_section[index].1 += 1;
            per_section[index].1 <= limit
        })
        .collect()
}

/// #280: proveedor de ramas (locales y remotas de `VcBranches`).
pub fn branch_commands(branches: &[arka_contract::BranchDto]) -> Vec<CommandSpec> {
    branches
        .iter()
        .map(|branch| {
            let detail = if branch.is_current {
                t("commands.branch_current")
            } else if branch.kind == arka_contract::BranchKind::Remote {
                t("commands.branch_remote")
            } else {
                t("commands.branch_local")
            };
            CommandSpec::new(
                CommandId::RevealBranch,
                branch.short_name.clone(),
                ts("commands.section_branches"),
                &["rama", "branch"],
            )
            .with_detail(detail)
            .with_target(CommandTarget::Branch {
                name: branch.short_name.clone(),
                head: branch.head.clone(),
            })
        })
        .collect()
}

/// #280: proveedor de commits ya cargados (primera página de `VcHistory`).
pub fn commit_commands(rows: &[arka_contract::GraphRowDto]) -> Vec<CommandSpec> {
    rows.iter()
        .map(|row| {
            CommandSpec::new(
                CommandId::RevealCommit,
                row.summary.clone(),
                ts("commands.section_commits"),
                &[],
            )
            .with_detail(format!("{} · {}", row.short_hash, row.author_name))
            .with_target(CommandTarget::Commit {
                hash: row.hash.clone(),
            })
        })
        .collect()
}

/// #363: «Mostrar solo estos en el grafo · N commits» (con `limit` resultados se muestra «N+»).
pub fn show_in_graph_command(
    filter: arka_contract::HistoryFilterDto,
    found: usize,
    limit: usize,
) -> CommandSpec {
    let n = if found >= limit {
        format!("{limit}+")
    } else {
        found.to_string()
    };
    CommandSpec::new(
        CommandId::ShowInGraph,
        if found == 1 {
            tf("palette.show_in_graph_one", &[("n", n)])
        } else {
            tf("palette.show_in_graph_many", &[("n", n)])
        },
        ts("palette.section_filter"),
        &[],
    )
    .with_target(CommandTarget::Filter(filter))
}

/// Archivos de un estado, si se abren como preparados y su etiqueta.
type FileGroup<'a> = (&'a [arka_contract::FileChangeDto], bool, fn() -> String);

/// #280: proveedor de archivos con cambios (de `VcStatus`), sin duplicar los que están a la
/// vez preparados y sin preparar: se abre la versión sin preparar, que es la que se edita.
pub fn file_commands(status: &arka_contract::StatusDto) -> Vec<CommandSpec> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    let groups: [FileGroup<'_>; 3] = [
        (&status.conflicted, false, || t("commands.file_conflicted")),
        (&status.unstaged, false, || t("commands.file_unstaged")),
        (&status.staged, true, || t("commands.file_staged")),
    ];
    for (files, staged, label) in groups {
        for file in files {
            if seen.contains(&file.path.as_str()) {
                continue;
            }
            seen.push(&file.path);
            let detail = label();
            out.push(
                CommandSpec::new(
                    CommandId::OpenFile,
                    file.path.clone(),
                    ts("commands.section_files"),
                    &["archivo", "file"],
                )
                .with_detail(detail)
                .with_target(CommandTarget::File {
                    path: file.path.clone(),
                    staged,
                }),
            );
        }
    }
    out
}

/// #372: proveedor de «Historial de `ruta`» para los archivos con cambios (mismo orden único
/// que `file_commands`, sin repetir archivos preparados y sin preparar).
pub fn file_history_commands(status: &arka_contract::StatusDto) -> Vec<CommandSpec> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    let groups: [FileGroup<'_>; 3] = [
        (&status.conflicted, false, || t("commands.file_conflicted")),
        (&status.unstaged, false, || t("commands.file_unstaged")),
        (&status.staged, true, || t("commands.file_staged")),
    ];
    for (files, _, label) in groups {
        for file in files {
            if seen.contains(&file.path.as_str()) {
                continue;
            }
            seen.push(&file.path);
            out.push(
                CommandSpec::new(
                    CommandId::FileHistory,
                    tf("commands.file_history", &[("path", file.path.clone())]),
                    ts("commands.section_files"),
                    &["historial", "archivo", "history", "file", "log"],
                )
                .with_detail(label())
                .with_target(CommandTarget::FileHistory {
                    path: file.path.clone(),
                }),
            );
        }
    }
    out
}

/// Agrupa por sección en el orden en que aparece cada sección en el ranking.
pub fn group_matches(matches: Vec<CommandMatch>) -> Vec<CommandGroup> {
    let mut groups: Vec<CommandGroup> = Vec::new();
    for item in matches {
        if let Some(group) = groups.iter_mut().find(|g| g.section == item.spec.section) {
            group.items.push(item);
        } else {
            groups.push(CommandGroup {
                section: item.spec.section,
                items: vec![item],
            });
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::HistoryFilterDto;

    fn titles(matches: &[CommandMatch]) -> Vec<&str> {
        matches.iter().map(|m| m.spec.title.as_str()).collect()
    }

    fn find<'a>(matches: &'a [CommandMatch], title_part: &str) -> &'a CommandMatch {
        matches
            .iter()
            .find(|m| m.spec.title.contains(title_part))
            .unwrap_or_else(|| panic!("no aparece «{title_part}» en {:?}", titles(matches)))
    }

    #[test]
    fn f_53_consulta_vacia_conserva_el_catalogo() {
        let catalog = catalog();
        let ranked = rank_commands(&catalog, "  ");
        assert_eq!(ranked.len(), catalog.len());
        assert_eq!(
            titles(&ranked),
            catalog.iter().map(|s| s.title.as_str()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn f_53_el_titulo_exacto_gana() {
        let ranked = rank_commands(&catalog(), "Optimizar repositorio");
        assert_eq!(ranked[0].spec.id, CommandId::Optimize);
    }

    #[test]
    fn f_53_busca_por_sinonimos() {
        let ranked = rank_commands(&catalog(), "subir");
        assert_eq!(find(&ranked, "Publicar").spec.id, CommandId::Push);

        // #283: el verbo git sigue encontrando la acción con su nombre en español.
        let ranked = rank_commands(&catalog(), "fetch");
        assert_eq!(find(&ranked, "Traer").spec.id, CommandId::Fetch);

        let ranked = rank_commands(&catalog(), "heatmap");
        assert_eq!(find(&ranked, "Actividad").spec.id, CommandId::ViewActivity);
    }

    #[test]
    fn f_25_deshacer_y_reflog_estan_en_la_paleta_y_requieren_repo() {
        let ranked = rank_commands(&catalog(), "deshacer");
        assert_eq!(ranked[0].spec.id, CommandId::Undo);
        let ranked = rank_commands(&catalog(), "reflog");
        assert!(ranked.iter().any(|m| m.spec.id == CommandId::ViewReflog));
        assert!(requires_repo(CommandId::Undo));
        assert!(
            available_commands(&CommandContext::default())
                .iter()
                .all(|c| c.id != CommandId::Undo)
        );
    }

    #[test]
    fn i375_reglas_de_ignorado_estan_en_la_paleta_sin_pasar_por_cambios() {
        let ranked = rank_commands(&catalog(), "gitignore");
        assert_eq!(ranked[0].spec.id, CommandId::IgnoreRules);
        assert!(requires_repo(CommandId::IgnoreRules));
        let ctx = CommandContext {
            has_repo: true,
            has_staged: false,
        };
        assert!(
            available_commands(&ctx)
                .iter()
                .any(|c| c.id == CommandId::IgnoreRules)
        );
    }

    #[test]
    fn f_30_comparar_refs_esta_en_la_paleta_y_requiere_repo() {
        let ranked = rank_commands(&catalog(), "comparar");
        assert_eq!(ranked[0].spec.id, CommandId::CompareRefs);
        let ranked = rank_commands(&catalog(), "merge base");
        assert!(ranked.iter().any(|m| m.spec.id == CommandId::CompareRefs));
        assert!(requires_repo(CommandId::CompareRefs));
    }

    #[test]
    fn f_53_busca_por_seccion() {
        let ranked = rank_commands(&catalog(), "paneles");
        assert!(!ranked.is_empty());
        assert!(ranked.iter().all(|m| m.spec.section == "Paneles"));
    }

    #[test]
    fn f_53_ignora_acentos_y_mayusculas() {
        let ranked = rank_commands(&catalog(), "AUDITORIA");
        assert_eq!(find(&ranked, "auditoría").spec.id, CommandId::ToggleAudit);

        let ranked = rank_commands(&catalog(), "version");
        assert_eq!(find(&ranked, "Nuevo tag").spec.id, CommandId::NewTag);
    }

    #[test]
    fn f_53_encuentra_subsecuencias() {
        assert!(fuzzy_score("Historial", "hstr").is_some());
        let ranked = rank_commands(&catalog(), "hstr");
        assert!(ranked.iter().any(|m| m.spec.id == CommandId::ViewHistory));
    }

    #[test]
    fn f_53_tolera_palabras_en_otro_orden() {
        let ranked = rank_commands(&catalog(), "rama nueva");
        assert_eq!(find(&ranked, "Nueva rama").spec.id, CommandId::NewBranch);
    }

    #[test]
    fn f_53_sin_resultados() {
        assert!(rank_commands(&catalog(), "zzzz-no-existe").is_empty());
    }

    #[test]
    fn f_53_oculta_acciones_de_repo_sin_repo() {
        let context = CommandContext {
            has_repo: false,
            has_staged: false,
        };
        let commands = available_commands(&context);
        assert!(commands.iter().all(|c| !requires_repo(c.id)));
        assert!(commands.iter().any(|c| c.id == CommandId::Projects));
        assert!(!commands.iter().any(|c| c.id == CommandId::Fetch));
    }

    #[test]
    fn i363_show_in_graph_carries_the_filter_and_count() {
        let filter = HistoryFilterDto {
            author: Some("mei".into()),
            ..HistoryFilterDto::default()
        };
        let spec = show_in_graph_command(filter.clone(), 3, 200);
        assert_eq!(spec.id, CommandId::ShowInGraph);
        assert_eq!(spec.target, Some(CommandTarget::Filter(filter.clone())));
        assert!(spec.title.contains('3'), "{}", spec.title);
        let capped = show_in_graph_command(filter.clone(), 200, 200);
        assert!(capped.title.contains("200+"), "{}", capped.title);
        let one = show_in_graph_command(filter, 1, 200);
        assert!(one.title.ends_with("1 commit"), "singular: {}", one.title);
    }

    #[test]
    fn i361_add_repository_without_repo_and_by_synonym() {
        let commands = available_commands(&CommandContext {
            has_repo: false,
            has_staged: false,
        });
        let add = commands
            .iter()
            .find(|c| c.id == CommandId::AddRepository)
            .expect("disponible sin repositorio");
        assert_eq!(add.shortcut, Some(ShortcutAction::AddRepository));
        let ranked = rank_commands(&commands, "clonar");
        assert_eq!(
            ranked.first().map(|m| m.spec.id),
            Some(CommandId::AddRepository)
        );
    }

    #[test]
    fn f_53_commit_solo_con_cambios_preparados() {
        let sin_staged = available_commands(&CommandContext {
            has_repo: true,
            has_staged: false,
        });
        assert!(!sin_staged.iter().any(|c| c.id == CommandId::Commit));

        let con_staged = available_commands(&CommandContext {
            has_repo: true,
            has_staged: true,
        });
        assert!(con_staged.iter().any(|c| c.id == CommandId::Commit));
    }

    #[test]
    fn f_53_agrupa_por_seccion_sin_duplicarla() {
        let ranked = rank_commands(&catalog(), "commit");
        let groups = group_matches(ranked);
        let sections: Vec<&str> = groups.iter().map(|g| g.section).collect();
        let mut unique = sections.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(sections.len(), unique.len());
    }

    #[test]
    fn f_53_los_comandos_dinamicos_se_pueden_buscar_por_nombre() {
        let dynamic = CommandSpec::new(
            CommandId::OpenRepo,
            "Abrir arka-git",
            "Repositorios abiertos",
            &["pestaña", "repositorio"],
        )
        .with_repo("/repos/arka-git");
        let ranked = rank_commands(&[dynamic], "arka");
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].spec.repo.as_deref(), Some("/repos/arka-git"));
    }

    fn branch(
        short: &str,
        kind: arka_contract::BranchKind,
        current: bool,
    ) -> arka_contract::BranchDto {
        arka_contract::BranchDto {
            name: format!("refs/heads/{short}"),
            short_name: short.into(),
            kind,
            remote: None,
            head: format!("{short}-head"),
            is_current: current,
            upstream: None,
            ahead: 0,
            behind: 0,
            counterpart: false,
        }
    }

    fn row(hash: &str, summary: &str) -> arka_contract::GraphRowDto {
        arka_contract::GraphRowDto {
            hash: hash.into(),
            short_hash: hash[..7].into(),
            parents: vec![],
            summary: summary.into(),
            author_name: "Ana".into(),
            author_email: "ana@example.com".into(),
            date: String::new(),
            refs: vec![],
            lane: 0,
            color: 0,
            edges: vec![],
            width: 1,
            worktrees: vec![],
            unpushed: false,
            remote_only: false,
        }
    }

    fn change(path: &str) -> arka_contract::FileChangeDto {
        arka_contract::FileChangeDto {
            path: path.into(),
            original_path: None,
            index: arka_contract::FileState::Modified,
            worktree: arka_contract::FileState::Modified,
        }
    }

    fn status(staged: &[&str], unstaged: &[&str], conflicted: &[&str]) -> arka_contract::StatusDto {
        arka_contract::StatusDto {
            branch: Some("main".into()),
            detached: false,
            head: None,
            upstream: None,
            ahead: 0,
            behind: 0,
            staged: staged.iter().map(|p| change(p)).collect(),
            unstaged: unstaged.iter().map(|p| change(p)).collect(),
            conflicted: conflicted.iter().map(|p| change(p)).collect(),
            operation: None,
            can_commit: true,
            submodules: vec![],
        }
    }

    fn repo_context() -> CommandContext {
        CommandContext {
            has_repo: true,
            has_staged: true,
        }
    }

    #[test]
    fn issue_280_la_paleta_no_se_lista_a_si_misma() {
        let commands = available_commands(&repo_context());
        assert!(
            commands
                .iter()
                .all(|c| c.shortcut != Some(ShortcutAction::Palette))
        );
        let ranked = rank_palette(&commands, "", DYNAMIC_LIMIT);
        assert_ne!(ranked[0].spec.title, "Abrir la paleta de comandos");
        assert!(rank_commands(&commands, "paleta").is_empty());
    }

    #[test]
    fn issue_280_rama_prioriza_el_titulo_sobre_los_sinonimos() {
        let ranked = rank_commands(&catalog(), "rama");
        let position = |id: CommandId| ranked.iter().position(|m| m.spec.id == id);
        assert_eq!(ranked[0].spec.id, CommandId::NewBranch);
        assert!(position(CommandId::NewBranch) < position(CommandId::NewWorktree));
    }

    #[test]
    fn issue_280_el_principio_del_titulo_gana_a_una_subcadena() {
        assert!(fuzzy_score("Nueva rama", "nue") > fuzzy_score("Nueva rama", "rama"));
        assert!(fuzzy_score("Nueva rama", "rama") > fuzzy_score("Ir a Programas", "rama"));
        assert_eq!(
            classify("nueva rama", "rama").map(|(k, _)| k),
            Some(MatchKind::WordStart)
        );
        assert_eq!(
            classify("programas", "rama").map(|(k, _)| k),
            Some(MatchKind::Substring)
        );
        assert_eq!(
            classify("nueva rama", "nueva").map(|(k, _)| k),
            Some(MatchKind::Prefix)
        );
    }

    #[test]
    fn issue_280_fetch_pull_y_push_muestran_su_atajo() {
        let catalog = catalog();
        let shortcut = |id: CommandId| catalog.iter().find(|c| c.id == id).and_then(|c| c.shortcut);
        assert_eq!(shortcut(CommandId::Fetch), Some(ShortcutAction::Fetch));
        assert_eq!(shortcut(CommandId::Pull), Some(ShortcutAction::Pull));
        assert_eq!(shortcut(CommandId::Push), Some(ShortcutAction::Push));
    }

    #[test]
    fn issue_280_proveedor_de_ramas() {
        let commands = branch_commands(&[
            branch("main", arka_contract::BranchKind::Local, true),
            branch("feature/login", arka_contract::BranchKind::Local, false),
            branch("origin/main", arka_contract::BranchKind::Remote, false),
        ]);
        assert_eq!(commands.len(), 3);
        assert!(
            commands
                .iter()
                .all(|c| c.id == CommandId::RevealBranch && c.is_dynamic())
        );
        assert_eq!(commands[0].detail.as_deref(), Some("Rama actual"));
        assert_eq!(commands[2].detail.as_deref(), Some("Rama remota"));
        let ranked = rank_palette(&commands, "login", DYNAMIC_LIMIT);
        assert_eq!(ranked.len(), 1);
        assert_eq!(
            ranked[0].spec.target,
            Some(CommandTarget::Branch {
                name: "feature/login".into(),
                head: "feature/login-head".into()
            })
        );
    }

    #[test]
    fn issue_280_proveedor_de_commits_busca_por_mensaje_y_hash() {
        let commands = commit_commands(&[
            row("abcdef1234567", "Arregla el login"),
            row("1234567abcdef", "Añade la paleta"),
        ]);
        let ranked = rank_palette(&commands, "login", DYNAMIC_LIMIT);
        assert_eq!(ranked.len(), 1);
        assert_eq!(
            ranked[0].spec.target,
            Some(CommandTarget::Commit {
                hash: "abcdef1234567".into()
            })
        );
        let ranked = rank_palette(&commands, "1234567", DYNAMIC_LIMIT);
        assert_eq!(ranked[0].spec.title, "Añade la paleta");
    }

    #[test]
    fn issue_280_proveedor_de_archivos_sin_duplicados() {
        let commands = file_commands(&status(&["src/a.rs", "b.rs"], &["src/a.rs"], &["c.rs"]));
        let targets: Vec<_> = commands.iter().filter_map(|c| c.target.clone()).collect();
        assert_eq!(
            targets,
            vec![
                CommandTarget::File {
                    path: "c.rs".into(),
                    staged: false
                },
                CommandTarget::File {
                    path: "src/a.rs".into(),
                    staged: false
                },
                CommandTarget::File {
                    path: "b.rs".into(),
                    staged: true
                },
            ]
        );
    }

    #[test]
    fn s10_proveedor_de_historial_de_archivo() {
        let commands =
            file_history_commands(&status(&["src/a.rs", "b.rs"], &["src/a.rs"], &["c.rs"]));
        let targets: Vec<_> = commands.iter().filter_map(|c| c.target.clone()).collect();
        assert_eq!(
            targets,
            vec![
                CommandTarget::FileHistory {
                    path: "c.rs".into()
                },
                CommandTarget::FileHistory {
                    path: "src/a.rs".into()
                },
                CommandTarget::FileHistory {
                    path: "b.rs".into()
                },
            ]
        );
        assert!(
            commands
                .iter()
                .all(|c| c.id == CommandId::FileHistory && c.is_dynamic())
        );
        assert!(
            commands[1].title.contains("src/a.rs"),
            "{}",
            commands[1].title
        );
        let ranked = rank_palette(&commands, "historial src/a.rs", DYNAMIC_LIMIT);
        assert_eq!(ranked[0].spec.id, CommandId::FileHistory);
        assert!(requires_repo(CommandId::FileHistory));
    }

    #[test]
    fn issue_280_la_consulta_vacia_oculta_los_resultados_dinamicos() {
        let mut commands = available_commands(&repo_context());
        let fixed = commands.len();
        commands.extend(commit_commands(&[row("abcdef1234567", "Arregla el login")]));
        assert_eq!(rank_palette(&commands, "  ", DYNAMIC_LIMIT).len(), fixed);
    }

    #[test]
    fn issue_280_cada_proveedor_aporta_como_mucho_el_limite() {
        let rows: Vec<_> = (0..20)
            .map(|i| row(&format!("{i:0>13}"), &format!("fix: login {i}")))
            .collect();
        let mut commands = commit_commands(&rows);
        commands.extend(branch_commands(&[branch(
            "login",
            arka_contract::BranchKind::Local,
            false,
        )]));
        let ranked = rank_palette(&commands, "login", 3);
        let commits = ranked
            .iter()
            .filter(|m| m.spec.id == CommandId::RevealCommit)
            .count();
        assert_eq!(commits, 3);
        assert_eq!(
            ranked[0].spec.id,
            CommandId::RevealBranch,
            "el título exacto va primero"
        );
    }

    #[test]
    fn issue_280_los_dinamicos_no_salen_por_subsecuencias_sueltas() {
        let commands = commit_commands(&[row("abcdef1234567", "Lorem ipsum dolor")]);
        assert!(rank_palette(&commands, "lid", DYNAMIC_LIMIT).is_empty());
        assert!(!rank_commands(&commands, "lid").is_empty());
    }
}
