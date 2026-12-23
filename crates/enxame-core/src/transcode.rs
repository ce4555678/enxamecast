//! FFmpeg for playing in the app's `<video>`, Jellyfin style.
//!
//! `ffprobe` reads the start of the video (through the local server, so only the
//! necessary pieces come from the swarm) and reports the codecs. That leads to one of three modes:
//!
//! - **Direct:** MP4 with H.264 and AAC already plays in the webview, with Range.
//! - **Remux:** the video is H.264 but the container is unsuitable (MKV, AVI...). FFmpeg
//!   only changes the container to fragmented MP4 (and converts the audio if needed).
//! - **Transcode:** the video is HEVC, VP9, MPEG-4... FFmpeg re-encodes it to H.264.
//!
//! The fragmented MP4 goes from FFmpeg's standard output straight into the HTTP response.
//! It cannot be seeked with Range: to go to another point, the interface requests it
//! again with `?start=SECONDS` and FFmpeg restarts from there (`-ss` before `-i`).

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use anyhow::{bail, Context};
use enxame_shared::{tr, WebPlayMode};
use serde::Deserialize;
use tokio::process::{Child, Command};

/// Folder of the FFmpeg that ships with the app, given the executable's folder. Only the
/// Windows installers and the AppImage have it (see `scripts/ffmpeg.py`).
fn bundled_dir(exe_dir: &Path) -> PathBuf {
    if cfg!(windows) {
        exe_dir.join("ffmpeg")
    } else {
        // usr/bin/enxamecast -> usr/share/enxamecast/ffmpeg
        exe_dir.join("../share/enxamecast/ffmpeg")
    }
}

/// Looks for a program (ffmpeg, ffprobe): first the one that ships with the app, then in
/// the PATH and in the usual places.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
        candidates.push(bundled_dir(dir).join(&exe));
    }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|d| d.join(&exe)));
    }
    #[cfg(target_os = "windows")]
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(dir) = std::env::var_os(var) {
            candidates.push(PathBuf::from(dir).join("ffmpeg").join("bin").join(&exe));
        }
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/bin").join(&exe));
        candidates.push(PathBuf::from("/usr/local/bin").join(&exe));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub(crate) fn command(program: &std::path::Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    {
        // No console window flashing on Windows.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Audio track of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioStream {
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub channels: u32,
    pub default: bool,
}

/// What `ffprobe` found out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Probe {
    pub format_name: String,
    pub duration: f64,
    pub video_codec: String,
    pub pix_fmt: String,
    pub width: u32,
    pub height: u32,
    pub audio: Vec<AudioStream>,
    /// Embedded subtitles (all of them, including image-based ones).
    pub subtitles: Vec<SubStream>,
}

/// Subtitle track inside the file.
#[derive(Debug, Clone, PartialEq)]
pub struct SubStream {
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub forced: bool,
    pub default: bool,
}

impl SubStream {
    /// Text subtitle (can be converted to cues); PGS and VobSub are images.
    pub fn is_text(&self) -> bool {
        matches!(
            self.codec.as_str(),
            "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "mov_text" | "text"
        )
    }
}

#[derive(Deserialize)]
struct FfprobeOut {
    #[serde(default)]
    streams: Vec<FfStream>,
    format: Option<FfFormat>,
}

#[derive(Deserialize)]
struct FfStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    pix_fmt: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    channels: Option<u32>,
    #[serde(default)]
    tags: std::collections::HashMap<String, String>,
    #[serde(default)]
    disposition: std::collections::HashMap<String, i64>,
}

#[derive(Deserialize)]
struct FfFormat {
    format_name: Option<String>,
    duration: Option<String>,
}

/// Reads the codecs of the video at `url` (the local server).
pub async fn probe(ffprobe: &std::path::Path, url: &str) -> anyhow::Result<Probe> {
    let out = tokio::time::timeout(
        Duration::from_secs(90),
        command(ffprobe)
            .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
            .arg(url)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output(),
    )
    .await
    .map_err(|_| {
        anyhow::anyhow!(tr!(
            "O vídeo demorou demais para começar a chegar do enxame.",
            "The video took too long to start arriving from the swarm.",
            "El video tardó demasiado en empezar a llegar del enjambre."
        ))
    })?
    .context("ffprobe")?;
    if !out.status.success() {
        bail!(
            "ffprobe: {}",
            String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("?")
        );
    }
    parse_probe(&out.stdout)
}

fn parse_probe(json: &[u8]) -> anyhow::Result<Probe> {
    let raw: FfprobeOut = serde_json::from_slice(json).context("ffprobe json")?;
    let mut p = Probe::default();
    if let Some(f) = raw.format {
        p.format_name = f.format_name.unwrap_or_default();
        p.duration = f
            .duration
            .and_then(|d| d.parse().ok())
            .filter(|d: &f64| d.is_finite())
            .unwrap_or(0.0);
    }
    for s in raw.streams {
        match s.codec_type.as_deref() {
            // The first video track that is not a cover (attached_pic).
            Some("video")
                if p.video_codec.is_empty()
                    && s.disposition.get("attached_pic").copied().unwrap_or(0) == 0 =>
            {
                p.video_codec = s.codec_name.unwrap_or_default();
                p.pix_fmt = s.pix_fmt.unwrap_or_default();
                p.width = s.width.unwrap_or(0);
                p.height = s.height.unwrap_or(0);
            }
            Some("audio") => p.audio.push(AudioStream {
                codec: s.codec_name.unwrap_or_default(),
                language: s.tags.get("language").cloned().filter(|l| l != "und"),
                title: s.tags.get("title").cloned(),
                channels: s.channels.unwrap_or(0),
                default: s.disposition.get("default").copied().unwrap_or(0) == 1,
            }),
            Some("subtitle") => p.subtitles.push(SubStream {
                codec: s.codec_name.unwrap_or_default(),
                language: s.tags.get("language").cloned().filter(|l| l != "und"),
                title: s.tags.get("title").cloned(),
                forced: s.disposition.get("forced").copied().unwrap_or(0) == 1,
                default: s.disposition.get("default").copied().unwrap_or(0) == 1,
            }),
            _ => {}
        }
    }
    Ok(p)
}

/// Audio the webview plays inside MP4.
pub fn audio_ok(codec: &str) -> bool {
    matches!(codec, "aac" | "mp3")
}

/// Video the webview plays inside MP4: 8-bit H.264.
fn video_ok(p: &Probe) -> bool {
    p.video_codec == "h264" && matches!(p.pix_fmt.as_str(), "yuv420p" | "yuvj420p" | "")
}

/// Chooses how to play, taking the `audio` track into account.
pub fn decide(p: &Probe, file_name: &str, audio: usize) -> WebPlayMode {
    let ext = file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let audio_copy = p.audio.get(audio).is_none_or(|a| audio_ok(&a.codec));
    if !video_ok(p) {
        WebPlayMode::Transcode
    } else if matches!(ext.as_str(), "mp4" | "m4v") && p.format_name.contains("mp4") && audio_copy && audio == 0 {
        WebPlayMode::Direct
    } else {
        WebPlayMode::Remux
    }
}

/// Request for a converted range.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamRequest {
    pub input_url: String,
    pub start: f64,
    pub transcode_video: bool,
    pub audio_index: usize,
    pub transcode_audio: bool,
}

pub fn ffmpeg_args(r: &StreamRequest) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostdin"]
        .map(String::from)
        .to_vec();
    if r.start > 0.5 {
        a.extend(["-ss".into(), format!("{:.3}", r.start)]);
    }
    a.extend(["-i".into(), r.input_url.clone()]);
    a.extend([
        "-map".into(),
        "0:v:0".into(),
        "-map".into(),
        format!("0:a:{}?", r.audio_index),
    ]);
    if r.transcode_video {
        a.extend(
            [
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "22", "-pix_fmt", "yuv420p",
                // At most 1080p, keeping the aspect ratio.
                "-vf", "scale=w='min(1920,iw)':h=-2",
                // One keyframe every ~2 s: the fragment reaches the player quickly.
                "-g", "48", "-keyint_min", "48", "-sc_threshold", "0",
            ]
            .map(String::from),
        );
    } else {
        a.extend(["-c:v".into(), "copy".into()]);
    }
    if r.transcode_audio {
        a.extend(["-c:a", "aac", "-b:a", "192k", "-ac", "2"].map(String::from));
    } else {
        a.extend(["-c:a".into(), "copy".into()]);
    }
    a.extend(
        [
            "-sn", "-dn", "-map_metadata", "-1",
            "-avoid_negative_ts", "make_zero",
            "-movflags", "frag_keyframe+empty_moov+default_base_moof",
            "-f", "mp4", "pipe:1",
        ]
        .map(String::from),
    );
    a
}

/// Starts FFmpeg with its output on stdout. The process dies when `Child` is dropped.
pub fn spawn_ffmpeg(ffmpeg: &std::path::Path, r: &StreamRequest) -> anyhow::Result<Child> {
    command(ffmpeg)
        .args(ffmpeg_args(r))
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .context(tr!(
            "Não consegui abrir o FFmpeg",
            "Could not start FFmpeg",
            "No se pudo iniciar FFmpeg"
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MKV_HEVC: &str = r#"{"streams":[
        {"codec_type":"video","codec_name":"hevc","pix_fmt":"yuv420p10le","width":1920,"height":800},
        {"codec_type":"audio","codec_name":"eac3","channels":6,"tags":{"language":"por","title":"Dublado"},"disposition":{"default":1}},
        {"codec_type":"audio","codec_name":"aac","channels":2,"tags":{"language":"eng"}},
        {"codec_type":"subtitle","codec_name":"ass"}],
        "format":{"format_name":"matroska,webm","duration":"5400.5"}}"#;

    #[test]
    fn probe_and_decide() {
        let p = parse_probe(MKV_HEVC.as_bytes()).unwrap();
        assert_eq!(p.video_codec, "hevc");
        assert_eq!(p.duration, 5400.5);
        assert_eq!(p.audio.len(), 2);
        assert_eq!(p.audio[0].language.as_deref(), Some("por"));
        assert!(p.audio[0].default);
        assert_eq!(p.subtitles.len(), 1);
        assert!(p.subtitles[0].is_text());
        assert_eq!(decide(&p, "x.mkv", 0), WebPlayMode::Transcode);

        let mut h264 = p.clone();
        h264.video_codec = "h264".into();
        h264.pix_fmt = "yuv420p".into();
        assert_eq!(decide(&h264, "x.mkv", 1), WebPlayMode::Remux);

        h264.format_name = "mov,mp4,m4a,3gp,3g2,mj2".into();
        h264.audio.swap(0, 1);
        assert_eq!(decide(&h264, "x.mp4", 0), WebPlayMode::Direct);
        assert_eq!(decide(&h264, "x.mp4", 1), WebPlayMode::Remux);
    }

    #[test]
    fn args() {
        let a = ffmpeg_args(&StreamRequest {
            input_url: "http://127.0.0.1:1/v".into(),
            start: 61.0,
            transcode_video: false,
            audio_index: 1,
            transcode_audio: true,
        })
        .join(" ");
        assert!(a.contains("-ss 61.000 -i http://127.0.0.1:1/v"));
        assert!(a.contains("-map 0:a:1?"));
        assert!(a.contains("-c:v copy"));
        assert!(a.contains("-c:a aac"));
        assert!(a.ends_with("-f mp4 pipe:1"));
    }
}
