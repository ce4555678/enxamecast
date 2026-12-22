use enxame_shared::APP_NAME;
use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    state::{use_store, View},
};

pub fn logo() -> impl IntoView {
    view! {
        <svg class="logo" viewBox="0 0 64 64" aria-hidden="true">
            <rect x="2" y="2" width="60" height="60" rx="14" fill="var(--honey)"/>
            <polygon points="25,20 25,44 45,32" fill="var(--ink)"/>
        </svg>
    }
}

#[component]
pub fn Sidebar() -> impl IntoView {
    let store = use_store();
    let creating = RwSignal::new(false);
    let new_name = RwSignal::new(String::new());

    let create = move || {
        let name = new_name.get_untracked();
        if name.trim().is_empty() {
            creating.set(false);
            return;
        }
        spawn_local(async move {
            match api::create_library(&name).await {
                Ok(lib) => {
                    new_name.set(String::new());
                    creating.set(false);
                    store.reload_libraries();
                    store.navigate(View::Library(lib.id));
                }
                Err(e) => store.error(e),
            }
        });
    };

    let import = move |_| {
        spawn_local(async move {
            match api::import_library().await {
                Ok(Some(r)) => {
                    store.reload_libraries();
                    let t = store.tu();
                    store.notify((t.imported)(
                        &r.library_name,
                        &(t.videos)(r.items_added),
                        r.items_skipped,
                    ));
                    store.navigate(View::Library(r.library_id));
                }
                Ok(None) => {}
                Err(e) => store.error(e),
            }
        });
    };

    let export_all = move |_| {
        spawn_local(async move {
            match api::export_library(None).await {
                Ok(Some(path)) => store.notify((store.tu().libraries_saved_to)(&path)),
                Ok(None) => {}
                Err(e) => store.error(e),
            }
        });
    };

    view! {
        <nav class="sidebar">
            <button class="brand" on:click=move |_| store.navigate(View::Home)>
                {logo()}
                <span>{APP_NAME}</span>
            </button>
            <div class="nav-main">
                <button class="nav-item" class:active=move || store.view.get() == View::Home on:click=move |_| store.navigate(View::Home)>
                    {move || store.t().nav_home}
                </button>
                <button class="nav-item" class:active=move || store.view.get() == View::Settings on:click=move |_| store.navigate(View::Settings)>
                    {move || store.t().nav_settings}
                </button>
            </div>
            <div class="nav-section">
                <div class="nav-title">
                    <span>{move || store.t().libraries}</span>
                    <button class="icon-btn" title=move || store.t().new_library aria-label=move || store.t().new_library on:click=move |_| creating.update(|c| *c = !*c)>"+"</button>
                </div>
                <Show when=move || creating.get()>
                    <form class="inline-form" on:submit=move |ev| { ev.prevent_default(); create(); }>
                        <input
                            placeholder=move || store.t().library_name
                            autofocus
                            prop:value=move || new_name.get()
                            on:input=move |ev| new_name.set(event_target_value(&ev))
                        />
                        <button class="btn small primary" type="submit">{move || store.t().create}</button>
                    </form>
                </Show>
                <div class="nav-libs">
                    <For
                        each=move || store.libraries.get()
                        key=|l| (l.id, l.name.clone(), l.item_count)
                        children=move |lib| {
                            let id = lib.id;
                            view! {
                                <button class="nav-item lib" class:active=move || store.view.get() == View::Library(id) on:click=move |_| store.navigate(View::Library(id))>
                                    <span class="truncate">{lib.name.clone()}</span>
                                    <span class="count">{lib.item_count}</span>
                                </button>
                            }
                        }
                    />
                    <Show when=move || store.libraries.get().is_empty() && !creating.get()>
                        <p class="muted small pad">{move || store.t().no_libraries}</p>
                    </Show>
                </div>
                <button class="btn ghost small" on:click=import>{move || store.t().import_library}</button>
                <Show when=move || !store.libraries.get().is_empty()>
                    <button class="btn ghost small" on:click=export_all>{move || store.t().export_all}</button>
                </Show>
            </div>
        </nav>
    }
}
