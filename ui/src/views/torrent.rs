use enxame_shared::{MediaMeta, TorrentInfo};
use leptos::{prelude::*, task::spawn_local};

use crate::{
    api,
    components::{add_to_library::AddToLibrary, meta_editor::MetaEditor},
    format::{human_bytes, title_from_file},
    state::use_store,
    views::player::open_player,
};

#[component]
pub fn TorrentView(info_hash: String) -> impl IntoView {
    let store = use_store();
    let data: RwSignal<Option<Result<TorrentInfo, String>>> = RwSignal::new(None);
    let meta: RwSignal<Vec<MediaMeta>> = RwSignal::new(Vec::new());
    // Vídeo com o formulário de informações aberto.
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
                    let mut vids: Vec<_> = info.videos().cloned().collect();
                    vids.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
                    let others: Vec<_> = info.files.iter().filter(|f| !f.is_video).cloned().collect();
                    let hash = info.info_hash.clone();
                    let n_others = others.len();
                    let mut subs = info.subtitle_map();
                    view! {
                        <header class="page-head page-head-row">
                            <h1 class="truncate">{info.name.clone()}</h1>
                            <p class="muted">{let (n, size) = (vids.len(), info.total_size); move || { let t = store.t(); (t.size_sep_total)(&(t.videos)(n), &human_bytes(size)) }}</p>
                        </header>
                        <Show when={let empty = vids.is_empty(); move || empty}>
                            <p class="muted empty">{move || store.t().no_videos}</p>
                        </Show>
                        <ul class="rows">
                            {vids.into_iter().map(|f| {
                                let file_title = title_from_file(&f.name);
                                let idx = f.index;
                                // Título preenchido pela pessoa, senão o nome do arquivo.
                                let title = {
                                    let ft = file_title.clone();
                                    Signal::derive(move || meta.with(|m| m.iter().find(|m| m.file_index == idx).map(|m| m.title.clone())).filter(|t| !t.is_empty()).unwrap_or_else(|| ft.clone()))
                                };
                                let (h1, h2, h3, h4) = (hash.clone(), hash.clone(), hash.clone(), hash.clone());
                                let tracks = subs.remove(&idx).unwrap_or_default();
                                let n_subs = tracks.len();
                                // Dica ao passar o mouse: idioma (ou nome) de cada legenda.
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
                                        {move || meta.with(|m| m.iter().find(|m| m.file_index == idx).cloned())
                                            .filter(|m| m.poster.is_some() || !m.overview.is_empty())
                                            .map(|m| view! {
                                                <div class="meta">
                                                    {m.poster.clone().map(|u| view! { <img class="poster" src=u alt=""/> })}
                                                    <div class="meta-text">
                                                        <strong class="truncate">{move || title.get()}</strong>
                                                        <p class="overview small">{m.overview.clone()}</p>
                                                    </div>
                                                </div>
                                            })}
                                        <div class="row-main">
                                            <span class="row-title truncate">{move || title.get()}</span>
                                            <span class="muted small truncate">
                                                {format!("{} · {}", f.path, human_bytes(f.size))}
                                                <Show when=move || n_subs != 0>
                                                    " · "<span class="subs" title=sub_hint.clone()>{move || (store.t().subtitles)(n_subs)}</span>
                                                </Show>
                                            </span>
                                        </div>
                                        <div class="row-actions">
                                            <button class="btn primary small" on:click=move |_| open_player(h3.clone(), idx, Some(title.get_untracked()))>{move || store.t().play_here}</button>
                                            <button class="btn small" on:click=move |_| store.play(h1.clone(), idx, Some(title.get_untracked()))>{move || store.t().play_in_vlc}</button>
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
                                        <li class="muted small">{format!("{} · {}", f.path, human_bytes(f.size))}</li>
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
