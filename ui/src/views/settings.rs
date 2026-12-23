use enxame_shared::{Settings, MAX_BUFFER_MB, MIN_BUFFER_MB, UPLOAD_LIMIT_CHOICES_KBPS};
use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    components::{categories::CategoriesManager, lang_select::LangSelect, terms::terms_text},
    state::use_store,
};

#[component]
pub fn SettingsView() -> impl IntoView {
    let store = use_store();
    let buffer = RwSignal::new(enxame_shared::DEFAULT_BUFFER_MB);
    let share = RwSignal::new(true);
    let upload_limit = RwSignal::new(enxame_shared::DEFAULT_UPLOAD_LIMIT_KBPS);
    let apply = move |s: Settings| {
        buffer.set(s.buffer_mb);
        share.set(s.share_while_watching);
        upload_limit.set(s.upload_limit_kbps);
    };
    spawn_local(async move {
        if let Ok(s) = api::get_settings().await {
            apply(s);
        }
    });

    let save = move || {
        let s = Settings {
            buffer_mb: buffer.get_untracked(),
            share_while_watching: share.get_untracked(),
            upload_limit_kbps: upload_limit.get_untracked(),
        };
        spawn_local(async move {
            match api::save_settings(&s).await {
                Ok(saved) => {
                    apply(saved);
                    store.notify(store.tu().settings_saved);
                }
                Err(e) => store.error(e),
            }
        });
    };

    view! {
        <section class="page narrow">
            <header class="page-head">
                <h1>{move || store.t().nav_settings}</h1>
            </header>
            <div class="settings">
                <form class="settings-section" on:submit=move |ev| { ev.prevent_default(); save(); }>
                    <label class="field">
                        <span class="field-label">{move || store.t().language}</span>
                        <LangSelect/>
                    </label>
                    <h2>{move || store.t().section_playback}</h2>
                    <label class="field">
                        <span class="field-label">{move || (store.t().buffer_label)(buffer.get())}</span>
                        <input
                            type="range"
                            min=MIN_BUFFER_MB
                            max=MAX_BUFFER_MB
                            step="64"
                            prop:value=move || buffer.get().to_string()
                            on:input=move |ev| if let Ok(v) = event_target_value(&ev).parse() { buffer.set(v) }
                        />
                        <span class="hint">{move || store.t().buffer_hint}</span>
                    </label>
                    <h2>{move || store.t().section_sharing}</h2>
                    <div class="field">
                        <label class="check field-label">
                            <input
                                type="checkbox"
                                prop:checked=move || share.get()
                                on:change=move |ev| share.set(event_target_checked(&ev))
                            />
                            {move || store.t().share_label}
                        </label>
                        <span class="hint">{move || store.t().share_hint}</span>
                    </div>
                    <label class="inline-field">
                        <span>{move || store.t().upload_limit}</span>
                        <select
                            class="lang-select"
                            prop:disabled=move || !share.get()
                            on:change=move |ev| if let Ok(v) = event_target_value(&ev).parse() { upload_limit.set(v) }
                        >
                            {move || {
                                let t = store.t();
                                // A saved value outside the list (edited by hand) also appears.
                                let mut choices = UPLOAD_LIMIT_CHOICES_KBPS.to_vec();
                                let current = upload_limit.get();
                                if !choices.contains(&current) {
                                    choices.insert(0, current);
                                }
                                choices.into_iter().map(|k| {
                                    let label = if k == 0 { t.upload_unlimited.to_string() } else { (t.upload_limit_choice)(k) };
                                    view! { <option value=k.to_string() selected=move || upload_limit.get() == k>{label}</option> }
                                }).collect_view()
                            }}
                        </select>
                    </label>
                    <div class="settings-actions">
                        <button class="btn primary" type="submit">{move || store.t().save}</button>
                    </div>
                </form>
                <section class="settings-section">
                    <h2>{move || store.t().categories}</h2>
                    <CategoriesManager/>
                </section>
                <section class="settings-section">
                    <details class="terms-details">
                        <summary>{move || store.t().terms_of_use}</summary>
                        {move || terms_text(store.lang.get())}
                    </details>
                </section>
            </div>
            <footer class="about muted small">
                {move || { let about = store.t().about; store.info.get().map(|i| about(&i.name, &i.version, &i.db_path)) }}
            </footer>
        </section>
    }
}
