//! Controla o vídeo que está tocando no VLC.

use std::{path::PathBuf, time::Duration};

use enxame_core::player::VlcProcess;
use enxame_shared::{PlaybackSession, PlayerStatus};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{oneshot, Mutex};

use crate::AppState;

#[derive(Default)]
pub struct PlaybackManager {
    inner: Mutex<Option<Playing>>,
}

struct Playing {
    session: PlaybackSession,
    stop_tx: oneshot::Sender<()>,
}

impl PlaybackManager {
    pub async fn current(&self) -> Option<PlaybackSession> {
        self.inner.lock().await.as_ref().map(|p| p.session.clone())
    }

    /// Fecha o VLC que estiver aberto.
    pub async fn stop(&self, _state: &AppState) {
        if let Some(p) = self.inner.lock().await.take() {
            let _ = p.stop_tx.send(());
        }
    }

    /// Começa a acompanhar um VLC recém-aberto.
    ///
    /// `sub_dir` é apagada quando o VLC fecha; as legendas de `pending_subs` entram
    /// no menu do VLC assim que o vídeo estiver aberto e elas tiverem baixado.
    pub async fn start(
        &self,
        app: AppHandle,
        session: PlaybackSession,
        mut vlc: VlcProcess,
        sub_dir: Option<PathBuf>,
        mut pending_subs: Option<oneshot::Receiver<Vec<PathBuf>>>,
    ) {
        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
        if let Some(old) = self.inner.lock().await.replace(Playing {
            session: session.clone(),
            stop_tx,
        }) {
            let _ = old.stop_tx.send(());
        }
        tauri::async_runtime::spawn(async move {
            let mut last = PlayerStatus::default();
            loop {
                tokio::select! {
                    _ = &mut stop_rx => {
                        vlc.stop().await;
                        break;
                    }
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
                if !vlc.is_running() {
                    break;
                }
                let state = app.state::<AppState>();
                if let Some(t) = state.engine.get_active(&session.info_hash) {
                    t.keep_alive();
                }
                if let Ok(status) = vlc.status().await {
                    // O VLC só aceita legenda nova com o vídeo já aberto.
                    if status.length_sec > 0.0 {
                        if let Some(rx) = pending_subs.as_mut() {
                            match rx.try_recv() {
                                Ok(paths) => {
                                    for p in paths {
                                        if let Err(e) = vlc.add_subtitle(&p).await {
                                            tracing::warn!("legenda não entrou no VLC: {e:#}");
                                        }
                                    }
                                    pending_subs = None;
                                }
                                Err(oneshot::error::TryRecvError::Empty) => {}
                                Err(oneshot::error::TryRecvError::Closed) => pending_subs = None,
                            }
                        }
                        let _ = state.db.save_playback(
                            &session.info_hash,
                            session.file_index,
                            status.position_sec,
                            status.length_sec,
                        );
                    }
                    let _ = app.emit("player-status", &status);
                    last = status;
                }
            }
            vlc.wait().await;
            tracing::info!(pos = last.position_sec, "VLC fechado");
            drop(pending_subs);
            if let Some(dir) = sub_dir {
                let _ = std::fs::remove_dir_all(dir);
            }
            let state = app.state::<AppState>();
            {
                let mut g = state.playback.inner.lock().await;
                if g.as_ref().is_some_and(|p| p.session == session) {
                    *g = None;
                }
            }
            let _ = app.emit("player-closed", &session);
        });
    }
}
