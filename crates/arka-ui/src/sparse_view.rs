//! F-40: lógica de presentación de «Rutas del worktree» y del clonado parcial/sparse (pura).

use arka_contract::{CheckoutModeDto, PartialCloneFilterDto};

/// Carpetas escritas en una lista (una por línea o separadas por comas), sin vacíos ni repetidas.
pub fn parse_folder_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in text.split(['\n', ',']) {
        let item = item.trim().trim_end_matches('/').to_string();
        if !item.is_empty() && !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// Clase CSS del modo (para la píldora y la barra de estado).
pub fn mode_class(mode: CheckoutModeDto) -> &'static str {
    match mode {
        CheckoutModeDto::Full => "full",
        CheckoutModeDto::Partial => "partial",
        CheckoutModeDto::Sparse => "sparse",
        CheckoutModeDto::PartialSparse => "partial-sparse",
    }
}

/// Conjunto resultante de quitar `path`.
pub fn without(paths: &[String], path: &str) -> Vec<String> {
    paths.iter().filter(|p| *p != path).cloned().collect()
}

/// Argumentos extra de `git clone` para la vista previa del comando.
pub fn clone_args(filter: Option<PartialCloneFilterDto>, sparse: bool) -> String {
    let mut out = String::new();
    if let Some(f) = filter {
        out.push_str(&format!(" --filter={}", f.git_spec()));
    }
    if sparse {
        out.push_str(" --sparse");
    }
    out
}

/// Comando de `sparse-checkout set` para la vista previa (vacío = solo la raíz).
pub fn set_command(paths: &[String]) -> String {
    if paths.is_empty() {
        "git sparse-checkout set --cone".into()
    } else {
        format!("git sparse-checkout set --cone -- {}", paths.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn f_40_lista_de_carpetas() {
        assert_eq!(
            parse_folder_list(" apps/web/\nlibs, docs\n\nlibs\n"),
            v(&["apps/web", "libs", "docs"])
        );
        assert!(parse_folder_list("  \n").is_empty());
    }

    #[test]
    fn f_40_modo_y_comandos() {
        assert_eq!(mode_class(CheckoutModeDto::PartialSparse), "partial-sparse");
        assert_eq!(without(&v(&["a", "b"]), "a"), v(&["b"]));
        assert_eq!(
            clone_args(Some(PartialCloneFilterDto::BlobNone), true),
            " --filter=blob:none --sparse"
        );
        assert_eq!(clone_args(None, false), "");
        assert_eq!(set_command(&[]), "git sparse-checkout set --cone");
        assert_eq!(
            set_command(&v(&["apps", "libs"])),
            "git sparse-checkout set --cone -- apps libs"
        );
    }
}
