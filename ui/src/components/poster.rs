//! Poster of a video or library: the cover the user chose or, without a cover,
//! a typographic poster with the title.

use leptos::prelude::*;

/// How many background colors the typographic poster has (see `.type-poster[data-tone]`).
const TONES: u32 = 5;

/// Color of the typographic poster: always the same for the same title.
fn tone(title: &str) -> u32 {
    title
        .chars()
        .fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32))
        % TONES
}

/// 2:3 frame with the image, or with the title when there is no image.
#[component]
pub fn Poster(
    #[prop(into)] src: Signal<Option<String>>,
    #[prop(into)] title: Signal<String>,
) -> impl IntoView {
    view! {
        <div class="poster-frame">
            {move || match src.get() {
                Some(u) => view! { <img src=u alt="" loading="lazy"/> }.into_any(),
                None => {
                    let t = title.get();
                    let data_tone = tone(&t).to_string();
                    view! {
                        <div class="type-poster" data-tone=data_tone aria-hidden="true">{t}</div>
                    }
                    .into_any()
                }
            }}
        </div>
    }
}

#[derive(Clone, Copy)]
pub enum Glyph {
    Play,
    Edit,
    Plus,
    Close,
}

/// Interface icons (drawn at 24×24, in the text color).
pub fn glyph(g: Glyph) -> impl IntoView {
    let d = match g {
        Glyph::Play => "M7 4.6v14.8a.6.6 0 0 0 .92.5l11.3-7.4a.6.6 0 0 0 0-1L7.92 4.1a.6.6 0 0 0-.92.5z",
        Glyph::Edit => "M4 17.3V20h2.7l8-8-2.7-2.7-8 8zM19.7 7a1 1 0 0 0 0-1.4L18.4 4.3a1 1 0 0 0-1.4 0l-1.6 1.6L18.1 8.6z",
        Glyph::Plus => "M11 5h2v6h6v2h-6v6h-2v-6H5v-2h6z",
        Glyph::Close => "M6.4 5 12 10.6 17.6 5 19 6.4 13.4 12l5.6 5.6-1.4 1.4-5.6-5.6L6.4 19 5 17.6l5.6-5.6L5 6.4z",
    };
    view! {
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
            <path d=d fill="currentColor"></path>
        </svg>
    }
}
