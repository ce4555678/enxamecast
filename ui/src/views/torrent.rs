use enxame_shared::{MediaMeta, TorrentInfo};
use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    components::{
        add_to_library::AddToLibrary,
        meta_editor::MetaEditor,
        poster::{glyph, Glyph, Poster},
    },
    format::{human_bytes, title_from_file},
    state::use_store,
    views::player::open_player,
};

#[component]
pub fn TorrentView(info_hash: String) -> impl IntoView {
    let store = use_store();
    let data: RwSignal<Option<Result<TorrentInfo, String>>> = RwSignal::new(None);
    let meta: RwSignal<Vec<MediaMeta>> = RwSignal::new(Vec::new());
    // Video whose information form is open.
    let editing: RwSignal<Option<usize>> = RwSignal::new(None);
    {
        let hash = info_hash.clone();
        spawn_local(async move { data.set(Some(api::get_torrent(&hash).await)) });
        let hash = info_hash.clone();
        spawn_local(async move {
            if let Ok(m) = api::media_meta(&hash).await {
                meta.set(m);
            }
        });
    }
    view! {
        <section class="page">
            {move || match data.get() {
                None => view! { <p class="muted">{move || store.t().loading}</p> }.into_any(),
                Some(Err(e)) => view! { <p class="error-text">{e}</p> }.into_any(),
                Some(Ok(info)) => {
                    let vids: Vec<_> = info.ordered_videos().into_iter().cloned().collect();
                    let others: Vec<_> = info.files.iter().filter(|f| !f.is_video).cloned().collect();
                    let hash = info.info_hash.clone();
                    let n_others = others.len();
                    let mut subs = info.subtitle_map();
                    view! {
                        <header class="page-head torrent-head">
                            <h1>{info.name.clone()}</h1>
                            <p class="facts">
                                <span>{let n = vids.len(); move || (store.t().videos)(n)}</span>
                                <span>{human_bytes(info.total_size)}</span>
                            </p>
                        </header>
                        <Show when={let empty = vids.is_empty(); move || empty}>
                            <p class="empty">{move || store.t().no_videos}</p>
                        </Show>
                        <ul class="rows">
                            {vids.into_iter().map(|f| {
                                let file_title = title_from_file(&f.name);
                                let idx = f.index;
                                // Title filled in by the user, otherwise the file name.
                                let title = {
                                    let ft = file_title.clone();
                                    Signal::derive(move || meta.with(|m| m.iter().find(|m| m.file_index == idx).map(|m| m.title.clone())).filter(|t| !t.is_empty()).unwrap_or_else(|| ft.clone()))
                                };
                                let (h2, h3, h4) = (hash.clone(), hash.clone(), hash.clone());
                                let tracks = subs.remove(&idx).unwrap_or_default();
                                let n_subs = tracks.len();
                                // Hover tooltip: language (or name) of each subtitle.
                                let sub_hint = tracks
                                    .iter()
                                    .map(|t| match (&t.lang, t.forced) {
                                        (Some(l), false) => l.clone(),
                                        _ => t.label.clone(),
                                    })
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                view! {
                                    <li class="row">
                                        <Poster
                                            src=Signal::derive(move || meta.with(|m| m.iter().find(|m| m.file_index == idx).and_then(|m| m.poster.clone())))
                                            title=title
                                        />
                                        <div class="row-main">
                                            <span class="row-title">{move || title.get()}</span>
                                            {move || meta.with(|m| m.iter().find(|m| m.file_index == idx).map(|m| m.overview.clone()))
                                                .filter(|o| !o.is_empty())
                                                .map(|o| view! { <p class="row-overview">{o}</p> })}
                                            <p class="facts">
                                                <span class="truncate">{f.path.clone()}</span>
                                                <span>{human_bytes(f.size)}</span>
                                                <Show when=move || n_subs != 0>
                                                    <span class="subs" title=sub_hint.clone()>{move || (store.t().subtitles)(n_subs)}</span>
                                                </Show>
                                            </p>
                                        </div>
                                        <div class="row-actions">
                                            <button class="btn small play-btn" on:click=move |_| open_player(h3.clone(), idx, Some(title.get_untracked()))>
                                                {glyph(Glyph::Play)}
                                                {move || store.t().play_here}
                                            </button>
                                            <AddToLibrary info_hash=h2 file_index=idx title=file_title.clone()/>
                                            <button class="btn ghost small" aria-expanded=move || (editing.get() == Some(idx)).to_string() on:click=move |_| editing.update(|e| *e = if *e == Some(idx) { None } else { Some(idx) })>
                                                {move || store.t().edit_info}
                                            </button>
                                        </div>
                                        <Show when=move || editing.get() == Some(idx)>
                                            <MetaEditor info_hash=h4.clone() file_index=idx default_title=file_title.clone() meta=meta editing=editing/>
                                        </Show>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        <Show when=move || n_others != 0>
                            <details class="others">
                                <summary>{move || (store.t().other_files)(n_others)}</summary>
                                <ul class="plain">
                                    {others.iter().map(|f| view! {
                                        <li class="facts"><span>{f.path.clone()}</span><span>{human_bytes(f.size)}</span></li>
                                    }).collect_view()}
                                </ul>
                            </details>
                        </Show>
                    }.into_any()
                }
            }}
        </section>
    }
}
