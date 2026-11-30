//! Casos de uso de `insights` (F-03).

use std::collections::HashMap;
use std::sync::Arc;

use arka_contract::{ActivityDto, AuthorDto, InsightsActivity};
use async_trait::async_trait;

use crate::insights::domain::{add_days, build_activity_calendar, parse_day, to_day};
use crate::shared::{AppResult, Clock, Ctx, Handler};
use crate::version_control::application::ports::{CommitDate, CommitHistoryReader};

/// Semanas del mapa de actividad (un año completo alineado a domingo).
pub const ACTIVITY_WEEKS: u32 = 53;
pub const TOP_AUTHORS: usize = 5;

/// Agrupa por email en minúsculas conservando el primer nombre/email vistos; orden por commits (estable).
fn top_authors(dates: &[CommitDate]) -> Vec<AuthorDto> {
    let mut authors: Vec<AuthorDto> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for d in dates {
        let i = *index
            .entry(d.author_email.to_lowercase())
            .or_insert_with(|| {
                authors.push(AuthorDto {
                    name: d.author_name.clone(),
                    email: d.author_email.clone(),
                    commits: 0,
                });
                authors.len() - 1
            });
        authors[i].commits += 1;
    }
    authors.sort_by_key(|a| std::cmp::Reverse(a.commits));
    authors.truncate(TOP_AUTHORS);
    authors
}

/// F-03: mapa de actividad, rachas y autores más activos.
pub struct ActivityQueryHandler {
    history: Arc<dyn CommitHistoryReader>,
    clock: Arc<dyn Clock>,
}

impl ActivityQueryHandler {
    pub fn new(history: Arc<dyn CommitHistoryReader>, clock: Arc<dyn Clock>) -> Self {
        Self { history, clock }
    }
}

#[async_trait]
impl Handler<InsightsActivity> for ActivityQueryHandler {
    async fn handle(&self, p: InsightsActivity, _ctx: &Ctx) -> AppResult<ActivityDto> {
        let end = match &p.end {
            Some(day) => parse_day(day)?,
            None => self.clock.now().date_naive(),
        };
        let since = to_day(add_days(end, -7 * i64::from(ACTIVITY_WEEKS)));
        let dates = self
            .history
            .commit_dates(&p.repo, p.author.as_deref(), &since)
            .await?;
        let days: Vec<&str> = dates
            .iter()
            .map(|d| d.date.get(..10).unwrap_or(&d.date))
            .collect();
        let cal = build_activity_calendar(&days, end, ACTIVITY_WEEKS);
        Ok(ActivityDto {
            weeks: cal.weeks,
            total: cal.total,
            max: cal.max,
            busiest_day: cal.busiest_day,
            streaks: cal.streaks,
            top_authors: top_authors(&dates),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arka_contract::{AuthorDto, InsightsActivity};

    use super::*;
    use crate::shared::FixedClock;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeHistory;
    use crate::version_control::application::ports::CommitDate;

    fn date(date: &str, name: &str, email: &str) -> CommitDate {
        CommitDate {
            date: date.into(),
            author_name: name.into(),
            author_email: email.into(),
        }
    }

    fn msg(end: Option<&str>) -> InsightsActivity {
        InsightsActivity {
            repo: "/r".into(),
            author: Some("ana".into()),
            end: end.map(str::to_string),
        }
    }

    #[test]
    fn f_03_construye_el_calendario_y_el_top_de_autores() {
        let mut h = FakeHistory::new();
        h.dates = vec![
            date("2026-11-28T10:00:00+01:00", "Ana", "ana@x.com"),
            date("2026-11-28T11:00:00+01:00", "Ana", "ANA@x.com"),
            date("2026-11-27T11:00:00+01:00", "Luis", "luis@y.com"),
        ];
        let h = Arc::new(h);
        let handler =
            ActivityQueryHandler::new(h.clone(), Arc::new(FixedClock::at("2026-11-29T12:00:00Z")));
        let a = run(&handler, msg(None)).unwrap();
        assert_eq!(a.total, 3);
        assert_eq!(a.weeks.len(), 53);
        assert_eq!(
            a.top_authors[0],
            AuthorDto {
                name: "Ana".into(),
                email: "ana@x.com".into(),
                commits: 2
            }
        );
        assert_eq!(a.top_authors[1].commits, 1);
        assert_eq!(a.streaks.current, 2);
        assert_eq!(
            *h.last_dates_query.lock().unwrap(),
            Some((Some("ana".to_string()), "2025-11-23".to_string()))
        );
    }

    #[test]
    fn f_03_top_5_autores_y_fin_explicito() {
        let mut h = FakeHistory::new();
        h.dates = (0..7)
            .flat_map(|i| {
                (0..=i).map(move |_| {
                    date(
                        "2026-01-10T00:00:00Z",
                        &format!("A{i}"),
                        &format!("a{i}@x.com"),
                    )
                })
            })
            .collect();
        let handler = ActivityQueryHandler::new(
            Arc::new(h),
            Arc::new(FixedClock::at("2026-11-29T12:00:00Z")),
        );
        let a = run(&handler, msg(Some("2026-01-10"))).unwrap();
        assert_eq!(
            a.top_authors
                .iter()
                .map(|x| x.name.as_str())
                .collect::<Vec<_>>(),
            ["A6", "A5", "A4", "A3", "A2"]
        );
        assert_eq!(a.busiest_day.unwrap().count, 28);
        let e = run(&handler, msg(Some("ayer"))).unwrap_err();
        assert_eq!(e.code, "insights.invalid-date");
    }
}
