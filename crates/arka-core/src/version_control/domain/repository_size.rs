//! Value object `RepositorySize` (F-17.1): salida de `git count-objects -v` y ahorro logrado.

use crate::shared::{AppResult, DomainError};

const INVALID: &str = "maintenance.invalid-count-objects";

/// Tamaño del repositorio tal y como lo reporta `git count-objects -v` (unidades en KiB).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RepositorySize {
    pub loose_objects: u64,
    pub loose_size_kib: u64,
    pub in_pack: u64,
    pub packs: u32,
    pub pack_size_kib: u64,
    pub prune_packable: u64,
    pub garbage: u64,
    pub garbage_size_kib: u64,
}

/// Bytes liberados por una optimización y porcentaje entero redondeado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeSavings {
    pub bytes: u64,
    pub percent: u32,
}

fn invalid(value: &str) -> DomainError {
    DomainError::new(
        INVALID,
        format!("No se pudo leer la salida de git count-objects: {value}"),
    )
}

fn number<T: std::str::FromStr>(value: &str) -> AppResult<T> {
    value.parse().map_err(|_| invalid(value))
}

impl RepositorySize {
    /// Interpreta la salida de `git count-objects -v`. Las claves desconocidas se ignoran y las
    /// ausentes valen 0 (un repositorio vacío no tiene packs).
    pub fn parse(output: &str) -> AppResult<Self> {
        let mut size = Self::default();
        for line in output.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "count" => size.loose_objects = number(value)?,
                "size" => size.loose_size_kib = number(value)?,
                "in-pack" => size.in_pack = number(value)?,
                "packs" => size.packs = number(value)?,
                "size-pack" => size.pack_size_kib = number(value)?,
                "prune-packable" => size.prune_packable = number(value)?,
                "garbage" => size.garbage = number(value)?,
                "size-garbage" => size.garbage_size_kib = number(value)?,
                _ => {}
            }
        }
        Ok(size)
    }

    /// Bytes totales: `size + size-pack` (ambos en KiB según la especificación de git).
    pub fn total_bytes(&self) -> u64 {
        self.loose_size_kib
            .saturating_add(self.pack_size_kib)
            .saturating_mul(1024)
    }

    /// Ahorro frente a un total anterior en bytes. Nunca divide por cero ni supera el 100 %.
    pub fn savings_from(&self, before_bytes: u64) -> SizeSavings {
        let after = self.total_bytes();
        if before_bytes == 0 {
            return SizeSavings {
                bytes: 0,
                percent: 0,
            };
        }
        let bytes = before_bytes.saturating_sub(after).min(before_bytes);
        let percent = ((u128::from(bytes) * 100 + u128::from(before_bytes) / 2)
            / u128::from(before_bytes)) as u32;
        SizeSavings {
            bytes,
            percent: percent.min(100),
        }
    }

    /// Ahorro frente a otra medición (el resultado del Gherkin: `120 MB → 84 MB (−30 %)`).
    pub fn savings_compared_to(&self, before: &Self) -> SizeSavings {
        self.savings_from(before.total_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = "count: 12\nsize: 8\nin-pack: 40\npacks: 3\nsize-pack: 2048\nprune-packable: 2\ngarbage: 1\nsize-garbage: 4\n";

    #[test]
    fn f_17_1_interpreta_la_salida_real_de_count_objects() {
        let size = RepositorySize::parse(REAL).unwrap();
        assert_eq!(
            size,
            RepositorySize {
                loose_objects: 12,
                loose_size_kib: 8,
                in_pack: 40,
                packs: 3,
                pack_size_kib: 2048,
                prune_packable: 2,
                garbage: 1,
                garbage_size_kib: 4,
            }
        );
        assert_eq!(size.total_bytes(), 2056 * 1024);
    }

    #[test]
    fn f_17_1_repo_vacio_sin_packs_es_tamano_cero() {
        let output = "count: 0\nsize: 0\nin-pack: 0\npacks: 0\nsize-pack: 0\nprune-packable: 0\ngarbage: 0\nsize-garbage: 0\n";
        let size = RepositorySize::parse(output).unwrap();
        assert_eq!(size, RepositorySize::default());
        assert_eq!(size.total_bytes(), 0);
        assert_eq!(
            size.savings_from(0),
            SizeSavings {
                bytes: 0,
                percent: 0
            }
        );
    }

    #[test]
    fn f_17_1_sin_packs_y_sin_size_garbage_no_falla() {
        let size = RepositorySize::parse("count: 4\nsize: 1\nin-pack: 0\n").unwrap();
        assert_eq!(size.packs, 0);
        assert_eq!(size.garbage_size_kib, 0);
        assert_eq!(size.total_bytes(), 1024);
    }

    #[test]
    fn f_17_1_calcula_el_ahorro_del_gherkin() {
        // 120 MB → 84 MB: 36 MB menos = 30 %.
        let before = RepositorySize {
            loose_size_kib: 120 * 1024,
            ..Default::default()
        };
        let after = RepositorySize {
            pack_size_kib: 84 * 1024,
            ..Default::default()
        };
        let savings = after.savings_compared_to(&before);
        assert_eq!(savings.bytes, 36 * 1024 * 1024);
        assert_eq!(savings.percent, 30);
        assert_eq!(after.savings_from(before.total_bytes()), savings);
    }

    #[test]
    fn f_17_1_el_ahorro_no_es_negativo_si_el_repo_crece() {
        let savings = RepositorySize {
            pack_size_kib: 200,
            ..Default::default()
        }
        .savings_from(100 * 1024);
        assert_eq!(
            savings,
            SizeSavings {
                bytes: 0,
                percent: 0
            }
        );
    }

    #[test]
    fn f_17_1_el_porcentaje_se_redondea_y_se_limita_al_100() {
        let savings = RepositorySize {
            loose_size_kib: 2,
            ..Default::default()
        }
        .savings_from(3 * 1024);
        assert_eq!(savings.percent, 33);
        assert_eq!(RepositorySize::default().savings_from(1024).percent, 100);
    }

    #[test]
    fn f_17_1_rechaza_valores_no_numericos() {
        let e = RepositorySize::parse("count: muchos\n").unwrap_err();
        assert_eq!(e.code, INVALID);
        assert!(RepositorySize::parse("size: -1\n").is_err());
        assert!(RepositorySize::parse("packs: 999999999999999999999\n").is_err());
    }
}
