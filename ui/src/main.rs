//! Interface do Enxamecast, em Rust (Leptos) compilado para WebAssembly.

mod api;
mod app;
mod components;
mod format;
mod i18n;
mod state;
mod views;

use wasm_bindgen::{prelude::*, JsCast};

fn main() {
    // Panics e exceções vão para o console e para o log do app (o webview do Linux
    // não mostra console, então sem isso um erro de tela some sem deixar rastro).
    std::panic::set_hook(Box::new(|info| {
        console_error_panic_hook::hook(info);
        api::ui_log(format!("panic: {info}"));
    }));
    if let Some(w) = web_sys::window() {
        let on_error = Closure::<dyn Fn(JsValue)>::new(|ev: JsValue| {
            let get = |k: &str| js_sys::Reflect::get(&ev, &k.into()).ok();
            let msg = get("message")
                .and_then(|v| v.as_string())
                .or_else(|| get("reason").map(|r| format!("{r:?}")))
                .unwrap_or_else(|| format!("{ev:?}"));
            let src = get("filename").and_then(|v| v.as_string()).unwrap_or_default();
            api::ui_log(format!("js: {msg} {src}"));
        });
        let _ = w.add_event_listener_with_callback("error", on_error.as_ref().unchecked_ref());
        let _ = w.add_event_listener_with_callback(
            "unhandledrejection",
            on_error.as_ref().unchecked_ref(),
        );
        on_error.forget();
    }
    leptos::mount::mount_to_body(app::App);
}
