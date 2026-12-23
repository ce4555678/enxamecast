//! Enxamecast's Tauri app: connects the interface (Leptos) to the engine (`enxame-core`).

mod commands;

use std::sync::Arc;

use enxame_core::{
    db::Db,
    engine::{server::StreamServer, Engine, EngineConfig},
};
use tauri::{Manager, RunEvent};

pub struct AppState {
    pub db: Arc<Db>,
    pub engine: Arc<Engine>,
    pub server: StreamServer,
    pub db_path: std::path::PathBuf,
}

/// Converts the saved settings into the engine's sharing option.
pub(crate) fn sharing_from(s: &enxame_shared::Settings) -> enxame_core::engine::Sharing {
    enxame_core::engine::Sharing {
        enabled: s.share_while_watching,
        upload_limit_bps: s.upload_limit_bytes_per_sec(),
    }
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                "info,librqbit=warn,librqbit_dht=warn,librqbit_tracker_comms=warn".into()
            }),
        )
        .init();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Temporary subtitles left over from a previous run.
            enxame_core::subtitles::clean_temp_root();
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join("enxamecast.sqlite");
            let db = Arc::new(Db::open(&db_path)?);
            // Before the window opens, so the covers already show up. The limit avoids holding up
            // startup: whatever is left waits for next time.
            tauri::async_runtime::block_on(async {
                let convert = enxame_core::artwork::convert_old_images(&db);
                match tokio::time::timeout(std::time::Duration::from_secs(15), convert).await {
                    Ok(Ok(0)) => {}
                    Ok(Ok(n)) => tracing::info!("{n} imagens convertidas de AVIF para JPEG"),
                    Ok(Err(e)) => tracing::warn!("imagens antigas: {e:#}"),
                    Err(_) => tracing::warn!("imagens antigas: conversão interrompida, continua na próxima vez"),
                }
            });
            let settings = db.settings()?;
            // librqbit asks for a folder, but the video is never written to it (it stays in memory only).
            let work_dir = app.path().app_cache_dir()?.join("torrent");
            let (engine, server) = tauri::async_runtime::block_on(async move {
                let mut config = EngineConfig::new(work_dir, settings.buffer_mb * 1024 * 1024);
                config.sharing = sharing_from(&settings);
                // Only for testing with a local seeder (see the README).
                config.initial_peers = std::env::var("ENXAMECAST_EXTRA_PEERS")
                    .unwrap_or_default()
                    .split(',')
                    .filter_map(|s| s.trim().parse().ok())
                    .collect();
                let engine = Engine::new(config).await?;
                let server = StreamServer::start(engine.clone()).await?;
                anyhow::Ok((engine, server))
            })?;
            tracing::info!("servidor de vídeo em http://{}", server.addr);
            app.manage(AppState {
                db,
                engine,
                server,
                db_path,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::set_language,
            commands::resolve_magnet,
            commands::get_torrent,
            commands::recent_torrents,
            commands::forget_torrent,
            commands::stream_stats,
            commands::prepare_web_playback,
            commands::web_progress,
            commands::start_subtitles,
            commands::stop_subtitles,
            commands::ui_log,
            commands::media_meta,
            commands::save_media_text,
            commands::pick_media_image,
            commands::remove_media_image,
            commands::media_backdrop,
            commands::list_libraries,
            commands::create_library,
            commands::update_library,
            commands::delete_library,
            commands::pick_library_cover,
            commands::remove_library_cover,
            commands::library_cover,
            commands::list_categories,
            commands::create_category,
            commands::update_category,
            commands::delete_category,
            commands::set_media_categories,
            commands::library_items,
            commands::add_to_library,
            commands::update_library_item,
            commands::remove_library_item,
            commands::export_library,
            commands::import_library,
            commands::terms_status,
            commands::accept_terms,
            commands::quit_app,
            commands::get_settings,
            commands::save_settings,
            commands::set_sharing,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Enxamecast");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            // Closes the torrents: the buffer memory is freed here.
            let state = handle.state::<AppState>();
            tauri::async_runtime::block_on(async {
                state.engine.shutdown().await;
            });
        }
    });
}
