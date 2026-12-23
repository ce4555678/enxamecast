//! End-to-end test of the built-in player: an HEVC + AC3 MKV (which the
//! webview cannot play) leaves the local swarm, goes through FFmpeg and becomes
//! fragmented H.264 + AAC MP4, starting from the middle of the video.
//!
//! Skips itself if FFmpeg is not installed.

use std::{net::SocketAddr, path::Path, process::Command, sync::Arc, time::Duration};

use enxame_core::{
    engine::{info_from_torrent_bytes, server::StreamServer, Engine, EngineConfig},
    subcues,
    transcode::{decide, find_tool, probe},
};
use enxame_shared::WebPlayMode;
use librqbit::{CreateTorrentOptions, ListenerMode, ListenerOptions, Session, SessionOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn start_seeder(dir: &Path) -> (Arc<Session>, bytes::Bytes, SocketAddr) {
    let session = Session::new_with_opts(
        dir.join("seeder-state"),
        SessionOptions {
            dht: None,
            disable_local_service_discovery: true,
            ipv4_only: true,
            listen: Some(ListenerOptions {
                mode: ListenerMode::TcpOnly,
                listen_addr: "127.0.0.1:0".parse().unwrap(),
                ipv4_only: true,
                ..Default::default()
            }),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let (created, handle) = session
        .create_and_serve_torrent(
            &dir.join("Filme"),
            CreateTorrentOptions {
                name: Some("Filme"),
                trackers: vec![],
                piece_length: Some(256 * 1024),
            },
        )
        .await
        .unwrap();
    handle.wait_until_initialized().await.unwrap();
    let addr = session.listen_addr().unwrap();
    (session, created.as_bytes().unwrap(), addr)
}

/// HTTP/1.0 GET that returns status and body.
async fn http_get(url: &str) -> (u16, Vec<u8>) {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut s = tokio::net::TcpStream::connect(host).await.unwrap();
    s.write_all(format!("GET /{path} HTTP/1.0\r\nHost: {host}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(120), s.read_to_end(&mut raw))
        .await
        .expect("timeout")
        .unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, raw[split + 4..].to_vec())
}

fn ffprobe_json(path: &Path) -> serde_json::Value {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hevc_mkv_becomes_h264_mp4_from_the_middle() {
    let (Some(ffmpeg), Some(ffprobe)) = (find_tool("ffmpeg"), find_tool("ffprobe")) else {
        eprintln!("FFmpeg não instalado: teste pulado");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Filme")).unwrap();
    let mkv = dir.path().join("Filme/Filme.Teste.2024.1080p.x265.mkv");
    // 20 s of 10-bit HEVC video + AC3 5.1 audio + stereo AAC track.
    let ok = Command::new(&ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y",
            "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=24:duration=20",
            "-f", "lavfi", "-i", "sine=frequency=440:duration=20",
            "-map", "0:v", "-map", "1:a", "-map", "1:a",
            "-c:v", "libx265", "-preset", "ultrafast", "-pix_fmt", "yuv420p10le", "-x265-params", "log-level=error",
            "-c:a:0", "ac3", "-ac:a:0", "6", "-c:a:1", "aac",
            "-metadata:s:a:0", "language=por", "-metadata:s:a:0", "title=Dublado",
            "-metadata:s:a:1", "language=eng"])
        .arg(&mkv)
        .status()
        .unwrap()
        .success();
    if !ok {
        eprintln!("FFmpeg sem libx265: teste pulado");
        return;
    }

    let (_seeder, torrent_bytes, seeder_addr) = start_seeder(dir.path()).await;
    let mut cfg = EngineConfig::new(dir.path().join("engine-work"), 64 * 1024 * 1024);
    cfg.enable_dht = false;
    cfg.enable_upnp = false;
    cfg.listen_addr = "127.0.0.1:0".parse().unwrap();
    cfg.initial_peers = vec![seeder_addr];
    let engine = Engine::new(cfg).await.unwrap();
    let server = StreamServer::start(engine.clone()).await.unwrap();
    let info = info_from_torrent_bytes(&torrent_bytes, None).unwrap();
    let file = info.files.iter().find(|f| f.is_video).unwrap().clone();
    let _t = engine.activate(&info, &torrent_bytes, vec![]).await.unwrap();

    // 1) ffprobe through the local server.
    let direct = server.url(&info.info_hash, file.index, &file.name);
    let p = probe(&ffprobe, &direct).await.unwrap();
    assert_eq!(p.video_codec, "hevc");
    assert!((p.duration - 20.0).abs() < 0.5, "{}", p.duration);
    assert_eq!(p.audio.len(), 2);
    assert_eq!(p.audio[0].title.as_deref(), Some("Dublado"));
    assert_eq!(decide(&p, &file.name, 0), WebPlayMode::Transcode);

    // 2) From 8 s on, with the dubbed track (AC3 → AAC).
    let url = format!(
        "{}?start=8&a=0&tv=1&ta=1",
        server.transcode_url(&info.info_hash, file.index)
    );
    let (status, body) = http_get(&url).await;
    assert_eq!(status, 200);
    let out = dir.path().join("saida.mp4");
    std::fs::write(&out, &body).unwrap();
    let j = ffprobe_json(&out);
    let streams = j["streams"].as_array().unwrap();
    let codecs: Vec<&str> = streams.iter().map(|s| s["codec_name"].as_str().unwrap()).collect();
    assert_eq!(codecs, ["h264", "aac"], "{j}");
    assert_eq!(streams[1]["channels"], 2);
    let dur: f64 = j["format"]["duration"].as_str().unwrap().parse().unwrap();
    assert!((dur - 12.0).abs() < 1.0, "duração do trecho: {dur}");

    // 3) A wrong token delivers nothing.
    let bad = url.replacen("/t/", "/t/x", 1);
    assert_eq!(http_get(&bad).await.0, 404);
}

/// Runs the subtitle FFmpeg and returns the cues.
async fn cues_from(ffmpeg: &Path, args: &[String]) -> Vec<enxame_shared::SubtitleCue> {
    use tokio::io::AsyncBufReadExt;
    let mut child = subcues::spawn(ffmpeg, args).unwrap();
    let mut lines = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let mut p = subcues::SrtParser::default();
    let mut out = Vec::new();
    while let Some(l) = lines.next_line().await.unwrap() {
        out.extend(p.push_line(&l));
    }
    out.extend(p.finish());
    assert!(child.wait().await.unwrap().success());
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn subtitles_embedded_from_the_middle_and_external_cp1252() {
    let (Some(ffmpeg), Some(ffprobe)) = (find_tool("ffmpeg"), find_tool("ffprobe")) else {
        eprintln!("FFmpeg não instalado: teste pulado");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Filme")).unwrap();
    // One cue every 2 s, for 30 s.
    let mut srt = String::new();
    for i in 0..15 {
        let (a, b) = (i * 2, i * 2 + 1);
        srt.push_str(&format!("{}\n00:00:{a:02},000 --> 00:00:{b:02},500\n<i>Fala {i}</i>\n\n", i + 1));
    }
    let src = dir.path().join("in.srt");
    std::fs::write(&src, &srt).unwrap();
    let mkv = dir.path().join("Filme/Filme.mkv");
    assert!(Command::new(&ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y",
            "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=24:duration=30",
            "-i"]).arg(&src)
        .args(["-map", "0:v", "-map", "1:s", "-c:v", "libx264", "-preset", "ultrafast", "-g", "24",
            "-c:s", "ass", "-metadata:s:s:0", "language=por"])
        .arg(&mkv)
        .status().unwrap().success());
    // Old separate subtitle, in Windows-1252 ("ação" = 61 e7 e3 6f).
    std::fs::write(
        dir.path().join("Filme/Filme.pt-BR.srt"),
        b"1\r\n00:00:03,000 --> 00:00:04,000\r\na\xe7\xe3o\r\n",
    ).unwrap();

    let (_seeder, torrent_bytes, seeder_addr) = start_seeder(dir.path()).await;
    let mut cfg = EngineConfig::new(dir.path().join("engine-work"), 64 * 1024 * 1024);
    cfg.enable_dht = false;
    cfg.enable_upnp = false;
    cfg.listen_addr = "127.0.0.1:0".parse().unwrap();
    cfg.initial_peers = vec![seeder_addr];
    let engine = Engine::new(cfg).await.unwrap();
    let server = StreamServer::start(engine.clone()).await.unwrap();
    let info = info_from_torrent_bytes(&torrent_bytes, None).unwrap();
    let video = info.files.iter().find(|f| f.is_video).unwrap().clone();
    let t = engine.activate(&info, &torrent_bytes, vec![]).await.unwrap();
    let url = server.url(&info.info_hash, video.index, &video.name);

    let p = probe(&ffprobe, &url).await.unwrap();
    assert_eq!(p.subtitles.len(), 1);
    assert!(p.subtitles[0].is_text());
    assert_eq!(p.subtitles[0].language.as_deref(), Some("por"));

    // Embedded, from 20 s on: absolute times, no markup.
    let cues = cues_from(&ffmpeg, &subcues::embedded_args(&url, 0, 20.0)).await;
    assert!(!cues.is_empty());
    assert!(cues.iter().all(|c| c.start >= 18.0), "{cues:?}");
    assert!(cues.iter().any(|c| c.text == "Fala 10" && (c.start - 20.0).abs() < 0.01), "{cues:?}");

    // Separate: the file comes from the torrent and CP1252 is recognized.
    let track = info.subtitles_for(video.index).into_iter().next().expect("legenda avulsa");
    let session = enxame_core::subtitles::new_session_dir().unwrap();
    let path = enxame_core::subtitles::stage(&engine, &t, &track, &session).await.unwrap();
    let data = std::fs::read(&path).unwrap();
    let cues = cues_from(&ffmpeg, &subcues::file_args(&path, subcues::guess_charenc(&data))).await;
    let _ = std::fs::remove_dir_all(session);
    assert_eq!(cues.len(), 1);
    assert_eq!(cues[0].text, "ação");
    assert_eq!(cues[0].start, 3.0);
}
