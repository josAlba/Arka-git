//! F-21.3: caché de extracción por archivo para la indexación incremental (#324).
//!
//! Guarda, por ruta, la huella con la que se publicó y lo extraído de ese contenido. Una pasada
//! compara cada `SourceFile` con la huella vigente y solo relee/reparsea lo que cambió.

use std::collections::{BTreeSet, HashMap};

use arka_core::memory::application::ports::SourceFile;
use arka_core::memory::domain::rust::ParsedFile;
use arka_core::memory::domain::types::FileFingerprint;
use sha2::{Digest, Sha256};

/// Lo extraído de un archivo junto a la huella del contenido que lo produjo.
#[derive(Debug, Clone)]
pub struct CachedFile {
    pub fingerprint: FileFingerprint,
    pub parsed: ParsedFile,
}

/// Extracciones vigentes de un worktree, indexadas por ruta.
#[derive(Debug, Default)]
pub struct ParseCache {
    files: HashMap<String, CachedFile>,
}

/// Hash de contenido (el mismo buffer que se parsea).
pub fn content_hash(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

impl ParseCache {
    /// Entrada vigente si tamaño y fecha coinciden: no hace falta ni leer el archivo.
    pub fn unchanged(&self, file: &SourceFile) -> Option<&CachedFile> {
        self.files.get(&file.path).filter(|c| {
            file.modified_ms != 0
                && c.fingerprint.size == file.size
                && c.fingerprint.modified_ms == file.modified_ms
        })
    }

    pub fn get(&self, path: &str) -> Option<&CachedFile> {
        self.files.get(path)
    }

    /// Reutiliza la extracción si el contenido leído es el mismo (p. ej. solo cambió la fecha).
    pub fn refresh(&mut self, fingerprint: &FileFingerprint) -> bool {
        match self.files.get_mut(&fingerprint.path) {
            Some(entry) if entry.fingerprint.hash == fingerprint.hash => {
                entry.fingerprint = fingerprint.clone();
                true
            }
            _ => false,
        }
    }

    pub fn insert(&mut self, fingerprint: FileFingerprint, parsed: ParsedFile) {
        self.files.insert(
            fingerprint.path.clone(),
            CachedFile {
                fingerprint,
                parsed,
            },
        );
    }

    /// Olvida los archivos que ya no están en el worktree.
    pub fn retain(&mut self, present: &BTreeSet<&str>) {
        self.files.retain(|path, _| present.contains(path.as_str()));
    }

    /// Ajusta la revisión de los nodos reutilizados (el contenido no depende de HEAD).
    pub fn set_rev(&mut self, rev: &str) {
        for cached in self.files.values_mut() {
            for node in &mut cached.parsed.nodes {
                if node.rev != rev {
                    node.rev = rev.to_string();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_core::memory::domain::rust::parse_rust;

    /// F-21.3: las huellas guardadas se comparan con las recién calculadas; el formato
    /// (SHA-256 en hexadecimal minúscula) no puede cambiar sin reindexar todo.
    #[test]
    fn f_21_3_el_hash_de_contenido_es_sha256_hex_estable() {
        // Vector de FIPS 180-2.
        assert_eq!(
            content_hash("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    fn source(path: &str, size: u64, modified_ms: u64) -> SourceFile {
        SourceFile {
            path: path.into(),
            size,
            modified_ms,
            ..SourceFile::default()
        }
    }

    fn fingerprint(path: &str, text: &str, modified_ms: u64) -> FileFingerprint {
        FileFingerprint {
            path: path.into(),
            hash: content_hash(text),
            size: text.len() as u64,
            modified_ms,
        }
    }

    #[test]
    fn f_21_3_huella_igual_no_relee_y_contenido_igual_no_reparsea() {
        let text = "pub fn a() {}\n";
        let mut cache = ParseCache::default();
        cache.insert(fingerprint("a.rs", text, 5), parse_rust("a.rs", text, "r1"));
        assert!(
            cache
                .unchanged(&source("a.rs", text.len() as u64, 5))
                .is_some()
        );
        assert!(
            cache
                .unchanged(&source("a.rs", text.len() as u64, 6))
                .is_none()
        );
        assert!(
            cache
                .unchanged(&source("a.rs", text.len() as u64, 0))
                .is_none()
        );
        // Fecha nueva, mismo contenido: se reutiliza y se actualiza la huella.
        assert!(cache.refresh(&fingerprint("a.rs", text, 6)));
        assert_eq!(cache.get("a.rs").unwrap().fingerprint.modified_ms, 6);
        assert!(!cache.refresh(&fingerprint("a.rs", "otro", 7)));
        cache.set_rev("r2");
        assert!(
            cache
                .unchanged(&source("a.rs", text.len() as u64, 6))
                .unwrap()
                .parsed
                .nodes
                .iter()
                .all(|n| n.rev == "r2")
        );
        cache.retain(&BTreeSet::new());
        assert!(
            cache
                .unchanged(&source("a.rs", text.len() as u64, 6))
                .is_none()
        );
    }
}
