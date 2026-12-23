//! Video categories: the label, the picker used when editing a video and the
//! manager in Settings (rename, change color, delete).

use enxame_shared::Category;
use leptos::{prelude::*, task::spawn_local};

use crate::{api, state::use_store};

/// Color used when the category has none of its own.
const DEFAULT_COLOR: &str = "#ffb000";

pub fn chip_style(color: &str) -> String {
    // The color comes from the backend already validated as `#rrggbb` (or empty).
    let c = if color.is_empty() { DEFAULT_COLOR } else { color };
    format!("--chip: {c}")
}

/// A video's categories as colored dots with the name, in the order of the global list.
pub fn dots_for(ids: &[i64], all: &[Category]) -> impl IntoView {
    all.iter()
        .filter(|c| ids.contains(&c.id))
        .map(|c| view! { <span class="dot-label" style=chip_style(&c.color)>{c.name.clone()}</span> })
        .collect_view()
}

/// Turns a video's categories on and off and creates new ones.
///
/// `on_change` receives the whole new list; saving it is up to whoever uses the picker.
#[component]
pub fn CategoryPicker(selected: Signal<Vec<i64>>, on_change: Callback<Vec<i64>>) -> impl IntoView {
    let store = use_store();
    let new_name = RwSignal::new(String::new());

    let toggle = move |id: i64| {
        let mut ids = selected.get_untracked();
        match ids.iter().position(|x| *x == id) {
            Some(p) => {
                ids.remove(p);
            }
            None => ids.push(id),
        }
        on_change.run(ids);
    };
    let create = move || {
        let name = new_name.get_untracked();
        if name.trim().is_empty() {
            return;
        }
        spawn_local(async move {
            match api::create_category(&name, "").await {
                Ok(c) => {
                    new_name.set(String::new());
                    store.reload_categories();
                    let mut ids = selected.get_untracked();
                    if !ids.contains(&c.id) {
                        ids.push(c.id);
                        on_change.run(ids);
                    }
                }
                Err(e) => store.error(e),
            }
        });
    };

    view! {
        <div class="field">
            <span class="field-label">{move || store.t().categories}</span>
            <div class="chips">
                <For
                    each=move || store.categories.get()
                    key=|c| (c.id, c.name.clone(), c.color.clone())
                    let:c
                >
                    {
                        let id = c.id;
                        view! {
                            <button
                                type="button"
                                class="chip chip-btn"
                                class:selected=move || selected.with(|s| s.contains(&id))
                                aria-pressed=move || selected.with(|s| s.contains(&id)).to_string()
                                style=chip_style(&c.color)
                                on:click=move |_| toggle(id)
                            >
                                {c.name.clone()}
                            </button>
                        }
                    }
                </For>
            </div>
            // Not a <form>: the picker sits inside the video's form.
            <div class="inline-form">
                <input
                    prop:value=move || new_name.get()
                    on:input=move |ev| new_name.set(event_target_value(&ev))
                    on:keydown=move |ev| if ev.key() == "Enter" { ev.prevent_default(); create(); }
                    placeholder=move || store.t().new_category
                    aria-label=move || store.t().new_category
                    maxlength="60"
                />
                <button type="button" class="btn small" on:click=move |_| create()>{move || store.t().add}</button>
            </div>
        </div>
    }
}

/// Category list in Settings.
#[component]
pub fn CategoriesManager() -> impl IntoView {
    let store = use_store();
    view! {
        <div class="field">
            <Show
                when=move || !store.categories.with(|c| c.is_empty())
                fallback=move || view! { <p class="hint">{move || store.t().no_categories}</p> }
            >
                <ul class="category-list">
                    <For
                        each=move || store.categories.get()
                        key=|c| (c.id, c.name.clone(), c.color.clone(), c.item_count)
                        let:c
                    >
                        <CategoryRow category=c/>
                    </For>
                </ul>
            </Show>
        </div>
    }
}

#[component]
fn CategoryRow(category: Category) -> impl IntoView {
    let store = use_store();
    let id = category.id;
    let name = RwSignal::new(category.name.clone());
    let color = StoredValue::new(category.color.clone());
    let saved_name = StoredValue::new(category.name.clone());
    let confirm_delete = RwSignal::new(false);
    let count = category.item_count as usize;

    let save = move |new_color: Option<String>| {
        let n = name.get_untracked();
        let c = new_color.unwrap_or_else(|| color.get_value());
        if n.trim().is_empty() {
            name.set(saved_name.get_value());
            return;
        }
        if n == saved_name.get_value() && c == color.get_value() {
            return;
        }
        spawn_local(async move {
            match api::update_category(id, &n, &c).await {
                Ok(_) => store.reload_categories(),
                Err(e) => {
                    name.set(saved_name.get_value());
                    store.error(e);
                }
            }
        });
    };
    let delete = move |_| {
        if !confirm_delete.get_untracked() {
            confirm_delete.set(true);
            return;
        }
        spawn_local(async move {
            match api::delete_category(id).await {
                Ok(()) => {
                    store.reload_categories();
                    // Libraries show their videos' categories.
                    store.reload_libraries();
                }
                Err(e) => store.error(e),
            }
        });
    };

    view! {
        <li class="category-row">
            <input
                type="color"
                class="color-input"
                prop:value=if category.color.is_empty() { DEFAULT_COLOR.to_string() } else { category.color.clone() }
                on:change=move |ev| save(Some(event_target_value(&ev)))
                title=move || store.t().category_color
                aria-label=move || store.t().category_color
            />
            <input
                prop:value=move || name.get()
                on:input=move |ev| name.set(event_target_value(&ev))
                on:blur=move |_| save(None)
                on:keydown=move |ev| if ev.key() == "Enter" { ev.prevent_default(); save(None); }
                aria-label=move || store.t().name
                maxlength="60"
            />
            <span class="category-count">{move || (store.t().videos)(count)}</span>
            <button type="button" class="btn small ghost" class:danger=move || confirm_delete.get() on:click=delete>
                {move || if confirm_delete.get() { store.t().confirm_delete } else { store.t().delete }}
            </button>
        </li>
    }
}
