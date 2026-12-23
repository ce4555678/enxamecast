//! Types exchanged between the backend (Tauri) and the interface (Leptos).
//!
//! Everything here is serialized to JSON by Tauri's `invoke`, which is why the
//! fields use camelCase on the JavaScript side.

use serde::{Deserialize, Serialize};

pub mod lang;
pub mod subtitles;

pub use subtitles::{is_subtitle_name, preferred_subtitle, SubtitleTrack};

/// App name in a single place. Change it here to rename everything visible.
pub const APP_NAME: &str = "Enxamecast";

/// Version of the terms of use. Increase it when the text changes, to ask for acceptance again.
pub const TERMS_VERSION: i64 = 1;
/// Text of the terms of use in Portuguese (same as the TERMOS.md file).
pub const TERMS_MD: &str = include_str!("../../../TERMOS.md");
/// Terms of use in English (TERMS.md).
pub const TERMS_EN_MD: &str = include_str!("../../../TERMS.md");
/// Terms of use in Spanish (TERMINOS.md).
pub const TERMS_ES_MD: &str = include_str!("../../../TERMINOS.md");

/// Format version of exported library files.
pub const LIBRARY_FORMAT_VERSION: i64 = 1;
/// Optional features written to exported files. They only add tables and
/// columns that old versions ignore, so they do not change `LIBRARY_FORMAT_VERSION`.
pub const LIBRARY_FORMAT_FEATURES: &str = "categories,library_cover";
/// Extension of library files (without the dot).
pub const LIBRARY_EXTENSION: &str = "enxamecast";

/// Default limit of the in-memory buffer, in MB.
pub const DEFAULT_BUFFER_MB: u64 = 256;
/// Smallest and largest limits accepted for the buffer, in MB.
pub const MIN_BUFFER_MB: u64 = 64;
pub const MAX_BUFFER_MB: u64 = 4096;

/// Default upload limit while the video plays, in kbit/s (5 Mbps).
pub const DEFAULT_UPLOAD_LIMIT_KBPS: u32 = 5_000;
/// Upload limit options offered in the interface, in kbit/s (0 = no limit).
pub const UPLOAD_LIMIT_CHOICES_KBPS: &[u32] = &[1_000, 5_000, 20_000, 0];
/// Smallest limit accepted, in kbit/s. Below this, librqbit's limiter cannot
/// release even one 16 KiB block per second.
pub const MIN_UPLOAD_LIMIT_KBPS: u32 = 256;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFile {
    pub index: usize,
    pub path: String,
    pub name: String,
    pub size: u64,
    pub is_video: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentInfo {
    pub info_hash: String,
    pub name: String,
    pub magnet: String,
    pub total_size: u64,
    pub files: Vec<TorrentFile>,
}

impl TorrentInfo {
    pub fn videos(&self) -> impl Iterator<Item = &TorrentFile> {
        self.files.iter().filter(|f| f.is_video)
    }

    /// Videos in the order they appear on screen and play in sequence.
    pub fn ordered_videos(&self) -> Vec<&TorrentFile> {
        let mut videos: Vec<_> = self.videos().collect();
        videos.sort_by(|a, b| natural_cmp(&a.path, &b.path));
        videos
    }

    /// The video that comes after this one in the torrent.
    pub fn next_video(&self, file_index: usize) -> Option<&TorrentFile> {
        let videos = self.ordered_videos();
        let i = videos.iter().position(|f| f.index == file_index)?;
        videos.get(i + 1).copied()
    }
}

/// Compares names ignoring case and with numbers by value
/// ("Episódio 2" comes before "Episódio 10").
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    fn split_number(s: &str) -> (&str, &str) {
        let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        (s[..end].trim_start_matches('0'), &s[end..])
    }

    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.as_str(), b.as_str());
    loop {
        let (Some(cx), Some(cy)) = (x.chars().next(), y.chars().next()) else {
            // One has ended. On a tie ("01" and "1") the text decides, so the order is always the same.
            return x.len().cmp(&y.len()).then_with(|| a.cmp(&b));
        };
        let order = if cx.is_ascii_digit() && cy.is_ascii_digit() {
            let ((nx, rx), (ny, ry)) = (split_number(x), split_number(y));
            (x, y) = (rx, ry);
            nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny))
        } else {
            (x, y) = (&x[cx.len_utf8()..], &y[cy.len_utf8()..]);
            cx.cmp(&cy)
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// Torrent opened at some point, for the recents list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecentTorrent {
    pub info_hash: String,
    pub name: String,
    pub total_size: u64,
    pub video_count: usize,
    pub last_opened_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub item_count: i64,
    pub created_at: String,
    pub updated_at: String,
    /// Whether the library has a cover (the image is requested separately because it is large).
    #[serde(default)]
    pub has_cover: bool,
}

/// Label the user puts on videos (e.g. Documentary, Anime). Applies to the video
/// in any library and goes along when the library is exported.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: i64,
    pub name: String,
    /// Color in `#rrggbb` format, or empty for the default color.
    pub color: String,
    /// How many videos have this category.
    pub item_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    pub id: i64,
    pub library_id: i64,
    pub info_hash: String,
    pub file_index: usize,
    pub title: String,
    pub notes: String,
    pub size: u64,
    pub torrent_name: String,
    pub added_at: String,
    /// The video's categories (`Category` ids).
    #[serde(default)]
    pub category_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StreamStats {
    pub download_bps: f64,
    pub upload_bps: f64,
    pub peers: usize,
    /// How many of the connected peers have the complete torrent.
    #[serde(default)]
    pub seeds: usize,
    /// Peers the engine disconnected because there is nothing left to download for now.
    #[serde(default)]
    pub idle_peers: usize,
    /// Bytes of the video currently held in memory.
    pub buffer_used: u64,
    pub buffer_limit: u64,
    /// How many contiguous bytes are ready from the current position.
    pub ready_ahead: u64,
    /// How many times the torrent was reopened to fetch ranges already discarded.
    pub refetches: u32,
    pub state: String,
    /// The app is sending data to other peers ("share while I watch" option).
    pub sharing: bool,
    /// Bytes already sent to other peers for this video.
    pub uploaded_bytes: u64,
}

/// Torrent health, based on the seeds connected now (not the swarm total).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedHealth {
    /// Nobody connected yet: cannot be assessed.
    Unknown,
    /// Nothing to download now: the engine dropped the seeds and returns to them when needed.
    Idle,
    /// There are peers, but none has the complete torrent.
    NoSeeds,
    Weak,
    Fair,
    Good,
}

impl StreamStats {
    pub fn seed_health(&self) -> SeedHealth {
        match (self.seeds, self.peers) {
            (0, _) if self.idle_peers > 0 => SeedHealth::Idle,
            (0, 0) => SeedHealth::Unknown,
            (0, _) => SeedHealth::NoSeeds,
            (1..=2, _) => SeedHealth::Weak,
            (3..=9, _) => SeedHealth::Fair,
            _ => SeedHealth::Good,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub buffer_mb: u64,
    /// Sends other peers the ranges held in memory while the video plays.
    #[serde(default = "default_true")]
    pub share_while_watching: bool,
    /// Upload limit in kbit/s; 0 = no limit.
    #[serde(default = "default_upload_limit")]
    pub upload_limit_kbps: u32,
}

fn default_true() -> bool {
    true
}

fn default_upload_limit() -> u32 {
    DEFAULT_UPLOAD_LIMIT_KBPS
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            buffer_mb: DEFAULT_BUFFER_MB,
            share_while_watching: true,
            upload_limit_kbps: DEFAULT_UPLOAD_LIMIT_KBPS,
        }
    }
}

impl Settings {
    /// Upload limit in bytes per second (`None` = no limit).
    pub fn upload_limit_bytes_per_sec(&self) -> Option<u32> {
        (self.upload_limit_kbps > 0)
            .then(|| self.upload_limit_kbps.max(MIN_UPLOAD_LIMIT_KBPS).saturating_mul(1000 / 8))
    }
}

/// Information the user filled in for a torrent's video.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaMeta {
    pub info_hash: String,
    pub file_index: usize,
    /// Title chosen by the user (empty: uses the file name).
    pub title: String,
    pub overview: String,
    /// Poster as a `data:` URL (small, comes along with the list).
    pub poster: Option<String>,
    /// Has a background image (requested separately: it is larger).
    pub has_backdrop: bool,
}

/// How the video reaches the app's `<video>`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WebPlayMode {
    /// The file already plays in the webview: goes directly, with Range.
    Direct,
    /// FFmpeg only changes the container (and maybe the audio). Cheap.
    Remux,
    /// FFmpeg re-encodes the video to H.264. Uses CPU.
    Transcode,
}

/// Video ready for the built-in player.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebPlayback {
    pub info_hash: String,
    pub file_index: usize,
    pub title: String,
    pub mode: WebPlayMode,
    /// Duration in seconds (0 if FFmpeg could not tell).
    pub duration: f64,
    pub video_codec: String,
    pub audio_codec: String,
    pub width: u32,
    pub height: u32,
    /// Address of the original file (direct mode).
    pub direct_url: String,
    /// FFmpeg address; the interface adds `start`, `a`, `tv` and `ta` (see [`WebPlayback::stream_at`]).
    pub stream_url: String,
    pub resume_at: Option<f64>,
    /// The video needs re-encoding (it is not 8-bit H.264).
    pub transcode_video: bool,
    pub audio_tracks: Vec<WebAudioTrack>,
    /// Text subtitles: embedded in the file and files from the torrent.
    pub subtitle_tracks: Vec<WebSubtitleTrack>,
    /// Subtitle that starts turned on (index in `subtitle_tracks`).
    pub default_subtitle: Option<usize>,
}

/// Subtitle the user can choose in the built-in player.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebSubtitleTrack {
    /// "e:N" (N-th embedded subtitle) or "x:N" (file N of the torrent).
    pub id: String,
    pub label: String,
    pub lang: Option<String>,
    pub forced: bool,
}

impl WebSubtitleTrack {
    /// Embedded: must be read along with the video, from the current position.
    pub fn is_embedded(&self) -> bool {
        self.id.starts_with("e:")
    }
}

/// One subtitle cue, in seconds from the start of the video.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// `subtitle-cues` event: cues that just came out of FFmpeg.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCues {
    /// Number chosen by the interface when requesting the subtitle (discards old responses).
    pub session: u64,
    pub cues: Vec<SubtitleCue>,
    /// The subtitle has ended (or failed).
    pub done: bool,
    pub error: Option<String>,
}

/// Audio track the user can choose in the built-in player.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebAudioTrack {
    pub label: String,
    /// The audio must be converted to AAC (AC3, DTS, Opus...).
    pub transcode: bool,
    pub default: bool,
}

impl WebPlayback {
    /// FFmpeg address starting at `start` seconds, with the `audio` track.
    pub fn stream_at(&self, start: f64, audio: usize) -> String {
        let ta = self.audio_tracks.get(audio).is_some_and(|t| t.transcode);
        format!(
            "{}?start={:.3}&a={audio}&tv={}&ta={}",
            self.stream_url,
            start.max(0.0),
            u8::from(self.transcode_video),
            u8::from(ta)
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub library_id: i64,
    pub library_name: String,
    pub items_added: usize,
    pub items_skipped: usize,
    pub torrents_added: usize,
    /// Categories that did not exist yet and were created.
    #[serde(default)]
    pub categories_added: usize,
}

/// Extensions treated as video.
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "mpg", "mpeg", "ts", "m2ts", "ogv",
    "3gp",
];

pub fn is_video_name(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((_, ext)) => VIDEO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()),
        None => false,
    }
}

/// MIME type used to serve the file to the player.
pub fn mime_for(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        // Many webviews only try to play MKV when it arrives as WebM.
        "mkv" => "video/webm",
        "mov" => "video/quicktime",
        "ogv" => "video/ogg",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "flv" => "video/x-flv",
        "mpg" | "mpeg" => "video/mpeg",
        "ts" | "m2ts" => "video/mp2t",
        "3gp" => "video/3gpp",
        "srt" => "application/x-subrip",
        "vtt" => "text/vtt",
        _ => "application/octet-stream",
    }
}

/// Formats bytes as readable text (pt-BR).
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_detection() {
        assert!(is_video_name("Filme.MKV"));
        assert!(is_video_name("a/b/c.mp4"));
        assert!(!is_video_name("legenda.srt"));
        assert!(!is_video_name("sem_extensao"));
    }

    #[test]
    fn videos_play_in_order() {
        let paths = ["s/E10.mkv", "s/e2.mkv", "s/E01.mkv", "s/leia.txt", "s/Extra.mkv", "S/e1.mkv"];
        let info = TorrentInfo {
            info_hash: "h".into(),
            name: "s".into(),
            magnet: String::new(),
            total_size: 0,
            files: paths
                .iter()
                .enumerate()
                .map(|(index, p)| TorrentFile {
                    index,
                    path: p.to_string(),
                    name: p.to_string(),
                    size: 1,
                    is_video: is_video_name(p),
                })
                .collect(),
        };
        let order: Vec<_> = info.ordered_videos().iter().map(|f| f.index).collect();
        assert_eq!(order, [2, 5, 1, 0, 4]);
        assert_eq!(info.next_video(1).map(|f| f.index), Some(0));
        assert_eq!(info.next_video(4), None, "último");
        assert_eq!(info.next_video(3), None, "não é vídeo");
    }

    #[test]
    fn seed_health_levels() {
        let health = |seeds, peers| {
            StreamStats {
                seeds,
                peers,
                ..Default::default()
            }
            .seed_health()
        };
        assert_eq!(health(0, 0), SeedHealth::Unknown);
        assert_eq!(health(0, 5), SeedHealth::NoSeeds);
        assert_eq!(health(1, 1), SeedHealth::Weak);
        assert_eq!(health(2, 9), SeedHealth::Weak);
        assert_eq!(health(3, 9), SeedHealth::Fair);
        assert_eq!(health(9, 9), SeedHealth::Fair);
        assert_eq!(health(10, 40), SeedHealth::Good);
        let idle = StreamStats {
            peers: 2,
            idle_peers: 3,
            ..Default::default()
        };
        assert_eq!(idle.seed_health(), SeedHealth::Idle);
    }

    #[test]
    fn bytes() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1536), "1,5 KB");
        assert_eq!(human_bytes(3 * 1024 * 1024 * 1024), "3,0 GB");
    }
}
