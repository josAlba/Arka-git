//! Progreso de la descarga de una actualización (F-34.2).
//!
//! El plugin entrega trozos de bytes; la UI solo necesita lo descargado y el porcentaje, y no
//! conviene inundar el IPC con un mensaje por trozo: se informa cuando sube el porcentaje o, sin
//! tamaño total, cada [`UNKNOWN_TOTAL_STEP`] bytes.

use arka_contract::UpdateProgressDto;

/// Sin `Content-Length` se informa cada 512 KiB.
pub const UNKNOWN_TOTAL_STEP: u64 = 512 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DownloadProgress {
    downloaded: u64,
    total: Option<u64>,
    last_reported: Option<UpdateProgressDto>,
}

impl DownloadProgress {
    pub fn new() -> Self {
        Self::default()
    }

    /// Suma un trozo y devuelve el progreso si merece la pena informarlo.
    pub fn advance(&mut self, chunk: u64, total: Option<u64>) -> Option<UpdateProgressDto> {
        self.downloaded = self.downloaded.saturating_add(chunk);
        if let Some(total) = total.filter(|t| *t > 0) {
            self.total = Some(total);
        }
        let now = self.snapshot();
        let report = match self.last_reported {
            None => true,
            Some(last) => match (last.percent, now.percent) {
                (Some(before), Some(after)) => after > before,
                _ => now.downloaded >= last.downloaded.saturating_add(UNKNOWN_TOTAL_STEP),
            },
        };
        report.then(|| {
            self.last_reported = Some(now);
            now
        })
    }

    /// Estado final (100 % si se conocía el total) para cerrar la barra al terminar.
    pub fn finish(&mut self) -> UpdateProgressDto {
        if let Some(total) = self.total {
            self.downloaded = self.downloaded.max(total);
        }
        let now = self.snapshot();
        self.last_reported = Some(now);
        now
    }

    pub fn snapshot(&self) -> UpdateProgressDto {
        let percent = self.total.map(|total| {
            let pct = self.downloaded.min(total).saturating_mul(100) / total;
            u8::try_from(pct).unwrap_or(100)
        });
        UpdateProgressDto {
            downloaded: self.downloaded,
            total: self.total,
            percent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_34_2_acumula_bytes_y_calcula_el_porcentaje() {
        let mut p = DownloadProgress::new();
        let first = p.advance(250, Some(1000)).unwrap();
        assert_eq!(
            first,
            UpdateProgressDto {
                downloaded: 250,
                total: Some(1000),
                percent: Some(25)
            }
        );
        assert_eq!(p.advance(500, Some(1000)).unwrap().percent, Some(75));
        assert_eq!(p.snapshot().downloaded, 750);
    }

    #[test]
    fn f_34_2_solo_informa_cuando_sube_el_porcentaje() {
        let mut p = DownloadProgress::new();
        assert!(
            p.advance(1, Some(10_000)).is_some(),
            "el primer trozo siempre"
        );
        assert!(p.advance(1, Some(10_000)).is_none(), "sigue en 0 %");
        let reported: Vec<_> = (0..200)
            .filter_map(|_| p.advance(50, Some(10_000)))
            .collect();
        assert_eq!(reported.len(), 100, "una vez por punto porcentual");
        assert_eq!(reported.last().unwrap().percent, Some(100));
    }

    #[test]
    fn f_34_2_sin_tamano_total_informa_por_bloques() {
        let mut p = DownloadProgress::new();
        assert_eq!(p.advance(10, None).unwrap().percent, None);
        assert!(p.advance(UNKNOWN_TOTAL_STEP - 20, None).is_none());
        assert!(p.advance(19, None).is_none(), "aún no ha pasado un bloque");
        assert!(p.advance(1, None).is_some());
    }

    #[test]
    fn f_34_2_nunca_pasa_del_cien_y_cierra_al_terminar() {
        let mut p = DownloadProgress::new();
        p.advance(1500, Some(1000));
        assert_eq!(p.snapshot().percent, Some(100));
        let mut q = DownloadProgress::new();
        q.advance(990, Some(1000));
        assert_eq!(q.finish().percent, Some(100));
        assert_eq!(DownloadProgress::new().finish().percent, None);
    }
}
