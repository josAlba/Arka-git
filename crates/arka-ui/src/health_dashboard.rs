//! F-17.2: lógica de presentación del panel «Salud del repositorio».
//!
//! A partir de los datos reales del contrato (`RepoHealthDto`, el informe de `git fsck` si se
//! ha ejecutado y el estado de `git maintenance`) calcula la puntuación de salud, el estado
//! global, la lista de comprobaciones, las recomendaciones ordenadas por prioridad, el reparto
//! de la barra apilada del almacén y la geometría de la gráfica de evolución del tamaño.
//! Lógica pura: se prueba en nativo y la UI solo pinta.

use arka_contract::{FsckReportDto, MaintenanceStatusDto, RepoHealthDto, RepoSizeSampleDto};

/// Penalización por objetos rotos detectados por `git fsck`.
const BROKEN_PENALTY: u32 = 40;
/// Penalización por basura (`garbage`/`prune-packable`) en el almacén.
const GARBAGE_PENALTY: u32 = 10;
/// Objetos sueltos que cuestan un punto de salud (redondeando hacia arriba).
const LOOSE_PER_POINT: u64 = 25;
const LOOSE_MAX_PENALTY: u32 = 10;
const STALE_POINTS: u32 = 3;
const STALE_MAX_PENALTY: u32 = 15;
const ORPHAN_POINTS: u32 = 5;
const ORPHAN_MAX_PENALTY: u32 = 15;
/// A partir de aquí `git gc --auto` consolidaría los packs.
const PACKS_LIMIT: u32 = 50;
const PACKS_PENALTY: u32 = 5;
/// Mantenimiento disponible pero sin programar.
const UNSCHEDULED_PENALTY: u32 = 1;

/// Estado global del repositorio para la pill de la cabecera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthLevel {
    Healthy,
    Attention,
    Critical,
}

impl HealthLevel {
    /// Sufijo de clase CSS (`ok`, `warn`, `danger`).
    pub fn class(self) -> &'static str {
        match self {
            HealthLevel::Healthy => "ok",
            HealthLevel::Attention => "warn",
            HealthLevel::Critical => "danger",
        }
    }
}

/// Estado de una comprobación de la lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Ok,
    Warn,
    Danger,
    /// Aún no se sabe (p. ej. `git fsck` sin ejecutar en esta sesión).
    Unknown,
}

impl CheckState {
    pub fn class(self) -> &'static str {
        match self {
            CheckState::Ok => "ok",
            CheckState::Warn => "warn",
            CheckState::Danger => "danger",
            CheckState::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckKind {
    Integrity,
    Remotes,
    Worktrees,
    Maintenance,
}

/// Fila de la lista de comprobaciones junto al anillo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Check {
    pub kind: CheckKind,
    pub state: CheckState,
    /// Número de incidencias de esa comprobación (0 si está bien).
    pub count: u64,
}

/// Recomendación concreta, de más a menos prioritaria.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recommendation {
    BrokenObjects(u64),
    StaleBranches(u64),
    OrphanWorktrees(u64),
    Garbage(u64),
    LooseObjects(u64),
    ScheduleMaintenance,
    VerifyIntegrity,
    AllGood,
}

/// Datos de salud combinados.
#[derive(Debug, Clone, Copy)]
pub struct HealthInput<'a> {
    pub health: &'a RepoHealthDto,
    pub fsck: Option<&'a FsckReportDto>,
    pub maintenance: Option<&'a MaintenanceStatusDto>,
}

impl HealthInput<'_> {
    fn broken(&self) -> u64 {
        self.fsck
            .filter(|r| !r.ok)
            .map_or(0, |r| (r.broken.len() + r.errors.len()).max(1) as u64)
    }

    fn garbage(&self) -> u64 {
        self.health.size.garbage_objects + self.health.size.prune_packable
    }

    fn stale(&self) -> u64 {
        self.health.stale_remote_branches.len() as u64
    }

    fn orphans(&self) -> u64 {
        self.health.orphan_worktrees.len() as u64
    }

    fn unscheduled(&self) -> bool {
        self.maintenance.is_some_and(|m| m.supported && !m.enabled)
    }
}

fn capped(value: u64, per: u32, max: u32) -> u32 {
    let points = value.saturating_mul(u64::from(per));
    u32::try_from(points.min(u64::from(max))).unwrap_or(max)
}

/// Puntuación de salud `0..=100`: parte de 100 y resta por cada problema real detectado.
pub fn health_score(input: &HealthInput<'_>) -> u8 {
    let size = &input.health.size;
    let mut penalty = 0u32;
    if input.broken() > 0 {
        penalty += BROKEN_PENALTY;
    }
    if input.garbage() > 0 {
        penalty += GARBAGE_PENALTY;
    }
    let loose_points = size.loose_objects.div_ceil(LOOSE_PER_POINT);
    penalty += capped(loose_points, 1, LOOSE_MAX_PENALTY);
    penalty += capped(input.stale(), STALE_POINTS, STALE_MAX_PENALTY);
    penalty += capped(input.orphans(), ORPHAN_POINTS, ORPHAN_MAX_PENALTY);
    if size.packs >= PACKS_LIMIT {
        penalty += PACKS_PENALTY;
    }
    if input.unscheduled() {
        penalty += UNSCHEDULED_PENALTY;
    }
    u8::try_from(100u32.saturating_sub(penalty)).unwrap_or(0)
}

/// Estado global: crítico con objetos rotos o por debajo de 60; atención por debajo de 90.
pub fn health_level(input: &HealthInput<'_>) -> HealthLevel {
    let score = health_score(input);
    if input.broken() > 0 || score < 60 {
        HealthLevel::Critical
    } else if score < 90 {
        HealthLevel::Attention
    } else {
        HealthLevel::Healthy
    }
}

/// Lista de comprobaciones que acompaña al anillo.
pub fn checks(input: &HealthInput<'_>) -> Vec<Check> {
    let integrity = match input.fsck {
        None => Check {
            kind: CheckKind::Integrity,
            state: CheckState::Unknown,
            count: 0,
        },
        Some(r) if r.ok => Check {
            kind: CheckKind::Integrity,
            state: CheckState::Ok,
            count: 0,
        },
        Some(_) => Check {
            kind: CheckKind::Integrity,
            state: CheckState::Danger,
            count: input.broken(),
        },
    };
    let pending = input.health.size.loose_objects + input.garbage();
    let issues = |kind, count: u64| Check {
        kind,
        state: if count == 0 {
            CheckState::Ok
        } else {
            CheckState::Warn
        },
        count,
    };
    vec![
        integrity,
        issues(CheckKind::Remotes, input.stale()),
        issues(CheckKind::Worktrees, input.orphans()),
        issues(CheckKind::Maintenance, pending),
    ]
}

/// Recomendaciones de más a menos prioritarias; `AllGood` si no queda nada que hacer.
pub fn recommendations(input: &HealthInput<'_>) -> Vec<Recommendation> {
    let mut out = Vec::new();
    let broken = input.broken();
    if broken > 0 {
        out.push(Recommendation::BrokenObjects(broken));
    }
    if input.stale() > 0 {
        out.push(Recommendation::StaleBranches(input.stale()));
    }
    if input.orphans() > 0 {
        out.push(Recommendation::OrphanWorktrees(input.orphans()));
    }
    if input.garbage() > 0 {
        out.push(Recommendation::Garbage(input.garbage()));
    }
    if input.health.size.loose_objects > 0 {
        out.push(Recommendation::LooseObjects(
            input.health.size.loose_objects,
        ));
    }
    if input.unscheduled() {
        out.push(Recommendation::ScheduleMaintenance);
    }
    if input.fsck.is_none() {
        out.push(Recommendation::VerifyIntegrity);
    }
    if out.is_empty() {
        out.push(Recommendation::AllGood);
    }
    out
}

/// Porcentajes `(sueltos, empaquetados)` de la barra apilada. Un tramo con datos nunca baja
/// del 2 % para que siga siendo visible.
pub fn stacked_bar(loose_bytes: u64, pack_bytes: u64) -> (f64, f64) {
    const MIN_VISIBLE: f64 = 2.0;
    let total = loose_bytes.saturating_add(pack_bytes);
    if total == 0 {
        return (0.0, 0.0);
    }
    let mut loose = loose_bytes as f64 * 100.0 / total as f64;
    if loose_bytes > 0 && loose < MIN_VISIBLE {
        loose = MIN_VISIBLE;
    }
    if pack_bytes > 0 && loose > 100.0 - MIN_VISIBLE {
        loose = 100.0 - MIN_VISIBLE;
    }
    (round2(loose), round2(100.0 - loose))
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Radio del anillo de puntuación (unidades del `viewBox` 0..120).
pub const RING_RADIUS: f64 = 52.0;

/// Longitud del trazo del anillo.
pub fn ring_circumference() -> f64 {
    2.0 * std::f64::consts::PI * RING_RADIUS
}

/// `stroke-dashoffset` final para una puntuación `0..=100`.
pub fn ring_offset(score: u8) -> f64 {
    let c = ring_circumference();
    round2(c * (1.0 - f64::from(score.min(100)) / 100.0))
}

/// Frecuencia más alta entre las tareas de `git maintenance`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MaintenanceFrequency {
    Hourly,
    Daily,
    Weekly,
}

/// La frecuencia más alta declarada en las tareas (`hourly` < `daily` < `weekly`).
pub fn maintenance_frequency(status: &MaintenanceStatusDto) -> Option<MaintenanceFrequency> {
    status
        .tasks
        .iter()
        .filter_map(|t| match t.schedule.trim().to_ascii_lowercase().as_str() {
            "hourly" => Some(MaintenanceFrequency::Hourly),
            "daily" => Some(MaintenanceFrequency::Daily),
            "weekly" => Some(MaintenanceFrequency::Weekly),
            _ => None,
        })
        .min()
}

/// Opciones del selector de rango de la gráfica.
pub const RANGE_OPTIONS: [u32; 3] = [7, 30, 90];

/// Días desde 1970-01-01 de una fecha ISO `AAAA-MM-DD` (algoritmo de Howard Hinnant).
pub fn day_number(iso: &str) -> Option<i64> {
    let mut parts = iso.trim().splitn(3, '-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Etiqueta corta `dd/mm` de un día ISO.
pub fn short_day(iso: &str) -> String {
    let mut parts = iso.trim().split('-').skip(1);
    match (parts.next(), parts.next()) {
        (Some(m), Some(d)) => format!("{d}/{m}"),
        _ => iso.to_string(),
    }
}

/// Punto de la gráfica en coordenadas del `viewBox`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartPoint {
    pub x: f64,
    pub y: f64,
    pub day: String,
    pub bytes: u64,
}

/// Geometría lista para pintar de la gráfica de evolución.
#[derive(Debug, Clone, PartialEq)]
pub struct SizeChart {
    pub line: String,
    pub area: String,
    pub points: Vec<ChartPoint>,
    /// `(y, bytes)` de las líneas guía horizontales, de abajo arriba.
    pub y_ticks: Vec<(f64, u64)>,
    /// Variación entre la primera y la última muestra.
    pub delta_bytes: i64,
}

/// Caja de la gráfica en unidades del `viewBox`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartBox {
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

impl Default for ChartBox {
    fn default() -> Self {
        Self {
            width: 600.0,
            height: 200.0,
            left: 56.0,
            right: 12.0,
            top: 12.0,
            bottom: 26.0,
        }
    }
}

/// Paso «bonito» (1, 2, 2.5, 5 × 10ⁿ) para `ticks` divisiones de `span`.
pub fn nice_step(span: f64, ticks: u32) -> f64 {
    if span <= 0.0 || ticks == 0 {
        return 1.0;
    }
    let raw = span / f64::from(ticks);
    let magnitude = 10f64.powf(raw.log10().floor());
    let normalized = raw / magnitude;
    let nice = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 2.5 {
        2.5
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * magnitude
}

/// Gráfica de evolución del tamaño. `None` si hay menos de dos muestras válidas: sin dos
/// puntos no hay evolución que dibujar (la UI muestra un estado vacío, nunca datos inventados).
pub fn size_chart(samples: &[RepoSizeSampleDto], frame: ChartBox) -> Option<SizeChart> {
    let mut valid: Vec<(i64, &RepoSizeSampleDto)> = samples
        .iter()
        .filter_map(|s| day_number(&s.day).map(|n| (n, s)))
        .collect();
    valid.sort_by_key(|(n, _)| *n);
    valid.dedup_by_key(|(n, _)| *n);
    if valid.len() < 2 {
        return None;
    }
    let first_day = valid[0].0;
    let last_day = valid[valid.len() - 1].0;
    let span_days = (last_day - first_day).max(1) as f64;

    let min = valid.iter().map(|(_, s)| s.total_bytes).min().unwrap_or(0) as f64;
    let max = valid.iter().map(|(_, s)| s.total_bytes).max().unwrap_or(0) as f64;
    // Con un tamaño constante se abre un margen del 10 % para que la línea no quede pegada.
    let spread = if max > min {
        max - min
    } else {
        max.max(1.0) * 0.1
    };
    let step = nice_step(spread, 3);
    let lo = ((min - spread * 0.15).max(0.0) / step).floor() * step;
    let mut hi = ((max + spread * 0.15) / step).ceil() * step;
    if hi <= lo {
        hi = lo + step;
    }

    let plot_w = frame.width - frame.left - frame.right;
    let plot_h = frame.height - frame.top - frame.bottom;
    let base = frame.top + plot_h;
    let x_of = |day: i64| frame.left + (day - first_day) as f64 / span_days * plot_w;
    let y_of = |bytes: f64| base - (bytes - lo) / (hi - lo) * plot_h;

    let points: Vec<ChartPoint> = valid
        .iter()
        .map(|(n, s)| ChartPoint {
            x: round2(x_of(*n)),
            y: round2(y_of(s.total_bytes as f64)),
            day: s.day.clone(),
            bytes: s.total_bytes,
        })
        .collect();
    let line = points
        .iter()
        .enumerate()
        .map(|(i, p)| format!("{}{} {}", if i == 0 { 'M' } else { 'L' }, p.x, p.y))
        .collect::<Vec<_>>()
        .join(" ");
    let first = &points[0];
    let last = &points[points.len() - 1];
    let area = format!(
        "{line} L{} {} L{} {} Z",
        last.x,
        round2(base),
        first.x,
        round2(base)
    );

    let mut y_ticks = Vec::new();
    let mut value = lo;
    while value <= hi + step * 0.001 {
        y_ticks.push((round2(y_of(value)), value.round() as u64));
        value += step;
    }

    let delta_bytes = last.bytes as i64 - first.bytes as i64;
    Some(SizeChart {
        line,
        area,
        points,
        y_ticks,
        delta_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{
        FsckFindingDto, FsckFindingKindDto, MaintenanceTaskDto, PrunableWorktreeDto, RepoSizeDto,
        StaleRemoteBranchDto,
    };

    fn health(loose: u64) -> RepoHealthDto {
        RepoHealthDto {
            size: RepoSizeDto {
                loose_objects: loose,
                packed_objects: 268,
                packs: 1,
                loose_size_bytes: 1_700_000,
                pack_size_bytes: 4_600_000,
                total_bytes: 6_300_000,
                ..Default::default()
            },
            remotes: vec!["origin".into()],
            ..Default::default()
        }
    }

    fn maintenance(enabled: bool) -> MaintenanceStatusDto {
        MaintenanceStatusDto {
            supported: true,
            enabled,
            tasks: vec![
                MaintenanceTaskDto {
                    name: "gc".into(),
                    schedule: "weekly".into(),
                },
                MaintenanceTaskDto {
                    name: "prefetch".into(),
                    schedule: "hourly".into(),
                },
            ],
        }
    }

    fn ok_fsck() -> FsckReportDto {
        FsckReportDto {
            ok: true,
            ..Default::default()
        }
    }

    fn broken_fsck() -> FsckReportDto {
        FsckReportDto {
            ok: false,
            broken: vec![FsckFindingDto {
                kind: FsckFindingKindDto::Broken,
                object_type: Some("blob".into()),
                hash: "abc".into(),
                message: None,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn f_17_2_un_repo_limpio_puntua_100_y_esta_sano() {
        let h = health(0);
        let m = maintenance(true);
        let f = ok_fsck();
        let input = HealthInput {
            health: &h,
            fsck: Some(&f),
            maintenance: Some(&m),
        };
        assert_eq!(health_score(&input), 100);
        assert_eq!(health_level(&input), HealthLevel::Healthy);
        assert_eq!(recommendations(&input), vec![Recommendation::AllGood]);
        assert!(checks(&input).iter().all(|c| c.state == CheckState::Ok));
    }

    #[test]
    fn f_17_2_objetos_sueltos_y_mantenimiento_sin_programar_restan_poco() {
        let h = health(17);
        let m = maintenance(false);
        let input = HealthInput {
            health: &h,
            fsck: None,
            maintenance: Some(&m),
        };
        // 17 sueltos → 1 punto; sin programar → 1 punto.
        assert_eq!(health_score(&input), 98);
        assert_eq!(health_level(&input), HealthLevel::Healthy);
        assert_eq!(
            recommendations(&input),
            vec![
                Recommendation::LooseObjects(17),
                Recommendation::ScheduleMaintenance,
                Recommendation::VerifyIntegrity,
            ]
        );
        let list = checks(&input);
        assert_eq!(list[0].state, CheckState::Unknown);
        assert_eq!(list[3].kind, CheckKind::Maintenance);
        assert_eq!(list[3].state, CheckState::Warn);
        assert_eq!(list[3].count, 17);
    }

    #[test]
    fn f_17_2_las_penalizaciones_tienen_tope() {
        let mut h = health(10_000);
        h.stale_remote_branches = (0..20)
            .map(|i| StaleRemoteBranchDto {
                remote: "origin".into(),
                full_name: format!("origin/r{i}"),
                branch: format!("r{i}"),
            })
            .collect();
        h.orphan_worktrees = (0..9)
            .map(|i| PrunableWorktreeDto {
                path: format!("/w{i}"),
                reason: None,
            })
            .collect();
        h.size.garbage_objects = 2;
        h.size.packs = 60;
        let input = HealthInput {
            health: &h,
            fsck: None,
            maintenance: None,
        };
        // 10 + 10 + 15 + 15 + 5 = 55.
        assert_eq!(health_score(&input), 45);
        assert_eq!(health_level(&input), HealthLevel::Critical);
        let recs = recommendations(&input);
        assert_eq!(recs[0], Recommendation::StaleBranches(20));
        assert_eq!(recs[1], Recommendation::OrphanWorktrees(9));
        assert_eq!(recs[2], Recommendation::Garbage(2));
    }

    #[test]
    fn f_17_2_objetos_rotos_son_criticos_y_lo_primero() {
        let h = health(0);
        let f = broken_fsck();
        let input = HealthInput {
            health: &h,
            fsck: Some(&f),
            maintenance: None,
        };
        assert_eq!(health_score(&input), 60);
        assert_eq!(health_level(&input), HealthLevel::Critical);
        assert_eq!(recommendations(&input)[0], Recommendation::BrokenObjects(1));
        assert_eq!(checks(&input)[0].state, CheckState::Danger);
        assert_eq!(checks(&input)[0].count, 1);
    }

    #[test]
    fn f_17_2_atencion_entre_60_y_89() {
        let mut h = health(0);
        h.size.garbage_objects = 1;
        let input = HealthInput {
            health: &h,
            fsck: None,
            maintenance: None,
        };
        assert_eq!(health_score(&input), 90);
        assert_eq!(health_level(&input), HealthLevel::Healthy);
        h.stale_remote_branches.push(StaleRemoteBranchDto {
            remote: "origin".into(),
            full_name: "origin/x".into(),
            branch: "x".into(),
        });
        let input = HealthInput {
            health: &h,
            fsck: None,
            maintenance: None,
        };
        assert_eq!(health_score(&input), 87);
        assert_eq!(health_level(&input), HealthLevel::Attention);
        assert_eq!(HealthLevel::Attention.class(), "warn");
    }

    #[test]
    fn f_17_2_barra_apilada_reparte_y_mantiene_visibles_los_tramos() {
        assert_eq!(stacked_bar(0, 0), (0.0, 0.0));
        assert_eq!(stacked_bar(1_700_000, 4_600_000), (26.98, 73.02));
        assert_eq!(stacked_bar(1, 1_000_000), (2.0, 98.0));
        assert_eq!(stacked_bar(1_000_000, 1), (98.0, 2.0));
        assert_eq!(stacked_bar(5, 0), (100.0, 0.0));
    }

    #[test]
    fn f_17_2_el_anillo_se_vacia_segun_la_puntuacion() {
        assert_eq!(ring_offset(100), 0.0);
        assert_eq!(ring_offset(0), round2(ring_circumference()));
        assert!((ring_offset(50) - ring_circumference() / 2.0).abs() < 0.01);
    }

    #[test]
    fn f_17_2_frecuencia_de_mantenimiento_es_la_mas_alta() {
        assert_eq!(
            maintenance_frequency(&maintenance(true)),
            Some(MaintenanceFrequency::Hourly)
        );
        assert_eq!(
            maintenance_frequency(&MaintenanceStatusDto::default()),
            None
        );
    }

    #[test]
    fn f_17_2_numero_de_dia_y_etiqueta_corta() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(
            day_number("2026-12-08").unwrap() - day_number("2026-12-01").unwrap(),
            7
        );
        assert_eq!(
            day_number("2024-03-01").unwrap() - day_number("2024-02-28").unwrap(),
            2
        );
        assert_eq!(day_number("2026-13-01"), None);
        assert_eq!(day_number("ayer"), None);
        assert_eq!(short_day("2026-12-08"), "08/12");
    }

    #[test]
    fn f_17_2_paso_bonito() {
        assert_eq!(nice_step(1_000.0, 4), 250.0);
        assert_eq!(nice_step(900.0, 3), 500.0);
        assert_eq!(nice_step(0.0, 3), 1.0);
    }

    fn sample(day: &str, bytes: u64) -> RepoSizeSampleDto {
        RepoSizeSampleDto {
            day: day.into(),
            total_bytes: bytes,
            ..Default::default()
        }
    }

    #[test]
    fn f_17_2_sin_dos_muestras_no_hay_grafica() {
        assert_eq!(size_chart(&[], ChartBox::default()), None);
        assert_eq!(
            size_chart(&[sample("2026-12-08", 5)], ChartBox::default()),
            None
        );
        // Duplicados del mismo día cuentan como una sola muestra.
        assert_eq!(
            size_chart(
                &[sample("2026-12-08", 5), sample("2026-12-08", 6)],
                ChartBox::default()
            ),
            None
        );
    }

    #[test]
    fn f_17_2_la_grafica_escala_por_dia_y_valor() {
        let frame = ChartBox::default();
        let chart = size_chart(
            &[
                sample("2026-12-08", 6_300_000),
                sample("2026-12-02", 6_000_000),
                sample("2026-12-05", 6_100_000),
            ],
            frame,
        )
        .unwrap();
        assert_eq!(chart.points.len(), 3);
        assert_eq!(chart.points[0].day, "2026-12-02");
        assert_eq!(chart.points[0].x, frame.left);
        assert_eq!(chart.points[2].x, frame.width - frame.right);
        // El 05/12 está a mitad del eje temporal.
        let mid = frame.left + (frame.width - frame.left - frame.right) / 2.0;
        assert!((chart.points[1].x - mid).abs() < 0.01);
        // Más bytes → más arriba (y menor) y todo dentro del área de dibujo.
        assert!(chart.points[2].y < chart.points[0].y);
        for p in &chart.points {
            assert!(p.y >= frame.top && p.y <= frame.height - frame.bottom);
        }
        assert!(chart.line.starts_with(&format!("M{} ", frame.left)));
        assert!(chart.area.ends_with('Z'));
        assert_eq!(chart.delta_bytes, 300_000);
        assert!(chart.y_ticks.len() >= 2);
        assert!(chart.y_ticks.windows(2).all(|w| w[0].1 < w[1].1));
    }

    #[test]
    fn f_17_2_tamano_constante_no_divide_por_cero() {
        let chart = size_chart(
            &[sample("2026-12-07", 1_000), sample("2026-12-08", 1_000)],
            ChartBox::default(),
        )
        .unwrap();
        assert!(chart.points.iter().all(|p| p.y.is_finite()));
        assert_eq!(chart.points[0].y, chart.points[1].y);
        assert_eq!(chart.delta_bytes, 0);
    }
}
