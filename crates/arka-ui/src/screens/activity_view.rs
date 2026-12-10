use arka_contract::{HistoryFilterDto, InsightsActivity, VcAuthors};
use leptos::prelude::*;

use crate::components::heatmap::{HeatLegend, Heatmap};
use crate::components::ui::{Avatar, Empty, ViewHeader};
use crate::format::format_day;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{RepoView, Store};
use crate::util::use_async;

/// F-03 Mapa de actividad + clic en un día → filtra el grafo.
#[component]
pub fn ActivityView(repo: String) -> impl IntoView {
    let store = Store::get();
    let state = store.repo(&repo);
    let path = StoredValue::new(repo);
    let author = RwSignal::new(String::new());
    let data = use_async(move || {
        state.tick.track();
        let a = author.get();
        call(InsightsActivity {
            repo: path.get_value(),
            author: (!a.is_empty()).then_some(a),
            end: None,
        })
    });
    let authors = use_async(move || {
        call(VcAuthors {
            repo: path.get_value(),
        })
    });

    let open_day = Callback::new(move |day: String| {
        let a = author.get_untracked();
        let p = path.get_value();
        store.set_filter(
            &p,
            HistoryFilterDto {
                since: Some(day.clone()),
                until: Some(day),
                author: (!a.is_empty()).then_some(a),
                ..Default::default()
            },
        );
        store.set_view(&p, RepoView::Graph);
    });

    move || {
        let Some(d) = data.data.get() else {
            return if data.loading.get() {
                view! { <Empty title=move || t("activity.loading") /> }.into_any()
            } else {
                ().into_any()
            };
        };
        let busiest_label = match &d.busiest_day {
            Some(b) => tf("activity.busiest", &[("date", format_day(&b.date))]),
            None => t("activity.busiest_plain"),
        };
        let total = d.total;
        let top = d.top_authors.first().map_or(1, |a| a.commits.max(1));
        let authors_view = (!d.top_authors.is_empty()).then(|| {
            let rows = d
                .top_authors
                .iter()
                .map(|a| {
                    let pct = f64::from(a.commits) / f64::from(top) * 100.0;
                    view! {
                        <div class="row">
                            <Avatar name=a.name.clone() email=a.email.clone() size=26 />
                            <strong>{a.name.clone()}</strong>
                            <span class="muted">{a.email.clone()}</span>
                            <div class="grow bar" style="max-width: 300px">
                                <div style=format!("width: {pct}%; background: var(--heat-3)")></div>
                            </div>
                            <span>{a.commits}</span>
                        </div>
                    }
                })
                .collect_view();
            view! {
                <h3>{move || t("activity.top_authors")}</h3>
                <div class="col">{rows}</div>
            }
        });
        view! {
            <div class="activity">
                <ViewHeader
                    title=move || t("repo.activity")
                    description=Signal::derive(move || Some(tf("activity.total", &[("n", total.to_string())])))
                    icon="chart"
                    class="activity-head"
                >
                    <select
                        class="input"
                        style="width: 260px"
                        on:change=move |e| author.set(event_target_value(&e))
                        aria-label=move || t("activity.filter")
                    >
                        <option value="" prop:selected=move || author.with(String::is_empty)>
                            {move || t("activity.all_authors")}
                        </option>
                        {move || {
                            authors
                                .data
                                .get()
                                .unwrap_or_default()
                                .into_iter()
                                .map(|a| {
                                    let email = a.email.clone();
                                    view! {
                                        <option value=a.email.clone() prop:selected=move || author.with(|x| *x == email)>
                                            {format!("{} — {}", a.name, a.email)}
                                        </option>
                                    }
                                })
                                .collect_view()
                        }}
                    </select>
                </ViewHeader>
                <div class="stats">
                    <div class="stat">
                        <div class="v">{d.total}</div>
                        <div class="l">{move || t("activity.commits")}</div>
                    </div>
                    <div class="stat">
                        <div class="v"><Icon name="chart" /> " " {d.streaks.current}</div>
                        <div class="l">{move || t("activity.current_streak")}</div>
                    </div>
                    <div class="stat">
                        <div class="v">{d.streaks.longest}</div>
                        <div class="l">{move || t("activity.longest_streak")}</div>
                    </div>
                    <div class="stat">
                        <div class="v">{d.busiest_day.as_ref().map_or(0, |b| b.count)}</div>
                        <div class="l">{busiest_label}</div>
                    </div>
                </div>
                <div style="overflow-x: auto; padding: 16px; border: 1px solid var(--border); border-radius: 12px; background: var(--bg-1)">
                    <Heatmap weeks=d.weeks.clone() on_day=open_day />
                    <div class="row" style="justify-content: space-between; margin-top: 8px">
                        <span class="muted" style="font-size: 12px">
                            {move || t("activity.hint")}
                        </span>
                        <HeatLegend />
                    </div>
                </div>
                {authors_view}
            </div>
        }
        .into_any()
    }
}
