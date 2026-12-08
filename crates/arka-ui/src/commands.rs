//! F-53: catálogo de comandos, filtrado por contexto y búsqueda difusa (lógica pura).
//!
//! La paleta solo pinta y ejecuta; el ranking y la disponibilidad viven aquí para poder
//! probarlos sin navegador.

use crate::i18n::{t, ts};
use crate::shortcuts::ShortcutAction;

/// Acción que ejecutará la UI al elegir un comando.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandId {
    Palette,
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
        }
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
        CommandId::Palette
            | CommandId::Shortcuts
            | CommandId::Settings
            | CommandId::ToggleTheme
            | CommandId::Projects
            | CommandId::OpenRepo
            | CommandId::CloseRepo
    )
}

/// Catálogo completo. El orden es el que se muestra con la búsqueda vacía.
pub fn catalog() -> Vec<CommandSpec> {
    use CommandId as C;
    use ShortcutAction as S;

    vec![
        CommandSpec::new(
            C::Palette,
            t("commands.palette"),
            ts("commands.section_general"),
            &[
                "buscar",
                "comando",
                "cmdk",
                "quick open",
                "search",
                "command",
                "palette",
            ],
        )
        .with_shortcut(S::Palette),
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
                "descargar",
                "actualizar",
                "remoto",
                "fetch",
                "download",
                "update",
                "remote",
            ],
        ),
        CommandSpec::new(
            C::Pull,
            t("commands.pull"),
            ts("commands.section_repository"),
            &[
                "traer",
                "actualizar",
                "merge",
                "rebase",
                "pull",
                "update",
                "remote",
            ],
        ),
        CommandSpec::new(
            C::Push,
            t("commands.push"),
            ts("commands.section_repository"),
            &[
                "subir", "publicar", "remoto", "push", "upload", "publish", "remote",
            ],
        ),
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

/// Puntuación difusa: exacto > prefijo > subcadena > subsecuencia.
pub fn fuzzy_score(haystack: &str, needle: &str) -> Option<i32> {
    let haystack = normalize(haystack);
    let needle = normalize(needle);
    if needle.is_empty() {
        return Some(0);
    }
    fuzzy_score_normalized(&haystack, &needle)
}

fn fuzzy_score_normalized(haystack: &str, needle: &str) -> Option<i32> {
    if haystack == needle {
        return Some(1000);
    }
    if let Some(rest) = haystack.strip_prefix(needle) {
        return Some(900 - (rest.chars().count() as i32).min(80));
    }
    if let Some(pos) = haystack.find(needle) {
        return Some(800 - (pos as i32) * 4);
    }
    subsequence_score(haystack, needle)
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
        let word_start = index == 0 || matches!(hay[index - 1], ' ' | '-' | '_' | '/' | '.' | '(');
        if word_start {
            score += 15;
        }
        previous = Some(index);
    }
    let extra = hay.len().saturating_sub(indices.len()) as i32;
    Some((score - extra / 4).max(1))
}

fn token_score(haystack: &str, needle: &str) -> Option<i32> {
    let tokens: Vec<&str> = needle.split_whitespace().collect();
    if tokens.len() < 2 {
        return None;
    }
    let mut sum = 0i32;
    for token in &tokens {
        sum += fuzzy_score_normalized(haystack, token)?;
    }
    Some(sum / tokens.len() as i32 - 40)
}

fn text_score(text: &str, query: &str) -> Option<i32> {
    let text = normalize(text);
    fuzzy_score_normalized(&text, query).or_else(|| token_score(&text, query))
}

fn command_score(spec: &CommandSpec, query: &str) -> Option<i32> {
    let title = text_score(&spec.title, query).map(|s| s + 200);
    let keyword = spec
        .keywords
        .iter()
        .filter_map(|keyword| text_score(keyword, query).map(|s| s + 100))
        .max();
    let section = text_score(spec.section, query);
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
        assert_eq!(find(&ranked, "Push").spec.id, CommandId::Push);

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
}
