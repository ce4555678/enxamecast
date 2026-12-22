//! Testa o motor sem a interface: abre um magnet, mostra os vídeos e lê o
//! começo do primeiro (ou do escolhido) pelo servidor local, como o VLC faria.
//!
//!   cargo run -p enxame-core --example tocar -- "magnet:?xt=..." [índice] [MB]
//!
//! Com `--vlc` no fim, abre o vídeo no VLC em vez de só ler os bytes.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use enxame_core::{
    engine::{server::StreamServer, Engine, EngineConfig},
    magnet::parse_input,
    player::{find_vlc, VlcProcess},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber_init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let magnet = parse_input(args.first().map(String::as_str).unwrap_or(""))?;
    let use_vlc = args.iter().any(|a| a == "--vlc");
    let nums: Vec<&String> = args
        .iter()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .collect();
    let chosen: Option<usize> = nums.first().and_then(|s| s.parse().ok());
    let mb: u64 = nums.get(1).and_then(|s| s.parse().ok()).unwrap_or(8);

    let work = std::env::temp_dir().join("enxamecast-tocar");
    let mut cfg = EngineConfig::new(work, 256 * 1024 * 1024);
    cfg.initial_peers = extra_peers();
    let engine = Engine::new(cfg).await?;
    let server = StreamServer::start(engine.clone()).await?;

    println!("Buscando metadados de {} …", magnet.info_hash);
    let t0 = Instant::now();
    let resolved = engine.resolve(&magnet).await?;
    println!(
        "Metadados em {:.1}s: \"{}\"",
        t0.elapsed().as_secs_f64(),
        resolved.info.name
    );
    for f in &resolved.info.files {
        println!(
            "  [{}] {} ({}){}",
            f.index,
            f.path,
            enxame_shared::human_bytes(f.size),
            if f.is_video { "  <- vídeo" } else { "" }
        );
    }
    let file = match chosen {
        Some(i) => resolved.info.files.get(i).cloned(),
        None => resolved.info.videos().next().cloned(),
    }
    .ok_or_else(|| anyhow::anyhow!("nenhum vídeo nesse torrent"))?;

    let torrent = engine
        .activate(
            &resolved.info,
            &resolved.torrent_bytes,
            magnet.trackers.clone(),
        )
        .await?;
    let url = server.url(&resolved.info.info_hash, file.index, &file.name);
    println!("Vídeo: {}\nEndereço local: {url}", file.name);

    if use_vlc {
        let vlc = find_vlc("").ok_or_else(|| anyhow::anyhow!("VLC não encontrado"))?;
        let mut p = VlcProcess::launch(&vlc, &url, &file.name, None, None).await?;
        while p.is_running() {
            tokio::time::sleep(Duration::from_secs(2)).await;
            torrent.keep_alive();
            if let Ok(s) = p.status().await {
                let st = engine.stats(&resolved.info.info_hash, file.index);
                println!(
                    "{} {:.0}s/{:.0}s · {} peers · buffer {}",
                    s.state,
                    s.position_sec,
                    s.length_sec,
                    st.peers,
                    enxame_shared::human_bytes(st.buffer_used)
                );
            }
        }
    } else {
        let want = (mb * 1024 * 1024).min(file.size);
        ler_pelo_servidor(&engine, &resolved.info.info_hash, file.index, &url, want).await?;
    }
    engine.shutdown().await;
    Ok(())
}

/// Pede os primeiros `want` bytes ao servidor local, como o VLC faz (HTTP com
/// `Range`), e confere a resposta: status, tamanho, tempo até o primeiro byte
/// e se o começo do arquivo parece um vídeo de verdade.
async fn ler_pelo_servidor(
    engine: &Arc<Engine>,
    info_hash: &str,
    file_index: usize,
    url: &str,
    want: u64,
) -> anyhow::Result<()> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| anyhow::anyhow!("endereço local inesperado: {url}"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let t1 = Instant::now();
    let mut sock = tokio::net::TcpStream::connect(host).await?;
    let req = format!(
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nRange: bytes=0-{}\r\nConnection: close\r\n\r\n",
        want.saturating_sub(1)
    );
    sock.write_all(req.as_bytes()).await?;

    let limite = Duration::from_secs(120);
    let mut buf = vec![0u8; 256 * 1024];
    let mut head = Vec::new();
    let body_start = loop {
        let n = tokio::time::timeout(limite, sock.read(&mut buf))
            .await
            .map_err(|_| anyhow::anyhow!("2 minutos sem resposta do servidor local"))??;
        if n == 0 {
            anyhow::bail!("o servidor local fechou a conexão antes de responder");
        }
        head.extend_from_slice(&buf[..n]);
        if let Some(p) = head.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
    };
    let headers = String::from_utf8_lossy(&head[..body_start]).to_string();
    let status = headers.lines().next().unwrap_or("").to_string();
    let header = |name: &str| {
        headers.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    };
    println!("Servidor local: {status}");
    println!(
        "  Content-Type: {} · Content-Range: {} · Content-Length: {}",
        header("content-type").unwrap_or_default(),
        header("content-range").unwrap_or_default(),
        header("content-length").unwrap_or_default()
    );
    if !status.contains(" 206 ") {
        anyhow::bail!("o servidor local devia responder 206 Partial Content");
    }

    let mut inicio: Vec<u8> = head[body_start..].to_vec();
    let mut got = inicio.len() as u64;
    let mut primeiro_byte = (got > 0).then(|| t1.elapsed());
    let mut last = Instant::now();
    loop {
        let n = tokio::time::timeout(limite, sock.read(&mut buf))
            .await
            .map_err(|_| anyhow::anyhow!("2 minutos sem receber dados"))??;
        if n == 0 {
            break;
        }
        if primeiro_byte.is_none() {
            primeiro_byte = Some(t1.elapsed());
        }
        if inicio.len() < 64 {
            inicio.extend_from_slice(&buf[..n.min(64)]);
        }
        got += n as u64;
        if last.elapsed() > Duration::from_secs(2) {
            let st = engine.stats(info_hash, file_index);
            println!(
                "  {} de {} · {} peers · buffer {}",
                enxame_shared::human_bytes(got),
                enxame_shared::human_bytes(want),
                st.peers,
                enxame_shared::human_bytes(st.buffer_used)
            );
            last = Instant::now();
        }
    }
    let secs = t1.elapsed().as_secs_f64();
    if let Some(t) = primeiro_byte {
        println!("Primeiro byte do vídeo em {:.1}s.", t.as_secs_f64());
    }
    println!(
        "Li {} em {:.1}s ({}/s).",
        enxame_shared::human_bytes(got),
        secs,
        enxame_shared::human_bytes((got as f64 / secs) as u64)
    );
    println!("Começo do arquivo: {}", formato(&inicio));
    if got != want {
        anyhow::bail!("esperava {want} bytes e chegaram {got}");
    }
    Ok(())
}

/// Reconhece o começo dos formatos de vídeo mais comuns.
fn formato(b: &[u8]) -> String {
    let hex: String = b.iter().take(12).map(|x| format!("{x:02x}")).collect();
    let nome = if b.len() >= 8 && &b[4..8] == b"ftyp" {
        "MP4 (caixa ftyp)"
    } else if b.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        "Matroska/WebM"
    } else if b.starts_with(b"RIFF") {
        "AVI"
    } else if b.first() == Some(&0x47) {
        "MPEG-TS"
    } else {
        "formato não reconhecido"
    };
    format!("{nome} ({hex})")
}

/// Peers extras para testes, como em `ENXAMECAST_EXTRA_PEERS=127.0.0.1:4240`.
fn extra_peers() -> Vec<std::net::SocketAddr> {
    std::env::var("ENXAMECAST_EXTRA_PEERS")
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect()
}

fn tracing_subscriber_init() {
    if std::env::var_os("RUST_LOG").is_some() {
        let _ = tracing_subscriber::fmt::try_init();
    }
}
