//! #392: lógica pura de la columna de conversaciones (agrupado por fecha, archivadas y
//! antigüedad del contexto). Se prueba en nativo con `cargo test -p arka-ui`.

use arka_contract::ChatConversationSummaryDto;

/// Grupo de fecha de una conversación en la columna izquierda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationGroup {
    Today,
    Last7Days,
    Older,
}

impl ConversationGroup {
    pub const ALL: [ConversationGroup; 3] = [
        ConversationGroup::Today,
        ConversationGroup::Last7Days,
        ConversationGroup::Older,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Today => "assistant.group_today",
            Self::Last7Days => "assistant.group_last7",
            Self::Older => "assistant.group_older",
        }
    }
}

/// Antigüedad legible (con i18n) del contexto indexado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextAge {
    Today,
    Days(u32),
}

/// Parte de fecha `YYYY-MM-DD` de un ISO-8601.
fn parse_ymd(iso: &str) -> Option<(i64, u32, u32)> {
    let date = iso.trim().get(..10)?;
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

/// Día civil absoluto (algoritmo de Howard Hinnant), solo para diferencias de fechas.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_day(iso: &str) -> Option<i64> {
    let (y, m, d) = parse_ymd(iso)?;
    Some(days_from_civil(y, m, d))
}

fn days_ago(iso: &str, today: (i32, u32, u32)) -> Option<i64> {
    let day = civil_day(iso)?;
    let now = days_from_civil(i64::from(today.0), today.1, today.2);
    Some((now - day).max(0))
}

/// Agrupa las conversaciones activas por fecha (Hoy, Últimos 7 días, anteriores),
/// conservando el orden recibido y omitiendo los grupos vacíos.
pub fn group_conversations(
    conversations: &[ChatConversationSummaryDto],
    today: (i32, u32, u32),
) -> Vec<(ConversationGroup, Vec<ChatConversationSummaryDto>)> {
    let bucket = |iso: &str| match days_ago(iso, today) {
        Some(0) | None => {
            if civil_day(iso).is_some() {
                ConversationGroup::Today
            } else {
                ConversationGroup::Older
            }
        }
        Some(1..=7) => ConversationGroup::Last7Days,
        Some(_) => ConversationGroup::Older,
    };
    ConversationGroup::ALL
        .into_iter()
        .map(|group| {
            let items: Vec<_> = conversations
                .iter()
                .filter(|c| !c.archived && bucket(&c.updated_at) == group)
                .cloned()
                .collect();
            (group, items)
        })
        .filter(|(_, items)| !items.is_empty())
        .collect()
}

/// Conversaciones archivadas, en el orden recibido.
pub fn archived_conversations(
    conversations: &[ChatConversationSummaryDto],
) -> Vec<ChatConversationSummaryDto> {
    conversations
        .iter()
        .filter(|c| c.archived)
        .cloned()
        .collect()
}

/// Número de conversaciones archivadas para el contador fijo de abajo.
pub fn archived_count(conversations: &[ChatConversationSummaryDto]) -> usize {
    conversations.iter().filter(|c| c.archived).count()
}

/// Antigüedad del contexto indexado (p. ej. «hace 2 d»).
pub fn context_age(iso: &str, today: (i32, u32, u32)) -> Option<ContextAge> {
    match days_ago(iso, today)? {
        0 => Some(ContextAge::Today),
        n => Some(ContextAge::Days(u32::try_from(n).unwrap_or(u32::MAX))),
    }
}

/// F-12.10: una respuesta guardada sin el panel se muestra si su conversación es la abierta o si el
/// panel está vacío; nunca sustituye a otra conversación.
pub fn shows_late_reply(open: Option<&str>, empty: bool, replied: &str) -> bool {
    match open {
        Some(open) => open == replied,
        None => empty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(id: &str, updated: &str, archived: bool) -> ChatConversationSummaryDto {
        ChatConversationSummaryDto {
            id: id.into(),
            repo: "/r".into(),
            title: format!("Conversación {id}"),
            created_at: "2026-12-01T10:00:00.000Z".into(),
            updated_at: updated.into(),
            message_count: 1,
            attachment_count: 0,
            archived,
        }
    }

    #[test]
    fn f_12_10_la_respuesta_tardia_no_pisa_otra_conversacion() {
        assert!(shows_late_reply(Some("c1"), false, "c1"));
        assert!(shows_late_reply(None, true, "c1"));
        assert!(!shows_late_reply(Some("c2"), false, "c1"));
        assert!(
            !shows_late_reply(None, false, "c1"),
            "hay una pregunta en marcha"
        );
    }

    #[test]
    fn i392_agrupa_por_fecha_y_oculta_grupos_vacios() {
        let list = vec![
            conv("hoy", "2026-12-18T09:00:00.000Z", false),
            conv("ayer", "2026-12-17T09:00:00.000Z", false),
            conv("semana", "2026-12-12T09:00:00.000Z", false),
            conv("viejo", "2026-11-30T09:00:00.000Z", false),
            conv("arch", "2026-12-18T08:00:00.000Z", true),
        ];
        let groups = group_conversations(&list, (2026, 12, 18));
        assert_eq!(
            groups
                .iter()
                .map(|(g, items)| (*g, items.iter().map(|c| c.id.as_str()).collect::<Vec<_>>()))
                .collect::<Vec<_>>(),
            vec![
                (ConversationGroup::Today, vec!["hoy"]),
                (ConversationGroup::Last7Days, vec!["ayer", "semana"]),
                (ConversationGroup::Older, vec!["viejo"]),
            ]
        );
        assert_eq!(
            ConversationGroup::Today.label_key(),
            "assistant.group_today"
        );
        let solo_viejos =
            group_conversations(&[conv("v", "2020-01-01T00:00:00Z", false)], (2026, 12, 18));
        assert_eq!(solo_viejos.len(), 1);
        assert_eq!(solo_viejos[0].0, ConversationGroup::Older);
        // Fechas inválidas no rompen la lista: van a anteriores.
        let mala = group_conversations(&[conv("x", "no-es-fecha", false)], (2026, 12, 18));
        assert_eq!(mala[0].0, ConversationGroup::Older);
        // Fechas futuras cuentan como hoy.
        let futura =
            group_conversations(&[conv("f", "2026-12-20T00:00:00Z", false)], (2026, 12, 18));
        assert_eq!(futura[0].0, ConversationGroup::Today);
    }

    #[test]
    fn i392_separa_archivadas_por_repo_y_orden() {
        let list = vec![
            conv("a", "2026-12-18T09:00:00Z", false),
            conv("b", "2026-12-17T09:00:00Z", true),
            conv("c", "2026-12-16T09:00:00Z", true),
        ];
        let archived = archived_conversations(&list);
        assert_eq!(
            archived.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec!["b", "c"]
        );
        assert_eq!(archived_count(&list), 2);
        assert_eq!(archived_count(&list[..1]), 0);
    }

    #[test]
    fn i392_antiguedad_del_contexto_en_dias() {
        assert_eq!(
            context_age("2026-12-18T09:00:00.000Z", (2026, 12, 18)),
            Some(ContextAge::Today)
        );
        assert_eq!(
            context_age("2026-12-16T09:00:00.000Z", (2026, 12, 18)),
            Some(ContextAge::Days(2))
        );
        assert_eq!(
            context_age("2026-12-20T09:00:00.000Z", (2026, 12, 18)),
            Some(ContextAge::Today),
            "fecha futura"
        );
        assert_eq!(context_age("basura", (2026, 12, 18)), None);
    }
}
