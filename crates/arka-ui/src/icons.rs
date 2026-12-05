use leptos::prelude::*;

/// Render an icon by name. Each icon is a Lucide SVG (stroke=currentColor,
/// fill=none) placed inline. The SVG lives in crates/arka-ui/src/icons/.
#[component]
pub fn Icon(name: &'static str) -> impl IntoView {
    let svg: &str = match name {
        "folder" => include_str!("icons/folder.svg"),
        "download" => include_str!("icons/download.svg"),
        "sparkle" => include_str!("icons/sparkle.svg"),
        "star" => include_str!("icons/star.svg"),
        "card" => include_str!("icons/card.svg"),
        "menu" => include_str!("icons/menu.svg"),
        "computer" => include_str!("icons/computer.svg"),
        "cloud" => include_str!("icons/cloud.svg"),
        "gear" => include_str!("icons/gear.svg"),
        "key" => include_str!("icons/key.svg"),
        "list" => include_str!("icons/list.svg"),
        "file" => include_str!("icons/file.svg"),
        "target" => include_str!("icons/target.svg"),
        "user" => include_str!("icons/user.svg"),
        "rocket" => include_str!("icons/rocket.svg"),
        "swap" => include_str!("icons/swap.svg"),
        "note" => include_str!("icons/note.svg"),
        "chart" => include_str!("icons/chart.svg"),
        "health" => include_str!("icons/health.svg"),
        "branch" => include_str!("icons/branch.svg"),
        "check" => include_str!("icons/check.svg"),
        "close" => include_str!("icons/close.svg"),
        "refresh" => include_str!("icons/refresh.svg"),
        "arrow-up" => include_str!("icons/arrow-up.svg"),
        "arrow-down" => include_str!("icons/arrow-down.svg"),
        "bell" => include_str!("icons/bell.svg"),
        "chevron-down" => include_str!("icons/chevron-down.svg"),
        "chevron-right" => include_str!("icons/chevron-right.svg"),
        "lock" => include_str!("icons/lock.svg"),
        "stash" => include_str!("icons/stash.svg"),
        "pop" => include_str!("icons/pop.svg"),
        "tag" => include_str!("icons/tag.svg"),
        "eye" => include_str!("icons/eye.svg"),
        "filter" => include_str!("icons/filter.svg"),
        "warn" => include_str!("icons/warn.svg"),
        "search" => include_str!("icons/search.svg"),
        "plus" => include_str!("icons/plus.svg"),
        "pencil" => include_str!("icons/pencil.svg"),
        "layers" => include_str!("icons/layers.svg"),
        "memory" => include_str!("icons/memory.svg"),
        "pull-request" => include_str!("icons/pull-request.svg"),
        "external" => include_str!("icons/external.svg"),
        _ => panic!("unknown icon name: {name}"),
    };
    view! {
        <span class="icon" inner_html={svg}></span>
    }
}
