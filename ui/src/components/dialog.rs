//! Editing window on top of the screen: closes with Esc, the × button or a click outside.

use leptos::{html, prelude::*};
use wasm_bindgen::JsCast;

use crate::{
    components::poster::{glyph, Glyph},
    state::use_store,
};

#[component]
pub fn Dialog(
    #[prop(into)] title: Signal<String>,
    on_close: Callback<()>,
    children: Children,
) -> impl IntoView {
    let store = use_store();
    let panel = NodeRef::<html::Div>::new();
    // On open, focus goes to the first field.
    Effect::new(move |_| {
        if let Some(el) = panel.get() {
            if let Ok(Some(first)) = el.query_selector("input, textarea, select") {
                if let Ok(first) = first.dyn_into::<web_sys::HtmlElement>() {
                    let _ = first.focus();
                }
            }
        }
    });
    let id = "dialog-title";
    view! {
        <div
            class="modal-backdrop"
            on:click=move |ev| {
                // Only a click on the dark backdrop closes it, not clicks inside the window.
                if ev.target() == ev.current_target() { on_close.run(()) }
            }
        >
            <div
                class="modal dialog"
                role="dialog"
                aria-modal="true"
                aria-labelledby=id
                node_ref=panel
                on:keydown=move |ev| if ev.key() == "Escape" { ev.prevent_default(); on_close.run(()) }
            >
                <div class="modal-head">
                    <h2 id=id class="truncate">{move || title.get()}</h2>
                    <button
                        type="button"
                        class="icon-btn"
                        title=move || store.t().close
                        aria-label=move || store.t().close
                        on:click=move |_| on_close.run(())
                    >
                        {glyph(Glyph::Close)}
                    </button>
                </div>
                <div class="modal-body">{children()}</div>
            </div>
        </div>
    }
}
