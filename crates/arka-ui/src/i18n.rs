//! i18n de la interfaz (F-14).
//!
//! Convención de claves: `pantalla.elemento` en inglés y en minúsculas
//! (`projects.search`, `changes.commit_button`, `settings.language`). La misma clave
//! nunca se repite entre diccionarios. Los textos de datos (ramas, commits, rutas),
//! los nombres de comandos y los formatos técnicos no se traducen.
//!
//! - `t("clave")` devuelve el texto del idioma activo y es reactivo cuando se lee dentro
//!   de un contexto de Leptos (`move || t("…")`).
//! - `ts("clave")` devuelve `&'static str`; también es reactivo dentro de un closure
//!   (`move || ts("…")`). Nunca como valor fijo de una prop (`title=ts("…")`): se
//!   evaluaría una sola vez y no cambiaría con el idioma (#334).
//! - `tf("clave", &[("n", n)])` interpola `{n}`; `tp("uno", "muchos", n)` elige plural.
//!
//! El español es el idioma por defecto y también el fallback: una clave ausente en el
//! diccionario inglés cae al español y, si tampoco existe, se muestra la propia clave.

use std::collections::HashMap;
use std::sync::OnceLock;

use arka_contract::Language;

/// Entrada de un diccionario: clave semántica y sus textos.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub key: &'static str,
    pub es: &'static str,
    pub en: &'static str,
}

macro_rules! entry {
    ($key:literal, $es:literal, $en:literal $(,)?) => {
        Entry {
            key: $key,
            es: $es,
            en: $en,
        }
    };
}

/// Diccionarios `es`/`en` de la interfaz.
///
/// Se mantiene como `const` para que el compilador detecte literales mal formados y para
/// no añadir dependencias (nada de `phf`, `fluent` ni macros que generen código en runtime).
pub const DICT: &[Entry] = &[
    // ─────────── Comunes ───────────
    entry!("common.cancel", "Cancelar", "Cancel"),
    entry!("common.name", "Nombre", "Name"),
    entry!("common.retry", "Reintentar", "Retry"),
    entry!("common.close", "Cerrar", "Close"),
    entry!("common.save", "Guardar", "Save"),
    entry!("common.saving", "Guardando…", "Saving…"),
    entry!("common.remove", "Quitar", "Remove"),
    entry!("common.back", "Atrás", "Back"),
    entry!("common.next", "Siguiente →", "Next →"),
    entry!("common.confirm", "Confirmar", "Confirm"),
    entry!("common.review", "Revisar", "Review"),
    entry!("common.refresh", "Recargar", "Reload"),
    entry!("common.stop", "Detener", "Stop"),
    entry!("common.edit", "Editar", "Edit"),
    entry!("common.error", "Algo ha fallado", "Something went wrong"),
    entry!("common.add", "Añadir", "Add"),
    entry!("common.description", "Descripción", "Description"),
    entry!("common.branch", "Rama", "Branch"),
    entry!("common.remote_tag", "(remoto)", "(remote)"),
    entry!("common.commit", "Commit", "Commit"),
    entry!(
        "common.repositories_one",
        "{n} repositorio",
        "{n} repository"
    ),
    entry!(
        "common.repositories_many",
        "{n} repositorios",
        "{n} repositories"
    ),
    // ─────────── Shell / navegación global ───────────
    entry!(
        "app.skip_link",
        "Saltar al contenido principal",
        "Skip to main content"
    ),
    entry!("app.tabs", "Pestañas", "Tabs"),
    entry!("app.home", "Inicio", "Home"),
    entry!("app.close_tab", "Cerrar pestaña", "Close tab"),
    // #396: botón «›» con las pestañas de repositorio que no caben.
    entry!(
        "app.tabs_more",
        "Más repositorios abiertos",
        "More open repositories"
    ),
    entry!("app.notifications", "Notificaciones", "Notifications"),
    entry!(
        "app.no_notifications",
        "Sin notificaciones",
        "No notifications"
    ),
    entry!(
        "app.dismiss_notification",
        "Descartar notificación",
        "Dismiss notification"
    ),
    entry!("visual.glass", "Modo cristal", "Glass mode"),
    entry!("visual.opacity", "Opacidad del fondo", "Background opacity"),
    entry!("visual.typing", "Efectos al escribir", "Typing effects"),
    entry!(
        "visual.help",
        "Los iconos aparecen sobre el editor del asistente. Se ocultan con movimiento reducido.",
        "Icons appear above the assistant editor. Reduced motion hides them."
    ),
    entry!("visual.style", "Estilo", "Style"),
    entry!("visual.intensity", "Intensidad", "Intensity"),
    entry!("visual.developer", "Desarrollo", "Developer"),
    entry!("visual.pixel", "Píxel", "Pixel"),
    entry!("visual.low", "Suave", "Low"),
    entry!("visual.medium", "Media", "Medium"),
    entry!("visual.high", "Alta", "High"),
    entry!(
        "visual.search",
        "Buscar por mensaje, autor o hash",
        "Search by message, author or hash"
    ),
    entry!("visual.more", "Cargar más commits", "Load more commits"),
    entry!(
        "visual.none",
        "Sin commits que mostrar",
        "No commits to show"
    ),
    entry!("visual.unlinked", "Sin PR identificada", "No identified PR"),
    entry!("visual.recent", "Commits recientes", "Recent commits"),
    entry!("visual.done", "Commits revisados", "Reviewed commits"),
    entry!("visual.choose", "Elegir commit", "Choose commit"),
    entry!(
        "visual.unique",
        "{n} commits exclusivos",
        "{n} unique commits"
    ),
    entry!(
        "visual.refs",
        "Elegir rama o etiqueta",
        "Choose branch or tag"
    ),
    entry!(
        "visual.root",
        "El commit inicial no tiene padre para comparar",
        "The initial commit has no parent for comparison"
    ),
    entry!("visual.single", "1 commit exclusivo", "1 unique commit"),
    entry!("visual.list", "Lista", "List"),
    entry!("visual.grid", "Tarjetas", "Cards"),
    entry!("app.settings", "Ajustes", "Settings"),
    entry!("app.profile", "Perfil e identidad", "Profile and identity"),
    entry!("app.profile_menu_edit", "Editar perfil", "Edit profile"),
    entry!(
        "app.profile_menu_manage",
        "Gestionar perfiles",
        "Manage profiles"
    ),
    entry!("app.profile_menu_ai", "Ajustes de IA", "AI settings"),
    entry!(
        "app.configure_profile",
        "Configurar perfil",
        "Set up profile"
    ),
    entry!("app.git_not_found", "git no encontrado", "git not found"),
    entry!(
        "app.worktree_color",
        "Color del worktree activo",
        "Active worktree color"
    ),
    entry!(
        "app.git_required_title",
        "Arka necesita git",
        "Arka needs git"
    ),
    entry!(
        "app.git_required_body",
        "No se ha encontrado el programa ",
        "The program "
    ),
    entry!(
        "app.git_required_body_suffix",
        " en tu sistema.",
        " was not found on your system."
    ),
    entry!("app.download_git", "Descargar git", "Download git"),
    entry!(
        "app.set_git_path",
        "Indicar la ruta en Ajustes",
        "Set the path in Settings"
    ),
    entry!(
        "app.identity_imported",
        "Identidad global importada",
        "Global identity imported"
    ),
    entry!(
        "app.identity_ready",
        "Perfil «{name}» listo para usar",
        "Profile “{name}” is ready"
    ),
    entry!(
        "app.repo_required_title",
        "Abre un repositorio",
        "Open a repository"
    ),
    entry!(
        "app.repo_required_body",
        "Este atajo necesita una pestaña de repositorio activa.",
        "This shortcut needs an active repository tab."
    ),
    // ─────────── Inicio (dashboard) ───────────
    entry!(
        "app.search_placeholder",
        "Buscar repositorios, comandos…",
        "Search repositories, commands…"
    ),
    entry!("app.terminal", "Terminal", "Terminal"),
    entry!(
        "app.terminal_pick",
        "Abrir terminal en…",
        "Open terminal in…"
    ),
    entry!("home.nav_aria", "Navegación de inicio", "Home navigation"),
    entry!("home.nav_dashboard", "Inicio", "Home"),
    entry!("home.nav_repositories", "Repositorios", "Repositories"),
    entry!("home.nav_prs", "Pull Requests", "Pull Requests"),
    entry!("home.reviewers", "Revisores", "Reviewers"),
    entry!("home.assignees", "Responsables", "Assignees"),
    entry!(
        "home.files_changed",
        "Archivos modificados",
        "Files changed"
    ),
    entry!(
        "home.open_source",
        "Abrir en el proveedor",
        "Open on provider"
    ),
    entry!("home.nav_issues", "Issues", "Issues"),
    entry!("home.nav_ai", "Asistente IA", "AI assistant"),
    entry!(
        "home.no_favorites",
        "Marca un repositorio con ★ para tenerlo aquí.",
        "Star a repository to pin it here."
    ),
    entry!(
        "home.add_repository",
        "Añadir repositorio",
        "Add repository"
    ),
    entry!(
        "home.add_subtitle",
        "¿De dónde viene el repositorio?",
        "Where does the repository come from?"
    ),
    entry!(
        "home.add_open_desc",
        "Una carpeta de tu equipo que ya es un repositorio git.",
        "A folder on your computer that is already a git repository."
    ),
    entry!(
        "home.add_clone_desc",
        "Descarga un repositorio remoto por URL o desde GitHub, GitLab o Bitbucket.",
        "Download a remote repository by URL or from GitHub, GitLab or Bitbucket."
    ),
    entry!(
        "home.add_create_desc",
        "Empieza un repositorio vacío en una carpeta nueva o existente.",
        "Start an empty repository in a new or existing folder."
    ),
    entry!(
        "home.add_scan_desc",
        "Busca repositorios dentro de una carpeta y añade varios a la vez.",
        "Find repositories inside a folder and add several at once."
    ),
    entry!(
        "home.mcp_hint",
        "Servidor MCP local para agentes de IA",
        "Local MCP server for AI agents"
    ),
    entry!("home.mcp_on", "MCP activo", "MCP running"),
    entry!("home.mcp_off", "MCP detenido", "MCP stopped"),
    entry!(
        "home.ai_not_configured",
        "IA sin configurar",
        "AI not configured"
    ),
    entry!(
        "home.missing",
        "No encontrado en el disco",
        "Not found on disk"
    ),
    entry!(
        "home.terminal_integrated",
        "Terminal integrada",
        "Integrated terminal"
    ),
    entry!("home.continue", "Continuar trabajando", "Resume work"),
    entry!(
        "home.recent_repos",
        "Repositorios recientes",
        "Recent repositories"
    ),
    entry!("home.resume_open", "Abrir repositorio", "Open repository"),
    entry!(
        "home.open_graph",
        "Abrir grafo de commits",
        "Open commit graph"
    ),
    entry!(
        "home.inbox_search",
        "Buscar por título, número, repositorio o autor",
        "Search by title, number, repository or author"
    ),
    entry!("home.list_view", "Vista de lista", "List view"),
    entry!("home.grid_view", "Vista de cuadrícula", "Grid view"),
    entry!(
        "home.pending_dirty_one",
        "{n} cambio sin commit",
        "{n} uncommitted change"
    ),
    entry!(
        "home.pending_dirty_many",
        "{n} cambios sin commit",
        "{n} uncommitted changes"
    ),
    entry!(
        "home.pending_ahead_one",
        "↑{n} commit por publicar",
        "↑{n} commit to push"
    ),
    entry!(
        "home.pending_ahead_many",
        "↑{n} commits por publicar",
        "↑{n} commits to push"
    ),
    entry!(
        "home.pending_behind_one",
        "↓{n} commit por integrar",
        "↓{n} commit to pull"
    ),
    entry!(
        "home.pending_behind_many",
        "↓{n} commits por integrar",
        "↓{n} commits to pull"
    ),
    entry!("home.pending_clean", "Al día", "Up to date"),
    entry!("home.stat_review", "En revisión", "In review"),
    entry!(
        "home.gh_needed",
        "Conecta GitHub CLI (gh auth login) para ver PRs e issues.",
        "Connect GitHub CLI (gh auth login) to see PRs and issues."
    ),
    entry!("home.filter_dirty", "Con cambios", "With changes"),
    entry!("home.filter_inactive", "Inactivos", "Inactive"),
    entry!("home.new", "Nuevo", "New"),
    entry!("home.col_repo", "Repositorio", "Repository"),
    entry!("home.col_last", "Último cambio", "Last change"),
    entry!("home.col_state", "Actividad", "Activity"),
    entry!("home.activity", "Actividad reciente", "Recent activity"),
    entry!(
        "home.activity_empty",
        "Aún no hay commits en tus repositorios.",
        "No commits in your repositories yet."
    ),
    entry!("home.commit_in", "Commit en {repo}", "Commit in {repo}"),
    entry!("home.see_all", "Ver todos", "See all"),
    entry!(
        "home.no_prs",
        "No hay pull requests abiertas.",
        "No open pull requests."
    ),
    entry!("home.tasks", "Tareas sugeridas", "Suggested tasks"),
    entry!(
        "home.tasks_empty",
        "Todo al día. ¡Buen trabajo!",
        "All caught up. Nice work!"
    ),
    entry!(
        "home.task_review_pr",
        "Revisar PR #{n} ({repo})",
        "Review PR #{n} ({repo})"
    ),
    entry!(
        "home.task_commit",
        "Hacer commit de los cambios en {repo} ({n})",
        "Commit changes in {repo} ({n})"
    ),
    entry!(
        "home.task_pull",
        "Ver commits por traer en {repo} (↓{n})",
        "Review incoming commits in {repo} (↓{n})"
    ),
    entry!(
        "home.task_push",
        "Ver commits por publicar de {repo} (↑{n})",
        "Review outgoing commits from {repo} (↑{n})"
    ),
    entry!(
        "home.prs_subtitle",
        "PRs abiertas en tus repositorios favoritos y recientes.",
        "Open PRs across your favorite and recent repositories."
    ),
    entry!(
        "home.issues_subtitle",
        "Issues abiertas en tus repositorios favoritos y recientes.",
        "Open issues across your favorite and recent repositories."
    ),
    entry!(
        "home.loading_remote",
        "Consultando GitHub…",
        "Querying GitHub…"
    ),
    entry!(
        "home.no_issues",
        "No hay issues abiertas.",
        "No open issues."
    ),
    entry!("home.draft", "Borrador", "Draft"),
    entry!("home.open_github", "Abrir en GitHub", "Open on GitHub"),
    // ─────────── Proyectos ───────────
    entry!("projects.title", "Repositorios", "Repositories"),
    entry!(
        "projects.view_aria",
        "Vista de repositorios",
        "Repositories view"
    ),
    entry!("projects.local", "Locales", "Local"),
    entry!("projects.cloud", "Mis repos", "My repos"),
    entry!(
        "projects.subtitle_cloud",
        "Repositorios de tu cuenta y organizaciones · clona con un clic",
        "Repositories from your account and organizations · clone in one click"
    ),
    entry!(
        "projects.subtitle_count",
        "{repos} · {dirty} con cambios",
        "{repos} · {dirty} with changes"
    ),
    entry!("projects.open", "Abrir", "Open"),
    entry!(
        "projects.open_title",
        "Abrir una carpeta que ya usa git",
        "Open a folder that already uses git"
    ),
    entry!("projects.clone", "Clonar", "Clone"),
    entry!(
        "projects.clone_title",
        "Clonar desde GitHub, GitLab o cualquier URL",
        "Clone from GitHub, GitLab or any URL"
    ),
    entry!("projects.create", "Crear", "Create"),
    entry!(
        "projects.create_title",
        "Inicializar un repositorio paso a paso",
        "Initialize a repository step by step"
    ),
    entry!(
        "projects.scan_folder_ellipsis",
        "Escanear carpeta…",
        "Scan folder…"
    ),
    entry!(
        "projects.scan_folder_title",
        "Buscar repositorios en una carpeta",
        "Find repositories in a folder"
    ),
    entry!("projects.fetch_all", "Traer todos", "Fetch all"),
    entry!(
        "projects.fetch_all_title",
        "Traer los cambios de los remotos en todos los repositorios (máximo 4 a la vez)",
        "Run git fetch on all repositories (max 4 at a time)"
    ),
    entry!("projects.updating", "Actualizando…", "Updating…"),
    entry!(
        "projects.create_repo",
        "Crear repositorio",
        "Create repository"
    ),
    entry!(
        "projects.create_repo_title",
        "Crear un repositorio local o en GitHub",
        "Create a local or GitHub repository"
    ),
    entry!("projects.clone_url", "Clonar por URL", "Clone by URL"),
    entry!(
        "projects.clone_url_title",
        "Clonar desde cualquier URL",
        "Clone from any URL"
    ),
    entry!(
        "projects.groups_aria",
        "Grupos de repositorios",
        "Repository groups"
    ),
    entry!("projects.group_rename", "Renombrar grupo", "Rename group"),
    entry!("projects.group_delete", "Borrar grupo", "Delete group"),
    entry!(
        "projects.group_hint",
        "Arrastra una tarjeta a un grupo o usa «Mover a grupo…» en sus acciones.",
        "Drag a card into a group or use “Move to group…” in its actions."
    ),
    entry!(
        "projects.search_placeholder_short",
        "Buscar por nombre o ruta…",
        "Search by name or path…"
    ),
    entry!("projects.clear_search", "Limpiar búsqueda", "Clear search"),
    entry!(
        "projects.quick_filters_aria",
        "Filtros rápidos",
        "Quick filters"
    ),
    entry!("projects.quick_all", "Todos", "All"),
    entry!("projects.quick_dirty", "Con cambios", "With changes"),
    entry!("projects.behind", "Por detrás", "Behind"),
    entry!("projects.with_prs", "Con PRs abiertas", "With open PRs"),
    entry!(
        "projects.with_prs_hint",
        "Aún no disponible: llegará con la integración de GitHub",
        "Not available yet: it will come with the GitHub integration"
    ),
    entry!("projects.with_prs_reason", "pronto", "soon"),
    entry!("projects.count_one", "{n} repositorio", "{n} repository"),
    entry!(
        "projects.count_many",
        "{n} repositorios",
        "{n} repositories"
    ),
    entry!(
        "projects.empty_filtered",
        "Ningún repositorio coincide",
        "No repository matches"
    ),
    entry!("projects.clear_filters", "Quitar filtros", "Clear filters"),
    entry!(
        "projects.try_other_group",
        "Prueba con otro grupo o limpia los filtros.",
        "Try another group or clear the filters."
    ),
    entry!(
        "projects.fetch_progress",
        "Trayendo todos: {done}/{total}",
        "Fetch all: {done}/{total}"
    ),
    entry!(
        "projects.fetch_finished",
        "Cambios traídos: {ok} correctos, {errors} con error",
        "Fetch finished: {ok} succeeded, {errors} failed"
    ),
    entry!(
        "projects.fetch_max_four",
        "máx. 4 a la vez",
        "max. 4 at a time"
    ),
    entry!(
        "projects.fetch_updated",
        "{ok}/{total} actualizados",
        "{ok}/{total} updated"
    ),
    entry!(
        "projects.fetch_close",
        "Cerrar el resumen",
        "Close fetch summary"
    ),
    entry!("projects.fetch_errors_one", "{n} error", "{n} error"),
    entry!("projects.fetch_errors_many", "{n} errores", "{n} errors"),
    entry!(
        "projects.fetch_all_done",
        "Cambios traídos en todos los repositorios",
        "Fetch all completed"
    ),
    entry!(
        "projects.fetch_repo_one",
        "{n} repositorio actualizado",
        "{n} repository updated"
    ),
    entry!(
        "projects.fetch_repo_many",
        "{n} repositorios actualizados",
        "{n} repositories updated"
    ),
    entry!(
        "projects.fetch_partial_title_one",
        "Cambios traídos con {n} error",
        "Fetch finished with {n} error"
    ),
    entry!(
        "projects.fetch_partial_title_many",
        "Cambios traídos con {n} errores",
        "Fetch finished with {n} errors"
    ),
    entry!(
        "projects.fetch_errors_hint",
        "Revisa la lista de errores en Repositorios.",
        "Check the error list in Repositories."
    ),
    entry!(
        "projects.no_projects",
        "No hay repositorios para actualizar",
        "There are no repositories to update"
    ),
    entry!(
        "projects.open_pick_title",
        "Abrir repositorio",
        "Open repository"
    ),
    entry!("projects.open_failed", "No se pudo abrir", "Could not open"),
    entry!(
        "projects.not_repo_title",
        "Esa carpeta no es un repositorio git",
        "That folder is not a git repository"
    ),
    entry!(
        "projects.not_repo_body",
        "Te ayudo a inicializarla.",
        "Let's initialize it."
    ),
    entry!(
        "projects.move_failed",
        "No se pudo mover el repositorio",
        "Could not move the repository"
    ),
    entry!("projects.scan_title", "Escanear carpeta", "Scan folder"),
    entry!("projects.scan_step_folder", "Carpeta", "Folder"),
    entry!("projects.scan_step_depth", "Profundidad", "Depth"),
    entry!("projects.scan_step_results", "Resultados", "Results"),
    entry!("projects.scan_add", "Añadir {n}", "Add {n}"),
    entry!(
        "projects.scan_selected_one",
        "{n} seleccionado",
        "{n} selected"
    ),
    entry!(
        "projects.scan_selected_many",
        "{n} seleccionados",
        "{n} selected"
    ),
    entry!(
        "projects.search_label",
        "Buscar repositorio por nombre o ruta",
        "Search repositories by name or path"
    ),
    entry!("projects.group_new", "Nuevo grupo", "New group"),
    entry!("projects.favorites", "Favoritos", "Favorites"),
    entry!("projects.ungrouped", "Sin grupo", "Ungrouped"),
    entry!(
        "projects.empty_title",
        "Aún no hay repositorios",
        "No repositories yet"
    ),
    entry!(
        "projects.empty_body",
        "Abre un repositorio que ya tengas, clona uno o busca todos los de una carpeta.",
        "Open a repository you already have, clone one or find every repository in a folder."
    ),
    entry!("projects.card_open", "Abrir repositorio", "Open repository"),
    entry!(
        "projects.card_favorite_add",
        "Marcar como favorito",
        "Mark as favorite"
    ),
    entry!(
        "projects.card_favorite_remove",
        "Quitar de favoritos",
        "Remove from favorites"
    ),
    entry!(
        "projects.card_terminal",
        "Abrir terminal en el repositorio",
        "Open terminal in repository"
    ),
    entry!("projects.card_terminal_short", "Terminal", "Terminal"),
    entry!("projects.card_fetch", "Traer", "Fetch"),
    entry!("projects.card_pull", "Actualizar", "Pull"),
    entry!("projects.card_more", "Más acciones", "More actions"),
    entry!(
        "projects.card_more_menu",
        "Más acciones de {name}",
        "More actions for {name}"
    ),
    entry!(
        "projects.card_explorer",
        "Abrir en el explorador",
        "Open in file explorer"
    ),
    entry!(
        "projects.card_optimize",
        "Optimizar repositorio",
        "Optimize repository"
    ),
    entry!("projects.card_move", "Mover a grupo", "Move to group"),
    entry!(
        "projects.card_move_ellipsis",
        "Mover a grupo…",
        "Move to group…"
    ),
    entry!(
        "projects.card_remove",
        "Quitar de la lista",
        "Remove from list"
    ),
    entry!(
        "projects.card_remove_hint",
        "Quitar de la lista (no borra nada del disco)",
        "Remove from list (nothing is deleted from disk)"
    ),
    entry!("projects.card_actions", "Acciones rápidas", "Quick actions"),
    entry!(
        "projects.card_missing",
        "No encontrado en el disco",
        "Not found on disk"
    ),
    entry!(
        "projects.card_unavailable",
        "Estado no disponible",
        "Status unavailable"
    ),
    entry!(
        "projects.card_no_commits",
        "Sin commits todavía",
        "No commits yet"
    ),
    entry!(
        "projects.card_dirty",
        "Cambios sin commit",
        "Uncommitted changes"
    ),
    entry!(
        "projects.card_ahead",
        "Commits sin subir",
        "Commits to push"
    ),
    entry!(
        "projects.card_behind",
        "Commits por bajar",
        "Commits to pull"
    ),
    entry!("projects.card_local_only", "solo local", "local only"),
    entry!(
        "projects.card_group",
        "Grupo del repositorio",
        "Repository group"
    ),
    entry!(
        "projects.card_changes_badge_one",
        "{n} cambio",
        "{n} change"
    ),
    entry!(
        "projects.card_changes_badge_many",
        "{n} cambios",
        "{n} changes"
    ),
    entry!(
        "projects.card_aria",
        "Repositorio {name}",
        "Repository {name}"
    ),
    entry!("projects.fetch_done", "Cambios traídos", "Fetch completed"),
    entry!("projects.pull_done", "Rama actualizada", "Pull completed"),
    entry!(
        "projects.fetch_failed",
        "No se pudieron traer los cambios",
        "Could not fetch"
    ),
    entry!(
        "projects.pull_failed",
        "No se pudo actualizar la rama",
        "Could not pull"
    ),
    entry!(
        "projects.terminal_failed",
        "No se pudo abrir la terminal",
        "Could not open the terminal"
    ),
    entry!(
        "projects.folder_failed",
        "No se pudo abrir la carpeta",
        "Could not open the folder"
    ),
    entry!(
        "projects.remove_failed",
        "No se pudo quitar de recientes",
        "Could not remove from recents"
    ),
    entry!("projects.group_name", "Nombre del grupo", "Group name"),
    entry!(
        "projects.group_name_placeholder",
        "Trabajo, Personal, OSS…",
        "Work, Personal, OSS…"
    ),
    entry!(
        "projects.group_name_required",
        "El nombre del grupo no puede estar vacío",
        "The group name cannot be empty"
    ),
    entry!("projects.group_new_title", "Nuevo grupo", "New group"),
    entry!(
        "projects.group_delete_title",
        "Borrar grupo",
        "Delete group"
    ),
    entry!(
        "projects.group_delete_confirm",
        "¿Borrar el grupo",
        "Delete the group"
    ),
    entry!(
        "projects.group_delete_hint",
        "Los repositorios seguirán en la lista y no se borrará nada del disco.",
        "Repositories stay in the list and nothing is deleted from disk."
    ),
    entry!("projects.group_deleted", "Grupo eliminado", "Group deleted"),
    entry!(
        "projects.group_drag_hint",
        "Arrastra tarjetas a un grupo o usa «Mover a grupo…» desde la tarjeta. Un repositorio pertenece como máximo a un grupo.",
        "Drag cards into a group or use “Move to group…” from the card. A repository belongs to at most one group."
    ),
    entry!(
        "projects.move_title",
        "Mover «{name}» a un grupo",
        "Move “{name}” to a group"
    ),
    entry!("projects.scan_pick", "Elegir carpeta…", "Choose folder…"),
    entry!(
        "projects.scan_hint",
        "Arka buscará repositorios git en las subcarpetas, sin salir de esa carpeta.",
        "Arka looks for git repositories in subfolders without leaving that folder."
    ),
    entry!(
        "projects.scan_depth",
        "Profundidad de búsqueda (1 = solo las carpetas de dentro).",
        "Search depth (1 = only the folders inside)."
    ),
    entry!(
        "projects.scan_depth_label",
        "Profundidad de escaneo",
        "Scan depth"
    ),
    entry!("projects.scan_levels", "{n} niveles", "{n} levels"),
    entry!(
        "projects.scan_ignore",
        "Ignora carpetas ocultas, .git interno y enlaces simbólicos.",
        "Hidden folders, inner .git folders and symbolic links are ignored."
    ),
    entry!(
        "projects.scan_searching",
        "Buscando repositorios…",
        "Searching for repositories…"
    ),
    entry!(
        "projects.scan_none",
        "No se encontraron repositorios",
        "No repositories found"
    ),
    entry!(
        "projects.scan_none_hint",
        "Prueba con otra carpeta o más profundidad.",
        "Try another folder or a greater depth."
    ),
    entry!("projects.scan_found_one", "{n} encontrado", "{n} found"),
    entry!("projects.scan_found_many", "{n} encontrados", "{n} found"),
    entry!(
        "projects.scan_select_all",
        "Seleccionar todos",
        "Select all"
    ),
    entry!(
        "projects.scan_clear_selection",
        "Quitar selección",
        "Clear selection"
    ),
    entry!(
        "projects.scan_limit",
        "Se alcanzó el límite de seguridad; puede haber más repositorios. Reduce la profundidad o elige una subcarpeta.",
        "The safety limit was reached; there may be more repositories. Reduce the depth or choose a subfolder."
    ),
    entry!(
        "projects.scan_added_title",
        "Repositorios añadidos",
        "Repositories added"
    ),
    entry!(
        "projects.scan_added_body",
        "{n} en la lista de repositorios",
        "{n} in the repository list"
    ),
    // ─────────── Repositorio ───────────
    entry!("repo.history", "Historial", "History"),
    entry!("repo.changes", "Cambios", "Changes"),
    entry!(
        "repo.tabs_label",
        "Vistas del repositorio",
        "Repository views"
    ),
    entry!("repo.activity", "Actividad", "Activity"),
    entry!("repo.github", "GitHub", "GitHub"),
    entry!(
        "repo.github_no_remote",
        "Este repositorio no tiene remotos: añade uno (p. ej. «origin») para usar GitHub",
        "This repository has no remotes: add one (e.g. \"origin\") to use GitHub"
    ),
    entry!("repo.memory", "Memoria", "Memory"),
    entry!("repo.health", "Salud", "Health"),
    entry!("repo.worktrees", "Worktrees", "Worktrees"),
    entry!("repo.fetch", "Traer", "Fetch"),
    entry!(
        "repo.fetch_up_to_date",
        "Cambios traídos: no hay novedades en el remoto",
        "Fetch completed: nothing new on the remote"
    ),
    entry!("repo.pull", "Actualizar", "Pull"),
    entry!("repo.push", "Publicar", "Push"),
    entry!("repo.publish", "Publicar", "Publish"),
    entry!("repo.op_done", "{op}: completado", "{op}: done"),
    entry!(
        "repo.network_busy",
        "Ya hay una operación de red en curso",
        "A network operation is already running"
    ),
    entry!(
        "repo.network_busy_hint",
        "Espera a que termine y vuelve a intentarlo.",
        "Wait for it to finish and try again."
    ),
    entry!(
        "repo.push_after_skipped",
        "El commit está hecho, pero no se ha publicado",
        "The commit was created but not pushed"
    ),
    entry!(
        "repo.autofetch_running",
        "Comprobando remotos…",
        "Checking remotes…"
    ),
    entry!("repo.autofetch_last", "Traído {ago}", "Fetched {ago}"),
    entry!(
        "repo.autofetch_failed",
        "No se pudieron traer los cambios automáticamente: {error}",
        "The last automatic fetch failed: {error}"
    ),
    entry!(
        "repo.autofetch_every",
        "Trae cambios automáticamente cada {n} min",
        "Automatic fetch every {n} min"
    ),
    entry!(
        "repo.autofetch_off",
        "Traer automáticamente está desactivado",
        "Automatic fetch off"
    ),
    entry!(
        "repo.autofetch_incoming",
        "↓{n} en {upstream}",
        "↓{n} on {upstream}"
    ),
    entry!(
        "repo.autofetch_incoming_hint",
        "Hay commits nuevos en el remoto. Usa «Actualizar» para incorporarlos.",
        "There are new commits on the remote. Use Pull to bring them in."
    ),
    entry!(
        "repo.fetch_hint",
        "Descargar novedades del remoto sin tocar tus ramas",
        "Download remote updates without touching your branches"
    ),
    entry!("repo.push_hint", "Subir tus commits", "Upload your commits"),
    entry!(
        "repo.publish_hint",
        "Publicar la rama en el remoto",
        "Publish the branch to the remote"
    ),
    entry!("repo.branch_current", "Rama actual", "Current branch"),
    entry!("repo.branch_detached", "HEAD desacoplado", "Detached HEAD"),
    entry!(
        "repo.branch_unpublished",
        "La rama no está publicada",
        "The branch is not published"
    ),
    entry!("repo.new_branch", "Nueva rama", "New branch"),
    entry!(
        "repo.new_branch_hint",
        "Crear una rama nueva desde la actual",
        "Create a new branch from the current one"
    ),
    entry!("repo.create_branch", "Crear rama", "Create branch"),
    entry!("repo.branch_name", "Nombre", "Name"),
    entry!(
        "repo.branch_name_help",
        "Ejemplos: feature/login, fix/123-bug",
        "Examples: feature/login, fix/123-bug"
    ),
    entry!("repo.from_prefix", "Desde: ", "From: "),
    entry!(
        "repo.checkout_new",
        "Cambiar a la rama nueva",
        "Switch to the new branch"
    ),
    entry!("repo.branch_local", "Rama local", "Local branch"),
    entry!(
        "repo.branch_ahead",
        "{n} commits sin subir",
        "{n} commits to push"
    ),
    entry!(
        "repo.branch_delete_title",
        "Borrar la rama {name}",
        "Delete branch {name}"
    ),
    entry!(
        "repo.operation_in_progress",
        "{name} en curso",
        "{name} in progress"
    ),
    entry!(
        "repo.operation_conflicts_one",
        "{name} en curso · {n} archivo en conflicto",
        "{name} in progress · {n} conflicted file"
    ),
    entry!(
        "repo.operation_conflicts_many",
        "{name} en curso · {n} archivos en conflicto",
        "{name} in progress · {n} conflicted files"
    ),
    entry!(
        "repo.branch_created",
        "Rama {name} creada",
        "Branch {name} created"
    ),
    entry!(
        "repo.branch_create_failed",
        "No se pudo crear la rama",
        "Could not create the branch"
    ),
    entry!("repo.branch_delete", "Borrar rama", "Delete branch"),
    entry!(
        "repo.branch_delete_ellipsis",
        "Borrar rama…",
        "Delete branch…"
    ),
    entry!(
        "repo.checkout_branch",
        "Cambiar a esta rama",
        "Check out this branch"
    ),
    entry!(
        "repo.branch_deleted",
        "Rama {name} borrada",
        "Branch {name} deleted"
    ),
    entry!(
        "repo.branch_delete_failed",
        "No se pudo borrar la rama",
        "Could not delete the branch"
    ),
    entry!("repo.stash", "Stash", "Stash"),
    entry!(
        "repo.stash_hint",
        "Guardar los cambios sin commit en el stash",
        "Save uncommitted changes to the stash"
    ),
    entry!(
        "repo.stash_empty",
        "No hay cambios que guardar en el stash",
        "There are no changes to stash"
    ),
    entry!(
        "repo.sync_no_remote",
        "Este repositorio no tiene remotos",
        "This repository has no remotes"
    ),
    entry!(
        "repo.sync_no_remote_hint",
        "Añade un remoto (p. ej. «origin») desde la barra lateral para traer, actualizar o publicar.",
        "Add a remote (e.g. \"origin\") from the sidebar to fetch, pull or push."
    ),
    entry!(
        "repo.sync_detached",
        "HEAD desacoplado: no hay rama que sincronizar",
        "Detached HEAD: there is no branch to sync"
    ),
    entry!(
        "repo.sync_detached_hint",
        "Cambia a una rama o crea una desde este commit y vuelve a intentarlo.",
        "Switch to a branch or create one from this commit and try again."
    ),
    entry!(
        "repo.sync_no_upstream",
        "La rama no sigue a ninguna rama remota",
        "The branch does not track any remote branch"
    ),
    entry!(
        "repo.sync_no_upstream_hint",
        "Publícala primero con «Publicar»; después podrás actualizarla.",
        "Push it first with “Push”; then you can pull it."
    ),
    entry!(
        "repo.stash_pop_empty",
        "No hay stashes que recuperar",
        "There are no stashes to restore"
    ),
    entry!(
        "repo.stash_pop_hint",
        "Recuperar y eliminar el último stash",
        "Restore and drop the last stash"
    ),
    entry!("repo.integrate", "Integrar", "Integrate"),
    entry!(
        "repo.integrate_hint",
        "Fusión, rebase interactivo o reset",
        "Merge, interactive rebase or reset"
    ),
    entry!(
        "repo.integrate_actions",
        "Acciones de integración",
        "Integration actions"
    ),
    entry!(
        "repo.integration",
        "Integración de ramas",
        "Branch integration"
    ),
    entry!("repo.merge", "Fusionar ramas…", "Merge branches…"),
    entry!("repo.rebase", "Rebase interactivo…", "Interactive rebase…"),
    entry!("repo.reset", "Reset…", "Reset…"),
    entry!(
        "repo.terminal_hint",
        "Mostrar u ocultar la terminal integrada",
        "Show or hide the integrated terminal"
    ),
    entry!("repo.assistant", "Asistente", "Assistant"),
    entry!(
        "repo.assistant_hint",
        "Abrir el asistente de IA (Ctrl/Cmd+I)",
        "Open the AI assistant (Ctrl/Cmd+I)"
    ),
    entry!("repo.audit", "Auditoría", "Audit"),
    entry!(
        "repo.audit_hint",
        "Ver los comandos git/gh que ejecuta Arka",
        "See the git/gh commands Arka runs"
    ),
    entry!("repo.folder", "Carpeta", "Folder"),
    entry!(
        "repo.folder_hint",
        "Abrir en el explorador de archivos",
        "Open in the file explorer"
    ),
    entry!(
        "repo.opening",
        "Abriendo repositorio…",
        "Opening repository…"
    ),
    entry!("repo.pull_kind", "Tipo de actualización", "Pull type"),
    entry!(
        "repo.pull_kind_hint",
        "Elige cómo se actualiza la rama por defecto",
        "Choose the default pull operation"
    ),
    entry!(
        "repo.pull_ff",
        "Avance rápido si es posible",
        "Pull (fast-forward if possible)"
    ),
    entry!(
        "repo.pull_ff_only",
        "Solo avance rápido",
        "Pull (fast-forward only)"
    ),
    entry!("repo.pull_rebase", "Con rebase", "Pull (rebase)"),
    entry!(
        "repo.operation_updated",
        "Operación actualizada",
        "Operation updated"
    ),
    entry!(
        "repo.operation_failed",
        "No se pudo completar la operación",
        "Could not complete the operation"
    ),
    entry!("repo.conflicts_open", "Ver conflictos", "View conflicts"),
    entry!(
        "repo.conflicts_open_hint",
        "Abrir la vista de Cambios para resolver los archivos",
        "Open Changes to resolve the files"
    ),
    entry!("repo.conflicts_continue", "Continuar", "Continue"),
    entry!(
        "repo.conflicts_continue_hint",
        "Continuar la operación después de resolver los conflictos",
        "Continue the operation after resolving the conflicts"
    ),
    entry!("repo.conflicts_abort", "Abortar", "Abort"),
    entry!(
        "repo.conflicts_abort_hint",
        "Abortar y volver al estado anterior",
        "Abort and return to the previous state"
    ),
    entry!("repo.conflicts_skip", "Saltar", "Skip"),
    entry!(
        "repo.op_abort_confirm_title",
        "¿Abortar el {name}?",
        "Abort the {name}?"
    ),
    entry!(
        "repo.op_abort_confirm_warning",
        "Se descartan los cambios y las resoluciones de conflicto del {name} y la rama vuelve al estado de antes de empezar.",
        "The {name} changes and conflict resolutions are discarded and the branch goes back to how it was before it started."
    ),
    entry!(
        "repo.op_skip_confirm_title",
        "¿Saltar el commit actual del {name}?",
        "Skip the current {name} commit?"
    ),
    entry!(
        "repo.op_skip_confirm_warning",
        "El commit actual no se aplicará y se pierden las resoluciones de conflicto que tenga. El resto del {name} continúa.",
        "The current commit will not be applied and its conflict resolutions are lost. The rest of the {name} continues."
    ),
    entry!(
        "repo.conflicts_skip_hint",
        "Saltar el commit actual del rebase",
        "Skip the current rebase commit"
    ),
    entry!(
        "repo.conflicts_title",
        "Archivos en conflicto",
        "Conflicted files"
    ),
    entry!(
        "repo.conflicts_hint",
        "Abre «Ver conflictos», elige un archivo y usa el editor de tres paneles. «Marcar como resuelto» solo se activa cuando no quedan marcadores.",
        "Open “View conflicts”, pick a file and use the three-pane editor. “Mark as resolved” only enables once no markers remain."
    ),
    entry!(
        "repo.conflicts_done",
        "No quedan conflictos: revisa el resultado y pulsa Continuar.",
        "No conflicts remain: review the result and press Continue."
    ),
    entry!(
        "repo.identity_applied",
        "Perfil «{name}» aplicado",
        "Profile “{name}” applied"
    ),
    entry!(
        "repo.identity_signs",
        "{email} firmará los commits de este repositorio",
        "{email} will sign this repository's commits"
    ),
    entry!(
        "repo.sidebar_title",
        "Ramas, stashes y tags",
        "Branches, stashes and tags"
    ),
    entry!("repo.local", "Local", "Local"),
    entry!("repo.remote", "Remoto", "Remote"),
    entry!("repo.remote_add", "Añadir remoto", "Add remote"),
    entry!("repo.remote_add_hint", "Añadir un remoto", "Add a remote"),
    entry!(
        "repo.checkout_hint",
        "Doble clic para cambiar a esta rama",
        "Double-click to switch to this branch"
    ),
    entry!(
        "repo.branch_remote_too",
        "También en el remoto",
        "Also on the remote"
    ),
    entry!("repo.branch_local_only", "Solo local", "Local only"),
    entry!(
        "repo.filter_branch",
        "Ver solo esta rama",
        "Show only this branch"
    ),
    entry!(
        "repo.branch_from_here",
        "Nueva rama desde aquí",
        "New branch from here"
    ),
    entry!(
        "repo.branch_tracks_remote",
        "Doble clic para crear una rama local que la siga",
        "Double-click to create a local branch tracking it"
    ),
    entry!(
        "repo.branch_has_local",
        "Tienes una rama local que la sigue",
        "You have a local branch tracking it"
    ),
    entry!(
        "repo.switched",
        "Ahora estás en {ref}",
        "You are now on {ref}"
    ),
    entry!(
        "repo.switch_failed",
        "No se pudo cambiar a {ref}",
        "Could not switch to {ref}"
    ),
    entry!(
        "repo.branch_upstream",
        "Sigue a {upstream} — la rama remota NO se borra",
        "Tracks {upstream} — the remote branch is NOT deleted"
    ),
    entry!(
        "repo.branch_no_remote",
        "No está publicada en ningún remoto",
        "Not published to any remote"
    ),
    entry!(
        "repo.branch_force",
        "Forzar aunque no esté fusionada (se pueden perder commits)",
        "Force even if not merged (commits may be lost)"
    ),
    entry!(
        "repo.branch_force_warning",
        "El borrado forzado puede hacer que pierdas commits que solo existen en esta rama.",
        "Force deletion can lose commits that only exist on this branch."
    ),
    entry!(
        "repo.branch_confirm_type",
        "Escribe \"{name}\" para confirmar",
        "Type \"{name}\" to confirm"
    ),
    entry!(
        "repo.branch_delete_safe",
        "Si la rama no está fusionada, git rechazará el borrado y no se perderá nada.",
        "If the branch is not merged, git rejects the deletion and nothing is lost."
    ),
    // #407: selección múltiple y borrado en lote de ramas locales.
    entry!(
        "repo.branch_select",
        "Seleccionar rama {name}",
        "Select branch {name}"
    ),
    entry!(
        "repo.branch_select_folder",
        "Seleccionar todas las ramas de {folder}",
        "Select all branches in {folder}"
    ),
    entry!(
        "repo.branch_selected_one",
        "{n} seleccionada",
        "{n} selected"
    ),
    entry!(
        "repo.branch_selected_count",
        "{n} seleccionadas",
        "{n} selected"
    ),
    entry!(
        "repo.branch_delete_selected",
        "Eliminar seleccionadas ({n})",
        "Delete selected ({n})"
    ),
    entry!(
        "repo.branch_clear_selection",
        "Quitar selección",
        "Clear selection"
    ),
    entry!(
        "repo.folder_delete_all",
        "Eliminar todas las ramas de la carpeta",
        "Delete all branches in folder"
    ),
    entry!(
        "repo.folder_select_all",
        "Seleccionar ramas de la carpeta",
        "Select branches in folder"
    ),
    entry!(
        "repo.branch_delete_many_title",
        "Eliminar {n} ramas",
        "Delete {n} branches"
    ),
    entry!(
        "repo.branch_delete_skipped_notice",
        "La rama actual y las ramas en un worktree no se pueden borrar: se omitirán.",
        "The current branch and branches in a worktree cannot be deleted: they will be skipped."
    ),
    entry!(
        "repo.branch_delete_none_deletable",
        "No hay ramas que se puedan borrar en esta selección.",
        "No branches in this selection can be deleted."
    ),
    entry!(
        "repo.branch_delete_will_skip",
        "Se omitirá",
        "Will be skipped"
    ),
    entry!("repo.branch_delete_merged", "Fusionada", "Merged"),
    entry!("repo.branch_delete_unmerged", "Sin fusionar", "Not merged"),
    entry!("repo.branch_delete_missing", "No existe", "Does not exist"),
    entry!(
        "repo.branch_delete_in_worktree",
        "En worktree: {paths}",
        "In worktree: {paths}"
    ),
    entry!(
        "repo.branch_force_batch",
        "Forzar también las ramas sin fusionar (se pueden perder commits)",
        "Force even unmerged branches (commits may be lost)"
    ),
    entry!(
        "repo.branch_delete_many_confirm",
        "Se intentarán borrar {n} ramas.",
        "Will try to delete {n} branches."
    ),
    entry!(
        "repo.branch_delete_results_title",
        "Resultado por rama",
        "Per-branch result"
    ),
    entry!(
        "repo.branch_delete_confirm_button",
        "Eliminar ramas",
        "Delete branches"
    ),
    entry!("repo.branch_delete_result_deleted", "Borrada", "Deleted"),
    entry!(
        "repo.branch_delete_result_skipped_current",
        "Omitida: es la rama actual",
        "Skipped: it is the current branch"
    ),
    entry!(
        "repo.branch_delete_result_skipped_worktree",
        "Omitida: está en un worktree ({paths})",
        "Skipped: checked out in a worktree ({paths})"
    ),
    entry!(
        "repo.branch_delete_result_missing",
        "Omitida: ya no existe",
        "Skipped: it no longer exists"
    ),
    entry!(
        "repo.branch_delete_result_not_merged",
        "No se borró: no está fusionada (marca «forzar»)",
        "Not deleted: it is not merged (enable force)"
    ),
    entry!(
        "repo.branch_delete_result_failed",
        "No se pudo borrar",
        "Could not delete"
    ),
    entry!(
        "repo.branch_delete_done_batch",
        "Se borraron {n} ramas",
        "Deleted {n} branches"
    ),
    entry!(
        "repo.branch_delete_some_failed",
        "Algunas ramas no se pudieron borrar",
        "Some branches could not be deleted"
    ),
    // ─────────── Historial / grafo ───────────
    entry!("graph.filters", "Filtros", "Filters"),
    entry!(
        "graph.filters_active",
        "Filtros, {n} activos",
        "Filters, {n} active"
    ),
    entry!("graph.filters_hide", "Ocultar filtros", "Hide filters"),
    entry!("graph.filters_show", "Mostrar filtros", "Show filters"),
    entry!(
        "graph.filters_history",
        "Filtros del historial",
        "History filters"
    ),
    entry!("graph.filter_message", "Mensaje…", "Message…"),
    entry!("graph.filter_author", "Autor o email…", "Author or email…"),
    entry!(
        "graph.filter_author_label",
        "Autor o email",
        "Author or email"
    ),
    entry!("graph.filter_branch", "Todas las ramas", "All branches"),
    entry!("graph.filter_from", "Desde", "From"),
    entry!("graph.filter_to", "Hasta", "To"),
    entry!("graph.filter_path", "Ruta de archivo…", "File path…"),
    entry!("graph.filter_merges_with", "Con fusiones", "With merges"),
    entry!(
        "graph.filter_merges_without",
        "Sin fusiones",
        "Without merges"
    ),
    entry!("graph.filter_merges_only", "Solo fusiones", "Only merges"),
    entry!("graph.loading", "Cargando historial…", "Loading history…"),
    entry!(
        "graph.load_failed",
        "No se pudo cargar el historial",
        "Could not load history"
    ),
    entry!(
        "graph.reveal_filtered",
        "El commit de la rama queda fuera de los filtros activos",
        "The branch commit is outside the active filters"
    ),
    entry!(
        "graph.reveal_not_found",
        "El commit de la rama no se encontró en el historial cargado",
        "The branch commit was not found in the loaded history"
    ),
    entry!(
        "graph.empty_repo",
        "Este repositorio aún no tiene commits",
        "This repository has no commits yet"
    ),
    entry!(
        "graph.empty_filter",
        "Ningún commit coincide con los filtros",
        "No commit matches the filters"
    ),
    entry!(
        "graph.list_aria",
        "Lista de commits. Usa las flechas arriba y abajo, Inicio y Fin para moverte; Enter abre el detalle del commit.",
        "Commit list. Use Up/Down, Home and End to move; Enter opens the commit details."
    ),
    entry!("graph.detail_title", "Detalle del commit", "Commit details"),
    entry!("graph.files_count_one", "{n} archivo", "{n} file"),
    entry!("graph.files_count_many", "{n} archivos", "{n} files"),
    entry!(
        "graph.detail_loading",
        "Cargando detalle del commit…",
        "Loading commit details…"
    ),
    entry!("graph.copy_hash", "Copiar hash", "Copy hash"),
    entry!(
        "graph.explain_ai",
        "Explicar este commit con IA",
        "Explain this commit with AI"
    ),
    entry!(
        "graph.explain_ai_hint",
        "Explica el commit en lenguaje llano; no modifica nada",
        "Explains the commit in plain language; changes nothing"
    ),
    entry!(
        "graph.explain_ai_button",
        "Explicar con IA",
        "Explain with AI"
    ),
    entry!(
        "graph.panel_hide",
        "Ocultar el panel de archivos",
        "Hide the files panel"
    ),
    entry!(
        "graph.panel_close",
        "Cerrar el panel de detalle",
        "Close the detail panel"
    ),
    entry!(
        "graph.panel_show",
        "Mostrar el panel de archivos",
        "Show the files panel"
    ),
    entry!("graph.legend", "Leyenda", "Legend"),
    entry!("graph.legend_local", "local", "local"),
    entry!("graph.legend_remote", "remoto", "remote"),
    entry!("graph.legend_synced", "sincronizado", "synced"),
    entry!("graph.legend_unpushed", "◌ sin subir", "◌ unpushed"),
    entry!(
        "graph.legend_incoming",
        "↓ en remoto, sin bajar",
        "↓ on remote, not pulled"
    ),
    entry!("graph.commits_one", "{n} commit", "{n} commit"),
    entry!("graph.commits_many", "{n} commits", "{n} commits"),
    entry!("graph.wip", "Cambios sin commit", "Uncommitted changes"),
    entry!(
        "graph.wip_open",
        "Ver cambios pendientes",
        "View pending changes"
    ),
    entry!(
        "graph.wip_hint",
        "Ver y preparar los cambios pendientes sin salir del historial",
        "View and stage pending changes without leaving history"
    ),
    entry!(
        "graph.wip_in_changes",
        "Abrir en la vista Cambios",
        "Open in the Changes view"
    ),
    entry!("graph.wip_stash", "Guardar en stash…", "Save to stash…"),
    entry!(
        "graph.wip_discard",
        "Descartar cambios…",
        "Discard changes…"
    ),
    entry!(
        "graph.wip_discard_title",
        "¿Descartar todos los cambios?",
        "Discard all changes?"
    ),
    entry!(
        "graph.wip_discard_warning",
        "Se pierden los cambios preparados y sin preparar, y se borran los archivos nuevos. No se puede deshacer.",
        "Staged and unstaged changes are lost and new files are deleted. This cannot be undone."
    ),
    entry!(
        "graph.wip_discard_conflicts",
        "Los archivos en conflicto ({n}) no se tocan: resuélvelos o aborta la operación.",
        "Conflicted files ({n}) are left untouched: resolve them or abort the operation."
    ),
    entry!(
        "graph.wip_discard_only_conflicts",
        "Solo hay archivos en conflicto: resuélvelos o aborta la operación.",
        "There are only conflicted files: resolve them or abort the operation."
    ),
    entry!("graph.parent", "Ir al commit padre", "Go to parent commit"),
    entry!(
        "graph.compare_parent",
        "Calcular los archivos y el diff contra el padre {n}",
        "Compute files and diff against parent {n}"
    ),
    entry!("graph.merge_prefix", "Fusión: ", "Merge: "),
    entry!(
        "graph.compare_parent_aria",
        "Comparar el commit con un padre",
        "Compare the commit with a parent"
    ),
    entry!("graph.vs_parent", "vs padre {n}", "vs parent {n}"),
    // ─────────── Cambios ───────────
    entry!("changes.staged", "Preparados", "Staged"),
    entry!("changes.identity_local", "Este repo", "This repo"),
    entry!("changes.identity_global", "Global", "Global"),
    entry!("changes.identity_none", "Sin identidad", "No identity"),
    entry!(
        "changes.identity_no_title",
        "Sin identidad configurada",
        "No identity configured"
    ),
    entry!(
        "changes.identity_no_hint",
        "Elige un perfil para firmar los commits de este repositorio.",
        "Choose a profile to sign this repository's commits."
    ),
    entry!(
        "changes.identity_no_warning",
        "Aún no hay identidad configurada",
        "No identity configured yet"
    ),
    entry!(
        "changes.identity_no_warning_hint",
        "Git usará la identidad global si existe. Aplica un perfil para no hacer commit con el email equivocado.",
        "Git will use the global identity if it exists. Apply a profile to avoid committing with the wrong email."
    ),
    entry!(
        "changes.identity_profile_aria",
        "Perfil de identidad",
        "Identity profile"
    ),
    entry!(
        "changes.identity_profile_hint",
        "Cambiar el perfil de este repositorio",
        "Change this repository's profile"
    ),
    entry!(
        "changes.identity_choose",
        "Elegir perfil…",
        "Choose profile…"
    ),
    entry!(
        "changes.identity_manage",
        "Gestionar perfiles…",
        "Manage profiles…"
    ),
    entry!("changes.identity_use", "Usar «{name}»", "Use “{name}”"),
    entry!(
        "changes.identity_apply_aria",
        "Aplicar el perfil {name}",
        "Apply profile {name}"
    ),
    entry!(
        "changes.identity_configure",
        "Configurar perfil",
        "Set up profile"
    ),
    entry!(
        "changes.identity_will_commit",
        "Harás commit como {email}",
        "You are about to commit as {email}"
    ),
    entry!(
        "changes.identity_rule_suggests",
        "La regla sugiere «{name}» para este repositorio.",
        "The rule suggests “{name}” for this repository."
    ),
    entry!(
        "changes.conflict_bar_one",
        "{n} archivo en conflicto",
        "{n} conflicted file"
    ),
    entry!(
        "changes.conflict_bar_many",
        "{n} archivos en conflicto",
        "{n} conflicted files"
    ),
    entry!(
        "changes.ai_writing",
        "La IA está escribiendo…",
        "The AI is writing…"
    ),
    entry!(
        "changes.ai_generating_title",
        "La IA no pudo generar el mensaje",
        "The AI could not generate the message"
    ),
    entry!(
        "changes.stage_at_least_one",
        "Prepara al menos un archivo",
        "Stage at least one file"
    ),
    entry!("changes.diff_prepared", "preparado", "staged"),
    entry!("changes.diff_unprepared", "sin preparar", "unstaged"),
    entry!(
        "changes.stash_applied",
        "Cambios preparados",
        "Changes staged"
    ),
    entry!(
        "changes.stash_applied_hint",
        "Líneas añadidas al índice",
        "Lines added to the index"
    ),
    entry!(
        "changes.unstaged_done",
        "Cambios quitados de preparados",
        "Changes unstaged"
    ),
    entry!(
        "changes.worktree_unchanged",
        "El árbol de trabajo no se ha modificado",
        "The working tree was not modified"
    ),
    entry!(
        "changes.reverted_selection",
        "Se han revertido las líneas seleccionadas",
        "The selected lines were reverted"
    ),
    entry!(
        "changes.apply_selection_failed",
        "No se pudo aplicar la selección",
        "Could not apply the selection"
    ),
    entry!(
        "changes.resolve_ai_failed",
        "La IA no pudo resolver los conflictos",
        "The AI could not resolve the conflicts"
    ),
    entry!("changes.unstaged", "Sin preparar", "Unstaged"),
    entry!(
        "changes.discard_title",
        "¿Descartar cambios?",
        "Discard changes?"
    ),
    entry!(
        "changes.discard_warning",
        "Los cambios sin commit de estos archivos se perderán y no se pueden recuperar.",
        "Uncommitted changes in these files will be lost and cannot be recovered."
    ),
    entry!(
        "changes.discard_done",
        "Cambios descartados",
        "Changes discarded"
    ),
    entry!(
        "changes.discard_failed",
        "No se pudieron descartar los cambios",
        "Could not discard the changes"
    ),
    entry!("changes.loading", "Cargando cambios…", "Loading changes…"),
    entry!("changes.conflict", "En conflicto", "Conflicted"),
    entry!("changes.open_all", "Abrir todo", "Open all"),
    entry!("changes.stage_all", "Preparar todo", "Stage all"),
    entry!("changes.unstage_all", "Quitar todo", "Unstage all"),
    entry!("changes.stage_file", "Preparar {file}", "Stage {file}"),
    entry!("changes.unstage_file", "Quitar {file}", "Unstage {file}"),
    entry!("changes.open_file", "Abrir {file}", "Open {file}"),
    entry!(
        "changes.discard_file_aria",
        "Descartar cambios de {file}",
        "Discard changes in {file}"
    ),
    entry!(
        "changes.show_more",
        "Mostrar más ({n} archivos ocultos)",
        "Show more ({n} hidden files)"
    ),
    entry!("changes.discard_all", "Descartar todo", "Discard all"),
    entry!(
        "changes.discard_file",
        "Descartar cambios",
        "Discard changes"
    ),
    entry!(
        "changes.conflicts_hint",
        "Puedes resolverlos a mano o pedir propuestas a la IA.",
        "Resolve them by hand or ask the AI for proposals."
    ),
    entry!(
        "changes.resolve_all_ai",
        "Resolver todos los conflictos con IA",
        "Resolve all conflicts with AI"
    ),
    entry!(
        "changes.resolve_all_ai_hint",
        "Propone una resolución por archivo; nada se aplica ni se marca como resuelto",
        "Proposes a resolution per file; nothing is applied or marked resolved"
    ),
    entry!(
        "changes.resolve_all_ai_button",
        "Resolver todo con IA",
        "Resolve all with AI"
    ),
    entry!(
        "changes.summary_placeholder",
        "Resumen del commit",
        "Commit summary"
    ),
    entry!(
        "changes.summary_hint",
        "Recomendado: 72 caracteres como máximo",
        "Recommended: 72 characters max"
    ),
    entry!(
        "changes.body_label",
        "Descripción del commit",
        "Commit description"
    ),
    entry!("changes.generate_ai", "Generar con IA", "Generate with AI"),
    entry!(
        "changes.generate_ai_hint",
        "Generar título y descripción a partir de los cambios preparados",
        "Generate title and description from staged changes"
    ),
    entry!("changes.commit", "Commit", "Commit"),
    entry!("changes.commit_count", "Commit ({n})", "Commit ({n})"),
    entry!("changes.amend", "Corregir último", "Amend last"),
    entry!(
        "changes.summary_short",
        "Resumen del commit",
        "Commit summary"
    ),
    entry!(
        "changes.body_short",
        "Descripción (opcional)",
        "Description (optional)"
    ),
    entry!("changes.files_one", "{n} archivo", "{n} file"),
    entry!("changes.files_many", "{n} archivos", "{n} files"),
    entry!(
        "changes.push_after",
        "Publicar tras el commit",
        "Push after commit"
    ),
    entry!(
        "changes.push_after_hint",
        "Publica la rama al terminar el commit, como el botón «Publicar» (no tras corregir el último)",
        "Push the branch after committing, like the Push button (not after amending)"
    ),
    entry!("changes.skip_hooks", "Saltar hooks", "Skip hooks"),
    entry!(
        "changes.skip_hooks_hint",
        "No ejecuta los hooks pre-commit y commit-msg (git commit --no-verify)",
        "Don't run the pre-commit and commit-msg hooks (git commit --no-verify)"
    ),
    entry!("changed_files.changed_one", "{n} cambio", "{n} change"),
    entry!("changed_files.changed_many", "{n} cambios", "{n} changes"),
    entry!(
        "changes.amend_hint",
        "Corregir el último commit (git commit --amend)",
        "Amend the last commit (git commit --amend)"
    ),
    entry!(
        "changes.stage_first",
        "Prepara algún archivo primero",
        "Stage a file first"
    ),
    entry!(
        "changes.write_summary",
        "Escribe un resumen",
        "Write a summary"
    ),
    entry!(
        "changes.resolve_first",
        "Resuelve los conflictos primero",
        "Resolve the conflicts first"
    ),
    entry!("changes.commit_created", "Commit creado", "Commit created"),
    entry!(
        "changes.commit_amended",
        "Commit corregido",
        "Commit amended"
    ),
    entry!(
        "changes.commit_failed",
        "No se pudo hacer commit",
        "Could not commit"
    ),
    entry!(
        "changes.file_history_hint",
        "Commits que tocaron este archivo (git log --follow)",
        "Commits that touched this file (git log --follow)"
    ),
    entry!("changes.blame", "Blame", "Blame"),
    entry!(
        "changes.blame_hint",
        "Autor y fecha de cada línea (git blame)",
        "Author and date of each line (git blame)"
    ),
    entry!("changes.diff_actions", "Acciones del diff", "Diff actions"),
    entry!(
        "changes.no_selection",
        "Ninguna línea seleccionada",
        "No line selected"
    ),
    entry!(
        "changes.selected_one",
        "línea seleccionada",
        "line selected"
    ),
    entry!(
        "changes.selected_many",
        "líneas seleccionadas",
        "lines selected"
    ),
    entry!("changes.select_all", "Seleccionar todo", "Select all"),
    entry!(
        "changes.select_all_hint",
        "Seleccionar todas las líneas cambiadas",
        "Select all changed lines"
    ),
    entry!(
        "changes.clear_selection",
        "Limpiar la selección",
        "Clear selection"
    ),
    entry!("changes.clear", "Limpiar", "Clear"),
    entry!(
        "changes.unstage_selection",
        "Quitar de preparados las líneas seleccionadas",
        "Unstage selected lines"
    ),
    entry!(
        "changes.unstage_selection_button",
        "Quitar selección",
        "Unstage selection"
    ),
    entry!(
        "changes.discard_selection",
        "Descartar las líneas seleccionadas del árbol de trabajo",
        "Discard selected lines from the working tree"
    ),
    entry!(
        "changes.discard_selection_button",
        "Descartar selección",
        "Discard selection"
    ),
    entry!(
        "changes.stage_selection",
        "Preparar las líneas seleccionadas",
        "Stage selected lines"
    ),
    entry!(
        "changes.stage_selection_button",
        "Preparar selección",
        "Stage selection"
    ),
    entry!(
        "changes.load_diff_failed",
        "No se pudo cargar el diff",
        "Could not load the diff"
    ),
    entry!(
        "changes.reload_diff",
        "Volver a cargar el diff",
        "Reload the diff"
    ),
    entry!("changes.reload", "Recargar", "Reload"),
    entry!("changes.loading_diff", "Cargando diff…", "Loading diff…"),
    entry!(
        "changes.load_conflict_failed",
        "No se pudo cargar el conflicto",
        "Could not load the conflict"
    ),
    entry!(
        "changes.loading_conflict",
        "Cargando conflicto…",
        "Loading conflict…"
    ),
    entry!("changes.ai_review", "Revisar propuesta", "Review proposal"),
    entry!(
        "changes.ai_pending",
        "Archivos con propuesta pendiente: {pending} de {total}. Nada se aplica ni se marca como resuelto hasta que revises cada archivo.",
        "Files with a pending proposal: {pending} of {total}. Nothing is applied or marked resolved until you review each file."
    ),
    entry!(
        "changes.discard_selection_title",
        "¿Descartar las líneas seleccionadas?",
        "Discard the selected lines?"
    ),
    entry!(
        "changes.discard_selection_warning",
        "Estas líneas del árbol de trabajo se perderán y no se pueden recuperar. Lo que ya está preparado no se toca.",
        "These working-tree lines will be lost and cannot be recovered. Staged content is untouched."
    ),
    entry!(
        "changes.discard_preview",
        "Previsualización del diff que se perderá",
        "Preview of the diff that will be lost"
    ),
    entry!("changes.more", "… y {n} más", "… and {n} more"),
    entry!(
        "changes.discard_lines_one",
        "Descartar {n} línea",
        "Discard {n} line"
    ),
    entry!(
        "changes.discard_lines_many",
        "Descartar {n} líneas",
        "Discard {n} lines"
    ),
    entry!(
        "changes.discard_files_one",
        "Descartar {n} archivo",
        "Discard {n} file"
    ),
    entry!(
        "changes.discard_files_many",
        "Descartar {n} archivos",
        "Discard {n} files"
    ),
    // ─────────── Ajustes ───────────
    entry!("settings.general", "General", "General"),
    entry!("settings.terminal", "Terminal", "Terminal"),
    entry!(
        "settings.ai",
        "Inteligencia artificial",
        "Artificial intelligence"
    ),
    entry!(
        "settings.profiles",
        "Perfiles de identidad",
        "Identity profiles"
    ),
    entry!(
        "settings.language",
        "Idioma de la interfaz",
        "Interface language"
    ),
    entry!(
        "settings.language_help",
        "El cambio se aplica al instante y se guarda para el próximo arranque.",
        "The change applies immediately and is saved for the next start."
    ),
    entry!("settings.theme", "Tema", "Theme"),
    entry!("settings.theme_dark", "Oscuro", "Dark"),
    entry!("settings.theme_light", "Claro", "Light"),
    entry!("settings.theme_system", "Según el sistema", "Follow system"),
    entry!(
        "settings.syntax_theme",
        "Tema del resaltado de sintaxis",
        "Syntax highlighting theme"
    ),
    entry!(
        "settings.syntax_theme_help",
        "Se aplica a los diffs y bloques de código. «Seguir el tema de la app» usa GitHub oscuro o claro según el tema de la app.",
        "Applies to diffs and code blocks. «Follow app theme» uses GitHub Dark or Light according to the app theme."
    ),
    entry!(
        "syntax.theme_select",
        "Tema del resaltado de sintaxis",
        "Syntax highlighting theme"
    ),
    entry!("syntax.theme_quick", "Tema de sintaxis", "Syntax theme"),
    entry!(
        "syntax.theme_follow",
        "Seguir el tema de la app",
        "Follow app theme"
    ),
    entry!("syntax.theme_github_light", "GitHub claro", "GitHub Light"),
    entry!("syntax.theme_github_dark", "GitHub oscuro", "GitHub Dark"),
    entry!("syntax.theme_monokai", "Monokai", "Monokai"),
    entry!("syntax.theme_one_dark", "One Dark", "One Dark"),
    entry!(
        "syntax.limit_notice",
        "Resaltado desactivado: el diff tiene {n} líneas (máximo {max}).",
        "Highlighting disabled: the diff has {n} lines (maximum {max})."
    ),
    entry!("settings.group_appearance", "Apariencia", "Appearance"),
    entry!("settings.group_tools", "Herramientas", "Tools"),
    entry!("settings.group_behavior", "Comportamiento", "Behavior"),
    entry!("settings.group_privacy", "Privacidad", "Privacy"),
    entry!(
        "settings.git_path",
        "Ruta del binario git",
        "git binary path"
    ),
    entry!(
        "settings.git_missing",
        "No se ha encontrado git",
        "git was not found"
    ),
    entry!(
        "settings.git_detected",
        "Detectado git {version}",
        "Detected git {version}"
    ),
    entry!(
        "settings.git_missing_help",
        "Instala git o indica su ruta",
        "Install git or set its path"
    ),
    entry!(
        "settings.gh_path",
        "Ruta del binario GitHub CLI (gh)",
        "GitHub CLI (gh) binary path"
    ),
    entry!(
        "settings.gh_missing",
        "No se ha encontrado gh; GitHub quedará desactivado",
        "gh was not found; GitHub will be disabled"
    ),
    entry!(
        "settings.gh_detected",
        "Detectado gh {version}",
        "Detected gh {version}"
    ),
    entry!(
        "settings.pull_mode",
        "Al actualizar la rama",
        "When pulling"
    ),
    entry!(
        "settings.pull_merge",
        "Fusión (por defecto)",
        "Merge (default)"
    ),
    entry!("settings.pull_rebase", "Rebase", "Rebase"),
    entry!(
        "settings.gravatar",
        "Mostrar avatares del proveedor y de Gravatar",
        "Show provider and Gravatar avatars"
    ),
    entry!(
        "settings.gravatar_help",
        "Arka solicita la foto al proveedor. Si no está disponible y hay correo, envía su hash MD5 a Gravatar. Al desactivar esta opción solo se muestran iniciales.",
        "Arka requests the profile photo from the provider. If unavailable, it sends the MD5 hash of the email to Gravatar when available. Turn this off to show initials only."
    ),
    entry!(
        "settings.auto_refresh",
        "Refresco automático de Proyectos",
        "Automatic Projects refresh"
    ),
    entry!(
        "settings.auto_refresh_help",
        "Recarga en segundo plano el estado de las tarjetas visibles. No trae cambios de la red.",
        "Refreshes visible cards in the background. It does not run a network fetch."
    ),
    entry!("settings.auto_refresh_off", "Desactivado", "Off"),
    entry!(
        "settings.auto_refresh_every",
        "Cada {n} min",
        "Every {n} min"
    ),
    entry!(
        "settings.auto_fetch",
        "Traer automáticamente",
        "Automatic fetch"
    ),
    entry!(
        "settings.auto_fetch_help",
        "Comprueba en segundo plano si hay cambios en los remotos del repositorio abierto, los trae y limpia las ramas remotas borradas. Nunca pide credenciales: si falla, lo verás en la barra del repositorio.",
        "Checks the open repository's remotes for changes in the background (fetch --prune). It never asks for credentials: if it fails, you'll see it in the repository toolbar."
    ),
    entry!(
        "settings.worktrees_base",
        "Carpeta base de los worktrees",
        "Worktrees base folder"
    ),
    entry!(
        "settings.worktrees_base_help",
        "Se usa para todos los repositorios salvo que uno tenga su propia carpeta. Por defecto, junto al repositorio.",
        "Used for every repository unless one sets its own folder. Defaults to next to the repository."
    ),
    entry!(
        "settings.worktrees_base_placeholder",
        "Por defecto: junto al repositorio",
        "Default: next to the repository"
    ),
    entry!("settings.pick_folder", "Elegir carpeta…", "Choose folder…"),
    entry!(
        "settings.worktrees_base_pick",
        "Carpeta base para los worktrees",
        "Base folder for worktrees"
    ),
    entry!(
        "settings.gh_status_installed",
        "instalado ({version}) — PRs, issues, checks y notificaciones listos",
        "installed ({version}) — PRs, issues, checks and notifications ready"
    ),
    entry!(
        "settings.gh_status_missing",
        "no instalado (opcional)",
        "not installed (optional)"
    ),
    entry!(
        "settings.terminal_intro",
        "Terminales integradas por worktree. Abre el panel con ",
        "Integrated terminals per worktree. Open the panel with "
    ),
    entry!(
        "settings.terminal_intro_suffix",
        " o con el botón ",
        " or with the "
    ),
    entry!(
        "settings.terminal_button_suffix",
        " de cada sub-pestaña.",
        " button on each sub-tab."
    ),
    entry!(
        "settings.terminal_shell",
        "Shell de la terminal integrada",
        "Integrated terminal shell"
    ),
    entry!(
        "settings.terminal_shell_help",
        "Vacío = $SHELL en macOS/Linux y PowerShell en Windows.",
        "Empty = $SHELL on macOS/Linux and PowerShell on Windows."
    ),
    entry!(
        "settings.terminal_app",
        "Terminal del sistema",
        "System terminal"
    ),
    entry!(
        "settings.terminal_app_help",
        "Vacío = detección automática: Terminal/iTerm en macOS, Windows Terminal/PowerShell en Windows y x-terminal-emulator/GNOME Terminal/Konsole/xfce4-terminal/xterm en Linux.",
        "Empty = automatic detection: Terminal/iTerm on macOS, Windows Terminal/PowerShell on Windows and x-terminal-emulator/GNOME Terminal/Konsole/xfce4-terminal/xterm on Linux."
    ),
    entry!("settings.terminal_auto", "Automático", "Automatic"),
    entry!(
        "settings.terminal_note",
        "Al eliminar un worktree, Arka avisa y cierra antes sus terminales para que ningún proceso se quede usando la carpeta. Las terminales se ejecutan con un PTY local y nunca interpretan la ruta como una shell string.",
        "When deleting a worktree, Arka warns and closes its terminals first so no process keeps using the folder. Terminals run on a local PTY and never interpret the path as a shell string."
    ),
    entry!("settings.ai_title", "Asistente de IA", "AI assistant"),
    entry!(
        "settings.ai_connect",
        "Conectar proveedor",
        "Connect provider"
    ),
    entry!("settings.ai_recommended", "Recomendado", "Recommended"),
    entry!("settings.ai_active", "Activo", "Active"),
    entry!("settings.ai_key_saved", "clave guardada", "key saved"),
    entry!(
        "settings.ai_not_configured",
        "Sin configurar",
        "Not configured"
    ),
    entry!("settings.ai_model", "Modelo: {model}", "Model: {model}"),
    entry!("settings.ai_edit", "Editar", "Edit"),
    entry!(
        "settings.ai_edit_aria",
        "Editar {provider}",
        "Edit {provider}"
    ),
    entry!("settings.ai_connect_one", "Conectar", "Connect"),
    entry!(
        "settings.ai_connect_aria",
        "Conectar {provider}",
        "Connect {provider}"
    ),
    entry!("settings.ai_activate", "Activar", "Activate"),
    entry!("settings.ai_remove_key", "Quitar clave", "Remove key"),
    entry!(
        "settings.ai_remove_key_title",
        "Quitar la clave API",
        "Remove the API key"
    ),
    entry!(
        "settings.ai_remove_key_warning",
        "Se borrará del llavero del sistema la clave de {provider}. Para volver a usarlo tendrás que introducirla de nuevo.",
        "The {provider} key will be deleted from the system keychain. You will need to enter it again to use it."
    ),
    entry!(
        "settings.ai_key_removed",
        "Clave de {provider} eliminada",
        "{provider} key removed"
    ),
    entry!("settings.ai_model_label", "Modelo", "Model"),
    entry!(
        "settings.ai_language",
        "Idioma de los mensajes generados",
        "Generated message language"
    ),
    entry!(
        "settings.ai_conventional",
        "Usar Conventional Commits (feat:, fix:, docs:…)",
        "Use Conventional Commits (feat:, fix:, docs:…)"
    ),
    entry!(
        "settings.profiles_title",
        "Perfiles de identidad",
        "Identity profiles"
    ),
    entry!(
        "settings.profiles_intro",
        "Define quién firma tus commits y cámbialo por repositorio desde la vista de Cambios. El perfil activo se escribe en git global; las reglas se aplican solas al abrir un repo sin identidad local.",
        "Define who signs your commits and switch it per repository from Changes. The active profile is written to global git; rules apply by themselves when opening a repo without a local identity."
    ),
    entry!("settings.profile_new", "Nuevo perfil", "New profile"),
    entry!(
        "settings.profile_new_title",
        "Nuevo perfil de identidad",
        "New identity profile"
    ),
    entry!(
        "settings.profile_edit_title",
        "Editar perfil",
        "Edit profile"
    ),
    entry!("settings.profile_name", "Nombre del perfil", "Profile name"),
    entry!(
        "settings.profile_name_help",
        "Por ejemplo: Trabajo, Personal, Cliente X",
        "For example: Work, Personal, Client X"
    ),
    entry!(
        "settings.profile_author",
        "Nombre de autor (user.name)",
        "Author name (user.name)"
    ),
    entry!(
        "settings.profile_email",
        "Email (user.email)",
        "Email (user.email)"
    ),
    entry!(
        "settings.profile_email_invalid",
        "Introduce un email válido",
        "Enter a valid email"
    ),
    entry!(
        "settings.profile_signing",
        "Firma de commits (opcional)",
        "Commit signing (optional)"
    ),
    entry!(
        "settings.profile_signing_key",
        "Clave de firma (user.signingkey)",
        "Signing key (user.signingkey)"
    ),
    entry!("settings.profile_format", "Formato", "Format"),
    entry!(
        "settings.profile_sign_all",
        "Firmar todos los commits",
        "Sign all commits"
    ),
    entry!("settings.profile_color", "Color", "Color"),
    entry!("settings.profile_color_aria", "Color {n}", "Color {n}"),
    entry!(
        "settings.profile_sign_hint",
        "Firma los commits con esta clave",
        "Signs commits with this key"
    ),
    entry!(
        "settings.profile_rule_count_hint",
        "Reglas automáticas asociadas",
        "Associated automatic rules"
    ),
    entry!(
        "settings.profile_use_global_title",
        "Escribir esta identidad en git config --global",
        "Write this identity to git config --global"
    ),
    entry!(
        "settings.profile_no_repo",
        "Abre un repositorio para aplicar el perfil",
        "Open a repository to apply the profile"
    ),
    entry!(
        "settings.profile_apply_title",
        "Aplicar el perfil al repositorio {repo}",
        "Apply the profile to repository {repo}"
    ),
    entry!(
        "settings.profile_apply_repo_hint",
        "Aplicar un perfil escribe la identidad local del repositorio abierto.",
        "Applying a profile writes the open repository's local identity."
    ),
    entry!(
        "settings.profile_applied",
        "Perfil aplicado al repositorio",
        "Profile applied to the repository"
    ),
    entry!(
        "settings.profile_apply_failed",
        "No se pudo aplicar el perfil",
        "Could not apply the profile"
    ),
    entry!(
        "settings.profile_global_updated",
        "Perfil global actualizado",
        "Global profile updated"
    ),
    entry!(
        "settings.profile_global_updated_hint",
        "git usará esta identidad en los repositorios sin identidad local.",
        "git will use this identity in repositories without a local identity."
    ),
    entry!(
        "settings.profile_global_failed",
        "No se pudo escribir la configuración global",
        "Could not write the global configuration"
    ),
    entry!(
        "settings.profile_duplicated",
        "Perfil duplicado",
        "Profile duplicated"
    ),
    entry!(
        "settings.profile_duplicate_failed",
        "No se pudo duplicar el perfil",
        "Could not duplicate the profile"
    ),
    entry!("settings.profile_copy_suffix", " (copia)", " (copy)"),
    entry!(
        "settings.profile_active_global_hint",
        "Perfil activo para git global",
        "Active profile for global git"
    ),
    entry!(
        "settings.profile_global_target",
        "Sincronizar actualizará «{name}»",
        "Syncing will update “{name}”"
    ),
    entry!(
        "settings.profile_rules_profile_placeholder",
        "Perfil…",
        "Profile…"
    ),
    entry!(
        "settings.profile_delete_title",
        "Eliminar perfil",
        "Delete profile"
    ),
    entry!(
        "settings.profile_delete_warning",
        "Vas a eliminar el perfil «{name}» ({email}) y todas sus reglas. Esta acción no se puede deshacer.",
        "You are about to delete the profile “{name}” ({email}) and all its rules. This cannot be undone."
    ),
    entry!(
        "settings.profile_delete_active",
        "Es el perfil activo (global): se borra de Arka, pero git conservará la configuración global ya escrita en .gitconfig.",
        "This is the active (global) profile: it is removed from Arka, but git keeps the global config already written to .gitconfig."
    ),
    entry!(
        "settings.profile_deleted",
        "Perfil eliminado",
        "Profile deleted"
    ),
    entry!(
        "settings.profile_delete_failed",
        "No se pudo eliminar el perfil",
        "Could not delete the profile"
    ),
    entry!("settings.profile_use_repo", "Al repo", "To repo"),
    entry!(
        "settings.profile_use_repo_hint",
        "Aplicar el perfil {name} al repositorio abierto",
        "Apply profile {name} to the open repository"
    ),
    entry!("settings.profile_use_global", "Global", "Global"),
    entry!(
        "settings.profile_use_global_hint",
        "Usar el perfil {name} como global",
        "Use profile {name} as global"
    ),
    entry!(
        "settings.profile_edit_hint",
        "Editar el perfil {name}",
        "Edit profile {name}"
    ),
    entry!(
        "settings.profile_duplicate",
        "Duplicar perfil",
        "Duplicate profile"
    ),
    entry!(
        "settings.profile_duplicate_hint",
        "Duplicar el perfil {name}",
        "Duplicate profile {name}"
    ),
    entry!(
        "settings.profile_delete_hint",
        "Eliminar el perfil {name}",
        "Delete profile {name}"
    ),
    entry!(
        "settings.profile_active_global",
        "Activo (global)",
        "Active (global)"
    ),
    entry!(
        "settings.profile_global_card",
        "Git global (.gitconfig)",
        "Global git (.gitconfig)"
    ),
    entry!(
        "settings.profile_global_differs",
        "Cambios sin sincronizar",
        "Unsynced changes"
    ),
    entry!("settings.profile_sync", "Sincronizar", "Sync"),
    entry!(
        "settings.profile_sync_hint",
        "Sincronizar un perfil con la identidad global de git",
        "Sync a profile with the global git identity"
    ),
    entry!(
        "settings.profile_global_changed",
        "La identidad global ha cambiado fuera de Arka. Sincroniza para reflejarla en un perfil; no se sobrescribe nada sin confirmación.",
        "The global identity changed outside Arka. Sync it into a profile; nothing is overwritten without confirmation."
    ),
    entry!(
        "settings.profile_global_unreadable",
        "No se pudo leer la identidad global de git. Revisa que git esté instalado y que user.name/user.email estén configurados.",
        "Could not read the global git identity. Check that git is installed and user.name/user.email are set."
    ),
    entry!("settings.rules", "Reglas automáticas", "Automatic rules"),
    entry!(
        "settings.rules_help",
        "Al abrir un repo sin identidad local se aplica la regla más específica. Admite ",
        "When opening a repo without a local identity, the most specific rule applies. Supports "
    ),
    entry!(
        "settings.rules_personal",
        " para tu carpeta personal y ",
        " for your personal folder and "
    ),
    entry!(
        "settings.rules_help_suffix",
        " para remotos.",
        " for remotes."
    ),
    entry!(
        "settings.rules_empty",
        "Todavía no hay reglas. Crea la primera debajo.",
        "No rules yet. Create the first one below."
    ),
    entry!("settings.rules_kind", "Tipo de regla", "Rule type"),
    entry!(
        "settings.rules_pattern",
        "Patrón de la regla",
        "Rule pattern"
    ),
    entry!(
        "settings.rules_profile",
        "Perfil de la regla",
        "Rule profile"
    ),
    entry!("settings.rules_add", "Añadir regla", "Add rule"),
    entry!("settings.rules_delete", "Eliminar regla", "Delete rule"),
    entry!(
        "settings.rules_delete_hint",
        "Eliminar la regla {pattern}",
        "Delete rule {pattern}"
    ),
    entry!(
        "settings.rules_delete_confirm_title",
        "¿Eliminar la regla?",
        "Delete the rule?"
    ),
    entry!(
        "settings.rules_delete_confirm_warning",
        "Los repositorios que coincidan con {pattern} dejarán de recibir su perfil de identidad automáticamente.",
        "Repositories matching {pattern} will no longer get their identity profile automatically."
    ),
    entry!(
        "settings.rules_delete_failed",
        "No se pudo eliminar la regla",
        "Could not delete the rule"
    ),
    entry!("settings.rules_folder", "Carpeta", "Folder"),
    entry!("settings.rules_remote", "Remoto", "Remote"),
    entry!(
        "settings.no_profiles",
        "Aún no tienes perfiles. Crea uno para «Trabajo» y otro para «Personal»; las reglas decidirán cuál usar.",
        "You have no profiles yet. Create one for “Work” and one for “Personal”; rules decide which to use."
    ),
    entry!(
        "settings.sync_title",
        "Sincronizar con git global",
        "Sync with global git"
    ),
    entry!("settings.sync_action", "Acción", "Action"),
    entry!("settings.sync_global_name", "Nombre global", "Global name"),
    entry!("settings.sync_global_email", "Email global", "Global email"),
    entry!(
        "settings.sync_missing",
        "No hay una identidad global completa: configura user.name y user.email o aplica un perfil como global.",
        "There is no complete global identity: set user.name and user.email or apply a profile as global."
    ),
    entry!(
        "settings.sync_new",
        "Se creará un perfil nuevo «Global».",
        "A new “Global” profile will be created."
    ),
    entry!(
        "settings.sync_update",
        "Se actualizará el perfil «{name}».",
        "The profile “{name}” will be updated."
    ),
    entry!(
        "settings.sync_note",
        "Ningún perfil se modifica sin esta confirmación. Si ya existe uno con el mismo email o nombre, se actualiza; nunca se duplica.",
        "No profile changes without this confirmation. If one with the same email or name exists, it is updated; it is never duplicated."
    ),
    entry!(
        "settings.sync_done_created",
        "Perfil global importado",
        "Global profile imported"
    ),
    entry!(
        "settings.sync_done_updated",
        "Perfil global actualizado",
        "Global profile updated"
    ),
    entry!(
        "settings.sync_done_same",
        "Identidad global sincronizada",
        "Global identity synced"
    ),
    entry!(
        "settings.sync_failed",
        "No se pudo sincronizar la identidad global",
        "Could not sync the global identity"
    ),
    entry!("settings.identity_no_name", "Sin nombre", "No name"),
    entry!("settings.identity_no_email", "Sin email", "No email"),
    // ─────────── GitHub ───────────
    entry!("github.title", "GitHub", "GitHub"),
    entry!("github.prs", "Pull requests", "Pull requests"),
    entry!("github.issues", "Issues", "Issues"),
    entry!("github.notifications", "Notificaciones", "Notifications"),
    entry!("github.open_count_one", "{n} abierta", "{n} open"),
    entry!("github.open_count_many", "{n} abiertas", "{n} open"),
    entry!("github.unread_count", "{n} sin leer", "{n} unread"),
    entry!(
        "github.filter_prs",
        "Filtrar pull requests",
        "Filter pull requests"
    ),
    entry!("github.filter_issues", "Filtrar issues", "Filter issues"),
    entry!(
        "github.filter_notifications",
        "Filtrar notificaciones",
        "Filter notifications"
    ),
    entry!(
        "github.notifications_aria",
        "Notificaciones de GitHub",
        "GitHub notifications"
    ),
    entry!(
        "github.notifications_unread_aria",
        "Notificaciones de GitHub: {n} sin leer",
        "GitHub notifications: {n} unread"
    ),
    entry!(
        "github.open_notifications_center",
        "Abrir el centro de notificaciones",
        "Open the notification center"
    ),
    entry!(
        "github.refresh_hint",
        "Recargar el estado de GitHub",
        "Refresh GitHub status"
    ),
    entry!("github.discussion", "Discusión", "Discussion"),
    entry!("github.activity", "Actividad", "Activity"),
    entry!(
        "github.review_requested",
        "Revisión solicitada",
        "Review requested"
    ),
    entry!(
        "github.approval_requested",
        "Aprobación solicitada",
        "Approval requested"
    ),
    entry!("github.mention", "Mención", "Mention"),
    entry!("github.assigned", "Asignada", "Assigned"),
    entry!("github.assigned_to_me", "Asignadas a mí", "Assigned to me"),
    entry!("github.your_activity", "Tu actividad", "Your activity"),
    entry!("github.comment", "Comentario", "Comment"),
    entry!("github.state_change", "Cambio de estado", "State change"),
    entry!("github.security", "Seguridad", "Security"),
    entry!("github.invitation", "Invitación", "Invitation"),
    entry!("github.subscribed", "Seguimiento", "Subscribed"),
    entry!("github.manual", "Manual", "Manual"),
    entry!("github.notification", "Notificación", "Notification"),
    entry!("github.search", "Buscar en GitHub", "Search GitHub"),
    entry!(
        "github.search_placeholder",
        "Buscar por título, autor o número",
        "Search by title, author or number"
    ),
    entry!("github.session", "Sesión: @", "Session: @"),
    entry!("github.all", "Todas", "All"),
    entry!("github.mine", "Mías", "Mine"),
    entry!("github.review", "Para revisar", "To review"),
    entry!("github.unread", "No leídas", "Unread"),
    entry!("github.caught_up", "Todo al día", "All caught up"),
    entry!("github.mark_all", "Marcar todas", "Mark all"),
    entry!("github.new_pr", "Nueva PR", "New PR"),
    entry!("github.new_issue", "Nueva issue", "New issue"),
    entry!(
        "github.status_failed",
        "No se pudo comprobar GitHub CLI",
        "Could not check GitHub CLI"
    ),
    entry!(
        "github.session_note",
        "Arka usa tu sesión de GitHub CLI: no guarda tokens propios.",
        "Arka uses your GitHub CLI session: it stores no tokens of its own."
    ),
    entry!("github.sections", "Secciones de GitHub", "GitHub sections"),
    entry!(
        "github.no_description",
        "Sin descripción.",
        "No description."
    ),
    entry!(
        "github.no_checks",
        "Sin checks configurados.",
        "No checks configured."
    ),
    entry!("github.no_commits", "Sin commits.", "No commits."),
    entry!(
        "github.checkout_pr",
        "Cambiar a esta PR",
        "Check out this PR"
    ),
    entry!("github.select_pr", "Selecciona una PR", "Select a PR"),
    entry!(
        "github.no_open_prs",
        "No hay pull requests abiertas",
        "No open pull requests"
    ),
    entry!(
        "github.no_open_issues",
        "No hay issues abiertas",
        "No open issues"
    ),
    entry!(
        "github.no_pr_filter",
        "Ninguna PR coincide con el filtro",
        "No PR matches the filter"
    ),
    entry!(
        "github.no_issue_filter",
        "Ninguna issue coincide con el filtro",
        "No issue matches the filter"
    ),
    entry!(
        "github.create_pr_hint",
        "Crea una PR cuando tu rama esté publicada.",
        "Create a PR once your branch is published."
    ),
    entry!(
        "github.create_issue_hint",
        "Crea una issue para proponer un cambio o reportar un fallo.",
        "Create an issue to propose a change or report a bug."
    ),
    entry!("github.updated", "Actualizada {when}", "Updated {when}"),
    entry!("github.wants_merge", "quiere fusionar", "wants to merge"),
    entry!("github.into", "en", "into"),
    entry!(
        "github.files_count_one",
        "+{added} −{removed} · {n} archivo",
        "+{added} −{removed} · {n} file"
    ),
    entry!(
        "github.files_count_many",
        "+{added} −{removed} · {n} archivos",
        "+{added} −{removed} · {n} files"
    ),
    entry!("github.open_check", "Abrir el check", "Open the check"),
    entry!(
        "github.prs_aria",
        "Pull requests abiertas",
        "Open pull requests"
    ),
    entry!("github.issues_aria", "Issues abiertas", "Open issues"),
    entry!("github.checks_ok", "Checks correctos", "Checks passed"),
    entry!("github.checks_failed", "Checks fallidos", "Checks failed"),
    entry!("github.checks_running", "Checks en curso", "Checks running"),
    entry!("github.checks_skipped", "Checks omitidos", "Checks skipped"),
    entry!(
        "github.checks_unknown",
        "Checks sin veredicto",
        "Checks without verdict"
    ),
    entry!("github.checks_none", "Sin checks", "No checks"),
    entry!(
        "github.detail_pr",
        "Detalle de la pull request",
        "Pull request details"
    ),
    entry!("github.checks", "Checks", "Checks"),
    entry!("github.commits", "Commits", "Commits"),
    entry!("github.checkout_continue", "Cambiar a la rama", "Check out"),
    entry!("github.draft_badge", "Borrador", "Draft"),
    // ─────────── Archivos cambiados / estados de git ───────────
    entry!("files.added", "Añadido", "Added"),
    entry!("files.modified", "Modificado", "Modified"),
    entry!("files.deleted", "Eliminado", "Deleted"),
    entry!("files.renamed", "Renombrado", "Renamed"),
    entry!("files.copied", "Copiado", "Copied"),
    entry!("files.typechange", "Tipo cambiado", "Type changed"),
    entry!("files.untracked", "Sin rastrear", "Untracked"),
    entry!("files.conflicted", "En conflicto", "Conflicted"),
    entry!(
        "files.no_pending",
        "Sin cambios pendientes",
        "No pending changes"
    ),
    entry!("files.one_staged", "1 preparado", "1 staged"),
    entry!("files.n_staged", "{n} preparados", "{n} staged"),
    entry!("files.one_unstaged", "1 sin preparar", "1 unstaged"),
    entry!("files.n_unstaged", "{n} sin preparar", "{n} unstaged"),
    entry!(
        "files.one_each",
        "1 sin preparar · 1 preparado",
        "1 unstaged · 1 staged"
    ),
    entry!(
        "files.one_n",
        "1 sin preparar · {n} preparados",
        "1 unstaged · {n} staged"
    ),
    entry!(
        "files.n_one",
        "{n} sin preparar · 1 preparado",
        "{n} unstaged · 1 staged"
    ),
    entry!(
        "files.n_m",
        "{n} sin preparar · {m} preparados",
        "{n} unstaged · {m} staged"
    ),
    entry!(
        "changed_files.folder_count",
        "Archivos en la carpeta",
        "Files in folder"
    ),
    entry!(
        "changed_files.unstage_file",
        "Quitar de preparados",
        "Unstage file"
    ),
    entry!("changed_files.stage_file", "Preparar archivo", "Stage file"),
    entry!(
        "changed_files.added_lines",
        "Líneas añadidas",
        "Added lines"
    ),
    entry!(
        "changed_files.removed_lines",
        "Líneas eliminadas",
        "Removed lines"
    ),
    entry!(
        "changed_files.file_status",
        "{status}: {path}",
        "{status}: {path}"
    ),
    entry!(
        "changed_files.discard",
        "Descartar cambios",
        "Discard changes"
    ),
    entry!(
        "changed_files.discard_aria",
        "Descartar cambios: {path}",
        "Discard changes: {path}"
    ),
    entry!(
        "changed_files.commit_files_aria",
        "Archivos del commit",
        "Commit files"
    ),
    entry!(
        "changed_files.commit_empty",
        "Este commit no cambia archivos",
        "This commit changes no files"
    ),
    entry!(
        "changed_files.commit_loading",
        "Cargando archivos del commit",
        "Loading commit files"
    ),
    entry!(
        "changed_files.staged_ok",
        "Archivos preparados",
        "Files staged"
    ),
    entry!(
        "changed_files.stage_failed",
        "No se pudieron preparar",
        "Could not stage"
    ),
    entry!(
        "changed_files.unstaged_ok",
        "Archivos quitados de preparados",
        "Files unstaged"
    ),
    entry!(
        "changed_files.unstage_failed",
        "No se pudieron quitar de preparados",
        "Could not unstage"
    ),
    entry!(
        "changed_files.discard_failed",
        "No se pudieron descartar",
        "Could not discard"
    ),
    entry!(
        "changed_files.detached",
        "HEAD desacoplado",
        "Detached HEAD"
    ),
    entry!(
        "changed_files.conflict_section",
        "En conflicto",
        "Conflicted"
    ),
    entry!("changed_files.unstaged_section", "Sin preparar", "Unstaged"),
    entry!(
        "changed_files.untracked_section",
        "No rastreados",
        "Untracked"
    ),
    entry!("changed_files.staged_section", "Preparados", "Staged"),
    entry!("changed_files.stage_action", "Preparar", "Stage"),
    entry!(
        "changed_files.unstage_action",
        "Quitar de preparados",
        "Unstage"
    ),
    entry!(
        "changed_files.discard_ellipsis",
        "Descartar cambios…",
        "Discard changes…"
    ),
    entry!(
        "changed_files.open_in_changes",
        "Abrir en Cambios",
        "Open in Changes"
    ),
    entry!("changed_files.more", "… y {n} más", "… and {n} more"),
    entry!(
        "changed_files.discard_title",
        "¿Descartar cambios?",
        "Discard changes?"
    ),
    entry!(
        "changed_files.discard_count_one",
        "Descartar {n} archivo",
        "Discard {n} file"
    ),
    entry!(
        "changed_files.discard_count_many",
        "Descartar {n} archivos",
        "Discard {n} files"
    ),
    entry!(
        "changed_files.discard_warning",
        "Los cambios sin commit de estos archivos se perderán y no se pueden recuperar.",
        "Uncommitted changes in these files will be lost and cannot be recovered."
    ),
    entry!(
        "changed_files.section_empty",
        "Sin archivos en este grupo",
        "No files in this group"
    ),
    // ─────────── Diff seleccionable ───────────
    entry!("diff_selection.binary", "Archivo binario", "Binary file"),
    entry!(
        "diff_selection.no_lines",
        "No se puede seleccionar por líneas.",
        "Cannot select by lines."
    ),
    entry!(
        "diff_selection.no_text",
        "Sin cambios de texto",
        "No text changes"
    ),
    entry!(
        "diff_selection.metadata_only",
        "Solo hay cambios de modo o metadatos.",
        "Only mode or metadata changes."
    ),
    entry!(
        "diff_selection.select_hunk_aria",
        "Seleccionar todo el hunk {header}",
        "Select the whole hunk {header}"
    ),
    entry!(
        "diff_selection.select_hunk",
        "Seleccionar todo el hunk",
        "Select the whole hunk"
    ),
    entry!("diff_selection.addition", "adición", "addition"),
    entry!("diff_selection.deletion", "eliminación", "deletion"),
    entry!(
        "diff_selection.select_line",
        "Seleccionar {action} de la línea {number}",
        "Select {action} on line {number}"
    ),
    // ─────────── Fechas y validación de ramas ───────────
    entry!("time.now", "ahora mismo", "just now"),
    entry!("time.last_year", "el año pasado", "last year"),
    entry!("time.next_year", "el próximo año", "next year"),
    entry!("time.last_month", "el mes pasado", "last month"),
    entry!("time.next_month", "el próximo mes", "next month"),
    entry!("time.last_week", "la semana pasada", "last week"),
    entry!("time.next_week", "la próxima semana", "next week"),
    entry!(
        "time.before_yesterday",
        "anteayer",
        "the day before yesterday"
    ),
    entry!("time.yesterday", "ayer", "yesterday"),
    entry!("time.tomorrow", "mañana", "tomorrow"),
    entry!(
        "time.day_after_tomorrow",
        "pasado mañana",
        "the day after tomorrow"
    ),
    entry!("time.year_one", "año", "year"),
    entry!("time.year_many", "años", "years"),
    entry!("time.month_one", "mes", "month"),
    entry!("time.month_many", "meses", "months"),
    entry!("time.week_one", "semana", "week"),
    entry!("time.week_many", "semanas", "weeks"),
    entry!("time.day_one", "día", "day"),
    entry!("time.day_many", "días", "days"),
    entry!("time.hour_one", "hora", "hour"),
    entry!("time.hour_many", "horas", "hours"),
    entry!("time.minute_one", "minuto", "minute"),
    entry!("time.minute_many", "minutos", "minutes"),
    entry!("time.ago", "hace {n} {unit}", "{n} {unit} ago"),
    entry!("time.in", "dentro de {n} {unit}", "in {n} {unit}"),
    entry!("month.jan", "ene", "Jan"),
    entry!("month.feb", "feb", "Feb"),
    entry!("month.mar", "mar", "Mar"),
    entry!("month.apr", "abr", "Apr"),
    entry!("month.may", "may", "May"),
    entry!("month.jun", "jun", "Jun"),
    entry!("month.jul", "jul", "Jul"),
    entry!("month.aug", "ago", "Aug"),
    entry!("month.sep", "sept", "Sep"),
    entry!("month.oct", "oct", "Oct"),
    entry!("month.nov", "nov", "Nov"),
    entry!("month.dec", "dic", "Dec"),
    entry!("format.no_changes", "sin cambios", "no changes"),
    entry!(
        "branch.name_required",
        "Escribe un nombre para la rama",
        "Type a branch name"
    ),
    entry!(
        "branch.cannot_at_dash",
        "La rama no puede ser «@» ni empezar por «-»",
        "The branch cannot be “@” or start with “-”"
    ),
    entry!(
        "branch.slash_dot",
        "La rama no puede empezar/terminar por «/» ni terminar en «.» o «.lock»",
        "The branch cannot start/end with “/” or end with “.” or “.lock”"
    ),
    entry!(
        "branch.double_dot",
        "La rama no puede contener «..», «@{» ni «//»",
        "The branch cannot contain “..”, “@{” or “//”"
    ),
    entry!(
        "branch.invalid_chars",
        "La rama tiene espacios o caracteres no permitidos",
        "The branch has spaces or invalid characters"
    ),
    entry!(
        "branch.dot_segment",
        "Ningún segmento de la rama puede empezar por «.»",
        "No branch segment can start with “.”"
    ),
    // ─────────── Repositorio / historial (restos) ───────────
    entry!(
        "repo.stash_no_changes_hint",
        "Modifica archivos con seguimiento o incluye los nuevos en el diálogo.",
        "Modify tracked files or include new ones in the dialog."
    ),
    entry!(
        "repo.pull_title",
        "Actualizar desde el remoto · {kind}",
        "Pull · {kind}"
    ),
    entry!("repo.last_stash", "último stash", "last stash"),
    entry!(
        "changes.nothing_staged",
        "Nada preparado. Pulsa + en un archivo.",
        "Nothing staged. Press + on a file."
    ),
    entry!(
        "changes.no_unstaged",
        "No hay cambios sin preparar.",
        "No unstaged changes."
    ),
    entry!(
        "changes.profile_applied_repo",
        "Perfil aplicado a este repositorio",
        "Profile applied to this repository"
    ),
    entry!(
        "graph.remove_filter",
        "Quitar filtro {name}",
        "Remove filter {name}"
    ),
    entry!(
        "graph.clear_all_filters",
        "Limpiar todos los filtros",
        "Clear all filters"
    ),
    entry!("graph.clear_filters", "Limpiar filtros", "Clear filters"),
    entry!(
        "graph.checkout_done",
        "Cambiado a este commit",
        "Checkout done"
    ),
    entry!(
        "graph.checkout_moved",
        "HEAD movido al commit",
        "HEAD moved to the commit"
    ),
    entry!(
        "graph.checkout_failed",
        "No se pudo cambiar a este commit",
        "Could not check out"
    ),
    entry!("graph.sha_copied", "SHA copiado", "SHA copied"),
    entry!(
        "graph.checkout_this",
        "Cambiar a este commit",
        "Checkout this commit"
    ),
    entry!(
        "graph.checkout_branch",
        "Cambiar a la rama {branch}",
        "Check out {branch}"
    ),
    entry!("graph.copy_sha", "Copy commit sha", "Copy commit sha"),
    entry!(
        "graph.view_detail",
        "View commit detail",
        "View commit detail"
    ),
    entry!(
        "graph.cherry_pick",
        "Cherry-pick este commit…",
        "Cherry-pick this commit…"
    ),
    entry!(
        "graph.revert",
        "Revertir este commit…",
        "Revert this commit…"
    ),
    entry!(
        "graph.reset",
        "Reset a este commit…",
        "Reset to this commit…"
    ),
    // ─────────── F-02.6 · Arrastrar ramas en el grafo ───────────
    entry!(
        "graph.drop_ff",
        "Avance rápido de {branch} a {to}",
        "Fast-forward {branch} to {to}"
    ),
    entry!(
        "graph.drop_merge",
        "Fusionar {source} en {into}…",
        "Merge {source} into {into}…"
    ),
    entry!(
        "graph.drop_rebase",
        "Rebase de {branch} sobre {onto}…",
        "Rebase {branch} onto {onto}…"
    ),
    entry!(
        "graph.drop_reset",
        "Reset de {branch} a este commit…",
        "Reset {branch} to this commit…"
    ),
    entry!(
        "graph.drop_needs_checkout",
        "Cambia primero a {branch}",
        "Check out {branch} first"
    ),
    entry!(
        "graph.drop_menu_aria",
        "Acciones al soltar la rama",
        "Branch drop actions"
    ),
    entry!(
        "graph.drag_ref_hint",
        "Arrastra la rama sobre otra para fusionarlas, hacer rebase o reset",
        "Drag the branch onto another to merge, rebase or reset"
    ),
    // ─────────── F-02.5 (#173) · Grafo inmersivo ───────────
    entry!("graph.column_refs_title", "Rama / Tag", "Branch / Tag"),
    entry!("repo.sidebar_hide", "Ocultar barra lateral", "Hide sidebar"),
    entry!("repo.sidebar_show", "Mostrar barra lateral", "Show sidebar"),
    entry!(
        "repo.sidebar_resize",
        "Ancho de la barra lateral (arrastra o usa las flechas; doble clic restablece)",
        "Sidebar width (drag or use the arrows; double-click resets)"
    ),
    entry!(
        "graph.panel_resize",
        "Ancho del panel de detalle (arrastra o usa las flechas; doble clic restablece)",
        "Detail panel width (drag or use the arrows; double-click resets)"
    ),
    entry!(
        "assistant.detach",
        "Abrir en una ventana aparte",
        "Open in a separate window"
    ),
    entry!(
        "assistant.detach_failed",
        "No se pudo abrir la ventana del asistente",
        "Could not open the assistant window"
    ),
    entry!(
        "assistant.detached_wizard",
        "Esta acción se completa en la ventana principal de Arka Git",
        "Finish this action in the main Arka Git window"
    ),
    entry!(
        "repo.assistant_resize",
        "Ancho del asistente (arrastra o usa las flechas; doble clic restablece)",
        "Assistant width (drag or use the arrows; double-click resets)"
    ),
    entry!("graph_focus.expand", "Expandir grafo", "Expand graph"),
    entry!("graph_focus.title", "Grafo inmersivo", "Immersive graph"),
    entry!(
        "graph_focus.description",
        "Mapa del historial estilo metro. Flechas para recorrer estaciones, Intro para fijar la tarjeta, Tab para cambiar de línea, rueda o +/− para el zoom, 0 para ajustar, F para pantalla completa y Esc para soltar o cerrar.",
        "Metro-style history map. Arrows move between stations, Enter pins the card, Tab switches line, wheel or +/− zooms, 0 fits, F toggles fullscreen and Esc unpins or closes."
    ),
    entry!("graph_focus.search", "Buscar en el mapa", "Search the map"),
    entry!("graph_focus.filters", "Filtros", "Filters"),
    entry!("graph_focus.view", "Vista", "View"),
    entry!("graph_focus.layout", "Disposición", "Layout"),
    entry!("graph_focus.layout_metro", "Metro", "Metro"),
    entry!(
        "graph_focus.layout_topological",
        "Topológico",
        "Topological"
    ),
    entry!(
        "graph_focus.labels",
        "Densidad de etiquetas",
        "Label density"
    ),
    entry!("graph_focus.labels_full", "Completa", "Full"),
    entry!("graph_focus.labels_compact", "Compacta", "Compact"),
    entry!("graph_focus.labels_hidden", "Ocultas", "Hidden"),
    entry!("graph_focus.avatars", "Avatares", "Avatars"),
    entry!("graph_focus.minimap", "Minimapa", "Minimap"),
    entry!(
        "graph_focus.minimap_aria",
        "Minimapa: arrastra o usa las flechas para mover la vista",
        "Minimap: drag or use the arrows to move the view"
    ),
    entry!("graph_focus.zoom", "Zoom", "Zoom"),
    entry!("graph_focus.zoom_in", "Acercar", "Zoom in"),
    entry!("graph_focus.zoom_out", "Alejar", "Zoom out"),
    entry!("graph_focus.fit", "Ajustar a la vista", "Fit to view"),
    entry!("graph_focus.fullscreen", "Pantalla completa", "Fullscreen"),
    entry!(
        "graph_focus.exit_fullscreen",
        "Salir de pantalla completa",
        "Exit fullscreen"
    ),
    entry!("graph_focus.author", "Autor o email", "Author or email"),
    entry!("graph_focus.focus", "Enfoque", "Focus"),
    entry!("graph_focus.focus_context", "Contexto", "Context"),
    entry!("graph_focus.focus_dimmed", "Atenuado", "Dimmed"),
    entry!("graph_focus.focus_hide", "Ocultar", "Hide"),
    entry!("graph_focus.quick_mine", "Solo mi rama", "Only my branch"),
    entry!("graph_focus.quick_unpushed", "Sin subir", "Unpushed"),
    entry!("graph_focus.quick_remote", "Solo remotos", "Remote only"),
    entry!(
        "graph_focus.quick_worktree",
        "Con worktree",
        "With worktree"
    ),
    entry!("graph_focus.quick_tag", "Con tag", "With tag"),
    entry!("graph_focus.quick_merges", "Fusiones", "Merges"),
    entry!("graph_focus.chip_text", "Texto", "Text"),
    entry!("graph_focus.chip_author", "Autor", "Author"),
    entry!("graph_focus.chip_line", "Línea aislada", "Isolated line"),
    entry!(
        "graph_focus.remove_filter",
        "Quitar filtro {filter}",
        "Remove filter {filter}"
    ),
    entry!(
        "graph_focus.clear_filters",
        "Limpiar filtros",
        "Clear filters"
    ),
    entry!("graph_focus.matches", "{n} coincidencias", "{n} matches"),
    entry!(
        "graph_focus.filters_cleared",
        "Filtros quitados: vista completa",
        "Filters cleared: full view"
    ),
    entry!("graph_focus.canvas_aria", "Mapa de commits", "Commit map"),
    entry!(
        "graph_focus.card_aria",
        "Información del commit",
        "Commit information"
    ),
    entry!(
        "graph_focus.click_to_pin",
        "Clic para fijar la tarjeta",
        "Click to pin the card"
    ),
    entry!("graph_focus.unpin", "Soltar tarjeta", "Unpin card"),
    entry!(
        "graph_focus.pinned",
        "Estación fijada: {commit}",
        "Station pinned: {commit}"
    ),
    entry!("graph_focus.unpinned", "Tarjeta soltada", "Card unpinned"),
    entry!("graph_focus.hash_copied", "Hash copiado", "Hash copied"),
    entry!("graph_focus.interchange", "Transbordo", "Interchange"),
    entry!("graph_focus.parents", "Padres", "Parents"),
    entry!(
        "graph_focus.loading_files",
        "Cargando archivos…",
        "Loading files…"
    ),
    entry!(
        "graph_focus.more_files",
        "y {n} archivos más",
        "and {n} more files"
    ),
    entry!("graph_focus.open_detail", "Abrir detalle", "Open detail"),
    entry!("graph_focus.checkout", "Cambiar aquí", "Checkout here"),
    entry!("graph_focus.follow_route", "Seguir ruta", "Follow route"),
    entry!(
        "graph_focus.isolate_line",
        "Aislar o mostrar esta línea",
        "Isolate or show this line"
    ),
    entry!("graph_focus.legend", "Líneas", "Lines"),
    entry!(
        "graph_focus.load_more",
        "Cargar más commits",
        "Load more commits"
    ),
    entry!(
        "graph_focus.keys",
        "Rueda: zoom · Arrastrar: mover · 0: ajustar · F: pantalla completa · Esc: cerrar",
        "Wheel: zoom · Drag: pan · 0: fit · F: fullscreen · Esc: close"
    ),
    // ─────────── #157 · Columnas del historial ───────────
    entry!("graph.columns", "Columnas", "Columns"),
    entry!(
        "graph.columns_aria",
        "Configurar columnas del historial",
        "Configure history columns"
    ),
    entry!("graph.column_graph", "Grafo", "Graph"),
    entry!("graph.column_message", "Mensaje", "Message"),
    entry!(
        "graph.pan_aria",
        "Desplazar el grafo en horizontal",
        "Scroll the graph horizontally"
    ),
    entry!(
        "graph.pan_hint",
        "Hay más ramas: desliza aquí, usa el trackpad o Shift + rueda",
        "More branches: drag here, use the trackpad or Shift + wheel"
    ),
    entry!("graph.column_author", "Autor", "Author"),
    entry!("graph.column_date", "Fecha", "Date"),
    entry!("graph.column_hash", "Hash", "Hash"),
    entry!("graph.column_show", "Mostrar columna", "Show column"),
    entry!(
        "graph.column_author_avatar_name",
        "Avatar y nombre",
        "Avatar and name"
    ),
    entry!(
        "graph.column_author_avatar_only",
        "Solo avatar",
        "Avatar only"
    ),
    entry!("graph.column_author_hidden", "Oculto", "Hidden"),
    entry!(
        "graph.column_relative_date",
        "Fecha relativa",
        "Relative date"
    ),
    entry!(
        "graph.column_refs",
        "Refs (ramas, tags, worktrees)",
        "Refs (branches, tags, worktrees)"
    ),
    entry!(
        "graph.column_badges",
        "Insignias de estado",
        "Status badges"
    ),
    entry!("graph.scale", "Tamaño del grafo", "Graph size"),
    entry!("graph.scale_down", "Grafo más pequeño", "Smaller graph"),
    entry!("graph.scale_up", "Grafo más grande", "Larger graph"),
    entry!(
        "graph.columns_reset",
        "Restablecer columnas",
        "Reset columns"
    ),
    entry!(
        "graph.column_width_aria",
        "Ancho de la columna {column}",
        "Width of the {column} column"
    ),
    entry!(
        "graph.column_reset_hint",
        "Doble clic para restaurar el ancho",
        "Double-click to restore the width"
    ),
    entry!("graph.graph_hidden", "Grafo oculto", "Graph hidden"),
    // ─────────── Repos de GitHub y remotos ───────────
    entry!("github_repos.private", "Privado", "Private"),
    entry!("github_repos.public", "Público", "Public"),
    entry!(
        "github_repos.aria",
        "Repositorios de GitHub",
        "GitHub repositories"
    ),
    entry!(
        "github_repos.search_aria",
        "Buscar repositorio en GitHub",
        "Search repository on GitHub"
    ),
    entry!(
        "github_repos.search_placeholder",
        "Buscar por nombre, descripción o lenguaje…",
        "Search by name, description or language…"
    ),
    entry!(
        "github_repos.clear_search",
        "Limpiar búsqueda",
        "Clear search"
    ),
    entry!(
        "github_repos.owner_aria",
        "Propietario de los repositorios",
        "Repository owner"
    ),
    entry!("github_repos.me", "Mi usuario", "My user"),
    entry!(
        "github_repos.count_one",
        "{n} repositorio",
        "{n} repository"
    ),
    entry!(
        "github_repos.reload_hint",
        "Volver a cargar la lista",
        "Reload the list"
    ),
    entry!(
        "github_repos.refresh_aria",
        "Recargar repositorios",
        "Refresh repositories"
    ),
    entry!(
        "github_repos.loading",
        "Cargando repositorios de GitHub…",
        "Loading GitHub repositories…"
    ),
    entry!(
        "github_repos.no_match",
        "Ningún repositorio coincide",
        "No repository matches"
    ),
    entry!(
        "github_repos.empty",
        "Aún no hay repositorios en GitHub",
        "No GitHub repositories yet"
    ),
    entry!(
        "github_repos.empty_hint",
        "Crea uno desde «Crear» o cambia de propietario.",
        "Create one from “Create” or change the owner."
    ),
    entry!(
        "github_repos.no_description",
        "Sin descripción",
        "No description"
    ),
    entry!(
        "github_repos.language",
        "Lenguaje principal",
        "Primary language"
    ),
    entry!(
        "github_repos.repo_aria",
        "Repositorio {name}",
        "Repository {name}"
    ),
    entry!("github_repos.clone_aria", "Clonar {name}", "Clone {name}"),
    entry!("github_repos.clone", "Clonar", "Clone"),
    entry!(
        "github_repos.open_github",
        "Abrir en GitHub",
        "Open on GitHub"
    ),
    entry!(
        "remotes.empty",
        "No hay remotos configurados. Añade uno con el botón +.",
        "No remotes configured. Add one with the + button."
    ),
    entry!(
        "remotes.force_push",
        "Forzar publicación con lease…",
        "Force push with lease…"
    ),
    entry!(
        "remotes.force_push_aria",
        "Forzar publicación con lease en el remoto {name}",
        "Force push with lease to remote {name}"
    ),
    entry!("remotes.edit", "Editar remoto", "Edit remote"),
    entry!(
        "remotes.edit_aria",
        "Editar el remoto {name}",
        "Edit remote {name}"
    ),
    entry!("remotes.delete", "Borrar remoto", "Delete remote"),
    entry!(
        "remotes.delete_aria",
        "Borrar el remoto {name}",
        "Delete remote {name}"
    ),
    entry!(
        "remotes.configured_aria",
        "Remotos configurados",
        "Configured remotes"
    ),
    // ─────────── Salud: acciones y mantenimiento ───────────
    entry!(
        "health.prune_remote_title",
        "Podar ramas remotas de {remote}",
        "Prune remote branches of {remote}"
    ),
    entry!(
        "health.prune_remote_hint",
        "Se eliminarán las referencias locales de {remote} que ya no existen en el servidor. Tus ramas locales y tus commits no se tocan.",
        "Local references to {remote} that no longer exist on the server will be removed. Your local branches and commits are untouched."
    ),
    entry!(
        "health.prune_remote_button",
        "Podar referencias",
        "Prune references"
    ),
    entry!(
        "health.prune_worktrees_title",
        "Limpiar worktrees huérfanos",
        "Clean orphan worktrees"
    ),
    entry!(
        "health.prune_worktrees_hint",
        "Se borrarán los registros internos de worktrees cuya carpeta ya no existe. No se elimina ninguna carpeta con contenido.",
        "Internal records of worktrees whose folder no longer exists will be removed. No folder with content is deleted."
    ),
    entry!(
        "health.start_maintenance_title",
        "Programar mantenimiento automático",
        "Schedule automatic maintenance"
    ),
    entry!(
        "health.start_maintenance_hint",
        "Git registrará este repositorio y creará una tarea en el planificador del sistema (cron, launchd o el Programador de tareas). Se ejecutarán tareas como gc, commit-graph y traer los remotos en segundo plano. No modifica tus commits ni tus archivos.",
        "Git will register this repository and create a task in the system scheduler (cron, launchd or Task Scheduler). Tasks such as gc, commit-graph and prefetch run in the background. It does not modify your commits or files."
    ),
    entry!("health.schedule", "Programar", "Schedule"),
    entry!(
        "health.stop_maintenance_title",
        "Detener mantenimiento automático",
        "Stop automatic maintenance"
    ),
    entry!(
        "health.stop_maintenance_hint",
        "Se eliminará la tarea programada y el repositorio dejará de recibir mantenimiento automático. No se borra ningún dato.",
        "The scheduled task will be removed and the repository will stop receiving automatic maintenance. No data is deleted."
    ),
    entry!(
        "health.integrity_problems_one",
        "{n} problema de integridad",
        "{n} integrity problem"
    ),
    entry!(
        "health.integrity_problems_many",
        "{n} problemas de integridad",
        "{n} integrity problems"
    ),
    entry!(
        "health.integrity_ok_hint",
        "No se han encontrado objetos rotos ni referencias inválidas.",
        "No broken objects or invalid references found."
    ),
    entry!("health.broken_objects", "Objetos rotos", "Broken objects"),
    entry!("health.errors", "Errores", "Errors"),
    entry!(
        "health.dangling",
        "Objetos dangling (recuperables)",
        "Dangling objects (recoverable)"
    ),
    entry!("health.warnings", "Avisos", "Warnings"),
    entry!(
        "health.verifying",
        "Verificando objetos…",
        "Verifying objects…"
    ),
    entry!(
        "health.cancel_op_hint",
        "Cancelar la operación de mantenimiento en curso",
        "Cancel the maintenance operation in progress"
    ),
    entry!("health.cancel_op", "Cancelar operación", "Cancel operation"),
    entry!("health.log", "Registro del proceso", "Process log"),
    entry!(
        "health.maintenance_unavailable",
        "Tu versión de git no incluye ",
        "Your git version does not include "
    ),
    entry!(
        "health.maintenance_unavailable_suffix",
        " (necesitas git 2.30 o superior). Actualiza git para programar el mantenimiento.",
        " (git 2.30 or newer required). Update git to schedule maintenance."
    ),
    entry!(
        "health.scheduled",
        "Programado en este sistema",
        "Scheduled on this system"
    ),
    entry!("health.unscheduled", "Sin programar", "Not scheduled"),
    entry!(
        "health.maintenance_hint",
        "El mantenimiento automático ejecuta gc, commit-graph, trae los remotos y hace otras tareas en segundo plano. No modifica commits ni archivos de trabajo.",
        "Automatic maintenance runs gc, commit-graph, prefetch and other tasks in the background. It does not modify commits or working files."
    ),
    entry!(
        "health.maintenance_tasks",
        "Tareas de mantenimiento programadas",
        "Scheduled maintenance tasks"
    ),
    entry!(
        "health.maintenance_run_hint",
        "Ejecutar git maintenance run una vez",
        "Run git maintenance run once"
    ),
    entry!("health.maintenance_run", "Ejecutar ahora", "Run now"),
    entry!(
        "health.maintenance_stop",
        "Detener programación",
        "Stop schedule"
    ),
    // ─────────── Editor de conflictos ───────────
    entry!(
        "conflict.block_aria",
        "Conflicto {n} de las líneas {a} a {b}",
        "Conflict {n} from lines {a} to {b}"
    ),
    entry!("conflict.block_index", "Conflicto {n}", "Conflict {n}"),
    entry!("conflict.lines_range", "líneas {a}–{b}", "lines {a}–{b}"),
    entry!(
        "conflict.resolve_block_ai",
        "Resolver el bloque {n} con IA",
        "Resolve block {n} with AI"
    ),
    entry!(
        "conflict.block_ai_hint",
        "Propuesta de IA para este bloque (no se aplica sola)",
        "AI proposal for this block (not applied by itself)"
    ),
    entry!("conflict.ours", "Nuestro", "Ours"),
    entry!("conflict.accept_ours", "Aceptar nuestro", "Accept ours"),
    entry!("conflict.base_side", "Base", "Base"),
    entry!("conflict.result_side", "Resultado", "Result"),
    entry!("conflict.editable", "editable", "editable"),
    entry!(
        "conflict.result_placeholder",
        "Elige una opción o escribe el resultado…",
        "Choose an option or type the result…"
    ),
    entry!(
        "conflict.result_aria",
        "Resultado del bloque {n}",
        "Result of block {n}"
    ),
    entry!(
        "conflict.both_ours",
        "Ambos (nuestro primero)",
        "Both (ours first)"
    ),
    entry!(
        "conflict.both_theirs",
        "Ambos (suyo primero)",
        "Both (theirs first)"
    ),
    entry!("conflict.reset", "Restablecer", "Reset"),
    entry!("conflict.theirs", "Suyo", "Theirs"),
    entry!("conflict.accept_theirs", "Aceptar suyo", "Accept theirs"),
    entry!(
        "conflict.file_updated",
        "Archivo actualizado",
        "File updated"
    ),
    entry!(
        "conflict.file_updated_hint",
        "Revisa el resultado y marca el archivo como resuelto.",
        "Review the result and mark the file as resolved."
    ),
    entry!(
        "conflict.save_failed",
        "No se pudo guardar la resolución",
        "Could not save the resolution"
    ),
    entry!(
        "conflict.resolved",
        "Conflicto resuelto",
        "Conflict resolved"
    ),
    entry!(
        "conflict.resolved_hint",
        "El archivo se ha añadido al índice con git add.",
        "The file was added to the index with git add."
    ),
    entry!(
        "conflict.mark_failed",
        "No se pudo marcar como resuelto",
        "Could not mark as resolved"
    ),
    entry!(
        "conflict.ai_failed",
        "La IA no pudo proponer una resolución",
        "The AI could not propose a resolution"
    ),
    entry!(
        "conflict.ai_diff_hint",
        "Diferencia frente al resultado actual · puedes editar la propuesta antes de aceptarla",
        "Difference from the current result · you can edit the proposal before accepting it"
    ),
    entry!(
        "conflict.ai_diff_aria",
        "Diff de la propuesta",
        "Proposal diff"
    ),
    entry!(
        "conflict.ai_edit_aria",
        "Editar la propuesta de la IA",
        "Edit the AI proposal"
    ),
    entry!(
        "conflict.ai_unapplied",
        "La propuesta no se aplica hasta que pulses Aceptar.",
        "The proposal is not applied until you press Accept."
    ),
    entry!(
        "conflict.accept_block",
        "Aceptar propuesta en el bloque",
        "Accept proposal in block"
    ),
    entry!(
        "conflict.accept_file",
        "Aceptar y guardar el archivo",
        "Accept and save the file"
    ),
    entry!(
        "conflict.select_file",
        "Selecciona un archivo en conflicto.",
        "Select a conflicted file."
    ),
    entry!(
        "conflict.no_blocks",
        "No hay bloques de conflicto en este archivo. Puedes marcarlo como resuelto si no quedan marcadores.",
        "There are no conflict blocks in this file. You can mark it resolved if no markers remain."
    ),
    // ─────────── Historial / blame de archivo ───────────
    entry!(
        "file_history.open_commit_aria",
        "Abrir el commit {hash}: {summary}",
        "Open commit {hash}: {summary}"
    ),
    entry!("file_history.copy_hash", "Copiar hash", "Copy hash"),
    entry!(
        "file_history.copy_hash_aria",
        "Copiar el hash {hash}",
        "Copy hash {hash}"
    ),
    entry!(
        "file_history.binary_hint",
        "git no puede atribuir líneas de un archivo binario.",
        "git cannot attribute lines of a binary file."
    ),
    entry!(
        "file_history.commit_of",
        "Commit {short} de {author}, {n} líneas",
        "Commit {short} by {author}, {n} lines"
    ),
    entry!(
        "file_history.copy_line",
        "Copiar la línea {n}",
        "Copy line {n}"
    ),
    entry!("file_history.line_copied", "Línea copiada", "Line copied"),
    entry!("file_history.no_commit", "Sin commit", "No commit"),
    entry!(
        "file_history.open_in_history",
        "Abrir el commit en el historial",
        "Open the commit in history"
    ),
    entry!("file_history.view_commit", "Ver commit", "View commit"),
    // ─────────── Actividad ───────────
    entry!(
        "activity.loading",
        "Calculando actividad…",
        "Computing activity…"
    ),
    entry!(
        "activity.busiest",
        "día más activo ({date})",
        "busiest day ({date})"
    ),
    entry!("activity.busiest_plain", "día más activo", "busiest day"),
    entry!(
        "activity.top_authors",
        "Autores más activos",
        "Most active authors"
    ),
    entry!(
        "activity.total",
        "{n} commits en el último año",
        "{n} commits in the last year"
    ),
    entry!("activity.filter", "Filtrar por autor", "Filter by author"),
    entry!("activity.all_authors", "Todos los autores", "All authors"),
    entry!("activity.commits", "commits", "commits"),
    entry!(
        "activity.current_streak",
        "días de racha actual",
        "current streak days"
    ),
    entry!(
        "activity.longest_streak",
        "racha más larga",
        "longest streak"
    ),
    entry!(
        "activity.hint",
        "Haz clic en un día para ver sus commits en el historial",
        "Click a day to see its commits in history"
    ),
    // ─────────── Auditoría, terminal y visores ───────────
    entry!("audit.no_output", "Sin salida", "No output"),
    entry!("audit.count_one", "{n} comando", "{n} command"),
    entry!("audit.count_many", "{n} comandos", "{n} commands"),
    entry!("audit.count_filtered", "{n} de {all}", "{n} of {all}"),
    entry!(
        "terminal.none_suffix",
        " en una sub-pestaña de worktree o el botón + para empezar.",
        " in a worktree sub-tab or the + button to start."
    ),
    entry!(
        "commit_graph.aria",
        "Historial de commits",
        "Commit history"
    ),
    entry!(
        "commit_graph.synced",
        "Local y remoto sincronizados",
        "Local and remote in sync"
    ),
    entry!(
        "commit_graph.remote_only_ref",
        "Solo en el remoto",
        "Remote only"
    ),
    entry!("commit_graph.local_only_ref", "Solo local", "Local only"),
    entry!(
        "commit_graph.worktree",
        "Worktree {path}",
        "Worktree {path}"
    ),
    entry!(
        "commit_graph.unpushed_hint",
        "Commit local que aún no está en el remoto",
        "Local commit not yet on the remote"
    ),
    entry!("commit_graph.unpushed", "↑ sin subir", "↑ unpushed"),
    entry!(
        "commit_graph.remote_only_hint",
        "Commit del remoto que aún no tienes en local",
        "Remote commit not yet local"
    ),
    entry!("commit_graph.remote_only", "↓ en remoto", "↓ on remote"),
    entry!("diff_view.loading", "Cargando diff…", "Loading diff…"),
    entry!("file_stage.back", "Historial", "History"),
    entry!("file_stage.mode", "Presentación del diff", "Diff layout"),
    entry!("file_stage.unified", "Unificado", "Unified"),
    entry!("file_stage.split", "Dividido", "Split"),
    entry!("file_stage.previous", "Archivo anterior", "Previous file"),
    entry!("file_stage.next", "Archivo siguiente", "Next file"),
    entry!(
        "commit_review.open",
        "Revisar a pantalla completa",
        "Review in full screen"
    ),
    entry!("commit_review.title", "Revisar commit", "Review commit"),
    entry!(
        "commit_review.title_pending",
        "Revisar cambios",
        "Review changes"
    ),
    entry!("commit_review.tabs", "Qué revisar", "What to review"),
    entry!("commit_review.tab_commit", "Commit {hash}", "Commit {hash}"),
    entry!(
        "commit_review.tab_pending",
        "Cambios pendientes",
        "Pending changes"
    ),
    entry!(
        "commit_review.mark_viewed",
        "Marcar como visto",
        "Mark as viewed"
    ),
    entry!("commit_review.viewed", "Visto", "Viewed"),
    entry!(
        "commit_review.progress",
        "{n} / {total} vistos",
        "{n} / {total} viewed"
    ),
    entry!("commit_review.side", "Archivos del commit", "Commit files"),
    entry!(
        "diff_view.select_file",
        "Selecciona un archivo para ver sus cambios",
        "Select a file to see its changes"
    ),
    entry!(
        "diff_view.no_text",
        "Sin cambios de texto (binario o modo)",
        "No text changes (binary or mode)"
    ),
    entry!("diff_view.differences", "Diferencias", "Differences"),
    entry!(
        "diff_view.show_all",
        "Mostrar todo ({n} líneas más)",
        "Show all ({n} more lines)"
    ),
    entry!(
        "history_filters.none",
        "Sin filtros activos",
        "No active filters"
    ),
    entry!("history_filters.one", "1 filtro activo", "1 active filter"),
    entry!(
        "history_filters.many",
        "{n} filtros activos",
        "{n} active filters"
    ),
    entry!("heatmap.mon", "lun", "Mon"),
    entry!("heatmap.wed", "mié", "Wed"),
    entry!("heatmap.fri", "vie", "Fri"),
    entry!(
        "heatmap.map_aria",
        "Mapa de actividad de commits",
        "Commit activity map"
    ),
    entry!("heatmap.less", "Menos", "Less"),
    entry!("heatmap.more", "Más", "More"),
    entry!(
        "heatmap.mini_aria",
        "Actividad de las últimas 12 semanas",
        "Activity over the last 12 weeks"
    ),
    entry!("heatmap.commits", "{n} commits", "{n} commits"),
    entry!("heatmap.on_date", " el {date}", " on {date}"),
    // ─────────── Stashes y tags (diálogos) ───────────
    entry!(
        "stashes.confirm_pop",
        "Aplicar y borrar stash",
        "Apply and drop stash"
    ),
    entry!("stashes.confirm_drop", "Borrar stash", "Drop stash"),
    entry!("stashes.verb_pop", "Aplicar y borrar", "Apply and drop"),
    entry!("stashes.verb_drop", "Borrar stash", "Drop stash"),
    entry!(
        "stashes.conflicts_before_one",
        "{n} archivo en conflicto. Resuélvelo antes de continuar.",
        "{n} conflicted file. Resolve it before continuing."
    ),
    entry!(
        "stashes.conflicts_before_many",
        "{n} archivos en conflicto. Resuélvelos antes de continuar.",
        "{n} conflicted files. Resolve them before continuing."
    ),
    entry!(
        "stashes.applied_dropped",
        "Stash aplicado y borrado",
        "Stash applied and dropped"
    ),
    entry!("stashes.dropped", "Stash borrado", "Stash dropped"),
    entry!(
        "stashes.gone",
        "El stash ya no está en la pila; no se ha hecho nada",
        "The stash is no longer in the stack; nothing was done"
    ),
    entry!(
        "stashes.pop_hint",
        "Se aplican los cambios y el stash se elimina de la pila.",
        "Changes are applied and the stash is removed from the stack."
    ),
    entry!(
        "stashes.drop_hint",
        "Se elimina el stash de la pila sin aplicar sus cambios. No se puede deshacer.",
        "The stash is removed from the stack without applying its changes. This cannot be undone."
    ),
    entry!(
        "stashes.only_copy",
        "Los cambios guardados solo existen en este stash.",
        "The saved changes exist only in this stash."
    ),
    entry!(
        "stashes.drop_final",
        "Última confirmación: el stash se borrará definitivamente.",
        "Final confirmation: the stash will be dropped permanently."
    ),
    entry!(
        "stashes.pop_safe",
        "Si hay conflictos, el stash se conservará en la pila para que no pierdas nada.",
        "If there are conflicts, the stash stays on the stack so nothing is lost."
    ),
    entry!(
        "stashes.review_summary",
        "Revisa el resumen antes de continuar.",
        "Review the summary before continuing."
    ),
    entry!(
        "stashes.diff_title",
        "Stash@{{{index}}} · {message}",
        "Stash@{{{index}}} · {message}"
    ),
    entry!("stashes.no_branch", "sin rama", "no branch"),
    entry!(
        "stashes.conflicts_review_one",
        "{n} archivo en conflicto. Revísalo en Cambios.",
        "{n} conflicted file. Review it in Changes."
    ),
    entry!(
        "stashes.conflicts_review_many",
        "{n} archivos en conflicto. Revísalos en Cambios.",
        "{n} conflicted files. Review them in Changes."
    ),
    entry!(
        "stashes.diff_aria",
        "Ver diff del stash {label}",
        "View diff of stash {label}"
    ),
    entry!(
        "stashes.apply_aria",
        "Aplicar el stash {label}",
        "Apply stash {label}"
    ),
    entry!(
        "stashes.pop_aria",
        "Aplicar y borrar el stash {label}",
        "Apply and drop stash {label}"
    ),
    entry!(
        "stashes.drop_aria",
        "Borrar el stash {label}",
        "Drop stash {label}"
    ),
    entry!("tags.created", "Tag {name} creado", "Tag {name} created"),
    entry!("tags.on", "Sobre {target}", "On {target}"),
    entry!(
        "tags.create_failed",
        "No se pudo crear el tag",
        "Could not create the tag"
    ),
    entry!("tags.new", "Nuevo tag", "New tag"),
    entry!("tags.create", "Crear tag", "Create tag"),
    entry!(
        "tags.name_help",
        "Ejemplos: v1.0.0, release/2026-12",
        "Examples: v1.0.0, release/2026-12"
    ),
    entry!("tags.target", "Destino", "Target"),
    entry!(
        "tags.target_help",
        "HEAD, una rama local o un commit",
        "HEAD, a local branch or a commit"
    ),
    entry!(
        "tags.message_optional",
        "Mensaje (opcional)",
        "Message (optional)"
    ),
    entry!(
        "tags.message_help",
        "Si escribes un mensaje, el tag será anotado",
        "If you write a message, the tag is annotated"
    ),
    entry!("tags.message_placeholder", "Versión 1.0.0", "Version 1.0.0"),
    entry!("tags.deleted", "Tag {name} borrado", "Tag {name} deleted"),
    entry!(
        "tags.deleted_remote",
        "También se eliminó del remoto",
        "Also deleted from the remote"
    ),
    entry!(
        "tags.delete_failed",
        "No se pudo borrar el tag",
        "Could not delete the tag"
    ),
    entry!("tags.delete_title", "Borrar tag", "Delete tag"),
    entry!("tags.delete_warning", "El tag ", "The tag "),
    entry!(
        "tags.delete_warning_suffix",
        " se borrará de este repositorio local.",
        " will be deleted from this local repository."
    ),
    entry!(
        "tags.delete_remote",
        "Borrar también en el remoto",
        "Also delete on the remote"
    ),
    entry!(
        "tags.no_remote_delete",
        "No hay remoto configurado: solo se puede borrar el tag local.",
        "No remote configured: only the local tag can be deleted."
    ),
    entry!("tags.publish_title", "Publicar tags", "Publish tags"),
    entry!(
        "tags.check_remote",
        "Consultar tags publicados",
        "Check published tags"
    ),
    entry!(
        "tags.unchecked",
        "Publicación sin consultar",
        "Publication status unchecked"
    ),
    entry!("tags.published", "Tags publicados", "Tags published"),
    entry!(
        "tags.published_count_one",
        "{n} tag enviado al remoto",
        "{n} tag pushed to the remote"
    ),
    entry!(
        "tags.published_count_many",
        "{n} tags enviados al remoto",
        "{n} tags pushed to the remote"
    ),
    entry!(
        "tags.publish_errors",
        "Tags publicados con errores",
        "Tag push with errors"
    ),
    entry!(
        "tags.publish_failed_count",
        "Tags con fallo: {failed} de {total}",
        "Failed tags: {failed} of {total}"
    ),
    entry!(
        "tags.publish_failed",
        "No se pudieron publicar los tags",
        "Could not publish the tags"
    ),
    entry!("tags.publish_send_one", "Se enviará ", "Will push "),
    entry!("tags.publish_send_many", "Se enviarán ", "Will push "),
    entry!(
        "tags.publish_send_suffix_one",
        " tag al remoto con ",
        " tag to the remote with "
    ),
    entry!(
        "tags.publish_send_suffix_many",
        " tags al remoto con ",
        " tags to the remote with "
    ),
    entry!("tags.publish", "Publicar", "Publish"),
    entry!(
        "tags.publish_all",
        "Publicar todos los tags",
        "Publish all tags"
    ),
    entry!(
        "tags.no_remote",
        "No hay remoto configurado",
        "No remote configured"
    ),
    entry!(
        "tags.nothing_to_publish",
        "No hay tags que publicar",
        "No tags to publish"
    ),
    entry!(
        "tags.publish_all_remote",
        "Publicar los {n} tags en el remoto",
        "Publish the {n} tags to the remote"
    ),
    entry!(
        "tags.create_hint",
        "Crear un tag sobre HEAD, una rama o un commit",
        "Create a tag on HEAD, a branch or a commit"
    ),
    entry!("tags.loading", "Cargando tags…", "Loading tags…"),
    entry!(
        "tags.empty",
        "No hay tags. Crea uno con el botón +.",
        "No tags. Create one with the + button."
    ),
    entry!(
        "tags.show_only",
        "Doble clic para ver solo este tag en el historial",
        "Double-click to show only this tag in history"
    ),
    entry!("tags.annotated", "anotado", "annotated"),
    entry!(
        "tags.annotated_hint",
        "Tag anotado con mensaje",
        "Annotated tag with message"
    ),
    entry!(
        "tags.published_remote",
        "Publicado en el remoto",
        "Published to the remote"
    ),
    entry!("tags.local_only", "Solo local", "Local only"),
    entry!(
        "tags.publish_remote",
        "Publicar en el remoto",
        "Publish to the remote"
    ),
    // ─────────── Worktrees: wizard y borrado ───────────
    entry!("worktrees.new_branch_exists", "Rama nueva", "New branch"),
    entry!(
        "worktrees.existing_branch",
        "Rama existente",
        "Existing branch"
    ),
    entry!(
        "worktrees.branch_new_name",
        "Nombre de la rama nueva",
        "New branch name"
    ),
    entry!(
        "worktrees.branch_name_help",
        "Ejemplos: feature/login, fix/123-bug",
        "Examples: feature/login, fix/123-bug"
    ),
    entry!("worktrees.from", "Desde", "From"),
    entry!(
        "worktrees.from_help",
        "La rama nueva parte de este punto",
        "The new branch starts from this point"
    ),
    entry!(
        "worktrees.existing_help",
        "Se extrae en una carpeta nueva; no se mueve la actual",
        "Extracted into a new folder; the current one is not moved"
    ),
    entry!(
        "worktrees.choose_branch",
        "Elige una rama…",
        "Choose a branch…"
    ),
    entry!(
        "worktrees.branch_in_use",
        "Esta rama ya está abierta en ",
        "This branch is already open in "
    ),
    entry!(
        "worktrees.go_to",
        "Ir a ese worktree",
        "Go to that worktree"
    ),
    entry!(
        "worktrees.base_folder_help",
        "La carpeta del worktree será <base>/<repo>.worktrees/<rama>",
        "The worktree folder will be <base>/<repo>.worktrees/<branch>"
    ),
    entry!(
        "worktrees.choose_folder",
        "Elegir carpeta…",
        "Choose folder…"
    ),
    entry!(
        "worktrees.remember_base",
        "Usar esta carpeta solo para este repositorio",
        "Use this folder only for this repository"
    ),
    entry!(
        "worktrees.volumes_free",
        "Unidades disponibles y espacio libre",
        "Available drives and free space"
    ),
    entry!(
        "worktrees.use_volume",
        "Usar {name} como carpeta base",
        "Use {name} as base folder"
    ),
    entry!("worktrees.free", "libres", "free"),
    entry!(
        "worktrees.searching_volumes",
        "Buscando unidades…",
        "Searching drives…"
    ),
    entry!(
        "worktrees.no_volumes",
        "No se han detectado unidades; escribe la carpeta base a mano.",
        "No drives detected; type the base folder manually."
    ),
    entry!("worktrees.low_space_prefix", "Quedan ", "There are "),
    entry!("worktrees.low_space_mid", " libres en ", " free on "),
    entry!(
        "worktrees.low_space_suffix",
        " (menos de 5 GB). Puedes crear el worktree igualmente, pero elige otra unidad si vas a compilar.",
        " (less than 5 GB). You can still create the worktree, but choose another drive if you plan to build."
    ),
    entry!(
        "worktrees.path_label",
        "Carpeta del worktree",
        "Worktree folder"
    ),
    entry!(
        "worktrees.path_help",
        "Debe no existir o estar vacía",
        "It must not exist or be empty"
    ),
    entry!(
        "worktrees.path_placeholder",
        "/ruta/al/worktree",
        "/path/to/worktree"
    ),
    entry!(
        "worktrees.use_suggested",
        "Usar carpeta sugerida",
        "Use suggested folder"
    ),
    entry!("worktrees.suggested", "Sugerida: ", "Suggested: "),
    entry!("worktrees.summary_new", "Rama nueva ", "New branch "),
    entry!(
        "worktrees.summary_existing",
        "Rama existente ",
        "Existing branch "
    ),
    entry!("worktrees.summary_from", " desde {from}", " from {from}"),
    entry!("worktrees.summary_folder", "Carpeta: ", "Folder: "),
    entry!("worktrees.summary_base", "Carpeta base: ", "Base folder: "),
    entry!(
        "worktrees.summary_remembered",
        " (recordada solo para este repositorio)",
        " (remembered only for this repository)"
    ),
    entry!(
        "worktrees.summary_new_tab",
        "Se abrirá una sub-pestaña para este worktree.",
        "A sub-tab will open for this worktree."
    ),
    entry!(
        "worktrees.create_button",
        "Crear worktree",
        "Create worktree"
    ),
    entry!("worktrees.step_branch", "Rama", "Branch"),
    entry!("worktrees.step_folder", "Carpeta", "Folder"),
    entry!("worktrees.step_summary", "Resumen", "Summary"),
    entry!("worktrees.current_suffix", " (actual)", " (current)"),
    entry!(
        "worktrees.created",
        "Worktree {name} creado",
        "Worktree {name} created"
    ),
    entry!(
        "worktrees.create_failed",
        "No se pudo crear el worktree",
        "Could not create the worktree"
    ),
    entry!(
        "worktrees.remember_failed",
        "No se pudo recordar la carpeta base del repositorio",
        "Could not remember the repository base folder"
    ),
    entry!(
        "worktrees.color_failed",
        "No se pudo cambiar el color del worktree",
        "Could not change the worktree color"
    ),
    entry!(
        "worktrees.colors_failed",
        "No se pudo guardar el color de los worktrees",
        "Could not save the worktree colors"
    ),
    entry!(
        "worktrees.dirty_count_one",
        "{n} cambio sin commit",
        "{n} uncommitted change"
    ),
    entry!(
        "worktrees.dirty_count_many",
        "{n} cambios sin commit",
        "{n} uncommitted changes"
    ),
    entry!(
        "worktrees.open_terminal",
        "Abrir terminal en {branch}",
        "Open terminal in {branch}"
    ),
    entry!(
        "worktrees.search_placeholder",
        "Buscar por rama o carpeta…",
        "Search by branch or folder…"
    ),
    entry!(
        "worktrees.search_label",
        "Buscar worktrees",
        "Search worktrees"
    ),
    entry!("worktrees.none", "Sin worktrees", "No worktrees"),
    entry!("worktrees.main", "principal", "main"),
    entry!("worktrees.new_short", "Nuevo worktree", "New worktree"),
    entry!(
        "worktrees.offline",
        "unidad desconectada",
        "drive disconnected"
    ),
    entry!(
        "worktrees.clean_orphans",
        "Limpiar huérfanos",
        "Clean orphans"
    ),
    entry!(
        "worktrees.deleted",
        "Worktree eliminado",
        "Worktree deleted"
    ),
    entry!(
        "worktrees.delete_failed",
        "No se pudo eliminar el worktree",
        "Could not delete the worktree"
    ),
    entry!(
        "worktrees.delete_terminal_prefix",
        "Este worktree tiene ",
        "This worktree has "
    ),
    entry!(
        "worktrees.delete_terminal_suffix_one",
        " terminal abierta. Se cerrará antes de eliminarlo.",
        " open terminal. It will be closed before deleting it."
    ),
    entry!(
        "worktrees.delete_terminal_suffix_many",
        " terminales abiertas. Se cerrarán antes de eliminarlo.",
        " open terminals. They will be closed before deleting it."
    ),
    entry!(
        "worktrees.delete_dirty_prefix",
        "Se perderán ",
        "You will lose "
    ),
    entry!(
        "worktrees.delete_dirty_suffix",
        " cambios sin commit si fuerzas el borrado.",
        " uncommitted changes if you force deletion."
    ),
    entry!("worktrees.delete_more", "y {n} más…", "and {n} more…"),
    entry!(
        "worktrees.delete_force",
        "Forzar el borrado (se perderán esos cambios)",
        "Force deletion (those changes will be lost)"
    ),
    entry!(
        "worktrees.delete_status_unknown",
        "No se pudo leer el estado de este worktree (git status falló): puede tener cambios sin commit. Solo se puede eliminar forzando el borrado.",
        "Could not read this worktree's status (git status failed): it may have uncommitted changes. It can only be deleted by forcing it."
    ),
    entry!(
        "worktrees.delete_force_hint",
        "Marca «forzar» para poder eliminar un worktree con cambios o cuyo estado no se pudo leer.",
        "Check “force” to delete a worktree with changes or whose status could not be read."
    ),
    entry!(
        "worktrees.delete_branch",
        "Borrar también la rama {branch} (está fusionada)",
        "Also delete branch {branch} (it is merged)"
    ),
    entry!(
        "worktrees.delete_terminals_prefix_one",
        "Se cerrará ",
        "Will close "
    ),
    entry!(
        "worktrees.delete_terminals_prefix_many",
        "Se cerrarán ",
        "Will close "
    ),
    entry!(
        "worktrees.delete_terminals_suffix_one",
        " terminal de este worktree antes de eliminarlo.",
        " terminal of this worktree before deleting it."
    ),
    entry!(
        "worktrees.delete_terminals_suffix_many",
        " terminales de este worktree antes de eliminarlo.",
        " terminals of this worktree before deleting it."
    ),
    entry!(
        "worktrees.delete_force_warning",
        "El borrado forzado descarta los cambios sin commit de este worktree.",
        "Forced deletion discards this worktree's uncommitted changes."
    ),
    entry!(
        "worktrees.delete_confirm",
        "Escribe \"{name}\" para confirmar",
        "Type \"{name}\" to confirm"
    ),
    entry!(
        "worktrees.lock_failed",
        "No se pudo cambiar el bloqueo",
        "Could not change the lock"
    ),
    entry!(
        "worktrees.locked",
        "Este worktree está bloqueado",
        "This worktree is locked"
    ),
    entry!(
        "worktrees.locked_suffix",
        ". Un worktree bloqueado no se elimina por accidente.",
        ". A locked worktree is not deleted by accident."
    ),
    entry!(
        "worktrees.lock_reason",
        "Motivo (opcional)",
        "Reason (optional)"
    ),
    entry!(
        "worktrees.lock_reason_help",
        "Se guarda junto al bloqueo para recordar por qué está protegido",
        "Saved with the lock to remember why it is protected"
    ),
    entry!(
        "worktrees.lock_reason_placeholder",
        "p. ej. en pruebas manuales",
        "e.g. manual testing"
    ),
    entry!(
        "worktrees.unlocked",
        "Worktree desbloqueado",
        "Worktree unlocked"
    ),
    entry!("worktrees.blocked", "Worktree bloqueado", "Worktree locked"),
    entry!(
        "worktrees.unlock_title",
        "Desbloquear worktree",
        "Unlock worktree"
    ),
    entry!("worktrees.lock_title", "Bloquear worktree", "Lock worktree"),
    entry!("worktrees.unlock", "Desbloquear", "Unlock"),
    entry!("worktrees.block", "Bloquear", "Lock"),
    entry!(
        "worktrees.pruned",
        "Worktrees huérfanos limpiados",
        "Orphan worktrees cleaned"
    ),
    entry!(
        "worktrees.prune_failed",
        "No se pudieron limpiar los worktrees",
        "Could not clean the worktrees"
    ),
    entry!(
        "worktrees.prune_searching",
        "Buscando worktrees huérfanos…",
        "Searching for orphan worktrees…"
    ),
    entry!(
        "worktrees.prune_none",
        "No hay worktrees huérfanos que limpiar.",
        "There are no orphan worktrees to clean."
    ),
    entry!(
        "worktrees.prune_reference",
        "Se eliminará la referencia de estos worktrees cuya carpeta ya no existe:",
        "The reference to these worktrees whose folder no longer exists will be removed:"
    ),
    // ─────────── GitHub: notificaciones y checkout ───────────
    entry!(
        "github.status_check_failed",
        "No se pudo comprobar el estado local",
        "Could not check local status"
    ),
    entry!(
        "github.checkout_stash_message",
        "Antes de cambiar a la PR #{number}",
        "Before checking out PR #{number}"
    ),
    entry!(
        "github.checkout_save_failed",
        "No se pudieron guardar los cambios",
        "Could not save the changes"
    ),
    entry!(
        "github.checkout_done_title",
        "Cambiado a la PR #{number}",
        "Checkout of PR #{number}"
    ),
    entry!(
        "github.checkout_stashed",
        "Tus cambios están en el stash",
        "Your changes are in the stash"
    ),
    entry!(
        "github.branch_updated",
        "Rama actualizada",
        "Branch updated"
    ),
    entry!(
        "github.checkout_pr_failed",
        "No se pudo cambiar a la PR",
        "Could not check out the PR"
    ),
    entry!(
        "github.mark_read_failed",
        "No se pudo marcar la notificación como leída",
        "Could not mark the notification as read"
    ),
    entry!(
        "github.mark_all_read_done",
        "Notificaciones marcadas como leídas",
        "Notifications marked as read"
    ),
    entry!(
        "github.mark_all_read_hint",
        "GitHub actualizará el estado de tus hilos",
        "GitHub will update your threads' state"
    ),
    entry!(
        "github.mark_all_read_failed",
        "No se pudieron marcar las notificaciones",
        "Could not mark the notifications"
    ),
    entry!(
        "github.notifications_center",
        "Centro de notificaciones de GitHub",
        "GitHub notification center"
    ),
    entry!(
        "github.notifications_permission",
        "Las notificaciones necesitan el permiso ",
        "Notifications need the "
    ),
    entry!(
        "github.notifications_permission_suffix",
        " en tu sesión de gh. No se guarda ningún token en Arka.",
        " permission in your gh session. No token is stored in Arka."
    ),
    entry!(
        "github.paste_retry",
        "Pégalo en tu terminal y vuelve a intentarlo",
        "Paste it in your terminal and try again"
    ),
    entry!(
        "github.no_notification_filter",
        "Ninguna notificación coincide con el filtro",
        "No notification matches the filter"
    ),
    entry!(
        "github.no_notifications",
        "No hay notificaciones",
        "No notifications"
    ),
    entry!(
        "github.notifications_empty",
        "Cuando te mencionen, te asignen una issue o pidan tu revisión, aparecerá aquí.",
        "When you are mentioned, assigned an issue or asked for review, it appears here."
    ),
    entry!(
        "github.open_notification_aria",
        "Abrir «{title}» en GitHub",
        "Open “{title}” on GitHub"
    ),
    entry!(
        "github.mark_read_aria",
        "Marcar «{title}» como leída",
        "Mark “{title}” as read"
    ),
    entry!("github.updated_prefix", "Actualizada ", "Updated "),
    entry!("github.mark_read", "Marcar como leída", "Mark as read"),
    entry!(
        "github.checkout_title",
        "Cambiar a la PR #{number}",
        "Checkout of PR #{number}"
    ),
    entry!(
        "github.checkout_stash",
        "Guardar en stash y continuar",
        "Stash and continue"
    ),
    entry!("github.checkout_dirty_prefix", "Tienes ", "You have "),
    entry!(
        "github.checkout_dirty_suffix",
        " cambios sin commit. Para no perderlos, se guardarán en el stash antes de cambiar de rama.",
        " uncommitted changes. To avoid losing them, they will be stashed before checkout."
    ),
    entry!(
        "github.checkout_clean",
        "No hay cambios locales sin commit. Se cambiará a la rama de la PR.",
        "There are no uncommitted local changes. Arka will switch to the PR branch."
    ),
    entry!("github.review_approved", "Aprobada", "Approved"),
    entry!(
        "github.review_changes",
        "Cambios pedidos",
        "Changes requested"
    ),
    entry!(
        "github.review_pending",
        "Revisión pendiente",
        "Review pending"
    ),
    entry!("github.review_done", "Revisada", "Reviewed"),
    entry!("github.mergeable", "Se puede fusionar", "Mergeable"),
    entry!("github.conflicting", "Con conflictos", "Conflicting"),
    entry!(
        "github.merge_unknown",
        "Estado desconocido",
        "Unknown status"
    ),
    entry!("github.mergeable_fallback", "Fusionable", "Mergeable"),
    entry!("github.open_github", "Abrir en GitHub", "Open on GitHub"),
    entry!(
        "github.create_branch_issue",
        "Crear una rama desde esta issue",
        "Create a branch from this issue"
    ),
    entry!(
        "github.detail_issue",
        "Detalle de la issue",
        "Issue details"
    ),
    entry!(
        "github.select_issue",
        "Selecciona una issue",
        "Select an issue"
    ),
    entry!("github.opened_issue", "abrió la issue", "opened the issue"),
    entry!("github.create_branch", "Crear rama", "Create branch"),
    // ─────────── Asistente: diálogos y mensajes ───────────
    entry!(
        "assistant.staged_attachment",
        "Cambios preparados",
        "Staged changes"
    ),
    entry!(
        "assistant.unstaged_attachment",
        "Cambios sin preparar",
        "Unstaged changes"
    ),
    entry!(
        "assistant.commit_attachment",
        "Commit {ref}",
        "Commit {ref}"
    ),
    entry!("assistant.branch_attachment", "Rama {ref}", "Branch {ref}"),
    entry!("assistant.file_attachment", "Archivo {ref}", "File {ref}"),
    entry!(
        "assistant.memory_attachment",
        "Memoria del repositorio",
        "Repository memory"
    ),
    entry!("assistant.conflicts_attachment", "Conflictos", "Conflicts"),
    entry!("assistant.current_pr_attachment", "PR actual", "Current PR"),
    entry!("assistant.code", "código", "code"),
    entry!("assistant.copy", "Copiar", "Copy"),
    entry!("assistant.copied", "Copiado", "Copied"),
    entry!(
        "assistant.use_commit_message",
        "Usar como mensaje",
        "Use as message"
    ),
    entry!(
        "assistant.commit_message_hint",
        "Rellenar el formulario de commit con este mensaje",
        "Fill the commit form with this message"
    ),
    entry!(
        "assistant.pr_message_hint",
        "Rellenar el asistente de PR con este título y cuerpo",
        "Fill the PR wizard with this title and body"
    ),
    entry!(
        "assistant.command_review_hint",
        "Revisar y ejecutar con un asistente paso a paso; nunca se ejecuta sin confirmar",
        "Review and run with a wizard; nothing runs without confirmation"
    ),
    entry!(
        "assistant.run_wizard_button",
        "Ejecutar paso a paso",
        "Run with wizard"
    ),
    entry!(
        "assistant.open_wizard",
        "Abrir asistente paso a paso",
        "Open wizard"
    ),
    entry!("assistant.review", "Revisar", "Review"),
    entry!(
        "assistant.no_safe_command",
        "Este comando no tiene un asistente seguro equivalente. Cópialo y ejecútalo tú en la terminal.",
        "This command has no safe wizard equivalent. Copy it and run it yourself in the terminal."
    ),
    entry!(
        "assistant.confirm_before_run",
        "Nada se ejecuta hasta que pulses «Ejecutar». Después podrás revisar el resultado.",
        "Nothing runs until you press “Run”. Afterwards you can review the result."
    ),
    entry!("assistant.run", "Ejecutar", "Run"),
    entry!(
        "assistant.command_done",
        "Comando completado",
        "Command completed"
    ),
    entry!(
        "assistant.never_auto",
        "El asistente nunca ejecuta comandos por su cuenta: revisa el comando y confirma.",
        "The assistant never runs commands on its own: review the command and confirm."
    ),
    entry!(
        "assistant.no_commands",
        "El bloque no contiene comandos git reconocibles.",
        "The block contains no recognizable git commands."
    ),
    entry!(
        "assistant.prompt_saved",
        "Prompt «{name}» guardado",
        "Prompt “{name}” saved"
    ),
    entry!(
        "assistant.prompt_delete_failed",
        "No se pudo borrar el prompt",
        "Could not delete the prompt"
    ),
    entry!(
        "assistant.prompt_prepare_failed",
        "No se pudo preparar el prompt",
        "Could not prepare the prompt"
    ),
    entry!(
        "assistant.prompts_loading",
        "Cargando prompts…",
        "Loading prompts…"
    ),
    entry!(
        "assistant.prompts_empty",
        "No hay prompts guardados",
        "No saved prompts"
    ),
    entry!(
        "assistant.prompts_empty_hint",
        "Crea uno con variables {{diff}}, {{branch}} o {{commits}}.",
        "Create one with {{diff}}, {{branch}} or {{commits}} variables."
    ),
    entry!("assistant.prompt_builtin", "de serie", "built-in"),
    entry!(
        "assistant.prompt_library",
        "Biblioteca de prompts",
        "Prompt library"
    ),
    entry!("assistant.prompt_variables", "Variables: ", "Variables: "),
    entry!(
        "assistant.prompt_variables_diff",
        " el diff actual, ",
        " the current diff, "
    ),
    entry!(
        "assistant.prompt_variables_branch",
        " la rama y ",
        " the branch and "
    ),
    entry!(
        "assistant.prompt_variables_commits",
        " los commits recientes.",
        " recent commits."
    ),
    entry!("assistant.prompt_new", "Nuevo prompt", "New prompt"),
    entry!("assistant.prompt_name", "Nombre", "Name"),
    entry!(
        "assistant.prompt_name_aria",
        "Nombre del prompt",
        "Prompt name"
    ),
    entry!(
        "assistant.prompt_name_placeholder",
        "Revisa el diff",
        "Review the diff"
    ),
    entry!("assistant.prompt_label", "Prompt", "Prompt"),
    entry!(
        "assistant.prompt_text_aria",
        "Texto del prompt",
        "Prompt text"
    ),
    entry!(
        "assistant.prompt_placeholder",
        "Revisa {{diff}} y señala riesgos…",
        "Review {{diff}} and flag risks…"
    ),
    entry!("assistant.prompt_use", "Usar", "Use"),
    entry!("assistant.prompt_edit_aria", "Editar {name}", "Edit {name}"),
    entry!(
        "assistant.prompt_delete_aria",
        "Borrar {name}",
        "Delete {name}"
    ),
    entry!("assistant.delete_no", "No", "No"),
    entry!(
        "assistant.save_failed",
        "No se pudo guardar la conversación",
        "Could not save the conversation"
    ),
    entry!(
        "assistant.response_cancelled",
        "Respuesta cancelada",
        "Response cancelled"
    ),
    entry!(
        "assistant.conversation_missing",
        "Conversación no encontrada",
        "Conversation not found"
    ),
    entry!(
        "assistant.conversation_load_failed",
        "No se pudo cargar la conversación",
        "Could not load the conversation"
    ),
    entry!(
        "assistant.conversation_delete_failed",
        "No se pudo borrar la conversación",
        "Could not delete the conversation"
    ),
    entry!(
        "assistant.commit_prepared",
        "Mensaje de commit preparado",
        "Commit message prepared"
    ),
    entry!(
        "assistant.commit_prepared_hint",
        "Revísalo y pulsa Commit cuando quieras",
        "Review it and press Commit when ready"
    ),
    entry!(
        "assistant.pr_prepared",
        "Borrador de PR preparado",
        "PR draft prepared"
    ),
    entry!(
        "assistant.pr_prepared_hint",
        "Completa el asistente paso a paso y crea la PR",
        "Complete the wizard and create the PR"
    ),
    entry!(
        "assistant.remove_context",
        "Quitar contexto",
        "Remove context"
    ),
    entry!(
        "assistant.remove_context_hint",
        "Quitar este contexto",
        "Remove this context"
    ),
    entry!(
        "assistant.context_usage_hint",
        "Estimación: {used} de {limit} tokens de la ventana del modelo ({percent} %). Incluye la conversación, el borrador, los adjuntos y la memoria del repositorio (≈ 4 caracteres por token).",
        "Estimate: {used} of {limit} tokens of the model window ({percent}%). Includes the conversation, draft, attachments and repository memory (≈ 4 characters per token)."
    ),
    entry!(
        "assistant.context_usage_aria",
        "Contexto usado: {percent} %, {used} de {limit} tokens",
        "Context used: {percent}%, {used} of {limit} tokens"
    ),
    entry!(
        "assistant.no_conversations",
        "Aún no hay conversaciones guardadas en este repositorio.",
        "No conversations saved in this repository yet."
    ),
    entry!(
        "assistant.delete_conversation_aria",
        "Borrar conversación {name}",
        "Delete conversation {name}"
    ),
    entry!(
        "assistant.delete_conversation_hint",
        "Borrar esta conversación",
        "Delete this conversation"
    ),
    entry!(
        "assistant.delete_conversation_confirm_title",
        "¿Borrar la conversación?",
        "Delete the conversation?"
    ),
    entry!(
        "assistant.delete_conversation_confirm_warning",
        "Se borra «{name}» del historial con todos sus mensajes. No se puede deshacer.",
        "“{name}” is deleted from the history with all its messages. This cannot be undone."
    ),
    entry!("assistant.you", "Tú", "You"),
    entry!("assistant.arka", "Arka", "Arka"),
    // ─────────── GitHub: estado y wizards ───────────
    entry!("github.recheck", "Comprobar de nuevo", "Check again"),
    entry!(
        "github.checking",
        "Comprobando GitHub CLI…",
        "Checking GitHub CLI…"
    ),
    entry!(
        "github.detecting",
        "Detectando instalación y sesión.",
        "Detecting installation and session."
    ),
    entry!(
        "github.missing_title",
        "GitHub CLI no está instalado",
        "GitHub CLI is not installed"
    ),
    entry!(
        "github.missing_hint",
        "Instala gh para ver PRs y issues sin salir de Arka.",
        "Install gh to see PRs and issues without leaving Arka."
    ),
    entry!("github.install", "Instalar gh", "Install gh"),
    entry!(
        "github.no_session_title",
        "Sin sesión de GitHub",
        "No GitHub session"
    ),
    entry!(
        "github.no_session_hint",
        "Inicia sesión con GitHub CLI para continuar.",
        "Sign in with GitHub CLI to continue."
    ),
    entry!("github.command_copied", "Comando copiado", "Command copied"),
    entry!(
        "github.paste_terminal",
        "Pégalo en tu terminal",
        "Paste it in your terminal"
    ),
    entry!("github.copy_command", "Copiar comando", "Copy command"),
    entry!("github.ready", "GitHub CLI listo", "GitHub CLI ready"),
    entry!(
        "github.version_title",
        "Versión de GitHub CLI",
        "GitHub CLI version"
    ),
    entry!("github.installed", "instalado", "installed"),
    entry!(
        "github.refresh_title",
        "Volver a comprobar el estado",
        "Recheck status"
    ),
    entry!("github.user_fallback", "usuario", "user"),
    entry!(
        "github.pr_base_required",
        "Elige la rama base",
        "Choose the base branch"
    ),
    entry!(
        "github.pr_head_required",
        "Elige la rama que quieres proponer",
        "Choose the branch you want to propose"
    ),
    entry!(
        "github.pr_branches_differ",
        "La rama base y la propuesta deben ser distintas",
        "Base and proposed branches must differ"
    ),
    entry!(
        "github.pr_head_unpublished",
        "La rama {name} aún no está publicada. Publícala primero.",
        "Branch {name} is not published yet. Push it first."
    ),
    entry!(
        "github.pr_title_required",
        "Escribe un título para la PR",
        "Write a PR title"
    ),
    entry!(
        "github.pr_unpublished_suffix",
        " (sin publicar)",
        " (unpublished)"
    ),
    entry!("github.pr_unpublished_prefix", "La rama ", "The branch "),
    entry!(
        "github.pr_unpublished_hint",
        " todavía no está publicada. Publícala con «Publicar» en la barra superior y vuelve a intentarlo.",
        " is not published yet. Push it (or “Publish”) from the top bar and try again."
    ),
    entry!("github.pr_base_label", "Rama base", "Base branch"),
    entry!(
        "github.pr_base_help",
        "La rama de destino: normalmente main o develop",
        "The target branch: usually main or develop"
    ),
    entry!("github.pr_head_label", "Rama propuesta", "Proposed branch"),
    entry!(
        "github.pr_head_help",
        "Debe estar publicada en el remoto para poder abrir la PR",
        "It must be published to the remote to open the PR"
    ),
    entry!("github.pr_title_label", "Título", "Title"),
    entry!("github.pr_title_aria", "Título de la PR", "PR title"),
    entry!(
        "github.pr_title_hint",
        "Resumen corto del cambio",
        "Short summary of the change"
    ),
    entry!("github.pr_desc_label", "Descripción", "Description"),
    entry!(
        "github.pr_desc_help",
        "Markdown: contexto, cambios y cómo probarlo",
        "Markdown: context, changes and how to test"
    ),
    entry!(
        "github.pr_desc_aria",
        "Descripción de la PR",
        "PR description"
    ),
    entry!(
        "github.pr_body_placeholder",
        "¿Qué cambia y por qué?",
        "What changes and why?"
    ),
    entry!(
        "github.pr_ai_label",
        "Propuesta de PR con IA",
        "AI PR proposal"
    ),
    entry!("github.pr_ai_title", "Propuesta con IA", "AI proposal"),
    entry!(
        "github.pr_ai_hint",
        "La IA propone título y descripción a partir de los commits de la rama. Revísalos y edítalos antes de crear la PR.",
        "The AI proposes a title and description from the branch commits. Review and edit them before creating the PR."
    ),
    entry!(
        "github.pr_ai_stop_aria",
        "Detener la generación de la PR",
        "Stop PR generation"
    ),
    entry!(
        "github.pr_ai_generate_aria",
        "Generar título y descripción con IA",
        "Generate title and description with AI"
    ),
    entry!(
        "github.pr_ai_generate_hint",
        "Usa los commits de la rama; no crea la PR",
        "Uses the branch commits; does not create the PR"
    ),
    entry!(
        "github.pr_ai_unpublished",
        "Publica la rama antes de generar la PR: la IA necesita que sus commits estén en el remoto.",
        "Publish the branch before generating the PR: the AI needs its commits on the remote."
    ),
    entry!(
        "github.pr_draft",
        "Crear como borrador (draft)",
        "Create as draft"
    ),
    entry!("github.pr_reviewers_label", "Revisores", "Reviewers"),
    entry!(
        "github.pr_reviewers_help",
        "Usuarios de GitHub separados por comas",
        "GitHub users separated by commas"
    ),
    entry!("github.pr_labels_label", "Etiquetas", "Labels"),
    entry!(
        "github.pr_labels_help",
        "Etiquetas existentes en el repositorio, separadas por comas",
        "Existing repository labels, separated by commas"
    ),
    entry!("github.pr_summary_branches", "Ramas", "Branches"),
    entry!("github.pr_summary_title", "Título", "Title"),
    entry!("github.pr_summary_type", "Tipo", "Type"),
    entry!("github.pr_summary_reviewers", "Revisores", "Reviewers"),
    entry!("github.pr_summary_labels", "Etiquetas", "Labels"),
    entry!("github.pr_summary_desc", "Descripción", "Description"),
    entry!(
        "github.pr_ready_review",
        "Lista para revisar",
        "Ready for review"
    ),
    entry!(
        "github.pr_exists_note",
        "Si ya existe una PR para estas ramas, GitHub rechazará la operación y te lo indicaremos.",
        "If a PR already exists for these branches, GitHub rejects the operation and we will tell you."
    ),
    entry!("github.pr_create_button", "Crear PR", "Create PR"),
    entry!(
        "github.pr_new_title",
        "Nueva pull request",
        "New pull request"
    ),
    entry!("github.pr_step_branches", "Ramas", "Branches"),
    entry!(
        "github.pr_step_title_body",
        "Título y descripción",
        "Title and description"
    ),
    entry!("github.pr_step_options", "Opciones", "Options"),
    entry!("github.pr_step_summary", "Resumen", "Summary"),
    entry!(
        "github.pr_created",
        "PR #{number} creada",
        "PR #{number} created"
    ),
    entry!(
        "github.pr_created_hint",
        "La pull request ya está disponible en GitHub",
        "The pull request is now available on GitHub"
    ),
    entry!(
        "github.pr_create_failed",
        "No se pudo crear la PR",
        "Could not create the PR"
    ),
    entry!(
        "github.issue_title_required",
        "Escribe un título para la issue",
        "Write an issue title"
    ),
    entry!(
        "github.issue_created",
        "Issue #{number} creada",
        "Issue #{number} created"
    ),
    entry!(
        "github.issue_create_failed",
        "No se pudo crear la issue",
        "Could not create the issue"
    ),
    entry!("github.issue_title_label", "Título", "Title"),
    entry!(
        "github.issue_title_aria",
        "Título de la issue",
        "Issue title"
    ),
    entry!(
        "github.issue_title_hint",
        "Resumen corto del problema o la propuesta",
        "Short summary of the problem or proposal"
    ),
    entry!("github.issue_desc_label", "Descripción", "Description"),
    entry!(
        "github.issue_desc_help",
        "Markdown: contexto, pasos y resultado esperado",
        "Markdown: context, steps and expected result"
    ),
    entry!(
        "github.issue_desc_aria",
        "Descripción de la issue",
        "Issue description"
    ),
    entry!(
        "github.issue_body_placeholder",
        "¿Qué ocurre? ¿Qué esperabas que ocurriera?",
        "What happens? What did you expect?"
    ),
    entry!("github.issue_labels_label", "Etiquetas", "Labels"),
    entry!(
        "github.issue_labels_help",
        "Separadas por comas; deben existir en el repositorio",
        "Comma separated; they must exist in the repository"
    ),
    entry!(
        "github.issue_labels_aria",
        "Etiquetas de la issue",
        "Issue labels"
    ),
    entry!("github.issue_assignees_label", "Asignados", "Assignees"),
    entry!(
        "github.issue_assignees_help",
        "Usuarios de GitHub separados por comas",
        "GitHub users separated by commas"
    ),
    entry!(
        "github.issue_assignees_aria",
        "Asignados de la issue",
        "Issue assignees"
    ),
    entry!(
        "github.issue_assignee_note",
        "GitHub asignará la issue a tu cuenta si no indicas a nadie.",
        "GitHub assigns the issue to your account if you do not specify anyone."
    ),
    entry!("github.issue_no_labels", "Sin etiquetas", "No labels"),
    entry!("github.issue_no_assignees", "Sin asignar", "Unassigned"),
    entry!(
        "github.issue_created_note",
        "La issue se crea abierta en el repositorio y la lista se actualizará al terminar.",
        "The issue is created open in the repository and the list updates when done."
    ),
    entry!("github.issue_new_title", "Nueva issue", "New issue"),
    entry!(
        "github.issue_step_title_body",
        "Título y cuerpo",
        "Title and body"
    ),
    entry!(
        "github.issue_step_labels",
        "Etiquetas y asignados",
        "Labels and assignees"
    ),
    entry!("github.issue_step_summary", "Resumen", "Summary"),
    entry!("github.issue_create_button", "Crear issue", "Create issue"),
    entry!(
        "github.issue_branch_differ",
        "La rama nueva y la base deben ser distintas",
        "The new branch and the base must differ"
    ),
    entry!(
        "github.issue_branch_exists",
        "Ya existe una rama local con ese nombre",
        "A local branch with that name already exists"
    ),
    entry!(
        "github.issue_branch_base_required",
        "Elige la rama base",
        "Choose the base branch"
    ),
    entry!(
        "github.issue_branch_checking",
        "Comprobando el estado del repositorio…",
        "Checking repository status…"
    ),
    entry!(
        "github.issue_branch_dirty",
        "Tienes cambios sin commit. Haz commit o stash antes de crear la rama.",
        "You have uncommitted changes. Commit or stash before creating the branch."
    ),
    entry!(
        "github.issue_branch_created",
        "Rama {name} creada",
        "Branch {name} created"
    ),
    entry!(
        "github.issue_branch_created_hint",
        "Rama creada desde la issue #{number} y activa. Si tu gh admite issue develop, la rama queda ligada en GitHub.",
        "Checked out from issue #{number}. If your gh supports issue develop, the branch is linked on GitHub."
    ),
    entry!(
        "github.issue_branch_failed",
        "No se pudo crear la rama",
        "Could not create the branch"
    ),
    entry!(
        "github.issue_branch_name",
        "Nombre de la rama",
        "Branch name"
    ),
    entry!(
        "github.issue_branch_name_help",
        "Se propone desde el título de la issue; puedes editarlo",
        "Proposed from the issue title; you can edit it"
    ),
    entry!("github.issue_branch_prefix", "Prefijo", "Prefix"),
    entry!("github.issue_branch_base", "Rama base", "Base branch"),
    entry!(
        "github.issue_branch_base_help",
        "La rama desde la que parte la nueva rama; normalmente develop o main",
        "The branch the new branch starts from; usually develop or main"
    ),
    entry!(
        "github.issue_branch_base_aria",
        "Rama base de la nueva rama",
        "Base branch of the new branch"
    ),
    entry!(
        "github.issue_branch_clean_check",
        "Comprobando que el árbol de trabajo esté limpio…",
        "Checking that the working tree is clean…"
    ),
    entry!("github.issue_branch_dirty_prefix", "Tienes ", "You have "),
    entry!(
        "github.issue_branch_dirty_suffix",
        " cambios sin commit. La rama no se creará hasta que hagas commit o stash.",
        " uncommitted changes. The branch will not be created until you commit or stash."
    ),
    entry!(
        "github.issue_branch_clean",
        "Árbol limpio: se puede crear la rama y cambiar a ella.",
        "Clean tree: the branch can be created and checked out."
    ),
    entry!("github.issue_branch_summary_issue", "Issue", "Issue"),
    entry!(
        "github.issue_branch_summary_new",
        "Rama nueva",
        "New branch"
    ),
    entry!("github.issue_branch_summary_base", "Base", "Base"),
    entry!(
        "github.issue_branch_summary_worktree",
        "Árbol de trabajo",
        "Working tree"
    ),
    entry!(
        "github.issue_branch_checking_short",
        "Comprobando…",
        "Checking…"
    ),
    entry!(
        "github.issue_branch_dirty_count_one",
        "{n} cambio sin commit",
        "{n} uncommitted change"
    ),
    entry!(
        "github.issue_branch_dirty_count_many",
        "{n} cambios sin commit",
        "{n} uncommitted changes"
    ),
    entry!("github.issue_branch_clean_short", "Limpio", "Clean"),
    entry!(
        "github.issue_branch_note",
        "Se crea la rama local y se cambia a ella. Si tu gh no admite «issue develop», Arka usará git switch -c y la rama igualmente quedará lista.",
        "The local branch is created and checked out. If your gh does not support “issue develop”, Arka uses git switch -c and the branch is still ready."
    ),
    entry!(
        "github.issue_branch_title",
        "Rama desde la issue #{number}",
        "Branch from issue #{number}"
    ),
    entry!("github.issue_branch_step_name", "Nombre", "Name"),
    entry!("github.issue_branch_step_base", "Base", "Base"),
    entry!("github.issue_branch_step_summary", "Resumen", "Summary"),
    entry!(
        "github.issue_branch_create_checkout",
        "Crear rama y cambiar a ella",
        "Create branch and check out"
    ),
    // ─────────── Asistente ───────────
    entry!("assistant.title", "Asistente de IA", "AI assistant"),
    entry!("assistant.panel_title", "Asistente", "Assistant"),
    entry!(
        "assistant.answered_by",
        "Respuesta generada por {model}",
        "Answer generated by {model}"
    ),
    entry!("assistant.history", "Historial", "History"),
    entry!(
        "assistant.history_aria",
        "Historial de conversaciones",
        "Conversation history"
    ),
    entry!("assistant.vs", "vs", "vs"),
    entry!(
        "assistant.saved",
        "Conversaciones guardadas",
        "Saved conversations"
    ),
    entry!("assistant.new", "Nueva", "New"),
    entry!(
        "assistant.ask",
        "Pregunta lo que quieras sobre este repositorio",
        "Ask anything about this repository"
    ),
    entry!(
        "assistant.ask_hint",
        "Elige un modo, adjunta contexto con el clip o empieza con una sugerencia.",
        "Pick a mode, attach context with the paperclip or start from a suggestion."
    ),
    entry!("assistant.configure_ai", "Configurar IA", "Configure AI"),
    entry!("assistant.context", "Contexto", "Context"),
    entry!(
        "assistant.attach_context",
        "Adjuntar contexto",
        "Attach context"
    ),
    entry!(
        "assistant.attach_context_hint",
        "Adjuntar contexto del repositorio",
        "Attach repository context"
    ),
    entry!("assistant.agent", "Investigar", "Investigate"),
    entry!("assistant.plan", "Plan", "Plan"),
    entry!(
        "assistant.agent_hint",
        "Investiga el repositorio en varios pasos (solo lectura)",
        "Investigate the repository in several read-only steps"
    ),
    entry!(
        "assistant.plan_hint",
        "Genera un plan citado tras revisar el repositorio",
        "Generate a cited plan after reviewing the repository"
    ),
    // #225: resumen de la investigación
    entry!("assistant.trace_title", "Investigación", "Investigation"),
    entry!("assistant.trace_steps_one", "{n} paso", "{n} step"),
    entry!("assistant.trace_steps_many", "{n} pasos", "{n} steps"),
    entry!(
        "assistant.trace_files_one",
        "{n} archivo leído",
        "{n} file read"
    ),
    entry!(
        "assistant.trace_files_many",
        "{n} archivos leídos",
        "{n} files read"
    ),
    entry!(
        "assistant.trace_empty_one",
        "{n} sin resultados",
        "{n} with no results"
    ),
    entry!(
        "assistant.trace_empty_many",
        "{n} sin resultados",
        "{n} with no results"
    ),
    entry!("assistant.trace_errors_one", "{n} error", "{n} error"),
    entry!("assistant.trace_errors_many", "{n} errores", "{n} errors"),
    entry!("assistant.step_search", "Búsqueda", "Search"),
    entry!("assistant.step_repo_map", "Repo map", "Repo map"),
    entry!("assistant.step_read_file", "Lectura", "Read"),
    entry!("assistant.step_context", "Contexto", "Context"),
    entry!("assistant.step_git", "Git", "Git"),
    entry!("assistant.step_history", "Historia", "History"),
    entry!("assistant.step_other", "Herramienta", "Tool"),
    entry!("assistant.step_ok", "OK", "OK"),
    entry!("assistant.step_empty", "Sin resultados", "No results"),
    entry!("assistant.step_error", "Error", "Error"),
    entry!(
        "assistant.open_file_aria",
        "Abrir {path} en Cambios",
        "Open {path} in Changes"
    ),
    entry!(
        "assistant.open_file_hint",
        "Abrir en la vista Cambios (diff, historial y blame)",
        "Open in the Changes view (diff, history and blame)"
    ),
    // #227: rediseño del panel
    entry!(
        "assistant.context_usage_label",
        "Contexto: {percent} % · {tokens} tokens",
        "Context: {percent}% · {tokens} tokens"
    ),
    entry!(
        "assistant.mode_label",
        "Modo del asistente",
        "Assistant mode"
    ),
    entry!("assistant.context_hint", "Contexto", "Context"),
    entry!(
        "assistant.placeholder_investigate",
        "¿Qué quieres que investigue en el repositorio?",
        "What should I investigate in the repository?"
    ),
    entry!(
        "assistant.placeholder_plan",
        "Describe la tarea y prepararé un plan citado…",
        "Describe the task and I'll prepare a cited plan…"
    ),
    entry!(
        "assistant.keys_hint",
        "Enter envía · Shift+Enter nueva línea",
        "Enter to send · Shift+Enter for a new line"
    ),
    entry!("assistant.send_investigate", "Investigar", "Investigate"),
    entry!("assistant.send_plan", "Crear plan", "Create plan"),
    entry!(
        "assistant.new_conversation",
        "Nueva conversación",
        "New conversation"
    ),
    entry!("assistant.copy_answer", "Copiar respuesta", "Copy answer"),
    entry!("assistant.suggestions", "Sugerencias", "Suggestions"),
    entry!(
        "assistant.suggest_overview",
        "¿Cómo está organizado este repositorio?",
        "How is this repository organized?"
    ),
    entry!(
        "assistant.suggest_changes",
        "Resume mis cambios sin commit",
        "Summarize my uncommitted changes"
    ),
    entry!(
        "assistant.late_reply",
        "El asistente ha respondido",
        "The assistant has replied"
    ),
    entry!(
        "assistant.suggest_release",
        "¿Qué cambió desde la última release?",
        "What changed since the last release?"
    ),
    entry!(
        "assistant.suggest_plan",
        "Propón un plan para mejorar los tests",
        "Propose a plan to improve the tests"
    ),
    // #224: indicador vivo
    entry!("assistant.live_thinking", "Pensando", "Thinking"),
    entry!(
        "assistant.live_analyzing",
        "Analizando lo encontrado",
        "Analyzing the findings"
    ),
    entry!(
        "assistant.live_answering",
        "Redactando la respuesta",
        "Writing the answer"
    ),
    entry!("assistant.live_waiting", "Pensando", "Thinking"),
    entry!("assistant.live_writing", "Escribiendo", "Writing"),
    entry!("assistant.live_search", "Buscando", "Searching for"),
    entry!(
        "assistant.live_repo_map",
        "Consultando el repo map",
        "Checking the repo map"
    ),
    entry!("assistant.live_read_file", "Leyendo", "Reading"),
    entry!(
        "assistant.live_context",
        "Reuniendo contexto sobre",
        "Gathering context on"
    ),
    entry!("assistant.live_git", "Consultando git", "Checking git"),
    entry!(
        "assistant.live_history",
        "Revisando la historia de",
        "Reviewing the history of"
    ),
    entry!(
        "assistant.live_other",
        "Usando una herramienta",
        "Using a tool"
    ),
    entry!(
        "assistant.live_elapsed",
        "Tiempo transcurrido",
        "Elapsed time"
    ),
    entry!(
        "assistant.live_steps_one",
        "{n} paso hecho",
        "{n} step done"
    ),
    entry!(
        "assistant.live_steps_many",
        "{n} pasos hechos",
        "{n} steps done"
    ),
    entry!(
        "assistant.live_stop_hint",
        "Detener la respuesta en curso",
        "Stop the current answer"
    ),
    entry!(
        "assistant.agent_cancelled",
        "Investigación detenida",
        "Investigation stopped"
    ),
    entry!(
        "assistant.agent_empty_task",
        "Escribe una tarea antes de investigar",
        "Write a task before investigating"
    ),
    entry!("assistant.plan_download", "Descargar .md", "Download .md"),
    entry!("assistant.agent_saved", "Plan guardado", "Plan saved"),
    entry!(
        "assistant.agent_save_failed",
        "No se pudo guardar el plan",
        "Could not save the plan"
    ),
    entry!("assistant.send", "Enviar", "Send"),
    entry!(
        "assistant.message_label",
        "Mensaje para el asistente",
        "Message for the assistant"
    ),
    entry!(
        "assistant.message_placeholder",
        "Escribe tu petición…",
        "Write your request…"
    ),
    entry!("assistant.staged", "Cambios preparados", "Staged changes"),
    entry!("assistant.conflicts", "Conflictos", "Conflicts"),
    entry!("assistant.current_pr", "PR actual", "Current PR"),
    entry!("assistant.commit_label", "Commit", "Commit"),
    entry!("assistant.branch_label", "Rama", "Branch"),
    entry!("assistant.file_label", "Archivo", "File"),
    entry!(
        "assistant.commit_to_attach",
        "Commit a adjuntar",
        "Commit to attach"
    ),
    entry!(
        "assistant.commit_placeholder",
        "HEAD o hash",
        "HEAD or hash"
    ),
    entry!(
        "assistant.file_to_attach",
        "Archivo a adjuntar",
        "File to attach"
    ),
    entry!("assistant.branch_base", "Rama base", "Base branch"),
    entry!(
        "assistant.branch_compare",
        "Rama a comparar",
        "Branch to compare"
    ),
    entry!(
        "assistant.pr_number",
        "Número de pull request",
        "Pull request number"
    ),
    entry!(
        "assistant.pr_number_placeholder",
        "Número (vacío = PR actual)",
        "Number (empty = current PR)"
    ),
    entry!("assistant.close", "Cerrar asistente", "Close assistant"),
    entry!(
        "assistant.close_hint",
        "Cerrar (Ctrl/Cmd+I)",
        "Close (Ctrl/Cmd+I)"
    ),
    // ─────────── Salud ───────────
    entry!("health.title", "Salud del repositorio", "Repository health"),
    entry!(
        "health.subtitle",
        "Revisa el estado y mantenimiento del repositorio.",
        "Review the repository status and maintenance."
    ),
    entry!(
        "health.refresh",
        "Volver a analizar la salud del repositorio",
        "Re-analyze the repository health"
    ),
    entry!(
        "health.load_failed",
        "No se pudo leer la salud del repositorio",
        "Could not read the repository health"
    ),
    entry!("health.object_store", "Almacén de objetos", "Object store"),
    entry!("health.loose_objects", "Objetos sueltos", "Loose objects"),
    entry!(
        "health.packed_objects",
        "Objetos empaquetados",
        "Packed objects"
    ),
    entry!(
        "health.optimize",
        "Optimizar repositorio",
        "Optimize repository"
    ),
    entry!(
        "health.optimize_hint_aria",
        "Abrir el asistente paso a paso de optimización (git gc)",
        "Open the optimization wizard (git gc)"
    ),
    entry!("health.remotes", "Ramas remotas", "Remote branches"),
    entry!(
        "health.remotes_stale",
        "Ramas remotas obsoletas",
        "Stale remote branches"
    ),
    entry!("health.prune", "Podar", "Prune"),
    entry!(
        "health.prune_hint",
        "Podar las ramas remotas obsoletas de {remote}",
        "Prune stale remote branches of {remote}"
    ),
    entry!(
        "health.fetch_prune",
        "Traer y limpiar remotos",
        "Update remotes (fetch --prune)"
    ),
    entry!(
        "health.fetch_prune_hint",
        "Trae todos los remotos y limpia las ramas remotas que ya no existen",
        "Run git fetch --all --prune"
    ),
    entry!("health.worktrees", "Worktrees", "Worktrees"),
    entry!(
        "health.worktrees_orphans",
        "Worktrees huérfanos",
        "Orphan worktrees"
    ),
    entry!(
        "health.worktrees_none",
        "No hay worktrees huérfanos. Todos los registros apuntan a una carpeta válida.",
        "No orphan worktrees. Every record points to a valid folder."
    ),
    entry!(
        "health.maintenance",
        "Mantenimiento programado",
        "Scheduled maintenance"
    ),
    entry!(
        "health.integrity",
        "Integridad del repositorio",
        "Repository integrity"
    ),
    entry!(
        "health.integrity_title",
        "Integridad (git fsck)",
        "Integrity (git fsck)"
    ),
    entry!(
        "health.integrity_check",
        "Verificar integridad",
        "Verify integrity"
    ),
    entry!("health.clear_lock", "Limpiar bloqueo", "Clear lock"),
    entry!(
        "health.clear_lock_title",
        "Limpiar el bloqueo de git",
        "Clear the git lock"
    ),
    entry!(
        "health.clear_lock_hint",
        "Borra el index.lock que deja una operación de git interrumpida. Solo se borra si no hay ningún git en marcha en este repositorio.",
        "Deletes the index.lock left behind by an interrupted git operation. It is only deleted if no git process is running in this repository."
    ),
    entry!(
        "health.clear_lock_done",
        "No queda ningún bloqueo de git",
        "No git lock left"
    ),
    entry!(
        "health.clear_lock_failed",
        "No se pudo limpiar el bloqueo",
        "Could not clear the lock"
    ),
    entry!(
        "health.integrity_check_hint",
        "Verificar la integridad del repositorio con git fsck",
        "Verify repository integrity with git fsck"
    ),
    entry!(
        "health.recommendations",
        "Recomendaciones",
        "Recommendations"
    ),
    entry!("health.no_remotes", "sin remotos", "no remotes"),
    entry!("health.stale_branches_one", "{n} obsoleta", "{n} stale"),
    entry!("health.stale_branches_many", "{n} obsoletas", "{n} stale"),
    entry!(
        "health.maintenance_query_failed",
        "No se pudo consultar el mantenimiento",
        "Could not query maintenance"
    ),
    entry!(
        "health.integrity_hint",
        "Comprueba que todos los objetos y referencias del repositorio se pueden leer. No modifica nada: solo lee.",
        "Checks that every object and reference in the repository can be read. It changes nothing: read-only."
    ),
    entry!("health.clean_orphans", "Limpiar huérfanos", "Clean orphans"),
    entry!(
        "health.worktrees_secondary",
        "Worktrees secundarios",
        "Secondary worktrees"
    ),
    entry!("health.remove_all", "Borrar todos", "Delete all"),
    entry!(
        "health.remove_all_aria",
        "Borrar todos los worktrees secundarios",
        "Delete all secondary worktrees"
    ),
    entry!(
        "health.remove_all_title",
        "Borrar todos los worktrees",
        "Delete all worktrees"
    ),
    entry!("health.remove_all_step_summary", "Resumen", "Summary"),
    entry!("health.remove_all_step_confirm", "Confirmar", "Confirm"),
    entry!(
        "health.remove_all_hint",
        "Se eliminarán las carpetas de estos worktrees. El worktree principal no se toca.",
        "These worktrees' folders will be deleted. The main worktree is left untouched."
    ),
    entry!(
        "health.remove_all_skip_locked",
        "bloqueado: se omite",
        "locked: skipped"
    ),
    entry!(
        "health.remove_all_skip_offline",
        "desconectado: se omite",
        "offline: skipped"
    ),
    entry!(
        "health.remove_all_skip_dirty",
        "cambios sin commit: se omite",
        "uncommitted changes: skipped"
    ),
    entry!(
        "health.remove_all_skip_status_unknown",
        "no se pudo leer su estado: se omite salvo que fuerces",
        "status could not be read: skipped unless you force"
    ),
    entry!(
        "health.remove_all_nothing",
        "No hay ningún worktree que se pueda borrar con estas opciones.",
        "No worktree can be deleted with these options."
    ),
    entry!(
        "health.remove_all_force",
        "Forzar: borrar también los que tienen cambios sin commit o un estado ilegible (se perderán sus cambios)",
        "Force: also delete those with uncommitted changes or an unreadable status (their changes will be lost)"
    ),
    entry!(
        "health.remove_all_branches_kept",
        "Las ramas se conservan; solo se borran las carpetas de trabajo. Sus terminales se cerrarán.",
        "Branches are kept; only the working folders are deleted. Their terminals will be closed."
    ),
    entry!(
        "health.remove_all_warning",
        "Vas a borrar {n} worktrees. Esta acción no se puede deshacer.",
        "You are about to delete {n} worktrees. This cannot be undone."
    ),
    entry!(
        "health.remove_all_force_warning",
        "Los cambios sin commit de esos worktrees se perderán.",
        "Uncommitted changes in those worktrees will be lost."
    ),
    entry!(
        "health.remove_all_button",
        "Borrar {n} worktrees",
        "Delete {n} worktrees"
    ),
    entry!(
        "health.remove_all_done",
        "Worktrees eliminados",
        "Worktrees deleted"
    ),
    entry!(
        "health.remove_all_failed",
        "No se pudieron eliminar todos los worktrees",
        "Not every worktree could be deleted"
    ),
    entry!("health.score", "Salud", "Health"),
    entry!(
        "health.score_aria",
        "Puntuación de salud: {n} %",
        "Health score: {n}%"
    ),
    entry!("health.checks", "Comprobaciones", "Checks"),
    entry!(
        "health.check_integrity",
        "Integridad (git fsck)",
        "Integrity (git fsck)"
    ),
    entry!(
        "health.check_remotes",
        "Referencias remotas",
        "Remote references"
    ),
    entry!("health.check_worktrees", "Worktrees", "Worktrees"),
    entry!(
        "health.check_maintenance",
        "Mantenimiento pendiente",
        "Pending maintenance"
    ),
    entry!("health.check_remotes_ok", "Al día", "Up to date"),
    entry!("health.check_worktrees_ok", "Sin huérfanos", "No orphans"),
    entry!(
        "health.check_worktrees_warn_one",
        "{n} huérfano",
        "{n} orphan"
    ),
    entry!(
        "health.check_worktrees_warn_many",
        "{n} huérfanos",
        "{n} orphans"
    ),
    entry!(
        "health.check_maintenance_ok",
        "Nada pendiente",
        "Nothing pending"
    ),
    entry!(
        "health.check_maintenance_warn_one",
        "{n} objeto por compactar",
        "{n} object to pack"
    ),
    entry!(
        "health.check_maintenance_warn_many",
        "{n} objetos por compactar",
        "{n} objects to pack"
    ),
    entry!("health.integrity_verified", "Verificada", "Verified"),
    entry!(
        "health.integrity_unverified",
        "Sin verificar",
        "Not verified"
    ),
    entry!(
        "health.integrity_not_run",
        "Aún no se ha verificado en esta sesión. Pulsa «Verificar integridad».",
        "Not verified in this session yet. Press “Verify integrity”."
    ),
    entry!(
        "health.level_healthy",
        "Repositorio sano",
        "Healthy repository"
    ),
    entry!(
        "health.level_attention",
        "Requiere atención",
        "Needs attention"
    ),
    entry!(
        "health.level_critical",
        "Necesita mantenimiento",
        "Needs maintenance"
    ),
    entry!(
        "health.reco_broken_one",
        "git fsck encontró {n} problema. Haz una copia del repositorio y revisa el detalle de integridad.",
        "git fsck found {n} problem. Back up the repository and review the integrity details."
    ),
    entry!(
        "health.reco_broken_many",
        "git fsck encontró {n} problemas. Haz una copia del repositorio y revisa el detalle de integridad.",
        "git fsck found {n} problems. Back up the repository and review the integrity details."
    ),
    entry!(
        "health.reco_stale_one",
        "Hay {n} rama remota obsoleta. Pódala para que el grafo refleje el remoto.",
        "There is {n} stale remote branch. Prune it so the graph matches the remote."
    ),
    entry!(
        "health.reco_stale_many",
        "Hay {n} ramas remotas obsoletas. Pódalas para que el grafo refleje el remoto.",
        "There are {n} stale remote branches. Prune them so the graph matches the remote."
    ),
    entry!(
        "health.reco_orphans_one",
        "Hay {n} worktree huérfano. Límpialo para liberar su registro.",
        "There is {n} orphan worktree. Clean it to free its record."
    ),
    entry!(
        "health.reco_orphans_many",
        "Hay {n} worktrees huérfanos. Límpialos para liberar sus registros.",
        "There are {n} orphan worktrees. Clean them to free their records."
    ),
    entry!(
        "health.reco_garbage_one",
        "Hay {n} objeto basura o redundante. Ejecuta una optimización para recuperar espacio.",
        "There is {n} garbage or redundant object. Run an optimization to reclaim space."
    ),
    entry!(
        "health.reco_garbage_many",
        "Hay {n} objetos basura o redundantes. Ejecuta una optimización para recuperar espacio.",
        "There are {n} garbage or redundant objects. Run an optimization to reclaim space."
    ),
    entry!(
        "health.reco_loose_one",
        "Hay {n} objeto suelto. Ejecuta una optimización para mantener el repositorio ligero.",
        "There is {n} loose object. Run an optimization to keep the repository lean."
    ),
    entry!(
        "health.reco_loose_many",
        "Hay {n} objetos sueltos. Ejecuta una optimización para mantener el repositorio ligero.",
        "There are {n} loose objects. Run an optimization to keep the repository lean."
    ),
    entry!(
        "health.reco_schedule",
        "El mantenimiento automático no está programado. Prográmalo para que git lo haga en segundo plano.",
        "Automatic maintenance is not scheduled. Schedule it so git runs it in the background."
    ),
    entry!(
        "health.reco_verify",
        "Verifica la integridad con git fsck para completar la revisión.",
        "Verify integrity with git fsck to complete the review."
    ),
    entry!(
        "health.reco_all_good",
        "Todo en orden. No hay nada que optimizar ahora mismo.",
        "All good. There is nothing to optimize right now."
    ),
    entry!(
        "health.more_recommendations",
        "Ver todas las recomendaciones",
        "Show all recommendations"
    ),
    entry!(
        "health.repo_size",
        "Tamaño del repositorio",
        "Repository size"
    ),
    entry!(
        "health.bar_aria",
        "Reparto del tamaño entre objetos sueltos y empaquetados",
        "Size split between loose and packed objects"
    ),
    entry!("health.packs_one", "{n} pack", "{n} pack"),
    entry!("health.packs_many", "{n} packs", "{n} packs"),
    entry!(
        "health.trend_title",
        "Evolución del repositorio",
        "Repository evolution"
    ),
    entry!("health.trend_range", "Rango de la gráfica", "Chart range"),
    entry!(
        "health.trend_last_days",
        "Últimos {n} días",
        "Last {n} days"
    ),
    entry!(
        "health.trend_samples_one",
        "{n} día con muestra",
        "{n} day with a sample"
    ),
    entry!(
        "health.trend_samples_many",
        "{n} días con muestra",
        "{n} days with a sample"
    ),
    entry!(
        "health.trend_empty_title",
        "Aún no hay suficiente histórico",
        "Not enough history yet"
    ),
    entry!(
        "health.trend_empty_hint",
        "Arka guarda una muestra del tamaño al día cuando abres esta pestaña. Vuelve otro día para ver la evolución.",
        "Arka stores one size sample per day when you open this tab. Come back another day to see the trend."
    ),
    entry!("health.trend_today", "Hoy: {size}", "Today: {size}"),
    entry!("health.remotes_title", "Ramas remotas", "Remote branches"),
    entry!("health.stale_label", "obsoletas", "stale"),
    entry!("health.orphans_label", "huérfanos", "orphans"),
    entry!("health.details", "Ver detalle", "Show details"),
    entry!("health.no_issues", "Sin incidencias", "No issues"),
    entry!("health.needs_action", "Requiere acción", "Needs action"),
    entry!("health.maintenance_state", "Estado", "Status"),
    entry!("health.maintenance_frequency", "Frecuencia", "Frequency"),
    entry!("health.maintenance_next", "Próxima ejecución", "Next run"),
    entry!("health.freq_hourly", "Cada hora", "Hourly"),
    entry!("health.freq_daily", "Diaria", "Daily"),
    entry!("health.freq_weekly", "Semanal", "Weekly"),
    entry!("health.next_hour", "En menos de 1 h", "Within 1 h"),
    entry!("health.next_day", "En menos de 24 h", "Within 24 h"),
    entry!("health.next_week", "En menos de 7 días", "Within 7 days"),
    // ─────────── Memoria (F-21) ───────────
    entry!(
        "memory.title",
        "Memoria del repositorio",
        "Repository memory"
    ),
    entry!(
        "memory.subtitle",
        "Índice de contexto del código y servidor MCP para asistentes externos.",
        "Code context index and MCP server for external assistants."
    ),
    entry!(
        "memory.refresh",
        "Recargar el estado de la memoria",
        "Refresh memory status"
    ),
    entry!("memory.loading", "Cargando la memoria…", "Loading memory…"),
    entry!(
        "memory.load_failed",
        "No se pudo leer la memoria del repositorio: ",
        "Could not read repository memory: "
    ),
    entry!("memory.status", "Estado del índice", "Index status"),
    entry!("memory.phase", "Fase", "Phase"),
    entry!("memory.phase.idle", "En reposo", "Idle"),
    entry!(
        "memory.phase.scanning",
        "Explorando archivos",
        "Scanning files"
    ),
    entry!(
        "memory.phase.extracting",
        "Extrayendo símbolos",
        "Extracting symbols"
    ),
    entry!(
        "memory.phase.linking",
        "Enlazando referencias",
        "Linking references"
    ),
    entry!(
        "memory.phase.persisting",
        "Guardando el índice",
        "Persisting the index"
    ),
    entry!("memory.phase.paused", "En pausa", "Paused"),
    entry!("memory.phase.disabled", "Desactivada", "Disabled"),
    entry!("memory.phase.error", "Con errores", "Failed"),
    entry!("memory.progress", "{n} % completado", "{n}% complete"),
    entry!("memory.indexed_rev", "Commit indexado", "Indexed revision"),
    entry!("memory.head_rev", "Commit actual", "Current revision"),
    entry!("memory.stale", "Desactualizado", "Stale"),
    entry!("memory.up_to_date", "Al día", "Up to date"),
    entry!("memory.dirty", "Cambios sin indexar", "Unindexed changes"),
    entry!("memory.files", "Archivos", "Files"),
    entry!("memory.symbols", "Símbolos", "Symbols"),
    entry!("memory.edges", "Aristas", "Edges"),
    entry!("memory.tests", "Tests", "Tests"),
    entry!("memory.size", "Tamaño", "Size"),
    entry!("memory.last_indexed", "Última indexación", "Last indexed"),
    entry!("memory.never", "Nunca", "Never"),
    entry!("memory.not_indexed", "Sin indexar", "Not indexed"),
    entry!("memory.create", "Crear memoria", "Create memory"),
    entry!("memory.reindex", "Reindexar", "Reindex"),
    entry!("memory.pause", "Pausar", "Pause"),
    entry!("memory.resume", "Reanudar", "Resume"),
    entry!("memory.doctor", "Diagnóstico", "Diagnostics"),
    entry!("memory.gc", "Compactar", "Compact"),
    entry!("memory.eval", "Evaluar", "Evaluate"),
    entry!("memory.enable", "Activar memoria", "Enable memory"),
    entry!("memory.disable", "Desactivar memoria", "Disable memory"),
    entry!(
        "memory.disabled",
        "La memoria de este repositorio está desactivada.",
        "Memory is disabled for this repository."
    ),
    entry!(
        "memory.disabled_hint",
        "Actívala para indexar el código y compartirlo con asistentes.",
        "Enable it to index the code and share it with assistants."
    ),
    entry!("memory.enabled_done", "Memoria activada", "Memory enabled"),
    entry!(
        "memory.disabled_done",
        "Memoria desactivada",
        "Memory disabled"
    ),
    entry!(
        "memory.enable_failed",
        "No se pudo cambiar la memoria",
        "Could not change memory"
    ),
    entry!(
        "memory.index_started",
        "Indexación lanzada",
        "Indexing started"
    ),
    entry!(
        "memory.index_failed",
        "No se pudo iniciar la indexación",
        "Could not start indexing"
    ),
    entry!("memory.pause_done", "Memoria en pausa", "Memory paused"),
    entry!(
        "memory.pause_failed",
        "No se pudo pausar la memoria",
        "Could not pause memory"
    ),
    entry!("memory.resume_done", "Memoria reanudada", "Memory resumed"),
    entry!(
        "memory.resume_failed",
        "No se pudo reanudar la memoria",
        "Could not resume memory"
    ),
    entry!("memory.gc_done", "Memoria compactada", "Memory compacted"),
    entry!(
        "memory.gc_confirm_title",
        "¿Compactar la memoria?",
        "Compact the memory?"
    ),
    entry!(
        "memory.gc_confirm_warning",
        "Se reescribe la base de la memoria de este repositorio para liberar espacio. Puede tardar y, mientras dura, la memoria no responde.",
        "This repository's memory database is rewritten to free space. It can take a while and the memory does not respond meanwhile."
    ),
    entry!(
        "memory.gc_failed",
        "No se pudo compactar la memoria",
        "Could not compact memory"
    ),
    entry!("memory.search_title", "Buscar símbolos", "Search symbols"),
    entry!(
        "memory.search_placeholder",
        "Nombre, ruta o módulo",
        "Name, path or module"
    ),
    entry!("memory.search", "Buscar", "Search"),
    entry!(
        "memory.search_hint",
        "Escribe para buscar en el índice.",
        "Type to search the index."
    ),
    entry!("memory.search_empty", "Sin resultados.", "No results."),
    entry!(
        "memory.search_failed",
        "No se pudo buscar en el índice",
        "Could not search the index"
    ),
    entry!("memory.results_one", "{n} resultado", "{n} result"),
    entry!("memory.results_many", "{n} resultados", "{n} results"),
    entry!(
        "memory.truncated",
        "Resultados truncados; afina la búsqueda.",
        "Results truncated; refine your search."
    ),
    entry!("memory.detail", "Detalle del símbolo", "Symbol detail"),
    entry!(
        "memory.select_hint",
        "Selecciona un símbolo para ver su detalle.",
        "Select a symbol to see its details."
    ),
    entry!(
        "memory.detail_failed",
        "No se pudo cargar el símbolo",
        "Could not load the symbol"
    ),
    entry!("memory.kind", "Tipo", "Kind"),
    entry!("memory.location", "Ubicación", "Location"),
    entry!("memory.rev", "Revisión", "Revision"),
    entry!("memory.module", "Módulo", "Module"),
    entry!("memory.tokens", "Tokens", "Tokens"),
    entry!("memory.token_estimate", "≈ {n} tokens", "≈ {n} tokens"),
    entry!("memory.test_count_one", "{n} test", "{n} test"),
    entry!("memory.test_count_many", "{n} tests", "{n} tests"),
    entry!("memory.consumers", "Consumidores", "Consumers"),
    entry!(
        "memory.consumers_empty",
        "Sin consumidores conocidos.",
        "No known consumers."
    ),
    entry!("memory.confidence.extracted", "Extraído", "Extracted"),
    entry!("memory.confidence.inferred", "Inferido", "Inferred"),
    entry!("memory.confidence.ambiguous", "Ambiguo", "Ambiguous"),
    entry!("memory.repo_map", "Mapa del repositorio", "Repository map"),
    entry!(
        "memory.repo_map_hint",
        "Lo que el asistente recibe primero: símbolos centrales, puntos de entrada, tests y lo que no existe.",
        "What the assistant gets first: central symbols, entry points, tests and what does not exist."
    ),
    entry!(
        "memory.repo_map_empty",
        "Aún no hay mapa. Crea la memoria para generarlo.",
        "No map yet. Create memory to generate it."
    ),
    entry!(
        "memory.map_failed",
        "No se pudo cargar el mapa del repositorio",
        "Could not load the repository map"
    ),
    entry!(
        "memory.central_symbols",
        "Símbolos centrales",
        "Central symbols"
    ),
    entry!("memory.entry_points", "Puntos de entrada", "Entry points"),
    entry!(
        "memory.negative_facts",
        "Hechos negativos",
        "Negative facts"
    ),
    entry!("memory.tests_section", "Tests", "Tests"),
    entry!(
        "memory.used_budget",
        "{used} de {budget}",
        "{used} of {budget}"
    ),
    entry!(
        "memory.map_truncated",
        "Mapa truncado por presupuesto.",
        "Map truncated by budget."
    ),
    entry!(
        "memory.no_central",
        "Sin símbolos centrales.",
        "No central symbols."
    ),
    entry!(
        "memory.no_entries",
        "Sin puntos de entrada.",
        "No entry points."
    ),
    entry!(
        "memory.no_tests",
        "Sin tests indexados.",
        "No indexed tests."
    ),
    entry!(
        "memory.no_negative",
        "Sin hechos negativos.",
        "No negative facts."
    ),
    entry!(
        "memory.doctor_title",
        "Diagnóstico de la memoria",
        "Memory diagnostics"
    ),
    entry!(
        "memory.doctor_failed",
        "El diagnóstico ha fallado",
        "Diagnostics failed"
    ),
    entry!(
        "memory.doctor_ok",
        "Sin problemas detectados",
        "No issues found"
    ),
    entry!(
        "memory.doctor_issues_one",
        "{n} comprobación con avisos",
        "{n} check with warnings"
    ),
    entry!(
        "memory.doctor_issues_many",
        "{n} comprobaciones con avisos",
        "{n} checks with warnings"
    ),
    entry!("memory.doctor_hint", "Sugerencia", "Hint"),
    entry!(
        "memory.doctor_exit",
        "Código de salida: {n}",
        "Exit code: {n}"
    ),
    entry!("memory.severity.ok", "Correcto", "OK"),
    entry!("memory.severity.info", "Info", "Info"),
    entry!("memory.severity.warning", "Aviso", "Warning"),
    entry!("memory.severity.error", "Error", "Error"),
    entry!(
        "memory.eval_title",
        "Evaluación de contexto",
        "Context evaluation"
    ),
    entry!(
        "memory.eval_failed",
        "La evaluación ha fallado",
        "Evaluation failed"
    ),
    entry!(
        "memory.eval_tokens",
        "Ahorro mediano de tokens",
        "Median token saving"
    ),
    entry!(
        "memory.eval_time",
        "Ahorro mediano de tiempo",
        "Median time saving"
    ),
    entry!(
        "memory.eval_reads",
        "Ahorro mediano de lecturas",
        "Median read saving"
    ),
    entry!(
        "memory.eval_evidence",
        "Evidencia preservada",
        "Evidence preserved"
    ),
    entry!("memory.eval_passed", "Umbral superado", "Threshold met"),
    entry!(
        "memory.eval_not_passed",
        "Umbral no alcanzado",
        "Threshold not met"
    ),
    entry!("memory.eval_threshold", "Umbral: {n} %", "Threshold: {n}%"),
    entry!("memory.eval_cases", "Casos", "Cases"),
    entry!("memory.eval_mode", "Modo", "Mode"),
    entry!("memory.delete", "Borrar memoria", "Delete memory"),
    entry!(
        "memory.delete_title",
        "Borrar la memoria del repositorio",
        "Delete repository memory"
    ),
    entry!(
        "memory.delete_hint",
        "Se borrará el índice local. El repositorio no cambia, y las notas ya publicadas en Engram siguen allí.",
        "The local index will be deleted. The repository is unchanged, and notes already published to Engram stay there."
    ),
    entry!(
        "memory.delete_running",
        "La indexación está en curso; se detendrá al borrar.",
        "Indexing is running; it will stop when deleted."
    ),
    entry!(
        "memory.delete_confirm",
        "Escribe {name} para confirmar.",
        "Type {name} to confirm."
    ),
    entry!("memory.delete_button", "Borrar índice", "Delete index"),
    entry!(
        "memory.delete_mismatch",
        "El nombre no coincide.",
        "The name does not match."
    ),
    entry!(
        "memory.delete_failed",
        "No se pudo borrar la memoria",
        "Could not delete memory"
    ),
    entry!(
        "memory.delete_preview_failed",
        "No se pudo preparar el borrado",
        "Could not prepare deletion"
    ),
    entry!("memory.deleted", "Memoria borrada", "Memory deleted"),
    entry!("memory.mcp_title", "Servidor MCP", "MCP server"),
    entry!(
        "memory.mcp_subtitle",
        "Comparte el índice con asistentes externos.",
        "Share the index with external assistants."
    ),
    entry!("memory.mcp_running", "Activo", "Running"),
    entry!("memory.mcp_stopped", "Detenido", "Stopped"),
    entry!(
        "memory.mcp_disabled_cfg",
        "Desactivado en ajustes",
        "Disabled in settings"
    ),
    entry!("memory.mcp_start", "Iniciar servidor", "Start server"),
    entry!("memory.mcp_stop", "Detener servidor", "Stop server"),
    entry!(
        "memory.mcp_started",
        "Servidor MCP iniciado",
        "MCP server started"
    ),
    entry!(
        "memory.mcp_stopped_done",
        "Servidor MCP detenido",
        "MCP server stopped"
    ),
    entry!(
        "memory.mcp_action_failed",
        "La operación del servidor MCP ha fallado",
        "The MCP server operation failed"
    ),
    entry!("memory.mcp_host", "Host", "Host"),
    entry!("memory.mcp_port", "Puerto", "Port"),
    entry!("memory.mcp_endpoint", "Endpoint", "Endpoint"),
    entry!("memory.mcp_token", "Token (oculto)", "Token (hidden)"),
    entry!("memory.mcp_clients", "Clientes", "Clients"),
    entry!(
        "memory.mcp_no_clients",
        "Sin clientes conectados.",
        "No connected clients."
    ),
    entry!("memory.mcp_connected", "Conectado", "Connected"),
    entry!("memory.mcp_disconnected", "Desconectado", "Disconnected"),
    entry!("memory.mcp_authorized", "Autorizado", "Authorized"),
    entry!(
        "memory.mcp_not_authorized",
        "Sin autorizar",
        "Not authorized"
    ),
    entry!("memory.mcp_last_seen", "Visto", "Last seen"),
    entry!("memory.mcp_configure", "Configurar", "Configure"),
    entry!(
        "memory.mcp_configure_title",
        "Configurar cliente MCP",
        "Configure MCP client"
    ),
    entry!(
        "memory.mcp_client_id",
        "Cliente (claude, codex, opencode…)",
        "Client (claude, codex, opencode…)"
    ),
    entry!("memory.mcp_preview", "Vista previa", "Preview"),
    entry!("memory.mcp_path", "Ruta", "Path"),
    entry!("memory.mcp_backup", "Copia de seguridad", "Backup"),
    entry!("memory.mcp_guidance", "Instrucciones", "Guidance"),
    entry!(
        "memory.mcp_write",
        "Escribir configuración",
        "Write configuration"
    ),
    entry!(
        "memory.mcp_config_failed",
        "No se pudo preparar la configuración",
        "Could not prepare the configuration"
    ),
    entry!(
        "memory.mcp_written",
        "Configuración escrita",
        "Configuration written"
    ),
    entry!(
        "memory.mcp_write_failed",
        "No se pudo escribir la configuración",
        "Could not write the configuration"
    ),
    entry!("memory.mcp_revoke", "Revocar", "Revoke"),
    entry!(
        "memory.mcp_revoke_title",
        "Revocar cliente MCP",
        "Revoke MCP client"
    ),
    entry!(
        "memory.mcp_revoke_hint",
        "El cliente dejará de poder consultar el índice hasta que se autorice de nuevo.",
        "The client will no longer be able to query the index until authorized again."
    ),
    // Escenario animado de la memoria.
    entry!(
        "memory.stage_title",
        "Mapa e historia de la memoria",
        "Memory map and history"
    ),
    entry!(
        "memory.graph_empty",
        "Todavía no hay nada indexado",
        "Nothing has been indexed yet"
    ),
    entry!(
        "memory.graph_empty_hint",
        "Indexa el repositorio para ver sus módulos, símbolos centrales, puntos de entrada y tests.",
        "Index the repository to see its modules, central symbols, entry points and tests."
    ),
    entry!("memory.index_now", "Indexar ahora", "Index now"),
    entry!("memory.zoom", "Zoom del mapa", "Map zoom"),
    entry!("memory.zoom_in", "Acercar", "Zoom in"),
    entry!("memory.zoom_out", "Alejar", "Zoom out"),
    entry!(
        "memory.zoom_fit",
        "Encajar todo el grafo (doble clic)",
        "Fit the whole graph (double-click)"
    ),
    entry!("memory.graph_indexing", "Indexando…", "Indexing…"),
    entry!(
        "memory.graph_indexing_hint",
        "El mapa aparecerá con lo que de verdad se haya indexado en cuanto termine.",
        "The map will show what was actually indexed as soon as it finishes."
    ),
    entry!("memory.actions", "Acciones", "Actions"),
    entry!(
        "memory.reindex_hint",
        "Recorre el repositorio y actualiza el índice",
        "Walk the repository and refresh the index"
    ),
    entry!("memory.tab_activity", "Actividad", "Activity"),
    entry!("memory.tab_symbols", "Símbolos", "Symbols"),
    entry!("memory.tab_mcp", "MCP", "MCP"),
    entry!("memory.mcp_revoked", "Cliente revocado", "Client revoked"),
    entry!(
        "memory.mcp_revoke_failed",
        "No se pudo revocar el cliente",
        "Could not revoke the client"
    ),
    entry!(
        "memory.mcp_load_failed",
        "No se pudo leer el estado del servidor MCP: ",
        "Could not read the MCP server status: "
    ),
    entry!("memory.tab_commits", "Commits", "Commits"),
    entry!("memory.views", "Vistas de la memoria", "Memory views"),
    entry!("memory.view_map", "Mapa", "Map"),
    entry!("memory.view_history", "Historia", "History"),
    entry!(
        "memory.progress_title",
        "Progreso de la indexación",
        "Indexing progress"
    ),
    entry!("memory.step.scan", "Escanear", "Scan"),
    entry!("memory.step.extract", "Extraer", "Extract"),
    entry!("memory.step.link", "Enlazar", "Link"),
    entry!("memory.step.persist", "Publicar", "Publish"),
    entry!("memory.health.good", "Sana", "Healthy"),
    entry!("memory.health.fair", "Aceptable", "Fair"),
    entry!("memory.health.weak", "Floja", "Weak"),
    entry!("memory.health.risky", "En riesgo", "At risk"),
    entry!("memory.health.unknown", "Sin datos", "No data"),
    entry!("memory.map.title", "Mapa de módulos", "Module map"),
    entry!("memory.map.filter", "Filtrar módulos", "Filter modules"),
    entry!("memory.map.filter_all", "Todos", "All"),
    entry!("memory.map.filter_risks", "Con riesgos", "With risks"),
    entry!("memory.map.filter_untested", "Sin tests", "Without tests"),
    entry!("memory.map.legend", "Leyenda del mapa", "Map legend"),
    entry!(
        "memory.map.legend_size",
        "Tamaño = símbolos · color = salud",
        "Size = symbols · colour = health"
    ),
    entry!("memory.map.legend_out", "Depende de", "Depends on"),
    entry!("memory.map.legend_in", "Lo usan", "Used by"),
    entry!(
        "memory.map.module_aria",
        "{name} ({group}): {symbols} símbolos, {tests} tests, {health}",
        "{name} ({group}): {symbols} symbols, {tests} tests, {health}"
    ),
    entry!("memory.map.modules_one", "{n} módulo", "{n} module"),
    entry!("memory.map.modules_many", "{n} módulos", "{n} modules"),
    entry!(
        "memory.map.omitted",
        "{n} omitidos por tamaño",
        "{n} left out for size"
    ),
    entry!("memory.map.symbols_one", "{n} símbolo", "{n} symbol"),
    entry!("memory.map.symbols_many", "{n} símbolos", "{n} symbols"),
    entry!(
        "memory.map.detail_hint",
        "Pulsa un módulo para ver sus archivos, símbolos centrales, tests y las notas de los commits que lo tocan. Al pasar por encima se ven sus dependencias.",
        "Select a module to see its files, central symbols, tests and the notes of the commits that touch it. Hover it to see its dependencies."
    ),
    entry!("memory.map.untested", "Sin test", "Untested"),
    entry!("memory.map.ambiguous", "Ambiguas", "Ambiguous"),
    entry!("memory.map.risks", "Riesgos", "Risks"),
    entry!("memory.map.last_change", "Último cambio", "Last change"),
    entry!(
        "memory.map.symbol_hint",
        "Buscar este símbolo",
        "Search this symbol"
    ),
    entry!("memory.map.depends_on", "Depende de", "Depends on"),
    entry!("memory.map.used_by", "Lo usan", "Used by"),
    entry!("memory.map.notes", "Notas de commits", "Commit notes"),
    entry!(
        "memory.map.no_notes",
        "Ningún commit revisado toca este módulo.",
        "No reviewed commit touches this module."
    ),
    entry!(
        "memory.map.empty",
        "Sin módulos en el índice",
        "No modules in the index"
    ),
    entry!(
        "memory.map.empty_hint",
        "El índice no tiene código que agrupar en módulos (de momento solo se extrae Rust).",
        "The index has no code to group into modules (only Rust is extracted for now)."
    ),
    entry!(
        "memory.history.title",
        "Historia de la rama principal",
        "Main branch history"
    ),
    entry!(
        "memory.history.failed",
        "No se pudo cargar la historia.",
        "Could not load the history."
    ),
    entry!(
        "memory.history.empty",
        "Todavía no hay commits en la rama principal.",
        "There are no commits on the main branch yet."
    ),
    entry!("memory.history.commits_one", "{n} commit", "{n} commit"),
    entry!("memory.history.commits_many", "{n} commits", "{n} commits"),
    entry!(
        "memory.history.noted_one",
        "{n} con nota",
        "{n} with a note"
    ),
    entry!(
        "memory.history.noted_many",
        "{n} con nota",
        "{n} with a note"
    ),
    entry!("memory.history.merge", "Fusión", "Merge"),
    entry!("memory.history.direct", "Directo", "Direct"),
    entry!(
        "memory.history.no_note",
        "Sin nota de la IA.",
        "No AI note."
    ),
    entry!(
        "memory.history.review_one",
        "Revisar con IA",
        "Review with AI"
    ),
    entry!(
        "memory.history.open_module",
        "Ver en el mapa",
        "Show on the map"
    ),
    entry!("memory.history.more", "Cargar más", "Load more"),
    entry!("memory.note.intent", "Para qué:", "Why:"),
    entry!("memory.note.decisions", "Decisiones", "Decisions"),
    entry!("memory.note.risks", "Riesgos", "Risks"),
    entry!(
        "memory.note.inferred_hint",
        "Lectura de la IA, no un hecho documentado",
        "AI reading, not a documented fact"
    ),
    entry!("memory.note.truncated", "Diff recortado", "Diff truncated"),
    entry!(
        "memory.note.truncated_hint",
        "El diff se recortó al presupuesto: la nota puede estar incompleta",
        "The diff was cut to the budget: the note may be incomplete"
    ),
    entry!("memory.note.partial", "Resumen", "Summary only"),
    entry!(
        "memory.note.partial_hint",
        "Commit enorme: se revisó solo el mensaje, la estadística y los archivos",
        "Huge commit: only the message, stats and file list were reviewed"
    ),
    entry!(
        "memory.review.subtitle",
        "La IA lee cada commit y guarda qué cambia, para qué, las decisiones y los riesgos.",
        "The AI reads each commit and stores what changes, why, the decisions and the risks."
    ),
    entry!(
        "memory.review.load_failed",
        "No se pudo cargar la revisión de commits.",
        "Could not load the commit review."
    ),
    entry!("memory.engram.title", "Engram", "Engram"),
    entry!(
        "memory.engram.hint",
        "Publica también las notas en Engram para que las vean tus agentes fuera de Arka. Solo se envía la nota (nunca el diff).",
        "Also publish notes to Engram so your agents can see them outside Arka. Only the note is sent (never the diff)."
    ),
    entry!(
        "memory.engram.not_detected",
        "Engram no está instalado o no está en marcha. Arka funciona igual sin él.",
        "Engram is not installed or not running. Arka works the same without it."
    ),
    entry!(
        "memory.engram.not_detected_hint",
        "Puedes instalarlo o iniciarlo en Herramientas → Engram.",
        "You can install or start it in Tools → Engram."
    ),
    entry!(
        "memory.engram.unreachable",
        "Engram no responde en {host}: {reason}.",
        "Engram is not responding at {host}: {reason}."
    ),
    entry!(
        "memory.engram.available",
        "Conectado a {host}",
        "Connected to {host}"
    ),
    entry!(
        "memory.engram.publish",
        "Publicar notas en Engram",
        "Publish notes to Engram"
    ),
    entry!(
        "memory.engram.waiting",
        "La publicación está activa; las notas esperan hasta que Engram vuelva a responder.",
        "Publishing is on; notes wait until Engram responds again."
    ),
    entry!(
        "memory.engram.counts",
        "{published} publicadas · {pending} pendientes · {failed} fallidas",
        "{published} published · {pending} pending · {failed} failed"
    ),
    entry!(
        "memory.engram.last_error",
        "Último error: {error}",
        "Last error: {error}"
    ),
    entry!(
        "memory.engram.existing_one",
        "Publicar 1 nota existente",
        "Publish 1 existing note"
    ),
    entry!(
        "memory.engram.existing_many",
        "Publicar {n} notas existentes",
        "Publish {n} existing notes"
    ),
    entry!(
        "memory.engram.existing_confirm",
        "Se enviarán {n} notas a Engram en segundo plano. Volver a publicar una nota la actualiza, no la duplica.",
        "{n} notes will be sent to Engram in the background. Publishing a note again updates it instead of duplicating it."
    ),
    entry!(
        "memory.engram.retry_failed",
        "Reintentar fallidas",
        "Retry failed"
    ),
    entry!(
        "memory.engram.on",
        "Las notas nuevas se publicarán en Engram",
        "New notes will be published to Engram"
    ),
    entry!(
        "memory.engram.off",
        "Publicación en Engram desactivada",
        "Engram publishing turned off"
    ),
    entry!(
        "memory.engram.queued",
        "Publicación en Engram en marcha",
        "Publishing to Engram started"
    ),
    entry!(
        "memory.engram.save_failed",
        "No se pudo cambiar la publicación en Engram",
        "Could not change Engram publishing"
    ),
    entry!(
        "memory.engram.load_failed",
        "No se pudo comprobar Engram.",
        "Could not check Engram."
    ),
    entry!(
        "memory.review.no_ai",
        "La IA no está configurada.",
        "AI is not configured."
    ),
    entry!(
        "memory.review.no_ai_hint",
        "Sin IA no se revisa ningún commit.",
        "Without AI no commit is reviewed."
    ),
    entry!("memory.review.configure_ai", "Configurar IA", "Set up AI"),
    entry!(
        "memory.review.auto",
        "Revisar automáticamente los commits nuevos",
        "Automatically review new commits"
    ),
    entry!(
        "memory.review.auto_hint",
        "Desactivada. Al activarla solo se revisan los commits nuevos desde ese momento, nunca el historial.",
        "Off. When on, only commits made from then on are reviewed, never the history."
    ),
    entry!(
        "memory.review.auto_since",
        "Desde el {date}: solo commits nuevos.",
        "Since {date}: new commits only."
    ),
    entry!(
        "memory.review.auto_on",
        "Revisión automática activada",
        "Automatic review on"
    ),
    entry!(
        "memory.review.auto_off",
        "Revisión automática desactivada",
        "Automatic review off"
    ),
    entry!(
        "memory.review.save_failed",
        "No se pudo guardar la revisión de commits",
        "Could not save the commit review"
    ),
    entry!("memory.review.today", "Hoy", "Today"),
    entry!(
        "memory.review.usage",
        "{used} de {limit}",
        "{used} of {limit}"
    ),
    entry!(
        "memory.review.daily_limit",
        "Tope diario de la revisión automática",
        "Daily limit for automatic review"
    ),
    entry!("memory.review.main_branch", "Rama principal", "Main branch"),
    entry!("memory.review.notes", "Notas guardadas", "Stored notes"),
    entry!(
        "memory.review.progress",
        "Revisando {done} de {total}",
        "Reviewing {done} of {total}"
    ),
    entry!(
        "memory.review.progress_label",
        "Progreso de la revisión",
        "Review progress"
    ),
    entry!(
        "memory.review.cancelled",
        "Revisión cancelada",
        "Review cancelled"
    ),
    entry!(
        "memory.review.cancel_failed",
        "No se pudo cancelar la revisión",
        "Could not cancel the review"
    ),
    entry!(
        "memory.review.failures_one",
        "{n} commit sin revisar",
        "{n} commit not reviewed"
    ),
    entry!(
        "memory.review.failures_many",
        "{n} commits sin revisar",
        "{n} commits not reviewed"
    ),
    entry!("memory.review.retry_all", "Reintentar todos", "Retry all"),
    entry!(
        "memory.review.open",
        "Revisar historial de la rama principal",
        "Review main branch history"
    ),
    entry!(
        "memory.review.open_hint",
        "Elige cuántos commits y mira el coste antes de empezar.",
        "Choose how many commits and see the cost before starting."
    ),
    entry!("memory.review.latest", "Últimas notas", "Latest notes"),
    entry!(
        "memory.review.no_notes",
        "Todavía no hay notas de commits.",
        "There are no commit notes yet."
    ),
    entry!(
        "memory.review.started",
        "Revisión en marcha",
        "Review started"
    ),
    entry!(
        "memory.review.started_one",
        "Revisando {n} commit en segundo plano",
        "Reviewing {n} commit in the background"
    ),
    entry!(
        "memory.review.started_many",
        "Revisando {n} commits en segundo plano",
        "Reviewing {n} commits in the background"
    ),
    entry!(
        "memory.review.failed",
        "No se pudo revisar con IA",
        "Could not review with AI"
    ),
    entry!(
        "memory.review.title",
        "Revisar historial de la rama principal",
        "Review main branch history"
    ),
    entry!("memory.review.step_scope", "Alcance", "Scope"),
    entry!("memory.review.step_summary", "Resumen", "Summary"),
    entry!(
        "memory.review.scope_hint",
        "Se revisan los commits más recientes de {branch} siguiendo el primer padre (cada fusión cuenta como uno) y se saltan los que ya tienen nota.",
        "The most recent commits of {branch} are reviewed following the first parent (each merge counts as one), skipping those that already have a note."
    ),
    entry!(
        "memory.review.limit",
        "Número de commits (1–500)",
        "Number of commits (1–500)"
    ),
    entry!(
        "memory.review.limit_nan",
        "Escribe un número entero.",
        "Type a whole number."
    ),
    entry!(
        "memory.review.limit_small",
        "Al menos 1 commit.",
        "At least 1 commit."
    ),
    entry!(
        "memory.review.limit_large",
        "Como mucho 500 commits.",
        "At most 500 commits."
    ),
    entry!(
        "memory.review.cost_hint",
        "En el siguiente paso verás cuántos commits entran y una estimación de bytes y tokens antes de confirmar.",
        "In the next step you will see how many commits are included and an estimate of bytes and tokens before confirming."
    ),
    entry!(
        "memory.review.nothing",
        "No hay nada que revisar: esos commits ya tienen nota.",
        "Nothing to review: those commits already have a note."
    ),
    entry!(
        "memory.review.summary_one",
        "Se revisará {n} commit con IA.",
        "{n} commit will be reviewed with AI."
    ),
    entry!(
        "memory.review.summary_many",
        "Se revisarán {n} commits con IA.",
        "{n} commits will be reviewed with AI."
    ),
    entry!(
        "memory.review.to_review",
        "Commits a revisar",
        "Commits to review"
    ),
    entry!(
        "memory.review.already",
        "Ya tenían nota",
        "Already had a note"
    ),
    entry!("memory.review.estimate", "Estimación", "Estimate"),
    entry!(
        "memory.review.provider",
        "Proveedor y modelo",
        "Provider and model"
    ),
    entry!("memory.review.and_more", "y {n} más…", "and {n} more…"),
    entry!(
        "memory.review.privacy",
        "El diff de cada commit sale del equipo hacia el proveedor de IA: sin los archivos sensibles y con los secretos redactados.",
        "Each commit's diff leaves this computer for the AI provider: without sensitive files and with secrets redacted."
    ),
    entry!(
        "memory.review.confirm_one",
        "Revisar {n} commit",
        "Review {n} commit"
    ),
    entry!(
        "memory.review.confirm_many",
        "Revisar {n} commits",
        "Review {n} commits"
    ),
    // ─────────── Worktrees y stashes ───────────
    entry!("worktrees.color", "Color del worktree", "Worktree color"),
    entry!(
        "worktrees.change_color",
        "Cambiar color del worktree",
        "Change worktree color"
    ),
    entry!(
        "worktrees.missing",
        "La carpeta no existe: la unidad puede estar desconectada. El worktree no se borra.",
        "The folder does not exist: the drive may be disconnected. The worktree is not deleted."
    ),
    entry!(
        "worktrees.retry",
        "Reintentar y recargar el worktree",
        "Retry and reload the worktree"
    ),
    entry!(
        "worktrees.prune",
        "Limpiar worktrees huérfanos",
        "Clean orphan worktrees"
    ),
    entry!(
        "worktrees.prune_hint",
        "Limpiar worktrees huérfanos (git worktree prune)",
        "Clean orphan worktrees (git worktree prune)"
    ),
    entry!("worktrees.delete", "Eliminar worktree", "Delete worktree"),
    entry!(
        "worktrees.delete_title_full",
        "Eliminar worktree {name}",
        "Delete worktree {name}"
    ),
    entry!(
        "worktrees.phase_terminals",
        "Cerrando los terminales del worktree…",
        "Closing the worktree's terminals…"
    ),
    entry!(
        "worktrees.phase_check",
        "Comprobando el worktree…",
        "Checking the worktree…"
    ),
    entry!(
        "worktrees.phase_status",
        "Buscando cambios sin commit…",
        "Looking for uncommitted changes…"
    ),
    entry!(
        "worktrees.phase_merged",
        "Comprobando si la rama está fusionada…",
        "Checking whether the branch is merged…"
    ),
    entry!(
        "worktrees.phase_remove",
        "Borrando la carpeta del worktree…",
        "Deleting the worktree folder…"
    ),
    entry!(
        "worktrees.phase_branch",
        "Borrando la rama…",
        "Deleting the branch…"
    ),
    entry!(
        "worktrees.phase_slow",
        "Git sigue borrando archivos uno a uno. Si el worktree tiene vendor/, node_modules/ o builds, puede tardar varios minutos. No cierres la app.",
        "Git is still deleting files one by one. If the worktree has vendor/, node_modules/ or builds, this can take several minutes. Don't close the app."
    ),
    entry!(
        "worktrees.removal_background",
        "En segundo plano",
        "Run in background"
    ),
    entry!(
        "worktrees.removal_background_hint",
        "Cierra esta ventana; el borrado sigue y lo verás en la barra de estado.",
        "Closes this window; the deletion keeps going and shows in the status bar."
    ),
    entry!(
        "worktrees.removal_chip",
        "Eliminando {name}",
        "Removing {name}"
    ),
    entry!("worktrees.removal_done", "Completado", "Completed"),
    entry!(
        "worktrees.removal_failed",
        "No se pudo eliminar",
        "Could not remove"
    ),
    entry!("worktrees.removal_detail", "Ver detalle", "View details"),
    entry!(
        "worktrees.removal_running",
        "Este worktree ya se está eliminando.",
        "This worktree is already being removed."
    ),
    entry!("worktrees.group", "Worktrees", "Worktrees"),
    entry!("worktrees.create", "Crear un worktree", "Create a worktree"),
    entry!(
        "worktrees.create_title",
        "Crear worktree",
        "Create worktree"
    ),
    entry!("worktrees.branch_type", "Tipo de rama", "Branch type"),
    entry!(
        "worktrees.base_folder",
        "Carpeta base de los worktrees",
        "Worktrees base folder"
    ),
    entry!(
        "worktrees.volumes",
        "Unidades disponibles",
        "Available drives"
    ),
    entry!("stashes.title", "Stashes", "Stashes"),
    entry!("stashes.reveal", "Ver en el historial", "Show in history"),
    entry!(
        "shortcuts.add_repository",
        "Añadir repositorio",
        "Add repository"
    ),
    entry!(
        "add_repo.recents",
        "Recientes sin abrir",
        "Recent, not open"
    ),
    entry!(
        "palette.show_in_graph_one",
        "Mostrar solo este en el grafo · {n} commit",
        "Show only this one in the graph · {n} commit"
    ),
    entry!(
        "palette.show_in_graph_many",
        "Mostrar solo estos en el grafo · {n} commits",
        "Show only these in the graph · {n} commits"
    ),
    entry!("palette.section_filter", "Filtro", "Filter"),
    entry!(
        "palette.commits_found_one",
        "{n} commit en el historial",
        "{n} commit in history"
    ),
    entry!(
        "palette.commits_found_many",
        "{n} commits en el historial",
        "{n} commits in history"
    ),
    entry!(
        "palette.chip_remove",
        "Quitar filtro {label}",
        "Remove filter {label}"
    ),
    entry!(
        "palette.chip_edit",
        "Editar filtro {label}",
        "Edit filter {label}"
    ),
    entry!(
        "palette.chips_hint",
        "autor: · ruta: · rama: · hash: · mensaje: filtran commits",
        "author: · path: · branch: · hash: · msg: filter commits"
    ),
    entry!(
        "palette.searching",
        "Buscando commits…",
        "Searching commits…"
    ),
    entry!(
        "app.add_repository",
        "Añadir repositorio (abrir, clonar o crear)",
        "Add repository (open, clone or create)"
    ),
    entry!(
        "tab_status.attention",
        "Conflictos u operación a medias",
        "Conflicts or operation in progress"
    ),
    entry!(
        "tab_status.behind_one",
        "{n} commit para traer",
        "{n} commit to pull"
    ),
    entry!(
        "tab_status.behind_many",
        "{n} commits para traer",
        "{n} commits to pull"
    ),
    entry!(
        "tab_status.ahead_one",
        "{n} commit por publicar",
        "{n} commit to push"
    ),
    entry!(
        "tab_status.ahead_many",
        "{n} commits por publicar",
        "{n} commits to push"
    ),
    entry!(
        "tab_status.dirty",
        "Cambios sin commit",
        "Uncommitted changes"
    ),
    entry!(
        "tab_status.clean",
        "Limpio y al día",
        "Clean and up to date"
    ),
    entry!("stash_bar.apply", "Aplicar", "Apply"),
    entry!("stash_bar.pop", "Aplicar y borrar", "Pop"),
    entry!("stash_bar.drop", "Borrar", "Drop"),
    entry!("stashes.create", "Crear stash", "Create stash"),
    entry!("stashes.save_title", "Guardar en stash", "Save to stash"),
    entry!("stashes.save", "Guardar cambios", "Save changes"),
    entry!(
        "stashes.message",
        "Mensaje (opcional)",
        "Message (optional)"
    ),
    entry!(
        "stashes.message_help",
        "Te ayuda a reconocerlo en la lista de stashes",
        "Helps you recognize it in the stash list"
    ),
    entry!(
        "stashes.message_placeholder",
        "WIP: refactor del login",
        "WIP: login refactor"
    ),
    entry!(
        "stashes.include_untracked",
        "Incluir archivos sin seguimiento",
        "Include untracked files (git stash push -u)"
    ),
    entry!(
        "stashes.saved",
        "Cambios guardados en el stash",
        "Changes saved to the stash"
    ),
    entry!(
        "stashes.leftovers_title",
        "Git no pudo guardar todo en el stash",
        "Git could not stash everything"
    ),
    entry!(
        "stashes.leftovers_body",
        "Siguen con cambios: {paths}. Los repositorios o worktrees anidados no se pueden guardar en un stash; añádelos a .gitignore.",
        "Still changed: {paths}. Nested repositories or worktrees cannot be stashed; add them to .gitignore."
    ),
    entry!(
        "stashes.save_failed",
        "No se pudo guardar el stash",
        "Could not save the stash"
    ),
    entry!(
        "stashes.empty",
        "No hay stashes. Guarda cambios sin commit con el botón +.",
        "No stashes. Save uncommitted changes with the + button."
    ),
    entry!("stashes.loading", "Cargando stashes…", "Loading stashes…"),
    entry!(
        "stashes.apply",
        "Aplicar sin borrar",
        "Apply without dropping"
    ),
    entry!(
        "stashes.pop",
        "Aplicar y borrar (pop)",
        "Apply and drop (pop)"
    ),
    entry!(
        "stashes.drop",
        "Borrar sin aplicar",
        "Drop without applying"
    ),
    entry!("stashes.diff", "Ver diff", "View diff"),
    entry!(
        "stashes.no_changes",
        "Este stash no tiene cambios que mostrar.",
        "This stash has no changes to show."
    ),
    entry!("stashes.diff_loading", "Cargando diff…", "Loading diff…"),
    entry!("stashes.applied", "Stash aplicado", "Stash applied"),
    entry!(
        "stashes.applied_conflicts",
        "Stash aplicado con conflictos",
        "Stash applied with conflicts"
    ),
    entry!(
        "stashes.operation_failed",
        "No se pudo completar la operación",
        "Could not complete the operation"
    ),
    entry!(
        "stashes.origin",
        "Rama y commit de origen",
        "Source branch and commit"
    ),
    // ─────────── Catálogo de comandos (paleta) ───────────
    entry!("commands.section_general", "General", "General"),
    entry!("commands.section_navigation", "Navegación", "Navigation"),
    entry!("commands.section_panels", "Paneles", "Panels"),
    entry!("commands.section_repository", "Repositorio", "Repository"),
    entry!("commands.section_help", "Ayuda", "Help"),
    entry!("commands.projects", "Ir a Proyectos", "Go to Projects"),
    entry!("commands.settings", "Abrir ajustes", "Open settings"),
    entry!(
        "commands.theme",
        "Cambiar tema claro / oscuro",
        "Switch light / dark theme"
    ),
    entry!("commands.history", "Ir a Historial", "Go to History"),
    entry!(
        "commands.graph_focus",
        "Abrir grafo inmersivo",
        "Open immersive graph"
    ),
    entry!("commands.changes", "Ir a Cambios", "Go to Changes"),
    entry!("commands.activity", "Ir a Actividad", "Go to Activity"),
    entry!("commands.github", "Ir a GitHub", "Go to GitHub"),
    entry!(
        "commands.health",
        "Ver salud del repositorio",
        "View repository health"
    ),
    entry!(
        "commands.terminal",
        "Mostrar u ocultar la terminal",
        "Show or hide the terminal"
    ),
    entry!(
        "commands.audit",
        "Mostrar u ocultar la auditoría",
        "Show or hide the audit"
    ),
    entry!(
        "commands.assistant",
        "Mostrar u ocultar el asistente",
        "Show or hide the assistant"
    ),
    entry!(
        "commands.commit",
        "Crear commit con lo preparado",
        "Create commit from staged changes"
    ),
    entry!("commands.fetch", "Traer del remoto", "Fetch from remote"),
    entry!(
        "commands.pull",
        "Actualizar desde el remoto",
        "Pull from remote"
    ),
    entry!("commands.push", "Publicar en el remoto", "Push to remote"),
    entry!("commands.new_branch", "Nueva rama", "New branch"),
    entry!(
        "commands.stash",
        "Guardar cambios en el stash",
        "Stash changes"
    ),
    entry!(
        "commands.stash_pop",
        "Recuperar el último stash (pop)",
        "Restore the last stash (pop)"
    ),
    entry!("commands.new_tag", "Nuevo tag", "New tag"),
    entry!("commands.new_worktree", "Nuevo worktree", "New worktree"),
    entry!(
        "commands.optimize",
        "Optimizar repositorio",
        "Optimize repository"
    ),
    entry!(
        "commands.shortcuts",
        "Ver atajos de teclado",
        "View keyboard shortcuts"
    ),
    entry!("commands.open_repo", "Ir a {name}", "Go to {name}"),
    entry!(
        "commands.close_repo",
        "Cerrar pestaña {name}",
        "Close tab {name}"
    ),
    entry!(
        "commands.section_open_repos",
        "Repositorios abiertos",
        "Open repositories"
    ),
    // #280: proveedores dinámicos de la paleta.
    entry!("commands.section_branches", "Ramas", "Branches"),
    entry!("commands.section_commits", "Commits", "Commits"),
    entry!("commands.section_files", "Archivos", "Files"),
    entry!("commands.branch_current", "Rama actual", "Current branch"),
    entry!("commands.branch_local", "Rama local", "Local branch"),
    entry!("commands.branch_remote", "Rama remota", "Remote branch"),
    entry!("commands.file_staged", "Preparado", "Staged"),
    entry!("commands.file_unstaged", "Sin preparar", "Unstaged"),
    entry!("commands.file_conflicted", "En conflicto", "Conflicted"),
    entry!(
        "commands.file_history",
        "Historial de {path}",
        "History of {path}"
    ),
    // ─────────── Wizards: crear repositorio ───────────
    entry!(
        "wizard.init_name_invalid",
        "El nombre no puede contener / \\ : * ? \" < > |",
        "The name cannot contain / \\ : * ? \" < > |"
    ),
    entry!(
        "wizard.init_repo_name_invalid",
        "Solo letras, números, punto, guion y guion bajo (máx. 100)",
        "Only letters, numbers, dot, hyphen and underscore (max. 100)"
    ),
    entry!(
        "wizard.init_owner_invalid",
        "Usuario u organización de GitHub no válido",
        "Invalid GitHub user or organization"
    ),
    entry!(
        "wizard.init_description_too_long",
        "La descripción no puede superar los 350 caracteres",
        "The description cannot exceed 350 characters"
    ),
    entry!(
        "wizard.init_created",
        "Repositorio creado",
        "Repository created"
    ),
    entry!(
        "wizard.init_create_failed",
        "No se pudo crear el repositorio",
        "Could not create the repository"
    ),
    entry!(
        "wizard.init_published",
        "{name} · publicada",
        "{name} · published with push"
    ),
    entry!(
        "wizard.init_created_github",
        "Repositorio creado en GitHub",
        "Repository created on GitHub"
    ),
    entry!(
        "wizard.init_create_github_failed",
        "No se pudo crear el repositorio en GitHub",
        "Could not create the repository on GitHub"
    ),
    entry!(
        "wizard.init_pick_parent",
        "Carpeta donde crear el repositorio",
        "Folder where the repository will be created"
    ),
    entry!(
        "wizard.init_pick_source",
        "Carpeta local que quieres publicar",
        "Local folder to publish"
    ),
    entry!(
        "wizard.init_choose_where",
        "Elige dónde quieres crear el repositorio.",
        "Choose where to create the repository."
    ),
    entry!("wizard.init_local", "En este equipo", "On this computer"),
    entry!(
        "wizard.init_local_hint",
        "Crea la carpeta, el repositorio git y los archivos iniciales.",
        "Create the folder, git repository and initial files."
    ),
    entry!("wizard.init_github", "En GitHub", "On GitHub"),
    entry!(
        "wizard.init_github_hint",
        "Crea un repositorio remoto vacío o publica una carpeta que ya usa git.",
        "Create an empty remote repository or publish a folder that already uses git."
    ),
    entry!(
        "wizard.init_gh_check",
        "Comprueba la instalación y la sesión de gh.",
        "Check the gh installation and session."
    ),
    entry!(
        "wizard.init_parent",
        "¿Dónde quieres crearlo?",
        "Where do you want to create it?"
    ),
    entry!(
        "wizard.init_parent_help",
        "Se creará una carpeta nueva dentro de esta ubicación.",
        "A new folder will be created inside this location."
    ),
    entry!(
        "wizard.init_parent_placeholder",
        "/Users/tu/proyectos",
        "/Users/you/projects"
    ),
    entry!(
        "wizard.init_project_name",
        "Nombre del proyecto",
        "Project name"
    ),
    entry!(
        "wizard.init_project_placeholder",
        "mi-proyecto",
        "my-project"
    ),
    entry!(
        "wizard.init_will_create",
        "Se creará {path}",
        "{path} will be created"
    ),
    entry!("wizard.init_branch", "Rama inicial", "Initial branch"),
    entry!(
        "wizard.init_branch_help",
        "La mayoría de proyectos usan main.",
        "Most projects use main."
    ),
    entry!(
        "wizard.init_gitignore_help",
        "Evita subir archivos generados o secretos.",
        "Avoid committing generated files or secrets."
    ),
    entry!("wizard.init_none", "Ninguno", "None"),
    entry!("wizard.init_none_fem", "Ninguna", "None"),
    entry!("wizard.init_license", "Licencia", "License"),
    entry!("wizard.init_readme", "Crear README.md", "Create README.md"),
    entry!("wizard.init_owner", "Propietario", "Owner"),
    entry!(
        "wizard.init_owner_help",
        "Tu usuario u organización. Vacío usa el usuario autenticado.",
        "Your user or organization. Empty uses the authenticated user."
    ),
    entry!(
        "wizard.init_owner_placeholder",
        "monalisa u organización",
        "monalisa or organization"
    ),
    entry!(
        "wizard.init_repo_name",
        "Nombre del repositorio",
        "Repository name"
    ),
    entry!("wizard.init_visibility", "Visibilidad", "Visibility"),
    entry!("wizard.init_private", "Privado", "Private"),
    entry!(
        "wizard.init_private_hint",
        "Solo tú y quienes invites podéis verlo.",
        "Only you and people you invite can see it."
    ),
    entry!("wizard.init_public", "Público", "Public"),
    entry!(
        "wizard.init_public_hint",
        "Cualquiera puede verlo; tú eliges quién escribe.",
        "Anyone can see it; you choose who writes."
    ),
    entry!("wizard.init_description", "Descripción", "Description"),
    entry!(
        "wizard.init_description_help",
        "Opcional; se muestra en la página del repositorio.",
        "Optional; shown on the repository page."
    ),
    entry!(
        "wizard.init_description_placeholder",
        "¿Para qué es este repositorio?",
        "What is this repository for?"
    ),
    entry!(
        "wizard.init_local_source",
        "Carpeta local (opcional)",
        "Local folder (optional)"
    ),
    entry!(
        "wizard.init_local_source_help",
        "Si ya tienes un repositorio git, se publica en GitHub con su historia. Déjalo vacío para crear un repositorio vacío.",
        "If you already have a git repository, it is published and pushed. Leave empty to create an empty repository."
    ),
    entry!(
        "wizard.init_pick_folder",
        "Elegir carpeta…",
        "Choose folder…"
    ),
    entry!(
        "wizard.init_remove_source",
        "Quitar carpeta local",
        "Remove local folder"
    ),
    entry!(
        "wizard.init_remove_source_hint",
        "Quitar carpeta",
        "Remove folder"
    ),
    entry!(
        "wizard.init_readme_empty",
        "Crear README.md en el repositorio vacío",
        "Create README.md in the empty repository"
    ),
    entry!(
        "wizard.init_readme_hint",
        "GitHub CLI solo añade README al crear vacío. Para .gitignore o licencia, crea el repositorio en modo local: se generan y se publican.",
        "GitHub CLI only adds a README when creating an empty repository. For .gitignore or a license, create the repository locally: they are generated and published with push."
    ),
    entry!(
        "wizard.init_gh_not_ready",
        "gh no está listo. Instálalo o inicia sesión.",
        "gh is not ready. Install it or sign in."
    ),
    entry!("wizard.init_summary_repo", "Repositorio", "Repository"),
    entry!(
        "wizard.init_summary_visibility",
        "Visibilidad",
        "Visibility"
    ),
    entry!("wizard.init_summary_content", "Contenido", "Content"),
    entry!(
        "wizard.init_publish",
        "Publicar {path}",
        "Publish {path} and push"
    ),
    entry!(
        "wizard.init_empty_repo",
        "Repositorio vacío",
        "Empty repository"
    ),
    entry!(
        "wizard.init_summary_description",
        "Descripción",
        "Description"
    ),
    entry!("wizard.init_summary_readme", "README", "README"),
    entry!("wizard.init_yes", "Sí", "Yes"),
    entry!("wizard.init_no", "No", "No"),
    entry!(
        "wizard.init_gh_review",
        "GitHub CLI no está listo. Puedes revisar la instalación y la sesión en la pestaña GitHub de un repositorio.",
        "GitHub CLI is not ready. You can check the installation and session in a repository's GitHub tab."
    ),
    entry!(
        "wizard.init_will_create_label",
        "Se va a crear ",
        "About to create "
    ),
    entry!(
        "wizard.init_git_repo_branch",
        "Repositorio git con rama ",
        "Git repository with branch "
    ),
    entry!("wizard.init_license_item", "Licencia ", "License "),
    entry!(
        "wizard.init_initial_commit",
        "Commit inicial «chore: initial commit»",
        "Initial commit “chore: initial commit”"
    ),
    entry!(
        "wizard.init_create_github",
        "Crear en GitHub",
        "Create on GitHub"
    ),
    entry!(
        "wizard.init_create_repo",
        "Crear repositorio",
        "Create repository"
    ),
    // ─────────── Wizards: rebase ───────────
    entry!(
        "wizard.rebase_loading",
        "Cargando commits…",
        "Loading commits…"
    ),
    entry!(
        "wizard.rebase_none",
        "No hay commits propios sobre esta base: no hay nada que reescribir.",
        "There are no own commits on this base: nothing to rewrite."
    ),
    entry!("wizard.rebase_plan", "Plan de rebase", "Rebase plan"),
    entry!(
        "wizard.rebase_drag",
        "Arrastra para reordenar",
        "Drag to reorder"
    ),
    entry!(
        "wizard.rebase_action_aria",
        "Acción para {short}",
        "Action for {short}"
    ),
    entry!("wizard.rebase_up", "Subir {short}", "Move {short} up"),
    entry!("wizard.rebase_down", "Bajar {short}", "Move {short} down"),
    entry!(
        "wizard.rebase_message_aria",
        "Nuevo mensaje para {short}",
        "New message for {short}"
    ),
    entry!(
        "wizard.rebase_help",
        "Arrastra las filas o usa las flechas. Squash y fixup se funden en el commit anterior; drop lo descarta. Arka aplica el plan con cherry-picks: no se abre el editor de git.",
        "Drag rows or use the arrows. Squash and fixup merge into the previous commit; drop discards it. Arka applies the plan with cherry-picks: the git editor is never opened."
    ),
    entry!("wizard.rebase_on", "Rebasar sobre", "Rebase onto"),
    entry!("wizard.rebase_base", "Base del rebase", "Rebase base"),
    entry!("wizard.choose_base", "Elige la base…", "Choose the base…"),
    entry!(
        "wizard.rebase_rewrite_hint",
        "Se reescribirán los commits de tu rama que no están en la base. Necesitas el árbol de trabajo limpio.",
        "Commits on your branch that are not in the base will be rewritten. The working tree must be clean."
    ),
    entry!("wizard.rebase_apply", "Se aplicarán ", "Will apply "),
    entry!(
        "wizard.rebase_apply_suffix",
        " commits sobre ",
        " commits onto "
    ),
    entry!(
        "wizard.rebase_order",
        "orden de aplicación: de arriba a abajo",
        "application order: top to bottom"
    ),
    entry!(
        "wizard.rebase_reference",
        "Comando de referencia. Arka no abre el editor interactivo: aplica el mismo plan con una secuencia de cherry-picks y amend.",
        "Reference command. Arka does not open the interactive editor: it applies the same plan with a sequence of cherry-picks and amend."
    ),
    entry!("wizard.rebase_load_plan", "Cargar plan", "Load plan"),
    entry!(
        "wizard.rebase_run_count",
        "Rebase ({n} commits)",
        "Rebase ({n} commits)"
    ),
    entry!(
        "wizard.rebase_conflicts",
        "Rebase con conflictos",
        "Rebase with conflicts"
    ),
    entry!(
        "wizard.rebase_done",
        "Rebase sobre {base}",
        "Rebase onto {base}"
    ),
    entry!(
        "wizard.rebase_failed",
        "No se pudo hacer el rebase",
        "Could not rebase"
    ),
    // ─────────── Wizards: remotos ───────────
    entry!(
        "wizard.remote_added",
        "Remoto «{name}» añadido",
        "Remote “{name}” added"
    ),
    entry!(
        "wizard.remote_add_failed",
        "No se pudo añadir el remoto",
        "Could not add the remote"
    ),
    entry!("wizard.remote_name", "Nombre del remoto", "Remote name"),
    entry!(
        "wizard.remote_name_help",
        "Se usa para referirte a él, p. ej. origin o upstream",
        "Used to refer to it, e.g. origin or upstream"
    ),
    entry!("wizard.remote_fetch_url", "URL para traer", "Fetch URL"),
    entry!(
        "wizard.remote_fetch_help",
        "HTTPS o SSH: https://github.com/usuario/repo.git · git@github.com:usuario/repo.git",
        "HTTPS or SSH: https://github.com/user/repo.git · git@github.com:user/repo.git"
    ),
    entry!(
        "wizard.remote_push_url",
        "URL para publicar (opcional)",
        "Push URL (optional)"
    ),
    entry!(
        "wizard.remote_push_help",
        "Déjala vacía si quieres usar la misma URL para descargar y subir",
        "Leave empty to use the same URL for fetch and push"
    ),
    entry!("wizard.remote_summary_name", "Nombre: ", "Name: "),
    entry!("wizard.remote_summary_fetch", "Traer: ", "Fetch: "),
    entry!("wizard.remote_summary_push", "Publicar: ", "Push: "),
    entry!(
        "wizard.remote_save_hint",
        "Git guardará la configuración en .git/config. Después podrás traer cambios o publicar ramas en este remoto.",
        "Git will save the configuration in .git/config. Afterwards you can fetch or publish branches to this remote."
    ),
    entry!(
        "wizard.remote_rename_failed",
        "No se pudo renombrar el remoto",
        "Could not rename the remote"
    ),
    entry!(
        "wizard.remote_url_failed",
        "No se pudo cambiar la URL del remoto",
        "Could not change the remote URL"
    ),
    entry!(
        "wizard.remote_updated",
        "Remoto «{name}» actualizado",
        "Remote “{name}” updated"
    ),
    entry!("wizard.remote_edit_push", "URL para publicar", "Push URL"),
    entry!(
        "wizard.remote_edit_push_help",
        "Si la dejas igual que la de traer, se usa la misma para publicar",
        "If left equal to fetch, the same URL is used for push"
    ),
    entry!(
        "wizard.remote_nothing_changed",
        "No has cambiado nada todavía.",
        "You have not changed anything yet."
    ),
    entry!(
        "wizard.remote_rename_hint",
        "Renombrar un remoto actualiza las ramas de seguimiento y los upstream que lo usan.",
        "Renaming a remote updates tracking branches and upstreams that use it."
    ),
    entry!(
        "wizard.remote_save_changes",
        "Guardar cambios",
        "Save changes"
    ),
    entry!(
        "wizard.remote_deleted",
        "Remoto «{name}» eliminado",
        "Remote “{name}” deleted"
    ),
    entry!(
        "wizard.remote_delete_failed",
        "No se pudo borrar el remoto",
        "Could not delete the remote"
    ),
    entry!("wizard.remote_summary_remote", "Remoto: ", "Remote: "),
    entry!(
        "wizard.remote_delete_config",
        "Se borrará la configuración y sus ramas de seguimiento.",
        "The configuration and its tracking branches will be deleted."
    ),
    entry!(
        "wizard.remote_delete_config_hint",
        " El repositorio del servidor y sus commits no se eliminan. Las ramas locales no se tocan.",
        " The server repository and its commits are not deleted. Local branches are untouched."
    ),
    entry!(
        "wizard.remote_delete_undo",
        "Esta acción no se puede deshacer desde Arka. Podrás volver a añadir el remoto con la misma URL.",
        "This action cannot be undone from Arka. You can add the remote again with the same URL."
    ),
    entry!(
        "wizard.remote_delete_confirm",
        "Escribe \"{name}\" para confirmar",
        "Type \"{name}\" to confirm"
    ),
    entry!(
        "wizard.remote_delete_confirm_aria",
        "Confirmación para borrar el remoto",
        "Remote deletion confirmation"
    ),
    entry!(
        "wizard.remote_delete_action",
        "Borrar remoto",
        "Delete remote"
    ),
    entry!(
        "wizard.remote_source_aria",
        "Origen del remoto",
        "Remote source"
    ),
    entry!("wizard.remote_mode_manual", "Manual", "Manual"),
    entry!(
        "wizard.remote_mode_github",
        "Elegir de GitHub",
        "Choose from GitHub"
    ),
    entry!(
        "wizard.remote_gh_loading",
        "Comprobando `gh`…",
        "Checking `gh`…"
    ),
    entry!(
        "wizard.remote_gh_missing",
        "Instala `gh` para elegir el repositorio sin pegar la URL.",
        "Install `gh` to choose the repository without pasting the URL."
    ),
    entry!(
        "wizard.remote_gh_no_session",
        "Conecta tu cuenta de GitHub para elegir el repo.",
        "Connect your GitHub account to choose the repo."
    ),
    entry!(
        "wizard.remote_gh_unavailable",
        "No se pudo comprobar `gh`.",
        "Could not check `gh`."
    ),
    entry!("wizard.remote_gh_open", "Ir a GitHub", "Go to GitHub"),
    entry!(
        "wizard.remote_pick_title",
        "Elige un repositorio",
        "Choose a repository"
    ),
    entry!("wizard.remote_pick_action", "Elegir", "Choose"),
    entry!("wizard.remote_pick_aria", "Elegir {name}", "Choose {name}"),
    entry!(
        "wizard.remote_pick_another",
        "Elegir otro",
        "Choose another"
    ),
    entry!(
        "wizard.remote_pick_another_aria",
        "Elegir otro repositorio de GitHub",
        "Choose another GitHub repository"
    ),
    entry!(
        "wizard.remote_pick_search_aria",
        "Buscar repositorio para el remoto",
        "Search repository for the remote"
    ),
    entry!(
        "wizard.remote_pick_search_placeholder",
        "Buscar por nombre, descripción o lenguaje…",
        "Search by name, description or language…"
    ),
    entry!(
        "wizard.remote_duplicate_url",
        "Ya existe el remoto «{name}» apuntando a este repositorio.",
        "Remote “{name}” already points to this repository."
    ),
    entry!(
        "wizard.remote_duplicate_url_hint",
        "Edita ese remoto o cambia la URL para continuar.",
        "Edit that remote or change the URL to continue."
    ),
    entry!(
        "wizard.remote_duplicate_name",
        "Ya existe un remoto llamado «{name}».",
        "A remote named “{name}” already exists."
    ),
    entry!(
        "wizard.remote_edit_duplicate",
        "Editar remoto existente",
        "Edit existing remote"
    ),
    entry!(
        "wizard.remote_summary_github",
        "Desde GitHub: ",
        "From GitHub: "
    ),
    entry!("wizard.review", "Revisar", "Review"),
    // ─────────── Wizards: perfil ───────────
    entry!("wizard.profile_created", "Perfil creado", "Profile created"),
    entry!(
        "wizard.profile_created_hint",
        "Tu identidad está lista para firmar commits",
        "Your identity is ready to sign commits"
    ),
    entry!(
        "wizard.profile_name_help",
        "Un nombre para reconocerlo (Trabajo, Personal, Cliente X…)",
        "A name to recognize it (Work, Personal, Client X…)"
    ),
    entry!(
        "wizard.profile_email_help",
        "Es lo que quedará en cada commit que hagas con este perfil",
        "This is what will appear in every commit you make with this profile"
    ),
    entry!(
        "wizard.profile_signing_help",
        "Opcional. Si la dejas vacía, los commits se firmarán con tu configuración de git.",
        "Optional. If left empty, commits are signed with your git configuration."
    ),
    entry!(
        "wizard.profile_sign_default",
        "Firmar todos los commits por defecto",
        "Sign all commits by default"
    ),
    entry!("wizard.profile_summary_profile", "Perfil", "Profile"),
    entry!("wizard.profile_summary_author", "Autor", "Author"),
    entry!("wizard.profile_summary_signing", "Firma", "Signing"),
    entry!(
        "wizard.profile_summary_git",
        "Según tu configuración de git",
        "According to your git configuration"
    ),
    entry!("wizard.profile_color", "Color del perfil", "Profile color"),
    entry!(
        "wizard.profile_note",
        "Podrás aplicar este perfil a un repo concreto (local) o usarlo como global desde Ajustes → Perfiles de identidad.",
        "You can apply this profile to a specific repo (local) or use it globally from Settings → Identity profiles."
    ),
    entry!("wizard.profile_create", "Crear perfil", "Create profile"),
    // ─────────── Wizards: cherry-pick / revert ───────────
    entry!("wizard.pick_verb", "Aplicar commits", "Apply commits"),
    entry!("wizard.revert_verb", "Revertir commits", "Revert commits"),
    entry!(
        "wizard.pick_conflicts",
        "{action} con conflictos",
        "{action} with conflicts"
    ),
    entry!(
        "wizard.pick_failed",
        "No se pudo ejecutar {action}",
        "Could not run {action}"
    ),
    entry!(
        "wizard.pick_loading",
        "Cargando commits…",
        "Loading commits…"
    ),
    entry!(
        "wizard.pick_add_placeholder",
        "Añadir otro commit (hash)…",
        "Add another commit (hash)…"
    ),
    entry!(
        "wizard.pick_add_aria",
        "Añadir commits por hash",
        "Add commits by hash"
    ),
    entry!(
        "wizard.pick_no_commit",
        "Aplicar sin crear commit (deja los cambios en el índice)",
        "Apply without creating a commit (leaves changes in the index)"
    ),
    entry!(
        "wizard.pick_revert_message",
        "Mensaje del revert",
        "Revert message"
    ),
    entry!(
        "wizard.pick_cherry_help",
        "Se aplicarán los cambios de los commits seleccionados sobre la rama actual. Si hay conflictos, la operación quedará en curso.",
        "The selected commits' changes will be applied to the current branch. If there are conflicts, the operation stays in progress."
    ),
    entry!(
        "wizard.pick_revert_help",
        "Se crearán commits que deshacen los cambios seleccionados. Si hay conflictos, la operación quedará en curso.",
        "Commits that undo the selected changes will be created. If there are conflicts, the operation stays in progress."
    ),
    entry!("wizard.pick_action", "Acción: ", "Action: "),
    entry!("wizard.pick_commits", "Commits: ", "Commits: "),
    entry!(
        "wizard.pick_no_commit_result",
        "Se aplicarán los cambios sin commit",
        "Changes will be applied without committing"
    ),
    entry!(
        "wizard.pick_commit_result",
        "Se crearán commits en la rama actual",
        "Commits will be created on the current branch"
    ),
    entry!(
        "wizard.pick_no_touch",
        "El asistente no toca commits existentes: cherry-pick crea copias y revert crea commits nuevos.",
        "The wizard does not touch existing commits: cherry-pick creates copies and revert creates new commits."
    ),
    entry!("wizard.pick_files_one", "{n} archivo · ", "{n} file · "),
    entry!("wizard.pick_files_many", "{n} archivos · ", "{n} files · "),
    // ─────────── Wizards: reset ───────────
    entry!(
        "wizard.reset_soft_help",
        "Mueve HEAD y deja todos los cambios preparados en el índice.",
        "Move HEAD and leave all changes staged."
    ),
    entry!(
        "wizard.reset_mixed_help",
        "Mueve HEAD y deja los cambios sin preparar. Es el modo por defecto.",
        "Move HEAD and leave changes unstaged. This is the default mode."
    ),
    entry!(
        "wizard.reset_hard_help",
        "Mueve HEAD y descarta el índice y los cambios del árbol de trabajo. Irreversible.",
        "Move HEAD and discard both the index and working-tree changes. Irreversible."
    ),
    entry!(
        "wizard.reset_kept_staged",
        "se conserva preparado",
        "kept (staged)"
    ),
    entry!("wizard.reset_kept", "se conserva", "kept"),
    entry!(
        "wizard.reset_unstaged",
        "se vacía: cambios sin preparar",
        "reset (unstaged)"
    ),
    entry!("wizard.reset_reset", "se reinicia", "reset"),
    entry!("wizard.reset_discarded", "se descarta", "discarded"),
    entry!(
        "wizard.reset_move_head",
        "se mueve al destino",
        "moves to target"
    ),
    entry!(
        "wizard.reset_effect",
        "Efecto del reset {kind}",
        "Reset effect {kind}"
    ),
    entry!(
        "wizard.reset_index",
        "Índice (preparados)",
        "Index (staged)"
    ),
    entry!("wizard.reset_worktree", "Árbol de trabajo", "Working tree"),
    entry!(
        "wizard.reset_done",
        "Reset {kind} a {target}",
        "Reset {kind} to {target}"
    ),
    entry!(
        "wizard.reset_failed",
        "No se pudo hacer el reset",
        "Could not reset"
    ),
    entry!("wizard.reset_target", "Destino del reset", "Reset target"),
    entry!(
        "wizard.reset_target_help",
        "Commit, rama o referencia: HEAD~1, main, a1b2c3d…",
        "Commit, branch or reference: HEAD~1, main, a1b2c3d…"
    ),
    entry!("wizard.reset_kind", "Tipo de reset", "Reset type"),
    entry!("wizard.reset_destructive", "destructivo", "destructive"),
    entry!("wizard.reset_to", " a ", " to "),
    entry!(
        "wizard.reset_current_branch",
        "rama actual: ",
        "current branch: "
    ),
    entry!(
        "wizard.reset_hard_warning",
        "El modo Hard descarta los cambios sin commit.",
        "Reset --hard discards uncommitted changes."
    ),
    entry!(
        "wizard.reset_hard_warning_hint",
        " Los cambios del índice y del árbol de trabajo no se pueden recuperar. Escribe el nombre de la rama actual para confirmar.",
        " Index and working-tree changes cannot be recovered. Type the current branch name to confirm."
    ),
    entry!(
        "wizard.reset_hard_confirm",
        "Escribe \"{branch}\" para confirmar",
        "Type \"{branch}\" to confirm"
    ),
    entry!(
        "wizard.reset_hard_confirm_aria",
        "Confirmación del reset hard",
        "Hard reset confirmation"
    ),
    entry!("wizard.reset_do", "Hacer reset", "Reset"),
    entry!(
        "wizard.reset_hard_do",
        "Descartar cambios y hacer reset",
        "Discard changes and reset"
    ),
    entry!(
        "wizard.reset_resolving",
        "Resolviendo el destino…",
        "Resolving the target…"
    ),
    entry!(
        "wizard.reset_effects",
        "Qué pasa con cada tipo de reset",
        "What each reset type does"
    ),
    entry!("wizard.reset_area", "Zona", "Area"),
    entry!(
        "wizard.reset_leaving_one",
        "{n} commit sale de la rama",
        "{n} commit leaves the branch"
    ),
    entry!(
        "wizard.reset_leaving_many",
        "{n} commits salen de la rama",
        "{n} commits leave the branch"
    ),
    entry!(
        "wizard.reset_leaving_none",
        "Ningún commit sale de la rama.",
        "No commit leaves the branch."
    ),
    entry!(
        "wizard.reset_leaving_staged",
        "Sus cambios quedan preparados.",
        "Their changes stay staged."
    ),
    entry!(
        "wizard.reset_leaving_unstaged",
        "Sus cambios quedan sin preparar en el árbol de trabajo.",
        "Their changes stay unstaged in the working tree."
    ),
    entry!(
        "wizard.reset_leaving_discarded",
        "Sus cambios desaparecen del árbol de trabajo; los commits siguen en Reflog.",
        "Their changes leave the working tree; the commits stay in Reflog."
    ),
    entry!(
        "wizard.reset_entering_one",
        "{n} commit entra en la rama",
        "{n} commit enters the branch"
    ),
    entry!(
        "wizard.reset_entering_many",
        "{n} commits entran en la rama",
        "{n} commits enter the branch"
    ),
    entry!(
        "wizard.reset_lost_one",
        "Se pierde {n} cambio sin commit",
        "{n} uncommitted change is lost"
    ),
    entry!(
        "wizard.reset_lost_many",
        "Se pierden {n} cambios sin commit",
        "{n} uncommitted changes are lost"
    ),
    entry!(
        "wizard.reset_lost_none",
        "No hay cambios sin commit: no se pierde nada del árbol de trabajo.",
        "No uncommitted changes: nothing in the working tree is lost."
    ),
    entry!(
        "wizard.reset_lost_hint",
        "Los archivos nuevos sin seguimiento no se tocan.",
        "New untracked files are not touched."
    ),
    entry!(
        "wizard.reset_reflog_hint",
        "Podrás deshacerlo desde Reflog: HEAD vuelve a {head}.",
        "You can undo it from Reflog: HEAD goes back to {head}."
    ),
    entry!(
        "wizard.reset_same_as_head",
        "El destino ya es HEAD: no sale ningún commit.",
        "The target is already HEAD: no commit leaves."
    ),
    entry!(
        "wizard.reset_in_progress",
        "Hay una operación en curso (fusión, rebase…). Contínuala o abórtala antes del reset.",
        "An operation is in progress (merge, rebase…). Continue or abort it before resetting."
    ),
    // ─────────── Wizards: optimizar ───────────
    entry!(
        "wizard.optimize_done",
        "Repositorio optimizado",
        "Repository optimized"
    ),
    entry!(
        "wizard.optimize_measure_failed",
        "La optimización terminó, pero no se pudo medir el resultado: {error}",
        "Optimization finished, but the result could not be measured: {error}"
    ),
    entry!(
        "wizard.optimize_read_failed",
        "No se pudo leer el tamaño del repositorio: ",
        "Could not read the repository size: "
    ),
    entry!(
        "wizard.optimize_loading",
        "Calculando tamaño actual…",
        "Computing current size…"
    ),
    entry!(
        "wizard.optimize_current",
        "tamaño actual del repositorio",
        "current repository size"
    ),
    entry!("wizard.optimize_loose", "Objetos sueltos", "Loose objects"),
    entry!("wizard.optimize_packed", "Empaquetados", "Packed"),
    entry!("wizard.optimize_recoverable", "Recuperables", "Recoverable"),
    entry!(
        "wizard.optimize_explain",
        "git gc consolida los objetos sueltos en packs y elimina los que ya no se usan. No borra commits alcanzables ni toca tus archivos de trabajo.",
        "git gc consolidates loose objects into packs and removes unused ones. It does not delete reachable commits or touch your working files."
    ),
    entry!(
        "wizard.optimize_aggressive",
        "Modo avanzado (--aggressive): reempaqueta con ventanas mayores; tarda más pero puede ahorrar más",
        "Advanced mode (--aggressive): repacks with larger windows; slower but can save more"
    ),
    entry!(
        "wizard.optimize_running",
        "Optimizando el repositorio…",
        "Optimizing the repository…"
    ),
    entry!(
        "wizard.optimize_packed_result",
        "Objetos empaquetados: ",
        "Packed objects: "
    ),
    entry!(
        "wizard.optimize_loose_result",
        "Objetos sueltos restantes: ",
        "Remaining loose objects: "
    ),
    entry!(
        "wizard.optimize_final_size",
        "Tamaño final: ",
        "Final size: "
    ),
    entry!("wizard.optimize_log", "Registro del proceso", "Process log"),
    entry!(
        "wizard.optimize_cancel",
        "Cancelar optimización",
        "Cancel optimization"
    ),
    entry!("wizard.optimize_retry", "Volver a intentar", "Try again"),
    // ─────────── Wizards: merge ───────────
    entry!(
        "wizard.merge_ff_only",
        "Solo avance rápido (--ff-only)",
        "Fast-forward only (--ff-only)"
    ),
    entry!(
        "wizard.merge_no_ff",
        "Crear commit de fusión (--no-ff)",
        "Create merge commit (--no-ff)"
    ),
    entry!(
        "wizard.merge_squash",
        "Aplanar en un commit (--squash)",
        "Squash into one commit (--squash)"
    ),
    entry!(
        "wizard.merge_ff_help",
        "Si la rama destino no puede avanzar en línea recta, git rechaza la fusión. Historial lineal.",
        "If the target branch cannot advance in a straight line, git rejects the merge. Linear history."
    ),
    entry!(
        "wizard.merge_no_ff_help",
        "Crea siempre un commit de fusión, aunque el avance rápido sea posible.",
        "Always create a merge commit, even when fast-forward is possible."
    ),
    entry!(
        "wizard.merge_squash_help",
        "Junta los commits del origen en un único cambio sin commit; revisa y confirma tú.",
        "Combine source commits into one uncommitted change; review and confirm yourself."
    ),
    entry!("wizard.remote_suffix", " (remoto)", " (remote)"),
    entry!("wizard.tag_suffix", " (tag)", " (tag)"),
    entry!(
        "wizard.merge_conflicts",
        "Fusión de {source} con conflictos",
        "Merge of {source} with conflicts"
    ),
    entry!(
        "wizard.merge_failed",
        "No se pudo fusionar",
        "Could not merge"
    ),
    entry!("wizard.merge_source", "Rama de origen", "Source branch"),
    entry!("wizard.merge_target", "Rama de destino", "Target branch"),
    entry!(
        "wizard.choose_branch",
        "Elige una rama…",
        "Choose a branch…"
    ),
    entry!(
        "wizard.merge_same",
        "El origen y el destino deben ser ramas distintas.",
        "Source and target must be different branches."
    ),
    entry!(
        "wizard.merge_switch_hint",
        "Si el destino no es la rama actual, Arka comprueba que no tengas cambios sin commit antes de cambiar.",
        "If the target is not the current branch, Arka checks for uncommitted changes before switching."
    ),
    entry!(
        "wizard.merge_strategy",
        "Estrategia de fusión",
        "Merge strategy"
    ),
    entry!(
        "wizard.merge_preview_loading",
        "Calculando la previsualización…",
        "Computing preview…"
    ),
    entry!(
        "wizard.merge_up_to_date",
        "El destino ya contiene todos los commits del origen: no hay nada que integrar.",
        "The target already contains every source commit: nothing to integrate."
    ),
    entry!(
        "wizard.merge_no_new",
        "No hay commits nuevos que integrar: el destino ya contiene el origen.",
        "No new commits to integrate: the target already contains the source."
    ),
    entry!(
        "wizard.merge_commits",
        "Commits que entran ",
        "Commits included "
    ),
    entry!(
        "wizard.merge_conflicts_expected_one",
        "Conflictos previstos en {n} archivo",
        "Conflicts expected in {n} file"
    ),
    entry!(
        "wizard.merge_conflicts_expected_many",
        "Conflictos previstos en {n} archivos",
        "Conflicts expected in {n} files"
    ),
    entry!(
        "wizard.merge_continue_hint",
        "Puedes continuar: la fusión quedará en curso para resolverlos.",
        "You can continue: the merge stays in progress so you can resolve them."
    ),
    entry!(
        "wizard.merge_ff_possible",
        "Avance rápido posible: el destino puede avanzar sin commit de fusión.",
        "Fast-forward possible: the target can advance without a merge commit."
    ),
    entry!("wizard.merge_do", "Fusionar", "Merge"),
    // ─────────── Wizards: force push ───────────
    entry!(
        "wizard.force_push_done",
        "Publicación forzada en {remote}/{branch}",
        "Force push with lease to {remote}/{branch}"
    ),
    entry!(
        "wizard.force_push_done_hint",
        "El remoto se actualizó cuando aún estaba en el commit esperado.",
        "The remote was updated while still at the expected commit."
    ),
    entry!(
        "wizard.force_push_loading",
        "Actualizando el remoto y calculando qué se perdería…",
        "Updating the remote and computing what would be lost…"
    ),
    entry!(
        "wizard.force_push_prepare_failed",
        "No se pudo preparar la publicación forzada.",
        "Could not prepare the force push."
    ),
    entry!(
        "wizard.force_push_no_need",
        "No hace falta forzar.",
        "No need to force."
    ),
    entry!(
        "wizard.force_push_no_need_hint",
        " El remoto está detrás de tu rama: publicar de forma normal subirá tus commits sin sobrescribir nada.",
        " The remote is behind your branch: a normal push publishes your commits without overwriting anything."
    ),
    entry!(
        "wizard.force_push_lost_unreadable",
        "No se pudieron leer los commits del remoto que se perderían. Revisa el hash remoto antes de continuar.",
        "Could not read the remote commits that would be lost. Check the remote hash before continuing."
    ),
    entry!(
        "wizard.force_push_lost",
        "Commits del remoto que se perderían ",
        "Remote commits that would be lost "
    ),
    entry!("wizard.force_push_local", "Commit local", "Local commit"),
    entry!(
        "wizard.force_push_remote",
        "Commit remoto actual",
        "Current remote commit"
    ),
    entry!("wizard.force_push_missing", "no existe", "does not exist"),
    entry!(
        "wizard.force_push_rewrite",
        "Forzar la publicación reescribe la historia del remoto.",
        "A force push rewrites the remote history."
    ),
    entry!(
        "wizard.force_push_rewrite_hint",
        " Los commits remotos de la lista desaparecerán de esa rama para quien no los tenga.",
        " The listed remote commits disappear from that branch for anyone who does not have them."
    ),
    entry!("wizard.force_push_lease", "Solo con lease.", "Lease only."),
    entry!(
        "wizard.force_push_moved",
        "El remoto cambió desde tu revisión.",
        "The remote changed since your review."
    ),
    entry!(
        "wizard.force_push_moved_hint",
        " No se ha sobrescrito nada. Revisa los commits que se perderían ahora y vuelve a confirmar.",
        " Nothing was overwritten. Review the commits that would be lost now and confirm again."
    ),
    entry!(
        "wizard.force_push_lease_hint",
        " Arka usará --force-with-lease con el hash remoto actual. Si alguien sube algo entre la previsualización y la confirmación, git abortará sin sobrescribir nada.",
        " Arka uses --force-with-lease with the current remote hash. If someone pushes between preview and confirmation, git aborts without overwriting anything."
    ),
    entry!(
        "wizard.force_push_final",
        "Última confirmación.",
        "Final confirmation."
    ),
    entry!("wizard.force_push_final_prefix", " Escribe ", " Type "),
    entry!(
        "wizard.force_push_final_suffix",
        " para habilitar el botón. El lease protege de un remoto que haya cambiado, pero no de perder commits que conozcas.",
        " to enable the button. The lease protects against a changed remote, but not against losing commits you know about."
    ),
    entry!(
        "wizard.force_push_confirm",
        "Escribe \"force\" para confirmar",
        "Type \"force\" to confirm"
    ),
    entry!(
        "wizard.force_push_confirm_aria",
        "Confirmación de la publicación forzada",
        "Force push confirmation"
    ),
    entry!(
        "wizard.force_push_progress",
        "Progreso de la publicación forzada",
        "Force push progress"
    ),
    entry!(
        "wizard.force_push_cancel",
        "Cancelar la publicación forzada",
        "Cancel force push"
    ),
    entry!("wizard.retry", "Reintentar", "Retry"),
    // ─────────── Wizards: clonar ───────────
    entry!(
        "wizard.clone_done",
        "Repositorio clonado",
        "Repository cloned"
    ),
    entry!("wizard.clone_pick", "Carpeta destino", "Destination folder"),
    entry!("wizard.clone_url", "URL del repositorio", "Repository URL"),
    entry!("wizard.clone_url_invalid", "URL no válida", "Invalid URL"),
    entry!("wizard.clone_url_valid", "URL válida", "Valid URL"),
    entry!(
        "wizard.clone_url_help",
        "HTTPS (https://github.com/usuario/repo.git) o SSH (git@github.com:usuario/repo.git)",
        "HTTPS (https://github.com/user/repo.git) or SSH (git@github.com:user/repo.git)"
    ),
    entry!(
        "wizard.clone_folder",
        "Carpeta donde guardarlo",
        "Folder to save it in"
    ),
    entry!(
        "wizard.clone_folder_placeholder",
        "/Users/tu/proyectos",
        "/Users/you/projects"
    ),
    entry!("wizard.choose", "Elegir…", "Choose…"),
    entry!("wizard.clone_name", "Nombre de la carpeta", "Folder name"),
    entry!("wizard.advanced", "Opciones avanzadas", "Advanced options"),
    entry!(
        "wizard.clone_branch",
        "Rama concreta (opcional)",
        "Specific branch (optional)"
    ),
    entry!(
        "wizard.clone_shallow",
        "Clonado superficial (solo el último commit, más rápido)",
        "Shallow clone (last commit only, faster)"
    ),
    entry!("wizard.clone_cancel", "Cancelar clonado", "Cancel clone"),
    // ─────────── Wizards: IA ───────────
    entry!(
        "wizard.ai_save_failed",
        "No se pudo guardar la clave",
        "Could not save the key"
    ),
    entry!(
        "wizard.ai_models_failed",
        "No se pudo cargar la lista de modelos; escribe el identificador a mano",
        "Could not load the model list; type the identifier manually"
    ),
    entry!(
        "wizard.ai_connection_ok",
        "Conexión correcta en {ms} ms",
        "Connection successful in {ms} ms"
    ),
    entry!("wizard.ai_key_help", "Consíguela en ", "Get it at "),
    entry!(
        "wizard.ai_key_help_suffix",
        ". Se guarda cifrada en el llavero de tu sistema y nunca se muestra.",
        ". It is stored encrypted in your system keychain and never displayed."
    ),
    entry!(
        "wizard.ai_key_label",
        "Clave API de {provider}",
        "{provider} API key"
    ),
    entry!(
        "wizard.ai_key_prefix",
        "Las claves de {provider} empiezan por \"{prefix}\"",
        "{provider} keys start with \"{prefix}\""
    ),
    entry!(
        "wizard.ai_key_saved_placeholder",
        "•••••••• (ya guardada, déjalo vacío para mantenerla)",
        "•••••••• (already saved, leave empty to keep it)"
    ),
    entry!(
        "wizard.ai_privacy",
        "Arka solo envía datos a la IA cuando tú lo pides (por ejemplo, al pulsar «Generar con IA»). Los archivos sensibles como ",
        "Arka only sends data to the AI when you ask it to (for example, when pressing “Generate with AI”). Sensitive files such as "
    ),
    entry!(
        "wizard.ai_privacy_suffix",
        " o claves privadas se excluyen siempre.",
        " or private keys are always excluded."
    ),
    entry!(
        "wizard.ai_models_one",
        "{n} modelo disponible",
        "{n} model available"
    ),
    entry!(
        "wizard.ai_models_many",
        "{n} modelos disponibles",
        "{n} models available"
    ),
    entry!(
        "wizard.ai_model_placeholder",
        "Escribe el identificador del modelo",
        "Type the model identifier"
    ),
    entry!(
        "wizard.ai_model_search",
        "Buscar modelo… (claude, gpt, gemini, llama)",
        "Search model… (claude, gpt, gemini, llama)"
    ),
    entry!(
        "wizard.ai_testing",
        "Probando conexión con ",
        "Testing connection to "
    ),
    entry!(
        "wizard.ai_connected",
        "IA conectada: {provider}",
        "AI connected: {provider}"
    ),
    entry!("wizard.ai_configured", "configurado", "configured"),
    // ─────────── Componentes ───────────
    entry!(
        "changed_files.tools_aria",
        "Herramientas del árbol de archivos",
        "File tree tools"
    ),
    entry!(
        "changed_files.filter_placeholder",
        "Filtrar archivos…",
        "Filter files…"
    ),
    entry!(
        "changed_files.filter_aria",
        "Filtrar archivos por ruta",
        "Filter files by path"
    ),
    entry!(
        "changed_files.expand_all",
        "Expandir todas las carpetas",
        "Expand all folders"
    ),
    entry!(
        "changed_files.collapse_all",
        "Contraer todas las carpetas",
        "Collapse all folders"
    ),
    entry!("changed_files.no_files", "Sin archivos", "No files"),
    entry!(
        "changed_files.no_match",
        "Ningún archivo coincide con el filtro",
        "No file matches the filter"
    ),
    entry!(
        "changed_files.tree_aria",
        "Archivos cambiados",
        "Changed files"
    ),
    entry!(
        "changed_files.tree_help",
        "Árbol de archivos. Usa las flechas para moverte, izquierda y derecha para plegar o desplegar carpetas, Enter para abrir el diff y Espacio para preparar o quitar el archivo.",
        "File tree. Use the arrows to move, left and right to collapse or expand folders, Enter to open the diff and Space to stage or unstage the file."
    ),
    entry!(
        "changed_files.pending_aria",
        "Cambios pendientes",
        "Pending changes"
    ),
    entry!(
        "changed_files.pending_title",
        "Cambios pendientes",
        "Pending changes"
    ),
    entry!(
        "changed_files.no_pending",
        "No hay cambios pendientes",
        "No pending changes"
    ),
    entry!("changed_files.prepare_all", "Preparar todo", "Stage all"),
    entry!("changed_files.unstage_all", "Quitar todo", "Unstage all"),
    entry!("changed_files.discard_all", "Descartar todo", "Discard all"),
    entry!(
        "changed_files.actions_aria",
        "Acciones para {path}",
        "Actions for {path}"
    ),
    entry!("changed_files.view_diff", "Ver diff", "View diff"),
    entry!("changed_files.copy_path", "Copiar ruta", "Copy path"),
    entry!("changed_files.path_copied", "Ruta copiada", "Path copied"),
    entry!(
        "conflict.toolbar",
        "Resolución de conflictos",
        "Conflict resolution"
    ),
    entry!(
        "conflict.mark_resolved",
        "Marcar como resuelto",
        "Mark as resolved"
    ),
    // ─────────── F-07.6 Conflict Wizard ───────────
    entry!(
        "conflict_wizard.open",
        "Resolver conflictos…",
        "Resolve conflicts…"
    ),
    entry!(
        "conflict_wizard.open_hint",
        "Abrir el asistente que guía la resolución paso a paso",
        "Open the wizard that guides you step by step"
    ),
    entry!(
        "conflict_wizard.title",
        "Resolver conflictos",
        "Resolve conflicts"
    ),
    entry!("conflict_wizard.step_summary", "Resumen", "Summary"),
    entry!("conflict_wizard.step_files", "Archivos", "Files"),
    entry!("conflict_wizard.step_review", "Revisión", "Review"),
    entry!("conflict_wizard.step_finish", "Continuar", "Continue"),
    entry!(
        "conflict_wizard.start",
        "Empezar a resolver →",
        "Start resolving →"
    ),
    entry!(
        "conflict_wizard.loading",
        "Leyendo la operación en curso…",
        "Reading the operation in progress…"
    ),
    entry!(
        "conflict_wizard.progress",
        "{done} de {total} resueltos",
        "{done} of {total} resolved"
    ),
    entry!(
        "conflict_wizard.applying",
        "Aplicando el commit:",
        "Applying commit:"
    ),
    entry!(
        "conflict_wizard.rebase_swapped",
        "En un rebase «nuestro» y «suyo» están al revés: «nuestro» es la base nueva y «suyo» es tu commit, que se está reaplicando encima.",
        "In a rebase “ours” and “theirs” are swapped: “ours” is the new base and “theirs” is your own commit being replayed on top."
    ),
    entry!(
        "conflict_wizard.files_one",
        "{n} archivo en conflicto",
        "{n} conflicted file"
    ),
    entry!(
        "conflict_wizard.files_many",
        "{n} archivos en conflicto",
        "{n} conflicted files"
    ),
    entry!(
        "conflict_wizard.options",
        "Qué puedes hacer",
        "What you can do"
    ),
    entry!(
        "conflict_wizard.option_resolve",
        "Resolver cada archivo, revisarlo y marcarlo; después continuar la operación.",
        "Resolve each file, review it and mark it; then continue the operation."
    ),
    entry!(
        "conflict_wizard.option_abort",
        "Abortar y volver al estado anterior a la operación.",
        "Abort and go back to the state before the operation."
    ),
    entry!(
        "conflict_wizard.option_skip",
        "Saltar este commit y seguir con el siguiente (sus cambios se pierden).",
        "Skip this commit and go on with the next one (its changes are dropped)."
    ),
    entry!(
        "conflict_wizard.skip_commit",
        "Saltar este commit",
        "Skip this commit"
    ),
    entry!(
        "conflict_wizard.no_pending",
        "No quedan archivos en conflicto. Pasa a la revisión.",
        "No conflicted files left. Go on to the review."
    ),
    entry!(
        "conflict_wizard.ready",
        "Listo para revisar",
        "Ready for review"
    ),
    entry!(
        "conflict_wizard.next_file",
        "Siguiente archivo",
        "Next file"
    ),
    entry!(
        "conflict_wizard.all_marked",
        "Todos los archivos están marcados como resueltos.",
        "All files are marked as resolved."
    ),
    entry!("conflict_wizard.edit_file", "Editar", "Edit"),
    entry!(
        "conflict_wizard.review_hint",
        "Revisa el resultado final de cada archivo frente a HEAD antes de marcarlo (git add).",
        "Review each file's final result against HEAD before marking it (git add)."
    ),
    entry!(
        "conflict_wizard.marked_one",
        "{n} archivo resuelto y marcado.",
        "{n} file resolved and marked."
    ),
    entry!(
        "conflict_wizard.marked_many",
        "{n} archivos resueltos y marcados.",
        "{n} files resolved and marked."
    ),
    entry!(
        "conflict_wizard.finish_step",
        "Vas por el {step}. Si el siguiente commit vuelve a chocar, el asistente seguirá con él.",
        "You are at {step}. If the next commit conflicts again, the wizard carries on with it."
    ),
    entry!(
        "conflict_wizard.finish_hint",
        "Al continuar, git crea el commit con las resoluciones marcadas.",
        "When you continue, git creates the commit with the marked resolutions."
    ),
    entry!(
        "conflict_wizard.finish_hint_stash",
        "No hay ninguna operación que continuar: los cambios ya están en el árbol de trabajo.",
        "There is no operation to continue: the changes are already in the working tree."
    ),
    entry!(
        "conflict_wizard.abort_title",
        "¿Abortar el {name}?",
        "Abort the {name}?"
    ),
    entry!(
        "conflict_wizard.abort_back",
        "El repositorio vuelve al estado anterior a la operación (rama {branch}).",
        "The repository goes back to the state before the operation (branch {branch})."
    ),
    entry!(
        "conflict_wizard.abort_discard",
        "Se descartan las resoluciones · archivos marcados: {done} · pendientes: {pending}.",
        "Resolutions are discarded: {done} marked file(s) and {pending} pending."
    ),
    entry!("conflict_wizard.abort_do", "Abortar {name}", "Abort {name}"),
    entry!(
        "conflict_wizard.abort_open",
        "Abortar {name}…",
        "Abort {name}…"
    ),
    entry!(
        "conflict_wizard.aborted",
        "Operación abortada",
        "Operation aborted"
    ),
    entry!(
        "conflict_wizard.next_commit",
        "El siguiente commit también tiene conflictos",
        "The next commit has conflicts too"
    ),
    entry!(
        "conflict_wizard.continue_merge",
        "Continuar fusión",
        "Continue merge"
    ),
    entry!(
        "conflict_wizard.continue_rebase",
        "Continuar rebase",
        "Continue rebase"
    ),
    entry!(
        "conflict_wizard.continue_cherry_pick",
        "Continuar cherry-pick",
        "Continue cherry-pick"
    ),
    entry!(
        "conflict_wizard.continue_revert",
        "Continuar revert",
        "Continue revert"
    ),
    entry!("conflict_wizard.continue_am", "Continuar am", "Continue am"),
    entry!("conflict_wizard.finish", "Terminar", "Finish"),
    entry!(
        "conflict_wizard.ours_merge",
        "Tu rama actual, la que recibe la fusión.",
        "Your current branch, the one receiving the merge."
    ),
    entry!(
        "conflict_wizard.theirs_merge",
        "La rama que estás fusionando.",
        "The branch you are merging in."
    ),
    entry!(
        "conflict_wizard.ours_rebase",
        "La base nueva sobre la que se reaplican tus commits.",
        "The new base your commits are replayed onto."
    ),
    entry!(
        "conflict_wizard.theirs_rebase",
        "Tu commit, que se está reaplicando.",
        "Your commit, being replayed."
    ),
    entry!(
        "conflict_wizard.ours_branch",
        "Tu rama actual.",
        "Your current branch."
    ),
    entry!(
        "conflict_wizard.theirs_cherry_pick",
        "El commit que estás copiando.",
        "The commit you are copying."
    ),
    entry!(
        "conflict_wizard.theirs_revert",
        "El inverso del commit que estás deshaciendo.",
        "The inverse of the commit you are undoing."
    ),
    entry!(
        "conflict_wizard.theirs_am",
        "El parche que se está aplicando.",
        "The patch being applied."
    ),
    entry!(
        "conflict_wizard.theirs_stash",
        "Los cambios guardados en el stash.",
        "The changes saved in the stash."
    ),
    entry!("conflict.blocks_one", "{n} bloque", "{n} block"),
    entry!("conflict.blocks_many", "{n} bloques", "{n} blocks"),
    entry!(
        "conflict.previous",
        "Conflicto anterior",
        "Previous conflict"
    ),
    entry!("conflict.next", "Conflicto siguiente", "Next conflict"),
    entry!("conflict.none", "Sin bloques", "No blocks"),
    entry!(
        "conflict.block_of",
        "Bloque {n} de {total}",
        "Block {n} of {total}"
    ),
    entry!("conflict.resolve_ai", "Resolver con IA", "Resolve with AI"),
    entry!(
        "conflict.resolve_file_ai",
        "Resolver el archivo completo con IA",
        "Resolve the whole file with AI"
    ),
    entry!(
        "conflict.resolve_file_ai_hint",
        "Propuesta para todo el archivo (nunca se aplica sola)",
        "Proposal for the whole file (never applied by itself)"
    ),
    entry!("conflict.save", "Guardar resolución", "Save resolution"),
    entry!(
        "conflict.save_aria",
        "Guardar la resolución de los bloques editados",
        "Save the resolution of edited blocks"
    ),
    entry!(
        "conflict.save_hint",
        "Escribe solo los bloques resueltos; el resto conserva sus marcadores",
        "Writes only resolved blocks; the rest keeps its markers"
    ),
    entry!(
        "conflict.mark_resolved_aria",
        "Marcar el archivo como resuelto con git add",
        "Mark the file as resolved with git add"
    ),
    entry!(
        "conflict.markers_remain",
        "Aún quedan marcadores <<<<<<< / ======= / >>>>>>> (o |||||||). Resuelve todos los bloques antes de marcarlo.",
        "Markers <<<<<<< / ======= / >>>>>>> (or |||||||) remain. Resolve every block before marking it."
    ),
    entry!(
        "conflict.add_to_index",
        "Añade el archivo al índice con git add",
        "Add the file to the index with git add"
    ),
    entry!(
        "conflict.still_markers",
        "Este archivo todavía tiene marcadores de conflicto.",
        "This file still has conflict markers."
    ),
    entry!(
        "conflict.still_markers_hint",
        "«Marcar como resuelto» seguirá deshabilitado hasta que guardes una resolución sin marcadores.",
        "“Mark as resolved” stays disabled until you save a resolution without markers."
    ),
    entry!(
        "conflict.ai_writing",
        "La IA está escribiendo la propuesta…",
        "The AI is writing the proposal…"
    ),
    entry!("conflict.proposal", "Propuesta de IA", "AI proposal"),
    entry!("conflict.whole_file", "archivo completo", "whole file"),
    entry!("conflict.block", "bloque {n}", "block {n}"),
    entry!("conflict.discard", "Descartar", "Discard"),
    entry!("conflict.block_resolved", "Resuelto", "Resolved"),
    entry!("conflict.block_pending", "Pendiente", "Pending"),
    entry!(
        "conflict.confidence_high",
        "Confianza alta",
        "High confidence"
    ),
    entry!(
        "conflict.confidence_medium",
        "Confianza media",
        "Medium confidence"
    ),
    entry!(
        "conflict.confidence_low",
        "Confianza baja: revisa con cuidado",
        "Low confidence: review carefully"
    ),
    entry!("ui.progress", "Progreso", "Progress"),
    entry!("palette.search", "Buscar comandos", "Search commands"),
    entry!("palette.title", "Paleta de comandos", "Command palette"),
    entry!(
        "palette.placeholder",
        "Busca un comando, una rama, un commit o un archivo…",
        "Search for a command, branch, commit or file…"
    ),
    entry!("palette.close", "Cerrar la paleta", "Close the palette"),
    entry!("palette.close_hint", "Cerrar (Esc)", "Close (Esc)"),
    entry!(
        "palette.available",
        "Comandos disponibles",
        "Available commands"
    ),
    entry!(
        "palette.empty_hint",
        "Prueba con otro nombre, un sinónimo o una sección.",
        "Try another name, a synonym or a section."
    ),
    entry!("palette.navigate", "navegar", "navigate"),
    entry!("palette.run", "ejecutar", "run"),
    entry!("palette.close_keys", "cerrar", "close"),
    entry!(
        "palette.theme_failed",
        "No se pudo cambiar el tema",
        "Could not change the theme"
    ),
    entry!("palette.theme_changed", "Tema {theme}", "Theme {theme}"),
    entry!("palette.results_one", "{n} resultado", "{n} result"),
    entry!("palette.results_many", "{n} resultados", "{n} results"),
    entry!(
        "shortcuts.note",
        "Se desactivan mientras escribes en un campo, salvo ",
        "They are disabled while typing in a field, except "
    ),
    entry!(
        "shortcuts.note_suffix",
        ", que siempre abre o cierra la paleta.",
        ", which always opens or closes the palette."
    ),
    entry!(
        "shortcuts.hint",
        "También puedes abrir la paleta y buscar cualquier acción sin recordar el atajo.",
        "You can also open the palette and search any action without remembering the shortcut."
    ),
    entry!("palette.empty_title", "Sin resultados", "No results"),
    entry!("shortcuts.title", "Atajos de teclado", "Keyboard shortcuts"),
    entry!("shortcuts.group_general", "General", "General"),
    entry!("shortcuts.group_navigation", "Navegación", "Navigation"),
    entry!("shortcuts.group_views", "Vistas", "Views"),
    entry!("shortcuts.group_repository", "Repositorio", "Repository"),
    entry!("shortcuts.group_graph", "Grafo", "Graph"),
    entry!("shortcuts.fetch", "Traer del remoto", "Fetch from remote"),
    entry!(
        "shortcuts.pull",
        "Actualizar desde el remoto",
        "Pull from remote"
    ),
    entry!("shortcuts.push", "Publicar en el remoto", "Push to remote"),
    entry!("shortcuts.key_space", "Espacio", "Space"),
    entry!(
        "shortcuts.graph_move",
        "Ir al commit anterior o siguiente",
        "Go to the previous or next commit"
    ),
    entry!(
        "shortcuts.graph_ends",
        "Ir al primer o al último commit",
        "Go to the first or last commit"
    ),
    entry!(
        "shortcuts.graph_open",
        "Abrir el detalle del commit (fijarlo en el inmersivo)",
        "Open the commit detail (pin it in immersive mode)"
    ),
    entry!(
        "shortcuts.graph_parents",
        "Inmersivo: ir al hijo o al segundo padre",
        "Immersive: go to the child or the second parent"
    ),
    entry!(
        "shortcuts.graph_lines",
        "Inmersivo: saltar a la línea siguiente o anterior",
        "Immersive: jump to the next or previous line"
    ),
    entry!(
        "shortcuts.graph_zoom",
        "Inmersivo: acercar o alejar",
        "Immersive: zoom in or out"
    ),
    entry!(
        "shortcuts.graph_fit",
        "Inmersivo: encajar todo el mapa",
        "Immersive: fit the whole map"
    ),
    entry!(
        "shortcuts.graph_fullscreen",
        "Inmersivo: pantalla completa",
        "Immersive: full screen"
    ),
    entry!(
        "shortcuts.graph_search",
        "Inmersivo: buscar commits",
        "Immersive: search commits"
    ),
    entry!(
        "shortcuts.graph_close",
        "Inmersivo: soltar la selección o cerrar",
        "Immersive: release the selection or close"
    ),
    entry!("shortcuts.palette", "Paleta de comandos", "Command palette"),
    entry!(
        "shortcuts.help",
        "Ayuda de atajos de teclado",
        "Keyboard shortcut help"
    ),
    entry!("shortcuts.settings", "Abrir ajustes", "Open settings"),
    entry!(
        "shortcuts.terminal",
        "Mostrar u ocultar la terminal",
        "Show or hide the terminal"
    ),
    entry!(
        "shortcuts.assistant",
        "Mostrar u ocultar el asistente",
        "Show or hide the assistant"
    ),
    entry!(
        "shortcuts.commit",
        "Crear commit (con el foco en el formulario)",
        "Create commit (with focus in the form)"
    ),
    entry!("shortcuts.view_history", "Vista Historial", "History view"),
    entry!("shortcuts.view_changes", "Vista Cambios", "Changes view"),
    entry!(
        "shortcuts.view_activity",
        "Vista Actividad",
        "Activity view"
    ),
    entry!("shortcuts.view_github", "Vista GitHub", "GitHub view"),
    entry!("shortcuts.view_health", "Vista Salud", "Health view"),
    entry!(
        "shortcuts.graph_focus",
        "Grafo inmersivo (en Historial)",
        "Immersive graph (in History)"
    ),
    entry!("terminal.title", "Terminal", "Terminal"),
    entry!(
        "terminal.closed_one",
        "Se ha cerrado 1 terminal",
        "1 terminal closed"
    ),
    entry!(
        "terminal.closed_many",
        "Se han cerrado {n} terminales",
        "{n} terminals closed"
    ),
    entry!(
        "terminal.open_failed",
        "No se pudo abrir la terminal",
        "Could not open the terminal"
    ),
    entry!(
        "terminal.system_opened",
        "Abierto en la terminal del sistema",
        "Opened in the system terminal"
    ),
    entry!(
        "terminal.system_failed",
        "No se pudo abrir la terminal del sistema",
        "Could not open the system terminal"
    ),
    entry!(
        "terminal.title_hint",
        "Terminal (Ctrl/Cmd+J)",
        "Terminal (Ctrl/Cmd+J)"
    ),
    entry!(
        "terminal.tabs_aria",
        "Terminales del worktree",
        "Worktree terminals"
    ),
    entry!("terminal.exited", "El shell terminó", "The shell exited"),
    entry!(
        "terminal.active_worktree",
        "Worktree activo",
        "Active worktree"
    ),
    entry!(
        "terminal.show_all_hint",
        "Ver terminales de todos los worktrees",
        "Show terminals from all worktrees"
    ),
    entry!("terminal.show_all", "Mostrar todas", "Show all"),
    entry!(
        "terminal.open_here",
        "Abrir terminal en el worktree activo",
        "Open terminal in the active worktree"
    ),
    entry!(
        "terminal.open_system",
        "Abrir en la terminal del sistema",
        "Open in the system terminal"
    ),
    entry!(
        "terminal.collapse_hint",
        "Plegar terminal (Ctrl/Cmd+J)",
        "Collapse terminal (Ctrl/Cmd+J)"
    ),
    entry!("terminal.collapse", "Plegar terminal", "Collapse terminal"),
    entry!(
        "terminal.none",
        "No hay terminales abiertas. Pulsa ",
        "No terminals open. Press "
    ),
    entry!("audit.title", "Auditoría de comandos", "Command audit"),
    entry!("audit.cleared", "Auditoría vaciada", "Audit cleared"),
    entry!(
        "audit.clear_failed",
        "No se pudo vaciar la auditoría",
        "Could not clear the audit"
    ),
    entry!(
        "audit.filter_origin",
        "Filtrar por origen",
        "Filter by origin"
    ),
    entry!("audit.all", "Todo", "All"),
    entry!(
        "audit.filter_placeholder",
        "Filtrar comandos…",
        "Filter commands…"
    ),
    entry!(
        "audit.filter_text",
        "Filtrar comandos por texto",
        "Filter commands by text"
    ),
    entry!("audit.refresh", "Recargar auditoría", "Refresh audit"),
    entry!(
        "audit.clear_log",
        "Limpiar registro de auditoría",
        "Clear audit log"
    ),
    entry!("audit.clear", "Limpiar registro", "Clear log"),
    entry!("audit.collapse", "Plegar auditoría", "Collapse audit"),
    entry!("audit.loading", "Cargando auditoría…", "Loading audit…"),
    entry!(
        "audit.load_failed",
        "No se pudo leer la auditoría",
        "Could not read the audit"
    ),
    entry!(
        "audit.empty_title",
        "Aquí verás los comandos git/gh que ejecuta Arka",
        "Here you will see the git/gh commands Arka runs"
    ),
    entry!(
        "audit.empty_hint",
        "Cada fila muestra el comando, la carpeta, la duración, el código de salida y un resumen de la salida. Se guardan las últimas 500 ejecuciones y los secretos se ocultan automáticamente.",
        "Each row shows the command, folder, duration, exit code and an output summary. The last 500 runs are kept and secrets are hidden automatically."
    ),
    entry!(
        "audit.no_match",
        "Ningún comando coincide con el filtro.",
        "No command matches the filter."
    ),
    entry!("audit.exit_code", "Código de salida", "Exit code"),
    entry!(
        "audit.toggle_output",
        "Mostrar u ocultar la salida",
        "Show or hide output"
    ),
    entry!("audit.view_output", "Ver salida", "View output"),
    entry!("audit.output_aria", "Salida del comando", "Command output"),
    entry!(
        "file_history.title",
        "Historial del archivo",
        "File history"
    ),
    entry!(
        "file_history.lifeline_aria",
        "Línea de vida de los commits",
        "Commit timeline"
    ),
    entry!(
        "file_history.point_aria",
        "{summary} · {author} · {date} · {hash}",
        "{summary} · {author} · {date} · {hash}"
    ),
    entry!(
        "file_history.point_group_aria",
        "{summary} · {author} · {date} · {hash} · {n} commits",
        "{summary} · {author} · {date} · {hash} · {n} commits"
    ),
    entry!(
        "file_history.list_aria",
        "Commits que tocaron el archivo",
        "Commits that touched the file"
    ),
    entry!(
        "file_history.row_aria",
        "{summary} · {author} · {date} · {hash} · {status}",
        "{summary} · {author} · {date} · {hash} · {status}"
    ),
    entry!(
        "file_history.renamed_from",
        "Renombrado desde {path}",
        "Renamed from {path}"
    ),
    entry!("file_history.older", "Commit anterior", "Older commit"),
    entry!("file_history.newer", "Commit siguiente", "Newer commit"),
    entry!(
        "file_history.resize",
        "Ajustar ancho de la lista de commits",
        "Resize commit list"
    ),
    entry!(
        "file_history.diff_aria",
        "Cambios del archivo en el commit",
        "File changes in the commit"
    ),
    entry!(
        "file_history.diff_failed",
        "No se pudo cargar el diff del commit",
        "Could not load the commit diff"
    ),
    entry!(
        "file_history.view_in_history",
        "Ver commit en el Historial",
        "View commit in History"
    ),
    entry!("file_history.close", "Cerrar {title}", "Close {title}"),
    entry!(
        "file_history.loading",
        "Cargando historial…",
        "Loading history…"
    ),
    entry!(
        "file_history.load_failed",
        "No se pudo cargar el historial",
        "Could not load history"
    ),
    entry!(
        "file_history.no_commits",
        "Este archivo no tiene commits",
        "This file has no commits"
    ),
    entry!(
        "file_history.no_commits_hint",
        "Es posible que aún no esté versionado o que solo tenga cambios sin preparar.",
        "It may not be versioned yet or may only have unstaged changes."
    ),
    entry!(
        "file_history.load_more",
        "Cargar más commits",
        "Load more commits"
    ),
    entry!(
        "file_history.blame_loading",
        "Calculando blame…",
        "Computing blame…"
    ),
    entry!(
        "file_history.blame_failed",
        "No se pudo calcular el blame",
        "Could not compute blame"
    ),
    entry!("file_history.binary", "Archivo binario", "Binary file"),
    entry!("file_history.empty_file", "Archivo vacío", "Empty file"),
    entry!(
        "file_history.no_lines",
        "No hay líneas que mostrar.",
        "No lines to show."
    ),
    entry!("file_history.blame_aria", "Blame por líneas", "Line blame"),
    entry!("file_history.no_blame", "Sin blame", "No blame"),
    entry!(
        "file_history.blame_panel",
        "Blame del archivo",
        "File blame"
    ),
    entry!("terminal.close", "Cerrar terminal", "Close terminal"),
    entry!("audit.copy", "Copiar comando", "Copy command"),
    // ─────────── Wizards ───────────
    entry!(
        "wizard.clone_title",
        "Clonar un repositorio",
        "Clone a repository"
    ),
    entry!(
        "wizard.init_title",
        "Crear un repositorio nuevo",
        "Create a new repository"
    ),
    entry!(
        "wizard.merge_title",
        "Fusionar ramas",
        "Integrate branches (merge)"
    ),
    entry!(
        "wizard.rebase_title",
        "Rebase interactivo",
        "Interactive rebase"
    ),
    entry!("wizard.reset_title", "Reset", "Reset"),
    entry!(
        "wizard.force_push_title",
        "Forzar publicación con lease",
        "Force push with lease"
    ),
    entry!("wizard.remote_title", "Añadir remoto", "Add remote"),
    entry!(
        "wizard.remote_edit_title",
        "Editar remoto «{name}»",
        "Edit remote “{name}”"
    ),
    entry!(
        "wizard.remote_delete_title",
        "Borrar el remoto «{name}»",
        "Delete remote “{name}”"
    ),
    entry!(
        "wizard.optimize_title",
        "Optimizar repositorio",
        "Optimize repository"
    ),
    entry!(
        "wizard.profile_title",
        "Configura tu identidad",
        "Set up your identity"
    ),
    entry!(
        "wizard.ai_setup_title",
        "Conectar un asistente de IA",
        "Connect an AI assistant"
    ),
    entry!("wizard.step_summary", "Resumen", "Summary"),
    entry!("wizard.clone_button", "Clonar", "Clone"),
    entry!("wizard.step_provider", "Proveedor", "Provider"),
    entry!("wizard.step_api_key", "Clave API", "API key"),
    entry!("wizard.step_model", "Modelo", "Model"),
    entry!("wizard.step_test", "Probar", "Test"),
    entry!("wizard.step_destination", "Destino", "Destination"),
    entry!("wizard.step_progress", "Progreso", "Progress"),
    entry!("wizard.step_data", "Datos", "Data"),
    entry!("wizard.step_options", "Opciones", "Options"),
    entry!("wizard.step_branches", "Ramas", "Branches"),
    entry!("wizard.step_strategy", "Estrategia", "Strategy"),
    entry!("wizard.step_preview", "Previsualizar", "Preview"),
    entry!("wizard.step_review", "Revisar", "Review"),
    entry!("wizard.step_confirm", "Confirmar", "Confirm"),
    entry!("wizard.step_optimize", "Optimizar", "Optimize"),
    entry!("wizard.step_identity", "Identidad", "Identity"),
    entry!("wizard.step_signing", "Firma", "Signing"),
    entry!("wizard.step_base", "Base", "Base"),
    entry!("wizard.step_plan", "Plan", "Plan"),
    entry!(
        "wizard.step_target_type",
        "Destino y tipo",
        "Target and type"
    ),
    entry!("wizard.finish", "Terminar", "Finish"),
    entry!("wizard.understood", "Entendido, revisar", "Got it, review"),
    entry!(
        "wizard.force_push_action",
        "Forzar publicación",
        "Force push with lease"
    ),
    entry!("settings.integrations", "Integraciones", "Integrations"),
    entry!(
        "integrations.intro",
        "Conecta tus cuentas de GitHub, GitLab y Bitbucket para buscar repositorios y clonar, traer y subir cambios por HTTPS sin volver a escribir credenciales.",
        "Connect your GitHub, GitLab and Bitbucket accounts to search repositories and clone, fetch and push over HTTPS without typing credentials again."
    ),
    entry!(
        "integrations.github_hint",
        "github.com o GitHub Enterprise con un token personal (classic o fine-grained).",
        "github.com or GitHub Enterprise with a personal access token (classic or fine-grained)."
    ),
    entry!(
        "integrations.gitlab_hint",
        "gitlab.com o tu instancia autogestionada con un token de acceso personal.",
        "gitlab.com or your self-managed instance with a personal access token."
    ),
    entry!(
        "integrations.bitbucket_hint",
        "Bitbucket Cloud con tu email de Atlassian y un API token.",
        "Bitbucket Cloud with your Atlassian email and an API token."
    ),
    entry!(
        "integrations.gh_hint",
        "Si tienes sesión en gh, Arka la usa para listar y clonar tus repos de GitHub.",
        "If you are signed in to gh, Arka uses it to list and clone your GitHub repos."
    ),
    entry!(
        "integrations.gh_ready",
        "Sesión iniciada como {user}",
        "Signed in as {user}"
    ),
    entry!(
        "integrations.gh_login",
        "Instalado, sin sesión (gh auth login)",
        "Installed, not signed in (gh auth login)"
    ),
    entry!("integrations.gh_missing", "No instalado", "Not installed"),
    entry!(
        "integrations.connected_n",
        "Conectadas: {n}",
        "Connected: {n}"
    ),
    entry!("integrations.connect", "Conectar", "Connect"),
    entry!(
        "integrations.connect_aria",
        "Conectar cuenta de {forge}",
        "Connect {forge} account"
    ),
    entry!(
        "integrations.connect_title",
        "Conectar {forge}",
        "Connect {forge}"
    ),
    entry!(
        "integrations.connected",
        "Cuenta de {forge} conectada",
        "{forge} account connected"
    ),
    entry!(
        "integrations.accounts",
        "Cuentas conectadas",
        "Connected accounts"
    ),
    entry!(
        "integrations.none",
        "Aún no hay cuentas conectadas.",
        "No accounts connected yet."
    ),
    entry!("integrations.disconnect", "Desconectar", "Disconnect"),
    entry!(
        "integrations.disconnect_aria",
        "Desconectar {account}",
        "Disconnect {account}"
    ),
    entry!(
        "integrations.disconnect_title",
        "Desconectar cuenta",
        "Disconnect account"
    ),
    entry!(
        "integrations.disconnect_warning",
        "Se borrará el token de {account} del llavero del sistema. Los repositorios clonados no se tocan, pero git dejará de usar estas credenciales.",
        "The token for {account} will be removed from the system keychain. Cloned repositories are untouched, but git will stop using these credentials."
    ),
    entry!(
        "integrations.disconnected",
        "Cuenta desconectada",
        "Account disconnected"
    ),
    entry!(
        "integrations.security",
        "Los tokens se guardan solo en el llavero del sistema y git los recibe por entorno, nunca en la URL ni en el historial.",
        "Tokens are stored only in the system keychain and git receives them via the environment, never in the URL or in history."
    ),
    entry!("integrations.verifying", "Verificando…", "Verifying…"),
    entry!("integrations.host", "Servidor", "Server"),
    entry!(
        "integrations.host_help",
        "Déjalo vacío para el servicio público; rellénalo para GitHub Enterprise o GitLab autogestionado.",
        "Leave empty for the public service; fill it in for GitHub Enterprise or self-managed GitLab."
    ),
    entry!(
        "integrations.email",
        "Email de Atlassian",
        "Atlassian email"
    ),
    entry!(
        "integrations.email_help",
        "El email con el que entras en Bitbucket.",
        "The email you use to sign in to Bitbucket."
    ),
    entry!("integrations.token", "Token de acceso", "Access token"),
    entry!(
        "integrations.token_help_github",
        "Permisos: repo y read:org (o acceso de lectura/escritura a contenidos en fine-grained).",
        "Scopes: repo and read:org (or read/write contents access for fine-grained)."
    ),
    entry!(
        "integrations.token_help_gitlab",
        "Permisos: read_api, read_repository y write_repository.",
        "Scopes: read_api, read_repository and write_repository."
    ),
    entry!(
        "integrations.token_help_bitbucket",
        "API token con permisos de lectura de cuenta y lectura/escritura de repositorios.",
        "API token with account read and repository read/write scopes."
    ),
    entry!(
        "integrations.create_token",
        "Crear token en el navegador",
        "Create token in the browser"
    ),
    entry!("clone.step_account", "Cuenta", "Account"),
    entry!("clone.step_repository", "Repositorio", "Repository"),
    entry!(
        "clone.source_aria",
        "Origen de los repositorios",
        "Repository source"
    ),
    entry!(
        "clone.gh_as",
        "Tus repos y organizaciones como {user}",
        "Your repos and organizations as {user}"
    ),
    entry!(
        "clone.gh_unavailable",
        "Sin sesión en gh",
        "Not signed in to gh"
    ),
    entry!("clone.manual", "URL manual", "Manual URL"),
    entry!(
        "clone.manual_hint",
        "Pega cualquier URL HTTPS o SSH",
        "Paste any HTTPS or SSH URL"
    ),
    entry!(
        "clone.manage_accounts",
        "Gestionar cuentas en Integraciones",
        "Manage accounts in Integrations"
    ),
    entry!(
        "clone.search_in",
        "Buscar repositorios en {forge}",
        "Search repositories on {forge}"
    ),
    entry!(
        "clone.search_aria",
        "Buscar repositorio",
        "Search repository"
    ),
    entry!(
        "clone.search_hint",
        "Primero los tuyos; con 3 letras o más también busca públicos.",
        "Yours first; with 3 or more letters public ones are searched too."
    ),
    entry!(
        "clone.no_results",
        "No hay repositorios que coincidan.",
        "No matching repositories."
    ),
    entry!("clone.use_ssh", "Clonar por SSH", "Clone over SSH"),
    entry!("clone.failed", "El clonado ha fallado", "Clone failed"),
    entry!("clone.retry", "Reintentar", "Retry"),
    entry!(
        "clone.phase_connecting",
        "Conectando con el servidor…",
        "Connecting to the server…"
    ),
    entry!(
        "clone.phase_counting",
        "Contando objetos…",
        "Counting objects…"
    ),
    entry!(
        "clone.phase_compressing",
        "Comprimiendo objetos…",
        "Compressing objects…"
    ),
    entry!(
        "clone.phase_receiving",
        "Recibiendo objetos…",
        "Receiving objects…"
    ),
    entry!(
        "clone.phase_resolving",
        "Resolviendo deltas…",
        "Resolving deltas…"
    ),
    entry!(
        "clone.phase_checkout",
        "Preparando archivos…",
        "Checking out files…"
    ),
    // ─────────── F-25 · Reflog y deshacer ───────────
    entry!("repo.reflog", "Reflog", "Reflog"),
    entry!(
        "commands.undo",
        "Deshacer la última acción",
        "Undo last action"
    ),
    entry!("commands.reflog", "Ir a Reflog", "Go to Reflog"),
    entry!("undo.button", "Deshacer", "Undo"),
    entry!(
        "undo.hint",
        "Deshacer la última operación hecha desde Arka (reset, rebase, fusión, commit, cambio de rama o borrado de rama)",
        "Undo the last operation made from Arka (reset, rebase, merge, commit, checkout or branch deletion)"
    ),
    entry!(
        "undo.title",
        "Deshacer la última acción",
        "Undo the last action"
    ),
    entry!("undo.confirm", "Deshacer", "Undo"),
    entry!(
        "undo.loading",
        "Buscando la última operación…",
        "Looking for the last operation…"
    ),
    entry!("undo.done", "Operación deshecha", "Operation undone"),
    entry!("undo.failed", "No se pudo deshacer", "Could not undo"),
    entry!("undo.op_commit", "Commit", "Commit"),
    entry!("undo.op_amend", "Commit corregido", "Commit (amend)"),
    entry!("undo.op_reset", "Reset", "Reset"),
    entry!("undo.op_rebase", "Rebase", "Rebase"),
    entry!("undo.op_merge", "Fusión", "Merge"),
    entry!("undo.op_checkout", "Cambio de rama", "Checkout"),
    entry!("undo.op_delete_branch", "Rama borrada", "Deleted branch"),
    entry!("undo.op_restore", "Restauración", "Restore"),
    entry!(
        "undo.action_reset_soft",
        "Volver al commit anterior conservando los cambios preparados",
        "Go back to the previous commit keeping the staged changes"
    ),
    entry!(
        "undo.action_reset_keep",
        "Volver HEAD a su posición anterior conservando los cambios locales",
        "Move HEAD back keeping local changes"
    ),
    entry!(
        "undo.action_checkout",
        "Volver a la rama o commit anterior",
        "Go back to the previous branch or commit"
    ),
    entry!(
        "undo.action_recreate_branch",
        "Recrear la rama en su último commit",
        "Recreate the branch at its last commit"
    ),
    entry!(
        "undo.action_recreate_branches",
        "Recrear todas las ramas borradas en su último commit",
        "Recreate all deleted branches at their last commit"
    ),
    entry!(
        "undo.action_move_branch",
        "Devolver la rama a su commit anterior",
        "Move the branch back to its previous commit"
    ),
    entry!(
        "undo.blocked_nothing",
        "No hay ninguna operación de Arka que deshacer en este repositorio.",
        "There is no Arka operation to undo in this repository."
    ),
    entry!(
        "undo.blocked_in_progress",
        "Hay una operación en curso (fusión, rebase…). Contínuala o abórtala antes de deshacer.",
        "An operation is in progress (merge, rebase…). Continue or abort it before undoing."
    ),
    entry!(
        "undo.blocked_conflicts",
        "Hay conflictos sin resolver. Resuélvelos o aborta antes de deshacer.",
        "There are unresolved conflicts. Resolve them or abort before undoing."
    ),
    entry!(
        "undo.blocked_head_moved",
        "El repositorio ha cambiado después de esa operación. Usa el Reflog para elegir a qué punto volver.",
        "The repository changed after that operation. Use the Reflog to pick where to go back to."
    ),
    entry!(
        "undo.blocked_branch_exists",
        "Ya existe una rama con ese nombre: no se puede recrear.",
        "A branch with that name already exists: it cannot be recreated."
    ),
    entry!(
        "undo.blocked_initial_commit",
        "El primer commit del repositorio no se puede deshacer.",
        "The first commit of the repository cannot be undone."
    ),
    entry!(
        "undo.warning_dirty",
        "Tienes cambios sin commit. Se usa --keep: se conservan y git cancela la operación si chocaran con los archivos que cambian.",
        "You have uncommitted changes. --keep is used: they are kept and git cancels the operation if they would clash with the files that change."
    ),
    entry!(
        "undo.warning_branch_switch",
        "La fusión cambió de rama antes de integrar. Deshacer devuelve la rama destino, pero te deja en ella.",
        "The merge switched branches before integrating. Undo moves the target branch back but keeps you on it."
    ),
    entry!("reflog.title", "Reflog", "Reflog"),
    entry!(
        "reflog.subtitle",
        "Cada movimiento de HEAD: desde aquí puedes volver a cualquier punto o crear una rama en él.",
        "Every HEAD movement: go back to any point or create a branch on it."
    ),
    entry!("reflog.loading", "Cargando reflog…", "Loading reflog…"),
    entry!(
        "reflog.empty",
        "El reflog está vacío",
        "The reflog is empty"
    ),
    entry!(
        "reflog.row_label",
        "{selector}: {action}",
        "{selector}: {action}"
    ),
    entry!(
        "reflog.restore",
        "Restaurar a esta entrada",
        "Restore to this entry"
    ),
    entry!(
        "reflog.create_branch",
        "Crear una rama aquí",
        "Create a branch here"
    ),
    entry!("reflog.action_commit", "commit", "commit"),
    entry!("reflog.action_amend", "corrección", "amend"),
    entry!("reflog.action_checkout", "cambio de rama", "checkout"),
    entry!("reflog.action_reset", "reset", "reset"),
    entry!("reflog.action_rebase", "rebase", "rebase"),
    entry!("reflog.action_merge", "fusión", "merge"),
    entry!("reflog.action_pull", "actualización", "pull"),
    entry!("reflog.action_cherry_pick", "cherry-pick", "cherry-pick"),
    entry!("reflog.action_revert", "revert", "revert"),
    entry!("reflog.action_branch", "rama", "branch"),
    entry!("reflog.action_clone", "clone", "clone"),
    entry!("reflog.action_other", "otro", "other"),
    entry!(
        "reflog.restore_title",
        "Restaurar a una entrada del reflog",
        "Restore to a reflog entry"
    ),
    entry!("reflog.restore_what", "Qué mover", "What to move"),
    entry!(
        "reflog.restore_what_help",
        "HEAD (tu rama actual) o cualquier otra rama local.",
        "HEAD (your current branch) or any other local branch."
    ),
    entry!("reflog.restore_head", "HEAD · {branch}", "HEAD · {branch}"),
    entry!("reflog.restore_branch", "Rama {branch}", "Branch {branch}"),
    entry!(
        "reflog.restore_keep_hint",
        "Se usa reset --keep: los commits posteriores siguen en el reflog y tus cambios locales se conservan.",
        "reset --keep is used: later commits stay in the reflog and your local changes are kept."
    ),
    entry!(
        "reflog.restore_branch_hint",
        "La rama apuntará a este commit; HEAD y tu árbol de trabajo no cambian.",
        "The branch will point to this commit; HEAD and your working tree do not change."
    ),
    entry!(
        "reflog.restore_undo_hint",
        "Podrás deshacerlo con «Deshacer».",
        "You can undo it with “Undo”."
    ),
    entry!("reflog.restore_confirm", "Restaurar", "Restore"),
    entry!(
        "reflog.restored",
        "Restaurado a {hash}",
        "Restored to {hash}"
    ),
    entry!(
        "reflog.restore_failed",
        "No se pudo restaurar",
        "Could not restore"
    ),
    // ─────────── F-26 · Submódulos y Git LFS ───────────
    entry!("repo.submodules", "Dependencias", "Dependencies"),
    entry!("submodules.title", "Submódulos", "Submodules"),
    entry!(
        "submodules.loading",
        "Cargando submódulos…",
        "Loading submodules…"
    ),
    entry!(
        "submodules.state_uninitialized",
        "Sin inicializar",
        "Not initialized"
    ),
    entry!("submodules.state_up_to_date", "Al día", "Up to date"),
    entry!(
        "submodules.state_update_available",
        "Por actualizar",
        "Update available"
    ),
    entry!(
        "submodules.state_commit_differs",
        "Otro commit",
        "Different commit"
    ),
    entry!("submodules.state_conflict", "En conflicto", "In conflict"),
    entry!(
        "submodules.commits_hint",
        "Commit esperado por el repositorio / commit actual del submódulo",
        "Commit expected by the repository / current submodule commit"
    ),
    entry!(
        "submodules.update_one",
        "Inicializar y actualizar este submódulo",
        "Initialize and update this submodule"
    ),
    entry!(
        "submodules.sync_one",
        "Sincronizar la URL desde .gitmodules",
        "Sync the URL from .gitmodules"
    ),
    entry!(
        "submodules.open",
        "Abrir el submódulo como repositorio",
        "Open the submodule as a repository"
    ),
    entry!("submodules.update_all", "Actualizar todos", "Update all"),
    entry!("submodules.sync_all", "Sincronizar URLs", "Sync URLs"),
    entry!(
        "submodules.updated",
        "Submódulos actualizados",
        "Submodules updated"
    ),
    entry!(
        "submodules.update_failed",
        "No se pudieron actualizar los submódulos",
        "Could not update the submodules"
    ),
    entry!("submodules.synced", "URLs sincronizadas", "URLs synced"),
    entry!(
        "submodules.sync_failed",
        "No se pudieron sincronizar las URLs",
        "Could not sync the URLs"
    ),
    entry!("submodules.badge", "submódulo", "submodule"),
    entry!(
        "submodules.change_commit",
        "El submódulo apunta a otro commit",
        "The submodule points to another commit"
    ),
    entry!(
        "submodules.change_modified",
        "El submódulo tiene cambios sin guardar",
        "The submodule has uncommitted changes"
    ),
    entry!(
        "submodules.change_untracked",
        "El submódulo tiene archivos sin seguimiento",
        "The submodule has untracked files"
    ),
    entry!("lfs.title", "Git LFS", "Git LFS"),
    entry!("lfs.loading", "Comprobando Git LFS…", "Checking Git LFS…"),
    entry!(
        "lfs.not_used",
        "Este repositorio no usa Git LFS.",
        "This repository does not use Git LFS."
    ),
    entry!("lfs.missing_title", "Falta git-lfs.", "git-lfs is missing."),
    entry!(
        "lfs.missing_hint",
        "El repositorio usa Git LFS pero la herramienta no está instalada: verás punteros en lugar de los archivos. Instálala desde git-lfs.com.",
        "The repository uses Git LFS but the tool is not installed: you will see pointers instead of the files. Install it from git-lfs.com."
    ),
    entry!("lfs.patterns", "Patrones:", "Patterns:"),
    entry!("lfs.pull", "Descargar archivos", "Download files"),
    entry!("lfs.pull_hint", "Ejecuta git lfs pull", "Runs git lfs pull"),
    entry!(
        "lfs.pulled",
        "Archivos LFS descargados",
        "LFS files downloaded"
    ),
    entry!(
        "lfs.pull_failed",
        "No se pudieron descargar los archivos LFS",
        "Could not download the LFS files"
    ),
    entry!(
        "lfs.pointers",
        "{n} archivos son solo punteros: descárgalos para usarlos.",
        "{n} files are pointers only: download them to use them."
    ),
    entry!("lfs.downloaded", "descargado", "downloaded"),
    entry!("lfs.pointer", "puntero", "pointer"),
    // ─────────── F-27 · Ignorar desde Cambios ───────────
    entry!("ignore.menu", "Ignorar…", "Ignore…"),
    entry!("ignore.menu_aria", "Ignorar {path}", "Ignore {path}"),
    entry!(
        "ignore.menu_file",
        "Ignorar este archivo",
        "Ignore this file"
    ),
    entry!(
        "ignore.menu_extension",
        "Ignorar todos los *.{ext}",
        "Ignore all *.{ext} files"
    ),
    entry!(
        "ignore.menu_folder",
        "Ignorar la carpeta",
        "Ignore the folder"
    ),
    entry!(
        "ignore.menu_exclude",
        "Excluir solo en local",
        "Exclude locally only"
    ),
    entry!("ignore.title_file", "Ignorar el archivo", "Ignore the file"),
    entry!(
        "ignore.title_extension",
        "Ignorar por extensión",
        "Ignore by extension"
    ),
    entry!(
        "ignore.title_folder",
        "Ignorar la carpeta",
        "Ignore the folder"
    ),
    entry!(
        "ignore.title_exclude",
        "Excluir solo en este clon",
        "Exclude in this clone only"
    ),
    entry!("ignore.for_path", "Archivo: {path}", "File: {path}"),
    entry!(
        "ignore.loading",
        "Preparando la regla…",
        "Preparing the rule…"
    ),
    entry!("ignore.target", "Se añadirá a", "Will be added to"),
    entry!("ignore.line", "Línea:", "Line:"),
    entry!(
        "ignore.already_present",
        "La regla ya está en el archivo: no se añadirá de nuevo.",
        "The rule is already in the file: it will not be added again."
    ),
    entry!(
        "ignore.tracked",
        "Git ya sigue esta ruta: la regla no la ignorará hasta que dejes de seguirla.",
        "Git already tracks this path: the rule will not ignore it until you stop tracking it."
    ),
    entry!(
        "ignore.untrack",
        "Dejar de seguirla (git rm --cached)",
        "Stop tracking it (git rm --cached)"
    ),
    entry!(
        "ignore.untrack_hint",
        "Los archivos siguen en tu disco; el próximo commit los quitará del repositorio.",
        "The files stay on disk; the next commit removes them from the repository."
    ),
    entry!("ignore.confirm", "Ignorar", "Ignore"),
    entry!(
        "ignore.confirm_untrack",
        "Ignorar y dejar de seguir",
        "Ignore and untrack"
    ),
    entry!("ignore.done", "Regla añadida", "Rule added"),
    entry!(
        "ignore.failed",
        "No se pudo añadir la regla",
        "Could not add the rule"
    ),
    // ─────────── F-34 · Actualizaciones (#56) ───────────
    entry!("updates.title", "Actualizaciones", "Updates"),
    entry!(
        "updates.installed_version",
        "Versión instalada: {version}",
        "Installed version: {version}"
    ),
    entry!(
        "updates.check",
        "Buscar actualizaciones",
        "Check for updates"
    ),
    entry!("updates.open", "Ver actualización", "View update"),
    entry!(
        "updates.checking",
        "Buscando actualizaciones…",
        "Checking for updates…"
    ),
    entry!(
        "updates.not_configured",
        "Actualizaciones no configuradas: esta compilación no incluye la clave pública del updater. Descarga las nuevas versiones desde GitHub Releases.",
        "Updates not configured: this build does not include the updater public key. Download new versions from GitHub Releases."
    ),
    entry!(
        "updates.unsupported_package",
        "Instalada con un paquete del sistema (.deb/.rpm): actualízala con tu gestor de paquetes o con el paquete de GitHub Releases.",
        "Installed from a system package (.deb/.rpm): update it with your package manager or the package from GitHub Releases."
    ),
    entry!(
        "updates.unsupported_dev",
        "Compilación de desarrollo: no se actualiza sola.",
        "Development build: it does not update itself."
    ),
    entry!(
        "updates.up_to_date",
        "Tienes la última versión.",
        "You are on the latest version."
    ),
    entry!(
        "updates.available",
        "Arka Git {version} está disponible.",
        "Arka Git {version} is available."
    ),
    entry!(
        "updates.downloading",
        "Descargando Arka Git {version}…",
        "Downloading Arka Git {version}…"
    ),
    entry!(
        "updates.installed_restart",
        "Arka Git {version} está lista. Reinicia para usarla.",
        "Arka Git {version} is ready. Restart to use it."
    ),
    entry!(
        "updates.restart_failed",
        "No se puede reiniciar todavía",
        "Can't restart yet"
    ),
    entry!("updates.restarting", "Reiniciando…", "Restarting…"),
    entry!(
        "updates.failed",
        "No se pudo actualizar: {error}",
        "Could not update: {error}"
    ),
    entry!(
        "updates.failed_kept",
        "Sigues en la versión actual; no se ha instalado nada.",
        "You are still on the current version; nothing was installed."
    ),
    entry!(
        "updates.check_on_start",
        "Comprobar al iniciar",
        "Check on startup"
    ),
    entry!(
        "updates.check_on_start_help",
        "Al abrir Arka Git busca una versión nueva y solo avisa si la hay. No hace nada mientras las actualizaciones no estén configuradas.",
        "When Arka Git opens it looks for a new version and only tells you if there is one. It does nothing while updates are not configured."
    ),
    entry!(
        "updates.wizard_title",
        "Actualizar Arka Git",
        "Update Arka Git"
    ),
    entry!("updates.step_version", "Versión", "Version"),
    entry!("updates.step_confirm", "Confirmar", "Confirm"),
    entry!("updates.step_download", "Descargar", "Download"),
    entry!("updates.step_restart", "Reiniciar", "Restart"),
    entry!(
        "updates.current_new",
        "Versión instalada {current} → nueva {version}",
        "Installed {current} → new {version}"
    ),
    entry!("updates.notes", "Notas de la versión", "Release notes"),
    entry!(
        "updates.no_notes",
        "Esta versión no incluye notas.",
        "This release has no notes."
    ),
    entry!(
        "updates.confirm_body",
        "Se descargará e instalará Arka Git {version} desde GitHub Releases.",
        "Arka Git {version} will be downloaded and installed from GitHub Releases."
    ),
    entry!(
        "updates.confirm_signature",
        "Antes de instalar se verifica la firma del paquete; si no es válida, se descarta y sigues en la versión actual.",
        "The package signature is verified before installing; if it is not valid, it is discarded and you stay on the current version."
    ),
    entry!(
        "updates.confirm_restart",
        "Al terminar tendrás que reiniciar Arka Git. Las terminales abiertas se cerrarán.",
        "When it finishes you will need to restart Arka Git. Open terminals will be closed."
    ),
    entry!(
        "updates.install",
        "Descargar e instalar",
        "Download and install"
    ),
    entry!(
        "updates.starting_download",
        "Preparando la descarga…",
        "Preparing the download…"
    ),
    entry!(
        "updates.ready_body",
        "Arka Git {version} está lista. Reinicia para empezar a usarla.",
        "Arka Git {version} is ready. Restart to start using it."
    ),
    entry!("updates.restart", "Reiniciar", "Restart"),
    entry!(
        "updates.startup_title",
        "Arka Git {version} está disponible",
        "Arka Git {version} is available"
    ),
    entry!(
        "updates.startup_body",
        "Ve a Ajustes → General → Buscar actualizaciones para instalarla.",
        "Go to Settings → General → Check for updates to install it."
    ),
    // ─────────── F-28 · Notificaciones del sistema ───────────
    entry!(
        "settings.notifications",
        "Notificaciones del sistema",
        "System notifications"
    ),
    entry!(
        "settings.notifications_help",
        "Avisa cuando Arka no está en primer plano: clonado terminado, fallos al traer, actualizar o publicar, conflictos o fin de fusiones y rebases, e indexación de la Memoria.",
        "Alerts you when Arka is in the background: clone finished, fetch, pull or push failures, merge and rebase conflicts or completion, and Memory indexing."
    ),
    entry!(
        "notify.clone_failed",
        "El clonado ha fallado",
        "Clone failed"
    ),
    entry!("notify.remote_failed", "{op} ha fallado", "{op} failed"),
    entry!(
        "repo.autofetch_op",
        "La comprobación automática del remoto",
        "Automatic fetch"
    ),
    entry!("notify.merge_done", "Fusión completada", "Merge completed"),
    entry!(
        "notify.memory_indexed",
        "Memoria indexada",
        "Memory indexed"
    ),
    // ─────────── Remotos SSH (F-24) ───────────
    entry!("ssh.nav", "Remotos SSH", "SSH remotes"),
    entry!("ssh.title", "Remotos SSH", "SSH remotes"),
    entry!(
        "ssh.subtitle",
        "Conecta con máquinas remotas, explora sus carpetas, busca o clona repositorios y abre una terminal en ellos.",
        "Connect to remote machines, browse their folders, find or clone repositories and open a terminal in them."
    ),
    entry!(
        "ssh.add_option",
        "Repositorio remoto (SSH)",
        "Remote repository (SSH)"
    ),
    entry!(
        "ssh.add_option_desc",
        "Conecta con un servidor por SSH y trabaja con sus repositorios",
        "Connect to a server over SSH and work with its repositories"
    ),
    entry!("ssh.new_connection", "Nueva conexión", "New connection"),
    entry!("ssh.clone_remote", "Clonar en remoto", "Clone on remote"),
    entry!(
        "ssh.search_connections",
        "Buscar por conexión, usuario o servidor",
        "Search by connection, user or host"
    ),
    entry!("ssh.connections", "Conexiones", "Connections"),
    entry!("ssh.connection", "Conexión", "Connection"),
    entry!(
        "ssh.no_connections",
        "Aún no hay conexiones SSH",
        "No SSH connections yet"
    ),
    entry!(
        "ssh.no_connections_hint",
        "Crea una con «Nueva conexión»: host, usuario y tu clave o ssh-agent.",
        "Create one with “New connection”: host, user and your key or ssh-agent."
    ),
    entry!(
        "ssh.remote_repos",
        "Repositorios remotos",
        "Remote repositories"
    ),
    entry!(
        "ssh.no_remote_repos",
        "Busca repositorios en una conexión o clona uno para verlos aquí.",
        "Find repositories on a connection or clone one to see them here."
    ),
    entry!("ssh.manage", "Gestionar", "Manage"),
    entry!("ssh.explore", "Explorar", "Browse"),
    entry!("ssh.find", "Buscar repos", "Find repos"),
    entry!("ssh.clone", "Clonar", "Clone"),
    entry!("ssh.terminal", "Terminal", "Terminal"),
    entry!(
        "ssh.open_terminal",
        "Abrir una terminal SSH en este repositorio",
        "Open an SSH terminal in this repository"
    ),
    entry!("ssh.remove_repo", "Quitar de la lista", "Remove from list"),
    entry!(
        "ssh.remove_failed",
        "No se pudo quitar el repositorio",
        "Could not remove the repository"
    ),
    entry!("ssh.changes_one", "{n} cambio", "{n} change"),
    entry!("ssh.changes_many", "{n} cambios", "{n} changes"),
    entry!("ssh.status_unavailable", "sin estado", "status unavailable"),
    // Wizard de conexión
    entry!("ssh.new_title", "Nueva conexión SSH", "New SSH connection"),
    entry!(
        "ssh.edit_title",
        "Editar conexión SSH",
        "Edit SSH connection"
    ),
    entry!("ssh.step_server", "Servidor", "Server"),
    entry!("ssh.step_auth", "Autenticación", "Authentication"),
    entry!("ssh.step_test", "Prueba", "Test"),
    entry!("ssh.step_summary", "Resumen", "Summary"),
    entry!("ssh.host", "Host", "Host"),
    entry!(
        "ssh.host_help",
        "Nombre, IP o alias de ~/.ssh/config.",
        "Name, IP or ~/.ssh/config alias."
    ),
    entry!(
        "ssh.host_invalid",
        "Host no válido: sin espacios ni «-» inicial",
        "Invalid host: no spaces or leading “-”"
    ),
    entry!("ssh.user", "Usuario", "User"),
    entry!("ssh.user_placeholder", "opcional", "optional"),
    entry!("ssh.port", "Puerto", "Port"),
    entry!(
        "ssh.port_invalid",
        "El puerto debe estar entre 1 y 65535",
        "Port must be between 1 and 65535"
    ),
    entry!("ssh.name", "Nombre", "Name"),
    entry!(
        "ssh.name_help",
        "Cómo se mostrará la conexión (por defecto, el host).",
        "How the connection is shown (defaults to the host)."
    ),
    entry!("ssh.auth", "Autenticación", "Authentication"),
    entry!(
        "ssh.auth_aria",
        "Tipo de autenticación",
        "Authentication type"
    ),
    entry!("ssh.auth_agent", "ssh-agent", "ssh-agent"),
    entry!(
        "ssh.auth_agent_hint",
        "Usa las claves cargadas en el agente o las de ~/.ssh por defecto",
        "Uses keys loaded in the agent or the default ones in ~/.ssh"
    ),
    entry!("ssh.auth_key", "Clave privada", "Private key"),
    entry!(
        "ssh.auth_key_hint",
        "Una clave concreta (ssh -i). Si tiene passphrase, cárgala en ssh-agent",
        "A specific key (ssh -i). If it has a passphrase, load it into ssh-agent"
    ),
    entry!(
        "ssh.auth_config",
        "Alias de ~/.ssh/config",
        "~/.ssh/config alias"
    ),
    entry!(
        "ssh.auth_config_hint",
        "El host es un alias: usuario, puerto y clave salen de tu configuración",
        "The host is an alias: user, port and key come from your config"
    ),
    entry!(
        "ssh.key_path",
        "Ruta de la clave privada",
        "Private key path"
    ),
    entry!(
        "ssh.no_passwords",
        "Arka no guarda contraseñas ni passphrases: las operaciones usan ssh-agent o tu clave sin preguntar, y la terminal remota te pedirá lo que haga falta.",
        "Arka never stores passwords or passphrases: operations use ssh-agent or your key without prompting, and the remote terminal will ask for anything needed."
    ),
    entry!(
        "ssh.testing",
        "Probando la conexión…",
        "Testing the connection…"
    ),
    entry!("ssh.test_ok", "Conexión correcta", "Connection works"),
    entry!(
        "ssh.test_failed",
        "No se pudo conectar.",
        "Could not connect."
    ),
    entry!("ssh.test_again", "Probar de nuevo", "Test again"),
    entry!(
        "ssh.test_optional",
        "Puedes guardar aunque la prueba falle.",
        "You can save even if the test fails."
    ),
    entry!("ssh.test_skipped", "Sin verificar", "Not verified"),
    entry!("ssh.probe_os", "Sistema", "System"),
    entry!("ssh.probe_git", "git", "git"),
    entry!(
        "ssh.probe_no_git",
        "git no está instalado",
        "git is not installed"
    ),
    entry!("ssh.probe_home", "Carpeta personal", "Home folder"),
    entry!(
        "ssh.hint_auth",
        "Carga tu clave con «ssh-add» o revisa el usuario y la ruta de la clave.",
        "Load your key with “ssh-add” or check the user and key path."
    ),
    entry!(
        "ssh.hint_host_key",
        "La clave del servidor cambió respecto a known_hosts. Compruébala antes de borrar la entrada antigua.",
        "The server key changed compared to known_hosts. Verify it before removing the old entry."
    ),
    entry!(
        "ssh.hint_network",
        "Revisa el host, el puerto y tu conexión de red o VPN.",
        "Check the host, port and your network or VPN."
    ),
    entry!(
        "ssh.hint_missing",
        "Instala el cliente OpenSSH y asegúrate de que «ssh» está en el PATH.",
        "Install the OpenSSH client and make sure “ssh” is on the PATH."
    ),
    entry!("ssh.save_connection", "Guardar conexión", "Save connection"),
    entry!("ssh.saved", "Conexión guardada", "Connection saved"),
    // Borrar conexión
    entry!("ssh.delete_title", "Borrar conexión", "Delete connection"),
    entry!("ssh.delete_button", "Borrar conexión", "Delete connection"),
    entry!(
        "ssh.delete_repos",
        "Repositorios remotos que se olvidarán",
        "Remote repositories to forget"
    ),
    entry!(
        "ssh.delete_hint",
        "No se borra nada en el servidor: solo se olvidan la conexión y sus repositorios en Arka.",
        "Nothing is deleted on the server: only the connection and its repositories are forgotten in Arka."
    ),
    entry!("ssh.deleted", "Conexión borrada", "Connection deleted"),
    // Explorador remoto
    entry!(
        "ssh.explorer_title",
        "Explorar carpetas remotas",
        "Browse remote folders"
    ),
    entry!(
        "ssh.explorer_pick",
        "Elegir esta carpeta",
        "Choose this folder"
    ),
    entry!("ssh.explorer_up", "Carpeta superior", "Parent folder"),
    entry!("ssh.explorer_path", "Ruta remota", "Remote path"),
    entry!("ssh.explorer_go", "Ir", "Go"),
    entry!("ssh.explorer_crumbs", "Ruta actual", "Current path"),
    entry!("ssh.explorer_hidden", "Mostrar ocultas", "Show hidden"),
    entry!("ssh.explorer_empty", "No hay subcarpetas", "No subfolders"),
    entry!("ssh.explorer_git", "git", "git"),
    entry!("ssh.browse", "Explorar…", "Browse…"),
    // Buscar repositorios remotos
    entry!(
        "ssh.find_title",
        "Buscar repositorios remotos",
        "Find remote repositories"
    ),
    entry!("ssh.step_folder", "Carpeta", "Folder"),
    entry!("ssh.step_results", "Resultados", "Results"),
    entry!(
        "ssh.find_hint",
        "Carpeta de {conn} donde buscar repositorios git.",
        "Folder on {conn} to search for git repositories."
    ),
    entry!("ssh.find_root", "Carpeta remota", "Remote folder"),
    entry!(
        "ssh.find_ignore",
        "Se omiten las carpetas ocultas y node_modules.",
        "Hidden folders and node_modules are skipped."
    ),
    entry!("ssh.find_button", "Buscar", "Search"),
    entry!(
        "ssh.find_none_hint",
        "Prueba con otra carpeta o más profundidad.",
        "Try another folder or a greater depth."
    ),
    entry!(
        "ssh.find_truncated",
        "Hay demasiados resultados: solo se muestran los 500 primeros.",
        "Too many results: only the first 500 are shown."
    ),
    entry!("ssh.add_selected", "Añadir {n}", "Add {n}"),
    entry!(
        "ssh.added_title",
        "Repositorios remotos añadidos",
        "Remote repositories added"
    ),
    // Clonar en remoto
    entry!(
        "ssh.clone_title",
        "Clonar en una máquina remota",
        "Clone on a remote machine"
    ),
    entry!("ssh.step_source", "Origen", "Source"),
    entry!(
        "ssh.clone_url_help",
        "El servidor remoto la clona con sus propias credenciales (agente, claves o helper de git).",
        "The remote server clones it with its own credentials (agent, keys or git helper)."
    ),
    entry!("ssh.clone_folder", "Carpeta remota", "Remote folder"),
    entry!(
        "ssh.clone_done",
        "Repositorio clonado en el servidor",
        "Repository cloned on the server"
    ),
    // ─────────── F-29 · Hooks de git ───────────
    entry!("repo.hooks", "Hooks", "Hooks"),
    entry!("hooks.title", "Hooks de Git", "Git hooks"),
    entry!(
        "hooks.intro",
        "Automatiza comprobaciones al crear commits, publicar o cambiar de rama.",
        "Run checks automatically when committing, pushing or switching branches."
    ),
    entry!("hooks.loading", "Buscando hooks…", "Looking for hooks…"),
    entry!(
        "hooks.empty",
        "Aún no hay hooks en este repositorio",
        "No hooks in this repository yet"
    ),
    entry!(
        "hooks.dir_missing",
        "core.hooksPath apunta a «{path}», pero esa carpeta no existe en la rama o worktree actual.",
        "core.hooksPath points to \"{path}\", but that folder does not exist in the current branch or worktree."
    ),
    entry!(
        "hooks.shadowed",
        "Hay hooks en .git/hooks que git no ejecuta porque core.hooksPath apunta a otra carpeta: {names}.",
        "There are hooks in .git/hooks that git does not run because core.hooksPath points to another folder: {names}."
    ),
    entry!(
        "hooks.unrecognized",
        "La carpeta tiene archivos, pero git no los ejecuta porque su nombre no es el de un hook: {names}. El nombre debe ser exacto y sin extensión, p. ej. pre-commit.",
        "The folder has files, but git does not run them because they are not named after a hook: {names}. The name must be exact and have no extension, e.g. pre-commit."
    ),
    entry!(
        "hooks.example_description",
        "El ejemplo commit-msg comprueba que cada mensaje siga el formato de Conventional Commits.",
        "The commit-msg example checks that each message follows the Conventional Commits format."
    ),
    entry!(
        "hooks.example_message",
        "feat(ui): añadir buscador",
        "feat(ui): add search"
    ),
    entry!("hooks.dir", "Carpeta", "Folder"),
    entry!(
        "hooks.hooks_path_hint",
        "git busca los hooks en core.hooksPath en lugar de .git/hooks",
        "git looks for hooks in core.hooksPath instead of .git/hooks"
    ),
    entry!(
        "hooks.no_git_hook_run",
        "Tu versión de git no tiene «git hook run» (llegó en 2.36): «Ejecutar ahora» lanzará el script directamente.",
        "Your git version has no \"git hook run\" (added in 2.36): \"Run now\" will launch the script directly."
    ),
    entry!("hooks.active", "Activo", "Active"),
    entry!("hooks.inactive", "Desactivado", "Disabled"),
    entry!("hooks.not_executable", "No ejecutable", "Not executable"),
    entry!(
        "hooks.not_executable_hint",
        "Sin permiso de ejecución git lo ignora. Dale permiso con chmod +x.",
        "Without execute permission git ignores it. Grant it with chmod +x."
    ),
    entry!(
        "hooks.last_run",
        "Código {code} · {when}",
        "Exit {code} · {when}"
    ),
    entry!(
        "hooks.last_run_hint",
        "Ver la última salida conocida",
        "View the last known output"
    ),
    entry!(
        "hooks.last_run_title",
        "Última salida de {hook}",
        "Last output of {hook}"
    ),
    entry!("hooks.view_content", "Ver contenido", "View content"),
    entry!("hooks.copy_path", "Copiar ruta", "Copy path"),
    entry!("hooks.path_copied", "Ruta copiada", "Path copied"),
    entry!("hooks.run_now", "Ejecutar ahora", "Run now"),
    entry!("hooks.enable", "Activar", "Enable"),
    entry!("hooks.disable", "Desactivar", "Disable"),
    entry!(
        "hooks.content_failed",
        "No se pudo leer el hook",
        "Could not read the hook"
    ),
    entry!(
        "hooks.content_title",
        "Contenido de {hook}",
        "{hook} content"
    ),
    entry!(
        "hooks.read_only",
        "Solo lectura. Para editarlo, ábrelo en tu editor.",
        "Read only. To edit it, open it in your editor."
    ),
    entry!(
        "hooks.truncated",
        "El archivo es muy grande: solo se muestra el principio.",
        "The file is very large: only the beginning is shown."
    ),
    entry!(
        "hooks.install",
        "Instalar hook de ejemplo",
        "Install sample hook"
    ),
    entry!(
        "hooks.install_hint",
        "Instala un commit-msg que valida Conventional Commits",
        "Installs a commit-msg hook that validates Conventional Commits"
    ),
    entry!(
        "hooks.install_exists",
        "Ya hay un commit-msg: Arka no lo sobrescribe",
        "There is already a commit-msg hook: Arka won't overwrite it"
    ),
    entry!(
        "hooks.install_title",
        "Instalar el hook de ejemplo de Arka",
        "Install Arka's sample hook"
    ),
    entry!(
        "hooks.install_summary",
        "Se creará un hook commit-msg ejecutable que rechaza los mensajes que no siguen Conventional Commits (p. ej. «feat(ui): …»).",
        "An executable commit-msg hook will be created that rejects messages not following Conventional Commits (e.g. \"feat(ui): …\")."
    ),
    entry!(
        "hooks.install_never_overwrites",
        "Si ya existe un commit-msg (activo o desactivado) no se toca y la instalación se cancela.",
        "If a commit-msg hook already exists (active or disabled) it's left untouched and the install is cancelled."
    ),
    entry!(
        "hooks.installed",
        "Hook de ejemplo instalado",
        "Sample hook installed"
    ),
    entry!(
        "hooks.install_failed",
        "No se pudo instalar el hook",
        "Could not install the hook"
    ),
    entry!("hooks.enable_title", "Activar {hook}", "Enable {hook}"),
    entry!("hooks.disable_title", "Desactivar {hook}", "Disable {hook}"),
    entry!(
        "hooks.enable_summary",
        "El hook recupera su nombre y git volverá a ejecutarlo.",
        "The hook gets its name back and git will run it again."
    ),
    entry!(
        "hooks.disable_summary",
        "El hook se renombra y git dejará de ejecutarlo hasta que lo reactives.",
        "The hook is renamed and git will stop running it until you enable it again."
    ),
    entry!(
        "hooks.reversible",
        "Es reversible: el contenido no cambia y se reactiva desde esta misma vista.",
        "It's reversible: the content doesn't change and you can enable it again from this view."
    ),
    entry!("hooks.enabled_done", "Hook activado", "Hook enabled"),
    entry!("hooks.disabled_done", "Hook desactivado", "Hook disabled"),
    entry!(
        "hooks.toggle_failed",
        "No se pudo cambiar el hook",
        "Could not change the hook"
    ),
    entry!("hooks.run_title", "Ejecutar {hook}", "Run {hook}"),
    entry!("hooks.step_result", "Resultado", "Result"),
    entry!(
        "hooks.run_summary",
        "Se ejecutará solo el hook, sin lanzar la operación de git que lo contiene:",
        "Only the hook will run, without launching the git operation that contains it:"
    ),
    entry!(
        "hooks.run_direct",
        "Se ejecuta el script directamente desde la raíz del repositorio.",
        "The script runs directly from the repository root."
    ),
    entry!(
        "hooks.test_message",
        "Mensaje de commit de prueba",
        "Test commit message"
    ),
    entry!(
        "hooks.run_warning",
        "El hook se ejecuta con tus permisos y puede modificar archivos. Revisa su contenido si no lo conoces.",
        "The hook runs with your permissions and may modify files. Check its content if you don't know it."
    ),
    entry!(
        "hooks.run_failed",
        "No se pudo ejecutar el hook",
        "Could not run the hook"
    ),
    entry!(
        "hooks.exit_code",
        "Código de salida {code}",
        "Exit code {code}"
    ),
    entry!("hooks.copy_output", "Copiar salida", "Copy output"),
    entry!("hooks.no_output", "Sin salida.", "No output."),
    entry!("hooks.show_full", "Ver salida completa", "View full output"),
    entry!("hooks.show_less", "Ver menos", "Show less"),
    entry!(
        "hooks.failure_title",
        "El hook {hook} ha fallado",
        "The {hook} hook failed"
    ),
    entry!(
        "hooks.failure_hint",
        "git ejecutó {hook} y terminó con error, así que la operación no se ha completado. Corrige lo que indica su salida y reintenta.",
        "git ran {hook} and it exited with an error, so the operation wasn't completed. Fix what its output says and retry."
    ),
    entry!(
        "hooks.never_skipped",
        "Arka no salta los hooks. Si necesitas evitarlo, desactívalo a mano desde la vista Hooks.",
        "Arka never skips hooks. If you need to bypass one, disable it yourself from the Hooks view."
    ),
    entry!("hooks.retry", "Reintentar", "Retry"),
    entry!(
        "changes.hooks_notice",
        "Al hacer commit se ejecutarán estos hooks: {hooks}",
        "Committing will run these hooks: {hooks}"
    ),
    entry!("changes.hooks_manage", "Ver hooks", "View hooks"),
    // ─────────── F-31 · Verificación de firmas ───────────
    entry!("signature.aria", "Firma", "Signature"),
    entry!("signature.section", "Firma", "Signature"),
    entry!("signature.good", "Firma verificada", "Verified signature"),
    entry!("signature.bad", "Firma inválida", "Invalid signature"),
    entry!(
        "signature.untrusted",
        "Firma no confiable",
        "Untrusted signature"
    ),
    entry!(
        "signature.expired_signature",
        "Firma caducada",
        "Expired signature"
    ),
    entry!("signature.expired_key", "Clave caducada", "Expired key"),
    entry!("signature.revoked_key", "Clave revocada", "Revoked key"),
    entry!("signature.cannot_check", "Clave desconocida", "Unknown key"),
    entry!("signature.unsigned", "Sin firma", "Unsigned"),
    entry!(
        "signature.explain_good",
        "La clave es de confianza en tu llavero GPG y el contenido no ha cambiado desde que se firmó.",
        "The key is trusted in your GPG keyring and the content has not changed since it was signed."
    ),
    entry!(
        "signature.explain_good_ssh",
        "La clave SSH está en allowed_signers para este firmante y el contenido no ha cambiado.",
        "The SSH key is in allowed_signers for this signer and the content has not changed."
    ),
    entry!(
        "signature.explain_bad",
        "El contenido no coincide con la firma: puede haber sido manipulado después de firmarse.",
        "The content does not match the signature: it may have been tampered with after signing."
    ),
    entry!(
        "signature.explain_untrusted",
        "La firma es correcta, pero la clave no es de confianza en tu llavero GPG.",
        "The signature is correct, but the key is not trusted in your GPG keyring."
    ),
    entry!(
        "signature.explain_untrusted_ssh",
        "La firma es correcta, pero la clave SSH no está en allowed_signers para este firmante.",
        "The signature is correct, but the SSH key is not in allowed_signers for this signer."
    ),
    entry!(
        "signature.explain_expired_signature",
        "La firma es correcta, pero ha caducado.",
        "The signature is correct, but it has expired."
    ),
    entry!(
        "signature.explain_expired_key",
        "La firma es correcta, pero se hizo con una clave que ya ha caducado.",
        "The signature is correct, but it was made with a key that has expired."
    ),
    entry!(
        "signature.explain_revoked_key",
        "La firma es correcta, pero la clave ha sido revocada.",
        "The signature is correct, but the key has been revoked."
    ),
    entry!(
        "signature.explain_cannot_check",
        "Falta la clave pública en tu llavero, así que no se puede comprobar. Arka no descarga claves de keyservers.",
        "The public key is missing from your keyring, so it cannot be checked. Arka does not download keys from keyservers."
    ),
    entry!(
        "signature.explain_cannot_check_ssh",
        "No se puede comprobar: configura gpg.ssh.allowedSignersFile para verificar firmas SSH.",
        "Cannot check: set gpg.ssh.allowedSignersFile to verify SSH signatures."
    ),
    entry!("signature.signer", "Firmante", "Signer"),
    entry!("signature.key", "Clave", "Key"),
    entry!("signature.fingerprint", "Huella", "Fingerprint"),
    entry!("signature.trust", "Confianza", "Trust"),
    entry!("signature.trust_ultimate", "Absoluta", "Ultimate"),
    entry!("signature.trust_full", "Total", "Full"),
    entry!("signature.trust_marginal", "Marginal", "Marginal"),
    entry!("signature.trust_never", "Ninguna", "Never"),
    entry!("signature.trust_unknown", "Sin definir", "Unknown"),
    entry!("signature.trust_expired", "Caducada", "Expired"),
    entry!("signature.trust_revoked", "Revocada", "Revoked"),
    entry!("signature.trust_invalid", "No válida", "Invalid"),
    entry!("signature.trust_disabled", "Desactivada", "Disabled"),
    entry!("signature.date", "Fecha de la firma", "Signed on"),
    entry!(
        "signature.tag_title",
        "Firma del tag {name}",
        "Signature of tag {name}"
    ),
    entry!("settings.signatures", "Firmas", "Signatures"),
    entry!(
        "settings.signatures_intro",
        "Arka verifica en segundo plano las firmas GPG y SSH de los commits visibles y de los tags anotados.",
        "Arka verifies the GPG and SSH signatures of visible commits and annotated tags in the background."
    ),
    entry!(
        "settings.signature_badges",
        "Mostrar insignias de firma en el historial",
        "Show signature badges in the history"
    ),
    entry!(
        "settings.signature_badges_help",
        "Verde: firma verificada. Ámbar: firma correcta de una clave no confiable, caducada, revocada o desconocida. Rojo: firma inválida. Sin insignia: sin firma.",
        "Green: verified signature. Amber: correct signature from an untrusted, expired, revoked or unknown key. Red: invalid signature. No badge: unsigned."
    ),
    entry!(
        "settings.gnupg_home",
        "Carpeta de GnuPG (GNUPGHOME)",
        "GnuPG folder (GNUPGHOME)"
    ),
    entry!(
        "settings.gnupg_home_help",
        "Déjalo vacío para usar el de tu sistema. Al cambiarlo, las firmas se vuelven a verificar.",
        "Leave it empty to use your system one. Changing it re-verifies the signatures."
    ),
    entry!(
        "settings.trusted_keys",
        "Claves de confianza conocidas",
        "Known trusted keys"
    ),
    entry!(
        "settings.trusted_keys_loading",
        "Leyendo claves…",
        "Reading keys…"
    ),
    entry!("settings.gpg_keys", "Llavero GPG", "GPG keyring"),
    entry!(
        "settings.ssh_keys",
        "Firmantes SSH (allowed_signers)",
        "SSH signers (allowed_signers)"
    ),
    entry!(
        "settings.gpg_missing",
        "gpg no está instalado: las firmas GPG no se pueden verificar.",
        "gpg is not installed: GPG signatures cannot be verified."
    ),
    entry!(
        "settings.gpg_no_keys",
        "No hay claves en este llavero.",
        "There are no keys in this keyring."
    ),
    entry!(
        "settings.ssh_no_allowed",
        "gpg.ssh.allowedSignersFile no está configurado.",
        "gpg.ssh.allowedSignersFile is not set."
    ),
    entry!(
        "settings.ssh_no_keys",
        "El archivo allowed_signers no tiene firmantes.",
        "The allowed_signers file has no signers."
    ),
    entry!(
        "settings.signatures_note",
        "La lista es de solo lectura: crea o importa claves con gpg o ssh-keygen y vuelve a cargarla.",
        "This list is read-only: create or import keys with gpg or ssh-keygen and reload it."
    ),
    // ─────────── F-30 · Comparar refs ───────────
    entry!("repo.compare", "Comparar", "Compare"),
    entry!("repo.compare_with", "Comparar con…", "Compare with…"),
    entry!(
        "repo.compare_with_aria",
        "Comparar {name} con otra rama",
        "Compare {name} with another branch"
    ),
    entry!(
        "commands.compare",
        "Comparar ramas, tags o commits",
        "Compare branches, tags or commits"
    ),
    // ─────────── F-33 · Revisión de código ───────────
    entry!("repo.review", "Revisión", "Review"),
    entry!("repo.review_branch", "Revisar rama", "Review branch"),
    entry!("github.review_pr", "Revisar", "Review"),
    entry!("review.title", "Revisión", "Review"),
    entry!(
        "review.subtitle",
        "Elige un commit para revisar sus archivos o retoma una revisión por PR.",
        "Pick a commit to review its files or resume a review by PR."
    ),
    entry!(
        "review.loading",
        "Cargando la revisión…",
        "Loading the review…"
    ),
    entry!("review.base", "Base", "Base"),
    entry!("review.head", "Rama revisada", "Reviewed branch"),
    entry!(
        "review.swap",
        "Intercambiar base y rama revisada",
        "Swap base and reviewed branch"
    ),
    entry!("review.open", "Revisar", "Review"),
    entry!(
        "review.refs_required",
        "Indica la base y la rama que quieres revisar",
        "Enter the base and the branch you want to review"
    ),
    entry!(
        "review.progress",
        "{n} / {total} revisados",
        "{n} / {total} reviewed"
    ),
    entry!(
        "review.progress_label",
        "Progreso de la revisión",
        "Review progress"
    ),
    entry!("review.filter", "Filtrar archivos", "Filter files"),
    entry!("review.filter_all", "Todos", "All"),
    entry!("review.filter_pending", "Pendientes", "Pending"),
    entry!("review.filter_reviewed", "Revisados", "Reviewed"),
    entry!("review.files", "Archivos", "Files"),
    entry!(
        "review.no_files",
        "No hay archivos cambiados",
        "No changed files"
    ),
    entry!(
        "review.no_files_filter",
        "Ningún archivo con este filtro",
        "No files match this filter"
    ),
    entry!("review.reviewed", "Revisado", "Reviewed"),
    entry!(
        "review.reviewed_aria",
        "Revisado: {path}",
        "Reviewed: {path}"
    ),
    entry!(
        "review.changed_since",
        "Cambió desde tu revisión",
        "Changed since your review"
    ),
    entry!(
        "review.changed_hint",
        "Lo marcaste como revisado, pero tiene commits nuevos",
        "You marked it as reviewed, but it has new commits"
    ),
    entry!(
        "review.mark_failed",
        "No se pudo guardar el estado del archivo",
        "Couldn't save the file state"
    ),
    entry!("review.diff", "Diferencias", "Differences"),
    entry!(
        "review.select_file",
        "Elige un archivo para ver sus cambios",
        "Pick a file to see its changes"
    ),
    entry!(
        "review.comment_line",
        "Comentar la línea {line}",
        "Comment on line {line}"
    ),
    entry!(
        "review.comment_on",
        "Comentario en la línea {line}",
        "Comment on line {line}"
    ),
    entry!(
        "review.comment_placeholder",
        "Escribe tu comentario…",
        "Write your comment…"
    ),
    entry!("review.add_draft", "Añadir borrador", "Add draft"),
    entry!("review.save_draft", "Guardar borrador", "Save draft"),
    entry!("review.delete_draft", "Eliminar", "Delete"),
    entry!(
        "review.delete_draft_confirm_title",
        "¿Eliminar el borrador?",
        "Delete the draft?"
    ),
    entry!(
        "review.delete_draft_confirm_warning",
        "El comentario en borrador se elimina y no se publicará. No se puede deshacer.",
        "The draft comment is deleted and will not be published. This cannot be undone."
    ),
    entry!(
        "review.draft_failed",
        "No se pudo guardar el borrador",
        "Couldn't save the draft"
    ),
    entry!("review.draft_badge", "Borrador", "Draft"),
    entry!("review.open_on_github", "Ver en GitHub", "View on GitHub"),
    entry!("review.side_left", "(versión base)", "(base version)"),
    entry!("review.side_right", "(versión nueva)", "(new version)"),
    entry!("review.comments", "Comentarios", "Comments"),
    entry!("review.drafts", "Mis borradores", "My drafts"),
    entry!(
        "review.no_drafts",
        "Pulsa «+» en una línea del diff para comentar",
        "Press «+» on a diff line to comment"
    ),
    entry!(
        "review.published_comments",
        "Comentarios en la PR",
        "Comments on the PR"
    ),
    entry!(
        "review.no_published",
        "La PR no tiene comentarios de revisión",
        "The PR has no review comments"
    ),
    entry!("review.fix_pending", "Pendiente", "Pending"),
    entry!(
        "review.fix_pending_hint",
        "Hay commits nuevos, pero no tocan las líneas comentadas",
        "There are new commits, but they don't touch the commented lines"
    ),
    entry!(
        "review.fix_fixed",
        "Posiblemente corregido",
        "Possibly fixed"
    ),
    entry!(
        "review.fix_fixed_hint",
        "Las líneas comentadas cambiaron desde el comentario",
        "The commented lines changed since the comment"
    ),
    entry!("review.ai_all", "Revisar con IA", "Review with AI"),
    entry!(
        "review.ai_file",
        "Revisar archivo con IA",
        "Review file with AI"
    ),
    entry!(
        "review.ai_suggestions",
        "Sugerencias de la IA",
        "AI suggestions"
    ),
    entry!(
        "review.ai_hint",
        "Las sugerencias no se publican: acéptalas como borrador, edítalas o descártalas.",
        "Suggestions are never published: accept them as drafts, edit or discard them."
    ),
    entry!(
        "review.ai_nothing",
        "La IA no encontró nada que comentar",
        "The AI found nothing to comment on"
    ),
    entry!(
        "review.ai_incomplete",
        "La respuesta de la IA llegó incompleta: pueden faltar hallazgos. Prueba con menos archivos o con otro modelo.",
        "The AI reply was incomplete: some findings may be missing. Try fewer files or another model."
    ),
    entry!(
        "review.ai_failed",
        "No se pudo revisar con IA",
        "Couldn't review with AI"
    ),
    entry!("review.severity_error", "Error", "Error"),
    entry!("review.severity_warning", "Aviso", "Warning"),
    entry!("review.severity_info", "Info", "Info"),
    entry!("review.suggestion_label", "Sugerencia", "Suggestion"),
    entry!("review.accept", "Aceptar", "Accept"),
    entry!("review.discard", "Descartar", "Discard"),
    entry!(
        "review.publish",
        "Publicar revisión ({n})…",
        "Publish review ({n})…"
    ),
    entry!(
        "review.publish_title",
        "Publicar revisión en la PR #{number}",
        "Publish review on PR #{number}"
    ),
    entry!(
        "review.publish_summary",
        "Se enviarán {n} comentarios como una única revisión de la PR #{number}.",
        "{n} comments will be sent as a single review of PR #{number}."
    ),
    entry!(
        "review.publish_body",
        "Comentario general (opcional)",
        "Overall comment (optional)"
    ),
    entry!(
        "review.publish_warning",
        "Vas a publicar {n} comentarios en GitHub (PR #{number}). Todo el que tenga acceso a la PR los verá.",
        "You're about to publish {n} comments on GitHub (PR #{number}). Everyone with access to the PR will see them."
    ),
    entry!(
        "review.publish_confirm",
        "Publicar revisión",
        "Publish review"
    ),
    entry!(
        "review.published",
        "Revisión publicada: {n} comentarios en la PR #{number}",
        "Review published: {n} comments on PR #{number}"
    ),
    entry!("compare.title", "Comparar", "Compare"),
    entry!(
        "compare.subtitle",
        "Elige dos ramas, etiquetas o commits. Verás qué aporta cada lado y qué archivos cambian.",
        "Choose two branches, tags or commits to see unique commits and changed files."
    ),
    entry!("compare.base", "Base de referencia", "Reference base"),
    entry!("compare.compared", "Cambios de", "Changes from"),
    entry!(
        "compare.ref_placeholder",
        "Rama, tag o commit",
        "Branch, tag or commit"
    ),
    entry!(
        "compare.swap",
        "Intercambiar base y comparada",
        "Swap base and compared"
    ),
    entry!("compare.run", "Comparar", "Compare"),
    entry!("compare.recent", "Recientes", "Recent"),
    entry!(
        "compare.refs_required",
        "Indica la base y la ref que quieres comparar.",
        "Enter the base and the ref to compare."
    ),
    entry!("compare.loading", "Comparando…", "Comparing…"),
    entry!(
        "compare.empty",
        "Elige dos ramas, tags o commits para compararlos",
        "Pick two branches, tags or commits to compare them"
    ),
    entry!("compare.state_identical", "Iguales", "Identical"),
    entry!(
        "compare.state_fast_forward",
        "Avance rápido posible",
        "Fast-forward possible"
    ),
    entry!(
        "compare.state_behind",
        "Ya integrada en la base",
        "Already in the base"
    ),
    entry!("compare.state_diverged", "Divergidas", "Diverged"),
    entry!(
        "compare.ahead_hint",
        "Commits de la comparada que no están en la base",
        "Commits in the compared ref that are not in the base"
    ),
    entry!(
        "compare.behind_hint",
        "Commits de la base que no están en la comparada",
        "Commits in the base that are not in the compared ref"
    ),
    entry!("compare.merge_base", "Base común", "Merge base"),
    entry!(
        "compare.no_merge_base",
        "sin ancestro común",
        "no common ancestor"
    ),
    entry!(
        "compare.actions",
        "Acciones de la comparación",
        "Comparison actions"
    ),
    entry!("compare.create_pr", "Crear PR", "Create PR"),
    entry!(
        "compare.ask_assistant",
        "Preguntar al asistente",
        "Ask the assistant"
    ),
    entry!("compare.merge", "Fusionar…", "Merge…"),
    entry!(
        "compare.merge_ff",
        "Fusionar solo con avance rápido…",
        "Merge --ff-only…"
    ),
    entry!("compare.rebase", "Rebase…", "Rebase…"),
    entry!(
        "compare.truncated",
        "Hay más commits de los que se muestran: solo se listan los 500 más recientes de cada lado.",
        "There are more commits than shown: only the 500 most recent on each side are listed."
    ),
    entry!(
        "compare.filters",
        "Filtros de la comparación",
        "Comparison filters"
    ),
    entry!("compare.author", "Autor", "Author"),
    entry!("compare.all_authors", "Todos los autores", "All authors"),
    entry!(
        "compare.both_sides",
        "Solo archivos cambiados en ambos lados",
        "Only files changed on both sides"
    ),
    entry!("compare.only_in", "Solo en {ref}", "Only in {ref}"),
    entry!("compare.shown_of", "{n} de {total}", "{n} of {total}"),
    entry!(
        "compare.no_commits",
        "Sin commits propios",
        "No own commits"
    ),
    entry!(
        "compare.open_commit",
        "Abrir el commit {hash} en el Historial",
        "Open commit {hash} in History"
    ),
    entry!("compare.files", "Archivos cambiados", "Changed files"),
    entry!(
        "compare.no_files",
        "No hay archivos con estos filtros",
        "No files match these filters"
    ),
    entry!("compare.diff", "Diff del archivo", "File diff"),
    // ─────────── F-25.3–F-25.6 · Reflog: diff, perdidos, aviso y limpieza (#199) ───────────
    entry!(
        "reflog.view_diff",
        "Ver cambios respecto a HEAD",
        "View changes against HEAD"
    ),
    entry!("reflog.copy_hash", "Copiar hash", "Copy hash"),
    entry!(
        "reflog.hash_copied",
        "Hash copiado: {hash}",
        "Hash copied: {hash}"
    ),
    entry!(
        "reflog.diff_title",
        "De HEAD a {target}",
        "From HEAD to {target}"
    ),
    entry!(
        "reflog.diff_own_title",
        "Cambios del commit {target}",
        "Changes in commit {target}"
    ),
    entry!(
        "reflog.diff_hint",
        "Lo que cambiaría si restauras a esta entrada (git diff HEAD <entrada>). No se modifica nada.",
        "What would change if you restore to this entry (git diff HEAD <entry>). Nothing is modified."
    ),
    entry!(
        "reflog.diff_own_hint",
        "Cambios que introduce este commit perdido (git show). No se modifica nada.",
        "Changes introduced by this lost commit (git show). Nothing is modified."
    ),
    entry!(
        "reflog.diff_truncated",
        "El diff es muy grande y se muestra recortado.",
        "The diff is very large and is shown truncated."
    ),
    entry!(
        "reflog.diff_empty",
        "Sin diferencias con HEAD",
        "No differences with HEAD"
    ),
    entry!("reflog.lost_title", "Commits perdidos", "Lost commits"),
    entry!(
        "reflog.lost_hint",
        "Busca commits que ya no alcanza ninguna rama ni tag (git fsck --no-reflogs). Puede tardar en repositorios grandes.",
        "Look for commits no branch or tag reaches anymore (git fsck --no-reflogs). It may take a while on large repositories."
    ),
    entry!(
        "reflog.lost_search",
        "Buscar commits perdidos",
        "Find lost commits"
    ),
    entry!(
        "reflog.lost_empty",
        "No hay commits perdidos.",
        "There are no lost commits."
    ),
    entry!(
        "reflog.lost_inspect",
        "Inspeccionar el commit",
        "Inspect the commit"
    ),
    entry!(
        "reflog.lost_recover",
        "Recuperar creando una rama",
        "Recover by creating a branch"
    ),
    entry!(
        "reflog.lost_failed",
        "No se pudieron buscar los commits perdidos",
        "Could not look for lost commits"
    ),
    entry!(
        "reflog.hint_title",
        "Puedes deshacerlo desde Reflog",
        "You can undo this from Reflog"
    ),
    entry!("reflog.hint_open", "Abrir Reflog", "Open Reflog"),
    entry!("settings.advanced", "Avanzado", "Advanced"),
    entry!(
        "settings.advanced_intro",
        "Operaciones poco habituales que borran información. Cada una pide confirmación escrita.",
        "Uncommon operations that delete information. Each one asks for a typed confirmation."
    ),
    entry!(
        "reflog.expire_title",
        "Limpiar el reflog",
        "Clean up the reflog"
    ),
    entry!(
        "reflog.expire_intro",
        "Borra entradas antiguas del reflog de todas las referencias (git reflog expire). Después no podrás recuperar desde Reflog lo que quede fuera.",
        "Deletes old reflog entries of every reference (git reflog expire). Afterwards you cannot recover from Reflog what falls outside."
    ),
    entry!(
        "reflog.expire_no_repo",
        "Abre un repositorio para poder limpiar su reflog.",
        "Open a repository to clean up its reflog."
    ),
    entry!("reflog.expire_repo_label", "Repositorio", "Repository"),
    entry!(
        "reflog.expire_days",
        "Entradas a borrar",
        "Entries to delete"
    ),
    entry!("reflog.expire_days_all", "Todas", "All"),
    entry!(
        "reflog.expire_days_n",
        "Más antiguas de {days} días",
        "Older than {days} days"
    ),
    entry!(
        "reflog.expire_open",
        "Limpiar el reflog…",
        "Clean up the reflog…"
    ),
    entry!(
        "reflog.expire_repo",
        "Repositorio: {repo}",
        "Repository: {repo}"
    ),
    entry!(
        "reflog.expire_all",
        "Se borrarán todas las entradas del reflog.",
        "Every reflog entry will be deleted."
    ),
    entry!(
        "reflog.expire_older",
        "Se borrarán las entradas de más de {days} días.",
        "Entries older than {days} days will be deleted."
    ),
    entry!(
        "reflog.expire_warning",
        "No se puede deshacer: los commits que solo sostenía el reflog podrán desaparecer en la próxima recolección de basura.",
        "This cannot be undone: commits only the reflog kept may disappear on the next garbage collection."
    ),
    entry!(
        "reflog.expire_type",
        "Escribe «{name}» para confirmar.",
        "Type “{name}” to confirm."
    ),
    entry!(
        "reflog.expire_type_label",
        "Nombre del repositorio",
        "Repository name"
    ),
    entry!(
        "reflog.expire_confirm",
        "Limpiar el reflog",
        "Clean up the reflog"
    ),
    entry!("reflog.expire_done", "Reflog limpiado", "Reflog cleaned up"),
    entry!(
        "reflog.expire_failed",
        "No se pudo limpiar el reflog",
        "Could not clean up the reflog"
    ),
    // ─────────── F-26.3–F-26.7 · Submódulos: rama, añadir, quitar, remoto y enlaces (#200) ───────────
    entry!("submodules.nested", "anidado", "nested"),
    entry!(
        "submodules.branch_hint",
        "Rama configurada en .gitmodules",
        "Branch configured in .gitmodules"
    ),
    entry!(
        "submodules.tracking_hint",
        "Commits por delante / por detrás de su rama remota (según la última vez que se trajo el submódulo)",
        "Commits ahead / behind its remote branch (as of the submodule's last fetch)"
    ),
    entry!("submodules.add", "Añadir submódulo…", "Add submodule…"),
    entry!(
        "submodules.add_title",
        "Añadir un submódulo",
        "Add a submodule"
    ),
    entry!(
        "submodules.add_url",
        "URL del repositorio",
        "Repository URL"
    ),
    entry!(
        "submodules.add_path",
        "Ruta en este repositorio",
        "Path in this repository"
    ),
    entry!(
        "submodules.add_path_help",
        "Relativa a la raíz y libre: no puede existir ni estar en el índice.",
        "Relative to the root and free: it cannot exist or be in the index."
    ),
    entry!(
        "submodules.add_branch",
        "Rama (opcional)",
        "Branch (optional)"
    ),
    entry!(
        "submodules.add_branch_help",
        "Se guarda en .gitmodules y la usa «Actualizar al remoto».",
        "Saved in .gitmodules and used by “Update to remote”."
    ),
    entry!(
        "submodules.add_summary",
        "Se añadirá {url} en {path}.",
        "{url} will be added at {path}."
    ),
    entry!(
        "submodules.add_exists",
        "Ya hay algo en esa ruta. Vuelve atrás y elige otra.",
        "Something already exists at that path. Go back and choose another."
    ),
    entry!(
        "submodules.add_no_commit",
        "No se hace commit: el cambio queda preparado para revisarlo en Cambios.",
        "Nothing is committed: the change is staged for you to review in Changes."
    ),
    entry!(
        "submodules.add_confirm",
        "Añadir submódulo",
        "Add submodule"
    ),
    entry!(
        "submodules.added",
        "Submódulo añadido en {path}",
        "Submodule added at {path}"
    ),
    entry!(
        "submodules.add_failed",
        "No se pudo añadir el submódulo",
        "Could not add the submodule"
    ),
    entry!(
        "submodules.remove_one",
        "Quitar el submódulo…",
        "Remove the submodule…"
    ),
    entry!(
        "submodules.remove_title",
        "Quitar un submódulo",
        "Remove a submodule"
    ),
    entry!(
        "submodules.remove_keep_files",
        "Conservar los archivos en disco",
        "Keep the files on disk"
    ),
    entry!(
        "submodules.remove_keep_files_on",
        "Solo se deja de registrar: la carpeta y su contenido se quedan donde están.",
        "It is only unregistered: the folder and its contents stay where they are."
    ),
    entry!(
        "submodules.remove_keep_files_off",
        "Se desinicializa y se borra su carpeta (git submodule deinit + git rm).",
        "It is deinitialized and its folder is deleted (git submodule deinit + git rm)."
    ),
    entry!(
        "submodules.remove_keep_gitmodules",
        "Conservar su entrada en .gitmodules",
        "Keep its entry in .gitmodules"
    ),
    entry!(
        "submodules.remove_no_commit",
        "No se hace commit: los cambios quedan preparados en Cambios.",
        "Nothing is committed: the changes stay staged in Changes."
    ),
    entry!(
        "submodules.remove_type",
        "Escribe «{path}» para confirmar.",
        "Type “{path}” to confirm."
    ),
    entry!(
        "submodules.remove_type_label",
        "Ruta del submódulo",
        "Submodule path"
    ),
    entry!(
        "submodules.remove_confirm",
        "Quitar submódulo",
        "Remove submodule"
    ),
    entry!(
        "submodules.removed",
        "Submódulo {path} quitado",
        "Submodule {path} removed"
    ),
    entry!(
        "submodules.remove_failed",
        "No se pudo quitar el submódulo",
        "Could not remove the submodule"
    ),
    entry!(
        "submodules.remote_one",
        "Actualizar al remoto…",
        "Update to remote…"
    ),
    entry!(
        "submodules.remote_title",
        "Actualizar {path} al remoto",
        "Update {path} to remote"
    ),
    entry!(
        "submodules.remote_range",
        "De {from} a {to} ({upstream})",
        "From {from} to {to} ({upstream})"
    ),
    entry!(
        "submodules.remote_hint",
        "El rango se calcula con lo último que se trajo del submódulo; al confirmar, git vuelve a traer el remoto.",
        "The range uses the submodule's last fetch; on confirm, git fetches the remote again."
    ),
    entry!(
        "submodules.remote_up_to_date",
        "El submódulo ya está en el último commit de su rama remota.",
        "The submodule is already at the latest commit of its remote branch."
    ),
    entry!(
        "submodules.remote_commits",
        "Commits que se incorporan",
        "Incoming commits"
    ),
    entry!(
        "submodules.remote_more",
        "…y más commits que no se muestran.",
        "…and more commits not shown."
    ),
    entry!(
        "submodules.remote_confirm",
        "Actualizar al remoto",
        "Update to remote"
    ),
    entry!(
        "submodules.remote_done",
        "{path} apunta al último commit remoto",
        "{path} points to the latest remote commit"
    ),
    entry!(
        "submodules.remote_failed",
        "No se pudo actualizar al remoto",
        "Could not update to remote"
    ),
    entry!(
        "submodules.open_terminal",
        "Abrir en la terminal",
        "Open in the terminal"
    ),
    entry!(
        "submodules.view_link",
        "Ver en Dependencias",
        "View in Dependencies"
    ),
    entry!(
        "submodules.pointer_change",
        "Cambio de puntero de submódulo: {from} → {to}",
        "Submodule pointer change: {from} → {to}"
    ),
    // ─────────── F-25.7–F-25.8 · Reflog: línea de tiempo, detalle y «Recuperar estado» (#228) ───────────
    entry!("reflog.metrics", "Resumen del reflog", "Reflog summary"),
    entry!("reflog.metric_movements", "Movimientos", "Movements"),
    entry!(
        "reflog.metric_movements_hint",
        "Cambios de HEAD registrados",
        "Recorded HEAD changes"
    ),
    entry!("reflog.metric_current", "Estado actual", "Current state"),
    entry!(
        "reflog.metric_current_hint",
        "Commit al que apunta HEAD",
        "Commit HEAD points to"
    ),
    entry!(
        "reflog.metric_previous",
        "Puntos anteriores",
        "Previous points"
    ),
    entry!(
        "reflog.metric_previous_hint",
        "Estados distintos a los que puedes volver",
        "Distinct states you can go back to"
    ),
    entry!(
        "reflog.filters",
        "Filtrar por operación",
        "Filter by operation"
    ),
    entry!("reflog.filter_all", "Todos", "All"),
    entry!("reflog.filter_commits", "Commits", "Commits"),
    entry!(
        "reflog.filter_merge_pull",
        "Fusión / Actualización",
        "Merge / Pull"
    ),
    entry!("reflog.filter_reset", "Reset", "Reset"),
    entry!("reflog.filter_rebase", "Rebase", "Rebase"),
    entry!("reflog.filter_checkout", "Cambio de rama", "Checkout"),
    entry!("reflog.search", "Buscar en el reflog", "Search the reflog"),
    entry!(
        "reflog.search_placeholder",
        "Hash, mensaje o referencia…",
        "Hash, message or ref…"
    ),
    entry!(
        "reflog.no_matches",
        "Ningún movimiento coincide con el filtro",
        "No movement matches the filter"
    ),
    entry!("reflog.head_badge", "HEAD actual", "Current HEAD"),
    entry!(
        "reflog.detail_empty",
        "Elige un movimiento para ver su detalle",
        "Pick a movement to see its details"
    ),
    entry!("reflog.detail_ref", "Referencia", "Reference"),
    entry!("reflog.detail_commit", "Commit", "Commit"),
    entry!("reflog.detail_operation", "Operación", "Operation"),
    entry!("reflog.detail_date", "Fecha", "Date"),
    entry!("reflog.detail_expiry", "Caducidad", "Expiry"),
    entry!(
        "reflog.compare_head",
        "Comparar con HEAD",
        "Compare with HEAD"
    ),
    entry!("reflog.recover", "Recuperar estado", "Recover state"),
    entry!(
        "reflog.recover_hint",
        "Vuelve al movimiento seleccionado con un resumen de lo que cambia",
        "Go back to the selected movement with a summary of what changes"
    ),
    entry!(
        "reflog.recover_here",
        "Recuperar este estado",
        "Recover this state"
    ),
    entry!(
        "reflog.recover_is_head",
        "Este movimiento ya es el estado actual",
        "This movement is already the current state"
    ),
    entry!(
        "reflog.ai_title",
        "¿Por qué se hizo este cambio?",
        "Why was this change made?"
    ),
    entry!(
        "reflog.ai_hint",
        "Pregunta al asistente con el commit adjunto; usa la memoria del repositorio si está indexada.",
        "Ask the assistant with the commit attached; it uses the repository memory if it is indexed."
    ),
    entry!("reflog.ai_ask", "Preguntar", "Ask"),
    entry!(
        "reflog.expiry_title",
        "Caducidad del reflog",
        "Reflog expiry"
    ),
    entry!(
        "reflog.expiry_text",
        "Las entradas se conservan {reachable} y las de commits que ya no alcanza ninguna rama, {unreachable}.",
        "Entries are kept for {reachable}, and those of commits no branch reaches anymore for {unreachable}."
    ),
    entry!(
        "reflog.expiry_default",
        "Son los valores por defecto de git (gc.reflogExpire y gc.reflogExpireUnreachable).",
        "These are git's defaults (gc.reflogExpire and gc.reflogExpireUnreachable)."
    ),
    entry!(
        "reflog.expiry_configured",
        "Valores de gc.reflogExpire y gc.reflogExpireUnreachable de la configuración.",
        "Values of gc.reflogExpire and gc.reflogExpireUnreachable from the configuration."
    ),
    entry!("reflog.expiry_days_one", "{n} día", "{n} day"),
    entry!("reflog.expiry_days_many", "{n} días", "{n} days"),
    entry!("reflog.expiry_never", "sin caducar", "forever"),
    entry!("reflog.expiry_never_entry", "No caduca", "Does not expire"),
    entry!(
        "reflog.expiry_in_one",
        "Caduca en {n} día",
        "Expires in {n} day"
    ),
    entry!(
        "reflog.expiry_in_many",
        "Caduca en {n} días",
        "Expires in {n} days"
    ),
    entry!(
        "reflog.expiry_soon",
        "Caduca en el próximo gc",
        "Expires on the next gc"
    ),
    entry!(
        "reflog.expiry_unknown",
        "Según la configuración de git",
        "Per git configuration"
    ),
    entry!(
        "reflog.expiry_settings",
        "Limpiar el reflog…",
        "Clean the reflog…"
    ),
    entry!("recover.title", "Recuperar estado", "Recover state"),
    entry!("recover.step_changes", "Qué cambia", "What changes"),
    entry!("recover.step_kind", "Tipo de reset", "Reset type"),
    entry!(
        "recover.loading",
        "Calculando qué cambiaría…",
        "Working out what would change…"
    ),
    entry!(
        "recover.same_as_head",
        "Este estado ya es el actual: no hay nada que recuperar.",
        "This state is already the current one: there is nothing to recover."
    ),
    entry!(
        "recover.in_progress",
        "Hay un rebase, una fusión o un cherry-pick a medias. Termínalo o abórtalo antes de recuperar un estado.",
        "A rebase, merge or cherry-pick is in progress. Finish or abort it before recovering a state."
    ),
    entry!(
        "recover.clean",
        "No hay cambios sin commit: el árbol de trabajo está limpio.",
        "There are no uncommitted changes: the working tree is clean."
    ),
    entry!(
        "recover.dirty_one",
        "{n} archivo con cambios sin commit.",
        "{n} file with uncommitted changes."
    ),
    entry!(
        "recover.dirty_many",
        "{n} archivos con cambios sin commit.",
        "{n} files with uncommitted changes."
    ),
    entry!(
        "recover.dirty_hint",
        "Soft y mixed los conservan; hard los descarta.",
        "Soft and mixed keep them; hard discards them."
    ),
    entry!(
        "recover.leaving_one",
        "{n} commit dejaría de estar en la rama",
        "{n} commit would leave the branch"
    ),
    entry!(
        "recover.leaving_many",
        "{n} commits dejarían de estar en la rama",
        "{n} commits would leave the branch"
    ),
    entry!(
        "recover.leaving_none",
        "Ningún commit sale de la rama.",
        "No commit leaves the branch."
    ),
    entry!(
        "recover.leaving_hint",
        "Seguirán en el reflog y en la rama de seguridad si la creas.",
        "They stay in the reflog, and in the safety branch if you create it."
    ),
    entry!(
        "recover.returning_one",
        "{n} commit vuelve a la rama",
        "{n} commit comes back to the branch"
    ),
    entry!(
        "recover.returning_many",
        "{n} commits vuelven a la rama",
        "{n} commits come back to the branch"
    ),
    entry!(
        "recover.files_one",
        "{n} archivo cambia respecto a HEAD",
        "{n} file changes against HEAD"
    ),
    entry!(
        "recover.files_many",
        "{n} archivos cambian respecto a HEAD",
        "{n} files change against HEAD"
    ),
    entry!("recover.more", "… y más", "… and more"),
    entry!("recover.recommended", "recomendado", "recommended"),
    entry!(
        "recover.backup",
        "Crear antes una rama de seguridad",
        "Create a safety branch first"
    ),
    entry!(
        "recover.backup_hint",
        "Apunta al HEAD actual: si te arrepientes, vuelves a ella sin buscar en el reflog.",
        "It points to the current HEAD: if you change your mind, go back to it without searching the reflog."
    ),
    entry!(
        "recover.backup_name",
        "Nombre de la rama de seguridad",
        "Safety branch name"
    ),
    entry!(
        "recover.no_backup_warning",
        "Sin rama de seguridad, los commits que salen solo quedarán en el reflog hasta que caduquen.",
        "Without a safety branch, the commits that leave will only stay in the reflog until they expire."
    ),
    entry!("recover.summary_kind", "Tipo", "Type"),
    entry!(
        "recover.summary_leaving",
        "Commits que salen",
        "Commits leaving"
    ),
    entry!(
        "recover.summary_files",
        "Archivos que cambian",
        "Files that change"
    ),
    entry!(
        "recover.summary_backup",
        "Rama de seguridad",
        "Safety branch"
    ),
    entry!("recover.summary_no_backup", "Ninguna", "None"),
    entry!(
        "recover.keeps_changes",
        "Tus cambios sin commit se conservan en el árbol de trabajo.",
        "Your uncommitted changes are kept in the working tree."
    ),
    entry!(
        "recover.ack_one",
        "Entiendo que se descartará {n} archivo con cambios sin commit",
        "I understand {n} file with uncommitted changes will be discarded"
    ),
    entry!(
        "recover.ack_many",
        "Entiendo que se descartarán {n} archivos con cambios sin commit",
        "I understand {n} files with uncommitted changes will be discarded"
    ),
    entry!(
        "recover.undo_hint",
        "Podrás deshacerlo desde «Deshacer» o desde el propio Reflog.",
        "You can undo it from «Undo» or from the Reflog itself."
    ),
    entry!("recover.confirm", "Recuperar estado", "Recover state"),
    entry!(
        "recover.done",
        "Estado {hash} recuperado",
        "State {hash} recovered"
    ),
    entry!(
        "recover.done_backup",
        "El estado anterior queda en la rama {branch}.",
        "The previous state is kept in branch {branch}."
    ),
    entry!(
        "recover.failed",
        "No se pudo recuperar el estado",
        "Could not recover the state"
    ),
    // ─────────── F-26.8–F-26.11 · Dependencias: métricas, grafo, LFS y archivos grandes (#229) ───────────
    entry!("deps.title", "Dependencias", "Dependencies"),
    entry!(
        "deps.subtitle",
        "Submódulos y archivos grandes (Git LFS) del repositorio",
        "Submodules and large files (Git LFS) of the repository"
    ),
    entry!(
        "deps.metrics",
        "Resumen de dependencias",
        "Dependencies summary"
    ),
    entry!("deps.metric_submodules", "Submódulos", "Submodules"),
    entry!(
        "deps.metric_submodules_hint",
        "Repositorios incluidos",
        "Included repositories"
    ),
    entry!("deps.metric_nested_one", "{n} anidado", "{n} nested"),
    entry!("deps.metric_nested_many", "{n} anidados", "{n} nested"),
    entry!(
        "deps.metric_dirty_one",
        "{n} con cambios locales",
        "{n} with local changes"
    ),
    entry!(
        "deps.metric_dirty_many",
        "{n} con cambios locales",
        "{n} with local changes"
    ),
    entry!("deps.metric_sync", "Sincronización", "Sync"),
    entry!(
        "deps.metric_updates_one",
        "{n} actualización disponible",
        "{n} update available"
    ),
    entry!(
        "deps.metric_updates_many",
        "{n} actualizaciones disponibles",
        "{n} updates available"
    ),
    entry!(
        "deps.metric_no_updates",
        "Sin actualizaciones pendientes",
        "No pending updates"
    ),
    entry!("deps.metric_lfs", "Git LFS", "Git LFS"),
    entry!(
        "deps.metric_lfs_files_one",
        "{n} archivo gestionado",
        "{n} managed file"
    ),
    entry!(
        "deps.metric_lfs_files_many",
        "{n} archivos gestionados",
        "{n} managed files"
    ),
    entry!("deps.metric_lfs_off", "Sin configurar", "Not set up"),
    entry!(
        "deps.structure",
        "Estructura del repositorio",
        "Repository structure"
    ),
    entry!("deps.main_repo", "repositorio principal", "main repository"),
    entry!("deps.col_repository", "Repositorio", "Repository"),
    entry!("deps.col_commit", "Commit", "Commit"),
    entry!("deps.col_status", "Estado", "Status"),
    entry!("deps.col_actions", "Acciones", "Actions"),
    entry!(
        "deps.empty_title",
        "Este repositorio no tiene submódulos",
        "This repository has no submodules"
    ),
    entry!(
        "deps.empty_hint",
        "Incluye otro repositorio fijado a un commit concreto: librerías compartidas, temas o documentación.",
        "Include another repository pinned to a specific commit: shared libraries, themes or docs."
    ),
    entry!("submodules.add_short", "Añadir submódulo", "Add submodule"),
    entry!("submodules.open_short", "Abrir en Arka", "Open in Arka"),
    entry!("submodules.more", "Más acciones", "More actions"),
    entry!("submodules.dirty", "Cambios locales", "Local changes"),
    entry!(
        "submodules.dirty_hint",
        "Hay archivos modificados o sin seguimiento dentro del submódulo",
        "There are modified or untracked files inside the submodule"
    ),
    entry!(
        "submodules.new_commits_one",
        "Ver {n} commit nuevo",
        "See {n} new commit"
    ),
    entry!(
        "submodules.new_commits_many",
        "Ver {n} commits nuevos",
        "See {n} new commits"
    ),
    entry!(
        "lfs.empty_title",
        "Git LFS sin configurar",
        "Git LFS not set up"
    ),
    entry!("lfs.configure", "Configurar LFS", "Set up LFS"),
    entry!("lfs.manage", "Gestionar patrones", "Manage patterns"),
    entry!(
        "lfs.breakdown",
        "Uso de Git LFS por tipo de archivo",
        "Git LFS usage by file type"
    ),
    entry!("lfs.category_images", "Imágenes", "Images"),
    entry!("lfs.category_media", "Vídeo y audio", "Video and audio"),
    entry!("lfs.category_binaries", "Binarios", "Binaries"),
    entry!("lfs.category_other", "Otros", "Others"),
    entry!("lfs.add_pattern", "Añadir patrón", "Add pattern"),
    entry!("lfs.remove_pattern", "Dejar de gestionar", "Stop tracking"),
    entry!(
        "lfs.configure_title",
        "Configurar Git LFS",
        "Set up Git LFS"
    ),
    entry!("lfs.step_patterns", "Patrones", "Patterns"),
    entry!(
        "lfs.install_local",
        "Activar Git LFS en este repositorio",
        "Enable Git LFS in this repository"
    ),
    entry!(
        "lfs.install_local_hint",
        "Ejecuta «git lfs install --local»: instala los hooks y los filtros solo en este repositorio.",
        "Runs «git lfs install --local»: installs the hooks and filters for this repository only."
    ),
    entry!("lfs.pattern", "Patrón", "Pattern"),
    entry!("lfs.presets", "Sugerencias:", "Suggestions:"),
    entry!("lfs.to_track", "Se añadirán:", "Will be added:"),
    entry!(
        "lfs.to_untrack",
        "Se dejarán de gestionar:",
        "Will stop being tracked:"
    ),
    entry!(
        "lfs.already",
        "Ya estaban gestionados por LFS:",
        "Already tracked by LFS:"
    ),
    entry!(
        "lfs.configure_missing",
        "Instala git-lfs (git-lfs.com) para poder configurarlo.",
        "Install git-lfs (git-lfs.com) to set it up."
    ),
    entry!(
        "lfs.no_migrate",
        "Solo afecta a los archivos que añadas a partir de ahora. Los que ya están en el historial no se migran (eso reescribe la historia: git lfs migrate).",
        "Only files you add from now on are affected. Files already in history are not migrated (that rewrites history: git lfs migrate)."
    ),
    entry!(
        "lfs.no_commit",
        "No se hace commit: .gitattributes queda modificado en Cambios.",
        "No commit is made: .gitattributes stays modified in Changes."
    ),
    entry!("lfs.configure_confirm", "Aplicar", "Apply"),
    entry!("lfs.configured", "Git LFS configurado", "Git LFS set up"),
    entry!(
        "lfs.configured_hint",
        "Revisa .gitattributes en Cambios y haz commit.",
        "Review .gitattributes in Changes and commit it."
    ),
    entry!(
        "lfs.configure_failed",
        "No se pudo configurar Git LFS",
        "Could not set up Git LFS"
    ),
    entry!("lfs.large_title", "Archivos grandes", "Large files"),
    entry!(
        "lfs.large_hint",
        "Busca archivos del último commit y nuevos sin seguimiento que superan 10 MB y no gestiona LFS.",
        "Looks for files in the last commit and new untracked files over 10 MB that LFS does not track."
    ),
    entry!(
        "lfs.large_scan",
        "Buscar archivos grandes",
        "Find large files"
    ),
    entry!(
        "lfs.large_none",
        "No hay archivos de más de {size} fuera de LFS.",
        "There are no files over {size} outside LFS."
    ),
    entry!(
        "lfs.large_suggested",
        "Patrones recomendados:",
        "Recommended patterns:"
    ),
    entry!(
        "lfs.large_track_all",
        "Llevar todos a LFS…",
        "Move all to LFS…"
    ),
    entry!("lfs.large_track", "Usar {pattern}…", "Use {pattern}…"),
    entry!("lfs.large_tracked", "en el commit", "committed"),
    entry!("lfs.large_new", "nuevo", "new"),
    entry!(
        "lfs.large_migrate",
        "Los archivos que ya están en el historial seguirán ocupando espacio: LFS solo se aplica a los cambios nuevos.",
        "Files already in history keep taking space: LFS only applies to new changes."
    ),
    entry!(
        "lfs.large_failed",
        "No se pudieron buscar los archivos grandes",
        "Could not look for large files"
    ),
    // ─────────── F-27.2–F-27.5 · Ignorar: carpeta, editor de reglas y seguimiento (#202) ───────────
    entry!("ignore.scope", "Archivo .gitignore", ".gitignore file"),
    entry!(
        "ignore.scope_root",
        "Raíz del repositorio",
        "Repository root"
    ),
    entry!(
        "ignore.scope_folder",
        "Carpeta del archivo",
        "File's folder"
    ),
    entry!(
        "ignore.already_ignored",
        "Ya está ignorado por «{pattern}» ({file}, línea {line}).",
        "Already ignored by “{pattern}” ({file}, line {line})."
    ),
    entry!("rules.docs", "Formato de los patrones", "Pattern format"),
    entry!("rules.edit", "Reglas de ignorado…", "Ignore rules…"),
    entry!(
        "rules.edit_hint",
        "Editar .gitignore y .gitattributes",
        "Edit .gitignore and .gitattributes"
    ),
    entry!("rules.title", "Editar {file}", "Edit {file}"),
    entry!(
        "rules.file",
        "Archivo de reglas (relativo a la raíz)",
        "Rules file (relative to the root)"
    ),
    entry!("rules.open", "Abrir", "Open"),
    entry!(
        "rules.new_file",
        "El archivo no existe: se creará al guardar.",
        "The file does not exist: it will be created on save."
    ),
    entry!("rules.content", "Contenido del archivo", "File contents"),
    entry!("rules.highlight", "Reglas resaltadas", "Highlighted rules"),
    entry!(
        "rules.exact_hint",
        "Se guarda exactamente lo escrito, con comentarios y líneas en blanco.",
        "Saved exactly as written, comments and blank lines included."
    ),
    entry!("rules.preview", "Ver coincidencias", "Show matches"),
    entry!(
        "rules.preview_failed",
        "No se pudo calcular la vista previa",
        "Could not compute the preview"
    ),
    entry!("rules.matches_one", "{count} archivo", "{count} file"),
    entry!("rules.matches_many", "{count} archivos", "{count} files"),
    entry!("rules.save", "Guardar", "Save"),
    entry!("rules.saved", "{file} guardado", "{file} saved"),
    entry!(
        "rules.save_failed",
        "No se pudo guardar el archivo de reglas",
        "Could not save the rules file"
    ),
    entry!(
        "rules.tracked_title",
        "Archivos con seguimiento que ya se ignoran",
        "Tracked files that are now ignored"
    ),
    entry!(
        "rules.tracked_none",
        "Ningún archivo con seguimiento casa con las reglas.",
        "No tracked file matches the rules."
    ),
    entry!(
        "rules.tracked_found_one",
        "{n} archivo sigue en el repositorio aunque las reglas lo ignoran.",
        "{n} file is still in the repository even though the rules ignore it."
    ),
    entry!(
        "rules.tracked_found_many",
        "{n} archivos siguen en el repositorio aunque las reglas los ignoran.",
        "{n} files are still in the repository even though the rules ignore them."
    ),
    entry!(
        "rules.tracked_more",
        "…y más archivos que no se muestran.",
        "…and more files not shown."
    ),
    entry!("rules.untrack", "Dejar de seguir…", "Stop tracking…"),
    entry!(
        "rules.untrack_title",
        "Dejar de seguir archivos",
        "Stop tracking files"
    ),
    entry!(
        "rules.untrack_summary_one",
        "Se quitará {n} archivo del índice:",
        "{n} file will be removed from the index:"
    ),
    entry!(
        "rules.untrack_summary_many",
        "Se quitarán {n} archivos del índice:",
        "{n} files will be removed from the index:"
    ),
    entry!(
        "rules.untrack_hint",
        "Los archivos se quedan en disco. El cambio queda preparado en Cambios, sin commit.",
        "The files stay on disk. The change is staged in Changes, without a commit."
    ),
    entry!("rules.untrack_confirm", "Dejar de seguir", "Stop tracking"),
    entry!(
        "rules.untracked_one",
        "{n} archivo ya no tiene seguimiento",
        "{n} file is no longer tracked"
    ),
    entry!(
        "rules.untracked_many",
        "{n} archivos ya no tienen seguimiento",
        "{n} files are no longer tracked"
    ),
    entry!(
        "rules.untrack_failed",
        "No se pudo dejar de seguir los archivos",
        "Could not stop tracking the files"
    ),
    // ─────────── Claves SSH (F-32) ───────────
    entry!("settings.ssh_keys_section", "Claves SSH", "SSH keys"),
    entry!(
        "ssh_keys.intro",
        "Crea, carga y prueba tus claves SSH para usar GitHub, GitLab o Bitbucket sin abrir una terminal.",
        "Create, load and test your SSH keys to use GitHub, GitLab or Bitbucket without opening a terminal."
    ),
    entry!(
        "ssh_keys.security",
        "Arka nunca muestra tus claves privadas ni guarda la passphrase: se la da a OpenSSH por SSH_ASKPASS, nunca en la línea de órdenes.",
        "Arka never shows your private keys or stores the passphrase: it hands it to OpenSSH through SSH_ASKPASS, never on the command line."
    ),
    entry!("ssh_keys.loading", "Leyendo ~/.ssh…", "Reading ~/.ssh…"),
    entry!(
        "ssh_keys.none",
        "No hay claves SSH todavía. Genera una para empezar.",
        "No SSH keys yet. Generate one to get started."
    ),
    entry!(
        "ssh_keys.agent_hint",
        "Las claves cargadas en el agente se usan sin pedir la passphrase.",
        "Keys loaded in the agent are used without asking for the passphrase."
    ),
    entry!(
        "ssh_keys.agent_ready",
        "Activo · {n} cargadas",
        "Running · {n} loaded"
    ),
    entry!("ssh_keys.agent_unavailable", "No disponible", "Unavailable"),
    entry!("ssh_keys.loaded", "En el agente", "In the agent"),
    entry!("ssh_keys.public_only", "Solo pública", "Public only"),
    entry!("ssh_keys.no_comment", "Sin comentario", "No comment"),
    entry!(
        "ssh_keys.no_fingerprint",
        "Huella no disponible",
        "Fingerprint unavailable"
    ),
    entry!("ssh_keys.copy", "Copiar pública", "Copy public key"),
    entry!(
        "ssh_keys.copy_aria",
        "Copiar pública ({key})",
        "Copy public key ({key})"
    ),
    entry!(
        "ssh_keys.copied",
        "Clave pública copiada",
        "Public key copied"
    ),
    entry!(
        "ssh_keys.copy_failed",
        "No se pudo copiar la clave pública",
        "Could not copy the public key"
    ),
    entry!("ssh_keys.add_to_agent", "Añadir al agente", "Add to agent"),
    entry!(
        "ssh_keys.agent_added",
        "Clave añadida al agente",
        "Key added to the agent"
    ),
    entry!(
        "ssh_keys.agent_add_failed",
        "No se pudo añadir la clave al agente",
        "Could not add the key to the agent"
    ),
    entry!("ssh_keys.test", "Probar conexión", "Test connection"),
    entry!(
        "ssh_keys.test_agent",
        "Probar con el agente",
        "Test with the agent"
    ),
    entry!(
        "ssh_keys.upload_github",
        "Subir a GitHub",
        "Upload to GitHub"
    ),
    entry!("ssh_keys.generate", "Generar clave", "Generate key"),
    entry!(
        "ssh_keys.generate_title",
        "Generar clave SSH",
        "Generate SSH key"
    ),
    entry!("ssh_keys.step_type", "Tipo y nombre", "Type and name"),
    entry!(
        "ssh_keys.step_details",
        "Comentario y passphrase",
        "Comment and passphrase"
    ),
    entry!("ssh_keys.step_summary", "Resumen", "Summary"),
    entry!("ssh_keys.generate_confirm", "Generar", "Generate"),
    entry!("ssh_keys.type", "Tipo de clave", "Key type"),
    entry!(
        "ssh_keys.type_ed25519",
        "Ed25519 (recomendada)",
        "Ed25519 (recommended)"
    ),
    entry!(
        "ssh_keys.type_ed25519_hint",
        "Corta, rápida y segura. La aceptan GitHub, GitLab y Bitbucket.",
        "Short, fast and secure. Accepted by GitHub, GitLab and Bitbucket."
    ),
    entry!("ssh_keys.type_rsa", "RSA 4096", "RSA 4096"),
    entry!(
        "ssh_keys.type_rsa_hint",
        "Solo para servidores antiguos que no admiten Ed25519.",
        "Only for old servers that do not support Ed25519."
    ),
    entry!("ssh_keys.file_name", "Nombre de archivo", "File name"),
    entry!(
        "ssh_keys.file_name_help",
        "Se crea en ~/.ssh junto a su .pub. Nunca se sobrescribe una clave existente.",
        "Created in ~/.ssh next to its .pub. An existing key is never overwritten."
    ),
    entry!(
        "ssh_keys.name_invalid",
        "Usa letras, números, «.», «_», «-» o «@», sin carpetas ni «.pub»",
        "Use letters, digits, “.”, “_”, “-” or “@”, without folders or “.pub”"
    ),
    entry!("ssh_keys.comment", "Comentario", "Comment"),
    entry!(
        "ssh_keys.comment_help",
        "Normalmente tu email de git; ayuda a reconocer la clave en la forja.",
        "Usually your git email; it helps to recognise the key on the forge."
    ),
    entry!(
        "ssh_keys.passphrase",
        "Passphrase (opcional)",
        "Passphrase (optional)"
    ),
    entry!(
        "ssh_keys.passphrase_help",
        "Protege la clave si alguien copia el archivo. Arka no la guarda.",
        "Protects the key if someone copies the file. Arka does not store it."
    ),
    entry!(
        "ssh_keys.passphrase_confirm",
        "Repite la passphrase",
        "Repeat the passphrase"
    ),
    entry!(
        "ssh_keys.passphrase_short",
        "Al menos 5 caracteres",
        "At least 5 characters"
    ),
    entry!(
        "ssh_keys.passphrase_mismatch",
        "Las passphrases no coinciden",
        "The passphrases do not match"
    ),
    entry!(
        "ssh_keys.passphrase_retype",
        "Por seguridad, vuelve a escribir la passphrase para reintentarlo.",
        "For your safety, type the passphrase again to retry."
    ),
    entry!("ssh_keys.passphrase_yes", "Sí", "Yes"),
    entry!("ssh_keys.passphrase_no", "Sin passphrase", "No passphrase"),
    entry!(
        "ssh_keys.never_overwrite",
        "Si ya existe un archivo con ese nombre no se toca y verás un aviso.",
        "If a file with that name already exists it is left untouched and you will see a warning."
    ),
    entry!("ssh_keys.generated", "Clave generada", "Key generated"),
    entry!("ssh_keys.fingerprint", "Huella", "Fingerprint"),
    entry!("ssh_keys.public_path", "Clave pública", "Public key file"),
    entry!(
        "ssh_keys.public_key",
        "Contenido de la clave pública",
        "Public key contents"
    ),
    entry!(
        "ssh_keys.test_title",
        "Probar conexión SSH",
        "Test SSH connection"
    ),
    entry!("ssh_keys.test_run", "Probar", "Test"),
    entry!("ssh_keys.key", "Clave", "Key"),
    entry!("ssh_keys.agent_keys", "Claves del agente", "Agent keys"),
    entry!("ssh_keys.forge", "Forja", "Forge"),
    entry!(
        "ssh_keys.test_note",
        "Se conecta con la forja sin abrir una sesión. La primera vez se guarda su clave de host en known_hosts.",
        "Connects to the forge without opening a session. The first time its host key is saved to known_hosts."
    ),
    entry!("ssh_keys.test_ok", "Autenticado", "Authenticated"),
    entry!(
        "ssh_keys.test_ok_user",
        "Autenticado como {user}",
        "Authenticated as {user}"
    ),
    entry!(
        "ssh_keys.test_denied",
        "La forja rechazó la clave",
        "The forge rejected the key"
    ),
    entry!(
        "ssh_keys.test_host_key",
        "La clave del servidor ha cambiado",
        "The server key has changed"
    ),
    entry!(
        "ssh_keys.test_unreachable",
        "No se pudo conectar con la forja",
        "Could not connect to the forge"
    ),
    entry!(
        "ssh_keys.test_timeout",
        "La forja tardó demasiado",
        "The forge took too long"
    ),
    entry!("ssh_keys.test_failed", "La prueba falló", "The test failed"),
    entry!(
        "ssh_keys.hint_denied",
        "Sube la clave pública a tu cuenta de la forja y añádela al agente.",
        "Upload the public key to your forge account and add it to the agent."
    ),
    entry!(
        "ssh_keys.hint_host_key",
        "No conectes hasta comprobar la huella publicada por la forja y corregir known_hosts.",
        "Do not connect until you check the fingerprint published by the forge and fix known_hosts."
    ),
    entry!(
        "ssh_keys.hint_network",
        "Revisa tu conexión, el proxy o si el puerto 22 está bloqueado.",
        "Check your connection, proxy or whether port 22 is blocked."
    ),
    entry!(
        "ssh_keys.upload_title",
        "Subir clave a GitHub",
        "Upload key to GitHub"
    ),
    entry!("ssh_keys.account", "Cuenta", "Account"),
    entry!(
        "ssh_keys.upload_name",
        "Título en GitHub",
        "Title on GitHub"
    ),
    entry!(
        "ssh_keys.upload_warning",
        "La clave pública quedará registrada en tu cuenta de GitHub y dará acceso por SSH a tus repositorios.",
        "The public key will be registered in your GitHub account and grant SSH access to your repositories."
    ),
    entry!(
        "ssh_keys.uploaded",
        "Clave subida a GitHub",
        "Key uploaded to GitHub"
    ),
    // ─────────── F-35 · Bisect guiado (#208) ───────────
    entry!(
        "graph.bisect_from_here",
        "Buscar regresión desde aquí (bisect)…",
        "Find regression from here (bisect)…"
    ),
    entry!("bisect.title", "Bisect guiado", "Guided bisect"),
    entry!("bisect.badge", "Bisect", "Bisect"),
    entry!("bisect.step_commits", "Commits", "Commits"),
    entry!(
        "bisect.intro",
        "Indica un commit donde todo funcionaba y otro donde ya falla. Arka irá sacando commits intermedios para que digas si están bien o mal hasta encontrar el que introdujo el fallo.",
        "Pick a commit where everything worked and one where it already fails. Arka will check out commits in between for you to mark as good or bad until it finds the one that introduced the bug."
    ),
    entry!(
        "bisect.good_label",
        "Commit bueno (sin el fallo)",
        "Good commit (without the bug)"
    ),
    entry!(
        "bisect.good_help",
        "Rama, tag o hash donde el fallo aún no existía.",
        "Branch, tag or hash where the bug did not exist yet."
    ),
    entry!(
        "bisect.good_placeholder",
        "p. ej. v1.2.0 o a1b2c3d",
        "e.g. v1.2.0 or a1b2c3d"
    ),
    entry!(
        "bisect.bad_label",
        "Commit malo (con el fallo)",
        "Bad commit (with the bug)"
    ),
    entry!(
        "bisect.bad_help",
        "Normalmente HEAD: el estado actual en el que ves el fallo.",
        "Usually HEAD: the current state where you see the bug."
    ),
    entry!(
        "bisect.not_ancestor",
        "El commit bueno debe ser un ancestro del malo.",
        "The good commit must be an ancestor of the bad one."
    ),
    entry!(
        "bisect.no_candidates",
        "No hay commits entre el bueno y el malo: el culpable es el propio commit malo.",
        "There are no commits between good and bad: the culprit is the bad commit itself."
    ),
    entry!(
        "bisect.estimate_one",
        "{n} commit por revisar · pasos: ≈ {steps}",
        "{n} commit to check · steps: ≈ {steps}"
    ),
    entry!(
        "bisect.estimate_many",
        "{n} commits por revisar · pasos: ≈ {steps}",
        "{n} commits to check · steps: ≈ {steps}"
    ),
    entry!(
        "bisect.detached_warning",
        "Arka cambiará a cada candidato (HEAD separado). Al terminar o abortar volverás a tu rama.",
        "Arka will check out each candidate (detached HEAD). When you finish or abort you go back to your branch."
    ),
    entry!("bisect.start", "Empezar bisect", "Start bisect"),
    entry!("bisect.started", "Bisect iniciado", "Bisect started"),
    entry!(
        "bisect.started_hint",
        "Prueba el candidato y márcalo como bueno, malo o saltado.",
        "Test the candidate and mark it as good, bad or skipped."
    ),
    entry!(
        "bisect.start_failed",
        "No se pudo empezar el bisect",
        "Could not start the bisect"
    ),
    entry!("bisect.abort", "Abortar bisect", "Abort bisect"),
    entry!(
        "bisect.abort_title",
        "¿Abortar el bisect?",
        "Abort the bisect?"
    ),
    entry!(
        "bisect.abort_summary",
        "Volverás a «{ref}» y el repositorio quedará como antes de empezar.",
        "You will go back to “{ref}” and the repository will be as it was before starting."
    ),
    entry!(
        "bisect.abort_decisions_one",
        "Se descartará la decisión registrada.",
        "The recorded decision will be discarded."
    ),
    entry!(
        "bisect.abort_decisions_many",
        "Se descartarán las {n} decisiones registradas.",
        "The {n} recorded decisions will be discarded."
    ),
    entry!("bisect.aborted", "Bisect abortado", "Bisect aborted"),
    entry!(
        "bisect.reset_failed",
        "No se pudo terminar el bisect",
        "Could not finish the bisect"
    ),
    entry!(
        "bisect.mark_failed",
        "No se pudo marcar el commit",
        "Could not mark the commit"
    ),
    entry!(
        "bisect.progress",
        "Buscando la regresión · paso {done} de ≈ {total}",
        "Hunting the regression · step {done} of ≈ {total}"
    ),
    entry!(
        "bisect.progress_label",
        "Progreso del bisect",
        "Bisect progress"
    ),
    entry!(
        "bisect.found",
        "Culpable encontrado: {hash}",
        "Culprit found: {hash}"
    ),
    entry!(
        "bisect.only_skipped",
        "Solo quedan commits saltados",
        "Only skipped commits are left"
    ),
    entry!(
        "bisect.only_skipped_hint",
        "git no puede decidir: el primer commit malo es uno de estos.",
        "git cannot decide: the first bad commit is one of these."
    ),
    entry!("bisect.show_details", "Detalles", "Details"),
    entry!("bisect.hide_details", "Ocultar detalles", "Hide details"),
    entry!("bisect.candidate", "Commit a probar", "Commit to test"),
    entry!(
        "bisect.remaining_one",
        "{n} pendiente · pasos: ≈ {steps}",
        "{n} pending · steps: ≈ {steps}"
    ),
    entry!(
        "bisect.remaining_many",
        "{n} pendientes · pasos: ≈ {steps}",
        "{n} pending · steps: ≈ {steps}"
    ),
    entry!(
        "bisect.verdict_group",
        "Resultado de la prueba",
        "Test result"
    ),
    entry!("bisect.verdict_good", "Bueno", "Good"),
    entry!("bisect.verdict_bad", "Malo", "Bad"),
    entry!("bisect.verdict_skip", "Saltar", "Skip"),
    entry!(
        "bisect.good_hint",
        "El fallo no aparece en este commit (git bisect good)",
        "The bug does not show up in this commit (git bisect good)"
    ),
    entry!(
        "bisect.bad_hint",
        "El fallo aparece en este commit (git bisect bad)",
        "The bug shows up in this commit (git bisect bad)"
    ),
    entry!(
        "bisect.skip_hint",
        "No se puede probar este commit; no cuenta como bueno ni malo (git bisect skip)",
        "This commit cannot be tested; it counts as neither good nor bad (git bisect skip)"
    ),
    entry!(
        "bisect.changes",
        "Cambios del candidato",
        "Candidate changes"
    ),
    entry!("bisect.loading", "Cargando…", "Loading…"),
    entry!(
        "bisect.no_files",
        "Sin cambios de archivos",
        "No file changes"
    ),
    entry!(
        "bisect.pending",
        "Rango pendiente ({n})",
        "Pending range ({n})"
    ),
    entry!(
        "bisect.pending_aria",
        "Commits aún sin decidir",
        "Commits not decided yet"
    ),
    entry!(
        "bisect.truncated",
        "Se muestran los primeros 500.",
        "Showing the first 500."
    ),
    entry!("bisect.log", "Decisiones", "Decisions"),
    entry!("bisect.first_bad", "Primer commit malo", "First bad commit"),
    entry!(
        "bisect.culprit_actions",
        "Acciones sobre el culpable",
        "Culprit actions"
    ),
    entry!("bisect.view_detail", "Ver detalle", "View detail"),
    entry!("bisect.create_branch", "Crear rama", "Create branch"),
    entry!(
        "bisect.revert",
        "Terminar y revertir…",
        "Finish and revert…"
    ),
    entry!(
        "bisect.revert_hint",
        "Vuelve a tu rama y abre el asistente paso a paso para revertir el culpable",
        "Go back to your branch and open the wizard to revert the culprit"
    ),
    entry!(
        "bisect.ask_assistant",
        "Abrir en el asistente",
        "Open in the assistant"
    ),
    entry!("bisect.finish", "Terminar bisect", "Finish bisect"),
    entry!(
        "bisect.finish_hint",
        "Al terminar volverás a «{ref}».",
        "When you finish you will go back to “{ref}”."
    ),
    entry!(
        "bisect.finished_done",
        "Bisect terminado",
        "Bisect finished"
    ),
    // ─────────── F-38 · Archivar y notas de commit ───────────
    entry!("repo.notes", "Notas", "Notes"),
    entry!("archive.menu", "Archivar…", "Archive…"),
    entry!(
        "archive.menu_commit",
        "Archivar este commit…",
        "Archive this commit…"
    ),
    entry!(
        "archive.tag_menu_aria",
        "Acciones del tag {name}",
        "Actions for tag {name}"
    ),
    entry!("archive.title", "Archivar {ref}", "Archive {ref}"),
    entry!("archive.step_options", "Opciones", "Options"),
    entry!(
        "archive.intro",
        "Exporta el árbol de archivos de {ref} como un comprimido. Solo incluye los archivos versionados: nunca el historial ni la carpeta .git.",
        "Exports the file tree of {ref} as a compressed archive. It only includes tracked files: never the history or the .git folder."
    ),
    entry!("archive.format", "Formato", "Format"),
    entry!(
        "archive.zip_hint",
        "Se abre en cualquier sistema operativo.",
        "Opens on any operating system."
    ),
    entry!(
        "archive.targz_hint",
        "Habitual en Linux y macOS; conserva los permisos de ejecución.",
        "Common on Linux and macOS; keeps executable permissions."
    ),
    entry!(
        "archive.destination",
        "Carpeta de destino",
        "Destination folder"
    ),
    entry!(
        "archive.destination_placeholder",
        "Ninguna carpeta elegida",
        "No folder chosen"
    ),
    entry!("archive.pick", "Elegir carpeta…", "Choose folder…"),
    entry!(
        "archive.pick_title",
        "Carpeta donde guardar el comprimido",
        "Folder to save the archive in"
    ),
    entry!("archive.file_name", "Nombre del archivo", "File name"),
    entry!(
        "archive.file_name_invalid",
        "Escribe un nombre sin barras que no empiece por «-».",
        "Type a name without slashes that does not start with “-”."
    ),
    entry!(
        "archive.prefix",
        "Carpeta raíz dentro del comprimido (opcional)",
        "Root folder inside the archive (optional)"
    ),
    entry!(
        "archive.prefix_hint",
        "Al descomprimir, todo quedará dentro de esta carpeta.",
        "When extracted, everything will be inside this folder."
    ),
    entry!(
        "archive.excludes",
        "Excluir (opcional)",
        "Exclude (optional)"
    ),
    entry!(
        "archive.excludes_hint",
        "Un patrón por línea, relativo a la raíz del repositorio (p. ej. target/ o *.log).",
        "One pattern per line, relative to the repository root (e.g. target/ or *.log)."
    ),
    entry!("archive.summary_ref", "Origen: {ref}", "Source: {ref}"),
    entry!(
        "archive.summary_format",
        "Formato: {format}",
        "Format: {format}"
    ),
    entry!(
        "archive.summary_prefix",
        "Carpeta raíz: {prefix}",
        "Root folder: {prefix}"
    ),
    entry!(
        "archive.summary_no_prefix",
        "Sin carpeta raíz",
        "No root folder"
    ),
    entry!(
        "archive.summary_excludes",
        "Se excluye: {list}",
        "Excluded: {list}"
    ),
    entry!(
        "archive.summary_no_excludes",
        "No se excluye nada",
        "Nothing excluded"
    ),
    entry!(
        "archive.no_git",
        "El comprimido no incluye la carpeta .git ni el historial; no modifica el repositorio.",
        "The archive does not include the .git folder or the history; the repository is not modified."
    ),
    entry!(
        "archive.exists",
        "Ya existe un archivo con ese nombre en la carpeta elegida.",
        "A file with that name already exists in the chosen folder."
    ),
    entry!(
        "archive.overwrite",
        "Sobrescribir el archivo existente",
        "Overwrite the existing file"
    ),
    entry!("archive.confirm", "Archivar", "Archive"),
    entry!("archive.done", "Comprimido creado", "Archive created"),
    entry!("archive.done_detail", "Tamaño: {size}", "Size: {size}"),
    entry!("archive.size", "Tamaño: {size}", "Size: {size}"),
    entry!(
        "archive.failed",
        "No se pudo crear el comprimido",
        "Could not create the archive"
    ),
    entry!("archive.reveal", "Mostrar en la carpeta", "Show in folder"),
    entry!(
        "archive.reveal_failed",
        "No se pudo abrir la carpeta",
        "Could not open the folder"
    ),
    entry!("notes.section", "Nota", "Note"),
    entry!("notes.has_note", "Con nota", "Has note"),
    entry!(
        "notes.none",
        "Este commit no tiene nota.",
        "This commit has no note."
    ),
    entry!("notes.loading", "Cargando notas…", "Loading notes…"),
    entry!("notes.add", "Añadir nota", "Add note"),
    entry!("notes.edit", "Editar nota", "Edit note"),
    entry!("notes.remove", "Eliminar nota", "Remove note"),
    entry!(
        "notes.add_title",
        "Añadir nota a {hash}",
        "Add note to {hash}"
    ),
    entry!(
        "notes.edit_title",
        "Editar la nota de {hash}",
        "Edit the note of {hash}"
    ),
    entry!("notes.step_write", "Escribir", "Write"),
    entry!("notes.text", "Texto de la nota", "Note text"),
    entry!(
        "notes.placeholder",
        "Por ejemplo: revisado por QA, desplegado en producción…",
        "For example: reviewed by QA, deployed to production…"
    ),
    entry!(
        "notes.empty",
        "La nota no puede estar vacía.",
        "The note cannot be empty."
    ),
    entry!(
        "notes.confirm_intro",
        "Se guardará esta nota en {hash} (refs/notes/commits):",
        "This note will be saved on {hash} (refs/notes/commits):"
    ),
    entry!(
        "notes.no_commit",
        "La nota no crea un commit nuevo ni cambia el hash del commit.",
        "The note does not create a new commit or change the commit hash."
    ),
    entry!(
        "notes.not_pushed",
        "Las notas no se suben al publicar la rama: usa «Publicar notas» en la pestaña Notas.",
        "Notes are not uploaded by a normal push: use “Publish notes” in the Notes tab."
    ),
    entry!("notes.save", "Guardar nota", "Save note"),
    entry!("notes.saved", "Nota guardada", "Note saved"),
    entry!(
        "notes.save_failed",
        "No se pudo guardar la nota",
        "Could not save the note"
    ),
    entry!(
        "notes.remove_title",
        "Eliminar la nota de {hash}",
        "Remove the note of {hash}"
    ),
    entry!(
        "notes.remove_intro",
        "Se eliminará la nota de {hash}:",
        "The note of {hash} will be removed:"
    ),
    entry!(
        "notes.remove_warning",
        "Queda en el historial de refs/notes/commits, pero desaparece del commit. Si ya la publicaste, el remoto la conserva hasta que vuelvas a publicar.",
        "It stays in the refs/notes/commits history but disappears from the commit. If you already published it, the remote keeps it until you publish again."
    ),
    entry!("notes.remove_confirm", "Eliminar nota", "Remove note"),
    entry!("notes.removed", "Nota eliminada", "Note removed"),
    entry!(
        "notes.remove_failed",
        "No se pudo eliminar la nota",
        "Could not remove the note"
    ),
    entry!("notes.title", "Notas de commit", "Commit notes"),
    entry!(
        "notes.subtitle",
        "Guarda contexto junto a un commit sin modificar su historial.",
        "Keep context with a commit without changing its history."
    ),
    entry!(
        "notes.push_warning_title",
        "Las notas no se publican automáticamente",
        "Notes are not published automatically"
    ),
    entry!(
        "notes.push_warning",
        "Publicar la rama no sube refs/notes/*. Publícalas de forma explícita cuando quieras compartirlas.",
        "A normal push does not upload refs/notes/*. Publish them explicitly when you want to share them."
    ),
    entry!("notes.publish", "Publicar notas", "Publish notes"),
    entry!(
        "notes.publish_hint",
        "Sube refs/notes/* a un remoto",
        "Upload refs/notes/* to a remote"
    ),
    entry!(
        "notes.publish_no_remote",
        "Añade un remoto para publicar las notas",
        "Add a remote to publish the notes"
    ),
    entry!("notes.publish_title", "Publicar notas", "Publish notes"),
    entry!(
        "notes.publish_intro",
        "Notas locales: {n}. Elige el remoto donde publicarlas.",
        "Local notes: {n}. Choose the remote to publish them to."
    ),
    entry!("notes.remote", "Remoto", "Remote"),
    entry!(
        "notes.publish_confirm_intro",
        "Se subirán todas las notas locales a {remote}.",
        "All local notes will be uploaded to {remote}."
    ),
    entry!(
        "notes.publish_warning",
        "Si alguien publicó otras notas en el remoto, git rechazará el envío: trae primero sus notas.",
        "If someone else published other notes to the remote, git will reject the push: fetch their notes first."
    ),
    entry!("notes.publish_confirm", "Publicar", "Publish"),
    entry!(
        "notes.published",
        "Notas publicadas en {remote}",
        "Notes published to {remote}"
    ),
    entry!(
        "notes.publish_failed",
        "No se pudieron publicar las notas",
        "Could not publish the notes"
    ),
    entry!("notes.search", "Buscar notas", "Search notes"),
    entry!(
        "notes.search_placeholder",
        "Buscar por texto, asunto, autor o hash",
        "Search by text, subject, author or hash"
    ),
    entry!("notes.count", "{shown} de {total}", "{shown} of {total}"),
    entry!("notes.list_aria", "Commits con nota", "Commits with notes"),
    entry!(
        "notes.open_history",
        "Ver en el historial",
        "View in history"
    ),
    entry!(
        "notes.empty_title",
        "Ningún commit tiene notas",
        "No commit has notes"
    ),
    entry!(
        "notes.empty_hint",
        "Añade una desde el detalle de un commit en el Historial.",
        "Add one from a commit's detail in History."
    ),
    entry!(
        "notes.no_match",
        "Ninguna nota coincide con la búsqueda.",
        "No note matches the search."
    ),
    // ─────────── F-36 · Parches (#210) ───────────
    entry!(
        "graph.export_patch",
        "Exportar como parche…",
        "Export as patch…"
    ),
    entry!("repo.import_patch", "Aplicar parche…", "Apply patch…"),
    entry!(
        "patch.export_title",
        "Exportar como parche",
        "Export as patch"
    ),
    entry!("patch.step_what", "Qué exportar", "What to export"),
    entry!("patch.step_destination", "Destino", "Destination"),
    entry!("patch.export_scope", "Qué exportar", "What to export"),
    entry!("patch.scope_commit", "Este commit", "This commit"),
    entry!(
        "patch.scope_commit_help",
        "Un parche con el commit elegido en el Historial.",
        "A patch with the commit selected in History."
    ),
    entry!(
        "patch.scope_range",
        "Un rango de commits",
        "A range of commits"
    ),
    entry!(
        "patch.scope_range_help",
        "Los commits posteriores a «Desde» hasta el elegido (from..to).",
        "The commits after «From» up to the selected one (from..to)."
    ),
    entry!("patch.scope_branch", "Una rama", "A branch"),
    entry!(
        "patch.scope_branch_help",
        "Los commits de la rama que no están en su base.",
        "The branch commits that are not in its base."
    ),
    entry!("patch.range_from", "Desde (excluido)", "From (excluded)"),
    entry!(
        "patch.range_from_help",
        "Rama, tag o commit anterior al primero que quieres exportar.",
        "Branch, tag or commit before the first one you want to export."
    ),
    entry!("patch.range_to", "Hasta (incluido)", "To (included)"),
    entry!("patch.branch_name", "Rama", "Branch"),
    entry!("patch.branch_base", "Base", "Base"),
    entry!(
        "patch.branch_base_help",
        "Rama de la que salió (p. ej. main).",
        "Branch it started from (e.g. main)."
    ),
    entry!(
        "patch.export_commits",
        "Commits a exportar",
        "Commits to export"
    ),
    entry!(
        "patch.export_empty",
        "No hay commits en ese rango.",
        "There are no commits in that range."
    ),
    entry!("patch.loading", "Leyendo el parche…", "Reading the patch…"),
    entry!("patch.more_commits", "y {n} más", "and {n} more"),
    entry!("patch.export_format", "Formato", "Format"),
    entry!(
        "patch.format_single",
        "Un solo archivo .patch",
        "A single .patch file"
    ),
    entry!(
        "patch.format_single_help",
        "Todos los commits en un archivo, fácil de adjuntar.",
        "All commits in one file, easy to attach."
    ),
    entry!("patch.format_series", "Serie numerada", "Numbered series"),
    entry!(
        "patch.format_series_help",
        "Un archivo por commit: 0001-…patch, 0002-…patch.",
        "One file per commit: 0001-…patch, 0002-…patch."
    ),
    entry!("patch.export_dir", "Carpeta", "Folder"),
    entry!(
        "patch.export_dir_empty",
        "Elige una carpeta",
        "Choose a folder"
    ),
    entry!("patch.export_pick_dir", "Elegir carpeta…", "Choose folder…"),
    entry!("patch.export_name", "Nombre del archivo", "File name"),
    entry!(
        "patch.export_name_help",
        "Si ya existe no se sobrescribe.",
        "An existing file is never overwritten."
    ),
    entry!(
        "patch.export_name_auto",
        "Automático (asunto del commit)",
        "Automatic (commit subject)"
    ),
    entry!(
        "patch.export_safe",
        "Exportar no cambia el repositorio: solo escribe archivos en la carpeta elegida.",
        "Exporting does not change the repository: it only writes files to the chosen folder."
    ),
    entry!("patch.export_button", "Exportar", "Export"),
    entry!(
        "patch.export_done_one",
        "{n} commit exportado",
        "{n} commit exported"
    ),
    entry!(
        "patch.export_done_many",
        "{n} commits exportados",
        "{n} commits exported"
    ),
    entry!(
        "patch.export_files",
        "{n} archivos creados",
        "{n} files created"
    ),
    entry!(
        "patch.export_failed",
        "No se pudo exportar el parche",
        "Could not export the patch"
    ),
    entry!("patch.import_title", "Aplicar parche", "Apply patch"),
    entry!("patch.step_source", "Origen", "Source"),
    entry!("patch.import_source", "Origen del parche", "Patch source"),
    entry!("patch.source_files", "Archivos", "Files"),
    entry!(
        "patch.source_files_help",
        "Uno o varios .patch, .mbox o .diff.",
        "One or more .patch, .mbox or .diff files."
    ),
    entry!("patch.source_paste", "Pegar", "Paste"),
    entry!(
        "patch.source_paste_help",
        "Un parche copiado de un correo, una PR o el portapapeles.",
        "A patch copied from an email, a PR or the clipboard."
    ),
    entry!("patch.import_pick", "Elegir archivos…", "Choose files…"),
    entry!(
        "patch.import_pick_failed",
        "No se pudo abrir el selector de archivos",
        "Could not open the file picker"
    ),
    entry!(
        "patch.import_no_files",
        "Aún no has elegido ningún archivo.",
        "No files chosen yet."
    ),
    entry!("patch.import_selected", "Archivos elegidos", "Chosen files"),
    entry!("patch.import_remove", "Quitar {name}", "Remove {name}"),
    entry!("patch.paste_label", "Texto del parche", "Patch text"),
    entry!(
        "patch.paste_button",
        "Pegar del portapapeles",
        "Paste from clipboard"
    ),
    entry!(
        "patch.clipboard_empty",
        "El portapapeles está vacío o no se puede leer: pega con Ctrl+V",
        "The clipboard is empty or cannot be read: paste with Ctrl+V"
    ),
    entry!(
        "patch.check_ok",
        "git apply --check: se aplica sin conflictos.",
        "git apply --check: applies without conflicts."
    ),
    entry!(
        "patch.check_conflicts",
        "Puede haber conflictos en:",
        "There may be conflicts in:"
    ),
    entry!("patch.check_detail", "Salida de git", "git output"),
    entry!("patch.import_commits", "Commits", "Commits"),
    entry!("patch.import_files", "Archivos", "Files"),
    entry!("patch.files_count_one", "{n} archivo", "{n} file"),
    entry!("patch.files_count_many", "{n} archivos", "{n} files"),
    entry!("patch.binary", "binario", "binary"),
    entry!("patch.import_mode", "Cómo aplicarlo", "How to apply it"),
    entry!(
        "patch.mode_am",
        "Crear commits (git am)",
        "Create commits (git am)"
    ),
    entry!(
        "patch.mode_am_help",
        "Conserva autor, fecha y mensaje. Si hay conflictos podrás resolverlos y continuar, saltar o abortar.",
        "Keeps author, date and message. If there are conflicts you can resolve them and continue, skip or abort."
    ),
    entry!(
        "patch.mode_am_disabled",
        "Este parche no trae autor ni asunto: no se puede crear el commit.",
        "This patch has no author or subject: no commit can be created."
    ),
    entry!(
        "patch.mode_apply",
        "Solo árbol de trabajo (git apply)",
        "Working tree only (git apply)"
    ),
    entry!(
        "patch.mode_apply_help",
        "Deja los cambios sin commit para revisarlos antes.",
        "Leaves the changes uncommitted so you can review them first."
    ),
    entry!(
        "patch.mode_apply_disabled",
        "No se aplica limpio y git apply es todo o nada: usa git am o resuelve antes.",
        "It does not apply cleanly and git apply is all or nothing: use git am or resolve first."
    ),
    entry!(
        "patch.confirm_am",
        "Se crearán los commits en la rama actual. Si hay conflictos, la operación quedará en curso.",
        "The commits will be created on the current branch. If there are conflicts, the operation will stay in progress."
    ),
    entry!(
        "patch.confirm_apply",
        "Se modificarán los archivos del árbol de trabajo sin crear commits.",
        "Working tree files will be modified without creating commits."
    ),
    entry!("patch.import_button", "Aplicar", "Apply"),
    entry!("patch.import_done", "Parche aplicado", "Patch applied"),
    entry!(
        "patch.import_conflicts",
        "git am se ha detenido por conflictos",
        "git am stopped because of conflicts"
    ),
    entry!(
        "patch.import_failed",
        "No se pudo aplicar el parche",
        "Could not apply the patch"
    ),
    // ─────────── F-37 (#211): visor de imágenes y binarios ───────────
    entry!(
        "blob_viewer.aria",
        "Vista previa de {path}",
        "Preview of {path}"
    ),
    entry!(
        "blob_viewer.loading",
        "Cargando vista previa…",
        "Loading preview…"
    ),
    entry!(
        "blob_viewer.load_failed",
        "No se pudo cargar la vista previa",
        "Could not load the preview"
    ),
    entry!("blob_viewer.mode", "Modo de comparación", "Comparison mode"),
    entry!("blob_viewer.side_by_side", "Lado a lado", "Side by side"),
    entry!("blob_viewer.curtain", "Cortinilla", "Curtain"),
    entry!(
        "blob_viewer.curtain_position",
        "Posición de la cortinilla",
        "Curtain position"
    ),
    entry!("blob_viewer.before", "Antes", "Before"),
    entry!("blob_viewer.after", "Después", "After"),
    entry!(
        "blob_viewer.missing_before",
        "No existía: archivo añadido",
        "Did not exist: file added"
    ),
    entry!(
        "blob_viewer.missing_after",
        "Ya no existe: archivo borrado",
        "No longer exists: file deleted"
    ),
    entry!(
        "blob_viewer.unsupported",
        "Este visor no puede mostrar el formato",
        "This viewer cannot display the format"
    ),
    entry!(
        "blob_viewer.not_loaded",
        "Vista previa no disponible",
        "Preview not available"
    ),
    entry!(
        "blob_viewer.too_large",
        "El archivo supera el límite de vista previa ({limit}): no se carga su contenido.",
        "The file exceeds the preview limit ({limit}): its content is not loaded."
    ),
    entry!(
        "blob_viewer.open",
        "Abrir en el visor del sistema",
        "Open in system viewer"
    ),
    entry!(
        "blob_viewer.open_side_aria",
        "Abrir la versión «{side}» en el visor del sistema",
        "Open the “{side}” version in the system viewer"
    ),
    entry!(
        "blob_viewer.open_failed",
        "No se pudo abrir el archivo",
        "Could not open the file"
    ),
    entry!("blob_viewer.size", "Tamaño", "Size"),
    entry!("blob_viewer.hash", "Hash", "Hash"),
    entry!("blob_viewer.mime", "Tipo MIME", "MIME type"),
    entry!(
        "blob_viewer.binary_note",
        "Archivo binario: no se muestra su contenido.",
        "Binary file: its content is not shown."
    ),
    entry!("blob_viewer.lfs_oid", "OID de LFS", "LFS OID"),
    entry!(
        "blob_viewer.lfs_note",
        "Puntero de Git LFS: el contenido real está en el almacenamiento LFS y no en el repositorio.",
        "Git LFS pointer: the real content lives in LFS storage, not in the repository."
    ),
    // ───────── F-39: configuración de git y herramientas externas ─────────
    entry!(
        "settings.git_config_section",
        "Configuración de git",
        "Git configuration"
    ),
    entry!(
        "git_config.intro",
        "Consulta y cambia la configuración de git sin abrir la terminal. Arka escribe siempre con git config y nunca muestra secretos en claro.",
        "View and change your git configuration without opening a terminal. Arka always writes through git config and never shows secrets in clear text."
    ),
    entry!("git_config.global", "Global", "Global"),
    entry!("git_config.local", "Local", "Local"),
    entry!("git_config.system", "Sistema", "System"),
    entry!(
        "git_config.scope_aria",
        "Ámbito de la configuración",
        "Configuration scope"
    ),
    entry!(
        "git_config.no_repo",
        "Abre un repositorio para ver su configuración local.",
        "Open a repository to see its local configuration."
    ),
    entry!(
        "git_config.conflicts_title",
        "Claves definidas en global y en local con valores distintos (gana local):",
        "Keys defined globally and locally with different values (local wins):"
    ),
    entry!(
        "git_config.conflict_line",
        "global {global} · local {local}",
        "global {global} · local {local}"
    ),
    entry!("git_config.shortcuts", "Atajos", "Shortcuts"),
    entry!(
        "git_config.shortcuts_hint",
        "Los cambios se guardan en el ámbito {scope}. Se indica el valor efectivo que usa git.",
        "Changes are saved in the {scope} scope. The effective value git uses is shown."
    ),
    entry!(
        "git_config.effective_value",
        "Efectivo: {value} ({scope})",
        "Effective: {value} ({scope})"
    ),
    entry!("git_config.not_set", "Sin definir", "Not set"),
    entry!(
        "git_config.not_set_here",
        "Sin definir en este ámbito",
        "Not set in this scope"
    ),
    entry!("git_config.save_key_aria", "Guardar {key}", "Save {key}"),
    entry!(
        "git_config.tool_not_installed",
        "{tool} (no instalada)",
        "{tool} (not installed)"
    ),
    entry!(
        "git_config.no_tools",
        "No se ha detectado ninguna herramienta de comparación o fusión instalada. Instala una (Meld, KDiff3, Beyond Compare, VS Code…) o define difftool.<nombre>.cmd.",
        "No installed diff or merge tool was detected. Install one (Meld, KDiff3, Beyond Compare, VS Code…) or define difftool.<name>.cmd."
    ),
    entry!("git_config.entries", "Entradas", "Entries"),
    entry!(
        "git_config.search",
        "Buscar clave, valor u origen",
        "Search key, value or origin"
    ),
    entry!("git_config.add", "Añadir clave", "Add key"),
    entry!(
        "git_config.empty",
        "No hay entradas en este ámbito",
        "There are no entries in this scope"
    ),
    entry!(
        "git_config.no_matches",
        "Ninguna entrada coincide con la búsqueda",
        "No entry matches the search"
    ),
    entry!("git_config.redacted", "Redactado", "Redacted"),
    entry!("git_config.read_only", "Solo lectura", "Read-only"),
    entry!("git_config.overridden", "Anulada", "Overridden"),
    entry!(
        "git_config.overridden_hint",
        "git usa otro valor: una aparición posterior o la configuración local",
        "git uses another value: a later occurrence or the local configuration"
    ),
    entry!("git_config.empty_value", "(vacío)", "(empty)"),
    entry!(
        "git_config.new_value_for",
        "Valor nuevo de {key}",
        "New value for {key}"
    ),
    entry!(
        "git_config.new_secret_placeholder",
        "Escribe un valor nuevo",
        "Type a new value"
    ),
    entry!(
        "git_config.secret_hint",
        "El valor actual no se muestra: escribe uno nuevo para reemplazarlo.",
        "The current value is not shown: type a new one to replace it."
    ),
    entry!("git_config.edit", "Editar", "Edit"),
    entry!("git_config.edit_aria", "Editar {key}", "Edit {key}"),
    entry!("git_config.delete", "Eliminar", "Delete"),
    entry!("git_config.delete_aria", "Eliminar {key}", "Delete {key}"),
    entry!(
        "git_config.saved",
        "Configuración guardada",
        "Configuration saved"
    ),
    entry!(
        "git_config.save_failed",
        "No se pudo guardar la configuración",
        "Could not save the configuration"
    ),
    entry!(
        "git_config.add_title",
        "Añadir clave de configuración",
        "Add configuration key"
    ),
    entry!(
        "git_config.add_scope",
        "Se escribirá en la configuración {scope}.",
        "It will be written to the {scope} configuration."
    ),
    entry!("git_config.key", "Clave", "Key"),
    entry!("git_config.value", "Valor", "Value"),
    entry!(
        "git_config.key_help",
        "Formato sección.nombre o sección.subsección.nombre",
        "Format section.name or section.subsection.name"
    ),
    entry!(
        "git_config.invalid_key",
        "Clave no válida: usa sección.nombre (letras, números y guiones)",
        "Invalid key: use section.name (letters, numbers and hyphens)"
    ),
    entry!("git_config.added", "Clave añadida", "Key added"),
    entry!("git_config.delete_title", "Eliminar {key}", "Delete {key}"),
    entry!(
        "git_config.delete_summary",
        "Se eliminarán todas las apariciones de esta clave en el ámbito elegido:",
        "Every occurrence of this key in the chosen scope will be removed:"
    ),
    entry!("git_config.scope", "Ámbito", "Scope"),
    entry!("git_config.origin", "Archivo", "File"),
    entry!(
        "git_config.delete_warning",
        "git dejará de usar este valor; si otro ámbito la define, pasará a usar ese.",
        "git will stop using this value; if another scope defines it, that value will be used."
    ),
    entry!("git_config.deleted", "Clave eliminada", "Key deleted"),
    entry!(
        "git_config.delete_failed",
        "No se pudo eliminar la clave",
        "Could not delete the key"
    ),
    entry!(
        "git_config.open_diff_tool",
        "Abrir en herramienta externa",
        "Open in external tool"
    ),
    entry!(
        "git_config.open_merge_tool",
        "Resolver en herramienta externa",
        "Resolve in external tool"
    ),
    entry!(
        "git_config.tool_opened",
        "Abierto en la herramienta externa",
        "Opened in the external tool"
    ),
    entry!(
        "git_config.tool_unavailable",
        "Herramienta externa no disponible",
        "External tool not available"
    ),
    entry!(
        "git_config.tool_not_configured",
        "No hay ninguna herramienta de comparación o fusión configurada.",
        "No diff or merge tool is configured."
    ),
    entry!(
        "git_config.tool_not_found",
        "La herramienta configurada no está instalada o no está en el PATH.",
        "The configured tool is not installed or not on the PATH."
    ),
    entry!(
        "git_config.tool_fallback_hint",
        "Elige una en Ajustes → Configuración de git o usa el diff de Arka.",
        "Choose one in Settings → Git configuration or use Arka's diff."
    ),
    entry!(
        "git_config.tool_failed",
        "No se pudo abrir la herramienta externa",
        "Could not open the external tool"
    ),
    // ── F-40 · Sparse checkout y clonado parcial (#207) ──
    entry!("sparse.title", "Rutas del worktree", "Worktree paths"),
    entry!("sparse.mode_full", "Completo", "Full"),
    entry!("sparse.mode_partial", "Parcial", "Partial"),
    entry!("sparse.mode_sparse", "Sparse", "Sparse"),
    entry!(
        "sparse.mode_partial_sparse",
        "Parcial + sparse",
        "Partial + sparse"
    ),
    entry!(
        "sparse.statusbar_title",
        "Modo del worktree: clonado parcial o árbol parcial",
        "Worktree mode: partial clone or sparse checkout"
    ),
    entry!(
        "sparse.full_hint",
        "Todo el árbol del repositorio está en disco. Activa el árbol parcial para trabajar solo con algunas carpetas.",
        "The whole repository tree is on disk. Enable sparse checkout to work with only some folders."
    ),
    entry!(
        "sparse.non_cone",
        "Este worktree usa patrones sparse no cono. Arka solo gestiona carpetas (modo cono): desactívalo para volver al árbol completo.",
        "This worktree uses non-cone sparse patterns. Arka only manages folders (cone mode): disable it to get the full tree back."
    ),
    entry!("sparse.included", "Carpetas incluidas", "Included folders"),
    entry!(
        "sparse.root_only",
        "Solo los archivos de la raíz",
        "Only the root files"
    ),
    entry!(
        "sparse.top_level",
        "Carpetas de primer nivel",
        "Top-level folders"
    ),
    entry!("sparse.folder_present", "{dir}: en disco", "{dir}: on disk"),
    entry!(
        "sparse.folder_absent",
        "{dir}: fuera del árbol parcial",
        "{dir}: outside the sparse checkout"
    ),
    entry!("sparse.add", "Añadir", "Add"),
    entry!("sparse.add_label", "Carpetas a añadir", "Folders to add"),
    entry!(
        "sparse.add_placeholder",
        "apps/web, libs/core",
        "apps/web, libs/core"
    ),
    entry!("sparse.added", "Rutas añadidas", "Paths added"),
    entry!(
        "sparse.add_failed",
        "No se pudieron añadir las rutas",
        "Could not add the paths"
    ),
    entry!("sparse.remove", "Quitar", "Remove"),
    entry!("sparse.remove_aria", "Quitar {path}", "Remove {path}"),
    entry!(
        "sparse.remove_title",
        "Quitar «{path}» del árbol parcial",
        "Remove “{path}” from the sparse checkout"
    ),
    entry!(
        "sparse.remove_summary",
        "Los archivos de esa carpeta desaparecerán del disco (siguen en el historial y puedes volver a añadirla).",
        "The files in that folder will disappear from disk (they stay in history and you can add it again)."
    ),
    entry!(
        "sparse.enable",
        "Activar árbol parcial",
        "Enable sparse checkout"
    ),
    entry!(
        "sparse.enable_title",
        "Activar árbol parcial",
        "Enable sparse checkout"
    ),
    entry!(
        "sparse.enable_summary",
        "Solo quedarán en disco los archivos de la raíz; después añade las carpetas con las que trabajas.",
        "Only the root files will stay on disk; then add the folders you work with."
    ),
    entry!(
        "sparse.disable",
        "Desactivar árbol parcial",
        "Disable sparse checkout"
    ),
    entry!(
        "sparse.disable_title",
        "Desactivar árbol parcial",
        "Disable sparse checkout"
    ),
    entry!(
        "sparse.disable_summary",
        "Todas las carpetas vuelven al disco. En un clonado parcial, git descargará los contenidos que falten.",
        "All folders come back to disk. In a partial clone, git will download the missing contents."
    ),
    entry!("sparse.appear", "Aparecen", "Appear"),
    entry!("sparse.disappear", "Desaparecen", "Disappear"),
    entry!(
        "sparse.no_folder_change",
        "No cambia ninguna carpeta de primer nivel.",
        "No top-level folder changes."
    ),
    entry!(
        "sparse.at_risk_one",
        "{n} archivo con cambios sin commit quedará fuera del conjunto",
        "{n} file with uncommitted changes will fall outside the set"
    ),
    entry!(
        "sparse.at_risk_many",
        "{n} archivos con cambios sin commit quedarán fuera del conjunto",
        "{n} files with uncommitted changes will fall outside the set"
    ),
    entry!(
        "sparse.at_risk_aria",
        "Archivos con cambios sin commit",
        "Files with uncommitted changes"
    ),
    entry!(
        "sparse.ack",
        "Entiendo que git dejará esos archivos en disco aunque estén fuera del conjunto",
        "I understand git will leave those files on disk even though they are outside the set"
    ),
    entry!(
        "sparse.applied",
        "Rutas del worktree actualizadas",
        "Worktree paths updated"
    ),
    entry!(
        "sparse.apply_failed",
        "No se pudieron actualizar las rutas",
        "Could not update the paths"
    ),
    entry!("clone.partial_title", "Clonado parcial", "Partial clone"),
    entry!(
        "clone.partial_none",
        "Completo (todo el historial y contenidos)",
        "Full (all history and contents)"
    ),
    entry!(
        "clone.partial_blob_none",
        "Sin contenidos (--filter=blob:none)",
        "No contents (--filter=blob:none)"
    ),
    entry!(
        "clone.partial_tree_zero",
        "Sin árboles (--filter=tree:0)",
        "No trees (--filter=tree:0)"
    ),
    entry!("clone.sparse_title", "Árbol parcial", "Sparse checkout"),
    entry!(
        "clone.sparse_toggle",
        "Árbol parcial: solo algunas carpetas",
        "Sparse checkout: only some folders"
    ),
    entry!("clone.sparse_folders", "Carpetas", "Folders"),
    entry!(
        "clone.sparse_help",
        "Una por línea (o separadas por comas). Los archivos de la raíz siempre se incluyen.",
        "One per line (or comma-separated). Root files are always included."
    ),
    entry!("clone.sparse_off", "No (árbol completo)", "No (full tree)"),
    entry!(
        "clone.sparse_root_only",
        "Solo los archivos de la raíz",
        "Only the root files"
    ),
    entry!("clone.mode_summary", "Modo de clonado", "Clone mode"),
    // ─────────── F-26.12–F-26.15 · Objetos y acciones de Git LFS (#206) ───────────
    entry!("lfs.cached", "en caché", "cached"),
    entry!("lfs.install_link", "Instalar git-lfs", "Install git-lfs"),
    entry!(
        "lfs.hooks_title",
        "Git LFS no está activado en este repositorio.",
        "Git LFS is not enabled in this repository."
    ),
    entry!(
        "lfs.hooks_hint",
        "Faltan el filtro o los hooks (git lfs install --local): los archivos nuevos podrían subirse como binarios normales.",
        "The filter or hooks are missing (git lfs install --local): new files could be pushed as regular binaries."
    ),
    entry!("lfs.hooks_install", "Activar Git LFS", "Enable Git LFS"),
    entry!("lfs.fetch", "Traer objetos", "Fetch objects"),
    entry!(
        "lfs.fetch_hint",
        "Ejecuta git lfs fetch: descarga a .git/lfs sin cambiar los archivos",
        "Runs git lfs fetch: downloads into .git/lfs without changing the files"
    ),
    entry!("lfs.fetched", "Objetos LFS traídos", "LFS objects fetched"),
    entry!(
        "lfs.fetch_failed",
        "No se pudieron traer los objetos LFS",
        "Could not fetch the LFS objects"
    ),
    entry!("lfs.pull_one", "Descargar {path}", "Download {path}"),
    entry!(
        "lfs.fetch_one",
        "Traer {path} sin aplicarlo",
        "Fetch {path} without applying it"
    ),
    entry!("lfs.fsck", "Comprobar integridad", "Check integrity"),
    entry!(
        "lfs.fsck_hint",
        "Ejecuta git lfs fsck --dry-run (no mueve nada)",
        "Runs git lfs fsck --dry-run (moves nothing)"
    ),
    entry!(
        "lfs.fsck_ok",
        "Objetos y punteros LFS correctos",
        "LFS objects and pointers are OK"
    ),
    entry!(
        "lfs.fsck_issues_one",
        "{n} problema de integridad",
        "{n} integrity problem"
    ),
    entry!(
        "lfs.fsck_issues_many",
        "{n} problemas de integridad",
        "{n} integrity problems"
    ),
    entry!(
        "lfs.fsck_failed",
        "No se pudo comprobar la integridad de LFS",
        "Could not check LFS integrity"
    ),
    entry!("lfs.objects_title", "Objetos de Git LFS", "Git LFS objects"),
    entry!("lfs.col_path", "Ruta", "Path"),
    entry!("lfs.col_oid", "OID", "OID"),
    entry!("lfs.col_size", "Tamaño", "Size"),
    entry!("lfs.col_state", "Estado", "State"),
    entry!(
        "lfs.pointer_diff_title",
        "Puntero de Git LFS",
        "Git LFS pointer"
    ),
    entry!(
        "lfs.pointer_diff_hint",
        "El archivo está en Git LFS: el commit solo guarda este puntero al objeto.",
        "The file is in Git LFS: the commit only stores this pointer to the object."
    ),
    entry!("lfs.pointer_diff_before", "Antes", "Before"),
    entry!("lfs.pointer_diff_after", "Después", "After"),
    entry!("lfs.badge", "LFS", "LFS"),
    entry!(
        "lfs.badge_hint",
        "Archivo gestionado por Git LFS",
        "File managed by Git LFS"
    ),
    entry!(
        "clone.lfs_objects",
        "Descargar objetos LFS",
        "Download LFS objects"
    ),
    entry!(
        "clone.lfs_objects_off",
        "Solo se clonarán los punteros (GIT_LFS_SKIP_SMUDGE=1). Descárgalos luego desde Dependencias.",
        "Only the pointers will be cloned (GIT_LFS_SKIP_SMUDGE=1). Download them later from Dependencies."
    ),
    // F-41 · Mejoras de código con IA (#192)
    entry!("improve.open", "Mejoras con IA", "AI improvements"),
    entry!(
        "improve.menu_commit",
        "Analizar mejoras con IA…",
        "Analyze improvements with AI…"
    ),
    entry!(
        "improve.title",
        "Mejoras con IA · {target}",
        "AI improvements · {target}"
    ),
    entry!(
        "improve.estimating",
        "Calculando qué se enviaría…",
        "Working out what would be sent…"
    ),
    entry!(
        "improve.plan_intro",
        "Antes de llamar al proveedor, revisa lo que se va a enviar. No se envía nada hasta que confirmes.",
        "Before calling the provider, check what will be sent. Nothing is sent until you confirm."
    ),
    entry!(
        "improve.estimate",
        "Estimación del envío",
        "Request estimate"
    ),
    entry!("improve.files", "Archivos", "Files"),
    entry!("improve.lines", "Líneas cambiadas", "Changed lines"),
    entry!("improve.tokens", "Tokens aprox.", "Approx. tokens"),
    entry!(
        "improve.provider",
        "Proveedor y modelo",
        "Provider and model"
    ),
    entry!(
        "improve.memory_on",
        "Se adjunta contexto de la memoria del repositorio y sus convenciones.",
        "Repository memory context and conventions are attached."
    ),
    entry!(
        "improve.memory_off",
        "Sin memoria indexada: solo se envían el diff y las convenciones que haya.",
        "No indexed memory: only the diff and any conventions are sent."
    ),
    entry!(
        "improve.omitted",
        "No se envían (política de secretos, lockfiles o binarios): {files}",
        "Not sent (secrets policy, lockfiles or binaries): {files}"
    ),
    entry!(
        "improve.truncated",
        "Recortados por presupuesto (solo se analiza una parte): {files}",
        "Cut by the budget (only part is analyzed): {files}"
    ),
    entry!(
        "improve.nothing_to_send",
        "No queda nada que analizar después de aplicar la política de secretos.",
        "Nothing is left to analyze after applying the secrets policy."
    ),
    entry!(
        "improve.detect_ai",
        "Estimar código probablemente generado por IA",
        "Estimate code probably generated by AI"
    ),
    entry!(
        "improve.detect_ai_hint",
        "Es una heurística, no una prueba de autoría. Sirve para decidir qué revisar con más cuidado.",
        "It is a heuristic, not proof of authorship. It helps you decide what to review more carefully."
    ),
    entry!(
        "improve.run",
        "Analizar (≈ {tokens} tokens)",
        "Analyze (≈ {tokens} tokens)"
    ),
    entry!(
        "improve.running",
        "Analizando el cambio…",
        "Analyzing the change…"
    ),
    entry!(
        "improve.received",
        "{n} caracteres recibidos",
        "{n} characters received"
    ),
    entry!("improve.cancel", "Cancelar análisis", "Cancel analysis"),
    entry!(
        "model_switch.title",
        "Cambiar modelo de IA",
        "Change AI model"
    ),
    entry!("model_switch.none", "Conectar IA", "Connect AI"),
    entry!("model_switch.provider", "Proveedor", "Provider"),
    entry!(
        "model_switch.search",
        "Buscar modelo o escribir su id",
        "Search a model or type its id"
    ),
    entry!("model_switch.models", "Modelos", "Models"),
    entry!(
        "model_switch.loading",
        "Cargando modelos…",
        "Loading models…"
    ),
    entry!(
        "model_switch.no_match",
        "Ningún modelo coincide.",
        "No model matches."
    ),
    entry!("model_switch.free", "Gratis", "Free"),
    entry!("model_switch.use_custom", "Usar «{model}»", "Use “{model}”"),
    entry!(
        "model_switch.global",
        "Se usa en toda la app.",
        "Used across the app."
    ),
    entry!("model_switch.settings", "Ajustes de IA…", "AI settings…"),
    entry!(
        "model_switch.changed",
        "Modelo cambiado a {model}",
        "Model changed to {model}"
    ),
    entry!(
        "model_switch.failed",
        "No se pudo cambiar el modelo",
        "Could not change the model"
    ),
    entry!(
        "improve.step_prepared",
        "Cambio preparado",
        "Change prepared"
    ),
    entry!(
        "improve.step_prepared_one",
        "{n} archivo · ≈ {tokens} tokens de entrada",
        "{n} file · ≈ {tokens} input tokens"
    ),
    entry!(
        "improve.step_prepared_many",
        "{n} archivos · ≈ {tokens} tokens de entrada",
        "{n} files · ≈ {tokens} input tokens"
    ),
    entry!(
        "improve.step_waiting",
        "Esperando respuesta de {provider}",
        "Waiting for {provider} to answer"
    ),
    entry!(
        "improve.step_answering",
        "{provider} está respondiendo",
        "{provider} is answering"
    ),
    entry!(
        "improve.step_thinking",
        "{provider} está razonando",
        "{provider} is reasoning"
    ),
    entry!(
        "improve.step_thinking_detail",
        "≈ {tokens} tokens de razonamiento · {model}",
        "≈ {tokens} reasoning tokens · {model}"
    ),
    entry!("improve.usage_thinking", "Razonamiento", "Reasoning"),
    entry!(
        "improve.thinking_long",
        "El modelo está pensando antes de responder. Si en 4 min no empieza, el análisis se corta solo y te lo indicamos.",
        "The model is thinking before answering. If it has not started within 4 min, the analysis stops on its own and we let you know."
    ),
    entry!(
        "improve.step_findings",
        "Buscando mejoras",
        "Looking for improvements"
    ),
    entry!(
        "improve.step_findings_reading",
        "Leyendo el diff…",
        "Reading the diff…"
    ),
    entry!(
        "improve.step_findings_one",
        "{n} mejora detectada",
        "{n} improvement found"
    ),
    entry!(
        "improve.step_findings_many",
        "{n} mejoras detectadas",
        "{n} improvements found"
    ),
    entry!("improve.step_file", "revisando {path}", "reviewing {path}"),
    entry!(
        "improve.step_ai",
        "Estimando código generado por IA",
        "Estimating AI-generated code"
    ),
    entry!(
        "improve.step_ai_pending",
        "Al terminar las mejoras",
        "After the improvements"
    ),
    entry!(
        "improve.step_ai_one",
        "{n} bloque evaluado",
        "{n} block evaluated"
    ),
    entry!(
        "improve.step_ai_many",
        "{n} bloques evaluados",
        "{n} blocks evaluated"
    ),
    entry!("improve.usage", "Consumo estimado", "Estimated usage"),
    entry!("improve.usage_input", "Entrada", "Input"),
    entry!("improve.usage_output", "Salida", "Output"),
    entry!("improve.usage_total", "Total", "Total"),
    entry!("improve.usage_speed", "Velocidad", "Speed"),
    entry!("improve.usage_elapsed", "Tiempo", "Time"),
    entry!("improve.usage_speed_value", "{n} tok/s", "{n} tok/s"),
    entry!(
        "improve.usage_note",
        "Aproximado (~4 caracteres por token).",
        "Approximate (~4 characters per token)."
    ),
    entry!(
        "improve.slow",
        "Algunos modelos tardan en empezar a responder. Sigue trabajando; puedes cancelar cuando quieras.",
        "Some models take a while to start answering. It is still working; you can cancel at any time."
    ),
    entry!(
        "improve.failed",
        "No se pudo analizar el cambio",
        "Could not analyze the change"
    ),
    entry!(
        "improve.summary_one",
        "{n} mejora · archivos analizados: {files}",
        "{n} improvement · files analysed: {files}"
    ),
    entry!(
        "improve.summary_many",
        "{n} mejoras · archivos analizados: {files}",
        "{n} improvements · files analysed: {files}"
    ),
    entry!(
        "improve.ai_disclaimer",
        "Las marcas de IA son una estimación heurística, no una prueba ni un juicio sobre quién escribió el código.",
        "AI marks are a heuristic estimate, not proof or a judgement about who wrote the code."
    ),
    entry!(
        "improve.filters",
        "Filtros de mejoras",
        "Improvement filters"
    ),
    entry!("improve.category", "Categoría", "Category"),
    entry!(
        "improve.all_categories",
        "Todas las categorías",
        "All categories"
    ),
    entry!(
        "improve.careful",
        "Revisar con más cuidado",
        "Review more carefully"
    ),
    entry!(
        "improve.nothing_found",
        "La IA no ha encontrado mejoras relevantes en este cambio.",
        "The AI found no relevant improvements in this change."
    ),
    entry!(
        "improve.no_match",
        "Ninguna mejora coincide con los filtros.",
        "No improvement matches the filters."
    ),
    entry!("improve.sev_important", "Importante", "Important"),
    entry!("improve.sev_minor", "Menor", "Minor"),
    entry!("improve.sev_nit", "Detalle", "Nit"),
    entry!(
        "improve.cat_simplification",
        "Simplificación",
        "Simplification"
    ),
    entry!("improve.cat_readability", "Legibilidad", "Readability"),
    entry!("improve.cat_performance", "Rendimiento", "Performance"),
    entry!("improve.cat_errors", "Errores", "Errors"),
    entry!("improve.cat_security", "Seguridad", "Security"),
    entry!("improve.cat_tests", "Tests", "Tests"),
    entry!("improve.cat_architecture", "Arquitectura", "Architecture"),
    entry!("improve.evidence", "Evidencia", "Evidence"),
    entry!("improve.inference", "Inferencia", "Inference"),
    entry!(
        "improve.ai_high_metadata",
        "IA probable (metadatos)",
        "Likely AI (metadata)"
    ),
    entry!("improve.ai_high", "IA probable", "Likely AI"),
    entry!("improve.ai_medium", "IA posible", "Possible AI"),
    entry!("improve.ai_low", "IA poco probable", "AI unlikely"),
    entry!(
        "improve.ai_section",
        "Estimación de código generado por IA",
        "AI-generated code estimate"
    ),
    entry!("improve.suggested_diff", "Diff sugerido", "Suggested diff"),
    entry!("improve.copy", "Copiar", "Copy"),
    entry!("improve.copied", "Mejora copiada", "Improvement copied"),
    entry!("improve.to_draft", "A borrador", "To draft"),
    entry!(
        "improve.drafted",
        "Guardada como comentario borrador",
        "Saved as a draft comment"
    ),
    entry!("improve.apply", "Aplicar diff…", "Apply diff…"),
    entry!("improve.step_preview", "Vista previa", "Preview"),
    entry!(
        "improve.apply_intro",
        "Diff sugerido para {loc}. Se comprueba con git apply --check antes de tocar nada.",
        "Suggested diff for {loc}. It is checked with git apply --check before touching anything."
    ),
    entry!(
        "improve.checking",
        "Comprobando si se puede aplicar…",
        "Checking whether it applies…"
    ),
    entry!(
        "improve.check_ok",
        "Se puede aplicar limpiamente a: {files}",
        "It applies cleanly to: {files}"
    ),
    entry!(
        "improve.check_failed",
        "El diff no encaja con tu working tree actual; no se puede aplicar.",
        "The diff does not match your current working tree; it cannot be applied."
    ),
    entry!(
        "improve.summary_files",
        "Se modificarán en el working tree: {files}",
        "These will change in the working tree: {files}"
    ),
    entry!(
        "improve.summary_no_commit",
        "No se hace commit ni se toca el índice.",
        "No commit is made and the index is not touched."
    ),
    entry!(
        "improve.summary_undo",
        "Puedes deshacerlo descartando los cambios del archivo en «Cambios».",
        "You can undo it by discarding the file's changes in «Changes»."
    ),
    entry!(
        "improve.confirm_apply",
        "Aplicar al working tree",
        "Apply to working tree"
    ),
    entry!(
        "improve.applied",
        "Diff aplicado al working tree",
        "Diff applied to the working tree"
    ),
    entry!(
        "improve.apply_failed",
        "No se pudo aplicar el diff",
        "Could not apply the diff"
    ),
    // ─────────── F-32.5–F-32.9 · Passphrase segura, importar, borrar y páginas de la forja (#235) ───────────
    entry!(
        "ssh_keys.unlock_title",
        "Cargar clave protegida",
        "Load protected key"
    ),
    entry!(
        "ssh_keys.unlock_intro",
        "La clave {key} tiene passphrase. Escríbela para cargarla en ssh-agent.",
        "The key {key} has a passphrase. Type it to load the key into ssh-agent."
    ),
    entry!(
        "ssh_keys.unlock_note",
        "La passphrase va a ssh-add por SSH_ASKPASS, no en la línea de órdenes, y Arka no la guarda.",
        "The passphrase goes to ssh-add through SSH_ASKPASS, not on the command line, and Arka does not store it."
    ),
    entry!(
        "ssh_keys.unlock_confirm",
        "Cargar en el agente",
        "Load into agent"
    ),
    entry!(
        "ssh_keys.unlock_passphrase",
        "Passphrase de la clave",
        "Key passphrase"
    ),
    entry!(
        "ssh_keys.unlock_wrong",
        "La passphrase no es correcta. Vuelve a intentarlo.",
        "The passphrase is not correct. Try again."
    ),
    entry!("ssh_keys.import", "Importar", "Import"),
    entry!(
        "ssh_keys.import_title",
        "Importar clave SSH",
        "Import SSH key"
    ),
    entry!("ssh_keys.import_step_source", "Origen", "Source"),
    entry!(
        "ssh_keys.import_path",
        "Ruta de la clave privada",
        "Private key path"
    ),
    entry!(
        "ssh_keys.import_path_help",
        "Ruta absoluta. Su .pub debe estar en la misma carpeta.",
        "Absolute path. Its .pub must be in the same folder."
    ),
    entry!("ssh_keys.import_from", "Desde", "From"),
    entry!("ssh_keys.import_to", "A", "To"),
    entry!(
        "ssh_keys.import_note",
        "Se copia sin sobrescribir nada; el original no se toca.",
        "It is copied without overwriting anything; the original is left untouched."
    ),
    entry!("ssh_keys.import_confirm", "Importar", "Import"),
    entry!("ssh_keys.imported", "Clave importada", "Key imported"),
    entry!("ssh_keys.delete", "Borrar clave", "Delete key"),
    entry!(
        "ssh_keys.delete_aria",
        "Borrar la clave {key}",
        "Delete the key {key}"
    ),
    entry!(
        "ssh_keys.delete_title",
        "Borrar la clave {name}",
        "Delete the key {name}"
    ),
    entry!(
        "ssh_keys.delete_agent",
        "También se quitará de ssh-agent.",
        "It will also be removed from ssh-agent."
    ),
    entry!(
        "ssh_keys.delete_warning",
        "Si la usas en una forja o un servidor, quítala también allí.",
        "If you use it on a forge or a server, remove it there too."
    ),
    entry!(
        "ssh_keys.delete_irreversible",
        "Se borrarán la clave privada y la pública. No se puede deshacer.",
        "The private and public keys will be deleted. This cannot be undone."
    ),
    entry!(
        "ssh_keys.delete_type",
        "Escribe {name} para confirmar",
        "Type {name} to confirm"
    ),
    entry!("ssh_keys.deleted", "Clave borrada", "Key deleted"),
    entry!(
        "ssh_keys.forge_pages",
        "Claves en tu forja:",
        "Keys on your forge:"
    ),
    entry!(
        "ssh_keys.forge_page_aria",
        "Abrir la página de claves SSH de {forge}",
        "Open the {forge} SSH keys page"
    ),
    entry!(
        "ssh_keys.forge_page_failed",
        "No se pudo abrir la página",
        "Could not open the page"
    ),
    // F-43: Ajustes → Software de terceros.
    entry!(
        "settings.third_party",
        "Software de terceros",
        "Third-party software"
    ),
    entry!(
        "third_party.intro",
        "Herramientas externas que usa Arka: si están instaladas, su versión y cómo instalar las que faltan.",
        "External tools Arka uses: whether they are installed, their version and how to install the missing ones."
    ),
    entry!(
        "third_party.loading",
        "Detectando herramientas…",
        "Detecting tools…"
    ),
    entry!(
        "third_party.failed",
        "No se pudieron detectar las herramientas",
        "Could not detect the tools"
    ),
    entry!(
        "third_party.all_installed",
        "Todo instalado",
        "All installed"
    ),
    entry!("third_party.missing", "Faltan {n}", "{n} missing"),
    entry!("third_party.installed", "Instalada", "Installed"),
    entry!(
        "third_party.installed_version",
        "Instalada · {version}",
        "Installed · {version}"
    ),
    entry!("third_party.not_installed", "No instalada", "Not installed"),
    entry!("third_party.required", "Obligatoria", "Required"),
    entry!("third_party.optional", "Opcional", "Optional"),
    entry!(
        "third_party.how_to_install",
        "Cómo instalarla",
        "How to install it"
    ),
    entry!("third_party.manual", "Manual", "Manual"),
    entry!("third_party.copy", "Copiar el comando", "Copy the command"),
    entry!("third_party.copied", "Comando copiado", "Command copied"),
    entry!("third_party.install", "Instalar", "Install"),
    entry!("third_party.installing", "Instalando…", "Installing…"),
    entry!("third_party.docs", "Documentación", "Documentation"),
    entry!(
        "third_party.install_title",
        "Instalar {name}",
        "Install {name}"
    ),
    entry!(
        "third_party.install_confirm",
        "Arka ejecutará este comando en tu equipo. Puede tardar unos minutos.",
        "Arka will run this command on your computer. It may take a few minutes."
    ),
    entry!(
        "third_party.install_done",
        "{name} instalado",
        "{name} installed"
    ),
    entry!(
        "third_party.install_failed",
        "La instalación falló",
        "The installation failed"
    ),
    // F-44.1: Herramientas → Engram.
    entry!("repo.engram", "Engram", "Engram"),
    entry!("engram.title", "Engram", "Engram"),
    entry!(
        "engram.description",
        "Memoria persistente de los agentes de IA: decisiones, bugs y descubrimientos.",
        "Persistent memory of AI agents: decisions, bugs and discoveries."
    ),
    entry!(
        "engram.description_project",
        "Memoria de los agentes de IA · proyecto {project}",
        "AI agents' memory · project {project}"
    ),
    entry!(
        "engram.loading",
        "Cargando la memoria…",
        "Loading the memory…"
    ),
    entry!(
        "engram.status_failed",
        "No se pudo consultar Engram",
        "Could not query Engram"
    ),
    entry!(
        "engram.list_failed",
        "No se pudo cargar la memoria",
        "Could not load the memory"
    ),
    entry!("engram.chip_missing", "No instalado", "Not installed"),
    entry!("engram.chip_stopped", "Parado", "Stopped"),
    entry!("engram.chip_running", "En marcha", "Running"),
    entry!(
        "engram.chip_running_version",
        "En marcha · {version}",
        "Running · {version}"
    ),
    entry!(
        "engram.not_installed_title",
        "Engram no está instalado",
        "Engram is not installed"
    ),
    entry!(
        "engram.not_installed_hint",
        "Engram guarda lo que los agentes de IA aprenden del proyecto entre sesiones. Al instalarlo, el MCP de Arka incluye sus herramientas mem_* sin configurar nada más.",
        "Engram keeps what AI agents learn about the project across sessions. Once installed, Arka's MCP includes its mem_* tools with no extra setup."
    ),
    entry!(
        "engram.open_third_party",
        "Instalar desde Software de terceros",
        "Install from Third-party software"
    ),
    entry!("engram.docs", "Qué es Engram", "What is Engram"),
    entry!(
        "engram.stopped_title",
        "Engram no está en marcha.",
        "Engram is not running."
    ),
    entry!(
        "engram.stopped_hint",
        "Inicia su servicio local para ver la memoria (equivale a «engram run -d»).",
        "Start its local service to see the memory (same as “engram run -d”)."
    ),
    entry!("engram.start", "Iniciar Engram", "Start Engram"),
    entry!("engram.starting", "Iniciando…", "Starting…"),
    entry!(
        "engram.start_failed",
        "No se pudo iniciar Engram",
        "Could not start Engram"
    ),
    entry!(
        "engram.search_placeholder",
        "Buscar en la memoria (Enter)",
        "Search the memory (Enter)"
    ),
    entry!("engram.scope", "Ámbito", "Scope"),
    entry!("engram.scope_project", "Este proyecto", "This project"),
    entry!("engram.scope_all", "Todos los proyectos", "All projects"),
    entry!(
        "engram.list_aria",
        "Observaciones de la memoria",
        "Memory observations"
    ),
    entry!("engram.empty_title", "Sin observaciones", "No observations"),
    entry!(
        "engram.empty_hint",
        "Cuando un agente guarde algo con mem_save aparecerá aquí.",
        "When an agent saves something with mem_save it will show up here."
    ),
    entry!(
        "engram.pick",
        "Elige una observación",
        "Pick an observation"
    ),
    entry!("engram.revisions", "{n} revisiones", "{n} revisions"),
    entry!("engram.no_content", "Sin contenido", "No content"),
    entry!("engram.section_what", "Qué", "What"),
    entry!("engram.section_why", "Por qué", "Why"),
    entry!("engram.section_where", "Dónde", "Where"),
    entry!("engram.section_learned", "Aprendido", "Learned"),
    // #256 / #281: menú «Herramientas» de la barra de pestañas del repositorio.
    entry!("repo.tabs_more", "Herramientas", "Tools"),
    entry!(
        "repo.tabs_more_title",
        "Más vistas y herramientas del repositorio",
        "More repository views and tools"
    ),
    // #281: grupos de la barra de herramientas y selector de worktrees.
    entry!("repo.sync_group", "Sincronizar", "Sync"),
    entry!("repo.panels_group", "Paneles", "Panels"),
    entry!("repo.stash_actions", "Acciones de stash", "Stash actions"),
    entry!(
        "repo.stash_save",
        "Guardar cambios en el stash…",
        "Save changes to the stash…"
    ),
    entry!(
        "repo.stash_pop",
        "Recuperar el último stash…",
        "Restore the latest stash…"
    ),
    entry!(
        "worktrees.switch_title",
        "Cambiar de worktree, crear uno o limpiar huérfanos",
        "Switch worktree, create one or clean up orphans"
    ),
    entry!(
        "worktrees.switch_sr_one",
        ", worktree activo",
        ", active worktree"
    ),
    entry!(
        "worktrees.switch_sr_many",
        ", worktree activo de {n}",
        ", active worktree of {n}"
    ),
    // F-42 (#258): segundo plano y restauración del estado.
    entry!(
        "background.close_label",
        "Al cerrar la ventana",
        "When closing the window"
    ),
    entry!(
        "background.close_help",
        "En segundo plano, Arka sigue trayendo cambios de los remotos y mantiene activos la memoria, el mantenimiento, las notificaciones y las terminales. Vuelve desde el icono de la bandeja.",
        "In the background, auto-fetch, memory, maintenance, notifications and terminals keep running. Come back from the tray icon."
    ),
    entry!(
        "background.close_background",
        "Seguir en segundo plano",
        "Keep running in the background"
    ),
    entry!("background.close_quit", "Salir", "Quit"),
    entry!(
        "background.no_tray_setting",
        "Este sistema no tiene bandeja: al cerrar la ventana, Arka se cerrará del todo.",
        "This system has no tray: closing the window will quit Arka."
    ),
    entry!(
        "background.no_tray_title",
        "Sin bandeja del sistema",
        "No system tray"
    ),
    entry!(
        "background.no_tray_body",
        "No se puede seguir en segundo plano: al cerrar la ventana, Arka se cerrará del todo.",
        "Arka can't keep running in the background: closing the window will quit it."
    ),
    entry!("background.quit_title", "¿Salir de Arka?", "Quit Arka?"),
    entry!(
        "background.quit_body",
        "Operaciones en curso: {n} (publicación, clonado, indexación…). Si sales ahora, se cancelarán.",
        "Operations in progress: {n} (push, clone, indexing…). Quitting now will cancel them."
    ),
    entry!("background.quit_cancel", "Seguir en Arka", "Stay in Arka"),
    entry!("background.quit_confirm", "Salir igualmente", "Quit anyway"),
    entry!(
        "background.terminals_restored",
        "Terminales reabiertas: {n}",
        "Terminals reopened: {n}"
    ),
    entry!(
        "background.terminals_restored_body",
        "Mismas carpetas que al salir, con un shell nuevo: los procesos anteriores terminaron al cerrar Arka.",
        "Same folders as before, with a new shell: the previous processes ended when Arka quit."
    ),
    // F-42 (#260): arrancar con el sistema y atajo de salir.
    entry!(
        "background.launch_at_login",
        "Arrancar con el sistema",
        "Start with the system"
    ),
    entry!(
        "background.launch_at_login_help",
        "Arka se abre al iniciar sesión y espera en la bandeja, trayendo cambios automáticamente y con la memoria al día.",
        "Arka opens when you log in and waits in the tray, keeping auto-fetch and memory up to date."
    ),
    entry!(
        "background.launch_at_login_no_tray",
        "Sin bandeja del sistema, Arka arrancará con la ventana visible.",
        "Without a system tray, Arka will start with its window visible."
    ),
    entry!(
        "background.launch_at_login_failed",
        "No se pudo cambiar el arranque con el sistema",
        "Could not change start with the system"
    ),
    entry!("shortcuts.quit", "Salir de Arka", "Quit Arka"),
    // ─────────── Errores que enseñan (#268) ───────────
    entry!(
        "errors.not_repo_title",
        "No es un repositorio git",
        "Not a git repository"
    ),
    entry!(
        "errors.not_repo_cause",
        "La carpeta no contiene un repositorio git, o se ha movido o borrado.",
        "The folder does not contain a git repository, or it was moved or deleted."
    ),
    entry!(
        "errors.not_repo_action",
        "Comprueba la ruta del proyecto o vuelve a añadirlo desde Proyectos.",
        "Check the project path or add it again from Projects."
    ),
    entry!(
        "errors.bad_object_title",
        "Faltan objetos o están dañados",
        "Objects are missing or damaged"
    ),
    entry!(
        "errors.bad_object_cause",
        "Git no encuentra un objeto al que apunta el repositorio (por ejemplo, HEAD). Suele pasar tras una copia incompleta o un fallo del disco.",
        "Git cannot find an object the repository points to (for example, HEAD). This usually follows an incomplete copy or a disk failure."
    ),
    entry!(
        "errors.bad_object_action",
        "Abre Salud y verifica la integridad (git fsck) para localizar el daño.",
        "Open Health and verify integrity (git fsck) to find the damage."
    ),
    entry!(
        "errors.no_commits_title",
        "La rama aún no tiene commits",
        "The branch has no commits yet"
    ),
    entry!(
        "errors.no_commits_cause",
        "El repositorio está recién creado y no hay nada que mostrar.",
        "The repository is brand new and there is nothing to show."
    ),
    entry!(
        "errors.no_commits_action",
        "Haz el primer commit desde Cambios.",
        "Make the first commit from Changes."
    ),
    entry!(
        "errors.locked_title",
        "El repositorio está bloqueado",
        "The repository is locked"
    ),
    entry!(
        "errors.locked_cause",
        "Otro proceso de git está trabajando, o uno anterior se cortó y dejó el archivo index.lock.",
        "Another git process is running, or a previous one was interrupted and left index.lock behind."
    ),
    entry!(
        "errors.locked_action",
        "Espera a que termine. Si no hay ningún git en marcha, pulsa «Limpiar bloqueo» en Salud del repositorio y reintenta.",
        "Wait for it to finish. If no git is running, press «Clear lock» in the repository Health view and retry."
    ),
    entry!(
        "errors.ownership_title",
        "Git no confía en esta carpeta",
        "Git does not trust this folder"
    ),
    entry!(
        "errors.ownership_cause",
        "La carpeta pertenece a otro usuario y git la bloquea por seguridad.",
        "The folder belongs to another user and git blocks it for safety."
    ),
    entry!(
        "errors.ownership_action",
        "Si confías en ella, ejecuta git config --global --add safe.directory con su ruta.",
        "If you trust it, run git config --global --add safe.directory with its path."
    ),
    entry!(
        "errors.permission_title",
        "Faltan permisos",
        "Missing permissions"
    ),
    entry!(
        "errors.permission_cause",
        "Tu usuario no puede leer o escribir algunos archivos del repositorio.",
        "Your user cannot read or write some files in the repository."
    ),
    entry!(
        "errors.permission_action",
        "Revisa los permisos de la carpeta del repositorio y reintenta.",
        "Check the permissions of the repository folder and retry."
    ),
    entry!(
        "errors.auth_title",
        "El remoto no te reconoce",
        "The remote does not recognise you"
    ),
    entry!(
        "errors.auth_cause",
        "Ha rechazado tus credenciales o tu clave SSH.",
        "It rejected your credentials or your SSH key."
    ),
    entry!(
        "errors.auth_action",
        "Revisa tus credenciales o tus claves SSH en Ajustes y reintenta.",
        "Check your credentials or SSH keys in Settings and retry."
    ),
    entry!(
        "errors.network_title",
        "Sin conexión con el remoto",
        "Cannot reach the remote"
    ),
    entry!(
        "errors.network_cause",
        "No se ha podido contactar con el servidor del remoto.",
        "The remote server could not be contacted."
    ),
    entry!(
        "errors.network_action",
        "Comprueba tu conexión o la URL del remoto y reintenta.",
        "Check your connection or the remote URL and retry."
    ),
    entry!(
        "errors.not_installed_title",
        "No se encuentra git",
        "git was not found"
    ),
    entry!(
        "errors.not_installed_cause",
        "Arka necesita git y no lo encuentra en el sistema.",
        "Arka needs git and cannot find it on this system."
    ),
    entry!(
        "errors.not_installed_action",
        "Instala git o indica su ruta en Ajustes.",
        "Install git or set its path in Settings."
    ),
    entry!(
        "errors.timeout_title",
        "Git ha tardado demasiado",
        "Git took too long"
    ),
    entry!(
        "errors.timeout_cause",
        "La operación superó el tiempo máximo y se ha detenido.",
        "The operation exceeded the time limit and was stopped."
    ),
    entry!(
        "errors.timeout_action",
        "Reintenta. Si el repositorio es muy grande, optimízalo desde Salud.",
        "Retry. If the repository is very large, optimise it from Health."
    ),
    entry!(
        "errors.cancelled_title",
        "Operación cancelada",
        "Operation cancelled"
    ),
    entry!(
        "errors.cancelled_cause",
        "Se ha detenido antes de terminar.",
        "It stopped before finishing."
    ),
    entry!(
        "errors.cancelled_action",
        "Vuelve a lanzarla cuando quieras.",
        "Run it again whenever you want."
    ),
    entry!(
        "errors.local_changes_title",
        "Hay cambios sin guardar",
        "There are unsaved changes"
    ),
    entry!(
        "errors.local_changes_cause",
        "La operación sobrescribiría cambios que no están en ningún commit.",
        "The operation would overwrite changes that are not in any commit."
    ),
    entry!(
        "errors.local_changes_action",
        "Haz commit o guárdalos en un stash y reintenta.",
        "Commit them or stash them and retry."
    ),
    entry!(
        "errors.conflict_title",
        "Hay conflictos",
        "There are conflicts"
    ),
    entry!(
        "errors.conflict_cause",
        "Git no ha podido combinar los cambios por sí solo.",
        "Git could not combine the changes on its own."
    ),
    entry!(
        "errors.conflict_action",
        "Resuelve los conflictos desde Cambios y continúa.",
        "Resolve the conflicts from Changes and continue."
    ),
    entry!(
        "errors.push_rejected_title",
        "El remoto tiene cambios nuevos",
        "The remote has new changes"
    ),
    entry!(
        "errors.push_rejected_cause",
        "El remoto tiene commits que tu rama aún no tiene.",
        "The remote has commits your branch does not have yet."
    ),
    entry!(
        "errors.push_rejected_action",
        "Actualiza la rama y vuelve a publicar.",
        "Pull the changes and push again."
    ),
    entry!(
        "errors.no_upstream_title",
        "La rama no tiene remoto",
        "The branch has no remote"
    ),
    entry!(
        "errors.no_upstream_cause",
        "La rama no sigue a ninguna rama remota.",
        "The branch does not track any remote branch."
    ),
    entry!(
        "errors.no_upstream_action",
        "Publícala con «Publicar rama».",
        "Publish it with “Publish branch”."
    ),
    entry!(
        "errors.unknown_title",
        "Algo ha fallado",
        "Something went wrong"
    ),
    entry!(
        "errors.unknown_cause",
        "Git ha devuelto un error que Arka no sabe explicar.",
        "Git returned an error Arka cannot explain."
    ),
    entry!(
        "errors.unknown_action",
        "Reintenta. Si se repite, revisa el detalle técnico.",
        "Retry. If it happens again, check the technical details."
    ),
    entry!("errors.details", "Detalle técnico", "Technical details"),
    entry!("toast.dismiss", "Cerrar aviso", "Dismiss notification"),
    entry!(
        "health.card_unavailable",
        "Sin datos: no se pudo analizar el repositorio.",
        "No data: the repository could not be analysed."
    ),
    entry!(
        "health.trend_failed",
        "No se pudo cargar la evolución",
        "Could not load the trend"
    ),
    // #334: avisos de las acciones de Salud (antes se mostraban como clave cruda).
    entry!(
        "health.remotes_updated",
        "Remotos actualizados",
        "Remotes updated"
    ),
    entry!(
        "health.remotes_update_failed",
        "No se pudieron traer los remotos",
        "Could not fetch the remotes"
    ),
    entry!(
        "health.pruned",
        "Ramas remotas obsoletas podadas",
        "Stale remote branches pruned"
    ),
    entry!(
        "health.prune_failed",
        "No se pudieron podar las ramas remotas",
        "Could not prune the remote branches"
    ),
    entry!(
        "health.worktrees_cleaned",
        "Worktrees huérfanos limpiados",
        "Orphaned worktrees cleaned up"
    ),
    entry!(
        "health.worktrees_clean_failed",
        "No se pudieron limpiar los worktrees huérfanos",
        "Could not clean up the orphaned worktrees"
    ),
    entry!(
        "health.maintenance_run_done",
        "Mantenimiento completado",
        "Maintenance completed"
    ),
    entry!(
        "health.maintenance_run_failed",
        "El mantenimiento ha fallado",
        "Maintenance failed"
    ),
    entry!(
        "health.maintenance_scheduled_done",
        "Mantenimiento programado",
        "Maintenance scheduled"
    ),
    entry!(
        "health.maintenance_schedule_failed",
        "No se pudo programar el mantenimiento",
        "Could not schedule maintenance"
    ),
    entry!(
        "health.maintenance_stopped",
        "Mantenimiento programado detenido",
        "Scheduled maintenance stopped"
    ),
    entry!(
        "health.maintenance_stop_failed",
        "No se pudo detener el mantenimiento programado",
        "Could not stop scheduled maintenance"
    ),
    entry!(
        "health.integrity_done",
        "Integridad comprobada",
        "Integrity checked"
    ),
    entry!(
        "health.integrity_failed",
        "No se pudo comprobar la integridad",
        "Could not check integrity"
    ),
    // ─────────── #367: selección múltiple del grafo ───────────
    entry!(
        "multi.count_one",
        "1 commit seleccionado",
        "1 commit selected"
    ),
    entry!(
        "multi.count_many",
        "{n} commits seleccionados",
        "{n} commits selected"
    ),
    entry!(
        "multi.panel_aria",
        "Selección de commits",
        "Commit selection"
    ),
    entry!(
        "multi.actions_aria",
        "Acciones sobre la selección",
        "Selection actions"
    ),
    entry!("multi.clear", "Quitar selección", "Clear selection"),
    entry!(
        "multi.hint",
        "Shift+clic amplía el rango, Ctrl/Cmd+clic suma o quita commits y Esc vuelve a uno.",
        "Shift+click extends the range, Ctrl/Cmd+click adds or removes commits and Esc goes back to one."
    ),
    entry!("multi.action_squash", "Squash…", "Squash…"),
    entry!("multi.action_fixup", "Fixup…", "Fixup…"),
    entry!("multi.action_drop", "Eliminar (drop)…", "Drop…"),
    entry!(
        "multi.action_cherry_pick",
        "Cherry-pick del conjunto…",
        "Cherry-pick the set…"
    ),
    entry!(
        "multi.action_revert",
        "Revert del conjunto…",
        "Revert the set…"
    ),
    entry!(
        "multi.why_too_few",
        "Elige al menos dos commits.",
        "Pick at least two commits."
    ),
    entry!(
        "multi.why_no_branch",
        "Necesitas estar en una rama (HEAD separado).",
        "You need to be on a branch (detached HEAD)."
    ),
    entry!(
        "multi.why_not_on_branch",
        "Todos los commits deben ser de la rama actual.",
        "All commits must be on the current branch."
    ),
    entry!(
        "multi.why_not_contiguous",
        "Los commits deben ser contiguos.",
        "The commits must be contiguous."
    ),
    entry!(
        "multi.why_merge",
        "No se puede con commits de fusión en la selección ni entre ella y HEAD.",
        "Not possible with merges in the selection or between it and HEAD."
    ),
    entry!(
        "multi.why_root",
        "La selección incluye el primer commit del repositorio.",
        "The selection includes the repository's first commit."
    ),
    entry!(
        "multi.why_drops_everything",
        "Se eliminarían todos los commits: usa un reset.",
        "Every commit would be dropped: use a reset."
    ),
    entry!(
        "multi.why_already_on_branch",
        "Algún commit ya está en la rama actual.",
        "Some commits are already on the current branch."
    ),
    entry!(
        "multi.why_changed",
        "El historial cambió desde que hiciste la selección. Recarga y vuelve a elegir.",
        "History changed since you made the selection. Reload and pick again."
    ),
    entry!("multi.squash_title", "Squash de commits", "Squash commits"),
    entry!("multi.fixup_title", "Fixup de commits", "Fixup commits"),
    entry!("multi.drop_title", "Eliminar commits", "Drop commits"),
    entry!("multi.step_summary", "Resumen", "Summary"),
    entry!("multi.step_progress", "Progreso", "Progress"),
    entry!(
        "multi.squash_lead_one",
        "Se combina 1 commit en uno:",
        "1 commit is combined into one:"
    ),
    entry!(
        "multi.squash_lead_many",
        "Se combinan {n} commits en uno:",
        "{n} commits are combined into one:"
    ),
    entry!(
        "multi.fixup_lead_one",
        "Se funde 1 commit en el más antiguo (se conserva su mensaje):",
        "1 commit is folded into the oldest one (its message is kept):"
    ),
    entry!(
        "multi.fixup_lead_many",
        "Se funden {n} commits en el más antiguo (se conserva su mensaje):",
        "{n} commits are folded into the oldest one (its message is kept):"
    ),
    entry!(
        "multi.drop_lead_one",
        "Desaparece 1 commit de la rama:",
        "1 commit disappears from the branch:"
    ),
    entry!(
        "multi.drop_lead_many",
        "Desaparecen {n} commits de la rama:",
        "{n} commits disappear from the branch:"
    ),
    entry!(
        "multi.commits_aria",
        "Commits afectados",
        "Affected commits"
    ),
    entry!(
        "multi.branch",
        "Rama afectada: {branch}",
        "Affected branch: {branch}"
    ),
    entry!(
        "multi.after_one",
        "1 commit posterior se vuelve a aplicar encima",
        "1 later commit is reapplied on top"
    ),
    entry!(
        "multi.after_many",
        "{n} commits posteriores se vuelven a aplicar encima",
        "{n} later commits are reapplied on top"
    ),
    entry!(
        "multi.published_one",
        "1 commit ya está publicado: después tendrás que forzar la publicación con lease.",
        "1 commit is already published: you will need a force push with lease afterwards."
    ),
    entry!(
        "multi.published_many",
        "{n} commits ya están publicados: después tendrás que forzar la publicación con lease.",
        "{n} commits are already published: you will need a force push with lease afterwards."
    ),
    entry!(
        "multi.message",
        "Mensaje del commit resultante",
        "Resulting commit message"
    ),
    entry!(
        "multi.reflog_hint",
        "Podrás deshacerlo desde Reflog.",
        "You can undo it from Reflog."
    ),
    entry!(
        "multi.squash_run",
        "Squash de {n} commits",
        "Squash {n} commits"
    ),
    entry!(
        "multi.fixup_run",
        "Fixup de {n} commits",
        "Fixup {n} commits"
    ),
    entry!("multi.drop_run_one", "Eliminar 1 commit", "Drop 1 commit"),
    entry!(
        "multi.drop_run_many",
        "Eliminar {n} commits",
        "Drop {n} commits"
    ),
    entry!("multi.progress_aria", "Pasos del rebase", "Rebase steps"),
    entry!("multi.step_pending", "Pendiente", "Pending"),
    entry!("multi.step_running", "En curso", "Running"),
    entry!("multi.step_done", "Hecho", "Done"),
    entry!("multi.step_conflict", "Conflicto", "Conflict"),
    entry!("multi.step_failed", "Error", "Failed"),
    entry!(
        "multi.running",
        "Reescribiendo la rama…",
        "Rewriting the branch…"
    ),
    entry!(
        "multi.cancel_run",
        "Cancelar (rebase --abort)",
        "Cancel (rebase --abort)"
    ),
    entry!(
        "multi.cancelled",
        "Cancelado: la rama vuelve a como estaba.",
        "Cancelled: the branch is back as it was."
    ),
    entry!("multi.done", "Listo.", "Done."),
    entry!(
        "multi.conflict",
        "El rebase se ha parado por un conflicto. Resuélvelo y continúa desde el aviso de operación en curso, o abórtalo.",
        "The rebase stopped on a conflict. Resolve it and continue from the in-progress banner, or abort it."
    ),
    entry!("multi.resolve", "Resolver conflictos", "Resolve conflicts"),
    entry!("multi.abort", "Abortar rebase", "Abort rebase"),
    entry!("multi.aborted", "Rebase abortado", "Rebase aborted"),
    entry!(
        "multi.abort_failed",
        "No se pudo abortar el rebase",
        "Could not abort the rebase"
    ),
    // ─────────── #369: arrastrar una rama sobre otra ───────────
    entry!(
        "pair.why_same",
        "Es la misma rama.",
        "It is the same branch."
    ),
    entry!(
        "pair.why_remote_target",
        "Una rama remota no puede ser el destino: elige una local.",
        "A remote branch cannot be the target: pick a local one."
    ),
    entry!(
        "pair.why_remote_source",
        "Una rama remota no se puede mover: usa su rama local.",
        "A remote branch cannot be moved: use its local branch."
    ),
    entry!(
        "pair.why_checkout",
        "Cambia a {branch} primero.",
        "Switch to {branch} first."
    ),
    entry!(
        "pair.why_no_forge",
        "Conecta GitHub (gh) para crear PRs.",
        "Connect GitHub (gh) to create PRs."
    ),
    entry!(
        "pair.merge",
        "Fusionar {source} en {target}…",
        "Merge {source} into {target}…"
    ),
    entry!(
        "pair.rebase",
        "Hacer rebase de {source} sobre {target}…",
        "Rebase {source} onto {target}…"
    ),
    entry!(
        "pair.rebase_interactive",
        "Rebase interactivo de {source} sobre {target}…",
        "Interactive rebase of {source} onto {target}…"
    ),
    entry!(
        "pair.create_pr",
        "Crear PR de {source} a {target}…",
        "Create PR from {source} to {target}…"
    ),
    entry!(
        "pair.compare",
        "Comparar {source} con {target}",
        "Compare {source} with {target}"
    ),
    entry!(
        "pair.menu_title",
        "{source} → {target}",
        "{source} → {target}"
    ),
    entry!(
        "pair.pick_merge_title",
        "Fusionar {source} en…",
        "Merge {source} into…"
    ),
    entry!(
        "pair.pick_rebase_title",
        "Rebase de {source} sobre…",
        "Rebase {source} onto…"
    ),
    entry!("pair.pick_merge_label", "Rama destino", "Target branch"),
    entry!("pair.pick_rebase_label", "Nueva base", "New base"),
    entry!("pair.pick_choose", "Elige una rama…", "Choose a branch…"),
    entry!("pair.merge_into", "Fusionar en…", "Merge into…"),
    entry!("pair.rebase_onto", "Rebase sobre…", "Rebase onto…"),
    entry!(
        "pair.drag_start",
        "Arrastrando {source}: suéltala sobre otra rama para elegir qué hacer.",
        "Dragging {source}: drop it on another branch to choose what to do."
    ),
    entry!(
        "pair.drag_over",
        "Suelta para elegir qué hacer con {source} y {target}.",
        "Drop to choose what to do with {source} and {target}."
    ),
    entry!(
        "pair.drag_invalid",
        "{target}: {reason}",
        "{target}: {reason}"
    ),
    entry!(
        "pair.drag_hint",
        "Arrastra la rama sobre otra para fusionar, hacer rebase o comparar.",
        "Drag the branch onto another one to merge, rebase or compare."
    ),
    entry!(
        "commands.ignore_rules",
        "Reglas de ignorado…",
        "Ignore rules…"
    ),
    entry!(
        "sidebar.search_placeholder",
        "Buscar ramas, tags, stashes…",
        "Search branches, tags, stashes…"
    ),
    entry!(
        "sidebar.search_label",
        "Buscar en la barra lateral",
        "Search the sidebar"
    ),
    entry!(
        "sidebar.search_clear",
        "Limpiar la búsqueda",
        "Clear search"
    ),
    entry!("sidebar.search_results_one", "{n} resultado", "{n} result"),
    entry!(
        "sidebar.search_results_other",
        "{n} resultados",
        "{n} results"
    ),
    entry!(
        "sidebar.search_none",
        "Ningún resultado para «{query}»",
        "No results for “{query}”"
    ),
    entry!(
        "shortcuts.sidebar_search",
        "Buscar en la barra lateral",
        "Search the sidebar"
    ),
    entry!(
        "repo.branch_in_worktree",
        "Crear en un worktree nuevo",
        "Create in a new worktree"
    ),
    entry!(
        "repo.create_branch_wt",
        "Crear rama y worktree",
        "Create branch and worktree"
    ),
    entry!(
        "repo.branch_wt_path_help",
        "Carpeta sugerida según la ubicación base de los worktrees. Debe no existir o estar vacía.",
        "Suggested folder based on the worktrees base location. It must not exist or be empty."
    ),
    entry!(
        "repo.branch_wt_color",
        "Color del worktree",
        "Worktree color"
    ),
    entry!("repo.branch_wt_open", "Abrir al terminar", "Open when done"),
    entry!(
        "repo.branch_wt_summary",
        "Crea la rama {name} desde {from} y un worktree en {path}. El worktree principal sigue en su rama actual: no se cambia de rama en él.",
        "Creates branch {name} from {from} and a worktree at {path}. The main worktree keeps its current branch; nothing is checked out there."
    ),
    entry!(
        "repo.branch_wt_created",
        "Rama {name} creada en un worktree nuevo",
        "Branch {name} created in a new worktree"
    ),
    entry!(
        "repo.branch_wt_failed",
        "No se pudo crear la rama en un worktree",
        "Could not create the branch in a worktree"
    ),
    entry!(
        "assistant.explain_commit_request",
        "Explica el commit `{hash}`",
        "Explain commit `{hash}`"
    ),
    entry!("assistant.rewind", "Volver a este punto", "Rewind to here"),
    entry!(
        "assistant.rewind_hint",
        "Quita los mensajes posteriores a esta respuesta",
        "Removes the messages after this answer"
    ),
    entry!(
        "assistant.regenerate",
        "Rehacer la respuesta",
        "Regenerate answer"
    ),
    entry!(
        "assistant.tokens_estimate",
        "≈ {in} entrada · {out} salida",
        "≈ {in} in · {out} out"
    ),
    entry!(
        "assistant.tokens_estimate_hint",
        "Tokens estimados: el proveedor no informa del uso real ni del coste",
        "Estimated tokens: the provider does not report real usage or cost"
    ),
    entry!(
        "assistant.may_be_wrong",
        "La IA puede equivocarse: revisa lo importante.",
        "AI can make mistakes: double-check what matters."
    ),
    entry!("assistant.findings_title", "Hallazgos", "Findings"),
    entry!("assistant.findings_bugs", "Bugs", "Bugs"),
    entry!(
        "assistant.findings_risks",
        "Posibles fallos",
        "Possible failures"
    ),
    entry!(
        "assistant.findings_strengths",
        "Puntos fuertes",
        "Strengths"
    ),
    entry!(
        "assistant.findings_suggestions",
        "Sugerencias",
        "Suggestions"
    ),
    entry!("assistant.findings_count", "{n} hallazgos", "{n} findings"),
    entry!(
        "assistant.findings_expand",
        "Expandir hallazgos",
        "Expand findings"
    ),
    entry!(
        "assistant.findings_restore",
        "Volver al tamaño anterior",
        "Restore size"
    ),
    entry!(
        "assistant.findings_close",
        "Cerrar hallazgos",
        "Close findings"
    ),
    entry!(
        "assistant.findings_show",
        "Hallazgos ({n})",
        "Findings ({n})"
    ),
    entry!(
        "assistant.findings_resize",
        "Redimensionar la columna de hallazgos",
        "Resize the findings column"
    ),
    // #392: compositor, conversaciones por fecha y ventana aparte
    entry!("assistant.capability_vision", "Visión", "Vision"),
    entry!("assistant.memory_label", "Memoria", "Memory"),
    entry!("assistant.age_today", "hoy", "today"),
    entry!("assistant.age_days", "hace {n} d", "{n} d ago"),
    entry!(
        "assistant.context_age_label",
        "{label} · {age}",
        "{label} · {age}"
    ),
    entry!(
        "assistant.context_age_hint",
        "Antigüedad del contexto indexado que se envía con tus preguntas",
        "Age of the indexed context sent with your questions"
    ),
    entry!(
        "assistant.mentions_hint",
        "@ menciona archivos, commits o ramas · / comandos rápidos",
        "@ mentions files, commits or branches · / quick commands"
    ),
    entry!(
        "assistant.cost_estimate_hint",
        "Coste estimado con precios de referencia; el proveedor no informa del uso real",
        "Estimated cost at reference prices; the provider does not report real usage"
    ),
    entry!("assistant.fullscreen", "Pantalla completa", "Fullscreen"),
    entry!(
        "assistant.exit_fullscreen",
        "Salir de pantalla completa",
        "Exit fullscreen"
    ),
    entry!(
        "assistant.fullscreen_failed",
        "No se pudo cambiar la pantalla completa",
        "Could not toggle fullscreen"
    ),
    entry!("assistant.conversations", "Conversaciones", "Conversations"),
    entry!("assistant.group_today", "Hoy", "Today"),
    entry!("assistant.group_last7", "Últimos 7 días", "Last 7 days"),
    entry!("assistant.group_older", "Anteriores", "Older"),
    entry!("assistant.archived", "Archivadas", "Archived"),
    entry!(
        "assistant.archived_with_count",
        "Archivadas ({n})",
        "Archived ({n})"
    ),
    entry!(
        "assistant.no_archived",
        "No hay conversaciones archivadas",
        "No archived conversations"
    ),
    entry!(
        "assistant.conversation_menu",
        "Opciones de {title}",
        "Options for {title}"
    ),
    entry!("assistant.rename", "Renombrar", "Rename"),
    entry!(
        "assistant.rename_conversation",
        "Renombrar conversación",
        "Rename conversation"
    ),
    entry!("assistant.archive", "Archivar", "Archive"),
    entry!("assistant.unarchive", "Desarchivar", "Unarchive"),
    entry!(
        "assistant.conversation_rename_failed",
        "No se pudo renombrar la conversación",
        "Could not rename the conversation"
    ),
    entry!(
        "assistant.conversation_archive_failed",
        "No se pudo archivar la conversación",
        "Could not archive the conversation"
    ),
];

fn index() -> &'static HashMap<&'static str, &'static Entry> {
    static INDEX: OnceLock<HashMap<&'static str, &'static Entry>> = OnceLock::new();
    INDEX.get_or_init(|| DICT.iter().map(|entry| (entry.key, entry)).collect())
}

/// Entrada del diccionario, si existe.
pub fn entry(key: &str) -> Option<&'static Entry> {
    index().get(key).copied()
}

/// Traduce una clave al idioma indicado. Fallback: español → la propia clave.
pub fn translate(language: Language, key: &str) -> &str {
    let Some(entry) = entry(key) else {
        return key;
    };
    match language {
        Language::En if !entry.en.is_empty() => entry.en,
        _ if !entry.es.is_empty() => entry.es,
        _ => entry.key,
    }
}

/// Sustituye marcadores `{nombre}` por sus valores.
pub fn interpolate(template: &str, args: &[(&str, String)]) -> String {
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// Traduce e interpola en un idioma concreto (puro; se prueba en nativo).
pub fn tf_lang(language: Language, key: &str, args: &[(&str, String)]) -> String {
    interpolate(translate(language, key), args)
}

/// Plural simple: elige la clave `one`/`many` y sustituye `{n}`.
pub fn tp_lang(language: Language, one: &str, many: &str, n: usize) -> String {
    tpf_lang(language, one, many, n, &[])
}

/// Plural con más marcadores: elige `one`/`many` según `n` e interpola `{n}` y `args`.
pub fn tpf_lang(
    language: Language,
    one: &str,
    many: &str,
    n: usize,
    args: &[(&str, String)],
) -> String {
    let key = if n == 1 { one } else { many };
    let mut all = vec![("n", n.to_string())];
    all.extend(args.iter().cloned());
    tf_lang(language, key, &all)
}

#[cfg(target_arch = "wasm32")]
mod reactive {
    use super::*;
    use leptos::prelude::*;

    thread_local! {
        static LANGUAGE: RwSignal<Language> = RwSignal::new(Language::Es);
    }

    /// Señal global del idioma; se inicializa con el español y `App` la carga de Ajustes.
    pub fn language() -> RwSignal<Language> {
        LANGUAGE.with(|signal| *signal)
    }

    /// Crea la señal en el owner raíz de `App` para que no se libere con tareas efímeras.
    pub fn init_language() {
        let _ = language();
    }

    /// Cambia el idioma al instante (la UI se suscribe a esta señal) y actualiza `<html lang>`.
    pub fn set_language(language: Language) {
        self::language().set(language);
        if let Some(root) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
        {
            let _ = root.set_attribute("lang", locale(language));
        }
    }

    /// Texto del idioma activo; reactivo si se lee dentro de un efecto/vista.
    pub fn t(key: &str) -> String {
        translate(language().get(), key).to_string()
    }

    /// Texto estático del idioma activo (para props `&'static str`). Se suscribe al idioma:
    /// cambiarlo repinta los textos sin remontar la pantalla.
    pub fn ts(key: &'static str) -> &'static str {
        // Los valores del diccionario y la propia clave son `&'static str`.
        match entry(key) {
            Some(entry) => match language().get() {
                Language::En => entry.en,
                Language::Es => entry.es,
            },
            None => key,
        }
    }

    /// Traduce e interpola con el idioma activo.
    pub fn tf(key: &str, args: &[(&str, String)]) -> String {
        tf_lang(language().get(), key, args)
    }

    /// Plural simple con el idioma activo.
    pub fn tp(one: &str, many: &str, n: usize) -> String {
        tp_lang(language().get(), one, many, n)
    }

    /// Plural con marcadores adicionales y el idioma activo.
    pub fn tpf(one: &str, many: &str, n: usize, args: &[(&str, String)]) -> String {
        tpf_lang(language().get(), one, many, n, args)
    }
}

#[cfg(target_arch = "wasm32")]
pub use reactive::{init_language, language, set_language, t, tf, tp, tpf, ts};

/// En nativo (tests de lógica pura) el idioma activo es el español salvo que un test lo
/// cambie con `set_language` (estado por hilo, así los tests paralelos no se pisan).
#[cfg(not(target_arch = "wasm32"))]
mod plain {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        static LANGUAGE: Cell<Language> = const { Cell::new(Language::Es) };
    }

    /// Idioma activo del hilo (español por defecto).
    pub fn language() -> Language {
        LANGUAGE.with(Cell::get)
    }

    /// Cambia el idioma activo del hilo (los tests lo usan para simular el cambio).
    pub fn set_language(language: Language) {
        LANGUAGE.with(|cell| cell.set(language));
    }

    pub fn t(key: &str) -> String {
        translate(language(), key).to_string()
    }

    pub fn ts(key: &'static str) -> &'static str {
        translate_static(language(), key)
    }

    pub fn tf(key: &str, args: &[(&str, String)]) -> String {
        tf_lang(language(), key, args)
    }

    pub fn tp(one: &str, many: &str, n: usize) -> String {
        tp_lang(language(), one, many, n)
    }

    pub fn tpf(one: &str, many: &str, n: usize, args: &[(&str, String)]) -> String {
        tpf_lang(language(), one, many, n, args)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use plain::{language, set_language, t, tf, tp, tpf, ts};

/// Como [`translate`], pero con vida `'static` (los textos y la clave lo son).
pub fn translate_static(language: Language, key: &'static str) -> &'static str {
    match entry(key) {
        Some(entry) => match language {
            Language::En if !entry.en.is_empty() => entry.en,
            _ if !entry.es.is_empty() => entry.es,
            _ => entry.key,
        },
        None => key,
    }
}

/// Código BCP-47 del idioma (para `<html lang>` y `toLocaleString`).
pub fn locale(language: Language) -> &'static str {
    match language {
        Language::Es => "es",
        Language::En => "en",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;

    fn es(key: &str) -> &'static str {
        entry(key)
            .unwrap_or_else(|| panic!("clave ausente: {key}"))
            .es
    }

    fn en(key: &str) -> &'static str {
        entry(key)
            .unwrap_or_else(|| panic!("clave ausente: {key}"))
            .en
    }

    #[test]
    fn keys_are_unique_and_dictionaries_are_complete() {
        let mut keys = HashSet::new();
        for entry in DICT {
            assert!(!entry.key.is_empty(), "clave vacía");
            assert!(keys.insert(entry.key), "clave duplicada: {}", entry.key);
            assert!(!entry.es.trim().is_empty(), "falta español: {}", entry.key);
            assert!(!entry.en.trim().is_empty(), "falta inglés: {}", entry.key);
        }
    }

    #[test]
    fn spanish_is_the_default_language() {
        assert_eq!(locale(Language::Es), "es");
        assert_eq!(translate(Language::Es, "app.home"), "Inicio");
        assert_eq!(translate(Language::En, "app.home"), "Home");
        assert_eq!(translate(Language::Es, "projects.title"), "Repositorios");
        assert_eq!(translate(Language::Es, "app.settings"), "Ajustes");
    }

    #[test]
    fn interpolation_and_plural_work() {
        assert_eq!(
            tf_lang(Language::Es, "graph.filters_active", &[("n", "2".into())]),
            "Filtros, 2 activos"
        );
        assert_eq!(
            tf_lang(Language::En, "graph.filters_active", &[("n", "2".into())]),
            "Filters, 2 active"
        );
        assert_eq!(
            tp_lang(Language::Es, "projects.count_one", "projects.count_many", 1),
            "1 repositorio"
        );
        assert_eq!(
            tp_lang(Language::Es, "projects.count_one", "projects.count_many", 4),
            "4 repositorios"
        );
        assert_eq!(
            tp_lang(Language::En, "projects.count_one", "projects.count_many", 1),
            "1 repository"
        );
        assert_eq!(
            tp_lang(Language::En, "projects.count_one", "projects.count_many", 4),
            "4 repositories"
        );
    }

    /// #271: los recuentos se resuelven con `tp`/`tpf`, nunca con «(s)» o «(es)».
    #[test]
    fn issue_271_spanish_dictionary_has_no_parenthesized_plurals() {
        for entry in DICT {
            for marker in ["(s)", "(es)"] {
                assert!(
                    !entry.es.contains(marker),
                    "plural con «{marker}» en {}: {}",
                    entry.key,
                    entry.es
                );
            }
        }
    }

    /// #271: cada forma plural `_many` tiene su singular `_one`.
    #[test]
    fn issue_271_plural_keys_come_in_pairs() {
        let keys: HashSet<&str> = DICT.iter().map(|entry| entry.key).collect();
        for key in &keys {
            if let Some(base) = key.strip_suffix("_many") {
                assert!(
                    keys.contains(format!("{base}_one").as_str()),
                    "falta {base}_one"
                );
            }
        }
    }

    #[test]
    fn issue_271_counts_agree_with_one_and_many() {
        let stale = |n| {
            tp_lang(
                Language::Es,
                "health.reco_stale_one",
                "health.reco_stale_many",
                n,
            )
        };
        assert!(stale(1).starts_with("Hay 1 rama remota obsoleta."));
        assert!(stale(3).starts_with("Hay 3 ramas remotas obsoletas."));
        assert_eq!(
            tp_lang(
                Language::Es,
                "palette.results_one",
                "palette.results_many",
                1
            ),
            "1 resultado"
        );
        assert_eq!(
            tp_lang(
                Language::Es,
                "github.open_count_one",
                "github.open_count_many",
                1
            ),
            "1 abierta"
        );
        assert_eq!(
            tp_lang(
                Language::En,
                "projects.card_changes_badge_one",
                "projects.card_changes_badge_many",
                0
            ),
            "0 changes"
        );
        assert_eq!(
            tpf_lang(
                Language::Es,
                "repo.operation_conflicts_one",
                "repo.operation_conflicts_many",
                2,
                &[("name", "Rebase".into())]
            ),
            "Rebase en curso · 2 archivos en conflicto"
        );
    }

    /// #271: glosario de género (docs/sdd/05): «la PR» y «la issue».
    #[test]
    fn issue_271_pr_and_issue_are_feminine() {
        let masculine = [
            "el PR",
            "del PR",
            "al PR",
            "este PR",
            "un PR",
            "los PR",
            "el issue",
            "del issue",
            "este issue",
            "un issue",
            "los issues",
            "Issues abiertos",
            "PRs abiertos",
        ];
        for entry in DICT {
            for form in masculine {
                assert!(
                    !entry.es.contains(form),
                    "género incoherente «{form}» en {}: {}",
                    entry.key,
                    entry.es
                );
            }
        }
    }

    /// #283: formas vetadas por el glosario de verbos git (docs/sdd/05) y su término en español.
    const ISSUE_283_VETOED: &[(&str, &str)] = &[
        ("commite", "«hacer commit»"),
        ("wizard", "«asistente paso a paso»"),
        ("staged", "«preparados» / «sin preparar»"),
        ("fetch", "«Traer»"),
        ("pull", "«Actualizar»"),
        ("push", "«Publicar»"),
        ("checkout", "«Cambiar a»"),
        ("fast-forward", "«avance rápido»"),
        ("merge", "«Fusionar» / «fusión»"),
        ("branch", "«rama»"),
        ("--hard", "«modo Hard»"),
        ("badge", "«insignia»"),
    ];

    /// #283: únicas claves `es` que muestran el comando git literal (comando equivalente de
    /// una acción sin asistente). El resto de vistas previas se generan fuera del diccionario.
    const ISSUE_283_COMMAND_PREVIEWS: &[&str] = &["lfs.pull_hint", "lfs.fetch_hint"];

    /// Quita lo que no es texto de interfaz: marcadores `{…}` y el nombre «pull request».
    fn issue_283_visible_text(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut depth = 0usize;
        for c in text.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                _ if depth == 0 => out.extend(c.to_lowercase()),
                _ => {}
            }
        }
        out.replace("pull requests", "").replace("pull request", "")
    }

    #[test]
    fn issue_283_spanish_dictionary_follows_the_git_verb_glossary() {
        for entry in DICT {
            if ISSUE_283_COMMAND_PREVIEWS.contains(&entry.key) {
                continue;
            }
            let visible = issue_283_visible_text(entry.es);
            for (form, instead) in ISSUE_283_VETOED {
                assert!(
                    !visible.contains(form),
                    "glosario (#283): «{form}» en {}: «{}». Usa {instead}",
                    entry.key,
                    entry.es
                );
            }
        }
    }

    #[test]
    fn issue_283_command_previews_show_the_literal_git_command() {
        for key in ISSUE_283_COMMAND_PREVIEWS {
            assert!(
                es(key).contains("git "),
                "{key} está en la lista blanca pero no muestra un comando git"
            );
        }
    }

    #[test]
    fn issue_283_glossary_terms_are_applied() {
        assert_eq!(es("common.branch"), "Rama");
        assert_eq!(es("repo.fetch"), "Traer");
        assert_eq!(es("repo.pull"), "Actualizar");
        assert_eq!(es("repo.push"), "Publicar");
        assert_eq!(es("changes.staged"), "Preparados");
        assert_eq!(es("projects.fetch_all"), "Traer todos");
        assert_eq!(es("assistant.run_wizard_button"), "Ejecutar paso a paso");
        assert_eq!(
            es("wizard.reset_hard_do"),
            "Descartar cambios y hacer reset"
        );
        assert!(es("home.task_commit").starts_with("Hacer commit"));
    }

    /// A12: la pestaña de Inicio se llama como la navegación y los pendientes de Inicio usan
    /// el mismo formato que las tarjetas de Repositorios, con singular y plural.
    #[test]
    fn a12_home_tab_and_pending_badges_are_consistent() {
        assert_eq!(es("app.home"), es("home.nav_dashboard"));
        assert_eq!(en("app.home"), en("home.nav_dashboard"));
        let es_n = |one: &str, many: &str, n| tp_lang(Language::Es, one, many, n);
        let en_n = |one: &str, many: &str, n| tp_lang(Language::En, one, many, n);
        let dirty = ("home.pending_dirty_one", "home.pending_dirty_many");
        let ahead = ("home.pending_ahead_one", "home.pending_ahead_many");
        let behind = ("home.pending_behind_one", "home.pending_behind_many");
        assert_eq!(es_n(dirty.0, dirty.1, 1), "1 cambio sin commit");
        assert_eq!(es_n(dirty.0, dirty.1, 2), "2 cambios sin commit");
        assert_eq!(es_n(ahead.0, ahead.1, 1), "↑1 commit por publicar");
        assert_eq!(es_n(ahead.0, ahead.1, 3), "↑3 commits por publicar");
        assert_eq!(es_n(behind.0, behind.1, 1), "↓1 commit por integrar");
        assert_eq!(es_n(behind.0, behind.1, 4), "↓4 commits por integrar");
        assert_eq!(en_n(dirty.0, dirty.1, 1), "1 uncommitted change");
        assert_eq!(en_n(ahead.0, ahead.1, 2), "↑2 commits to push");
        assert_eq!(en_n(behind.0, behind.1, 1), "↓1 commit to pull");
    }

    /// A1: «Actualizar» es solo pull; volver a leer una vista es «Recargar».
    #[test]
    fn issue_283_reload_is_not_pull() {
        assert_eq!(es("common.refresh"), "Recargar");
        for entry in DICT {
            if !entry.key.contains("refresh") {
                continue;
            }
            assert!(
                !entry.es.to_lowercase().contains("actualiz"),
                "glosario (#283): {} recarga la vista pero dice «{}». «Actualizar» es pull: usa «Recargar»",
                entry.key,
                entry.es
            );
        }
    }

    #[test]
    fn issue_283_counts_agree_with_one_and_many() {
        let one = |a: &str, b: &str| tp_lang(Language::Es, a, b, 1);
        assert_eq!(one("graph.commits_one", "graph.commits_many"), "1 commit");
        assert_eq!(one("audit.count_one", "audit.count_many"), "1 comando");
        assert_eq!(
            one("worktrees.dirty_count_one", "worktrees.dirty_count_many"),
            "1 cambio sin commit"
        );
        assert_eq!(
            one("wizard.ai_models_one", "wizard.ai_models_many"),
            "1 modelo disponible"
        );
        assert_eq!(one("ssh.changes_one", "ssh.changes_many"), "1 cambio");
        assert_eq!(
            one("rules.untracked_one", "rules.untracked_many"),
            "1 archivo ya no tiene seguimiento"
        );
        assert_eq!(
            one("rules.untrack_summary_one", "rules.untrack_summary_many"),
            "Se quitará 1 archivo del índice:"
        );
        assert!(
            one("rules.tracked_found_one", "rules.tracked_found_many")
                .starts_with("1 archivo sigue")
        );
        assert_eq!(
            tpf_lang(
                Language::Es,
                "rules.matches_one",
                "rules.matches_many",
                1,
                &[("count", "1".into())]
            ),
            "1 archivo"
        );
        assert_eq!(
            tpf_lang(
                Language::Es,
                "rules.matches_one",
                "rules.matches_many",
                200,
                &[("count", "200+".into())]
            ),
            "200+ archivos"
        );
        assert_eq!(
            tpf_lang(
                Language::Es,
                "bisect.estimate_one",
                "bisect.estimate_many",
                1,
                &[("steps", "1".into())]
            ),
            "1 commit por revisar · pasos: ≈ 1"
        );
        assert_eq!(
            tpf_lang(
                Language::Es,
                "bisect.remaining_one",
                "bisect.remaining_many",
                1,
                &[("steps", "1".into())]
            ),
            "1 pendiente · pasos: ≈ 1"
        );
        assert_eq!(
            one("bisect.abort_decisions_one", "bisect.abort_decisions_many"),
            "Se descartará la decisión registrada."
        );
        assert_eq!(
            tpf_lang(
                Language::Es,
                "improve.summary_one",
                "improve.summary_many",
                1,
                &[("files", "1".into())]
            ),
            "1 mejora · archivos analizados: 1"
        );
    }

    #[test]
    fn missing_keys_fall_back_to_spanish_then_to_the_key() {
        // La clave existe: se usa el texto inglés.
        assert_eq!(translate(Language::En, "common.cancel"), "Cancel");
        // Clave inexistente: se devuelve la propia clave, nunca un pánico.
        assert_eq!(translate(Language::Es, "no.existe"), "no.existe");
        assert_eq!(translate(Language::En, "no.existe"), "no.existe");
    }

    #[test]
    fn branch_selection_count_agrees_with_quantity() {
        let count = |n| {
            tp_lang(
                Language::Es,
                "repo.branch_selected_one",
                "repo.branch_selected_count",
                n,
            )
        };
        assert_eq!(count(1), "1 seleccionada");
        assert_eq!(count(2), "2 seleccionadas");
    }

    #[test]
    fn every_used_key_exists_and_there_are_no_orphans() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut used = HashSet::new();
        visit(&root, &mut used);
        let defined: HashSet<&'static str> = DICT.iter().map(|entry| entry.key).collect();
        for key in &used {
            assert!(
                defined.contains(key.as_str()),
                "clave usada sin diccionario: {key}"
            );
        }
        for key in &defined {
            assert!(
                used.contains(*key),
                "clave huérfana en el diccionario: {key}"
            );
        }
    }

    fn visit(path: &Path, used: &mut HashSet<String>) {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, used);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && path.file_name().is_some_and(|name| name != "i18n.rs")
            {
                let source = fs::read_to_string(&path).unwrap();
                collect_keys(&source, used);
            }
        }
    }

    /// Extrae las claves literales de `t`, `ts`, `tf` y las dos de `tp`/`tpf`.
    ///
    /// Acepta llamadas multilínea (`tp(\n  "una",\n  "muchas",\n  n,\n)`) y evita
    /// falsos positivos como `format!("…")`, que también termina en `t(`.
    fn collect_keys(source: &str, used: &mut HashSet<String>) {
        // Claves declaradas como datos (p. ej. `label_key` en el registro de atajos).
        // #334: `ToastKeys { success_key: "…", failure_key: "…" }` de Salud.
        for marker in [
            "label_key: \"",
            "group_key: \"",
            "success_key: \"",
            "failure_key: \"",
            // F-04.1: acción por archivo de las listas de Cambios.
            "row_action=\"",
        ] {
            let mut offset = 0;
            while let Some(found) = source[offset..].find(marker) {
                let start = offset + found + marker.len();
                let Some(end) = source[start..].find('"') else {
                    break;
                };
                used.insert(source[start..start + end].to_string());
                offset = start + end + 1;
            }
        }
        for (name, second) in [
            ("t", false),
            ("ts", false),
            ("tf", false),
            ("tp", true),
            ("tpf", true),
        ] {
            let mut offset = 0;
            while let Some(found) = source[offset..].find(name) {
                let absolute = offset + found;
                let boundary = source[..absolute]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
                let after = absolute + name.len();
                if !boundary {
                    offset = after;
                    continue;
                }
                let Some(paren) = source[after..].find('(').map(|i| after + i) else {
                    break;
                };
                // Entre el nombre y el paréntesis solo puede haber espacios.
                if !source[after..paren].trim().is_empty() {
                    offset = after;
                    continue;
                }
                let inner = &source[paren + 1..];
                let trimmed = inner.trim_start();
                if !trimmed.starts_with('"') {
                    offset = after;
                    continue;
                }
                let key_start = paren + 1 + (inner.len() - trimmed.len());
                let Some(key_end) = source[key_start + 1..].find('"').map(|i| key_start + 1 + i)
                else {
                    break;
                };
                used.insert(source[key_start + 1..key_end].to_string());
                offset = key_end + 1;
                if second {
                    let rest = &source[offset..];
                    let Some(comma) = rest.find(',') else {
                        break;
                    };
                    let after_comma = offset + comma + 1;
                    let Some(text_start) = source[after_comma..].find('"').map(|i| after_comma + i)
                    else {
                        break;
                    };
                    let Some(text_end) = source[text_start + 1..]
                        .find('"')
                        .map(|i| text_start + 1 + i)
                    else {
                        break;
                    };
                    used.insert(source[text_start + 1..text_end].to_string());
                    offset = text_end + 1;
                }
            }
        }
    }

    /// Cada marcador que pasa una llamada literal `tf("clave", &[("x", …)])` aparece como
    /// `{x}` en los dos idiomas de la clave (si no, el texto sale sin sustituir).
    #[test]
    fn tf_placeholders_match_the_dictionary() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut calls = Vec::new();
        visit_tf_calls(&root, &mut calls);
        assert!(!calls.is_empty(), "no se encontró ninguna llamada a tf");
        for (file, key, names) in calls {
            let Some(entry) = entry(&key) else {
                continue;
            };
            for name in names {
                let marker = format!("{{{name}}}");
                assert!(
                    entry.es.contains(&marker) && entry.en.contains(&marker),
                    "{file}: tf(\"{key}\") pasa «{name}», pero el texto no tiene {marker}"
                );
            }
        }
    }

    fn visit_tf_calls(path: &Path, calls: &mut Vec<(String, String, Vec<String>)>) {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit_tf_calls(&path, calls);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && path.file_name().is_some_and(|name| name != "i18n.rs")
            {
                let source = fs::read_to_string(&path).unwrap();
                for (key, names) in tf_calls(&source) {
                    calls.push((path.display().to_string(), key, names));
                }
            }
        }
    }

    /// Salta un literal de cadena que empieza en `start` (`"`); devuelve el índice tras él.
    fn skip_string(bytes: &[u8], start: usize) -> usize {
        let mut i = start + 1;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b'"' => return i + 1,
                _ => i += 1,
            }
        }
        i
    }

    fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    }

    /// Llamadas `tf("clave", &[("a", …), ("b", …)])` con clave y marcadores literales.
    fn tf_calls(source: &str) -> Vec<(String, Vec<String>)> {
        let bytes = source.as_bytes();
        let mut found = Vec::new();
        let mut offset = 0;
        while let Some(pos) = source[offset..].find("tf(") {
            let at = offset + pos;
            offset = at + 3;
            let boundary = source[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            if !boundary {
                continue;
            }
            let mut i = skip_ws(bytes, at + 3);
            if bytes.get(i) != Some(&b'"') {
                continue;
            }
            let key_end = skip_string(bytes, i);
            let key = source[i + 1..key_end - 1].to_string();
            i = skip_ws(bytes, key_end);
            if bytes.get(i) != Some(&b',') {
                continue;
            }
            i = skip_ws(bytes, i + 1);
            if !source[i..].starts_with("&[") {
                continue;
            }
            i += 2;
            let mut names = Vec::new();
            loop {
                i = skip_ws(bytes, i);
                if bytes.get(i) != Some(&b'(') {
                    break;
                }
                i = skip_ws(bytes, i + 1);
                if bytes.get(i) != Some(&b'"') {
                    break;
                }
                let name_end = skip_string(bytes, i);
                names.push(source[i + 1..name_end - 1].to_string());
                // Hasta el `)` que cierra la tupla, saltando cadenas y anidamientos.
                let mut depth = 1;
                i = name_end;
                while i < bytes.len() && depth > 0 {
                    match bytes[i] {
                        b'"' => {
                            i = skip_string(bytes, i);
                            continue;
                        }
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b']' | b'}' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                }
                i = skip_ws(bytes, i);
                if bytes.get(i) == Some(&b',') {
                    i += 1;
                }
            }
            found.push((key, names));
        }
        found
    }

    #[test]
    fn tf_call_parser_reads_literal_placeholders() {
        let src = r#"let a = tf("x.y", &[("column", t("z")), ("n", format!("{}", 1))]);
            let b = tf(
                "x.z",
                &[("name", name.clone())],
            );
            let c = tf(key, &[("n", n)]);"#;
        assert_eq!(
            tf_calls(src),
            vec![
                (
                    "x.y".to_string(),
                    vec!["column".to_string(), "n".to_string()]
                ),
                ("x.z".to_string(), vec!["name".to_string()]),
            ]
        );
    }

    #[test]
    fn no_raw_common_ui_literals_outside_the_dictionary() {
        // Guardia barata contra regresiones: estos textos deben pasar por `t`/`ts`.
        let forbidden = [
            "\"Cancelar\"",
            "\"Guardar\"",
            "\"Cerrar\"",
            "\"Abrir\"",
            "\"Eliminar\"",
            "\"Quitar\"",
        ];
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        visit_raw(&root, &forbidden);
    }

    fn visit_raw(path: &Path, forbidden: &[&str]) {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit_raw(&path, forbidden);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && path.file_name().is_some_and(|name| name != "i18n.rs")
            {
                let source = fs::read_to_string(&path).unwrap();
                for literal in forbidden {
                    assert!(
                        !source.contains(literal),
                        "literal visible sin i18n en {}: {literal}",
                        path.display()
                    );
                }
            }
        }
    }

    /// #334: `ts`/`t` leen el idioma activo en cada llamada (en WASM, además, se suscriben
    /// a la señal si hay un observador), así que cambiar de idioma cambia el texto pintado.
    #[test]
    fn issue_334_ts_follows_the_active_language() {
        set_language(Language::En);
        assert_eq!(ts("changed_files.unstaged_section"), "Unstaged");
        assert_eq!(t("graph.filter_path"), en("graph.filter_path"));
        assert_eq!(
            tf("health.score_aria", &[("n", "9".into())]),
            tf_lang(Language::En, "health.score_aria", &[("n", "9".into())])
        );
        set_language(Language::Es);
        assert_eq!(ts("changed_files.unstaged_section"), "Sin preparar");
        assert_eq!(t("graph.filter_path"), es("graph.filter_path"));
    }

    /// #334: un `prop=ts("…")` se evalúa una vez al montar y no cambia con el idioma.
    /// Los textos de props van como closure (`move || t("…")`) o `TextProp`.
    #[test]
    fn issue_334_no_static_ts_in_view_props() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        visit_static_ts(&root, &mut offenders);
        assert!(
            offenders.is_empty(),
            "props con ts() no reactivo: {offenders:?}"
        );
    }

    fn visit_static_ts(path: &Path, offenders: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit_static_ts(&path, offenders);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && path.file_name().is_some_and(|name| name != "i18n.rs")
            {
                let source = fs::read_to_string(&path).unwrap();
                for (n, line) in source.lines().enumerate() {
                    let compact: String = line.split_whitespace().collect();
                    if compact.contains("=ts(") && !compact.contains("==ts(") {
                        offenders.push(format!("{}:{}", path.display(), n + 1));
                    }
                }
            }
        }
    }

    /// #334: los avisos de Salud se declaran como `ToastKeys` y sus claves existen.
    #[test]
    fn issue_334_health_toasts_are_translated() {
        for key in [
            "health.integrity_done",
            "health.integrity_failed",
            "health.remotes_updated",
            "health.maintenance_run_done",
        ] {
            assert_ne!(translate(Language::Es, key), key, "sin traducir: {key}");
            assert_ne!(translate(Language::En, key), key, "sin traducir: {key}");
        }
    }

    /// F-02.3 (#428): el recuento de archivos del detalle de commit ya no está fijo en español.
    #[test]
    fn issue_428_commit_file_counts_are_translated() {
        assert_eq!(
            tp_lang(
                Language::Es,
                "graph.files_count_one",
                "graph.files_count_many",
                1
            ),
            "1 archivo"
        );
        assert_eq!(
            tp_lang(
                Language::Es,
                "graph.files_count_one",
                "graph.files_count_many",
                2
            ),
            "2 archivos"
        );
        assert_eq!(
            tp_lang(
                Language::En,
                "graph.files_count_one",
                "graph.files_count_many",
                1
            ),
            "1 file"
        );
        assert_eq!(
            tp_lang(
                Language::En,
                "graph.files_count_one",
                "graph.files_count_many",
                2
            ),
            "2 files"
        );
    }

    #[test]
    fn e2e_sensitive_spanish_texts_are_unchanged() {
        // Los E2E/smoke dependen de estos textos y aria-labels en español.
        assert_eq!(es("projects.title"), "Repositorios");
        assert_eq!(
            es("projects.search_label"),
            "Buscar repositorio por nombre o ruta"
        );
        assert_eq!(es("app.settings"), "Ajustes");
        assert_eq!(es("palette.search"), "Buscar comandos");
        assert_eq!(es("graph.wip"), "Cambios sin commit");
        assert_eq!(es("repo.changes"), "Cambios");
        assert_eq!(en("projects.title"), "Repositories");
        // #283: glosario de verbos git.
        assert_eq!(es("repo.fetch"), "Traer");
        assert_eq!(es("repo.push"), "Publicar");
        assert_eq!(es("projects.fetch_all"), "Traer todos");
        assert_eq!(es("projects.card_fetch"), "Traer");
        assert_eq!(es("settings.auto_fetch"), "Traer automáticamente");
        assert_eq!(
            es("repo.autofetch_every"),
            "Trae cambios automáticamente cada {n} min"
        );
        assert_eq!(
            es("repo.autofetch_off"),
            "Traer automáticamente está desactivado"
        );
        assert_eq!(
            es("repo.autofetch_failed"),
            "No se pudieron traer los cambios automáticamente: {error}"
        );
        assert_eq!(es("notify.remote_failed"), "{op} ha fallado");
        assert_eq!(es("assistant.run_wizard_button"), "Ejecutar paso a paso");
        assert_eq!(es("wizard.merge_title"), "Fusionar ramas");
        assert_eq!(es("wizard.remote_fetch_url"), "URL para traer");
        assert_eq!(es("wizard.remote_push_url"), "URL para publicar (opcional)");
        assert_eq!(es("compare.state_fast_forward"), "Avance rápido posible");
        assert_eq!(es("sparse.enable"), "Activar árbol parcial");
        assert_eq!(es("sparse.disable"), "Desactivar árbol parcial");
        assert_eq!(
            es("clone.sparse_toggle"),
            "Árbol parcial: solo algunas carpetas"
        );
        assert_eq!(
            es("wizard.reset_hard_do"),
            "Descartar cambios y hacer reset"
        );
    }
}
