use arka_contract::ActivityCellDto;
use leptos::prelude::*;

use crate::i18n::{t, tf, ts};

use crate::format::{day_parts, format_day, mini_heat_level};

const CELL: usize = 12;
const GAP: usize = 3;
const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];
fn day_label(index: usize) -> &'static str {
    match index {
        1 => ts("heatmap.mon"),
        3 => ts("heatmap.wed"),
        5 => ts("heatmap.fri"),
        _ => "",
    }
}

/// Mapa de actividad estilo «cuadraditos» (F-03).
#[component]
pub fn Heatmap(
    weeks: Vec<Vec<ActivityCellDto>>,
    #[prop(into)] on_day: Callback<String>,
) -> impl IntoView {
    let left = 28;
    let top = 18;
    let width = left + weeks.len() * (CELL + GAP);
    let height = top + 7 * (CELL + GAP);
    let mut last_month = 0u32;
    let months = weeks
        .iter()
        .enumerate()
        .filter_map(|(x, w)| {
            let (_, m, d) = day_parts(&w.first()?.date)?;
            if m != last_month && d <= 7 {
                last_month = m;
                Some(view! {
                    <text x=left + x * (CELL + GAP) y=11 font-size=10 fill="var(--fg-2)">
                        {MONTHS[(m - 1) as usize]}
                    </text>
                })
            } else {
                None
            }
        })
        .collect_view();
    let days = (0..7)
        .enumerate()
        .map(|(y, _)| {
            view! {
                <text x=0 y=top + y * (CELL + GAP) + 10 font-size=9 fill="var(--fg-2)">
                    {day_label(y)}
                </text>
            }
        })
        .collect_view();
    let cells = weeks
        .into_iter()
        .enumerate()
        .flat_map(|(x, w)| w.into_iter().enumerate().map(move |(y, c)| (x, y, c)))
        .filter(|(_, _, c)| c.in_range)
        .map(|(x, y, c)| {
            let label = format!(
                "{}{}",
                tf("heatmap.commits", &[("n", c.count.to_string())]),
                tf("heatmap.on_date", &[("date", format_day(&c.date))])
            );
            let date = c.date.clone();
            let count = c.count;
            view! {
                <rect
                    class="heat-cell"
                    x=left + x * (CELL + GAP)
                    y=top + y * (CELL + GAP)
                    width=CELL
                    height=CELL
                    rx=3
                    fill=format!("var(--heat-{})", c.level)
                    on:click=move |_| {
                        if count > 0 {
                            on_day.run(date.clone());
                        }
                    }
                >
                    <title>{label}</title>
                </rect>
            }
        })
        .collect_view();
    view! {
        <svg width=width height=height role="img" aria-label=move || t("heatmap.map_aria")>
            {months}
            {days}
            {cells}
        </svg>
    }
}

#[component]
pub fn HeatLegend() -> impl IntoView {
    view! {
        <div class="row muted" style="font-size: 11px; gap: 4px">
            {move || t("heatmap.less")}
            {(0..5)
                .map(|l| {
                    view! {
                        <span style=format!(
                            "width: 11px; height: 11px; border-radius: 3px; background: var(--heat-{l}); display: inline-block",
                        )></span>
                    }
                })
                .collect_view()}
            {move || t("heatmap.more")}
        </div>
    }
}

/// Mini mapa de 12 semanas para las tarjetas de proyecto (F-19.1).
#[component]
pub fn MiniHeat(days: Vec<u32>) -> impl IntoView {
    let max = days.iter().copied().max().unwrap_or(0).max(1);
    view! {
        <div class="mini-heat" aria-label=move || t("heatmap.mini_aria")>
            {days
                .into_iter()
                .map(|c| {
                    view! {
                        <span
                            title=tf("heatmap.commits", &[("n", c.to_string())])
                            style=format!("background: var(--heat-{})", mini_heat_level(c, max))
                        ></span>
                    }
                })
                .collect_view()}
        </div>
    }
}
