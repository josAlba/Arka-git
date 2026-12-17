//! F-21.4 / F-21.33: lógica pura de las vistas «Mapa» e «Historia» de la pestaña Memoria.
//!
//! - **Mapa**: treemap de módulos (`ModuleMapDto`) agrupado por crate o carpeta de primer nivel.
//!   El área de cada bloque es proporcional a sus símbolos y el color indica su salud
//!   (funciones sin test, riesgos de la IA y aristas ambiguas). Las dependencias se dibujan
//!   como flechas: las del módulo enfocado y, sin foco, solo las más fuertes.
//! - **Progreso**: barra por fase del indexador a partir de `MemoryStatusDto`.
//! - **Revisión de commits**: validación del número de commits del asistente.
//!
//! Todo se prueba en nativo; la UI solo pinta lo que devuelven estas funciones.

use std::collections::HashMap;

use arka_contract::{MemoryPhaseDto, MemoryStatusDto, ModuleMapDto, ModuleNodeDto};

/// Ancho del mundo del mapa (unidades del `viewBox` y base de los porcentajes).
pub const WIDTH: f64 = 1000.0;
/// Alto del mundo del mapa.
pub const HEIGHT: f64 = 620.0;
/// Separación entre grupos.
const GROUP_GAP: f64 = 6.0;
/// Alto de la cabecera de un grupo (su nombre).
pub const GROUP_HEADER: f64 = 30.0;
/// Margen interior de un grupo.
const GROUP_PAD: f64 = 3.0;
/// Separación entre bloques de un mismo grupo.
const MODULE_GAP: f64 = 3.0;
/// Flechas que se ven sin ningún módulo enfocado (las más fuertes).
pub const AMBIENT_LINKS: usize = 6;

/// Rectángulo en coordenadas del mundo.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn area(self) -> f64 {
        self.w * self.h
    }

    pub fn center(self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Encoge el rectángulo `d` por cada lado (sin bajar de cero).
    pub fn inset(self, d: f64) -> Self {
        let dx = d.min(self.w / 2.0);
        let dy = d.min(self.h / 2.0);
        Self::new(
            self.x + dx,
            self.y + dy,
            self.w - 2.0 * dx,
            self.h - 2.0 * dy,
        )
    }

    /// Estilo CSS que coloca el rectángulo en porcentajes del mundo.
    pub fn style(self) -> String {
        format!(
            "left: {:.3}%; top: {:.3}%; width: {:.3}%; height: {:.3}%",
            self.x / WIDTH * 100.0,
            self.y / HEIGHT * 100.0,
            self.w / WIDTH * 100.0,
            self.h / HEIGHT * 100.0
        )
    }
}

/// Peor relación de aspecto de una fila del treemap squarified.
fn worst(row: &[f64], side: f64) -> f64 {
    let sum: f64 = row.iter().sum();
    if sum <= 0.0 || side <= 0.0 {
        return f64::INFINITY;
    }
    let max = row.iter().copied().fold(f64::MIN, f64::max);
    let min = row.iter().copied().fold(f64::MAX, f64::min);
    let s2 = sum * sum;
    let w2 = side * side;
    (w2 * max / s2).max(s2 / (w2 * min))
}

/// Coloca una fila de áreas pegada al lado corto de `free` y devuelve lo que queda libre.
fn lay_row(areas: &[(usize, f64)], free: Rect, out: &mut [Rect]) -> Rect {
    let sum: f64 = areas.iter().map(|(_, a)| a).sum();
    if free.w >= free.h {
        // Columna a la izquierda.
        let width = if free.h > 0.0 { sum / free.h } else { 0.0 };
        let mut y = free.y;
        for &(i, a) in areas {
            let h = if width > 0.0 { a / width } else { 0.0 };
            out[i] = Rect::new(free.x, y, width, h);
            y += h;
        }
        Rect::new(free.x + width, free.y, (free.w - width).max(0.0), free.h)
    } else {
        // Fila arriba.
        let height = if free.w > 0.0 { sum / free.w } else { 0.0 };
        let mut x = free.x;
        for &(i, a) in areas {
            let w = if height > 0.0 { a / height } else { 0.0 };
            out[i] = Rect::new(x, free.y, w, height);
            x += w;
        }
        Rect::new(free.x, free.y + height, free.w, (free.h - height).max(0.0))
    }
}

/// Treemap *squarified* (Bruls et al.): reparte `rect` en rectángulos de área proporcional a
/// `weights`, con relaciones de aspecto cercanas a 1. Devuelve un rectángulo por peso, en el
/// mismo orden. Los pesos no positivos reciben un rectángulo vacío.
pub fn squarify(weights: &[f64], rect: Rect) -> Vec<Rect> {
    let n = weights.len();
    let mut out = vec![Rect::new(rect.x, rect.y, 0.0, 0.0); n];
    let valid = |w: f64| w.is_finite() && w > 0.0;
    let total: f64 = weights.iter().copied().filter(|w| valid(*w)).sum();
    if total <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
        return out;
    }
    let scale = rect.area() / total;
    let mut order: Vec<usize> = (0..n).filter(|&i| valid(weights[i])).collect();
    order.sort_by(|&a, &b| weights[b].total_cmp(&weights[a]).then(a.cmp(&b)));
    let items: Vec<(usize, f64)> = order.iter().map(|&i| (i, weights[i] * scale)).collect();

    let mut free = rect;
    let mut row: Vec<(usize, f64)> = Vec::new();
    for item in items {
        let side = free.w.min(free.h);
        let current: Vec<f64> = row.iter().map(|(_, a)| *a).collect();
        let mut with: Vec<f64> = current.clone();
        with.push(item.1);
        if row.is_empty() || worst(&with, side) <= worst(&current, side) {
            row.push(item);
        } else {
            free = lay_row(&row, free, &mut out);
            row.clear();
            row.push(item);
        }
    }
    if !row.is_empty() {
        lay_row(&row, free, &mut out);
    }
    out
}

/// Grupo (crate o carpeta de primer nivel) del mapa.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupBox {
    pub name: String,
    pub rect: Rect,
    /// Cabe el nombre del grupo encima de sus bloques.
    pub header: bool,
    /// Índices (en `ModuleMapDto::modules`) de sus módulos, del más grande al más pequeño.
    pub modules: Vec<usize>,
}

/// Disposición completa del mapa.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapLayout {
    pub groups: Vec<GroupBox>,
    /// Un rectángulo por módulo, con el mismo índice que `ModuleMapDto::modules`.
    pub modules: Vec<Rect>,
}

impl MapLayout {
    /// Módulos en el orden de lectura (grupo a grupo, del más grande al más pequeño): es el
    /// orden del foco con el teclado.
    pub fn reading_order(&self) -> Vec<usize> {
        self.groups
            .iter()
            .flat_map(|g| g.modules.iter().copied())
            .collect()
    }
}

/// Peso de un módulo en el treemap: sus símbolos (un módulo vacío sigue siendo visible).
fn module_weight(m: &ModuleNodeDto) -> f64 {
    f64::from(m.symbols.max(1))
}

/// F-21.4: treemap de módulos agrupado por `group`.
pub fn layout(map: &ModuleMapDto) -> MapLayout {
    let mut names: Vec<String> = Vec::new();
    let mut members: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, m) in map.modules.iter().enumerate() {
        let key = if m.group.trim().is_empty() {
            m.label.clone()
        } else {
            m.group.clone()
        };
        if !members.contains_key(&key) {
            names.push(key.clone());
        }
        members.entry(key).or_default().push(i);
    }
    let weights: Vec<f64> = names
        .iter()
        .map(|g| {
            members[g]
                .iter()
                .map(|&i| module_weight(&map.modules[i]))
                .sum()
        })
        .collect();
    let world = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
    let group_rects = squarify(&weights, world);

    let mut modules = vec![Rect::default(); map.modules.len()];
    let mut groups = Vec::with_capacity(names.len());
    for (g, name) in names.into_iter().enumerate() {
        let rect = group_rects[g].inset(GROUP_GAP / 2.0);
        let header = rect.h >= GROUP_HEADER * 2.5 && rect.w >= 80.0;
        let body = if header {
            Rect::new(
                rect.x + GROUP_PAD,
                rect.y + GROUP_HEADER,
                (rect.w - 2.0 * GROUP_PAD).max(0.0),
                (rect.h - GROUP_HEADER - GROUP_PAD).max(0.0),
            )
        } else {
            rect.inset(GROUP_PAD)
        };
        let mut ids = members.remove(&name).unwrap_or_default();
        let w: Vec<f64> = ids
            .iter()
            .map(|&i| module_weight(&map.modules[i]))
            .collect();
        let rects = squarify(&w, body);
        for (k, &i) in ids.iter().enumerate() {
            modules[i] = rects[k].inset(MODULE_GAP / 2.0);
        }
        ids.sort_by(|&a, &b| {
            module_weight(&map.modules[b])
                .total_cmp(&module_weight(&map.modules[a]))
                .then(a.cmp(&b))
        });
        groups.push(GroupBox {
            name,
            rect,
            header,
            modules: ids,
        });
    }
    MapLayout { groups, modules }
}

/// F-21.4: salud de un módulo, de mejor a peor. Decide el color del bloque y de sus chips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Health {
    Good,
    Fair,
    Weak,
    Risky,
    /// Sin símbolos ni riesgos: no hay con qué juzgarlo.
    Unknown,
}

impl Health {
    /// Orden de la leyenda.
    pub const LEGEND: [Health; 5] = [
        Health::Good,
        Health::Fair,
        Health::Weak,
        Health::Risky,
        Health::Unknown,
    ];

    /// Clase CSS (sufijo de `mm-h-*`).
    pub fn class(self) -> &'static str {
        match self {
            Health::Good => "good",
            Health::Fair => "fair",
            Health::Weak => "weak",
            Health::Risky => "risky",
            Health::Unknown => "unknown",
        }
    }
}

fn ratio(part: u32, whole: u32) -> f64 {
    if whole == 0 {
        0.0
    } else {
        (f64::from(part) / f64::from(whole)).min(1.0)
    }
}

/// Proporción de funciones sin test del módulo (0..=1).
pub fn untested_ratio(m: &ModuleNodeDto) -> f64 {
    ratio(m.untested, m.symbols)
}

/// F-21.4: salud de un módulo. Lo más grave manda: riesgos de la IA, luego funciones sin
/// test y, por último, aristas ambiguas.
pub fn health(m: &ModuleNodeDto) -> Health {
    if m.symbols == 0 && m.risks == 0 {
        return Health::Unknown;
    }
    let untested = untested_ratio(m);
    let ambiguous = ratio(m.ambiguous, m.symbols);
    if m.risks >= 3 || untested >= 0.75 {
        Health::Risky
    } else if m.risks >= 1 || untested >= 0.5 || ambiguous >= 0.25 {
        Health::Weak
    } else if untested >= 0.2 || ambiguous >= 0.1 {
        Health::Fair
    } else {
        Health::Good
    }
}

/// Filtro del mapa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapFilter {
    All,
    /// Módulos con riesgos señalados por la IA.
    Risks,
    /// Módulos con código y sin ningún test.
    Untested,
}

impl MapFilter {
    pub const ALL: [MapFilter; 3] = [MapFilter::All, MapFilter::Risks, MapFilter::Untested];
}

/// F-21.4: ¿el módulo pasa el filtro? Los que no, se atenúan (no desaparecen).
pub fn matches(m: &ModuleNodeDto, filter: MapFilter) -> bool {
    match filter {
        MapFilter::All => true,
        MapFilter::Risks => m.risks > 0,
        MapFilter::Untested => m.tests == 0 && m.symbols > 0,
    }
}

/// Cuántos módulos pasan cada filtro (para los contadores de los chips).
pub fn filter_count(map: &ModuleMapDto, filter: MapFilter) -> usize {
    map.modules.iter().filter(|m| matches(m, filter)).count()
}

/// Busca un módulo por id, etiqueta o ruta (las líneas de tiempo citan cualquiera de ellos).
pub fn module_index(map: &ModuleMapDto, key: &str) -> Option<usize> {
    let key = key.trim().trim_end_matches('/');
    if key.is_empty() {
        return None;
    }
    map.modules
        .iter()
        .position(|m| m.id == key)
        .or_else(|| map.modules.iter().position(|m| m.label == key))
        .or_else(|| {
            map.modules
                .iter()
                .position(|m| !m.path.is_empty() && m.path.trim_end_matches('/') == key)
        })
}

/// Papel de una flecha respecto al módulo enfocado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRole {
    /// El módulo enfocado depende de otro.
    Outgoing,
    /// Otro módulo depende del enfocado.
    Incoming,
    /// Sin foco: de las dependencias más fuertes del mapa.
    Ambient,
}

impl LinkRole {
    pub fn class(self) -> &'static str {
        match self {
            LinkRole::Outgoing => "out",
            LinkRole::Incoming => "in",
            LinkRole::Ambient => "ambient",
        }
    }
}

/// Flecha que se dibuja.
#[derive(Debug, Clone, PartialEq)]
pub struct VisibleLink {
    pub from: usize,
    pub to: usize,
    pub weight: u32,
    pub role: LinkRole,
    /// Grosor del trazo en píxeles (1..=5, según el peso).
    pub width: f64,
}

/// F-21.4: flechas que se ven. Con un módulo enfocado, todas las suyas (salientes y
/// entrantes); sin foco, solo las `ambient` más fuertes, para no hacer una maraña.
pub fn visible_links(map: &ModuleMapDto, focus: Option<usize>, ambient: usize) -> Vec<VisibleLink> {
    let index: HashMap<&str, usize> = map
        .modules
        .iter()
        .enumerate()
        .map(|(i, m)| (m.id.as_str(), i))
        .collect();
    let resolved: Vec<(usize, usize, u32)> = map
        .links
        .iter()
        .filter_map(|l| {
            let from = *index.get(l.from.as_str())?;
            let to = *index.get(l.to.as_str())?;
            (from != to && l.weight > 0).then_some((from, to, l.weight))
        })
        .collect();
    // El grosor se mide contra la dependencia más fuerte que se puede dibujar.
    let max = resolved.iter().map(|l| l.2).max().unwrap_or(1);
    let mut out: Vec<VisibleLink> = resolved
        .into_iter()
        .filter_map(|(from, to, weight)| {
            let role = match focus {
                Some(f) if f == from => LinkRole::Outgoing,
                Some(f) if f == to => LinkRole::Incoming,
                Some(_) => return None,
                None => LinkRole::Ambient,
            };
            Some(VisibleLink {
                from,
                to,
                weight,
                role,
                width: 1.0 + 4.0 * f64::from(weight) / f64::from(max),
            })
        })
        .collect();
    out.sort_by(|a, b| b.weight.cmp(&a.weight).then(a.from.cmp(&b.from)));
    if focus.is_none() {
        out.truncate(ambient);
    }
    out
}

/// Punto del borde de `rect` en la recta que va de su centro hacia `(tx, ty)`.
pub fn border_point(rect: Rect, tx: f64, ty: f64) -> (f64, f64) {
    let (cx, cy) = rect.center();
    let (dx, dy) = (tx - cx, ty - cy);
    if dx.abs() < f64::EPSILON && dy.abs() < f64::EPSILON {
        return (cx, cy);
    }
    let sx = if dx.abs() > f64::EPSILON {
        (rect.w / 2.0) / dx.abs()
    } else {
        f64::INFINITY
    };
    let sy = if dy.abs() > f64::EPSILON {
        (rect.h / 2.0) / dy.abs()
    } else {
        f64::INFINITY
    };
    let s = sx.min(sy).min(1.0);
    (cx + dx * s, cy + dy * s)
}

/// F-21.4: trazo SVG (curva suave) de una flecha de borde a borde entre dos bloques.
pub fn link_path(from: Rect, to: Rect) -> String {
    let (tx, ty) = to.center();
    let (fx, fy) = from.center();
    let (x1, y1) = border_point(from, tx, ty);
    let (x2, y2) = border_point(to, fx, fy);
    let (mx, my) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
    let (dx, dy) = (x2 - x1, y2 - y1);
    // Curvatura perpendicular al 12 % de la distancia: dos flechas opuestas no se solapan.
    let (qx, qy) = (mx - dy * 0.12, my + dx * 0.12);
    format!("M{x1:.1} {y1:.1} Q{qx:.1} {qy:.1} {x2:.1} {y2:.1}")
}

/// Niveles de zoom del mapa (1 = encajar).
pub const ZOOM_LEVELS: [f64; 5] = [1.0, 1.5, 2.0, 3.0, 4.0];

/// Siguiente nivel de zoom hacia dentro (`inward`) o hacia fuera.
pub fn zoom_step(current: f64, inward: bool) -> f64 {
    if inward {
        ZOOM_LEVELS
            .iter()
            .copied()
            .find(|z| *z > current + 1e-6)
            .unwrap_or(ZOOM_LEVELS[ZOOM_LEVELS.len() - 1])
    } else {
        ZOOM_LEVELS
            .iter()
            .rev()
            .copied()
            .find(|z| *z < current - 1e-6)
            .unwrap_or(ZOOM_LEVELS[0])
    }
}

/// Estado de una fase en la barra de progreso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Done,
    Current,
    Pending,
}

impl StepState {
    pub fn class(self) -> &'static str {
        match self {
            StepState::Done => "done",
            StepState::Current => "current",
            StepState::Pending => "pending",
        }
    }
}

/// Fase de la barra de progreso de la indexación.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhaseStep {
    pub phase: MemoryPhaseDto,
    pub state: StepState,
    /// Parte completada de esta fase (0..=1).
    pub fill: f64,
}

/// Fases con trabajo, en orden, y su tramo del progreso global (calcado del indexador:
/// escaneo hasta el 5 %, extracción hasta el 70 %, enlace hasta el 90 % y publicación).
const PHASES: [(MemoryPhaseDto, f64, f64); 4] = [
    (MemoryPhaseDto::Scanning, 0.0, 5.0),
    (MemoryPhaseDto::Extracting, 5.0, 70.0),
    (MemoryPhaseDto::Linking, 70.0, 90.0),
    (MemoryPhaseDto::Persisting, 90.0, 100.0),
];

/// F-21.4: barra de progreso por fase. `None` si no hay indexación en curso ni en pausa.
pub fn phase_steps(status: &MemoryStatusDto) -> Option<Vec<PhaseStep>> {
    let paused = status.phase == MemoryPhaseDto::Paused;
    if !status.running && !paused {
        return None;
    }
    let progress = f64::from(status.progress.unwrap_or(0).min(100));
    let current = PHASES
        .iter()
        .position(|(p, _, _)| *p == status.phase)
        .unwrap_or_else(|| {
            PHASES
                .iter()
                .position(|(_, start, end)| progress >= *start && progress < *end)
                .unwrap_or(PHASES.len() - 1)
        });
    Some(
        PHASES
            .iter()
            .enumerate()
            .map(|(i, &(phase, start, end))| {
                let (state, fill) = if i < current {
                    (StepState::Done, 1.0)
                } else if i == current {
                    let fill = ((progress - start) / (end - start)).clamp(0.0, 1.0);
                    (StepState::Current, fill)
                } else {
                    (StepState::Pending, 0.0)
                };
                PhaseStep { phase, state, fill }
            })
            .collect(),
    )
}

/// F-21.33: número de commits por defecto del asistente de revisión del historial.
pub const DEFAULT_REVIEW_LIMIT: u32 = 50;
/// F-21.33: tope de commits por revisión manual.
pub const MAX_REVIEW_LIMIT: u32 = 500;

/// Por qué no vale el número de commits escrito.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitError {
    NotANumber,
    TooSmall,
    TooLarge,
}

/// F-21.33: valida el número de commits a revisar (1..=500).
pub fn review_limit(input: &str) -> Result<u32, LimitError> {
    let value: u64 = input.trim().parse().map_err(|_| LimitError::NotANumber)?;
    match value {
        0 => Err(LimitError::TooSmall),
        v if v > u64::from(MAX_REVIEW_LIMIT) => Err(LimitError::TooLarge),
        v => Ok(v as u32),
    }
}

/// Porcentaje entero `part / whole` (0..=100); 0 si `whole` es 0.
pub fn percent(part: u32, whole: u32) -> u32 {
    if whole == 0 {
        0
    } else {
        ((u64::from(part.min(whole)) * 100) / u64::from(whole)) as u32
    }
}

/// Audit-P9: progreso visible de una revisión de commits en curso (`None` si no corre).
pub fn review_progress(
    review: Option<&arka_contract::CommitReviewStatusDto>,
) -> Option<(u32, u64)> {
    review.filter(|r| r.running).map(|r| (r.done, r.notes))
}

/// Audit-P9: la Historia solo se recarga cuando la revisión en curso avanza, no en cada sondeo.
pub fn timeline_needs_reload(previous: Option<(u32, u64)>, now: Option<(u32, u64)>) -> bool {
    matches!((previous, now), (Some(before), Some(after)) if before != after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_p9_la_historia_se_recarga_solo_si_avanza_la_revision() {
        assert!(!timeline_needs_reload(None, Some((0, 0))), "empieza");
        assert!(
            !timeline_needs_reload(Some((1, 1)), Some((1, 1))),
            "sin cambios"
        );
        assert!(timeline_needs_reload(Some((1, 1)), Some((2, 1))));
        assert!(timeline_needs_reload(Some((1, 1)), Some((1, 2))));
        assert!(
            !timeline_needs_reload(Some((1, 1)), None),
            "al terminar ya se recarga"
        );
        let mut dto = arka_contract::CommitReviewStatusDto {
            running: true,
            done: 3,
            notes: 2,
            ..Default::default()
        };
        assert_eq!(review_progress(Some(&dto)), Some((3, 2)));
        dto.running = false;
        assert_eq!(review_progress(Some(&dto)), None);
    }
    use arka_contract::ModuleLinkDto;

    fn module(id: &str, group: &str, symbols: u32) -> ModuleNodeDto {
        ModuleNodeDto {
            id: id.into(),
            label: id.rsplit("::").next().unwrap_or(id).into(),
            group: group.into(),
            path: format!(
                "crates/{group}/src/{}",
                id.rsplit("::").next().unwrap_or(id)
            ),
            files: 3,
            symbols,
            tests: 2,
            ..Default::default()
        }
    }

    fn link(from: &str, to: &str, weight: u32) -> ModuleLinkDto {
        ModuleLinkDto {
            from: from.into(),
            to: to.into(),
            weight,
        }
    }

    fn sample() -> ModuleMapDto {
        ModuleMapDto {
            repo: "/r".into(),
            modules: vec![
                module("core::shared", "core", 120),
                module("core::workspace", "core", 60),
                module("infra::git", "infra", 90),
                module("ui::screens", "ui", 30),
                module("ui::store", "ui", 10),
            ],
            links: vec![
                link("ui::screens", "core::shared", 9),
                link("infra::git", "core::shared", 20),
                link("core::workspace", "core::shared", 4),
                link("ui::store", "ui::screens", 1),
                link("ghost", "core::shared", 50),
            ],
            ..Default::default()
        }
    }

    fn inside(inner: Rect, outer: Rect) -> bool {
        let e = 1e-6;
        inner.x >= outer.x - e
            && inner.y >= outer.y - e
            && inner.x + inner.w <= outer.x + outer.w + e
            && inner.y + inner.h <= outer.y + outer.h + e
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        let e = 1e-6;
        a.x + a.w > b.x + e && b.x + b.w > a.x + e && a.y + a.h > b.y + e && b.y + b.h > a.y + e
    }

    #[test]
    fn f_21_4_squarify_areas_are_proportional_and_fill_the_rect() {
        let rect = Rect::new(0.0, 0.0, 600.0, 400.0);
        let weights = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
        let rects = squarify(&weights, rect);
        let total: f64 = weights.iter().sum();
        for (w, r) in weights.iter().zip(&rects) {
            let expected = w / total * rect.area();
            assert!((r.area() - expected).abs() < 1e-6, "{r:?} ≠ {expected}");
            assert!(inside(*r, rect), "{r:?} se sale");
        }
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                assert!(!overlap(rects[i], rects[j]), "{i} y {j} se solapan");
            }
        }
    }

    #[test]
    fn f_21_4_squarify_keeps_blocks_close_to_square() {
        let rects = squarify(&[1.0; 4], Rect::new(0.0, 0.0, 200.0, 200.0));
        for r in rects {
            assert!(
                (r.w - 100.0).abs() < 1e-6 && (r.h - 100.0).abs() < 1e-6,
                "{r:?}"
            );
        }
    }

    #[test]
    fn f_21_4_squarify_ignores_non_positive_weights() {
        let rects = squarify(&[0.0, 3.0, -1.0, f64::NAN], Rect::new(0.0, 0.0, 10.0, 10.0));
        assert_eq!(rects[0].area(), 0.0);
        assert!((rects[1].area() - 100.0).abs() < 1e-6);
        assert_eq!(rects[2].area(), 0.0);
        assert_eq!(rects[3].area(), 0.0);
        assert!(squarify(&[], Rect::new(0.0, 0.0, 1.0, 1.0)).is_empty());
    }

    #[test]
    fn f_21_4_layout_groups_modules_by_crate_and_keeps_them_inside() {
        let map = sample();
        let l = layout(&map);
        assert_eq!(
            l.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            vec!["core", "infra", "ui"]
        );
        assert_eq!(l.modules.len(), map.modules.len());
        for g in &l.groups {
            assert!(inside(g.rect, Rect::new(0.0, 0.0, WIDTH, HEIGHT)));
            for &i in &g.modules {
                assert!(
                    inside(l.modules[i], g.rect),
                    "{} fuera de {}",
                    map.modules[i].id,
                    g.name
                );
                assert_eq!(map.modules[i].group, g.name);
            }
        }
        // El bloque más grande es el de más símbolos.
        let biggest = (0..map.modules.len())
            .max_by(|&a, &b| l.modules[a].area().total_cmp(&l.modules[b].area()))
            .unwrap();
        assert_eq!(map.modules[biggest].id, "core::shared");
        // Lectura por grupos y de mayor a menor.
        assert_eq!(l.reading_order(), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn f_21_4_layout_shows_empty_modules_and_handles_empty_maps() {
        let mut map = sample();
        map.modules[4].symbols = 0;
        let l = layout(&map);
        assert!(l.modules[4].area() > 0.0);
        assert_eq!(layout(&ModuleMapDto::default()), MapLayout::default());
    }

    #[test]
    fn f_21_4_health_prefers_the_most_urgent_signal() {
        let mut m = module("a", "g", 100);
        assert_eq!(health(&m), Health::Good);
        m.untested = 25;
        assert_eq!(health(&m), Health::Fair);
        m.untested = 55;
        assert_eq!(health(&m), Health::Weak);
        m.untested = 80;
        assert_eq!(health(&m), Health::Risky);
        m.untested = 0;
        m.risks = 1;
        assert_eq!(health(&m), Health::Weak);
        m.risks = 3;
        assert_eq!(health(&m), Health::Risky);
        m.risks = 0;
        m.ambiguous = 30;
        assert_eq!(health(&m), Health::Weak);
        m.ambiguous = 12;
        assert_eq!(health(&m), Health::Fair);
        assert_eq!(health(&module("vacío", "g", 0)), Health::Unknown);
        let mut risky_empty = module("x", "g", 0);
        risky_empty.risks = 4;
        assert_eq!(health(&risky_empty), Health::Risky);
    }

    #[test]
    fn f_21_4_health_classes_and_legend_are_stable() {
        assert_eq!(
            Health::LEGEND.map(Health::class),
            ["good", "fair", "weak", "risky", "unknown"]
        );
    }

    #[test]
    fn f_21_4_filters_select_modules_with_risks_or_without_tests() {
        let mut map = sample();
        map.modules[1].risks = 2;
        map.modules[3].tests = 0;
        map.modules[4].tests = 0;
        map.modules[4].symbols = 0;
        assert_eq!(filter_count(&map, MapFilter::All), 5);
        assert_eq!(filter_count(&map, MapFilter::Risks), 1);
        // Un módulo sin código no cuenta como «sin tests».
        assert_eq!(filter_count(&map, MapFilter::Untested), 1);
        assert!(matches(&map.modules[3], MapFilter::Untested));
    }

    #[test]
    fn f_21_4_module_index_resolves_id_label_or_path() {
        let map = sample();
        assert_eq!(module_index(&map, "infra::git"), Some(2));
        assert_eq!(module_index(&map, "store"), Some(4));
        assert_eq!(module_index(&map, "crates/ui/src/screens/"), Some(3));
        assert_eq!(module_index(&map, "nada"), None);
        assert_eq!(module_index(&map, " "), None);
    }

    #[test]
    fn f_21_4_without_focus_only_the_strongest_links_are_drawn() {
        let map = sample();
        let links = visible_links(&map, None, 2);
        assert_eq!(links.len(), 2);
        assert_eq!((links[0].from, links[0].to), (2, 0));
        assert_eq!(links[0].weight, 20);
        assert!(links.iter().all(|l| l.role == LinkRole::Ambient));
        // El enlace a un módulo desconocido nunca se dibuja.
        assert!(visible_links(&map, None, 10).iter().all(|l| l.weight != 50));
    }

    #[test]
    fn f_21_4_focus_shows_incoming_and_outgoing_links() {
        let map = sample();
        let links = visible_links(&map, Some(3), AMBIENT_LINKS);
        assert_eq!(links.len(), 2);
        let out = links.iter().find(|l| l.role == LinkRole::Outgoing).unwrap();
        assert_eq!((out.from, out.to), (3, 0));
        let inc = links.iter().find(|l| l.role == LinkRole::Incoming).unwrap();
        assert_eq!((inc.from, inc.to), (4, 3));
        // Todas las del módulo central, aunque superen el tope sin foco.
        assert_eq!(visible_links(&map, Some(0), 1).len(), 3);
    }

    #[test]
    fn f_21_4_link_width_grows_with_weight() {
        let map = sample();
        let links = visible_links(&map, None, 10);
        let strongest = links.iter().find(|l| l.weight == 20).unwrap();
        let weakest = links.iter().find(|l| l.weight == 1).unwrap();
        assert!((strongest.width - 5.0).abs() < 1e-6);
        assert!(strongest.width > weakest.width);
        assert!(weakest.width >= 1.0);
        assert_eq!(LinkRole::Incoming.class(), "in");
        assert_eq!(LinkRole::Outgoing.class(), "out");
    }

    #[test]
    fn f_21_4_link_path_goes_from_border_to_border() {
        let a = Rect::new(0.0, 0.0, 100.0, 100.0);
        let b = Rect::new(300.0, 0.0, 100.0, 100.0);
        assert_eq!(border_point(a, 350.0, 50.0), (100.0, 50.0));
        assert_eq!(border_point(b, 50.0, 50.0), (300.0, 50.0));
        let d = link_path(a, b);
        assert!(d.starts_with("M100.0 50.0 Q"), "{d}");
        assert!(d.ends_with("300.0 50.0"), "{d}");
        // Centro sobre centro: no hay dirección y el punto es el propio centro.
        assert_eq!(border_point(a, 50.0, 50.0), (50.0, 50.0));
    }

    #[test]
    fn f_21_4_rect_style_uses_world_percentages() {
        let r = Rect::new(100.0, 62.0, 500.0, 310.0);
        assert_eq!(
            r.style(),
            "left: 10.000%; top: 10.000%; width: 50.000%; height: 50.000%"
        );
        assert_eq!(Rect::new(0.0, 0.0, 4.0, 4.0).inset(5.0).area(), 0.0);
    }

    #[test]
    fn f_21_4_zoom_moves_between_levels_and_stays_in_range() {
        assert_eq!(zoom_step(1.0, true), 1.5);
        assert_eq!(zoom_step(1.5, true), 2.0);
        assert_eq!(zoom_step(4.0, true), 4.0);
        assert_eq!(zoom_step(2.0, false), 1.5);
        assert_eq!(zoom_step(1.0, false), 1.0);
    }

    fn running(phase: MemoryPhaseDto, progress: u8) -> MemoryStatusDto {
        MemoryStatusDto {
            running: true,
            phase,
            progress: Some(progress),
            ..Default::default()
        }
    }

    #[test]
    fn f_21_4_phase_bar_only_while_indexing_or_paused() {
        assert_eq!(phase_steps(&MemoryStatusDto::default()), None);
        let paused = MemoryStatusDto {
            phase: MemoryPhaseDto::Paused,
            progress: Some(40),
            ..Default::default()
        };
        let steps = phase_steps(&paused).unwrap();
        // En pausa, la fase se deduce del progreso.
        assert_eq!(steps[1].state, StepState::Current);
        assert_eq!(steps[0].state, StepState::Done);
    }

    #[test]
    fn f_21_4_phase_bar_marks_done_current_and_pending() {
        let steps = phase_steps(&running(MemoryPhaseDto::Linking, 80)).unwrap();
        assert_eq!(
            steps.iter().map(|s| s.state).collect::<Vec<_>>(),
            vec![
                StepState::Done,
                StepState::Done,
                StepState::Current,
                StepState::Pending
            ]
        );
        assert!((steps[2].fill - 0.5).abs() < 1e-6);
        assert_eq!(steps[3].fill, 0.0);
        assert_eq!(steps[0].phase, MemoryPhaseDto::Scanning);
        let extracting = phase_steps(&running(MemoryPhaseDto::Extracting, 2)).unwrap();
        assert_eq!(extracting[1].fill, 0.0);
        assert_eq!(StepState::Current.class(), "current");
    }

    #[test]
    fn f_21_33_review_limit_is_between_one_and_five_hundred() {
        assert_eq!(review_limit("50"), Ok(50));
        assert_eq!(review_limit(" 500 "), Ok(500));
        assert_eq!(review_limit("0"), Err(LimitError::TooSmall));
        assert_eq!(review_limit("501"), Err(LimitError::TooLarge));
        assert_eq!(review_limit("abc"), Err(LimitError::NotANumber));
        assert_eq!(review_limit(""), Err(LimitError::NotANumber));
        assert_eq!(review_limit("-3"), Err(LimitError::NotANumber));
        assert_eq!(
            review_limit("99999999999999999999"),
            Err(LimitError::NotANumber)
        );
        assert_eq!(DEFAULT_REVIEW_LIMIT, 50);
    }

    #[test]
    fn f_21_33_percent_is_bounded() {
        assert_eq!(percent(3, 30), 10);
        assert_eq!(percent(40, 30), 100);
        assert_eq!(percent(1, 0), 0);
    }
}
