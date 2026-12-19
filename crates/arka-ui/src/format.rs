//! Formato de fechas, iniciales y colores (port de `lib/format.ts`). Lógica pura, sin DOM.

use arka_contract::{GraphRowDto, RefKind, VolumeDto};

use crate::i18n::{t, tf, ts};

/// Meses abreviados como los escribe `Intl` en español.
pub(crate) fn month_short(month: u32) -> &'static str {
    match month {
        1 => ts("month.jan"),
        2 => ts("month.feb"),
        3 => ts("month.mar"),
        4 => ts("month.apr"),
        5 => ts("month.may"),
        6 => ts("month.jun"),
        7 => ts("month.jul"),
        8 => ts("month.aug"),
        9 => ts("month.sep"),
        10 => ts("month.oct"),
        11 => ts("month.nov"),
        12 => ts("month.dec"),
        _ => "?",
    }
}

#[derive(Clone, Copy)]
enum Unit {
    Year,
    Month,
    Week,
    Day,
    Hour,
    Minute,
}

const UNITS: [(Unit, f64); 6] = [
    (Unit::Year, 31_536_000.0),
    (Unit::Month, 2_592_000.0),
    (Unit::Week, 604_800.0),
    (Unit::Day, 86_400.0),
    (Unit::Hour, 3_600.0),
    (Unit::Minute, 60.0),
];

/// Equivalente a `Intl.RelativeTimeFormat('es', { numeric: 'auto' }).format(value, unit)`.
fn format_relative(value: i64, unit: Unit) -> String {
    let special = match (unit, value) {
        (Unit::Year, -1) => Some(t("time.last_year")),
        (Unit::Year, 1) => Some(t("time.next_year")),
        (Unit::Month, -1) => Some(t("time.last_month")),
        (Unit::Month, 1) => Some(t("time.next_month")),
        (Unit::Week, -1) => Some(t("time.last_week")),
        (Unit::Week, 1) => Some(t("time.next_week")),
        (Unit::Day, -2) => Some(t("time.before_yesterday")),
        (Unit::Day, -1) => Some(t("time.yesterday")),
        (Unit::Day, 1) => Some(t("time.tomorrow")),
        (Unit::Day, 2) => Some(t("time.day_after_tomorrow")),
        _ => None,
    };
    if let Some(s) = special {
        return s;
    }
    let n = value.unsigned_abs();
    let word = match unit {
        Unit::Year => {
            if n == 1 {
                t("time.year_one")
            } else {
                t("time.year_many")
            }
        }
        Unit::Month => {
            if n == 1 {
                t("time.month_one")
            } else {
                t("time.month_many")
            }
        }
        Unit::Week => {
            if n == 1 {
                t("time.week_one")
            } else {
                t("time.week_many")
            }
        }
        Unit::Day => {
            if n == 1 {
                t("time.day_one")
            } else {
                t("time.day_many")
            }
        }
        Unit::Hour => {
            if n == 1 {
                t("time.hour_one")
            } else {
                t("time.hour_many")
            }
        }
        Unit::Minute => {
            if n == 1 {
                t("time.minute_one")
            } else {
                t("time.minute_many")
            }
        }
    };
    if value < 0 {
        tf("time.ago", &[("n", n.to_string()), ("unit", word)])
    } else {
        tf("time.in", &[("n", n.to_string()), ("unit", word)])
    }
}

/// Tiempo relativo en español a partir de `entonces - ahora` en segundos.
pub fn relative_from_diff(diff_secs: f64) -> String {
    let abs = diff_secs.abs();
    for (unit, secs) in UNITS {
        if abs >= secs {
            return format_relative((diff_secs / secs).round() as i64, unit);
        }
    }
    t("time.now")
}

/// Iniciales (primera letra de la primera y la última palabra) en mayúsculas.
pub fn initials(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    let first = parts.first().and_then(|p| p.chars().next()).unwrap_or('?');
    let mut out: String = first.to_uppercase().collect();
    if parts.len() > 1
        && let Some(c) = parts.last().and_then(|p| p.chars().next())
    {
        out.extend(c.to_uppercase());
    }
    out
}

/// Color de carril (`var(--lane-0..7)`), también para índices negativos.
pub fn lane_color(index: i64) -> String {
    format!("var(--lane-{})", index.rem_euclid(8))
}

/// Ancho máximo de carril de una página del grafo.
///
/// El ancho del SVG se acumula con `max` entre páginas (F-02.1): así el scroll y los append no
/// vuelven a recorrer las 50 000 filas ya cargadas.
pub fn page_max_width(rows: &[GraphRowDto]) -> u32 {
    rows.iter().map(|r| r.width).max().unwrap_or(1).max(1)
}

/// Audit-P3: huella del contenido de una fila del grafo. Con la clave `(hash, huella)` una
/// recarga reutiliza las filas que no cambian aunque se desplacen, y vuelve a pintar las que
/// cambian sin cambiar de hash (refs, «sin subir», worktrees…). No depende de la posición.
pub fn graph_row_fingerprint(row: &GraphRowDto) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    format!("{row:?}").hash(&mut hasher);
    hasher.finish()
}

/// Color estable de un worktree (F-16.6).
///
/// Es la función que deben usar también las pestañas de terminal de F-18 (#35): reciben
/// `WorktreeDto.color` y pintan el borde/indicador con este mismo color.
pub fn worktree_color(index: u8) -> String {
    lane_color(i64::from(index))
}

/// Color estable a partir de un texto (mismo hash que el renderer original).
pub fn hash_color(text: &str) -> String {
    let mut h: i32 = 0;
    for c in text.chars() {
        let mut buf = [0u16; 2];
        let unit = c.encode_utf16(&mut buf)[0];
        h = h.wrapping_mul(31).wrapping_add(i32::from(unit));
    }
    lane_color(i64::from(h).abs())
}

/// Descompone `AAAA-MM-DD` (admite sufijos como `T…`).
pub fn day_parts(day: &str) -> Option<(i32, u32, u32)> {
    let y = day.get(0..4)?.parse().ok()?;
    let m: u32 = day.get(5..7)?.parse().ok()?;
    let d: u32 = day.get(8..10)?.parse().ok()?;
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d))
}

/// `5 mar 2024` (como `toLocaleDateString('es', { day: 'numeric', month: 'short', year: 'numeric' })`).
pub fn format_day(day: &str) -> String {
    match day_parts(day) {
        Some((y, m, d)) => format!("{d} {} {y}", month_short(m)),
        None => day.to_string(),
    }
}

/// `05 mar 2024, 14:30` a partir de los componentes en hora local (mes 1..=12).
pub fn format_date_parts(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> String {
    let m = month_short(month);
    format!("{day:02} {m} {year}, {hour:02}:{minute:02}")
}

/// Nivel 0..=4 del mini mapa de las tarjetas de proyecto.
pub fn mini_heat_level(count: u32, max: u32) -> u32 {
    if count == 0 {
        return 0;
    }
    let max = max.max(1);
    (4 * count).div_ceil(max).min(4)
}

/// Último segmento de una ruta (`/` o `\`).
pub fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Segmento de carpeta para una rama: `feature/login` → `feature-login`.
pub fn branch_path_segment(branch: &str) -> String {
    branch
        .trim()
        .trim_matches('/')
        .replace('/', "-")
        .chars()
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .collect()
}

/// Carpeta padre conservando el separador de la ruta.
pub fn parent_dir(path: &str) -> String {
    let sep = if path.contains('\\') { '\\' } else { '/' };
    let mut parts: Vec<&str> = path.split(sep).collect();
    parts.pop();
    parts.join(&sep.to_string())
}

/// Espacio legible en GB/TB con coma decimal (`4,6 GB`, `512 GB`, `2,0 TB`).
pub fn format_bytes(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const TB: f64 = GB * 1024.0;
    let value = bytes as f64;
    let text = if value >= TB {
        format!("{:.1} TB", value / TB)
    } else if value >= 10.0 * GB {
        format!("{:.0} GB", value / GB)
    } else {
        format!("{:.1} GB", value / GB)
    };
    text.replace('.', ",")
}

/// Unidad que contiene una ruta (gana el punto de montaje más específico, F-16.7).
pub fn volume_for_path<'a>(volumes: &'a [VolumeDto], path: &str) -> Option<&'a VolumeDto> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    volumes
        .iter()
        .filter(|volume| contains_path(path, &volume.mount_point))
        .max_by_key(|volume| volume.mount_point.len())
}

fn contains_path(path: &str, mount: &str) -> bool {
    if path == mount {
        return true;
    }
    let mount = mount.trim_end_matches(['/', '\\']);
    if mount.is_empty() {
        // La raíz `/` o `\` contiene cualquier ruta absoluta.
        return path.starts_with('/') || path.starts_with('\\');
    }
    path.strip_prefix(mount)
        .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('\\'))
}

/// Ruta destino `padre/nombre` (vacía si falta alguno).
pub fn join_target(parent: &str, name: &str) -> String {
    if parent.is_empty() || name.is_empty() {
        return String::new();
    }
    let sep = if parent.contains('\\') { '\\' } else { '/' };
    let trimmed = parent.strip_suffix(['/', '\\']).unwrap_or(parent);
    format!("{trimmed}{sep}{name}")
}

/// F-28: se notifica solo con el ajuste activo y la ventana sin foco.
pub fn should_notify(enabled: bool, focused: bool) -> bool {
    enabled && !focused
}

/// F-31: icono de Lucide del badge de firma.
pub fn signature_icon(level: arka_contract::SignatureLevelDto) -> &'static str {
    use arka_contract::SignatureLevelDto::*;
    match level {
        Verified => "shield-check",
        Invalid => "shield-x",
        Unverified | Unsigned => "shield-alert",
    }
}

/// F-31: clases CSS del badge de firma (estables para E2E).
pub fn signature_class(level: arka_contract::SignatureLevelDto) -> &'static str {
    use arka_contract::SignatureLevelDto::*;
    match level {
        Verified => "sig-badge sig-verified",
        Unverified => "sig-badge sig-unverified",
        Invalid => "sig-badge sig-invalid",
        Unsigned => "sig-badge sig-unsigned",
    }
}

/// F-31: nivel de confianza/validez de GPG (`%GT` o `gpg --with-colons`) en el idioma de la
/// interfaz. Un valor desconocido se muestra tal cual.
pub fn signature_trust_label(raw: &str) -> String {
    use crate::i18n::t;
    match raw.trim().to_ascii_lowercase().as_str() {
        "ultimate" => t("signature.trust_ultimate"),
        "full" | "fully" => t("signature.trust_full"),
        "marginal" => t("signature.trust_marginal"),
        "never" => t("signature.trust_never"),
        "undefined" | "unknown" => t("signature.trust_unknown"),
        "expired" => t("signature.trust_expired"),
        "revoked" => t("signature.trust_revoked"),
        "invalid" => t("signature.trust_invalid"),
        "disabled" => t("signature.trust_disabled"),
        _ => raw.to_string(),
    }
}

/// F-31: hashes visibles aún no pedidos, en lotes de `size` (en orden de pantalla).
pub fn signature_batches(
    visible: &[String],
    known: &std::collections::HashSet<String>,
    size: usize,
) -> Vec<Vec<String>> {
    let missing: Vec<String> = visible
        .iter()
        .filter(|h| !known.contains(*h))
        .cloned()
        .collect();
    missing
        .chunks(size.max(1))
        .map(<[String]>::to_vec)
        .collect()
}

/// F-31: huella hexadecimal en grupos de cuatro; las huellas `SHA256:` de SSH se dejan igual.
pub fn group_fingerprint(raw: &str) -> String {
    if !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return raw.to_string();
    }
    raw.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// F-27: extensión del archivo para «Ignorar todos los *.ext» (`None` en carpetas,
/// archivos sin punto u ocultos sin extensión como `.env`).
pub fn file_extension(path: &str) -> Option<&str> {
    if path.ends_with('/') {
        return None;
    }
    let name = path.rsplit('/').next()?;
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then_some(ext)
}

/// F-27: ¿la ruta está dentro de una carpeta (para «Ignorar la carpeta»)?
pub fn has_folder(path: &str) -> bool {
    path.ends_with('/') || path.contains('/')
}

/// F-25.6: operación terminada que puede «perder» commits a ojos del usuario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryRewrite {
    Reset {
        hard: bool,
    },
    /// `in_progress`: el rebase se detuvo por conflictos y aún no ha terminado.
    Rebase {
        in_progress: bool,
    },
    ForcePush,
}

/// F-25.6: ¿mostrar el aviso «Puedes deshacerlo desde Reflog»?
pub fn offers_reflog_hint(op: HistoryRewrite) -> bool {
    match op {
        HistoryRewrite::Reset { hard } => hard,
        HistoryRewrite::Rebase { in_progress } => !in_progress,
        HistoryRewrite::ForcePush => true,
    }
}

/// F-25.5: comando equivalente a la limpieza del reflog, para la vista previa.
pub fn reflog_expire_command(days: u32) -> String {
    let expire = if days == 0 {
        "now".to_string()
    } else {
        format!("{days}.days.ago")
    };
    format!("git reflog expire --expire={expire} --expire-unreachable={expire} --all")
}

/// F-27.3: clase CSS de una línea del editor de reglas (resaltado simple).
///
/// `attributes` indica un `.gitattributes` (la primera palabra es el patrón y el resto, atributos).
pub fn rule_line_class(line: &str, attributes: bool) -> &'static str {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        "rule-blank"
    } else if trimmed.starts_with('#') {
        "rule-comment"
    } else if attributes && trimmed.starts_with("[attr]") {
        "rule-macro"
    } else if !attributes && trimmed.starts_with('!') {
        "rule-negation"
    } else if attributes {
        "rule-attr"
    } else {
        "rule-pattern"
    }
}

/// F-27.3: ¿el archivo de reglas es un `.gitattributes`?
pub fn is_gitattributes(file: &str) -> bool {
    file.rsplit('/').next() == Some(".gitattributes")
}

/// F-27.4: comando que deja de seguir las rutas (resumen del asistente).
pub fn untrack_command(paths: &[String]) -> String {
    let mut out = String::from("git rm --cached -r --");
    for p in paths {
        out.push(' ');
        out.push_str(p);
    }
    out
}

/// F-26.4: ruta propuesta para un submódulo a partir de su URL (`…/lib.git` → `lib`).
pub fn default_submodule_path(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\', ':']).next().unwrap_or_default();
    last.strip_suffix(".git").unwrap_or(last).to_string()
}

/// F-26.7: cambio de puntero de submódulo en un diff (`-Subproject commit a` / `+Subproject commit b`).
///
/// Devuelve `(antes, después)`; cualquiera de los dos puede faltar (submódulo añadido o quitado).
pub fn submodule_pointer_change(diff: &str) -> Option<(Option<String>, Option<String>)> {
    let mut old = None;
    let mut new = None;
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("-Subproject commit ") {
            old = Some(rest.trim().trim_end_matches("-dirty").to_string());
        } else if let Some(rest) = line.strip_prefix("+Subproject commit ") {
            new = Some(rest.trim().trim_end_matches("-dirty").to_string());
        }
    }
    (old.is_some() || new.is_some()).then_some((old, new))
}

/// F-26.12: metadatos de un puntero de Git LFS (`oid sha256:<hex>` y `size <bytes>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LfsPointer {
    pub oid: String,
    pub size: Option<u64>,
}

/// F-26.12: si el diff de un archivo es un cambio de puntero de Git LFS, el puntero de antes y el
/// de después (cualquiera puede faltar: archivo añadido o borrado). `None` si es un diff normal.
pub fn lfs_pointer_change(diff: &str) -> Option<(Option<LfsPointer>, Option<LfsPointer>)> {
    if diff.matches("diff --git ").count() > 1 {
        return None;
    }
    let mut is_pointer = false;
    let (mut old_oid, mut old_size, mut new_oid, mut new_size) = (None, None, None, None);
    let mut in_hunk = false;
    for line in diff.lines() {
        if line.starts_with("@@") {
            in_hunk = true;
            continue;
        }
        if !in_hunk || line.starts_with('\\') {
            continue;
        }
        let mut chars = line.chars();
        let (old_side, new_side) = match chars.next() {
            Some(' ') => (true, true),
            Some('-') => (true, false),
            Some('+') => (false, true),
            _ => continue,
        };
        let text = chars.as_str().trim();
        if text.is_empty() {
            continue;
        }
        let (key, value) = text.split_once(' ').unwrap_or((text, ""));
        match key {
            "version" if value.starts_with("https://git-lfs.github.com/spec/") => is_pointer = true,
            "oid" => {
                let oid = value.strip_prefix("sha256:").unwrap_or(value).to_string();
                if old_side {
                    old_oid = Some(oid.clone());
                }
                if new_side {
                    new_oid = Some(oid);
                }
            }
            "size" => {
                let size = value.parse::<u64>().ok();
                if old_side {
                    old_size = size;
                }
                if new_side {
                    new_size = size;
                }
            }
            k if k.starts_with("ext-") => {}
            // Cualquier otra línea: no es un puntero.
            _ => return None,
        }
    }
    let side = |oid: Option<String>, size| oid.map(|oid| LfsPointer { oid, size });
    let old = side(old_oid, old_size);
    let new = side(new_oid, new_size);
    (is_pointer && (old.is_some() || new.is_some())).then_some((old, new))
}

/// F-26.12 + F-37: el bloque de puntero LFS solo se usa como respaldo cuando el visor de blobs
/// (F-37) no previsualiza el archivo; si lo hace, el visor ya muestra OID y tamaño.
pub fn lfs_pointer_fallback(
    diff: &str,
    viewer_previews: bool,
) -> Option<(Option<LfsPointer>, Option<LfsPointer>)> {
    if viewer_previews {
        return None;
    }
    lfs_pointer_change(diff)
}

/// Título de una pestaña de terminal integrada (F-18.1): `<rama> · <shell>`.
pub fn terminal_title(branch: &str, shell: &str) -> String {
    format!("{branch} · {shell}")
}

/// Línea de comando copiable para la auditoría (F-15).
///
/// Escapa con comillas simples los argumentos que tienen espacios o metacaracteres, de modo que
/// lo que se copia se pueda pegar en una shell.
pub fn command_line(command: &str, args: &[String]) -> String {
    let mut out = shell_quote(command);
    for arg in args {
        out.push(' ');
        out.push_str(&shell_quote(arg));
    }
    out
}

fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".into();
    }
    let safe = value.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || matches!(c, '-' | '_' | '/' | '.' | ':' | '@' | '%' | '+' | '=')
    });
    if safe {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Tamaño legible en base 1024 (`120 MB`, `1.5 MB`, `0 B`) para F-17.1.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 10.0 || (value - value.round()).abs() < 0.05 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Resumen del Gherkin: `120 MB → 84 MB (−30 %)`.
pub fn format_savings(before: u64, after: u64, percent: u32) -> String {
    if before == 0 || after >= before {
        return format!(
            "{} → {} ({})",
            format_size(before),
            format_size(after),
            t("format.no_changes")
        );
    }
    let percent = if percent == 0 {
        "−<1 %".to_string()
    } else {
        format!("−{} %", percent.min(100))
    };
    format!(
        "{} → {} ({percent})",
        format_size(before),
        format_size(after)
    )
}

/// Porcentaje de una línea de progreso de git (`Receiving objects:  42% …`).
pub fn progress_percent(line: &str) -> Option<u32> {
    let pct = line.find('%')?;
    let digits = line[..pct]
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .count();
    if digits == 0 {
        return None;
    }
    line[pct - digits..pct].parse().ok()
}

/// F-20.5: qué aviso preventivo mostrar en el formulario de commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityWarning {
    /// La identidad actual coincide con la regla (o no hay regla aplicable).
    None,
    /// No hay `user.name`/`user.email` efectivos.
    Missing,
    /// Hay identidad, pero la regla sugiere otro perfil.
    Suggested,
}

pub fn identity_warning(
    has_identity: bool,
    current_profile: Option<&str>,
    suggested_profile: Option<&str>,
) -> IdentityWarning {
    if !has_identity {
        IdentityWarning::Missing
    } else if suggested_profile.is_some_and(|suggested| Some(suggested) != current_profile) {
        IdentityWarning::Suggested
    } else {
        IdentityWarning::None
    }
}

/// Validación de formato de email del formulario de perfiles.
pub fn email_looks_valid(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    let bad = |s: &str| s.is_empty() || s.contains(char::is_whitespace) || s.contains('@');
    if bad(local) || bad(domain) {
        return false;
    }
    match domain.rsplit_once('.') {
        Some((host, tld)) => !host.is_empty() && tld.chars().count() >= 2,
        None => false,
    }
}

/// El nombre de carpeta no contiene caracteres prohibidos en Windows/Unix.
pub fn folder_name_ok(name: &str) -> bool {
    !name.is_empty() && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
}

fn ascii_fold(c: char) -> Option<char> {
    Some(match c {
        'a'..='z' | '0'..='9' => c,
        'A'..='Z' => c.to_ascii_lowercase(),
        'á' | 'Á' | 'à' | 'À' | 'ä' | 'Ä' | 'â' | 'Â' | 'ã' | 'Ã' => 'a',
        'é' | 'É' | 'è' | 'È' | 'ë' | 'Ë' | 'ê' | 'Ê' => 'e',
        'í' | 'Í' | 'ì' | 'Ì' | 'ï' | 'Ï' | 'î' | 'Î' => 'i',
        'ó' | 'Ó' | 'ò' | 'Ò' | 'ö' | 'Ö' | 'ô' | 'Ô' | 'õ' | 'Õ' => 'o',
        'ú' | 'Ú' | 'ù' | 'Ù' | 'ü' | 'Ü' | 'û' | 'Û' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        _ => return None,
    })
}

/// Slug ASCII y estable a partir del título de una issue.
pub fn issue_branch_slug(title: &str) -> String {
    let mut slug = String::new();
    let mut dash = false;
    for c in title.chars() {
        if let Some(c) = ascii_fold(c) {
            slug.push(c);
            dash = false;
        } else if !slug.is_empty() && !dash {
            slug.push('-');
            dash = true;
        }
    }
    let slug = slug.trim_matches('-');
    let mut slug: String = slug.chars().take(48).collect();
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        "issue".to_string()
    } else {
        slug
    }
}

/// Rama propuesta para una issue: `feature/45-arregla-el-login` o `fix/…`.
pub fn issue_branch_name(number: u32, title: &str, prefix: &str) -> String {
    let prefix = prefix.trim().trim_matches('/');
    let prefix = if prefix.is_empty() { "feature" } else { prefix };
    format!("{prefix}/{number}-{}", issue_branch_slug(title))
}

/// Aviso inmediato de nombre de rama inválido (el núcleo vuelve a validarlo).
pub fn branch_name_problem(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        Some(ts("branch.name_required"))
    } else if name == "@" || name.starts_with('-') {
        Some(ts("branch.cannot_at_dash"))
    } else if name.starts_with('/')
        || name.ends_with('/')
        || name.ends_with('.')
        || name.ends_with(".lock")
    {
        Some(ts("branch.slash_dot"))
    } else if name.contains("..") || name.contains("@{") || name.contains("//") {
        Some(ts("branch.double_dot"))
    } else if name.contains(char::is_whitespace)
        || name.contains(['~', '^', ':', '?', '*', '[', '\\'])
        || name.chars().any(|c| c.is_control())
    {
        Some(ts("branch.invalid_chars"))
    } else if name.split('/').any(|s| s.starts_with('.')) {
        Some(ts("branch.dot_segment"))
    } else {
        None
    }
}

/// Ancla de la fila WIP del grafo: fila de HEAD dentro de lo cargado dentro de lo cargado: índice, carril y color. Sin HEAD visible, la primera.
pub fn head_anchor(rows: &[GraphRowDto]) -> Option<(usize, u32, i64)> {
    rows.iter()
        .position(|r| {
            r.refs
                .iter()
                .any(|rf| rf.kind == RefKind::Head || rf.is_current)
        })
        .or((!rows.is_empty()).then_some(0))
        .map(|i| (i, rows[i].lane, i64::from(rows[i].color)))
}

/// Dónde termina, dentro del tramo virtualizado `[first, last)`, la línea discontinua que
/// une la fila WIP con el nodo de HEAD. Si HEAD queda por debajo del tramo, la línea lo
/// cruza entero; si quedó por encima (se ha hecho scroll más allá), no se pinta.
pub fn wip_connector_end(head_idx: usize, first: usize, last: usize, row: f64) -> Option<f64> {
    if head_idx < first {
        return None;
    }
    if head_idx < last {
        Some((head_idx - first) as f64 * row + row / 2.0)
    } else {
        Some((last - first) as f64 * row)
    }
}

/// F-29.4: hooks activos y ejecutables que correrán al hacer commit (`pre-commit`, `commit-msg`).
pub fn commit_form_hooks(hooks: &[arka_contract::HookDto]) -> Vec<&'static str> {
    ["pre-commit", "commit-msg"]
        .into_iter()
        .filter(|name| {
            hooks
                .iter()
                .any(|h| h.name == *name && h.active && h.executable)
        })
        .collect()
}

/// F-29.2: salida combinada de un hook (stdout y luego stderr) y sus últimas `max` líneas.
/// Devuelve el texto y si se ha recortado.
pub fn hook_output(stdout: &str, stderr: &str, max: usize) -> (String, bool) {
    let lines: Vec<&str> = [stdout.trim_end(), stderr.trim_end()]
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .flat_map(str::lines)
        .collect();
    let cut = lines.len() > max;
    let tail = &lines[lines.len().saturating_sub(max)..];
    (tail.join("\n"), cut)
}

/// Duración legible de una ejecución (`850 ms`, `1.5 s`, `2 min 5 s`).
pub fn format_duration_ms(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        let tenths = ms / 100;
        format!("{}.{} s", tenths / 10, tenths % 10)
    } else {
        let secs = ms / 1000;
        format!("{} min {} s", secs / 60, secs % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(name: &str, active: bool, executable: bool) -> arka_contract::HookDto {
        arka_contract::HookDto {
            name: name.into(),
            path: format!("/r/.git/hooks/{name}"),
            active,
            executable,
            manager: None,
            last_run: None,
        }
    }

    #[test]
    fn f_29_el_formulario_avisa_solo_de_pre_commit_y_commit_msg_que_se_ejecutaran() {
        let hooks = vec![
            hook("commit-msg", true, true),
            hook("pre-push", true, true),
            hook("pre-commit", false, true),
        ];
        assert_eq!(commit_form_hooks(&hooks), vec!["commit-msg"]);
        let hooks = vec![
            hook("pre-commit", true, false),
            hook("commit-msg", true, true),
            hook("pre-commit", true, true),
        ];
        assert_eq!(commit_form_hooks(&hooks), vec!["pre-commit", "commit-msg"]);
        assert!(commit_form_hooks(&[]).is_empty());
    }

    #[test]
    fn f_31_la_confianza_de_gpg_se_traduce() {
        assert_eq!(signature_trust_label("ultimate"), "Absoluta");
        assert_eq!(signature_trust_label("ULTIMATE"), "Absoluta");
        assert_eq!(signature_trust_label("fully"), "Total");
        assert_eq!(signature_trust_label("full"), "Total");
        assert_eq!(signature_trust_label("marginal"), "Marginal");
        assert_eq!(signature_trust_label("never"), "Ninguna");
        assert_eq!(signature_trust_label("undefined"), "Sin definir");
        assert_eq!(signature_trust_label("unknown"), "Sin definir");
        assert_eq!(signature_trust_label("expired"), "Caducada");
        assert_eq!(signature_trust_label("revoked"), "Revocada");
        assert_eq!(signature_trust_label("invalid"), "No válida");
        assert_eq!(signature_trust_label("disabled"), "Desactivada");
        // Un valor desconocido de gpg se muestra tal cual.
        assert_eq!(signature_trust_label("rara"), "rara");
    }

    #[test]
    fn f_29_la_salida_del_hook_se_resume_con_las_ultimas_lineas() {
        let (text, cut) = hook_output("a\nb\n", "c\nd\ne\n", 3);
        assert_eq!(text, "c\nd\ne");
        assert!(cut);
        let (text, cut) = hook_output("", "solo\n", 3);
        assert_eq!(text, "solo");
        assert!(!cut);
        assert_eq!(hook_output("", "  \n", 3).0, "");
        assert_eq!(format_duration_ms(850), "850 ms");
        assert_eq!(format_duration_ms(1500), "1.5 s");
        assert_eq!(format_duration_ms(125_000), "2 min 5 s");
    }

    #[test]
    fn f_31_icono_y_clase_del_badge_segun_la_gravedad() {
        use arka_contract::SignatureLevelDto::*;
        assert_eq!(signature_icon(Verified), "shield-check");
        assert_eq!(signature_icon(Unverified), "shield-alert");
        assert_eq!(signature_icon(Invalid), "shield-x");
        assert_eq!(signature_class(Verified), "sig-badge sig-verified");
        assert_eq!(signature_class(Invalid), "sig-badge sig-invalid");
        assert_eq!(signature_class(Unsigned), "sig-badge sig-unsigned");
    }

    #[test]
    fn f_31_pide_solo_los_hashes_nuevos_en_lotes() {
        let visible: Vec<String> = (0..7).map(|i| format!("h{i}")).collect();
        let known: std::collections::HashSet<String> =
            ["h1".to_string(), "h4".to_string()].into_iter().collect();
        assert_eq!(
            signature_batches(&visible, &known, 2),
            vec![
                vec!["h0".to_string(), "h2".to_string()],
                vec!["h3".to_string(), "h5".to_string()],
                vec!["h6".to_string()],
            ]
        );
        assert!(signature_batches(&[], &known, 2).is_empty());
    }

    #[test]
    fn f_31_huella_agrupada_de_cuatro_en_cuatro() {
        assert_eq!(
            group_fingerprint("EFA12710B1E067127B8E"),
            "EFA1 2710 B1E0 6712 7B8E"
        );
        assert_eq!(group_fingerprint("SHA256:abc"), "SHA256:abc");
    }

    #[test]
    fn f_28_solo_se_notifica_sin_foco_y_con_el_ajuste_activo() {
        assert!(should_notify(true, false));
        assert!(!should_notify(true, true));
        assert!(!should_notify(false, false));
    }

    #[test]
    fn f_27_opciones_de_ignorar_segun_la_ruta() {
        assert_eq!(file_extension("logs/app.log"), Some("log"));
        assert_eq!(file_extension("a/b.tar.gz"), Some("gz"));
        assert_eq!(file_extension(".env"), None);
        assert_eq!(file_extension("Makefile"), None);
        assert_eq!(file_extension("build/"), None);
        assert!(has_folder("logs/app.log"));
        assert!(has_folder("build/"));
        assert!(!has_folder("README.md"));
    }

    #[test]
    fn f_26_la_ruta_del_submodulo_se_une_al_repo() {
        assert_eq!(join_target("/r/app/", "vendor/lib"), "/r/app/vendor/lib");
        assert_eq!(join_target("/r/app", "vendor"), "/r/app/vendor");
    }

    #[test]
    fn la_linea_wip_llega_al_centro_del_nodo_de_head_visible() {
        // HEAD en la primera fila: la línea baja hasta su centro.
        assert_eq!(wip_connector_end(0, 0, 20, 30.0), Some(15.0));
        // Con scroll, la coordenada es relativa al tramo pintado.
        assert_eq!(wip_connector_end(12, 10, 30, 30.0), Some(75.0));
    }

    #[test]
    fn la_linea_wip_cruza_el_tramo_si_head_queda_por_debajo() {
        assert_eq!(wip_connector_end(50, 0, 20, 30.0), Some(600.0));
    }

    #[test]
    fn sin_linea_wip_si_head_quedo_por_encima_del_tramo() {
        assert_eq!(wip_connector_end(3, 10, 30, 30.0), None);
    }

    #[test]
    fn tiempo_relativo_en_espanol() {
        assert_eq!(relative_from_diff(-10.0), "ahora mismo");
        assert_eq!(relative_from_diff(-60.0), "hace 1 minuto");
        assert_eq!(relative_from_diff(-5.0 * 60.0), "hace 5 minutos");
        assert_eq!(relative_from_diff(-3.0 * 3600.0), "hace 3 horas");
        assert_eq!(relative_from_diff(-86_400.0), "ayer");
        assert_eq!(relative_from_diff(-2.0 * 86_400.0), "anteayer");
        assert_eq!(relative_from_diff(-4.0 * 86_400.0), "hace 4 días");
        assert_eq!(relative_from_diff(-604_800.0), "la semana pasada");
        assert_eq!(relative_from_diff(-3.0 * 604_800.0), "hace 3 semanas");
        assert_eq!(relative_from_diff(-2_592_000.0), "el mes pasado");
        assert_eq!(relative_from_diff(-31_536_000.0 * 2.0), "hace 2 años");
        assert_eq!(relative_from_diff(86_400.0), "mañana");
        assert_eq!(relative_from_diff(7200.0), "dentro de 2 horas");
    }

    #[test]
    fn iniciales() {
        assert_eq!(initials("Ada Lovelace"), "AL");
        assert_eq!(initials("  linus  "), "L");
        assert_eq!(initials("josé maría  álvarez"), "JÁ");
        assert_eq!(initials(""), "?");
    }

    #[test]
    fn ancho_de_una_pagina_del_grafo() {
        use arka_contract::GraphRowDto;
        let row = |width: u32| GraphRowDto {
            hash: String::new(),
            short_hash: String::new(),
            parents: vec![],
            summary: String::new(),
            author_name: String::new(),
            author_email: String::new(),
            date: String::new(),
            refs: vec![],
            lane: 0,
            color: 0,
            edges: vec![],
            width,
            worktrees: vec![],
            unpushed: false,
            remote_only: false,
        };
        assert_eq!(page_max_width(&[]), 1);
        assert_eq!(page_max_width(&[row(0), row(3), row(2)]), 3);
    }

    #[test]
    fn colores_de_carril() {
        assert_eq!(lane_color(3), "var(--lane-3)");
        assert_eq!(lane_color(9), "var(--lane-1)");
        assert_eq!(lane_color(-1), "var(--lane-7)");
    }

    #[test]
    fn f_18_1_el_titulo_de_la_pestana_combina_rama_y_shell() {
        assert_eq!(
            terminal_title("feature/login", "zsh"),
            "feature/login · zsh"
        );
        assert_eq!(
            terminal_title("fix/123", "powershell.exe"),
            "fix/123 · powershell.exe"
        );
    }

    #[test]
    fn f_16_6_color_de_worktree_reutiliza_la_paleta() {
        assert_eq!(worktree_color(0), "var(--lane-0)");
        assert_eq!(worktree_color(7), "var(--lane-7)");
        assert_eq!(worktree_color(9), "var(--lane-1)");
    }

    #[test]
    fn hash_color_es_estable_y_como_en_js() {
        // En JS: "a" → 97 → 97 % 8 = 1; "ab" → 97*31+98 = 3105 → 1.
        assert_eq!(hash_color("a"), "var(--lane-1)");
        assert_eq!(hash_color("ab"), "var(--lane-1)");
        assert_eq!(hash_color("dev@example.com"), hash_color("dev@example.com"));
        // Desbordamiento de 32 bits sin pánico.
        let _ = hash_color(&"z".repeat(500));
    }

    #[test]
    fn f_20_5_el_aviso_prioriza_la_falta_de_identidad() {
        assert_eq!(
            identity_warning(false, None, None),
            IdentityWarning::Missing
        );
        assert_eq!(
            identity_warning(false, None, Some("work")),
            IdentityWarning::Missing,
            "sin identidad el aviso es el mismo aunque haya sugerencia"
        );
        assert_eq!(
            identity_warning(true, Some("oss"), Some("work")),
            IdentityWarning::Suggested
        );
        assert_eq!(
            identity_warning(true, Some("work"), Some("work")),
            IdentityWarning::None
        );
        assert_eq!(
            identity_warning(true, Some("work"), None),
            IdentityWarning::None
        );
    }

    #[test]
    fn fechas() {
        assert_eq!(day_parts("2024-03-05"), Some((2024, 3, 5)));
        assert_eq!(day_parts("2024-13-05"), None);
        assert_eq!(format_day("2024-03-05"), "5 mar 2024");
        assert_eq!(format_day("2024-09-30"), "30 sept 2024");
        assert_eq!(format_date_parts(2024, 3, 5, 9, 7), "05 mar 2024, 09:07");
    }

    #[test]
    fn mini_heat() {
        assert_eq!(mini_heat_level(0, 10), 0);
        assert_eq!(mini_heat_level(1, 10), 1);
        assert_eq!(mini_heat_level(5, 10), 2);
        assert_eq!(mini_heat_level(10, 10), 4);
        assert_eq!(mini_heat_level(3, 0), 4);
    }

    #[test]
    fn rutas() {
        assert_eq!(basename("/Users/ana/proyectos/arka"), "arka");
        assert_eq!(basename(r"C:\dev\arka"), "arka");
        assert_eq!(parent_dir("/Users/ana/arka"), "/Users/ana");
        assert_eq!(parent_dir(r"C:\dev\arka"), r"C:\dev");
        assert_eq!(join_target("/tmp/", "repo"), "/tmp/repo");
        assert_eq!(join_target(r"C:\dev", "repo"), r"C:\dev\repo");
        assert_eq!(join_target("", "repo"), "");
        assert_eq!(branch_path_segment("feature/login"), "feature-login");
        assert_eq!(branch_path_segment(" fix/32 bug "), "fix-32-bug");
    }

    #[test]
    fn f_13_5_propone_rama_desde_issue_con_slug_ascii() {
        assert_eq!(
            issue_branch_name(45, "Arregla el login", "feature"),
            "feature/45-arregla-el-login"
        );
        assert_eq!(
            issue_branch_name(12, "Corrige la versión Ñandú", "fix"),
            "fix/12-corrige-la-version-nandu"
        );
        assert_eq!(issue_branch_slug("  ¡¡¡  "), "issue");
        let long = issue_branch_slug(&"palabra ".repeat(20));
        assert!(long.chars().count() <= 48, "{long}");
        assert!(!long.ends_with('-'));
        assert_eq!(issue_branch_name(1, "x", ""), "feature/1-x");
    }

    #[test]
    fn f_13_5_avisa_de_nombres_de_rama_invalidos() {
        assert_eq!(branch_name_problem("feature/45-x"), None);
        for bad in ["", "mal nombre", "feature/x..y", "-x", "feature/", "@"] {
            assert!(branch_name_problem(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn f_16_7_espacio_legible_en_gb_y_tb() {
        const GB: u64 = 1024 * 1024 * 1024;
        assert_eq!(format_bytes(0), "0,0 GB");
        assert_eq!(format_bytes(5 * GB), "5,0 GB");
        assert_eq!(format_bytes(512 * GB), "512 GB");
        assert_eq!(format_bytes(2 * 1024 * GB), "2,0 TB");
        assert_eq!(format_bytes(GB / 2), "0,5 GB");
    }

    #[test]
    fn f_16_7_elige_la_unidad_mas_especifica() {
        let volumes = vec![
            VolumeDto {
                name: "Sistema".into(),
                mount_point: "/".into(),
                total_bytes: 1,
                available_bytes: 1,
                is_low_space: false,
            },
            VolumeDto {
                name: "Externo".into(),
                mount_point: "/Volumes/Externo".into(),
                total_bytes: 2,
                available_bytes: 2,
                is_low_space: false,
            },
        ];
        assert_eq!(
            volume_for_path(&volumes, "/Volumes/Externo/app.worktrees/x").map(|v| v.name.as_str()),
            Some("Externo")
        );
        assert_eq!(
            volume_for_path(&volumes, "/home/ana/app").map(|v| v.name.as_str()),
            Some("Sistema")
        );
        assert_eq!(volume_for_path(&volumes, ""), None);
        // Rutas que solo comparten prefijo textual no deben coincidir.
        assert_eq!(
            volume_for_path(&volumes, "/Volumes/Externo2/x").map(|v| v.name.as_str()),
            Some("Sistema")
        );
    }

    #[test]
    fn f_17_1_tamanos_y_ahorro_formateados() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1024), "1 KB");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(120 * 1024 * 1024), "120 MB");
        assert_eq!(format_size(84 * 1024 * 1024), "84 MB");
        assert_eq!(
            format_savings(120 * 1024 * 1024, 84 * 1024 * 1024, 30),
            "120 MB → 84 MB (−30 %)"
        );
        assert_eq!(format_savings(1024, 1024, 0), "1 KB → 1 KB (sin cambios)");
        assert_eq!(format_savings(2048, 1024, 0), "2 KB → 1 KB (−<1 %)");
    }

    #[test]
    fn f_15_la_linea_de_comando_escapa_argumentos() {
        assert_eq!(
            command_line(
                "git",
                &[
                    "commit".into(),
                    "-m".into(),
                    "hola mundo".into(),
                    "O'Brien".into()
                ]
            ),
            "git commit -m 'hola mundo' 'O'\\''Brien'"
        );
        assert_eq!(
            command_line("gh", &["pr".into(), "list".into()]),
            "gh pr list"
        );
        assert_eq!(command_line("git", &[String::new()]), "git ''");
    }

    #[test]
    fn progreso_de_git() {
        assert_eq!(
            progress_percent("Receiving objects:  42% (42/100)"),
            Some(42)
        );
        assert_eq!(progress_percent("Cloning into 'x'..."), None);
        assert_eq!(progress_percent("100% done"), Some(100));
    }

    #[test]
    fn validaciones_de_formulario() {
        assert!(email_looks_valid("ana@example.com"));
        assert!(!email_looks_valid("ana@example.c"));
        assert!(!email_looks_valid("ana example@x.com"));
        assert!(!email_looks_valid("ana@"));
        assert!(folder_name_ok("mi-proyecto"));
        assert!(!folder_name_ok("mi/proyecto"));
        assert!(!folder_name_ok(""));
    }
}

#[cfg(test)]
mod head_anchor_tests {
    use super::*;
    use arka_contract::RefLabelDto;

    fn row(lane: u32, color: u32, refs: Vec<RefLabelDto>) -> GraphRowDto {
        GraphRowDto {
            hash: format!("h{lane}{color}"),
            short_hash: String::new(),
            parents: Vec::new(),
            summary: String::new(),
            author_name: String::new(),
            author_email: String::new(),
            date: String::new(),
            refs,
            lane,
            color,
            edges: Vec::new(),
            width: 1,
            worktrees: Vec::new(),
            unpushed: false,
            remote_only: false,
        }
    }

    #[test]
    fn audit_p3_la_huella_de_la_fila_cambia_con_su_contenido() {
        let base = row(0, 1, Vec::new());
        assert_eq!(
            graph_row_fingerprint(&base),
            graph_row_fingerprint(&base.clone())
        );
        let pushed = GraphRowDto {
            unpushed: true,
            ..base.clone()
        };
        assert_ne!(graph_row_fingerprint(&base), graph_row_fingerprint(&pushed));
        let tagged = row(0, 1, vec![head()]);
        assert_ne!(graph_row_fingerprint(&base), graph_row_fingerprint(&tagged));
    }

    fn head() -> RefLabelDto {
        RefLabelDto {
            name: "HEAD".into(),
            kind: RefKind::Head,
            location: None,
            is_current: false,
        }
    }

    #[test]
    fn f_25_6_el_aviso_de_reflog_solo_tras_operaciones_que_reescriben() {
        assert!(offers_reflog_hint(HistoryRewrite::Reset { hard: true }));
        assert!(!offers_reflog_hint(HistoryRewrite::Reset { hard: false }));
        assert!(offers_reflog_hint(HistoryRewrite::Rebase {
            in_progress: false
        }));
        assert!(!offers_reflog_hint(HistoryRewrite::Rebase {
            in_progress: true
        }));
        assert!(offers_reflog_hint(HistoryRewrite::ForcePush));
    }

    #[test]
    fn f_26_4_ruta_propuesta_desde_la_url() {
        assert_eq!(
            default_submodule_path("https://github.com/org/lib.git"),
            "lib"
        );
        assert_eq!(
            default_submodule_path("git@github.com:org/theme.git/"),
            "theme"
        );
        assert_eq!(default_submodule_path("../local-lib"), "local-lib");
        assert_eq!(default_submodule_path("git@host:repo"), "repo");
        assert_eq!(default_submodule_path(""), "");
    }

    #[test]
    fn f_26_12_detecta_el_cambio_de_puntero_de_git_lfs() {
        let a = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
        let b = "9e2f001ab3aa2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
        let modified = format!(
            "diff --git a/logo.psd b/logo.psd\nindex 1..2 100644\n--- a/logo.psd\n+++ b/logo.psd\n\
             @@ -1,3 +1,3 @@\n version https://git-lfs.github.com/spec/v1\n-oid sha256:{a}\n\
             -size 1500\n+oid sha256:{b}\n+size 2048\n"
        );
        let (old, new) = lfs_pointer_change(&modified).unwrap();
        assert_eq!(
            old,
            Some(LfsPointer {
                oid: a.into(),
                size: Some(1500)
            })
        );
        assert_eq!(new.unwrap().size, Some(2048));
        // Mismo tamaño (línea de contexto) y archivo nuevo.
        let added = format!(
            "@@ -0,0 +1,3 @@\n+version https://git-lfs.github.com/spec/v1\n+oid sha256:{b}\n+size 9\n"
        );
        let (old, new) = lfs_pointer_change(&added).unwrap();
        assert_eq!(old, None);
        assert_eq!(new.unwrap().oid, b);
        let same_size = format!(
            "@@ -1,3 +1,3 @@\n version https://git-lfs.github.com/spec/v1\n-oid sha256:{a}\n+oid sha256:{b}\n size 7\n"
        );
        let (old, new) = lfs_pointer_change(&same_size).unwrap();
        assert_eq!((old.unwrap().size, new.unwrap().size), (Some(7), Some(7)));
        // Diffs normales, o con más de un archivo, no son punteros.
        assert_eq!(lfs_pointer_change("@@ -1 +1 @@\n-hola\n+adiós\n"), None);
        assert_eq!(
            lfs_pointer_change("@@ -1 +1 @@\n+oid sha256:abc\n+size 3\n"),
            None
        );
        let two = format!("diff --git a/x b/x\n{added}diff --git a/y b/y\n{added}");
        assert_eq!(lfs_pointer_change(&two), None);
    }

    #[test]
    fn f_26_12_el_puntero_lfs_no_se_duplica_con_el_visor_de_blobs() {
        let b = "9e2f001ab3aa2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
        let added = format!(
            "@@ -0,0 +1,3 @@\n+version https://git-lfs.github.com/spec/v1\n+oid sha256:{b}\n+size 9\n"
        );
        // Sin visor (no hay lados de blob): respaldo textual de F-26.12.
        assert!(lfs_pointer_fallback(&added, false).is_some());
        // Con el visor de F-37 previsualizando el archivo: solo el visor.
        assert_eq!(lfs_pointer_fallback(&added, true), None);
        assert_eq!(lfs_pointer_fallback("@@ -1 +1 @@\n-a\n+b\n", false), None);
    }

    #[test]
    fn f_26_7_detecta_el_cambio_de_puntero_de_un_submodulo() {
        let diff = "diff --git a/vendor/lib b/vendor/lib\nindex aaa..bbb 160000\n--- a/vendor/lib\n+++ b/vendor/lib\n@@ -1 +1 @@\n-Subproject commit aaaa\n+Subproject commit bbbb-dirty\n";
        assert_eq!(
            submodule_pointer_change(diff),
            Some((Some("aaaa".into()), Some("bbbb".into())))
        );
        assert_eq!(
            submodule_pointer_change("+Subproject commit cccc\n"),
            Some((None, Some("cccc".into())))
        );
        assert_eq!(submodule_pointer_change("+normal\n-line\n"), None);
    }

    #[test]
    fn f_25_5_comando_de_limpieza_del_reflog() {
        assert_eq!(
            reflog_expire_command(0),
            "git reflog expire --expire=now --expire-unreachable=now --all"
        );
        assert_eq!(
            reflog_expire_command(90),
            "git reflog expire --expire=90.days.ago --expire-unreachable=90.days.ago --all"
        );
    }

    #[test]
    fn wip_anchors_to_the_head_row_even_below_incoming_commits() {
        let rows = vec![row(1, 4, Vec::new()), row(0, 2, vec![head()])];
        assert_eq!(head_anchor(&rows), Some((1, 0, 2)));
    }

    #[test]
    fn wip_falls_back_to_the_first_row_without_head() {
        let rows = vec![row(2, 3, Vec::new()), row(0, 0, Vec::new())];
        assert_eq!(head_anchor(&rows), Some((0, 2, 3)));
        assert_eq!(head_anchor(&[]), None);
    }
    #[test]
    fn f_27_3_resalta_cada_linea_de_reglas() {
        assert_eq!(rule_line_class("", false), "rule-blank");
        assert_eq!(rule_line_class("  # build", false), "rule-comment");
        assert_eq!(rule_line_class("!keep.log", false), "rule-negation");
        assert_eq!(rule_line_class("/target/", false), "rule-pattern");
        assert_eq!(rule_line_class("*.psd filter=lfs", true), "rule-attr");
        assert_eq!(rule_line_class("[attr]bin -diff", true), "rule-macro");
        assert!(is_gitattributes("web/.gitattributes"));
        assert!(!is_gitattributes(".gitignore"));
    }

    #[test]
    fn f_27_4_comando_para_dejar_de_seguir() {
        assert_eq!(
            untrack_command(&["dist/app.js".into(), "a b.log".into()]),
            "git rm --cached -r -- dist/app.js a b.log"
        );
    }
}
