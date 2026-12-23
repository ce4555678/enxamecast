use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    components::poster::{glyph, Glyph},
    format::human_bytes,
    state::{use_store, View},
};

#[component]
pub fn Home() -> impl IntoView {
    let store = use_store();
    let input = RwSignal::new(String::new());
    let loading = RwSignal::new(false);

    let open = move || {
        let text = input.get_untracked();
        if text.trim().is_empty() || loading.get_untracked() {
            return;
        }
        loading.set(true);
        spawn_local(async move {
            let r = api::resolve_magnet(&text).await;
            loading.set(false);
            match r {
                Ok(info) => {
                    input.set(String::new());
                    store.reload_recent();
                    if info.videos().count() == 0 {
                        store.notify(store.tu().no_videos_toast);
                    }
                    store.navigate(View::Torrent(info.info_hash));
                }
                Err(e) => store.error(e),
            }
        });
    };

    view! {
        <section class="page">
            <header class="home-hero">
                <h1>{move || store.t().home_title}</h1>
                <p>{move || store.t().home_lead}</p>
                <form class="magnet-form" on:submit=move |ev| { ev.prevent_default(); open(); }>
                    <textarea
                        rows="1"
                        placeholder="magnet:?xt=urn:btih:…"
                        aria-label="Magnet"
                        spellcheck="false"
                        prop:value=move || input.get()
                        on:input=move |ev| input.set(event_target_value(&ev))
                        on:keydown=move |ev| {
                            if ev.key() == "Enter" && !ev.shift_key() {
                                ev.prevent_default();
                                open();
                            }
                        }
                    ></textarea>
                    <button class="btn primary" type="submit" disabled=move || loading.get()>
                        {move || if loading.get() { store.t().searching } else { store.t().open }}
                    </button>
                </form>
                <Show when=move || loading.get()>
                    <p class="muted small searching" role="status">{move || store.t().searching_hint}</p>
                </Show>
            </header>

            <h2 class="section-title">{move || store.t().recent}</h2>
            <Show
                when=move || !store.recent.get().is_empty()
                fallback=move || view! { <p class="empty">{move || store.t().recent_empty}</p> }
            >
                <ul class="recent-list">
                    <For
                        each=move || store.recent.get()
                        key=|r| (r.info_hash.clone(), r.last_opened_at.clone())
                        children=move |r| {
                            let hash = r.info_hash.clone();
                            let hash2 = r.info_hash.clone();
                            let (n, size) = (r.video_count, r.total_size);
                            view! {
                                <li class="recent-item">
                                    <button class="recent-open" on:click=move |_| store.navigate(View::Torrent(hash.clone()))>
                                        <span class="recent-name truncate">{r.name.clone()}</span>
                                        <span class="facts">
                                            <span>{move || (store.t().videos)(n)}</span>
                                            <span>{human_bytes(size)}</span>
                                        </span>
                                    </button>
                                    <button
                                        class="icon-btn"
                                        title=move || store.t().forget_recent
                                        aria-label=move || store.t().forget_recent
                                        on:click=move |_| {
                                            let h = hash2.clone();
                                            spawn_local(async move {
                                                if let Err(e) = api::forget_torrent(&h).await { store.error(e) }
                                                store.reload_recent();
                                            });
                                        }
                                    >{glyph(Glyph::Close)}</button>
                                </li>
                            }
                        }
                    />
                </ul>
            </Show>
        </section>
    }
}
