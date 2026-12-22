use enxame_shared::LibraryItem;
use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    format::human_bytes,
    state::{use_store, View},
    views::player::open_player,
};

#[component]
pub fn LibraryView(id: i64) -> impl IntoView {
    let store = use_store();
    let items: RwSignal<Option<Result<Vec<LibraryItem>, String>>> = RwSignal::new(None);
    let editing = RwSignal::new(false);
    let name = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let confirm_delete = RwSignal::new(false);

    let load = move || spawn_local(async move { items.set(Some(api::library_items(id).await)) });
    load();

    let library = Memo::new(move |_| store.libraries.get().into_iter().find(|l| l.id == id));

    let start_edit = move |_| {
        if let Some(l) = library.get_untracked() {
            name.set(l.name);
            description.set(l.description);
            editing.set(true);
        }
    };
    let save = move || {
        spawn_local(async move {
            match api::update_library(id, &name.get_untracked(), &description.get_untracked()).await
            {
                Ok(_) => {
                    editing.set(false);
                    store.reload_libraries();
                }
                Err(e) => store.error(e),
            }
        });
    };
    let export = move |_| {
        spawn_local(async move {
            match api::export_library(Some(id)).await {
                Ok(Some(path)) => store.notify((store.tu().library_saved_to)(&path)),
                Ok(None) => {}
                Err(e) => store.error(e),
            }
        });
    };
    let delete = move |_| {
        if !confirm_delete.get_untracked() {
            confirm_delete.set(true);
            return;
        }
        spawn_local(async move {
            match api::delete_library(id).await {
                Ok(()) => {
                    store.reload_libraries();
                    store.navigate(View::Home);
                }
                Err(e) => store.error(e),
            }
        });
    };

    view! {
        <section class="page">
            <header class="page-head">
                <Show
                    when=move || editing.get()
                    fallback=move || view! {
                        <h1 class="truncate">{move || library.get().map(|l| l.name).unwrap_or_default()}</h1>
                        <p class="muted">
                            {move || {
                                let videos = store.t().videos;
                                library.get().map(|l| if l.description.is_empty() { videos(l.item_count as usize) } else { format!("{} · {}", l.description, videos(l.item_count as usize)) }).unwrap_or_default()
                            }}
                        </p>
                    }
                >
                    <form class="edit-form" on:submit=move |ev| { ev.prevent_default(); save(); }>
                        <input prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev)) aria-label=move || store.t().name/>
                        <input prop:value=move || description.get() on:input=move |ev| description.set(event_target_value(&ev)) placeholder=move || store.t().description_optional aria-label=move || store.t().description/>
                        <div class="row-actions">
                            <button class="btn primary small" type="submit">{move || store.t().save}</button>
                            <button class="btn ghost small" type="button" on:click=move |_| editing.set(false)>{move || store.t().cancel}</button>
                        </div>
                    </form>
                </Show>
            </header>

            <div class="toolbar">
                <button class="btn ghost small" on:click=start_edit>{move || store.t().rename}</button>
                <button class="btn ghost small" on:click=export>{move || store.t().export_library}</button>
                <button class="btn small" class:danger=move || confirm_delete.get() on:click=delete>
                    {move || if confirm_delete.get() { store.t().confirm_delete } else { store.t().delete }}
                </button>
            </div>

            {move || match items.get() {
                None => view! { <p class="muted">{move || store.t().loading}</p> }.into_any(),
                Some(Err(e)) => view! { <p class="error-text">{e}</p> }.into_any(),
                Some(Ok(list)) if list.is_empty() => view! {
                    <p class="muted empty">{move || store.t().library_empty}</p>
                }.into_any(),
                Some(Ok(list)) => view! {
                    <ul class="rows">
                        {list.into_iter().map(|item| view! { <ItemRow item=item on_change=Callback::new(move |_| { load(); store.reload_libraries(); })/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ItemRow(item: LibraryItem, on_change: Callback<()>) -> impl IntoView {
    let store = use_store();
    let editing = RwSignal::new(false);
    let title = RwSignal::new(item.title.clone());
    let notes = RwSignal::new(item.notes.clone());
    let item = StoredValue::new(item);

    let save = move || {
        let id = item.with_value(|i| i.id);
        spawn_local(async move {
            match api::update_library_item(id, &title.get_untracked(), &notes.get_untracked()).await
            {
                Ok(()) => {
                    editing.set(false);
                    on_change.run(());
                }
                Err(e) => store.error(e),
            }
        });
    };
    let remove = move |_| {
        let id = item.with_value(|i| i.id);
        spawn_local(async move {
            match api::remove_library_item(id).await {
                Ok(()) => on_change.run(()),
                Err(e) => store.error(e),
            }
        });
    };
    let play = move |_| {
        let (h, idx, t) = item.with_value(|i| (i.info_hash.clone(), i.file_index, i.title.clone()));
        open_player(h, idx, Some(t));
    };

    view! {
        <li class="row">
            <Show
                when=move || editing.get()
                fallback=move || {
                    let i = item.get_value();
                    view! {
                        <div class="row-main">
                            <span class="row-title truncate">{i.title.clone()}</span>
                            <span class="muted small truncate">{format!("{} · {}", i.torrent_name, human_bytes(i.size))}</span>
                            <Show when={let has = !i.notes.is_empty(); move || has}>
                                <span class="small notes">{i.notes.clone()}</span>
                            </Show>
                        </div>
                        <div class="row-actions">
                            <button class="btn primary small" on:click=play>{move || store.t().play_here}</button>
                            <button class="btn ghost small" on:click=move |_| editing.set(true)>{move || store.t().edit}</button>
                            <button class="icon-btn" title=move || store.t().remove_from_library aria-label=move || store.t().remove_from_library on:click=remove>"×"</button>
                        </div>
                    }
                }
            >
                <form class="edit-form grow" on:submit=move |ev| { ev.prevent_default(); save(); }>
                    <input prop:value=move || title.get() on:input=move |ev| title.set(event_target_value(&ev)) aria-label=move || store.t().title/>
                    <input prop:value=move || notes.get() on:input=move |ev| notes.set(event_target_value(&ev)) placeholder=move || store.t().notes aria-label=move || store.t().notes/>
                    <div class="row-actions">
                        <button class="btn primary small" type="submit">{move || store.t().save}</button>
                        <button class="btn ghost small" type="button" on:click=move |_| editing.set(false)>{move || store.t().cancel}</button>
                    </div>
                </form>
            </Show>
        </li>
    }
}
