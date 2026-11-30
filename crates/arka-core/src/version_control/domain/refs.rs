//! Servicio de dominio: etiquetas de referencias de una fila del grafo (F-02.4).

use arka_contract::{RefKind, RefLabelDto, RefLocation};

/// Convierte la decoración `%D` de git en etiquetas, fusionando local + remoto.
pub fn decorate_refs(decoration: &str, remotes: &[String]) -> Vec<RefLabelDto> {
    let mut current: Option<&str> = None;
    let mut detached = false;
    let mut locals: Vec<&str> = Vec::new();
    let mut remote_refs: Vec<&str> = Vec::new();
    let mut tags: Vec<&str> = Vec::new();
    for p in decoration
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        if let Some(branch) = p.strip_prefix("HEAD -> ") {
            current = Some(branch);
            locals.push(branch);
        } else if p == "HEAD" {
            detached = true;
        } else if let Some(tag) = p.strip_prefix("tag: ") {
            tags.push(tag);
        } else if remotes.iter().any(|r| {
            p.strip_prefix(r.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        }) {
            if !p.ends_with("/HEAD") {
                remote_refs.push(p);
            }
        } else {
            locals.push(p);
        }
    }

    let mut labels = Vec::new();
    if detached {
        labels.push(RefLabelDto {
            name: "HEAD".into(),
            kind: RefKind::Head,
            location: None,
            is_current: false,
        });
    }
    let mut matched: Vec<&str> = Vec::new();
    for l in &locals {
        let twin = remote_refs
            .iter()
            .find(|r| r.split_once('/').is_some_and(|(_, branch)| branch == *l));
        if let Some(t) = twin {
            matched.push(t);
        }
        let location = if twin.is_some() {
            RefLocation::Both
        } else {
            RefLocation::Local
        };
        labels.push(RefLabelDto {
            name: l.to_string(),
            kind: RefKind::Local,
            location: Some(location),
            is_current: Some(*l) == current,
        });
    }
    for r in remote_refs.iter().filter(|r| !matched.contains(r)) {
        labels.push(RefLabelDto {
            name: r.to_string(),
            kind: RefKind::Remote,
            location: Some(RefLocation::Remote),
            is_current: false,
        });
    }
    for t in tags {
        labels.push(RefLabelDto {
            name: t.to_string(),
            kind: RefKind::Tag,
            location: None,
            is_current: false,
        });
    }
    labels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remotes(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn label(
        name: &str,
        kind: RefKind,
        location: Option<RefLocation>,
        is_current: bool,
    ) -> RefLabelDto {
        RefLabelDto {
            name: name.into(),
            kind,
            location,
            is_current,
        }
    }

    #[test]
    fn f_02_4_fusiona_local_y_remoto_y_distingue_tags() {
        assert_eq!(
            decorate_refs(
                "HEAD -> main, origin/main, tag: v1.0, origin/HEAD",
                &remotes(&["origin"])
            ),
            vec![
                label("main", RefKind::Local, Some(RefLocation::Both), true),
                label("v1.0", RefKind::Tag, None, false)
            ]
        );
    }

    #[test]
    fn f_02_4_rama_solo_remota_y_solo_local() {
        assert_eq!(
            decorate_refs("feature/x, upstream/dev", &remotes(&["origin", "upstream"])),
            vec![
                label("feature/x", RefKind::Local, Some(RefLocation::Local), false),
                label(
                    "upstream/dev",
                    RefKind::Remote,
                    Some(RefLocation::Remote),
                    false
                ),
            ]
        );
    }

    #[test]
    fn f_02_4_head_desacoplado() {
        assert_eq!(
            decorate_refs("HEAD", &remotes(&["origin"])),
            vec![label("HEAD", RefKind::Head, None, false)]
        );
    }

    #[test]
    fn f_02_4_decoracion_vacia() {
        assert!(decorate_refs("  ", &remotes(&["origin"])).is_empty());
    }
}
