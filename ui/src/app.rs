use enxame_shared::{PlaybackSession, PlayerStatus};
use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    components::{now_playing::NowPlaying, sidebar::Sidebar, terms::TermsGate},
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

    // Carga inicial e eventos do VLC.
    spawn_local(async move {
        let _ = api::set_language(store.lang.get_untracked().code()).await;
        if let Ok(info) = api::app_info().await {
            store.info.set(Some(info));
        }
        if let Ok(p) = api::current_playback().await {
            store.playing.set(p);
        }
        api::listen::<PlayerStatus>("player-status", move |s| store.player_status.set(Some(s)))
            .await;
        // Falas da legenda do player embutido (só as do pedido atual).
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
        api::listen::<PlaybackSession>("player-closed", move |s| {
            if store.playing.get_untracked().as_ref() == Some(&s) {
                store.playing.set(None);
                store.player_status.set(None);
            }
        })
        .await;
    });
    store.reload_libraries();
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
            <NowPlaying/>
            <TermsGate/>
            {move || store.toast.get().map(|t| view! {
                <div class="toast" class:toast-error=t.error role="status" on:click=move |_| store.toast.set(None)>
                    {t.text}
                </div>
            })}
        </div>
    }
}
