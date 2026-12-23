//! Global interface state (similar to a Zustand store, but with Leptos signals).

use std::time::Duration;

use enxame_shared::{Category, Library, RecentTorrent};
use leptos::{prelude::*, task::spawn_local};
use wasm_bindgen::{prelude::*, JsCast};

use crate::{
    api::{self, AppInfo},
    i18n::{Lang, Tr},
};

#[derive(Debug, Clone, PartialEq)]
pub enum View {
    Home,
    Torrent(String),
    Library(i64),
    Settings,
    /// Built-in player: (info_hash, file_index, title).
    Player(String, usize, Option<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    pub id: u64,
}

#[derive(Clone, Copy)]
pub struct Store {
    pub view: RwSignal<View>,
    pub libraries: RwSignal<Vec<Library>>,
    pub categories: RwSignal<Vec<Category>>,
    pub recent: RwSignal<Vec<RecentTorrent>>,
    /// Screen the player was opened from (the "back" button returns to it).
    pub player_back: RwSignal<View>,
    pub toast: RwSignal<Option<Toast>>,
    pub info: RwSignal<Option<AppInfo>>,
    pub lang: RwSignal<Lang>,
    /// Built-in player subtitle: number of the current request and cues received.
    pub sub_session: RwSignal<u64>,
    pub sub_cues: RwSignal<Vec<enxame_shared::SubtitleCue>>,
}

impl Store {
    pub fn new() -> Self {
        Self {
            view: RwSignal::new(View::Home),
            libraries: RwSignal::new(Vec::new()),
            categories: RwSignal::new(Vec::new()),
            recent: RwSignal::new(Vec::new()),
            player_back: RwSignal::new(View::Home),
            toast: RwSignal::new(None),
            info: RwSignal::new(None),
            lang: RwSignal::new(Lang::load()),
            sub_session: RwSignal::new(0),
            sub_cues: RwSignal::new(Vec::new()),
        }
    }

    /// Texts in the current language (reactive: the screen rebuilds when the language changes).
    pub fn t(self) -> &'static Tr {
        self.lang.get().tr()
    }

    /// Texts in the current language, without registering a dependency (for callbacks).
    pub fn tu(self) -> &'static Tr {
        self.lang.get_untracked().tr()
    }

    pub fn set_lang(self, lang: Lang) {
        lang.save();
        self.lang.set(lang);
        spawn_local(async move {
            let _ = api::set_language(lang.code()).await;
        });
    }

    /// Screen change with View Transitions, when the webview supports it.
    ///
    /// On WebKit (WebKitGTK on Linux, WKWebView on macOS) the transition leaves the
    /// content area black: the DOM is updated, but the compositor does not repaint.
    /// There the change is direct.
    pub fn navigate(self, to: View) {
        if self.view.get_untracked() == to {
            return;
        }
        let view = self.view;
        let is_webkit = web_sys::window()
            .and_then(|w| w.navigator().user_agent().ok())
            .is_some_and(|ua| !ua.contains("Chrome") && !ua.contains("Firefox"));
        let doc = web_sys::window().and_then(|w| w.document());
        let start = doc
            .as_ref()
            .filter(|_| !is_webkit)
            .and_then(|d| js_sys::Reflect::get(d, &"startViewTransition".into()).ok())
            .filter(|f| f.is_function());
        match (doc, start) {
            (Some(doc), Some(start)) => {
                let cb = Closure::once_into_js(move || {
                    // Returns a promise that resolves after Leptos updates the screen.
                    js_sys::Promise::new(&mut |resolve, _| {
                        view.set(to.clone());
                        let _ = web_sys::window()
                            .unwrap()
                            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 16);
                    })
                });
                let f: js_sys::Function = start.unchecked_into();
                let _ = f.call1(&doc, &cb);
            }
            _ => view.set(to),
        }
    }

    pub fn notify(self, text: impl Into<String>) {
        self.show_toast(text.into(), false);
    }

    pub fn error(self, text: impl Into<String>) {
        self.show_toast(text.into(), true);
    }

    fn show_toast(self, text: String, error: bool) {
        let id = js_sys::Date::now() as u64;
        self.toast.set(Some(Toast { text, error, id }));
        let toast = self.toast;
        set_timeout(
            move || {
                if toast.get_untracked().is_some_and(|t| t.id == id) {
                    toast.set(None);
                }
            },
            Duration::from_millis(if error { 7000 } else { 4000 }),
        );
    }

    pub fn reload_libraries(self) {
        spawn_local(async move {
            match api::list_libraries().await {
                Ok(l) => self.libraries.set(l),
                Err(e) => self.error(e),
            }
        });
    }

    pub fn reload_categories(self) {
        spawn_local(async move {
            match api::list_categories().await {
                Ok(c) => self.categories.set(c),
                Err(e) => self.error(e),
            }
        });
    }

    pub fn reload_recent(self) {
        spawn_local(async move {
            if let Ok(r) = api::recent_torrents().await {
                self.recent.set(r);
            }
        });
    }
}

pub fn use_store() -> Store {
    expect_context::<Store>()
}
