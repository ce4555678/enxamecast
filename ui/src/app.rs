use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    components::{sidebar::Sidebar, terms::TermsGate},
    state::{Store, View},
    views::{
        home::Home, library::LibraryView, player::PlayerView, settings::SettingsView,
        torrent::TorrentView,
    },
};

#[component]
pub fn App() -> impl IntoView {
    let store = Store::new();
    provide_context(store);
    store.lang.get_untracked().apply_to_document();

    // Initial load and backend events.
    spawn_local(async move {
        let _ = api::set_language(store.lang.get_untracked().code()).await;
        if let Ok(info) = api::app_info().await {
            store.info.set(Some(info));
        }
        // Subtitle cues for the built-in player (only those of the current request).
        api::listen::<enxame_shared::SubtitleCues>("subtitle-cues", move |c| {
            if c.session != store.sub_session.get_untracked() {
                return;
            }
            if !c.cues.is_empty() {
                store.sub_cues.update(|v| v.extend(c.cues));
            }
            if let Some(e) = c.error {
                store.error(e);
            }
        })
        .await;
    });
    store.reload_libraries();
    store.reload_categories();
    store.reload_recent();

    view! {
        <div class="shell" class:immersive=move || matches!(store.view.get(), View::Player(..))>
            <Sidebar/>
            <main class="content">
                {move || match store.view.get() {
                    View::Home => view! { <Home/> }.into_any(),
                    View::Torrent(hash) => view! { <TorrentView info_hash=hash/> }.into_any(),
                    View::Library(id) => view! { <LibraryView id=id/> }.into_any(),
                    View::Settings => view! { <SettingsView/> }.into_any(),
                    View::Player(hash, idx, title) => view! { <PlayerView info_hash=hash file_index=idx title=title/> }.into_any(),
                }}
            </main>
            <TermsGate/>
            {move || store.toast.get().map(|t| view! {
                <div class="toast" class:toast-error=t.error role="status" on:click=move |_| store.toast.set(None)>
                    {t.text}
                </div>
            })}
        </div>
    }
}
