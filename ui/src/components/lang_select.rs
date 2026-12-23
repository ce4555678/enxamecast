//! Language selector. The change takes effect immediately and is saved.

use leptos::prelude::*;

use crate::{i18n::Lang, state::use_store};

#[component]
pub fn LangSelect() -> impl IntoView {
    let store = use_store();
    view! {
        <select
            class="lang-select"
            aria-label=move || store.t().language
            on:change=move |ev| {
                if let Some(l) = Lang::from_code(&event_target_value(&ev)) {
                    store.set_lang(l);
                }
            }
        >
            {Lang::ALL.into_iter().map(|l| view! {
                <option value=l.code() selected=move || store.lang.get() == l>{l.native_name()}</option>
            }).collect_view()}
        </select>
    }
}
