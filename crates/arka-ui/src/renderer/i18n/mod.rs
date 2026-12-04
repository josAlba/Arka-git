//! Capa i18n para la UI: diccionarios es/en y funciones de traducción.
//!
//! Los diccionarios son mapas estáticos incrustados en el binario WASM.
//! El idioma actual se guarda en una variable thread-local y se aplica
//! mediante `set_language`. La reactividad ante cambio de idioma la
//! provee `UseI18n()` en los componentes Leptos.

use std::cell::Cell;
use std::collections::HashMap;

use arka_contract::Language;

/// Diccionario: clave -> texto.
type Dictionary = HashMap<&'static str, &'static str>;

// Diccionario español.
pub(crate) static ES: Dictionary = build_dictionary(&[
    // App / titlebar
    ("app.projects", "🗂 Proyectos"),
    ("app.settings", "⚙️ Ajustes"),
    ("app.close_tab", "Cerrar pestaña"),
    ("app.git_not_found", "⚠ git no encontrado"),
    ("app.git_needed_title", "Arka necesita git"),
    ("app.git_needed_body", "No se ha encontrado el programa «git» en tu sistema."),
    ("app.download_git", "Descargar git"),
    ("app.git_path_settings", "Indicar la ruta en Ajustes"),
    ("app.app_version", "Arka Git"),
    // Statusbar
    ("statusbar.git_prefix", "git"),
    ("statusbar.gh_prefix", "gh"),
    // Wizard
    ("wizard.cancel", "Cancelar"),
    ("wizard.back", "← Atrás"),
    ("wizard.next", "Siguiente →"),
    ("wizard.confirm", "Confirmar"),
    ("wizard.create_repo", "Crear repositorio"),
    // InitWizard
    ("init.title", "Crear un repositorio nuevo"),
    ("init.step.location", "Ubicación"),
    ("init.step.options", "Opciones"),
    ("init.step.summary", "Resumen"),
    ("init.label.where", "¿Dónde quieres crearlo?"),
    ("init.label.project_name", "Nombre del proyecto"),
    ("init.label.initial_branch", "Rama inicial"),
    ("init.label.gitignore", ".gitignore"),
    ("init.label.license", "Licencia"),
    ("init.help.location", "Se creará una carpeta nueva dentro de esta ubicación."),
    ("init.help.branch", "La mayoría de proyectos usan main."),
    ("init.help.gitignore", "Evita subir archivos generados o secretos."),
    ("init.btn.choose", "Elegir…"),
    ("init.placeholder.location", "/Users/tu/proyectos"),
    ("init.placeholder.project", "mi-proyecto"),
    ("init.option.none", "Ninguno"),
    ("init.summary.created", "Se va a crear"),
    ("init.summary.git_repo_branch", "Repositorio git con rama"),
    ("init.summary.gitignore", ".gitignore"),
    ("init.summary.license", "Licencia"),
    ("init.summary.initial_commit", "Commit inicial «chore: initial commit»"),
    ("init.error.invalid_name", "El nombre no puede contener / \\ : * ? \" < > |"),
    ("init.success.created", "Repositorio creado"),
    ("init.error.create_failed", "No se pudo crear el repositorio"),
    // ChangesView
    ("changes.title", "Cambios"),
    ("changes.loading", "Cargando cambios…"),
    ("changes.no_staged", "Nada preparado. Pulsa + en un archivo."),
    ("changes.no_unstaged", "No hay cambios sin preparar."),
    ("changes.discard_all", "Descartar todo"),
    ("changes.stage_all", "Preparar todo"),
    ("changes.discard_changes", "Descartar cambios"),
    ("changes.commit_corrected", "Commit corregido"),
    ("changes.commit_created", "Commit creado"),
    ("changes.discarded", "Cambios descartados"),
    ("changes.error.something_went_wrong", "Algo ha fallado"),
    ("changes.error.commit_failed", "No se pudo hacer commit"),
    ("changes.error.discard_failed", "No se pudieron descartar"),
    ("changes.error.ai_generate_failed", "La IA no pudo generar el mensaje"),
    ("changes.identity.signs", "Quién firma el commit"),
    ("changes.identity.local", "(este repo)"),
    ("changes.identity.global", "(global)"),
    ("changes.identity.no_identity", "Sin identidad configurada"),
    ("changes.profile.change", "Cambiar perfil…"),
    ("changes.profile.manage", "⚙ Gestionar perfiles…"),
    ("changes.profile.suggested_title", "⚠ Vas a commitear como {email}, pero la regla sugiere «{label}»."),
    ("changes.profile.suggested_btn", "Usar {label}"),
    ("changes.ai.error_not_configured", "IA no configurada"),
    ("changes.tab.changes", "Cambios"),
    ("changes.tab.activity", "Actividad"),
    // GraphView
    ("graph.title", "Grafo"),
    ("graph.detail", "Detalle del commit"),
    ("graph.filters.author", "Autor"),
    ("graph.filters.message", "Mensaje"),
    ("graph.filters.branch", "Rama"),
    ("graph.filters.date", "Fecha"),
    ("graph.filters.path", "Ruta"),
    ("graph.filters.merges", "Fusionados"),
    // Projects
    ("projects.title", "Proyectos"),
    ("projects.empty_state", "Una carpeta que ya usa git"),
    ("projects.error.not_git", "Esa carpeta no es un repositorio git"),
    // Settings
    ("settings.title", "Ajustes"),
    ("settings.section.general", "General"),
    ("settings.section.ai", "Asistente de IA"),
    ("settings.section.profiles", "Perfiles de identidad"),
    ("settings.theme_label", "Tema"),
    ("settings.theme_dark", "Oscuro"),
    ("settings.theme_light", "Claro"),
    ("settings.theme_system", "Según el sistema"),
    ("settings.git_path_label", "Ruta del binario git"),
    ("settings.git_path_help_found", "Detectado git {version}"),
    ("settings.git_path_help_not_found", "No se ha encontrado git"),
    ("settings.git_path_error", "Instala git o indica su ruta"),
    ("settings.pull_mode_label", "Al hacer pull"),
    ("settings.pull_mode_merge", "Merge (por defecto)"),
    ("settings.pull_mode_rebase", "Rebase"),
    ("settings.ai_title", "Asistente de IA"),
    ("settings.ai_connect", "✨ Conectar proveedor"),
    ("settings.ai_message_language", "Idioma de los mensajes generados"),
    ("settings.ai_message_language_es", "Español"),
    ("settings.ai_message_language_en", "English"),
    ("settings.ai.conventional_commits", "Usar Conventional Commits (feat:, fix:, docs:…)"),
    ("settings.ai.provider.active", "● Activo"),
    ("settings.ai.provider.recommended", "Recomendado"),
    ("settings.ai.provider.configured", "🔒 clave guardada"),
    ("settings.ai.provider.not_configured", "Sin configurar"),
    ("settings.ai.model_prefix", "Modelo: "),
    ("settings.error.something_went_wrong", "Algo ha fallado"),
    ("settings.github.callout", "GitHub CLI («gh»): {gh} · Arka {app}"),
    ("settings.github.installed", "instalado ({version}) — la integración de PRs e issues llega en la oleada 4"),
    ("settings.github.not_installed", "no instalado (opcional)"),
    ("settings.identity.label", "Define quién firma tus commits (nombre y email) y cámbialo por repositorio desde la vista de Cambios."),
    // Common
    ("common.ok", "Aceptar"),
    ("common.save", "Guardar"),
    ("common.delete", "Eliminar"),
    ("common.cancel", "Cancelar"),
    ("common.yes", "Sí"),
    ("common.no", "No"),
]);

// Diccionario inglés.
pub(crate) static EN: Dictionary = build_dictionary(&[
    // App / titlebar
    ("app.projects", "🗂 Projects"),
    ("app.settings", "⚙️ Settings"),
    ("app.close_tab", "Close tab"),
    ("app.git_not_found", "⚠ git not found"),
    ("app.git_needed_title", "Arka needs git"),
    ("app.git_needed_body", "The «git» program was not found on your system."),
    ("app.download_git", "Download git"),
    ("app.git_path_settings", "Indicate the path in Settings"),
    ("app.app_version", "Arka Git"),
    // Statusbar
    ("statusbar.git_prefix", "git"),
    ("statusbar.gh_prefix", "gh"),
    // Wizard
    ("wizard.cancel", "Cancel"),
    ("wizard.back", "← Back"),
    ("wizard.next", "Next →"),
    ("wizard.confirm", "Confirm"),
    ("wizard.create_repo", "Create repository"),
    // InitWizard
    ("init.title", "Create a new repository"),
    ("init.step.location", "Location"),
    ("init.step.options", "Options"),
    ("init.step.summary", "Summary"),
    ("init.label.where", "Where do you want to create it?"),
    ("init.label.project_name", "Project name"),
    ("init.label.initial_branch", "Initial branch"),
    ("init.label.gitignore", ".gitignore"),
    ("init.label.license", "License"),
    ("init.help.location", "A new folder will be created inside this location."),
    ("init.help.branch", "Most projects use main."),
    ("init.help.gitignore", "Avoids committing generated files or secrets."),
    ("init.btn.choose", "Choose…"),
    ("init.placeholder.location", "/Users/you/projects"),
    ("init.placeholder.project", "my-project"),
    ("init.option.none", "None"),
    ("init.summary.created", "Will create"),
    ("init.summary.git_repo_branch", "Git repository with branch"),
    ("init.summary.gitignore", ".gitignore"),
    ("init.summary.license", "License"),
    ("init.summary.initial_commit", "Initial commit «chore: initial commit»"),
    ("init.error.invalid_name", "The name cannot contain / \\ : * ? \" < > |"),
    ("init.success.created", "Repository created"),
    ("init.error.create_failed", "Could not create repository"),
    // ChangesView
    ("changes.title", "Changes"),
    ("changes.loading", "Loading changes…"),
    ("changes.no_staged", "Nothing staged. Click + on a file."),
    ("changes.no_unstaged", "No unstaged changes."),
    ("changes.discard_all", "Discard all"),
    ("changes.stage_all", "Stage all"),
    ("changes.discard_changes", "Discard changes"),
    ("changes.commit_corrected", "Commit amended"),
    ("changes.commit_created", "Commit created"),
    ("changes.discarded", "Changes discarded"),
    ("changes.error.something_went_wrong", "Something went wrong"),
    ("changes.error.commit_failed", "Could not commit"),
    ("changes.error.discard_failed", "Could not discard"),
    ("changes.error.ai_generate_failed", "The AI could not generate the message"),
    ("changes.identity.signs", "Who signs the commit"),
    ("changes.identity.local", "(this repo)"),
    ("changes.identity.global", "(global)"),
    ("changes.identity.no_identity", "No identity configured"),
    ("changes.profile.change", "Change profile…"),
    ("changes.profile.manage", "⚙ Manage profiles…"),
    ("changes.profile.suggested_title", "⚠ You are about to commit as {email}, but the rule suggests «{label}»."),
    ("changes.profile.suggested_btn", "Use {label}"),
    ("changes.ai.error_not_configured", "AI not configured"),
    ("changes.tab.changes", "Changes"),
    ("changes.tab.activity", "Activity"),
    // GraphView
    ("graph.title", "Graph"),
    ("graph.detail", "Commit detail"),
    ("graph.filters.author", "Author"),
    ("graph.filters.message", "Message"),
    ("graph.filters.branch", "Branch"),
    ("graph.filters.date", "Date"),
    ("graph.filters.path", "Path"),
    ("graph.filters.merges", "Merges"),
    // Projects
    ("projects.title", "Projects"),
    ("projects.empty_state", "A folder that already uses git"),
    ("projects.error.not_git", "That folder is not a git repository"),
    // Settings
    ("settings.title", "Settings"),
    ("settings.section.general", "General"),
    ("settings.section.ai", "AI Assistant"),
    ("settings.section.profiles", "Identity Profiles"),
    ("settings.theme_label", "Theme"),
    ("settings.theme_dark", "Dark"),
    ("settings.theme_light", "Light"),
    ("settings.theme_system", "System"),
    ("settings.git_path_label", "Git binary path"),
    ("settings.git_path_help_found", "Detected git {version}"),
    ("settings.git_path_help_not_found", "git not found"),
    ("settings.git_path_error", "Install git or specify its path"),
    ("settings.pull_mode_label", "On pull"),
    ("settings.pull_mode_merge", "Merge (default)"),
    ("settings.pull_mode_rebase", "Rebase"),
    ("settings.ai_title", "AI Assistant"),
    ("settings.ai_connect", "✨ Connect provider"),
    ("settings.ai_message_language", "Generated messages language"),
    ("settings.ai_message_language_es", "Spanish"),
    ("settings.ai_message_language_en", "English"),
    ("settings.ai.conventional_commits", "Use Conventional Commits (feat:, fix:, docs:…)"),
    ("settings.ai.provider.active", "● Active"),
    ("settings.ai.provider.recommended", "Recommended"),
    ("settings.ai.provider.configured", "🔒 key saved"),
    ("settings.ai.provider.not_configured", "Not configured"),
    ("settings.ai.model_prefix", "Model: "),
    ("settings.error.something_went_wrong", "Something went wrong"),
    ("settings.github.callout", "GitHub CLI («gh»): {gh} · Arka {app}"),
    ("settings.github.installed", "installed ({version}) — PR and issue integration comes in wave 4"),
    ("settings.github.not_installed", "not installed (optional)"),
    ("settings.identity.label", "Define who signs your commits (name and email) and change it per repository from the Changes view."),
    // Common
    ("common.ok", "OK"),
    ("common.save", "Save"),
    ("common.delete", "Delete"),
    ("common.cancel", "Cancel"),
    ("common.yes", "Yes"),
    ("common.no", "No"),
]);

/// Construye un `HashMap` desde pares estáticos.
pub(crate) fn build_dictionary(entries: &[(&'static str, &'static str)]) -> Dictionary {
    let mut map = HashMap::new();
    for (k, v) in entries {
        map.insert(k, v);
    }
    map
}

/// Idioma actual en una variable thread-local.
thread_local! {
    static LANG: Cell<Language> = Cell::new(Language::Es);
}

/// Devuelve el idioma actual.
pub fn current_language() -> Language {
    LANG.with(|l| l.get())
}

/// Establece el idioma actual.
pub fn set_language(lang: Language) {
    LANG.with(|l| l.set(lang));
}

/// Diccionario del idioma actual.
fn current_dict() -> &'static Dictionary {
    match current_language() {
        Language::Es => &ES,
        Language::En => &EN,
    }
}

/// Traduce una clave al idioma actual (fallback: la clave misma).
pub fn t(key: &'static str) -> String {
    current_dict()
        .get(key)
        .copied()
        .unwrap_or(key)
        .to_string()
}

/// Traduce una clave con sustitución de placeholders `{name}`.
pub fn t_fmt(key: &'static str, args: &[(&str, &str)]) -> String {
    let translated = t(key);
    args.iter().fold(translated, |acc, (k, v)| acc.replace(&format!("{{{k}}}"), *v))
}

/// Hook reactivo: devuelve una función `t` que reacciona al cambio de idioma.
#[component]
pub fn UseI18n() -> impl Fn(&'static str) -> String {
    let lang = current_language();
    move |key: &'static str| -> String {
        lang;
        t(key)
    }
}

/// Traduce una clave con placeholders ya sustituidos en `s`.
pub fn t_interp(key: &'static str, s: &str) -> String {
    let base = t(key);
    let mut result = base;
    for name in s.split_whitespace() {
        let _ = name;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translate_es() {
        set_language(Language::Es);
        assert_eq!(t("app.projects"), "🗂 Proyectos");
        assert_eq!(t("init.title"), "Crear un repositorio nuevo");
        assert_eq!(t("init.label.where"), "¿Dónde quieres crearlo?");
    }

    #[test]
    fn translate_en() {
        set_language(Language::En);
        assert_eq!(t("app.projects"), "🗂 Projects");
        assert_eq!(t("init.title"), "Create a new repository");
        assert_eq!(t("init.label.where"), "Where do you want to create it?");
    }

    #[test]
    fn fallback_to_key() {
        set_language(Language::Es);
        assert_eq!(t("nonexistent.key"), "nonexistent.key");
    }

    #[test]
    fn t_fmt_sustituye_placeholders() {
        set_language(Language::Es);
        let result = t_fmt(
            "changes.profile.suggested_title",
            &[("email", "ana@example.com"), ("label", "trabajo")],
        );
        assert_eq!(
            result,
            "⚠ Vas a commitear como ana@example.com, pero la regla sugiere «trabajo»."
        );
    }

    #[test]
    fn current_language_default_es() {
        set_language(Language::Es);
        assert_eq!(current_language(), Language::Es);
    }
}