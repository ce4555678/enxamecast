//! Built-in player: the webview's `<video>` with the video delivered directly (MP4 H.264)
//! or passed through FFmpeg (remux or transcode). The look follows that of streaming
//! services: full window, controls that hide themselves, a progress bar with a
//! time preview, an audio and subtitles panel and a pause screen with the description.
//! When the video ends, it plays the next one from the same torrent.
//!
//! In FFmpeg mode the video arrives as fragmented MP4, which cannot be seeked
//! with Range. The time bar is our own: on a jump, it requests the video again from
//! the chosen point (`?start=`) and adds that start to `currentTime`.

use std::time::Duration;

use enxame_shared::{MediaMeta, StreamStats, WebPlayMode, WebPlayback};
use leptos::{ev, html, prelude::*, task::spawn_local};

use crate::{
    api,
    components::seed_health::SeedHealth,
    format::{clock, human_bytes, speed, title_from_file},
    state::{use_store, View},
};

/// Panel open above the controls.
#[derive(Clone, Copy, PartialEq)]
enum Menu {
    None,
    Tracks,
    Speed,
}

const SPEEDS: [f64; 5] = [0.5, 0.75, 1.0, 1.25, 1.5];
const VOLUME_KEY: &str = "enxamecast.player.volume";
/// How long without mouse movement before the controls hide.
const IDLE: Duration = Duration::from_millis(3000);

#[component]
pub fn PlayerView(info_hash: String, file_index: usize, title: Option<String>) -> impl IntoView {
    let store = use_store();
    let video: NodeRef<html::Video> = NodeRef::new();
    let root: NodeRef<html::Div> = NodeRef::new();
    let bar: NodeRef<html::Div> = NodeRef::new();

    let pb: RwSignal<Option<Result<WebPlayback, String>>> = RwSignal::new(None);
    let meta: RwSignal<Option<MediaMeta>> = RwSignal::new(None);
    let backdrop: RwSignal<Option<String>> = RwSignal::new(None);
    // Next video in the torrent: (index, title). `None` on the last one.
    let next: RwSignal<Option<(usize, String)>> = RwSignal::new(None);
    let stats = RwSignal::new(StreamStats::default());
    // Start of the range FFmpeg is sending (0 in direct mode).
    let offset = RwSignal::new(0.0_f64);
    // `currentTime` of the <video> element.
    let local = RwSignal::new(0.0_f64);
    // How far the video is already loaded (absolute time).
    let buffered = RwSignal::new(0.0_f64);
    let playing = RwSignal::new(false);
    let started = RwSignal::new(false);
    let buffering = RwSignal::new(true);
    let audio = RwSignal::new(0_usize);
    // Position (seconds) while the user drags the bar.
    let dragging: RwSignal<Option<f64>> = RwSignal::new(None);
    // Fraction of the bar under the mouse (for the time preview).
    let hover: RwSignal<Option<f64>> = RwSignal::new(None);
    // Chosen subtitle (index in `subtitle_tracks`).
    let sub_sel: RwSignal<Option<usize>> = RwSignal::new(None);
    let volume = RwSignal::new(saved_volume());
    let muted = RwSignal::new(false);
    let rate = RwSignal::new(1.0_f64);
    let menu = RwSignal::new(Menu::None);
    // Mouse moved recently: controls visible.
    let active = RwSignal::new(true);
    let is_fs = RwSignal::new(false);
    // Large icon that flashes in the center (counter to restart the animation).
    let flash: RwSignal<Option<(u32, Icon)>> = RwSignal::new(None);
    let idle: StoredValue<Option<TimeoutHandle>> = StoredValue::new(None);
    let hash = StoredValue::new(info_hash.clone());
    let back_to = store.player_back.get_untracked();

    {
        let (h1, h2, h3) = (info_hash.clone(), info_hash.clone(), info_hash.clone());
        spawn_local(async move {
            let r = api::prepare_web_playback(&h1, file_index, title.as_deref()).await;
            if let Ok(p) = &r {
                if let Some(i) = p.audio_tracks.iter().position(|t| t.default) {
                    audio.set(i);
                }
                sub_sel.set(p.default_subtitle);
                store.reload_recent();
            }
            let _ = pb.try_set(Some(r));
        });
        spawn_local(async move {
            if let Ok(list) = api::media_meta(&h2).await {
                let m = list.into_iter().find(|m| m.file_index == file_index);
                if m.as_ref().is_some_and(|m| m.has_backdrop) {
                    if let Ok(b) = api::media_backdrop(&h2, file_index).await {
                        let _ = backdrop.try_set(b);
                    }
                }
                let _ = meta.try_set(m);
            }
        });
        spawn_local(async move {
            if let Ok(info) = api::get_torrent(&h3).await {
                let _ = next.try_set(info.next_video(file_index).map(|f| (f.index, title_from_file(&f.name))));
            }
        });
    }

    let ready = move || matches!(pb.get(), Some(Ok(_)));
    let title_text = move || {
        meta.get()
            .map(|m| m.title)
            .filter(|t| !t.is_empty())
            .or_else(|| pb.get().and_then(|p| p.ok()).map(|p| p.title))
            .unwrap_or_default()
    };

    // Direct only if the file is already suitable and the audio track is the first one.
    let uses_ffmpeg = move || {
        pb.with(|p| match p {
            Some(Ok(p)) => p.mode != WebPlayMode::Direct || audio.get() != 0,
            _ => false,
        })
    };
    let position = move || dragging.get().unwrap_or_else(|| offset.get() + local.get());
    let duration = move || {
        pb.with(|p| p.as_ref().and_then(|r| r.as_ref().ok()).map(|p| p.duration))
            .unwrap_or(0.0)
    };
    let frac = move |t: f64| {
        let d = duration();
        if d > 0.0 { (t / d).clamp(0.0, 1.0) } else { 0.0 }
    };

    // Starts playing the video from `t` seconds.
    let load_at = move |t: f64| {
        let Some(el) = video.get_untracked() else { return };
        let Some(Ok(p)) = pb.get_untracked() else { return };
        let t = t.clamp(0.0, (p.duration - 1.0).max(0.0));
        if uses_ffmpeg() {
            offset.set(t);
            local.set(0.0);
            buffered.set(t);
            buffering.set(true);
            el.set_src(&p.stream_at(t, audio.get_untracked()));
        } else {
            offset.set(0.0);
            if el.src() != p.direct_url {
                el.set_src(&p.direct_url);
            }
            el.set_current_time(t);
        }
        let _ = el.play();
    };

    // Requests the chosen subtitle's cues. Embedded ones come from `t` on; files come whole.
    let start_subs = move |t: f64| {
        let track = pb.with_untracked(|p| match (p, sub_sel.get_untracked()) {
            (Some(Ok(p)), Some(i)) => p.subtitle_tracks.get(i).cloned(),
            _ => None,
        });
        store.sub_cues.set(Vec::new());
        let Some(track) = track else {
            store.sub_session.set(0);
            spawn_local(async move {
                let _ = api::stop_subtitles().await;
            });
            return;
        };
        let session = js_sys::Date::now() as u64;
        store.sub_session.set(session);
        let h = hash.get_value();
        spawn_local(async move {
            if let Err(e) = api::start_subtitles(&h, file_index, &track.id, t.max(0.0), session).await {
                store.error(e);
            }
        });
    };
    // After a jump: an embedded subtitle must restart from the new point.
    let follow_subs = move |t: f64| {
        let embedded = pb.with_untracked(|p| match (p, sub_sel.get_untracked()) {
            (Some(Ok(p)), Some(i)) => p.subtitle_tracks.get(i).is_some_and(|t| t.is_embedded()),
            _ => false,
        });
        if embedded {
            start_subs(t);
        }
    };

    // First load: resume where it stopped.
    Effect::new(move |done: Option<bool>| {
        if done == Some(true) {
            return true;
        }
        match (pb.get(), video.get()) {
            (Some(Ok(p)), Some(_)) => {
                let t = p.resume_at.unwrap_or(0.0);
                load_at(t);
                start_subs(t);
                true
            }
            _ => false,
        }
    });
    // Volume, mute and speed follow the signals (the speed survives the `src` change).
    Effect::new(move |_| {
        if let Some(el) = video.get() {
            el.set_volume(volume.get());
            el.set_muted(muted.get());
            el.set_default_playback_rate(rate.get());
            el.set_playback_rate(rate.get());
        }
    });
    // Focus on the player so keyboard shortcuts work right away.
    Effect::new(move |_| {
        if let Some(el) = root.get() {
            let _ = el.focus();
        }
    });

    let seek = move |t: f64| {
        let t = t.clamp(0.0, duration().max(0.0));
        if uses_ffmpeg() {
            load_at(t);
        } else if let Some(el) = video.get_untracked() {
            el.set_current_time(t);
        }
        follow_subs(t);
    };
    let pulse = move |icon: Icon| {
        let n = flash.get_untracked().map_or(0, |(n, _)| n + 1);
        flash.set(Some((n, icon)));
    };
    let skip = move |delta: f64| {
        seek(position() + delta);
        pulse(if delta < 0.0 { Icon::Back10 } else { Icon::Fwd10 });
    };
    // Shows the controls and schedules hiding them.
    let poke = move || {
        let _ = active.try_set(true);
        if let Some(Some(h)) = idle.try_get_value() {
            h.clear();
        }
        let h = set_timeout_with_handle(
            move || {
                let _ = active.try_set(false);
            },
            IDLE,
        )
        .ok();
        let _ = idle.try_set_value(h);
    };
    let toggle = move || {
        if let Some(el) = video.get_untracked() {
            if el.paused() {
                let _ = el.play();
                pulse(Icon::Play);
            } else {
                let _ = el.pause();
                pulse(Icon::Pause);
            }
        }
        poke();
    };
    let set_volume = move |v: f64| {
        let v = v.clamp(0.0, 1.0);
        volume.set(v);
        muted.set(v == 0.0);
        if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = s.set_item(VOLUME_KEY, &format!("{v:.2}"));
        }
    };
    // Moves on to the torrent's next video. "Back" still goes to the original screen.
    let play_next = move || {
        if let Some(Some((idx, title))) = next.try_get_untracked() {
            store.navigate(View::Player(hash.get_value(), idx, Some(title)));
        }
    };
    let on_ended = move || {
        let (Some(start), Some(Some(el))) = (offset.try_get_untracked(), video.try_get_untracked()) else { return };
        // If FFmpeg dies midway, <video> also reports that it ended: in that case do not advance.
        let (pos, dur) = (start + el.current_time(), duration());
        if dur <= 0.0 || pos >= dur - (dur * 0.05).max(10.0) {
            play_next();
        }
    };
    // Cues showing now.
    let sub_text = move || {
        let pos = offset.get() + local.get();
        store.sub_cues.with(|cues| {
            cues.iter()
                .filter(|c| c.start <= pos && pos < c.end)
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
    };
    // How far video is loaded, from the current position.
    let update_buffered = move || {
        let Some(Some(el)) = video.try_get_untracked() else { return };
        let (ranges, now) = (el.buffered(), el.current_time());
        let end = (0..ranges.length())
            .filter_map(|i| Some((ranges.start(i).ok()?, ranges.end(i).ok()?)))
            .find(|(s, e)| *s <= now + 0.5 && now <= *e)
            .map_or(now, |(_, e)| e);
        let _ = buffered.try_set(offset.get_untracked() + end);
    };

    // Every 5 s: save the position (and keep the torrent open); every 1 s: swarm numbers.
    let hash_progress = info_hash.clone();
    let save_handle = set_interval_with_handle(
        move || {
            let (pos, dur) = (offset.get_untracked() + local.get_untracked(), duration());
            if dur > 0.0 && pos > 0.0 {
                let h = hash_progress.clone();
                spawn_local(async move {
                    let _ = api::web_progress(&h, file_index, pos, dur).await;
                });
            }
        },
        Duration::from_secs(5),
    )
    .ok();
    let hash_stats = info_hash.clone();
    let stats_handle = set_interval_with_handle(
        move || {
            let h = hash_stats.clone();
            spawn_local(async move {
                if let Ok(s) = api::stream_stats(&h, file_index).await {
                    let _ = stats.try_set(s);
                }
            });
        },
        Duration::from_secs(1),
    )
    .ok();
    // Entering and leaving fullscreen resizes the window.
    let fs_listener = window_event_listener(ev::resize, move |_| {
        let fs = web_sys::window()
            .and_then(|w| w.document())
            .is_some_and(|d| d.fullscreen_element().is_some());
        let _ = is_fs.try_set(fs);
    });
    on_cleanup(move || fs_listener.remove());
    on_cleanup(move || {
        for h in [save_handle, stats_handle].into_iter().flatten() {
            h.clear();
        }
        if let Some(Some(h)) = idle.try_get_value() {
            h.clear();
        }
        store.sub_session.set(0);
        store.sub_cues.set(Vec::new());
        spawn_local(async move {
            let _ = api::stop_subtitles().await;
        });
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            // When moving to the next video, fullscreen continues.
            let still_playing = matches!(store.view.get_untracked(), View::Player(..));
            if doc.fullscreen_element().is_some() && !still_playing {
                doc.exit_fullscreen();
            }
        }
        // Closes the connection: the FFmpeg on the other end dies with it. The events that
        // <video> still fires after this use `try_*`: the signals have already been disposed.
        if let Some(Some(el)) = video.try_get_untracked() {
            let _ = el.pause();
            let _ = el.remove_attribute("src");
            el.load();
        }
    });

    let on_key = move |e: ev::KeyboardEvent| {
        // Space/Enter on a focused button belongs to the button.
        let on_button = e
            .target()
            .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
            .is_some_and(|el| el.tag_name() == "BUTTON");
        poke();
        match e.key().as_str() {
            " " | "k" | "K" if !on_button || e.key() != " " => {
                e.prevent_default();
                toggle();
            }
            "ArrowRight" | "l" => {
                e.prevent_default();
                skip(10.0);
            }
            "ArrowLeft" | "j" => {
                e.prevent_default();
                skip(-10.0);
            }
            "ArrowUp" => {
                e.prevent_default();
                set_volume(volume.get_untracked() + 0.05);
            }
            "ArrowDown" => {
                e.prevent_default();
                set_volume(volume.get_untracked() - 0.05);
            }
            "m" | "M" => muted.update(|m| *m = !*m),
            "f" | "F" => fullscreen(),
            "n" | "N" => play_next(),
            "Escape" if menu.get_untracked() != Menu::None => menu.set(Menu::None),
            _ => {}
        }
    };

    // Progress bar: click, drag and time preview.
    let frac_at = move |x: i32| {
        bar.get_untracked()
            .map(|b| {
                let r = b.get_bounding_client_rect();
                if r.width() > 0.0 { ((x as f64 - r.left()) / r.width()).clamp(0.0, 1.0) } else { 0.0 }
            })
            .unwrap_or(0.0)
    };
    let on_bar_down = move |e: ev::PointerEvent| {
        if let Some(b) = bar.get_untracked() {
            let _ = b.set_pointer_capture(e.pointer_id());
        }
        dragging.set(Some(frac_at(e.client_x()) * duration()));
    };
    let on_bar_move = move |e: ev::PointerEvent| {
        let f = frac_at(e.client_x());
        hover.set(Some(f));
        if dragging.get_untracked().is_some() {
            dragging.set(Some(f * duration()));
        }
    };
    let on_bar_up = move |_: ev::PointerEvent| {
        if let Some(t) = dragging.get_untracked() {
            dragging.set(None);
            seek(t);
        }
    };

    let ui_visible = move || active.get() || menu.get() != Menu::None || dragging.get().is_some() || !started.get();
    // Pause screen: paused for a while, with no mouse movement.
    let pause_screen = move || started.get() && !playing.get() && !buffering.get() && !ui_visible();

    let mode_label = move || {
        let t = store.t();
        match pb.get().and_then(|p| p.ok()) {
            Some(p) if p.mode == WebPlayMode::Transcode => t.mode_transcode,
            Some(_) if uses_ffmpeg() => t.mode_remux,
            Some(_) => t.mode_direct,
            None => "",
        }
    };
    let go_back = {
        let back_to = back_to.clone();
        move |_| store.navigate(back_to.clone())
    };

    view! {
        <section class="player-page">
            <div
                node_ref=root
                class="player"
                class:show-ui=ui_visible
                class:paused-screen=pause_screen
                tabindex="0"
                on:keydown=on_key
                on:pointermove=move |_| poke()
                on:pointerdown=move |_| poke()
                on:pointerleave=move |_| if playing.get_untracked() { active.set(false) }
            >
                <video
                    node_ref=video
                    playsinline
                    preload="auto"
                    poster=move || backdrop.get().unwrap_or_default()
                    on:click=move |_| {
                        if menu.get_untracked() != Menu::None { menu.set(Menu::None) } else { toggle() }
                    }
                    on:dblclick=move |_| fullscreen()
                    on:timeupdate=move |_| {
                        if let Some(Some(el)) = video.try_get_untracked() { let _ = local.try_set(el.current_time()); }
                        update_buffered();
                    }
                    on:progress=move |_| update_buffered()
                    on:play=move |_| { let _ = playing.try_set(true); let _ = started.try_set(true); poke(); }
                    on:pause=move |_| { let _ = playing.try_set(false); poke(); }
                    on:ended=move |_| on_ended()
                    on:waiting=move |_| { let _ = buffering.try_set(true); }
                    on:playing=move |_| { let _ = buffering.try_set(false); }
                    on:canplay=move |_| { let _ = buffering.try_set(false); }
                ></video>

                <div class="player-subs" aria-live="off">
                    {move || { let t = sub_text(); (!t.is_empty()).then(|| view! { <span>{t}</span> }) }}
                </div>

                // Center: loading, error or the flashing icon.
                <div class="player-center">
                    {move || match pb.get() {
                        Some(Err(e)) => view! { <p class="player-error">{e}</p> }.into_any(),
                        _ if buffering.get() => view! {
                            <div class="player-loading">
                                <div class="player-spinner" aria-hidden="true"></div>
                                <Show when=move || !ready()>
                                    <p>{move || store.t().preparing_video}</p>
                                </Show>
                            </div>
                        }.into_any(),
                        _ => ().into_any(),
                    }}
                    {move || flash.get().map(|(_, icon)| view! {
                        <div class="player-flash" aria-hidden="true">{svg(icon)}</div>
                    })}
                </div>

                // Pause screen with title and description.
                <div class="player-pause-info" aria-hidden=move || (!pause_screen()).to_string()>
                    <p class="player-watching">{move || store.t().watching}</p>
                    <h2>{title_text}</h2>
                    {move || meta.get().filter(|m| !m.overview.is_empty()).map(|m| view! { <p class="player-synopsis">{m.overview}</p> })}
                </div>

                <header class="player-top">
                    <button class="player-icon back" title=move || store.t().back aria-label=move || store.t().back on:click=go_back>
                        {svg(Icon::ArrowBack)}
                    </button>
                    <div class="player-net">
                        <Show when=ready>
                            <span
                                class="player-badge"
                                title=move || pb.get().and_then(|p| p.ok()).map(|p| format!("{} {}x{} · {}", p.video_codec, p.width, p.height, p.audio_codec)).unwrap_or_default()
                            >
                                {mode_label}
                            </span>
                        </Show>
                        <span class="player-peers">
                            {move || { let s = stats.get(); format!("↓ {} · {} peers", speed(s.download_bps), s.peers) }}
                        </span>
                        <span class="player-peers">{move || store.t().seeds} " " <SeedHealth stats=stats/></span>
                        <ShareToggle stats=stats/>
                    </div>
                </header>

                <div class="player-bottom" on:click=|e| e.stop_propagation()>
                    <div class="player-timeline">
                        <div
                            node_ref=bar
                            class="player-seek"
                            class:dragging=move || dragging.get().is_some()
                            role="slider"
                            aria-valuemin="0"
                            aria-valuemax=move || duration().round().to_string()
                            aria-valuenow=move || position().round().to_string()
                            aria-valuetext=move || clock(position())
                            on:pointerdown=on_bar_down
                            on:pointermove=on_bar_move
                            on:pointerup=on_bar_up
                            on:pointercancel=move |_| dragging.set(None)
                            on:pointerleave=move |_| hover.set(None)
                        >
                            <div class="seek-track">
                                <div class="seek-buffer" style:width=move || format!("{:.3}%", frac(buffered.get()) * 100.0)></div>
                                <div class="seek-fill" style:width=move || format!("{:.3}%", frac(position()) * 100.0)></div>
                            </div>
                            <div class="seek-thumb" style:left=move || format!("{:.3}%", frac(position()) * 100.0)></div>
                            {move || hover.get().filter(|_| duration() > 0.0).map(|f| view! {
                                <div class="seek-tip" style:left=format!("{:.3}%", f * 100.0)>{clock(f * duration())}</div>
                            })}
                        </div>
                        <span class="player-remaining" title=move || format!("{} / {}", clock(position()), clock(duration()))>
                            {move || clock((duration() - position()).max(0.0))}
                        </span>
                    </div>

                    <div class="player-bar">
                        <button
                            class="player-icon"
                            title=move || if playing.get() { store.t().pause } else { store.t().play }
                            aria-label=move || if playing.get() { store.t().pause } else { store.t().play }
                            on:click=move |_| toggle()
                        >
                            {move || svg(if playing.get() { Icon::Pause } else { Icon::Play })}
                        </button>
                        <button class="player-icon" title=move || store.t().rewind_10 aria-label=move || store.t().rewind_10 on:click=move |_| skip(-10.0)>
                            {svg(Icon::Back10)}
                        </button>
                        <button class="player-icon" title=move || store.t().forward_10 aria-label=move || store.t().forward_10 on:click=move |_| skip(10.0)>
                            {svg(Icon::Fwd10)}
                        </button>
                        <Show when=move || next.get().is_some()>
                            <button
                                class="player-icon"
                                title=move || format!("{}: {}", store.t().next_video, next.get().map(|(_, t)| t).unwrap_or_default())
                                aria-label=move || store.t().next_video
                                on:click=move |_| play_next()
                            >
                                {svg(Icon::Next)}
                            </button>
                        </Show>
                        <div class="player-volume">
                            <button
                                class="player-icon"
                                title=move || store.t().volume
                                aria-label=move || store.t().volume
                                aria-pressed=move || muted.get().to_string()
                                on:click=move |_| {
                                    if muted.get_untracked() && volume.get_untracked() == 0.0 { set_volume(0.5) } else { muted.update(|m| *m = !*m) }
                                }
                            >
                                {move || {
                                    let v = if muted.get() { 0.0 } else { volume.get() };
                                    svg(if v == 0.0 { Icon::Mute } else if v < 0.5 { Icon::VolLow } else { Icon::VolHigh })
                                }}
                            </button>
                            <input
                                class="volume-range"
                                type="range"
                                min="0"
                                max="1"
                                step="0.01"
                                aria-label=move || store.t().volume
                                style:background-size=move || format!("{:.0}% 100%", if muted.get() { 0.0 } else { volume.get() * 100.0 })
                                prop:value=move || (if muted.get() { 0.0 } else { volume.get() }).to_string()
                                on:input=move |e| if let Ok(v) = event_target_value(&e).parse() { set_volume(v) }
                            />
                        </div>

                        <div class="player-title truncate">{title_text}</div>

                        <div class="player-menu-wrap">
                            <Show when=move || menu.get() == Menu::Tracks>
                                <div class="player-panel tracks" role="dialog" aria-label=move || store.t().audio_and_subs>
                                    <div class="panel-col">
                                        <h3>{move || store.t().audio_track}</h3>
                                        {move || pb.get().and_then(|p| p.ok()).map(|p| p.audio_tracks.into_iter().enumerate().map(|(i, t)| view! {
                                            <button
                                                class="panel-item"
                                                class:selected=move || audio.get() == i
                                                on:click=move |_| {
                                                    if audio.get_untracked() != i {
                                                        let pos = position();
                                                        audio.set(i);
                                                        load_at(pos);
                                                    }
                                                }
                                            >
                                                <span class="check">{svg(Icon::Check)}</span>{t.label}
                                            </button>
                                        }).collect_view())}
                                    </div>
                                    <div class="panel-col">
                                        <h3>{move || store.t().subtitle_track}</h3>
                                        <button
                                            class="panel-item"
                                            class:selected=move || sub_sel.get().is_none()
                                            on:click=move |_| { sub_sel.set(None); start_subs(position()); }
                                        >
                                            <span class="check">{svg(Icon::Check)}</span>{move || store.t().subtitles_off}
                                        </button>
                                        {move || pb.get().and_then(|p| p.ok()).map(|p| p.subtitle_tracks.into_iter().enumerate().map(|(i, t)| view! {
                                            <button
                                                class="panel-item"
                                                class:selected=move || sub_sel.get() == Some(i)
                                                on:click=move |_| { sub_sel.set(Some(i)); start_subs(position()); }
                                            >
                                                <span class="check">{svg(Icon::Check)}</span>{t.label}
                                            </button>
                                        }).collect_view())}
                                    </div>
                                </div>
                            </Show>
                            <Show when=move || menu.get() == Menu::Speed>
                                <div class="player-panel speeds" role="dialog" aria-label=move || store.t().speed>
                                    <h3>{move || store.t().speed}</h3>
                                    <div class="speed-scale">
                                        {SPEEDS.iter().map(|&s| view! {
                                            <button class="speed-step" class:selected=move || rate.get() == s on:click=move |_| rate.set(s)>
                                                <span class="dot"></span>
                                                <span>{format!("{s}x")}</span>
                                            </button>
                                        }).collect_view()}
                                    </div>
                                </div>
                            </Show>
                            <button
                                class="player-icon"
                                class:open=move || menu.get() == Menu::Tracks
                                title=move || store.t().audio_and_subs
                                aria-label=move || store.t().audio_and_subs
                                aria-expanded=move || (menu.get() == Menu::Tracks).to_string()
                                on:click=move |_| menu.update(|m| *m = if *m == Menu::Tracks { Menu::None } else { Menu::Tracks })
                            >
                                {svg(Icon::Subtitles)}
                            </button>
                            <button
                                class="player-icon"
                                class:open=move || menu.get() == Menu::Speed
                                title=move || store.t().speed
                                aria-label=move || store.t().speed
                                aria-expanded=move || (menu.get() == Menu::Speed).to_string()
                                on:click=move |_| menu.update(|m| *m = if *m == Menu::Speed { Menu::None } else { Menu::Speed })
                            >
                                {svg(Icon::Speed)}
                            </button>
                        </div>
                        <button class="player-icon" title=move || store.t().fullscreen aria-label=move || store.t().fullscreen on:click=move |_| fullscreen()>
                            {move || svg(if is_fs.get() { Icon::ExitFull } else { Icon::Full })}
                        </button>
                    </div>
                </div>
            </div>
        </section>
    }
}

/// Shows how much the app is sending to the swarm and turns sharing on/off.
#[component]
fn ShareToggle(stats: RwSignal<StreamStats>) -> impl IntoView {
    let store = use_store();
    let busy = RwSignal::new(false);
    let flip = move |_| {
        if busy.get_untracked() {
            return;
        }
        let enable = !stats.get_untracked().sharing;
        busy.set(true);
        spawn_local(async move {
            match api::set_sharing(enable).await {
                Ok(saved) => {
                    stats.update(|s| s.sharing = saved.share_while_watching);
                    let t = store.tu();
                    store.notify(if saved.share_while_watching { t.sharing_on_toast } else { t.sharing_off_toast });
                }
                Err(e) => store.error(e),
            }
            busy.set(false);
        });
    };
    view! {
        <button
            class="player-share"
            class:off=move || !stats.get().sharing
            aria-pressed=move || stats.get().sharing.to_string()
            title=move || { let t = store.t(); if stats.get().sharing { t.sharing_on_title } else { t.sharing_off_title } }
            on:click=flip
        >
            {move || {
                let (s, t) = (stats.get(), store.t());
                if s.sharing {
                    (t.sharing_status)(&speed(s.upload_bps), &human_bytes(s.uploaded_bytes))
                } else {
                    t.sharing_off.to_string()
                }
            }}
        </button>
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Icon {
    Play,
    Pause,
    Back10,
    Fwd10,
    Next,
    VolHigh,
    VolLow,
    Mute,
    Subtitles,
    Speed,
    Full,
    ExitFull,
    ArrowBack,
    Check,
}

/// Simple line icons (24×24).
fn svg(icon: Icon) -> impl IntoView {
    let d = match icon {
        Icon::Play => "M7 4.5v15a.6.6 0 0 0 .9.5l12.2-7.5a.6.6 0 0 0 0-1L7.9 4a.6.6 0 0 0-.9.5z",
        Icon::Pause => "M6 4h4v16H6zM14 4h4v16h-4z",
        Icon::Back10 => "M12 4.5V1.8L7.5 5.3 12 8.8V6.5a7 7 0 1 1-7 7H3a9 9 0 1 0 9-9z",
        Icon::Fwd10 => "M12 4.5V1.8l4.5 3.5L12 8.8V6.5a7 7 0 1 0 7 7h2a9 9 0 1 1-9-9z",
        Icon::Next => "M5 4.6v14.8a.6.6 0 0 0 .95.5L16 12.5a.6.6 0 0 0 0-1L5.95 4.1a.6.6 0 0 0-.95.5zM17.5 4H20v16h-2.5z",
        Icon::VolHigh => "M3 9v6h4l5 4.5v-15L7 9H3zm12.5 3a4.5 4.5 0 0 0-2.5-4v8a4.5 4.5 0 0 0 2.5-4zM13 3.2v2.1a7 7 0 0 1 0 13.4v2.1a9 9 0 0 0 0-17.6z",
        Icon::VolLow => "M3 9v6h4l5 4.5v-15L7 9H3zm12.5 3a4.5 4.5 0 0 0-2.5-4v8a4.5 4.5 0 0 0 2.5-4z",
        Icon::Mute => "M3 9v6h4l5 4.5v-15L7 9H3zm13.6 3 2.7-2.7-1.4-1.4-2.7 2.7-2.7-2.7-1.4 1.4 2.7 2.7-2.7 2.7 1.4 1.4 2.7-2.7 2.7 2.7 1.4-1.4z",
        Icon::Subtitles => "M3 4h18a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-7l-4 3.5V18H3a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zm1 2v10h8v1.2L13.3 16H20V6H4zm2 3h5v2H6zm7 0h5v2h-5zm-7 3h8v2H6zm10 0h2v2h-2z",
        Icon::Speed => "M12 3a10 10 0 0 0-8.7 15h17.4A10 10 0 0 0 12 3zm0 2a8 8 0 0 1 7.5 11h-15A8 8 0 0 1 12 5zm4.2 3.4-5 3.6a1.5 1.5 0 1 0 1.8 1.6z",
        Icon::Full => "M3 3h7v2H5v5H3V3zm11 0h7v7h-2V5h-5V3zM3 14h2v5h5v2H3v-7zm16 0h2v7h-7v-2h5v-5z",
        Icon::ExitFull => "M8 3h2v7H3V8h5V3zm6 0h2v5h5v2h-7V3zM3 14h7v7H8v-5H3v-2zm11 0h7v2h-5v5h-2v-7z",
        Icon::ArrowBack => "M20 11H7.8l5.6-5.6L12 4l-8 8 8 8 1.4-1.4L7.8 13H20v-2z",
        Icon::Check => "M9 16.2 4.8 12l-1.4 1.4L9 19 21 7l-1.4-1.4z",
    };
    let label = matches!(icon, Icon::Back10 | Icon::Fwd10);
    view! {
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
            <path d=d fill="currentColor"></path>
            {label.then(|| view! { <text x="12" y="16.2" text-anchor="middle" font-size="7" font-weight="700" fill="currentColor">"10"</text> })}
        </svg>
    }
}

fn saved_volume() -> f64 {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(VOLUME_KEY).ok().flatten())
        .and_then(|v| v.parse::<f64>().ok())
        .map_or(1.0, |v| v.clamp(0.0, 1.0))
}

/// Enters or leaves fullscreen. Applies to the whole page (the player already fills the
/// window), so it continues when one video gives way to the next.
fn fullscreen() {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    if doc.fullscreen_element().is_some() {
        doc.exit_fullscreen();
    } else if let Some(el) = doc.document_element() {
        let _ = el.request_fullscreen();
    }
}

/// Opens the built-in player.
pub fn open_player(info_hash: String, file_index: usize, title: Option<String>) {
    let store = use_store();
    store.player_back.set(store.view.get_untracked());
    store.navigate(View::Player(info_hash, file_index, title));
}
