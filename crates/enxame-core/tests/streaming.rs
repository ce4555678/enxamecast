//! End-to-end test without internet: a local seeder (another librqbit
//! session) serves a "video", and Enxamecast's engine plays it through the local
//! HTTP server, with a small buffer to force eviction and reopening.

use std::{net::SocketAddr, num::NonZeroU32, path::Path, sync::Arc, time::Duration};

use enxame_core::engine::{
    info_from_torrent_bytes, server::StreamServer, Engine, EngineConfig, Sharing,
};
use enxame_shared::SeedHealth;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, CreateTorrentOptions, ListenerMode,
    ListenerOptions, ManagedTorrent, Session, SessionOptions,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const PIECE: u32 = 256 * 1024;
const VIDEO_LEN: usize = 12 * 1024 * 1024 + 12345;

fn video_bytes() -> Vec<u8> {
    // Deterministic pseudorandom data.
    let mut x: u64 = 0x9E3779B97F4A7C15;
    (0..VIDEO_LEN)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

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
                piece_length: Some(PIECE),
            },
        )
        .await
        .unwrap();
    handle.wait_until_initialized().await.unwrap();
    let addr = session.listen_addr().unwrap();
    (session, created.as_bytes().unwrap(), addr)
}

/// Simple GET (HTTP/1.0) that returns status, headers and body.
async fn http_get(url: &str, range: Option<&str>) -> (u16, String, Vec<u8>) {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut s = tokio::net::TcpStream::connect(host).await.unwrap();
    let mut req = format!("GET /{path} HTTP/1.0\r\nHost: {host}\r\n");
    if let Some(r) = range {
        req.push_str(&format!("Range: {r}\r\n"));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(60), s.read_to_end(&mut raw))
        .await
        .expect("timeout lendo o vídeo")
        .unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let status: u16 = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, head, raw[split + 4..].to_vec())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streams_from_memory_and_refetches_after_eviction() {
    let dir = tempfile::tempdir().unwrap();
    let video = video_bytes();
    std::fs::create_dir_all(dir.path().join("Filme")).unwrap();
    std::fs::write(dir.path().join("Filme/leia.txt"), b"filme de teste").unwrap();
    std::fs::write(dir.path().join("Filme/filme.mp4"), &video).unwrap();

    let (_seeder, torrent_bytes, seeder_addr) = start_seeder(dir.path()).await;

    let work = dir.path().join("engine-work");
    let mut cfg = EngineConfig::new(work.clone(), 3 * 1024 * 1024);
    cfg.enable_dht = false;
    cfg.enable_upnp = false;
    cfg.listen_addr = "127.0.0.1:0".parse().unwrap();
    cfg.initial_peers = vec![seeder_addr];
    cfg.protect_ahead = 1024 * 1024;
    cfg.protect_behind = 256 * 1024;
    let engine = Engine::new(cfg).await.unwrap();
    let server = StreamServer::start(engine.clone()).await.unwrap();

    // Metadata coming from the .torrent (as when it is already cached in the database).
    let info = info_from_torrent_bytes(&torrent_bytes, None).unwrap();
    let file = info
        .files
        .iter()
        .find(|f| f.name == "filme.mp4")
        .unwrap()
        .clone();
    assert!(file.is_video);
    assert!(
        !info
            .files
            .iter()
            .find(|f| f.name == "leia.txt")
            .unwrap()
            .is_video
    );
    assert_eq!(file.size as usize, VIDEO_LEN);

    let t = engine
        .activate(&info, &torrent_bytes, vec![])
        .await
        .unwrap();
    let url = server.url(&info.info_hash, file.index, &file.name);

    // 1) The whole video, from start to finish.
    // While downloading, the local seeder shows up in the seed count.
    let download = http_get(&url, None);
    tokio::pin!(download);
    let mut max_seeds = 0;
    let (status, head, body) = loop {
        tokio::select! {
            r = &mut download => break r,
            _ = tokio::time::sleep(Duration::from_millis(5)) => {
                max_seeds = max_seeds.max(engine.stats(&info.info_hash, file.index).seeds);
            }
        }
    };
    assert_eq!(max_seeds, 1, "o seeder local conta como seed");
    assert_eq!(status, 200, "{head}");
    assert!(head.to_ascii_lowercase().contains("accept-ranges: bytes"));
    assert_eq!(body.len(), video.len());
    assert!(body == video, "o conteúdo bate com o arquivo original");

    let stats = engine.stats(&info.info_hash, file.index);
    // With nothing to download, the seed is dropped, and that must not look like a lack of seeds.
    assert_eq!(stats.seed_health(), SeedHealth::Idle, "{stats:?}");
    assert!(
        stats.buffer_used <= 3 * 1024 * 1024 + 2 * PIECE as u64,
        "o buffer ficou perto do limite: {}",
        stats.buffer_used
    );

    // 2) Going back to the start, which has left memory: the torrent is reopened and downloads again.
    let (status, head, body) = http_get(&url, Some("bytes=1000-299999")).await;
    assert_eq!(status, 206, "{head}");
    assert!(
        head.contains(&format!("bytes 1000-299999/{}", video.len())),
        "{head}"
    );
    assert!(body == video[1000..300000], "trecho do começo correto");
    let stats = engine.stats(&info.info_hash, file.index);
    assert!(stats.refetches >= 1, "houve reabertura: {stats:?}");

    // 3) A jump to near the end (FFmpeg does this to read the MP4/MKV index).
    let (status, _, body) = http_get(&url, Some("bytes=-5000")).await;
    assert_eq!(status, 206);
    assert!(body == video[video.len() - 5000..]);

    // 4) An address with the wrong token delivers nothing.
    let bad = url.replacen("/v/", "/v/x", 1);
    let (status, _, _) = http_get(&bad, None).await;
    assert_eq!(status, 404);

    // Nothing from the video was written to disk by the engine.
    let written: u64 = walk(&work);
    assert_eq!(written, 0, "o motor não grava o vídeo no disco");

    drop(t);
    engine.release(&info.info_hash).await;
    assert_eq!(engine.stats(&info.info_hash, file.index).state, "parado");
}

fn walk(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else {
        return 0;
    };
    rd.flatten()
        .map(|e| {
            let m = e.metadata().unwrap();
            if m.is_dir() {
                walk(&e.path())
            } else {
                m.len()
            }
        })
        .sum()
}

/// Subtitles: matching to the right video, download by the engine and writing to a temporary folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stages_subtitles_for_each_video() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Filme");
    std::fs::create_dir_all(root.join("Subs/Ep02")).unwrap();
    let video = video_bytes();
    let srt = b"1\n00:00:00,000 --> 00:00:02,000\nOla\n".to_vec();
    let idx = b"# VobSub index file, v7\n".to_vec();
    let sub = vec![7u8; 3000];
    std::fs::write(root.join("Ep01.mkv"), &video[..3_000_000]).unwrap();
    std::fs::write(root.join("Ep01.pt-BR.srt"), &srt).unwrap();
    std::fs::write(root.join("Ep02.mkv"), &video[3_000_000..6_000_000]).unwrap();
    std::fs::write(root.join("Subs/Ep02/English.idx"), &idx).unwrap();
    std::fs::write(root.join("Subs/Ep02/English.sub"), &sub).unwrap();

    let (_seeder, torrent_bytes, seeder_addr) = start_seeder(dir.path()).await;
    let mut cfg = EngineConfig::new(dir.path().join("engine-work"), 8 * 1024 * 1024);
    cfg.enable_dht = false;
    cfg.enable_upnp = false;
    cfg.listen_addr = "127.0.0.1:0".parse().unwrap();
    cfg.initial_peers = vec![seeder_addr];
    let engine = Engine::new(cfg).await.unwrap();

    let info = info_from_torrent_bytes(&torrent_bytes, None).unwrap();
    let by_name = |n: &str| info.files.iter().find(|f| f.name == n).unwrap().index;
    let ep1 = info.subtitles_for(by_name("Ep01.mkv"));
    let ep2 = info.subtitles_for(by_name("Ep02.mkv"));
    assert_eq!(ep1.len(), 1);
    assert_eq!(ep1[0].lang.as_deref(), Some("pt-BR"));
    assert_eq!(ep2.len(), 1, "o .sub do VobSub vai junto do .idx: {ep2:?}");
    assert_eq!(ep2[0].file_index, by_name("English.idx"));

    let t = engine
        .activate(&info, &torrent_bytes, vec![])
        .await
        .unwrap();
    let session = dir.path().join("subs-session");
    std::fs::create_dir_all(&session).unwrap();

    let p1 = tokio::time::timeout(
        Duration::from_secs(60),
        enxame_core::subtitles::stage(&engine, &t, &ep1[0], &session),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(p1.file_name().unwrap(), "Ep01.pt-BR.srt");
    assert_eq!(std::fs::read(&p1).unwrap(), srt);

    let p2 = tokio::time::timeout(
        Duration::from_secs(60),
        enxame_core::subtitles::stage(&engine, &t, &ep2[0], &session),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(std::fs::read(&p2).unwrap(), idx);
    assert_eq!(std::fs::read(p2.with_extension("sub")).unwrap(), sub);

    // With the session folder deleted (subtitle changed or player closed), nothing is recreated.
    std::fs::remove_dir_all(&session).unwrap();
    assert!(
        enxame_core::subtitles::stage(&engine, &t, &ep1[0], &session)
            .await
            .is_err()
    );
    assert!(!session.exists());

    drop(t);
    engine.release(&info.info_hash).await;
}

/// Another client that only knows Enxamecast as a peer and tries to download the video from it.
async fn start_leecher(
    dir: &Path,
    name: &str,
    torrent_bytes: &bytes::Bytes,
    peer: SocketAddr,
) -> (Arc<Session>, Arc<ManagedTorrent>) {
    let session = Session::new_with_opts(
        dir.join(format!("{name}-state")),
        SessionOptions {
            dht: None,
            disable_local_service_discovery: true,
            ipv4_only: true,
            listen: None,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let resp = session
        .add_torrent(
            AddTorrent::from_bytes(torrent_bytes.clone()),
            Some(AddTorrentOptions {
                output_folder: Some(dir.join(name).to_string_lossy().into_owned()),
                overwrite: true,
                initial_peers: Some(vec![peer]),
                ..Default::default()
            }),
        )
        .await
        .unwrap();
    let handle = match resp {
        AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
        AddTorrentResponse::ListOnly(_) => unreachable!(),
    };
    handle.wait_until_initialized().await.unwrap();
    (session, handle)
}

/// "Share with the swarm while I watch": off, nobody receives anything from
/// Enxamecast; on, the ranges in memory go to whoever requests them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sharing_switch_controls_upload() {
    let dir = tempfile::tempdir().unwrap();
    let video = video_bytes();
    std::fs::create_dir_all(dir.path().join("Filme")).unwrap();
    std::fs::write(dir.path().join("Filme/filme.mp4"), &video).unwrap();
    let (_seeder, torrent_bytes, seeder_addr) = start_seeder(dir.path()).await;

    // Buffer larger than the video: after watching, all of it is in memory.
    let mut cfg = EngineConfig::new(dir.path().join("engine-work"), 64 * 1024 * 1024);
    cfg.enable_dht = false;
    cfg.enable_upnp = false;
    cfg.listen_addr = "127.0.0.1:0".parse().unwrap();
    cfg.initial_peers = vec![seeder_addr];
    cfg.sharing = Sharing {
        enabled: false,
        upload_limit_bps: None,
    };
    let engine = Engine::new(cfg).await.unwrap();
    assert!(!engine.sharing().enabled);
    let server = StreamServer::start(engine.clone()).await.unwrap();
    let engine_addr = engine.listen_addr().unwrap();

    let info = info_from_torrent_bytes(&torrent_bytes, None).unwrap();
    let file = info.files[0].clone();
    let _t = engine.activate(&info, &torrent_bytes, vec![]).await.unwrap();
    let url = server.url(&info.info_hash, file.index, &file.name);
    let (status, _, body) = http_get(&url, None).await;
    assert_eq!(status, 200);
    assert!(body == video);

    // 1) Off: a client that only knows Enxamecast receives nothing.
    let (_l1, h1) = start_leecher(dir.path(), "leecher-off", &torrent_bytes, engine_addr).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(h1.stats().progress_bytes, 0, "nada enviado com o compartilhamento desligado");
    let st = engine.stats(&info.info_hash, file.index);
    assert!(!st.sharing);
    assert_eq!(st.uploaded_bytes, 0, "{st:?}");

    // 2) On (with the video still open, without reopening anything): a new client downloads it all.
    engine.set_sharing(Sharing {
        enabled: true,
        upload_limit_bps: Some(8 * 1024 * 1024),
    });
    assert_eq!(
        engine.sharing(),
        Sharing {
            enabled: true,
            upload_limit_bps: Some(8 * 1024 * 1024)
        }
    );
    let (_l2, h2) = start_leecher(dir.path(), "leecher-on", &torrent_bytes, engine_addr).await;
    tokio::time::timeout(Duration::from_secs(60), h2.wait_until_completed())
        .await
        .expect("o cliente baixou do Enxamecast a tempo")
        .unwrap();
    let got = std::fs::read(dir.path().join("leecher-on/Filme/filme.mp4"))
        .or_else(|_| std::fs::read(dir.path().join("leecher-on/filme.mp4")))
        .unwrap();
    assert!(got == video, "o que foi enviado bate com o original");
    let st = engine.stats(&info.info_hash, file.index);
    assert!(st.sharing);
    assert!(st.uploaded_bytes >= video.len() as u64, "{st:?}");
}

/// Player with a full buffer (or paused): the seeds have nothing to send for a while.
/// They must still be there when the player needs more, instead of being dropped as
/// unresponsive and left waiting for an ever longer reconnection delay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn download_resumes_after_the_buffer_stays_full() {
    let dir = tempfile::tempdir().unwrap();
    // Larger than what is downloaded ahead (32 MB) plus the socket buffers.
    let video: Vec<u8> = video_bytes().repeat(6);
    std::fs::create_dir_all(dir.path().join("Filme")).unwrap();
    std::fs::write(dir.path().join("Filme/filme.mp4"), &video).unwrap();
    let (_seeder, torrent_bytes, seeder_addr) = start_seeder(dir.path()).await;

    let mut cfg = EngineConfig::new(dir.path().join("engine-work"), 256 * 1024 * 1024);
    cfg.enable_dht = false;
    cfg.enable_upnp = false;
    cfg.listen_addr = "127.0.0.1:0".parse().unwrap();
    cfg.initial_peers = vec![seeder_addr];
    let engine = Engine::new(cfg).await.unwrap();
    let info = info_from_torrent_bytes(&torrent_bytes, None).unwrap();
    let file = info.files[0].clone();
    let t = engine.activate(&info, &torrent_bytes, vec![]).await.unwrap();

    let mut reader = engine.reader(t, file.index, 0, file.size);
    let mut got = reader.next_chunk().await.unwrap().unwrap().to_vec();
    tokio::time::sleep(Duration::from_secs(45)).await;
    let st = engine.stats(&info.info_hash, file.index);
    assert!(st.ready_ahead < file.size - got.len() as u64, "ainda falta baixar: {st:?}");

    let rest = async {
        while let Some(b) = reader.next_chunk().await.unwrap() {
            got.extend_from_slice(&b);
        }
    };
    let finished = tokio::time::timeout(Duration::from_secs(20), rest).await.is_ok();
    let st = engine.stats(&info.info_hash, file.index);
    assert!(finished, "o download não voltou depois da pausa: {st:?}");
    assert!(got == video);
}

/// Two readers of the same video (player and subtitles, for example): when one of them makes
/// the torrent reopen, the other, which was waiting for a piece, must follow to the new one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn waiting_reader_follows_a_reopened_torrent() {
    let dir = tempfile::tempdir().unwrap();
    let video = video_bytes();
    std::fs::create_dir_all(dir.path().join("Filme")).unwrap();
    std::fs::write(dir.path().join("Filme/filme.mp4"), &video).unwrap();
    let (seeder, torrent_bytes, seeder_addr) = start_seeder(dir.path()).await;

    let mut cfg = EngineConfig::new(dir.path().join("engine-work"), 3 * 1024 * 1024);
    cfg.enable_dht = false;
    cfg.enable_upnp = false;
    cfg.listen_addr = "127.0.0.1:0".parse().unwrap();
    cfg.initial_peers = vec![seeder_addr];
    cfg.protect_ahead = 1024 * 1024;
    cfg.protect_behind = 256 * 1024;
    let engine = Engine::new(cfg).await.unwrap();
    let info = info_from_torrent_bytes(&torrent_bytes, None).unwrap();
    let file = info.files[0].clone();
    // Slow enough for the end of the video not to arrive while the start is read.
    seeder.ratelimits.set_upload_bps(NonZeroU32::new(2 * 1024 * 1024));
    let t = engine.activate(&info, &torrent_bytes, vec![]).await.unwrap();

    // With a 3 MB buffer, reading 5 MB pushes the start out of memory.
    let mut first = engine.reader(t.clone(), file.index, 0, 5 * 1024 * 1024);
    while first.next_chunk().await.unwrap().is_some() {}
    drop(first);
    seeder.ratelimits.set_upload_bps(NonZeroU32::new(32 * 1024));

    let start = file.size - 100_000;
    let mut waiting = engine.reader(t.clone(), file.index, start, file.size);
    let waiting = tokio::spawn(async move {
        let mut got = Vec::new();
        while let Some(b) = waiting.next_chunk().await.unwrap() {
            got.extend_from_slice(&b);
        }
        got
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!waiting.is_finished(), "o leitor do fim ainda espera");

    let mut back = engine.reader(t.clone(), file.index, 0, 1000);
    let reopen = tokio::spawn(async move { back.next_chunk().await.unwrap().unwrap() });
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(engine.stats(&info.info_hash, file.index).refetches >= 1, "houve reabertura");
    seeder.ratelimits.set_upload_bps(None);

    let got = tokio::time::timeout(Duration::from_secs(30), waiting)
        .await
        .expect("o leitor que esperava ficou preso no torrent antigo")
        .unwrap();
    assert!(got == video[start as usize..]);
    assert!(reopen.await.unwrap() == video[..1000]);
}
