//! F-34: máquina de estados de «Buscar actualizaciones» (lógica pura, se prueba en nativo).
//!
//! Flujo del wizard: buscar → versión y notas → confirmar → descargar con progreso → reiniciar.
//! Nada se descarga sin pasar por la confirmación y nada se reinicia sin pulsar «Reiniciar».

use arka_contract::{UpdateCheckDto, UpdateProgressDto, UpdateUnsupportedReason};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    NotConfigured,
    Unsupported(UpdateUnsupportedReason),
    UpToDate,
    /// Paso 1 del wizard: versión nueva y notas.
    Available(Release),
    /// Paso 2: resumen y confirmación («Descargar e instalar»).
    Confirming(Release),
    /// Paso 3: descarga y verificación de la firma.
    Downloading {
        release: Release,
        progress: Option<UpdateProgressDto>,
    },
    /// Paso 4: lista; falta reiniciar.
    Ready(Release),
    Restarting(Release),
    Failed {
        message: String,
        /// Release que se intentaba instalar (para «Reintentar»), si la hay.
        release: Option<Release>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub current: String,
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateEvent {
    CheckStarted,
    Checked(UpdateCheckDto),
    CheckFailed(String),
    /// «Continuar» en el paso de la versión.
    Review,
    /// «Descargar e instalar» en el resumen.
    Confirm,
    /// «Atrás» desde el resumen.
    Back,
    /// Cerrar el wizard sin instalar.
    Dismiss,
    Progress(UpdateProgressDto),
    Installed,
    InstallFailed(String),
    Restart,
    /// No se pudo reiniciar (p. ej. hay operaciones en curso).
    RestartFailed,
}

impl UpdatePhase {
    /// ¿Hay una operación en curso que no se puede interrumpir (ni cerrar el wizard)?
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading { .. } | Self::Restarting(_)
        )
    }

    /// ¿Se muestra el wizard (pasos 1–4)?
    pub fn wizard_step(&self) -> Option<usize> {
        match self {
            Self::Available(_) => Some(0),
            Self::Confirming(_) => Some(1),
            Self::Downloading { .. } => Some(2),
            Self::Ready(_) | Self::Restarting(_) => Some(3),
            Self::Failed {
                release: Some(_), ..
            } => Some(2),
            _ => None,
        }
    }

    pub fn release(&self) -> Option<&Release> {
        match self {
            Self::Available(r) | Self::Confirming(r) | Self::Ready(r) | Self::Restarting(r) => {
                Some(r)
            }
            Self::Downloading { release, .. } => Some(release),
            Self::Failed { release, .. } => release.as_ref(),
            _ => None,
        }
    }

    /// Transición pura. Los eventos que no aplican al estado actual se ignoran.
    pub fn next(self, event: UpdateEvent) -> Self {
        use UpdateEvent as E;
        match (self, event) {
            // Mientras se descarga o reinicia no se vuelve a buscar.
            (s, E::CheckStarted) if s.is_busy() => s,
            (_, E::CheckStarted) => Self::Checking,
            (Self::Checking, E::Checked(dto)) => from_check(dto),
            (Self::Checking, E::CheckFailed(message)) => Self::Failed {
                message,
                release: None,
            },
            (Self::Available(r), E::Review) => Self::Confirming(r),
            (Self::Confirming(r), E::Back) => Self::Available(r),
            (Self::Confirming(r), E::Confirm)
            | (
                Self::Failed {
                    release: Some(r), ..
                },
                E::Confirm,
            ) => Self::Downloading {
                release: r,
                progress: None,
            },
            (Self::Downloading { release, .. }, E::Progress(p)) => Self::Downloading {
                release,
                progress: Some(p),
            },
            (Self::Downloading { release, .. }, E::Installed) => Self::Ready(release),
            (Self::Downloading { release, .. }, E::InstallFailed(message)) => Self::Failed {
                message,
                release: Some(release),
            },
            (Self::Ready(r), E::Restart) => Self::Restarting(r),
            // Si el reinicio falla, la actualización sigue preparada: se puede volver a intentar.
            (Self::Restarting(r), E::RestartFailed) => Self::Ready(r),
            // Cerrar el wizard antes de instalar vuelve a reposo (se puede volver a buscar). Una
            // actualización ya instalada no se olvida: sigue ofreciendo «Reiniciar».
            (Self::Available(_) | Self::Confirming(_) | Self::Failed { .. }, E::Dismiss) => {
                Self::Idle
            }
            (s, _) => s,
        }
    }
}

fn from_check(dto: UpdateCheckDto) -> UpdatePhase {
    match dto {
        UpdateCheckDto::NotConfigured { .. } => UpdatePhase::NotConfigured,
        UpdateCheckDto::Unsupported { reason, .. } => UpdatePhase::Unsupported(reason),
        UpdateCheckDto::UpToDate { .. } => UpdatePhase::UpToDate,
        UpdateCheckDto::Available {
            current,
            version,
            notes,
            date,
        } => UpdatePhase::Available(Release {
            current,
            version,
            notes,
            date,
        }),
    }
}

/// Texto del progreso: «12,3 MB de 40,0 MB» o solo lo descargado si no hay total.
pub fn progress_text(p: &UpdateProgressDto) -> String {
    let mb = |b: u64| format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)).replace('.', ",");
    match p.total {
        Some(total) => format!("{} / {}", mb(p.downloaded), mb(total)),
        None => mb(p.downloaded),
    }
}

/// Ancho de la barra (0–100) para el estilo `width: N%`.
pub fn progress_width(p: Option<&UpdateProgressDto>) -> u8 {
    p.and_then(|p| p.percent).unwrap_or(0).min(100)
}

/// F-34.5: al arrancar solo se avisa si hay una versión nueva; el resto se calla.
pub fn startup_notice(dto: &UpdateCheckDto) -> Option<String> {
    match dto {
        UpdateCheckDto::Available { version, .. } => Some(version.clone()),
        _ => None,
    }
}

/// Fragmento de streaming de `updates.install` → progreso (se ignoran líneas que no lo son).
pub fn parse_progress(chunk: &str) -> Option<UpdateProgressDto> {
    progress_json::progress(chunk)
}

/// Lectura mínima del JSON de progreso sin arrastrar `serde_json` a la UI.
mod progress_json {
    use arka_contract::UpdateProgressDto;

    fn field(chunk: &str, name: &str) -> Option<u64> {
        let key = format!("\"{name}\":");
        let start = chunk.find(&key)? + key.len();
        let digits: String = chunk[start..]
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    }

    pub fn progress(chunk: &str) -> Option<UpdateProgressDto> {
        let chunk = chunk.trim();
        if !chunk.starts_with('{') {
            return None;
        }
        Some(UpdateProgressDto {
            downloaded: field(chunk, "downloaded")?,
            total: field(chunk, "total"),
            percent: field(chunk, "percent").and_then(|p| u8::try_from(p.min(100)).ok()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn available() -> UpdateCheckDto {
        UpdateCheckDto::Available {
            current: "0.12.0".into(),
            version: "0.13.0".into(),
            notes: Some("- Nuevo".into()),
            date: None,
        }
    }

    fn release() -> Release {
        Release {
            current: "0.12.0".into(),
            version: "0.13.0".into(),
            notes: Some("- Nuevo".into()),
            date: None,
        }
    }

    fn checked(dto: UpdateCheckDto) -> UpdatePhase {
        UpdatePhase::Idle
            .next(UpdateEvent::CheckStarted)
            .next(UpdateEvent::Checked(dto))
    }

    #[test]
    fn f_34_1_buscar_lleva_al_resultado_correspondiente() {
        assert_eq!(
            UpdatePhase::Idle.next(UpdateEvent::CheckStarted),
            UpdatePhase::Checking
        );
        assert_eq!(
            checked(UpdateCheckDto::NotConfigured {
                current: "0.12.0".into()
            }),
            UpdatePhase::NotConfigured
        );
        assert_eq!(
            checked(UpdateCheckDto::UpToDate {
                current: "0.12.0".into()
            }),
            UpdatePhase::UpToDate
        );
        assert_eq!(
            checked(UpdateCheckDto::Unsupported {
                current: "0.12.0".into(),
                reason: UpdateUnsupportedReason::PackageManager
            }),
            UpdatePhase::Unsupported(UpdateUnsupportedReason::PackageManager)
        );
        assert_eq!(checked(available()), UpdatePhase::Available(release()));
        assert_eq!(
            UpdatePhase::Checking.next(UpdateEvent::CheckFailed("sin red".into())),
            UpdatePhase::Failed {
                message: "sin red".into(),
                release: None
            }
        );
    }

    #[test]
    fn f_34_2_no_se_descarga_sin_pasar_por_la_confirmacion() {
        let found = checked(available());
        assert_eq!(found.wizard_step(), Some(0));
        assert_eq!(
            found.clone().next(UpdateEvent::Confirm),
            found,
            "desde la versión no se instala directamente"
        );
        let review = found.next(UpdateEvent::Review);
        assert_eq!(review, UpdatePhase::Confirming(release()));
        assert_eq!(review.wizard_step(), Some(1));
        assert_eq!(
            review.clone().next(UpdateEvent::Back),
            UpdatePhase::Available(release())
        );
        let downloading = review.next(UpdateEvent::Confirm);
        assert_eq!(
            downloading,
            UpdatePhase::Downloading {
                release: release(),
                progress: None
            }
        );
        assert!(downloading.is_busy());
    }

    #[test]
    fn f_34_2_progreso_instalacion_y_reinicio() {
        let p = UpdateProgressDto {
            downloaded: 5,
            total: Some(10),
            percent: Some(50),
        };
        let s = UpdatePhase::Confirming(release())
            .next(UpdateEvent::Confirm)
            .next(UpdateEvent::Progress(p));
        assert_eq!(
            s,
            UpdatePhase::Downloading {
                release: release(),
                progress: Some(p)
            }
        );
        assert_eq!(
            s.clone().next(UpdateEvent::CheckStarted),
            s,
            "no se busca durante la descarga"
        );
        assert_eq!(s.clone().next(UpdateEvent::Dismiss), s, "ni se cierra");
        let ready = s.next(UpdateEvent::Installed);
        assert_eq!(ready, UpdatePhase::Ready(release()));
        assert_eq!(ready.wizard_step(), Some(3));
        let restarting = ready.next(UpdateEvent::Restart);
        assert_eq!(restarting, UpdatePhase::Restarting(release()));
        assert!(restarting.is_busy());
        assert_eq!(restarting.wizard_step(), Some(3));
        assert_eq!(
            restarting.next(UpdateEvent::RestartFailed),
            UpdatePhase::Ready(release()),
            "con operaciones en curso no se reinicia, pero se puede volver a intentar"
        );
    }

    #[test]
    fn f_34_2_un_fallo_de_firma_permite_reintentar_o_cerrar() {
        let failed = UpdatePhase::Confirming(release())
            .next(UpdateEvent::Confirm)
            .next(UpdateEvent::InstallFailed("La firma no es válida".into()));
        assert_eq!(
            failed,
            UpdatePhase::Failed {
                message: "La firma no es válida".into(),
                release: Some(release())
            }
        );
        assert_eq!(failed.release(), Some(&release()));
        assert!(matches!(
            failed.clone().next(UpdateEvent::Confirm),
            UpdatePhase::Downloading { .. }
        ));
        assert_eq!(failed.next(UpdateEvent::Dismiss), UpdatePhase::Idle);
        assert_eq!(
            UpdatePhase::Ready(release()).next(UpdateEvent::Dismiss),
            UpdatePhase::Ready(release()),
            "una actualización instalada no se olvida al cerrar"
        );
    }

    #[test]
    fn f_34_2_textos_y_ancho_del_progreso() {
        let p = UpdateProgressDto {
            downloaded: 3 * 1024 * 1024 / 2,
            total: Some(40 * 1024 * 1024),
            percent: Some(3),
        };
        assert_eq!(progress_text(&p), "1,5 MB / 40,0 MB");
        assert_eq!(
            progress_text(&UpdateProgressDto {
                downloaded: 1024 * 1024,
                total: None,
                percent: None
            }),
            "1,0 MB"
        );
        assert_eq!(progress_width(Some(&p)), 3);
        assert_eq!(progress_width(None), 0);
    }

    #[test]
    fn f_34_2_lee_el_progreso_del_streaming() {
        assert_eq!(
            parse_progress(r#"{"downloaded":10,"total":100,"percent":10}"#),
            Some(UpdateProgressDto {
                downloaded: 10,
                total: Some(100),
                percent: Some(10)
            })
        );
        assert_eq!(
            parse_progress(r#"{"downloaded":7}"#),
            Some(UpdateProgressDto {
                downloaded: 7,
                total: None,
                percent: None
            })
        );
        assert_eq!(parse_progress("Descargando…"), None);
    }

    #[test]
    fn f_34_5_al_arrancar_solo_avisa_si_hay_version_nueva() {
        assert_eq!(startup_notice(&available()), Some("0.13.0".into()));
        assert_eq!(
            startup_notice(&UpdateCheckDto::NotConfigured {
                current: "0.12.0".into()
            }),
            None
        );
        assert_eq!(
            startup_notice(&UpdateCheckDto::UpToDate {
                current: "0.12.0".into()
            }),
            None
        );
    }
}
