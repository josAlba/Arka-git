//! F-33.2: blobs del head a partir de `git diff --raw -z --no-abbrev -M <from> <to>`.
//!
//! Cada entrada es `:<modo> <modo> <blob viejo> <blob nuevo> <estado>\0<ruta>\0` y, en renombrados o
//! copias (`R100`, `C75`), `…\0<ruta vieja>\0<ruta nueva>\0`.

use std::collections::BTreeMap;

/// Ruta (nueva) → hash del blob en el head. Un archivo borrado tiene blob vacío.
pub fn parse_raw_blobs(raw: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut tokens = raw.split('\0').filter(|t| !t.is_empty());
    while let Some(meta) = tokens.next() {
        let Some(meta) = meta.trim_start_matches('\n').strip_prefix(':') else {
            continue;
        };
        let fields: Vec<&str> = meta.split_whitespace().collect();
        let (Some(new_blob), Some(status)) = (fields.get(3), fields.get(4)) else {
            continue;
        };
        let two_paths = status.starts_with('R') || status.starts_with('C');
        let Some(mut path) = tokens.next() else { break };
        if two_paths {
            match tokens.next() {
                Some(new_path) => path = new_path,
                None => break,
            }
        }
        let blob = if new_blob.chars().all(|c| c == '0') {
            String::new()
        } else {
            (*new_blob).to_string()
        };
        out.insert(path.to_string(), blob);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_33_2_lee_el_blob_nuevo_de_cada_archivo() {
        let z = "0".repeat(40);
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let c = "c".repeat(40);
        let raw = format!(
            ":100644 100644 {a} {b} M\0src/a.rs\0:000000 100644 {z} {c} A\0nuevo.txt\0:100644 000000 {a} {z} D\0viejo.txt\0:100644 100644 {a} {b} R092\0antes.rs\0despues.rs\0"
        );
        let map = parse_raw_blobs(&raw);
        assert_eq!(map["src/a.rs"], b);
        assert_eq!(map["nuevo.txt"], c);
        assert_eq!(map["viejo.txt"], "");
        assert_eq!(map["despues.rs"], b);
        assert!(!map.contains_key("antes.rs"));
    }

    #[test]
    fn f_33_2_tolera_salida_vacia_o_truncada() {
        assert!(parse_raw_blobs("").is_empty());
        assert!(parse_raw_blobs(":100644 100644 a").is_empty());
        assert!(parse_raw_blobs(":100644 100644 a b R100\0solo-una\0").is_empty());
    }
}
