//! i18n de la interfaz (F-14).
//!
//! Convención de claves: `pantalla.elemento` en inglés y en minúsculas
//! (`projects.search`, `changes.commit_button`, `settings.language`). La misma clave
//! nunca se repite entre diccionarios. Los textos de datos (ramas, commits, rutas),
//! los nombres de comandos y los formatos técnicos no se traducen.
//!
//! - `t("clave")` devuelve el texto del idioma activo y es reactivo cuando se lee dentro
//!   de un contexto de Leptos (`move || t("…")`).
//! - `ts("clave")` devuelve `&'static str` para props que no aceptan señales.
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
    entry!("common.close", "Cerrar", "Close"),
    entry!("common.save", "Guardar", "Save"),
    entry!("common.saving", "Guardando…", "Saving…"),
    entry!("common.remove", "Quitar", "Remove"),
    entry!("common.back", "← Atrás", "← Back"),
    entry!("common.next", "Siguiente →", "Next →"),
    entry!("common.confirm", "Confirmar", "Confirm"),
    entry!("common.review", "Revisar", "Review"),
    entry!("common.refresh", "Actualizar", "Refresh"),
    entry!("common.generate", "Generar", "Generate"),
    entry!("common.stop", "Detener", "Stop"),
    entry!("common.edit", "Editar", "Edit"),
    entry!("common.error", "Algo ha fallado", "Something went wrong"),
    entry!("common.add", "Añadir", "Add"),
    entry!("common.description", "Descripción", "Description"),
    entry!("common.branch", "Rama", "Branch"),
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
    entry!("app.projects", "Proyectos", "Projects"),
    entry!("app.close_tab", "Cerrar pestaña", "Close tab"),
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
    entry!("app.settings", "Ajustes", "Settings"),
    entry!("app.profile", "Perfil e identidad", "Profile and identity"),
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
    // ─────────── Proyectos ───────────
    entry!("projects.title", "Proyectos", "Projects"),
    entry!("projects.view_aria", "Vista de proyectos", "Projects view"),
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
    entry!("projects.fetch_all", "Fetch de todos", "Fetch all"),
    entry!(
        "projects.fetch_all_title",
        "Ejecutar git fetch en todos los proyectos (máximo 4 a la vez)",
        "Run git fetch on all projects (max 4 at a time)"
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
        "Grupos de proyectos",
        "Project groups"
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
        "Disponible con la integración de GitHub",
        "Available with the GitHub integration"
    ),
    entry!("projects.count_one", "{n} proyecto", "{n} project"),
    entry!("projects.count_many", "{n} proyectos", "{n} projects"),
    entry!(
        "projects.empty_filtered",
        "Ningún proyecto coincide",
        "No project matches"
    ),
    entry!("projects.clear_filters", "Quitar filtros", "Clear filters"),
    entry!(
        "projects.try_other_group",
        "Prueba con otro grupo o limpia los filtros.",
        "Try another group or clear the filters."
    ),
    entry!(
        "projects.fetch_progress",
        "Fetch de todos: {done}/{total}",
        "Fetch all: {done}/{total}"
    ),
    entry!(
        "projects.fetch_finished",
        "Fetch terminado: {ok} correctos, {errors} con error",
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
        "Cerrar resumen de fetch",
        "Close fetch summary"
    ),
    entry!("projects.fetch_errors", "{n} errores", "{n} errors"),
    entry!(
        "projects.fetch_all_done",
        "Fetch de todos completado",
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
        "projects.fetch_partial_title",
        "Fetch terminado con {n} error(es)",
        "Fetch finished with {n} error(s)"
    ),
    entry!(
        "projects.fetch_errors_hint",
        "Revisa la lista de errores en Proyectos.",
        "Check the error list in Projects."
    ),
    entry!(
        "projects.no_projects",
        "No hay proyectos para actualizar",
        "There are no projects to update"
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
        "No se pudo mover el proyecto",
        "Could not move the project"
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
        "Buscar proyecto por nombre o ruta",
        "Search projects by name or path"
    ),
    entry!("projects.group_new", "Nuevo grupo", "New group"),
    entry!("projects.groups", "Grupos", "Groups"),
    entry!("projects.favorites", "Favoritos", "Favorites"),
    entry!("projects.ungrouped", "Sin grupo", "Ungrouped"),
    entry!(
        "projects.empty_title",
        "Aún no hay proyectos",
        "No projects yet"
    ),
    entry!(
        "projects.empty_body",
        "Añade una carpeta de repositorios o abre un repositorio concreto.",
        "Add a folder of repositories or open a specific repository."
    ),
    entry!("projects.card_open", "Abrir proyecto", "Open project"),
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
    entry!("projects.card_group", "Grupo del proyecto", "Project group"),
    entry!("projects.card_changes_badge", "{n} cambios", "{n} changes"),
    entry!("projects.card_aria", "Proyecto {name}", "Project {name}"),
    entry!("projects.fetch_done", "Fetch completado", "Fetch completed"),
    entry!("projects.pull_done", "Pull completado", "Pull completed"),
    entry!(
        "projects.fetch_failed",
        "No se pudo hacer fetch",
        "Could not fetch"
    ),
    entry!(
        "projects.pull_failed",
        "No se pudo hacer pull",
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
        "Los repositorios seguirán en la lista de proyectos y no se borrará nada del disco.",
        "Repositories stay in the project list and nothing is deleted from disk."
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
    entry!("projects.scan_found", "{n} encontrados", "{n} found"),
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
        "{n} en la lista de proyectos",
        "{n} in the project list"
    ),
    // ─────────── Repositorio ───────────
    entry!("repo.history", "Historial", "History"),
    entry!("repo.changes", "Cambios", "Changes"),
    entry!("repo.changes_count", "Cambios ({n})", "Changes ({n})"),
    entry!("repo.activity", "Actividad", "Activity"),
    entry!("repo.github", "GitHub", "GitHub"),
    entry!("repo.health", "Salud", "Health"),
    entry!("repo.fetch", "Fetch", "Fetch"),
    entry!("repo.pull", "Pull", "Pull"),
    entry!("repo.push", "Push", "Push"),
    entry!("repo.publish", "Publicar", "Publish"),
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
        "repo.operation_conflicts",
        "{name} en curso · {n} archivo(s) en conflicto",
        "{name} in progress · {n} conflicted file(s)"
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
        "Merge, rebase interactivo o reset",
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
    entry!("repo.merge", "Merge de ramas…", "Merge branches…"),
    entry!("repo.rebase", "Rebase interactivo…", "Interactive rebase…"),
    entry!("repo.reset", "Reset…", "Reset…"),
    entry!("repo.optimize", "Optimizar", "Optimize"),
    entry!(
        "repo.optimize_hint",
        "Optimizar repositorio · tamaño actual: {size}",
        "Optimize repository · current size: {size}"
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
    entry!("repo.pull_kind", "Tipo de pull", "Pull type"),
    entry!(
        "repo.pull_kind_hint",
        "Elige la operación de pull por defecto",
        "Choose the default pull operation"
    ),
    entry!(
        "repo.pull_ff",
        "Pull (fast-forward si es posible)",
        "Pull (fast-forward if possible)"
    ),
    entry!(
        "repo.pull_ff_only",
        "Pull (solo fast-forward)",
        "Pull (fast-forward only)"
    ),
    entry!("repo.pull_rebase", "Pull (rebase)", "Pull (rebase)"),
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
        "Forzar aunque no esté mergeada (se pueden perder commits)",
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
        "Si la rama no está mergeada, git rechazará el borrado y no se perderá nada.",
        "If the branch is not merged, git rejects the deletion and nothing is lost."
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
    entry!("graph.filter_merges_with", "Con merges", "With merges"),
    entry!(
        "graph.filter_merges_without",
        "Sin merges",
        "Without merges"
    ),
    entry!("graph.filter_merges_only", "Solo merges", "Only merges"),
    entry!("graph.loading", "Cargando historial…", "Loading history…"),
    entry!(
        "graph.load_failed",
        "No se pudo cargar el historial",
        "Could not load history"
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
        "graph.explanation",
        "Explicación del commit con IA",
        "AI commit explanation"
    ),
    entry!(
        "graph.explanation_title",
        "Explicación con IA",
        "AI explanation"
    ),
    entry!(
        "graph.explanation_stop",
        "Detener la explicación",
        "Stop the explanation"
    ),
    entry!(
        "graph.explanation_regenerate",
        "Regenerar la explicación",
        "Regenerate the explanation"
    ),
    entry!(
        "graph.explanation_analyzing",
        "Analizando el commit…",
        "Analyzing the commit…"
    ),
    entry!(
        "graph.explanation_none",
        "Sin explicación.",
        "No explanation."
    ),
    entry!(
        "graph.panel_hide",
        "Ocultar el panel de archivos",
        "Hide the files panel"
    ),
    entry!(
        "graph.panel_show",
        "Mostrar el panel de archivos",
        "Show the files panel"
    ),
    entry!("graph.panel", "Panel", "Panel"),
    entry!("graph.legend_local", "local", "local"),
    entry!("graph.legend_remote", "remoto", "remote"),
    entry!("graph.legend_synced", "sincronizado", "synced"),
    entry!("graph.legend_unpushed", "◌ sin subir", "◌ unpushed"),
    entry!(
        "graph.legend_incoming",
        "↓ en remoto, sin bajar",
        "↓ on remote, not pulled"
    ),
    entry!("graph.commits", "{n} commits", "{n} commits"),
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
    entry!("graph.parent", "Ir al commit padre", "Go to parent commit"),
    entry!(
        "graph.compare_parent",
        "Calcular los archivos y el diff contra el padre {n}",
        "Compute files and diff against parent {n}"
    ),
    entry!("graph.merge_prefix", "Merge: ", "Merge: "),
    entry!(
        "graph.compare_parent_aria",
        "Comparar el commit con un padre",
        "Compare the commit with a parent"
    ),
    entry!("graph.vs_parent", "vs padre {n}", "vs parent {n}"),
    // ─────────── Cambios ───────────
    entry!("changes.staged", "Preparados (staged)", "Staged"),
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
        "Git usará la identidad global si existe. Aplica un perfil para no commitear con el email equivocado.",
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
        "Vas a commitear como {email}",
        "You are about to commit as {email}"
    ),
    entry!(
        "changes.identity_rule_suggests",
        "La regla sugiere «{name}» para este repositorio.",
        "The rule suggests “{name}” for this repository."
    ),
    entry!(
        "changes.conflict_bar",
        "{n} archivo(s) en conflicto",
        "{n} conflicted file(s)"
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
        "Cambios quitados de staged",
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
        "changes.summary",
        "Resumen (obligatorio)",
        "Summary (required)"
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
        "changes.body_placeholder",
        "Descripción (opcional): qué cambia y por qué",
        "Description (optional): what changes and why"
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
        "changes.file_history",
        "Ver el historial de este archivo",
        "View this file's history"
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
        "Quitar de staged las líneas seleccionadas",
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
        "{pending} de {total} archivo(s) tienen propuesta pendiente. Nada se aplica ni se marca como resuelto hasta que revises cada archivo.",
        "{pending} of {total} file(s) have a pending proposal. Nothing is applied or marked resolved until you review each file."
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
    entry!("settings.pull_mode", "Al hacer pull", "When pulling"),
    entry!(
        "settings.pull_merge",
        "Merge (por defecto)",
        "Merge (default)"
    ),
    entry!("settings.pull_rebase", "Rebase", "Rebase"),
    entry!(
        "settings.gravatar",
        "Usar avatares de Gravatar (envía el hash del email a gravatar.com)",
        "Use Gravatar avatars (sends the email hash to gravatar.com)"
    ),
    entry!(
        "settings.gravatar_help",
        "Opcional y desactivado por defecto. Arka no envía el email: solo el hash MD5 que Gravatar usa para buscar la foto. Si no hay cuenta, se muestran las iniciales.",
        "Optional and off by default. Arka never sends the email: only the MD5 hash Gravatar uses to find the photo. Without an account, initials are shown."
    ),
    entry!(
        "settings.auto_refresh",
        "Refresco automático de Proyectos",
        "Automatic Projects refresh"
    ),
    entry!(
        "settings.auto_refresh_help",
        "Actualiza en segundo plano el estado de las tarjetas visibles. No ejecuta fetch de red.",
        "Refreshes visible cards in the background. It does not run a network fetch."
    ),
    entry!("settings.auto_refresh_off", "Desactivado", "Off"),
    entry!(
        "settings.auto_refresh_every",
        "Cada {n} min",
        "Every {n} min"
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
        "instalado ({version}) — la integración de PRs e issues llega en la oleada 4",
        "installed ({version}) — PR and issue integration arrives in wave 4"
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
    entry!("github.open_count", "{n} abiertas", "{n} open"),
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
        "Actualizar el estado de GitHub",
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
        "github.activate_when_ready",
        "GitHub se activa cuando gh esté listo",
        "GitHub enables once gh is ready"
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
        "Hacer checkout de esta PR",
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
        "github.files_count",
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
    entry!("github.checkout_continue", "Hacer checkout", "Check out"),
    entry!("github.draft_badge", "Borrador", "Draft"),
    // ─────────── Asistente ───────────
    entry!("assistant.title", "Asistente de IA", "AI assistant"),
    entry!("assistant.panel_title", "Asistente", "Assistant"),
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
        "Adjunta cambios, una rama, un commit, un archivo, la PR o los conflictos con el botón Contexto.",
        "Attach changes, a branch, a commit, a file, the PR or conflicts with the Context button."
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
    entry!("assistant.send", "Enviar", "Send"),
    entry!(
        "assistant.message_label",
        "Mensaje para el asistente",
        "Message for the assistant"
    ),
    entry!(
        "assistant.message_placeholder",
        "Pregunta sobre el repositorio… (Ctrl/Cmd+Enter para enviar)",
        "Ask about the repository… (Ctrl/Cmd+Enter to send)"
    ),
    entry!("assistant.staged", "Cambios en staged", "Staged changes"),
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
    entry!(
        "assistant.prompt_library",
        "Biblioteca de prompts",
        "Prompt library"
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
        "Revisa el almacén de objetos, las referencias remotas, los worktrees y la integridad.",
        "Checks the object store, remote references, worktrees and integrity."
    ),
    entry!(
        "health.refresh",
        "Volver a analizar la salud del repositorio",
        "Re-analyze the repository health"
    ),
    entry!(
        "health.loading",
        "Analizando el almacén de objetos…",
        "Analyzing the object store…"
    ),
    entry!(
        "health.load_failed",
        "No se pudo leer la salud del repositorio: ",
        "Could not read the repository health: "
    ),
    entry!("health.object_store", "Almacén de objetos", "Object store"),
    entry!("health.loose_objects", "Objetos sueltos", "Loose objects"),
    entry!("health.packed_objects", "Empaquetados", "Packed"),
    entry!(
        "health.optimize_hint",
        "Hay {n}. Optimizar los consolidará.",
        "There are {n}. Optimize consolidates them."
    ),
    entry!("health.optimize", "Optimizar…", "Optimize…"),
    entry!(
        "health.optimize_hint_aria",
        "Abrir el wizard de optimización (git gc)",
        "Open the optimization wizard (git gc)"
    ),
    entry!("health.remotes", "Ramas remotas", "Remote branches"),
    entry!(
        "health.remotes_stale",
        "Ramas remotas obsoletas",
        "Stale remote branches"
    ),
    entry!(
        "health.remotes_checking",
        "Revisando las referencias remotas…",
        "Checking remote references…"
    ),
    entry!(
        "health.remotes_none",
        "No hay referencias remotas obsoletas. Todo está sincronizado.",
        "No stale remote references. Everything is in sync."
    ),
    entry!("health.prune", "Podar", "Prune"),
    entry!(
        "health.prune_hint",
        "Podar las ramas remotas obsoletas de {remote}",
        "Prune stale remote branches of {remote}"
    ),
    entry!(
        "health.fetch_prune",
        "Actualizar remotos (fetch --prune)",
        "Update remotes (fetch --prune)"
    ),
    entry!(
        "health.fetch_prune_hint",
        "Ejecutar git fetch --all --prune",
        "Run git fetch --all --prune"
    ),
    entry!("health.worktrees", "Worktrees", "Worktrees"),
    entry!(
        "health.worktrees_orphans",
        "Worktrees huérfanos",
        "Orphan worktrees"
    ),
    entry!(
        "health.worktrees_checking",
        "Buscando worktrees huérfanos…",
        "Looking for orphan worktrees…"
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
    entry!(
        "health.integrity_check_hint",
        "Verificar la integridad del repositorio con git fsck",
        "Verify repository integrity with git fsck"
    ),
    entry!(
        "health.recommendations",
        " recomendación(es)",
        " recommendation(s)"
    ),
    entry!("health.all_ok", "Todo en orden", "All good"),
    entry!("health.retry", "Reintentar", "Retry"),
    entry!("health.no_remotes", "sin remotos", "no remotes"),
    entry!(
        "health.stale_branches",
        "{n} rama(s) que ya no existen",
        "{n} branch(es) that no longer exist"
    ),
    entry!(
        "health.maintenance_query_failed",
        "No se pudo consultar el mantenimiento: ",
        "Could not query maintenance: "
    ),
    entry!(
        "health.maintenance_checking",
        "Consultando git maintenance…",
        "Checking git maintenance…"
    ),
    entry!(
        "health.integrity_hint",
        "Comprueba que todos los objetos y referencias del repositorio se pueden leer. No modifica nada: solo lee.",
        "Checks that every object and reference in the repository can be read. It changes nothing: read-only."
    ),
    entry!("health.clean_orphans", "Limpiar huérfanos", "Clean orphans"),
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
        "Incluir archivos sin seguimiento (git stash push -u)",
        "Include untracked files (git stash push -u)"
    ),
    entry!(
        "stashes.saved",
        "Cambios guardados en el stash",
        "Changes saved to the stash"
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
    entry!(
        "changed_files.bulk_aria",
        "Acciones sobre todos los archivos",
        "Actions on all files"
    ),
    entry!("changed_files.prepare_all", "Preparar todo", "Stage all"),
    entry!("changed_files.unstage_all", "Quitar todo", "Unstage all"),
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
    entry!("conflict.blocks", "{n} bloque(s)", "{n} block(s)"),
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
        "Busca un comando, una vista o una acción…",
        "Search for a command, view or action…"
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
    entry!("palette.count", "{n} comando(s)", "{n} command(s)"),
    entry!("palette.counter", "{n} de {total}", "{n} of {total}"),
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
    entry!("terminal.title", "Terminal", "Terminal"),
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
    entry!("audit.refresh", "Actualizar auditoría", "Refresh audit"),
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
    entry!("file_history.back", "Volver al diff", "Back to diff"),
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
        "file_history.load_failed_toast",
        "No se pudo cargar el historial del archivo",
        "Could not load the file history"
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
        "Integrar ramas (merge)",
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
        "Force push con lease",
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
    entry!("wizard.step_origin", "Origen", "Source"),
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
        "Force push con lease",
        "Force push with lease"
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
    let key = if n == 1 { one } else { many };
    tf_lang(language, key, &[("n", n.to_string())])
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

    /// Texto estático del idioma activo (para props `&'static str`).
    pub fn ts(key: &'static str) -> &'static str {
        // Los valores del diccionario y la propia clave son `&'static str`.
        match entry(key) {
            Some(entry) => match language().get_untracked() {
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
}

#[cfg(target_arch = "wasm32")]
pub use reactive::{language, set_language, t, tf, tp, ts};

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
        assert_eq!(translate(Language::Es, "app.projects"), "Proyectos");
        assert_eq!(translate(Language::En, "app.projects"), "Projects");
        assert_eq!(translate(Language::Es, "projects.title"), "Proyectos");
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
            "1 proyecto"
        );
        assert_eq!(
            tp_lang(Language::Es, "projects.count_one", "projects.count_many", 4),
            "4 proyectos"
        );
        assert_eq!(
            tp_lang(Language::En, "projects.count_one", "projects.count_many", 1),
            "1 project"
        );
        assert_eq!(
            tp_lang(Language::En, "projects.count_one", "projects.count_many", 4),
            "4 projects"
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

    /// Extrae las claves literales de `t`, `ts`, `tf` y las dos de `tp`.
    ///
    /// Acepta llamadas multilínea (`tp(\n  "una",\n  "muchas",\n  n,\n)`) y evita
    /// falsos positivos como `format!("…")`, que también termina en `t(`.
    fn collect_keys(source: &str, used: &mut HashSet<String>) {
        for (name, second) in [("t", false), ("ts", false), ("tf", false), ("tp", true)] {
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

    #[test]
    fn e2e_sensitive_spanish_texts_are_unchanged() {
        // Los E2E/smoke dependen de estos textos y aria-labels en español.
        assert_eq!(es("projects.title"), "Proyectos");
        assert_eq!(
            es("projects.search_label"),
            "Buscar proyecto por nombre o ruta"
        );
        assert_eq!(es("app.settings"), "Ajustes");
        assert_eq!(es("palette.search"), "Buscar comandos");
        assert_eq!(es("graph.wip"), "Cambios sin commit");
        assert_eq!(es("repo.changes"), "Cambios");
        assert_eq!(en("projects.title"), "Projects");
    }
}
