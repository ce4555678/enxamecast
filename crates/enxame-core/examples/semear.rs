//! Compartilha uma pasta como torrent e mostra o link magnet, para testar o
//! Enxamecast sem depender de outros peers.
//!
//!   cargo run -p enxame-core --example semear -- /caminho/da/pasta
//!
//! Depois abra o Enxamecast com `ENXAMECAST_EXTRA_PEERS=127.0.0.1:<porta>`.

use std::path::PathBuf;

use librqbit::{CreateTorrentOptions, ListenerMode, ListenerOptions, Session, SessionOptions};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or_else(|| anyhow::anyhow!("informe a pasta"))?,
    );
    let port: u16 = std::env::args()
        .nth(2)
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    let session = Session::new_with_opts(
        std::env::temp_dir().join("enxamecast-semear"),
        SessionOptions {
            dht: None,
            disable_local_service_discovery: true,
            ipv4_only: true,
            listen: Some(ListenerOptions {
                mode: ListenerMode::TcpOnly,
                listen_addr: ([127, 0, 0, 1], port).into(),
                ipv4_only: true,
                ..Default::default()
            }),
            ..Default::default()
        },
    )
    .await?;
    let name = dir.file_name().and_then(|n| n.to_str()).map(str::to_string);
    let (created, handle) = session
        .create_and_serve_torrent(
            &dir,
            CreateTorrentOptions {
                name: name.as_deref(),
                trackers: vec![],
                piece_length: None,
            },
        )
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    handle.wait_until_initialized().await?;
    println!(
        "magnet:?xt=urn:btih:{}&dn={}",
        created.info_hash().as_string(),
        name.unwrap_or_default()
    );
    println!(
        "peer: {}",
        session
            .listen_addr()
            .map(|a| a.to_string())
            .unwrap_or_default()
    );
    std::fs::write(
        std::env::temp_dir().join("enxamecast-semear.torrent"),
        created.as_bytes()?,
    )?;
    tokio::signal::ctrl_c().await?;
    Ok(())
}
