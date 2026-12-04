//! Unidad de disco con espacio libre (F-16.7).

/// Umbral de «poco espacio»: por debajo de 5 GB se avisa, pero no se bloquea la creación.
pub const LOW_SPACE_THRESHOLD_BYTES: u64 = 5 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub name: String,
    pub mount_point: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

impl Volume {
    /// ¿Queda menos de 5 GB libres? Solo genera un aviso en la UI.
    pub fn is_low_space(&self) -> bool {
        self.available_bytes < LOW_SPACE_THRESHOLD_BYTES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(available_bytes: u64) -> Volume {
        Volume {
            name: "Externo".into(),
            mount_point: "/Volumes/Externo".into(),
            total_bytes: 2_000_000_000_000,
            available_bytes,
        }
    }

    #[test]
    fn f_16_7_avisa_solo_por_debajo_de_cinco_gb() {
        assert!(volume(LOW_SPACE_THRESHOLD_BYTES - 1).is_low_space());
        assert!(volume(0).is_low_space());
        assert!(
            !volume(LOW_SPACE_THRESHOLD_BYTES).is_low_space(),
            "exactamente 5 GB ya no es poco espacio"
        );
        assert!(!volume(LOW_SPACE_THRESHOLD_BYTES * 20).is_low_space());
    }
}
