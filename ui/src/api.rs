//! Bridge to the Tauri backend: command `invoke`s and events.

use enxame_shared::*;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn tauri_invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen, catch)]
    async fn tauri_listen(event: &str, handler: &js_sys::Function) -> Result<JsValue, JsValue>;
}

/// Calls a backend command. Argument names go in camelCase.
pub async fn call<T: DeserializeOwned>(cmd: &str, args: serde_json::Value) -> Result<T, String> {
    let ser = serde_wasm_bindgen::Serializer::json_compatible();
    let args = args.serialize(&ser).map_err(|e| e.to_string())?;
    match tauri_invoke(cmd, args).await {
        Ok(v) => serde_wasm_bindgen::from_value(v).map_err(|e| e.to_string()),
        Err(e) => Err(e
            .as_string()
            .unwrap_or_else(|| crate::i18n::Lang::load().tr().unexpected_error.to_string())),
    }
}

/// Listens to a backend event for the rest of the window's life.
pub async fn listen<T: DeserializeOwned + 'static>(event: &str, f: impl Fn(T) + 'static) {
    #[derive(Deserialize)]
    struct Event<T> {
        payload: T,
    }
    let cb = Closure::<dyn Fn(JsValue)>::new(move |v: JsValue| {
        if let Ok(e) = serde_wasm_bindgen::from_value::<Event<T>>(v) {
            f(e.payload);
        }
    });
    let _ = tauri_listen(event, cb.as_ref().unchecked_ref()).await;
    cb.forget();
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub db_path: String,
}

/// Tells the backend the language, so error messages come translated.
pub async fn set_language(code: &str) -> Result<(), String> {
    call("set_language", json!({ "lang": code })).await
}
pub async fn app_info() -> Result<AppInfo, String> {
    call("app_info", json!({})).await
}
pub async fn resolve_magnet(input: &str) -> Result<TorrentInfo, String> {
    call("resolve_magnet", json!({ "input": input })).await
}
pub async fn get_torrent(info_hash: &str) -> Result<TorrentInfo, String> {
    call("get_torrent", json!({ "infoHash": info_hash })).await
}
pub async fn recent_torrents() -> Result<Vec<RecentTorrent>, String> {
    call("recent_torrents", json!({})).await
}
pub async fn forget_torrent(info_hash: &str) -> Result<(), String> {
    call("forget_torrent", json!({ "infoHash": info_hash })).await
}
pub async fn stream_stats(info_hash: &str, file_index: usize) -> Result<StreamStats, String> {
    call(
        "stream_stats",
        json!({ "infoHash": info_hash, "fileIndex": file_index }),
    )
    .await
}
pub async fn prepare_web_playback(
    info_hash: &str,
    file_index: usize,
    title: Option<&str>,
) -> Result<WebPlayback, String> {
    call(
        "prepare_web_playback",
        json!({ "infoHash": info_hash, "fileIndex": file_index, "title": title }),
    )
    .await
}
pub async fn web_progress(
    info_hash: &str,
    file_index: usize,
    position: f64,
    duration: f64,
) -> Result<(), String> {
    call(
        "web_progress",
        json!({ "infoHash": info_hash, "fileIndex": file_index, "position": position, "duration": duration }),
    )
    .await
}
pub async fn start_subtitles(
    info_hash: &str,
    file_index: usize,
    track_id: &str,
    start: f64,
    session: u64,
) -> Result<(), String> {
    call(
        "start_subtitles",
        json!({ "infoHash": info_hash, "fileIndex": file_index, "trackId": track_id, "start": start, "session": session }),
    )
    .await
}
pub async fn stop_subtitles() -> Result<(), String> {
    call("stop_subtitles", json!({})).await
}
/// Sends an interface error to the app's log.
pub fn ui_log(message: String) {
    wasm_bindgen_futures::spawn_local(async move {
        let _: Result<(), String> = call("ui_log", json!({ "message": message })).await;
    });
}
pub async fn media_meta(info_hash: &str) -> Result<Vec<MediaMeta>, String> {
    call("media_meta", json!({ "infoHash": info_hash })).await
}
pub async fn save_media_text(
    info_hash: &str,
    file_index: usize,
    title: &str,
    overview: &str,
) -> Result<MediaMeta, String> {
    call(
        "save_media_text",
        json!({ "infoHash": info_hash, "fileIndex": file_index, "title": title, "overview": overview }),
    )
    .await
}
/// `kind`: "poster" or "backdrop". `None` if the user canceled.
pub async fn pick_media_image(
    info_hash: &str,
    file_index: usize,
    kind: &str,
) -> Result<Option<MediaMeta>, String> {
    let t = crate::i18n::Lang::load().tr();
    let title = if kind == "poster" { t.poster } else { t.backdrop };
    call(
        "pick_media_image",
        json!({ "infoHash": info_hash, "fileIndex": file_index, "kind": kind, "dialogTitle": title, "filterLabel": t.images_filter }),
    )
    .await
}
pub async fn remove_media_image(
    info_hash: &str,
    file_index: usize,
    kind: &str,
) -> Result<MediaMeta, String> {
    call(
        "remove_media_image",
        json!({ "infoHash": info_hash, "fileIndex": file_index, "kind": kind }),
    )
    .await
}
pub async fn media_backdrop(info_hash: &str, file_index: usize) -> Result<Option<String>, String> {
    call("media_backdrop", json!({ "infoHash": info_hash, "fileIndex": file_index })).await
}
pub async fn list_libraries() -> Result<Vec<Library>, String> {
    call("list_libraries", json!({})).await
}
pub async fn create_library(name: &str) -> Result<Library, String> {
    call("create_library", json!({ "name": name })).await
}
pub async fn update_library(id: i64, name: &str, description: &str) -> Result<Library, String> {
    call(
        "update_library",
        json!({ "id": id, "name": name, "description": description }),
    )
    .await
}
/// Chooses the library cover. `None` if the user canceled.
pub async fn pick_library_cover(id: i64) -> Result<Option<Library>, String> {
    let t = crate::i18n::Lang::load().tr();
    call(
        "pick_library_cover",
        json!({ "id": id, "dialogTitle": t.library_cover, "filterLabel": t.images_filter }),
    )
    .await
}
pub async fn remove_library_cover(id: i64) -> Result<Library, String> {
    call("remove_library_cover", json!({ "id": id })).await
}
pub async fn library_cover(id: i64) -> Result<Option<String>, String> {
    call("library_cover", json!({ "id": id })).await
}
pub async fn list_categories() -> Result<Vec<Category>, String> {
    call("list_categories", json!({})).await
}
pub async fn create_category(name: &str, color: &str) -> Result<Category, String> {
    call("create_category", json!({ "name": name, "color": color })).await
}
pub async fn update_category(id: i64, name: &str, color: &str) -> Result<Category, String> {
    call(
        "update_category",
        json!({ "id": id, "name": name, "color": color }),
    )
    .await
}
pub async fn delete_category(id: i64) -> Result<(), String> {
    call("delete_category", json!({ "id": id })).await
}
/// Replaces a video's categories; returns the resulting ones.
pub async fn set_media_categories(
    info_hash: &str,
    file_index: usize,
    category_ids: &[i64],
) -> Result<Vec<i64>, String> {
    call(
        "set_media_categories",
        json!({ "infoHash": info_hash, "fileIndex": file_index, "categoryIds": category_ids }),
    )
    .await
}
pub async fn delete_library(id: i64) -> Result<(), String> {
    call("delete_library", json!({ "id": id })).await
}
pub async fn library_items(library_id: i64) -> Result<Vec<LibraryItem>, String> {
    call("library_items", json!({ "libraryId": library_id })).await
}
pub async fn add_to_library(
    library_id: i64,
    info_hash: &str,
    file_index: usize,
    title: &str,
) -> Result<bool, String> {
    call("add_to_library", json!({ "libraryId": library_id, "infoHash": info_hash, "fileIndex": file_index, "title": title })).await
}
pub async fn update_library_item(item_id: i64, title: &str, notes: &str) -> Result<(), String> {
    call(
        "update_library_item",
        json!({ "itemId": item_id, "title": title, "notes": notes }),
    )
    .await
}
pub async fn remove_library_item(item_id: i64) -> Result<(), String> {
    call("remove_library_item", json!({ "itemId": item_id })).await
}
/// `None` exports all libraries in a single file.
pub async fn export_library(id: Option<i64>) -> Result<Option<String>, String> {
    let t = crate::i18n::Lang::load().tr();
    call(
        "export_library",
        json!({ "id": id, "dialogTitle": if id.is_some() { t.export_dialog_title } else { t.export_all_dialog_title }, "filterLabel": t.library_filter }),
    )
    .await
}
pub async fn import_library() -> Result<Option<ImportReport>, String> {
    let t = crate::i18n::Lang::load().tr();
    call(
        "import_library",
        json!({ "dialogTitle": t.import_dialog_title, "filterLabel": t.library_filter }),
    )
    .await
}
pub async fn terms_status() -> Result<bool, String> {
    call("terms_status", json!({})).await
}
pub async fn accept_terms() -> Result<(), String> {
    call("accept_terms", json!({})).await
}
pub async fn quit_app() -> Result<(), String> {
    call("quit_app", json!({})).await
}
pub async fn get_settings() -> Result<Settings, String> {
    call("get_settings", json!({})).await
}
pub async fn save_settings(settings: &Settings) -> Result<Settings, String> {
    call("save_settings", json!({ "settings": settings })).await
}
/// Turns sharing with the swarm while watching on or off.
pub async fn set_sharing(enabled: bool) -> Result<Settings, String> {
    call("set_sharing", json!({ "enabled": enabled })).await
}
