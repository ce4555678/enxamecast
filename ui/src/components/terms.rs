//! Terms of use: shown the first time the app opens and kept in Settings.

use leptos::{prelude::*, task::spawn_local};

use crate::{api, components::lang_select::LangSelect, i18n::Lang, state::use_store};

/// Shows the text of the terms (simple Markdown: headings, lists and paragraphs).
pub fn terms_text(lang: Lang) -> impl IntoView {
    let mut blocks: Vec<AnyView> = Vec::new();
    let mut list: Vec<String> = Vec::new();
    let flush = |list: &mut Vec<String>, blocks: &mut Vec<AnyView>| {
        if !list.is_empty() {
            let items = std::mem::take(list);
            blocks.push(view! { <ul>{items.into_iter().map(|i| view! { <li>{i}</li> }).collect_view()}</ul> }.into_any());
        }
    };
    for line in lang.terms_md().lines() {
        let line = line.trim();
        if let Some(item) = line.strip_prefix("- ") {
            list.push(item.to_string());
            continue;
        }
        flush(&mut list, &mut blocks);
        if line.is_empty() || line.starts_with("# ") {
            continue; // the main title already appears in the header
        } else if let Some(h) = line.strip_prefix("## ") {
            blocks.push(view! { <h3>{h.to_string()}</h3> }.into_any());
        } else {
            blocks.push(view! { <p>{line.to_string()}</p> }.into_any());
        }
    }
    flush(&mut list, &mut blocks);
    view! { <div class="terms-text">{blocks}</div> }
}

/// Window that asks for acceptance of the terms before using the app.
#[component]
pub fn TermsGate() -> impl IntoView {
    let store = use_store();
    let needs = RwSignal::new(false);
    spawn_local(async move {
        if let Ok(accepted) = api::terms_status().await {
            needs.set(!accepted);
        }
    });
    let accept = move |_| {
        spawn_local(async move {
            match api::accept_terms().await {
                Ok(()) => needs.set(false),
                Err(e) => store.error(e),
            }
        });
    };
    let quit = move |_| {
        spawn_local(async move {
            let _ = api::quit_app().await;
        })
    };

    view! {
        <Show when=move || needs.get()>
            <div class="modal-backdrop">
                <div class="modal" role="dialog" aria-modal="true" aria-labelledby="terms-title">
                    <div class="modal-head">
                        <h2 id="terms-title">{move || store.t().terms_title}</h2>
                        <LangSelect/>
                    </div>
                    <p class="muted">{move || store.t().terms_lead}</p>
                    <div class="modal-body">{move || terms_text(store.lang.get())}</div>
                    <div class="modal-actions">
                        <button class="btn ghost" on:click=quit>{move || store.t().quit}</button>
                        <button class="btn primary" on:click=accept>{move || store.t().accept}</button>
                    </div>
                </div>
            </div>
        </Show>
    }
}
