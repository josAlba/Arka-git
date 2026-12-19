//! F-05 (#407): selección múltiple de ramas locales en la barra lateral.
//!
//! Lógica pura: alternar una rama, extender con Mayús+clic sobre el orden visible,
//! seleccionar una carpeta completa y consultar su estado. Los nombres se conservan sin
//! duplicados y en el orden en que se añaden.

/// Alterna una rama en la selección.
pub fn toggle(selected: &mut Vec<String>, name: &str) {
    if let Some(i) = selected.iter().position(|n| n == name) {
        selected.remove(i);
    } else {
        selected.push(name.to_string());
    }
}

/// Con Mayús+clic selecciona el tramo visible entre el ancla y el destino (incluidos).
pub fn shift_select(selected: &mut Vec<String>, visible: &[String], anchor: &str, target: &str) {
    let (Some(a), Some(t)) = (
        visible.iter().position(|n| n == anchor),
        visible.iter().position(|n| n == target),
    ) else {
        toggle(selected, target);
        return;
    };
    let (lo, hi) = if a <= t { (a, t) } else { (t, a) };
    for name in &visible[lo..=hi] {
        if !selected.contains(name) {
            selected.push(name.clone());
        }
    }
}

/// Ramas locales bajo una carpeta (`feature` incluye `feature/a` y `feature/b/c`).
pub fn folder_names(all: &[String], folder: &str) -> Vec<String> {
    let prefix = format!("{folder}/");
    all.iter()
        .filter(|n| n.starts_with(&prefix))
        .cloned()
        .collect()
}

/// Todas las ramas de la carpeta están seleccionadas (y la carpeta no está vacía).
pub fn folder_all_selected(selected: &[String], all: &[String], folder: &str) -> bool {
    let names = folder_names(all, folder);
    !names.is_empty() && names.iter().all(|n| selected.contains(n))
}

/// Alguna rama de la carpeta está seleccionada (para el estado intermedio).
pub fn folder_some_selected(selected: &[String], all: &[String], folder: &str) -> bool {
    folder_names(all, folder)
        .iter()
        .any(|n| selected.contains(n))
}

/// Selecciona todas las ramas de la carpeta o, si ya estaban todas, las quita.
pub fn toggle_folder(selected: &mut Vec<String>, all: &[String], folder: &str) {
    let names = folder_names(all, folder);
    if names.is_empty() {
        return;
    }
    if names.iter().all(|n| selected.contains(n)) {
        selected.retain(|n| !names.contains(n));
    } else {
        for name in names {
            if !selected.contains(&name) {
                selected.push(name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_string()).collect()
    }

    #[test]
    fn f_05_alterna_sin_duplicar() {
        let mut s = Vec::new();
        toggle(&mut s, "main");
        toggle(&mut s, "feature/a");
        toggle(&mut s, "main");
        toggle(&mut s, "develop");
        assert_eq!(s, list(&["feature/a", "develop"]));
    }

    #[test]
    fn f_05_mayus_selecciona_el_tramo_visible() {
        let visible = list(&["develop", "main", "feature/a", "feature/b"]);
        let mut s = list(&["develop"]);
        shift_select(&mut s, &visible, "main", "feature/b");
        assert_eq!(s, list(&["develop", "main", "feature/a", "feature/b"]));

        let mut inverse = Vec::new();
        shift_select(&mut inverse, &visible, "feature/a", "main");
        assert_eq!(inverse, list(&["main", "feature/a"]));

        let mut fallback = Vec::new();
        shift_select(&mut fallback, &visible, "desconocida", "main");
        assert_eq!(fallback, list(&["main"]));
    }

    #[test]
    fn f_05_carpeta_selecciona_todas_sus_ramas_y_alterna() {
        let all = list(&["develop", "feature/a", "feature/b/c", "fix/x"]);
        let mut s = Vec::new();
        assert_eq!(
            folder_names(&all, "feature"),
            list(&["feature/a", "feature/b/c"])
        );
        assert!(!folder_all_selected(&s, &all, "feature"));
        assert!(!folder_some_selected(&s, &all, "feature"));

        toggle_folder(&mut s, &all, "feature");
        assert_eq!(s, list(&["feature/a", "feature/b/c"]));
        assert!(folder_all_selected(&s, &all, "feature"));
        assert!(folder_some_selected(&s, &all, "feature"));

        toggle(&mut s, "feature/a");
        assert!(!folder_all_selected(&s, &all, "feature"));
        assert!(folder_some_selected(&s, &all, "feature"));

        toggle_folder(&mut s, &all, "feature");
        assert!(folder_all_selected(&s, &all, "feature"));
        toggle_folder(&mut s, &all, "feature");
        assert!(s.is_empty());
    }
}
