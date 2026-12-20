//! Selector común de commits locales. Solo el filtro de revisados consulta el índice local.
use crate::{
    i18n::t,
    icons::Icon,
    ipc::call,
    review::pull_number,
    store::{load_pref, save_pref},
    util::{relative_time, use_async},
};
use arka_contract::{GraphRowDto, VcHistory};
use leptos::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Choice {
    pub hash: String,
    pub parent: Option<String>,
    pub summary: String,
    pub author: String,
    pub date: String,
    pub pr: Option<u32>,
}
impl From<GraphRowDto> for Choice {
    fn from(row: GraphRowDto) -> Self {
        Self {
            hash: row.hash,
            parent: row.parents.into_iter().next(),
            pr: pull_number(&row.summary),
            summary: row.summary,
            author: row.author_name,
            date: row.date,
        }
    }
}

fn completed(repo: &str) -> Vec<Choice> {
    load_pref(&format!("arka.review.done:{repo}"))
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

pub fn record(repo: &str, commit: &Choice, done: bool) {
    let mut list = completed(repo);
    list.retain(|c| c.hash != commit.hash);
    if done {
        list.insert(0, commit.clone());
    }
    if let Ok(value) = serde_json::to_string(&list) {
        save_pref(&format!("arka.review.done:{repo}"), &value);
    }
}

#[component]
pub fn CommitPicker(
    repo: String,
    #[prop(optional)] reviewing: bool,
    #[prop(into)] choose: Callback<Choice>,
) -> impl IntoView {
    let path = StoredValue::new(repo);
    let query = RwSignal::new(String::new());
    let done = RwSignal::new(false);
    let limit = RwSignal::new(60u32);
    let saved = StoredValue::new(if reviewing {
        completed(&path.get_value())
    } else {
        vec![]
    });
    let history = use_async(move || {
        call(VcHistory {
            repo: path.get_value(),
            filter: Default::default(),
            skip: 0,
            limit: limit.get(),
        })
    });
    let topics = Memo::new(move |_| {
        history.data.with(|data| {
            let Some(page) = data.as_ref().filter(|_| reviewing) else {
                return BTreeMap::new();
            };
            crate::review::merged_topics(page.rows.iter().map(|r| {
                (
                    r.hash.as_str(),
                    r.parents.iter().map(String::as_str),
                    r.summary.as_str(),
                )
            }))
            .into_iter()
            .map(|(hash, n)| (hash.to_owned(), n))
            .collect()
        })
    });
    let choices = move || {
        let q = query.get().trim().to_lowercase();
        let mut rows: Vec<Choice> = if done.get() {
            saved.get_value()
        } else {
            history
                .data
                .get()
                .map(|p| p.rows.into_iter().map(Choice::from).collect())
                .unwrap_or_default()
        };
        let mut groups: Vec<(Option<u32>, Vec<Choice>)> = vec![];
        let known: BTreeMap<_, _> =
            saved.with_value(|items| items.iter().map(|c| (c.hash.clone(), c.pr)).collect());
        for mut c in rows.drain(..) {
            if reviewing {
                c.pr =
                    c.pr.or_else(|| topics.with(|m| m.get(&c.hash).copied()))
                        .or_else(|| known.get(&c.hash).copied().flatten())
                        .or_else(|| {
                            load_pref(&format!("arka.review.pr:{}:{}", path.get_value(), c.hash))?
                                .parse()
                                .ok()
                        });
            }
            if !q.is_empty()
                && !format!(
                    "{} {} {} #{}",
                    c.hash,
                    c.summary,
                    c.author,
                    c.pr.unwrap_or_default()
                )
                .to_lowercase()
                .contains(&q)
            {
                continue;
            }
            let key = if reviewing { c.pr } else { None };
            if let Some((_, list)) = groups.iter_mut().find(|(k, _)| *k == key) {
                list.push(c);
            } else {
                groups.push((key, vec![c]));
            }
        }
        if groups.is_empty() {
            return view!{<p class="muted">{move || if history.loading.get(){t("review.loading")}else{t("visual.none")}}</p>}.into_any();
        }
        groups.into_iter().map(|(pr,items)|view!{
            <section class="choice-group">
                {reviewing.then(||view!{<h3><Icon name="pull-request" />{pr.map(|n|format!("PR #{n}")).unwrap_or_else(||t("visual.unlinked"))}<span class="badge">{items.len()}</span></h3>})}
                {items.into_iter().map(|c|{
                    let reviewed=known.contains_key(&c.hash);
                    let choice=c.clone();
                    let disabled=reviewing && c.parent.is_none();
                    let title=if disabled{t("visual.root")}else{c.summary.clone()};
                    view!{<button class="commit-choice" type="button" disabled=disabled title=title on:click=move |_|choose.run(choice.clone())>
                        <Icon name="commit" />
                        <code>{c.hash.chars().take(7).collect::<String>()}</code>
                        <span class="ellipsis">{c.summary.clone()}</span>
                        {reviewed.then(||view!{<span class="badge up">{move ||t("review.reviewed")}</span>})}
                        <small class="muted">{format!("{} · {}",c.author,relative_time(&c.date))}</small>
                    </button>}
                }).collect_view()}
            </section>
        }).collect_view().into_any()
    };
    view! {
        <div class="commit-picker">
            <div class="choice-tools">
                {reviewing.then(||view!{
                    <div class="segmented">
                        <button class="segmented-option" aria-pressed=move ||(!done.get()).to_string() on:click=move |_|done.set(false)>{move ||t("visual.recent")}</button>
                        <button class="segmented-option review-completed" aria-pressed=move ||done.get().to_string() on:click=move |_|done.set(true)>{move ||t("visual.done")}</button>
                    </div>
                })}
                <input type="search" class="input grow" aria-label=move ||t("visual.search") placeholder=move ||t("visual.search") on:input=move |e|query.set(event_target_value(&e))/>
            </div>
            {move ||history.error.get().map(|e|view!{<p role="alert">{e.message}</p>})}
            {choices}
            <Show when=move || !done.get() && history.data.with(|p|p.as_ref().is_some_and(|p|p.has_more))>
                <button class="btn" disabled=move ||history.loading.get() on:click=move |_|limit.update(|n|*n+=60)>{move ||t("visual.more")}</button>
            </Show>
        </div>
    }
}
