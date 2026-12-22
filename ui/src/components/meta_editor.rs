//! Formulário com as informações de um vídeo: título, descrição, pôster e imagem de fundo.
//! Tudo é preenchido pela pessoa; as imagens viram JPEG no backend e ficam no SQLite.

use enxame_shared::MediaMeta;
use leptos::{prelude::*, task::spawn_local};

use crate::{api, state::use_store};

/// Troca (ou põe) o registro de um vídeo na lista.
pub fn upsert_meta(list: RwSignal<Vec<MediaMeta>>, m: MediaMeta) {
    list.update(|v| match v.iter_mut().find(|x| x.file_index == m.file_index) {
        Some(x) => *x = m,
        None => v.push(m),
    });
}

#[component]
pub fn MetaEditor(
    info_hash: String,
    file_index: usize,
    /// Título sugerido (nome do arquivo) quando ainda não há título salvo.
    default_title: String,
    meta: RwSignal<Vec<MediaMeta>>,
    /// Fecha o formulário.
    editing: RwSignal<Option<usize>>,
) -> impl IntoView {
    let store = use_store();
    let hash = StoredValue::new(info_hash);
    let current = move || meta.with(|v| v.iter().find(|m| m.file_index == file_index).cloned());
    let start = current();
    let title = RwSignal::new(
        start
            .as_ref()
            .map(|m| m.title.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or(default_title),
    );
    let overview = RwSignal::new(start.map(|m| m.overview).unwrap_or_default());
    // Imagem sendo convertida ("poster" ou "backdrop").
    let busy: RwSignal<Option<&'static str>> = RwSignal::new(None);
    let backdrop: RwSignal<Option<String>> = RwSignal::new(None);

    let load_backdrop = move || {
        spawn_local(async move {
            if let Ok(b) = api::media_backdrop(&hash.get_value(), file_index).await {
                let _ = backdrop.try_set(b);
            }
        });
    };
    if current().is_some_and(|m| m.has_backdrop) {
        load_backdrop();
    }

    let pick = move |kind: &'static str| {
        if busy.get_untracked().is_some() {
            return;
        }
        busy.set(Some(kind));
        spawn_local(async move {
            match api::pick_media_image(&hash.get_value(), file_index, kind).await {
                Ok(Some(m)) => {
                    upsert_meta(meta, m);
                    if kind == "backdrop" {
                        load_backdrop();
                    }
                }
                Ok(None) => {}
                Err(e) => store.error(e),
            }
            let _ = busy.try_set(None);
        });
    };
    let remove = move |kind: &'static str| {
        spawn_local(async move {
            match api::remove_media_image(&hash.get_value(), file_index, kind).await {
                Ok(m) => {
                    upsert_meta(meta, m);
                    if kind == "backdrop" {
                        let _ = backdrop.try_set(None);
                    }
                }
                Err(e) => store.error(e),
            }
        });
    };
    let save = move || {
        let (t, o) = (title.get_untracked(), overview.get_untracked());
        spawn_local(async move {
            match api::save_media_text(&hash.get_value(), file_index, &t, &o).await {
                Ok(m) => {
                    upsert_meta(meta, m);
                    store.notify(store.tu().info_saved);
                    editing.set(None);
                }
                Err(e) => store.error(e),
            }
        });
    };

    let image_field = move |kind: &'static str| {
        let is_poster = kind == "poster";
        let src = move || {
            if is_poster {
                current().and_then(|m| m.poster)
            } else {
                backdrop.get()
            }
        };
        view! {
            <div class="art-field">
                <span class="field-label">{move || if is_poster { store.t().poster } else { store.t().backdrop }}</span>
                <div class="art-preview" class:poster-shape=is_poster class:backdrop-shape=!is_poster>
                    {move || match busy.get() {
                        Some(k) if k == kind => view! { <span class="muted small">{move || store.t().converting_image}</span> }.into_any(),
                        _ => src().map(|u| view! { <img src=u alt=""/> }.into_any()).unwrap_or_else(|| ().into_any()),
                    }}
                </div>
                <div class="art-actions">
                    <button type="button" class="btn small" disabled=move || busy.get().is_some() on:click=move |_| pick(kind)>
                        {move || store.t().choose_image}
                    </button>
                    <Show when=move || src().is_some()>
                        <button type="button" class="btn ghost small" on:click=move |_| remove(kind)>{move || store.t().remove_image}</button>
                    </Show>
                </div>
            </div>
        }
    };

    view! {
        <form class="meta-editor" on:submit=move |ev| { ev.prevent_default(); save(); }>
            <label class="field">
                <span class="field-label">{move || store.t().meta_title}</span>
                <input prop:value=move || title.get() on:input=move |ev| title.set(event_target_value(&ev)) maxlength="300"/>
            </label>
            <label class="field">
                <span class="field-label">{move || store.t().meta_overview}</span>
                <textarea rows="4" maxlength="5000" prop:value=move || overview.get() on:input=move |ev| overview.set(event_target_value(&ev))></textarea>
            </label>
            <div class="art-row">
                {image_field("poster")}
                {image_field("backdrop")}
            </div>
            <p class="muted small">{move || store.t().image_hint}</p>
            <div class="row-actions">
                <button class="btn primary small" type="submit">{move || store.t().save}</button>
                <button class="btn ghost small" type="button" on:click=move |_| editing.set(None)>{move || store.t().cancel}</button>
            </div>
        </form>
    }
}
