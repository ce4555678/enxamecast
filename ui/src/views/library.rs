//! Library: cover, category filter and the poster shelf.

use std::collections::HashMap;

use enxame_shared::{Library, LibraryItem};
use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    components::{
        categories::{dots_for, CategoryPicker},
        dialog::Dialog,
        poster::{glyph, Glyph, Poster},
    },
    state::{use_store, View},
    views::player::open_player,
};

/// Poster of each video, by (info_hash, file_index).
type Posters = HashMap<(String, usize), String>;

#[component]
pub fn LibraryView(id: i64) -> impl IntoView {
    let store = use_store();
    let items: RwSignal<Option<Result<Vec<LibraryItem>, String>>> = RwSignal::new(None);
    let posters: RwSignal<Posters> = RwSignal::new(HashMap::new());
    // Category chosen in the filter (`None` shows all videos).
    let filter: RwSignal<Option<i64>> = RwSignal::new(None);
    let cover: RwSignal<Option<String>> = RwSignal::new(None);
    let editing_library = RwSignal::new(false);
    let editing_item: RwSignal<Option<LibraryItem>> = RwSignal::new(None);

    let load = move || {
        spawn_local(async move {
            let result = api::library_items(id).await;
            // The posters come from each torrent's information (one call per torrent).
            if let Ok(list) = &result {
                let mut hashes: Vec<String> = list.iter().map(|i| i.info_hash.clone()).collect();
                hashes.sort();
                hashes.dedup();
                let mut found = HashMap::new();
                for h in hashes {
                    if let Ok(metas) = api::media_meta(&h).await {
                        for m in metas {
                            if let Some(p) = m.poster {
                                found.insert((m.info_hash, m.file_index), p);
                            }
                        }
                    }
                }
                let _ = posters.try_set(found);
            }
            let _ = items.try_set(Some(result));
        })
    };
    load();

    let library = Memo::new(move |_| store.libraries.get().into_iter().find(|l| l.id == id));

    // The cover is requested separately. Reloads when the library changes (`updated_at`).
    Effect::new(move |_| {
        let Some(l) = library.get() else { return };
        if !l.has_cover {
            cover.set(None);
            return;
        }
        let _ = l.updated_at;
        spawn_local(async move {
            if let Ok(c) = api::library_cover(id).await {
                let _ = cover.try_set(c);
            }
        });
    });

    // Categories that appear in some video of this library.
    let used_categories = Memo::new(move |_| {
        let used: Vec<i64> = items.with(|i| match i {
            Some(Ok(list)) => list.iter().flat_map(|i| i.category_ids.iter().copied()).collect(),
            _ => Vec::new(),
        });
        store
            .categories
            .get()
            .into_iter()
            .filter(|c| used.contains(&c.id))
            .collect::<Vec<_>>()
    });
    // If the filter's category is gone (deleted or removed from the last video), go back to "All".
    Effect::new(move |_| {
        if let Some(f) = filter.get() {
            if !used_categories.with(|u| u.iter().any(|c| c.id == f)) {
                filter.set(None);
            }
        }
    });

    let export = move |_| {
        spawn_local(async move {
            match api::export_library(Some(id)).await {
                Ok(Some(path)) => store.notify((store.tu().library_saved_to)(&path)),
                Ok(None) => {}
                Err(e) => store.error(e),
            }
        });
    };

    let name = Signal::derive(move || library.get().map(|l| l.name).unwrap_or_default());

    view! {
        <section class="page">
            <header class="lib-head">
                <Poster src=cover title=name/>
                <div class="lib-head-text">
                    <h1>{move || name.get()}</h1>
                    {move || library.get().filter(|l| !l.description.is_empty()).map(|l| view! {
                        <p class="description">{l.description}</p>
                    })}
                    <p class="facts">
                        <span>{move || library.get().map(|l| (store.t().videos)(l.item_count as usize)).unwrap_or_default()}</span>
                    </p>
                    <div class="lib-actions">
                        <button class="btn small" on:click=move |_| editing_library.set(true)>{move || store.t().edit_library}</button>
                        <button class="btn small ghost" on:click=export>{move || store.t().export_library}</button>
                    </div>
                </div>
            </header>

            <Show when=move || !used_categories.with(|u| u.is_empty())>
                <div class="filter-bar" role="group" aria-label=move || store.t().categories>
                    <button
                        type="button"
                        class="chip chip-btn no-dot"
                        class:selected=move || filter.get().is_none()
                        aria-pressed=move || filter.get().is_none().to_string()
                        on:click=move |_| filter.set(None)
                    >
                        {move || store.t().all_categories}
                    </button>
                    {move || used_categories.get().into_iter().map(|c| {
                        let cid = c.id;
                        view! {
                            <button
                                type="button"
                                class="chip chip-btn"
                                style=crate::components::categories::chip_style(&c.color)
                                class:selected=move || filter.get() == Some(cid)
                                aria-pressed=move || (filter.get() == Some(cid)).to_string()
                                on:click=move |_| filter.update(|f| *f = if *f == Some(cid) { None } else { Some(cid) })
                            >
                                {c.name.clone()}
                            </button>
                        }
                    }).collect_view()}
                </div>
            </Show>

            {move || match items.get() {
                None => view! { <p class="muted">{move || store.t().loading}</p> }.into_any(),
                Some(Err(e)) => view! { <p class="error-text">{e}</p> }.into_any(),
                Some(Ok(list)) if list.is_empty() => view! {
                    <p class="empty">{move || store.t().library_empty}</p>
                }.into_any(),
                Some(Ok(list)) => {
                    let list: Vec<LibraryItem> = match filter.get() {
                        Some(f) => list.into_iter().filter(|i| i.category_ids.contains(&f)).collect(),
                        None => list,
                    };
                    if list.is_empty() {
                        return view! { <p class="empty">{move || store.t().no_items_in_category}</p> }.into_any();
                    }
                    view! {
                        <ul class="shelf">
                            {list.into_iter().map(|item| {
                                let key = (item.info_hash.clone(), item.file_index);
                                let poster = Signal::derive(move || posters.with(|p| p.get(&key).cloned()));
                                view! {
                                    <TitleCard item=item poster=poster on_edit=Callback::new(move |i| editing_item.set(Some(i)))/>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}

            {move || editing_item.get().map(|item| view! {
                <EditItemDialog
                    item=item
                    on_close=Callback::new(move |changed: bool| {
                        editing_item.set(None);
                        if changed {
                            load();
                            store.reload_libraries();
                        }
                    })
                />
            })}
            {move || (editing_library.get()).then(|| library.get()).flatten().map(|l| view! {
                <EditLibraryDialog library=l cover=cover on_close=Callback::new(move |_| editing_library.set(false))/>
            })}
        </section>
    }
}

#[component]
fn TitleCard(item: LibraryItem, poster: Signal<Option<String>>, on_edit: Callback<LibraryItem>) -> impl IntoView {
    let store = use_store();
    let title = item.title.clone();
    let item = StoredValue::new(item);
    let play = move |_| {
        let (h, idx, t) = item.with_value(|i| (i.info_hash.clone(), i.file_index, i.title.clone()));
        open_player(h, idx, Some(t));
    };
    let (t1, t2, t3) = (title.clone(), title.clone(), title.clone());
    let ids = item.with_value(|i| i.category_ids.clone());
    let notes = item.with_value(|i| i.notes.clone());
    view! {
        <li class="title-card">
            <button class="play-area" on:click=play aria-label=move || (store.t().play_title)(&t1)>
                <Poster src=poster title=t2/>
                <span class="play-badge" aria-hidden="true">{glyph(Glyph::Play)}</span>
            </button>
            <button
                class="card-edit"
                title=move || (store.t().edit_title)(&t3)
                aria-label=move || (store.t().edit_title)(&title)
                on:click=move |_| on_edit.run(item.get_value())
            >
                {glyph(Glyph::Edit)}
            </button>
            <div class="card-text">
                <span class="card-title">{item.with_value(|i| i.title.clone())}</span>
                {(!notes.is_empty()).then(|| view! { <p class="card-notes">{notes}</p> })}
                <Show when={let has = !ids.is_empty(); move || has}>
                    <div class="dots">{let ids = ids.clone(); move || dots_for(&ids, &store.categories.get())}</div>
                </Show>
            </div>
        </li>
    }
}

/// Editing of a library video. `on_close` receives whether anything changed.
#[component]
fn EditItemDialog(item: LibraryItem, on_close: Callback<bool>) -> impl IntoView {
    let store = use_store();
    let title = RwSignal::new(item.title.clone());
    let notes = RwSignal::new(item.notes.clone());
    let cats = RwSignal::new(item.category_ids.clone());
    // Categories are saved immediately; the list is reloaded on close.
    let changed = RwSignal::new(false);
    let confirm_remove = RwSignal::new(false);
    let item = StoredValue::new(item);

    let set_cats = Callback::new(move |ids: Vec<i64>| {
        let (h, idx) = item.with_value(|i| (i.info_hash.clone(), i.file_index));
        spawn_local(async move {
            match api::set_media_categories(&h, idx, &ids).await {
                Ok(saved) => {
                    cats.set(saved);
                    changed.set(true);
                    store.reload_categories();
                }
                Err(e) => store.error(e),
            }
        });
    });
    let close = move || on_close.run(changed.get_untracked());
    let save = move || {
        let id = item.with_value(|i| i.id);
        spawn_local(async move {
            match api::update_library_item(id, &title.get_untracked(), &notes.get_untracked()).await {
                Ok(()) => on_close.run(true),
                Err(e) => store.error(e),
            }
        });
    };
    let remove = move |_| {
        if !confirm_remove.get_untracked() {
            confirm_remove.set(true);
            return;
        }
        let id = item.with_value(|i| i.id);
        spawn_local(async move {
            match api::remove_library_item(id).await {
                Ok(()) => on_close.run(true),
                Err(e) => store.error(e),
            }
        });
    };
    let change_poster = move |_| {
        let h = item.with_value(|i| i.info_hash.clone());
        on_close.run(changed.get_untracked());
        store.navigate(View::Torrent(h));
    };

    view! {
        <Dialog title=Signal::derive(move || store.t().edit_video.to_string()) on_close=Callback::new(move |_| close())>
            <form class="dialog-form" on:submit=move |ev| { ev.prevent_default(); save(); }>
                <label class="field">
                    <span class="field-label">{move || store.t().title}</span>
                    <input prop:value=move || title.get() on:input=move |ev| title.set(event_target_value(&ev)) maxlength="300"/>
                </label>
                <label class="field">
                    <span class="field-label">{move || store.t().notes}</span>
                    <input prop:value=move || notes.get() on:input=move |ev| notes.set(event_target_value(&ev))/>
                </label>
                <CategoryPicker selected=cats.into() on_change=set_cats/>
                <div>
                    <button type="button" class="link-btn accent" on:click=change_poster>{move || store.t().change_poster}</button>
                </div>
                <div class="modal-actions">
                    <button class="btn ghost" type="button" on:click=move |_| close()>{move || store.t().cancel}</button>
                    <button class="btn primary" type="submit">{move || store.t().save}</button>
                </div>
                <div class="danger-zone">
                    <button type="button" class="btn small danger-outline" class:danger=move || confirm_remove.get() on:click=remove>
                        {move || if confirm_remove.get() { store.t().confirm_delete } else { store.t().remove_from_library }}
                    </button>
                </div>
            </form>
        </Dialog>
    }
}

/// Library editing: name, description, cover and delete.
#[component]
fn EditLibraryDialog(library: Library, cover: RwSignal<Option<String>>, on_close: Callback<()>) -> impl IntoView {
    let store = use_store();
    let id = library.id;
    let name = RwSignal::new(library.name.clone());
    let description = RwSignal::new(library.description.clone());
    let confirm_delete = RwSignal::new(false);

    let save = move || {
        spawn_local(async move {
            match api::update_library(id, &name.get_untracked(), &description.get_untracked()).await {
                Ok(_) => {
                    store.reload_libraries();
                    on_close.run(());
                }
                Err(e) => store.error(e),
            }
        });
    };
    let pick_cover = move |_| {
        spawn_local(async move {
            match api::pick_library_cover(id).await {
                Ok(Some(_)) => store.reload_libraries(),
                Ok(None) => {}
                Err(e) => store.error(e),
            }
        });
    };
    let remove_cover = move |_| {
        spawn_local(async move {
            match api::remove_library_cover(id).await {
                Ok(_) => store.reload_libraries(),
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
                    on_close.run(());
                    store.reload_libraries();
                    store.navigate(View::Home);
                }
                Err(e) => store.error(e),
            }
        });
    };

    view! {
        <Dialog title=Signal::derive(move || store.t().edit_library.to_string()) on_close=on_close>
            <form class="dialog-form" on:submit=move |ev| { ev.prevent_default(); save(); }>
                <label class="field">
                    <span class="field-label">{move || store.t().name}</span>
                    <input prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev)) maxlength="200"/>
                </label>
                <label class="field">
                    <span class="field-label">{move || store.t().description}</span>
                    <textarea rows="3" prop:value=move || description.get() on:input=move |ev| description.set(event_target_value(&ev)) placeholder=move || store.t().description_optional></textarea>
                </label>
                <div class="field">
                    <span class="field-label">{move || store.t().library_cover}</span>
                    <div class="dialog-cover">
                        <Poster src=cover title=Signal::derive(move || name.get())/>
                        <div class="dialog-cover-actions">
                            <button type="button" class="btn small" on:click=pick_cover>{move || store.t().set_cover}</button>
                            <Show when=move || cover.get().is_some()>
                                <button type="button" class="btn small ghost" on:click=remove_cover>{move || store.t().remove_cover}</button>
                            </Show>
                        </div>
                    </div>
                </div>
                <div class="modal-actions">
                    <button class="btn ghost" type="button" on:click=move |_| on_close.run(())>{move || store.t().cancel}</button>
                    <button class="btn primary" type="submit">{move || store.t().save}</button>
                </div>
                <div class="danger-zone">
                    <p class="hint">{move || store.t().delete_library_hint}</p>
                    <button type="button" class="btn small danger-outline" class:danger=move || confirm_delete.get() on:click=delete>
                        {move || if confirm_delete.get() { store.t().confirm_delete } else { store.t().delete_library }}
                    </button>
                </div>
            </form>
        </Dialog>
    }
}
