use leptos::{prelude::*, task::spawn_local};

use crate::{api, state::use_store};

/// Botão "+ Biblioteca" com a lista das bibliotecas (e a opção de criar uma nova).
#[component]
pub fn AddToLibrary(info_hash: String, file_index: usize, title: String) -> impl IntoView {
    let store = use_store();
    let open = RwSignal::new(false);
    let new_name = RwSignal::new(String::new());
    let info_hash = StoredValue::new(info_hash);
    let title = StoredValue::new(title);

    let add = move |library_id: i64, library_name: String| {
        open.set(false);
        spawn_local(async move {
            match api::add_to_library(
                library_id,
                &info_hash.get_value(),
                file_index,
                &title.get_value(),
            )
            .await
            {
                Ok(true) => {
                    store.notify((store.tu().added_to)(&library_name));
                    store.reload_libraries();
                }
                Ok(false) => store.notify((store.tu().already_in)(&library_name)),
                Err(e) => store.error(e),
            }
        });
    };

    let create_and_add = move || {
        let name = new_name.get_untracked();
        if name.trim().is_empty() {
            return;
        }
        spawn_local(async move {
            match api::create_library(&name).await {
                Ok(lib) => {
                    new_name.set(String::new());
                    add(lib.id, lib.name);
                }
                Err(e) => store.error(e),
            }
        });
    };

    view! {
        <div class="popover-wrap">
            <button class="btn ghost small" aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|o| *o = !*o)>
                {move || store.t().add_to_library}
            </button>
            <Show when=move || open.get()>
                <div class="popover" role="menu">
                    <For
                        each=move || store.libraries.get()
                        key=|l| l.id
                        children=move |lib| {
                            let (id, name) = (lib.id, lib.name.clone());
                            view! {
                                <button class="menu-item" role="menuitem" on:click=move |_| add(id, name.clone())>{lib.name.clone()}</button>
                            }
                        }
                    />
                    <form class="inline-form" on:submit=move |ev| { ev.prevent_default(); create_and_add(); }>
                        <input
                            placeholder=move || store.t().new_library
                            prop:value=move || new_name.get()
                            on:input=move |ev| new_name.set(event_target_value(&ev))
                        />
                        <button class="btn small primary" type="submit">{move || store.t().create}</button>
                    </form>
                </div>
            </Show>
        </div>
    }
}
