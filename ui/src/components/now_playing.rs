use std::time::Duration;

use enxame_shared::StreamStats;
use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    components::seed_health::SeedHealth,
    format::{clock, human_bytes, speed},
    i18n::Tr,
    state::use_store,
};

/// Barra do vídeo que está tocando no VLC, com os números do enxame e do buffer.
#[component]
pub fn NowPlaying() -> impl IntoView {
    let store = use_store();
    let stats = RwSignal::new(StreamStats::default());

    // Atualiza as estatísticas a cada segundo enquanto algo toca.
    let handle = set_interval_with_handle(
        move || {
            if let Some(p) = store.playing.get_untracked() {
                spawn_local(async move {
                    if let Ok(s) = api::stream_stats(&p.info_hash, p.file_index).await {
                        stats.set(s);
                    }
                });
            }
        },
        Duration::from_secs(1),
    )
    .ok();
    on_cleanup(move || {
        if let Some(h) = handle {
            h.clear();
        }
    });

    let stop = move |_| {
        spawn_local(async move {
            if let Err(e) = api::stop_playback().await {
                store.error(e);
            }
        });
    };
    let copy = move |_| {
        if let Some(p) = store.playing.get_untracked() {
            spawn_local(async move {
                match api::copy_text(&p.url).await {
                    Ok(()) => store.notify(store.tu().link_copied),
                    Err(e) => store.error(e),
                }
            });
        }
    };

    view! {
        <Show when=move || store.playing.get().is_some()>
            <section class="now-playing" aria-live="polite">
                <div class="np-main">
                    <div class="np-title truncate">{move || store.playing.get().map(|p| p.title).unwrap_or_default()}</div>
                    <div class="np-sub">
                        {move || {
                            let t = store.t();
                            match store.player_status.get() {
                                Some(s) if s.length_sec > 0.0 => (t.state_in_vlc_at)(state_label(t, &s.state), &clock(s.position_sec), &clock(s.length_sec)),
                                Some(s) => (t.state_in_vlc)(state_label(t, &s.state)),
                                None => t.opening_in_vlc.to_string(),
                            }
                        }}
                    </div>
                </div>
                <dl class="np-stats">
                    <div><dt>{move || store.t().download}</dt><dd>{move || speed(stats.get().download_bps)}</dd></div>
                    <div>
                        <dt>{move || store.t().upload}</dt>
                        <dd>{move || { let s = stats.get(); if s.sharing { speed(s.upload_bps) } else { store.t().upload_off.to_string() } }}</dd>
                    </div>
                    <div><dt>{move || store.t().peers}</dt><dd>{move || stats.get().peers}</dd></div>
                    <div><dt>{move || store.t().seeds}</dt><dd><SeedHealth stats=stats/></dd></div>
                    <div>
                        <dt>{move || store.t().buffer}</dt>
                        <dd>{move || { let s = stats.get(); (store.t().of)(&human_bytes(s.buffer_used), &human_bytes(s.buffer_limit)) }}</dd>
                    </div>
                    <div><dt>{move || store.t().ready_ahead}</dt><dd>{move || human_bytes(stats.get().ready_ahead)}</dd></div>
                </dl>
                <div class="np-actions">
                    <button class="btn ghost small" on:click=copy>{move || store.t().copy_link}</button>
                    <button class="btn small" on:click=stop>{move || store.t().close_vlc}</button>
                </div>
            </section>
        </Show>
    }
}

fn state_label(t: &'static Tr, s: &str) -> &'static str {
    match s {
        "playing" => t.state_playing,
        "paused" => t.state_paused,
        "stopped" => t.state_stopped,
        _ => t.state_loading,
    }
}
