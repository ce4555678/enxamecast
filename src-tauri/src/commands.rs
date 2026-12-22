//! Comandos chamados pela interface com `invoke`.
//!
//! Todos devolvem `Result<_, String>`: o texto do erro aparece para a pessoa,
//! então as mensagens são em português.

use enxame_shared::{preferred_subtitle, tr};
use std::{path::PathBuf, sync::Arc, time::Duration};

use enxame_core::{
    engine::{info_from_torrent_bytes, ActiveTorrent},
    library_io,
    magnet::{parse_input, ParsedMagnet},
    player::{find_vlc, VlcProcess},
    artwork, subcues, subtitles, transcode,
};
use enxame_shared::{
    ImportReport, Library, LibraryItem, MediaMeta, PlaybackSession, RecentTorrent,
    Settings, StreamStats, SubtitleCues, SubtitleTrack, TorrentInfo, WebAudioTrack, WebPlayback,
    WebSubtitleTrack, APP_NAME, LIBRARY_EXTENSION,
};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::AppState;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn anyerr(e: anyhow::Error) -> String {
    // Só a primeira linha costuma ser a mensagem útil; o resto vai para o log.
    tracing::warn!("{e:#}");
    e.to_string()
}

/// Idioma das mensagens do backend, escolhido na interface ("en", "pt-BR", "es").
#[tauri::command]
pub fn set_language(lang: String) {
    if let Some(l) = enxame_shared::lang::Lang::from_code(&lang) {
        enxame_shared::lang::set_current(l);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    name: &'static str,
    version: &'static str,
    db_path: String,
    vlc_path: Option<String>,
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> CmdResult<AppInfo> {
    let settings = state.db.settings().map_err(anyerr)?;
    Ok(AppInfo {
        name: APP_NAME,
        version: env!("CARGO_PKG_VERSION"),
        db_path: state.db_path.display().to_string(),
        vlc_path: find_vlc(&settings.vlc_path).map(|p| p.display().to_string()),
    })
}

/// Lê um magnet e devolve a lista de arquivos. Usa o cache do banco quando já conhece o torrent.
#[tauri::command]
pub async fn resolve_magnet(state: State<'_, AppState>, input: String) -> CmdResult<TorrentInfo> {
    let magnet = parse_input(&input).map_err(anyerr)?;
    let info = ensure_metadata(&state, &magnet).await?.0;
    state.db.touch_torrent(&info.info_hash).map_err(anyerr)?;
    Ok(info)
}

/// Garante metadados e o .torrent em cache, buscando na rede se preciso.
async fn ensure_metadata(
    state: &AppState,
    magnet: &ParsedMagnet,
) -> CmdResult<(TorrentInfo, Vec<u8>)> {
    if let Some(stored) = state.db.get_torrent(&magnet.info_hash).map_err(anyerr)? {
        if let Some(bytes) = stored.torrent_file {
            if !stored.info.files.is_empty() {
                return Ok((stored.info, bytes));
            }
            if let Ok(mut info) = info_from_torrent_bytes(&bytes, Some(&stored.info.magnet)) {
                info.name = stored.info.name;
                state.db.upsert_torrent(&info, None).map_err(anyerr)?;
                return Ok((info, bytes));
            }
        }
    }
    let resolved = state.engine.resolve(magnet).await.map_err(anyerr)?;
    state
        .db
        .upsert_torrent(&resolved.info, Some(&resolved.torrent_bytes))
        .map_err(anyerr)?;
    Ok((resolved.info, resolved.torrent_bytes))
}

#[tauri::command]
pub fn get_torrent(state: State<'_, AppState>, info_hash: String) -> CmdResult<TorrentInfo> {
    state
        .db
        .get_torrent(&info_hash)
        .map_err(anyerr)?
        .map(|t| t.info)
        .ok_or_else(|| tr!("Torrent não encontrado.", "Torrent not found.", "Torrent no encontrado."))
}

#[tauri::command]
pub fn recent_torrents(state: State<'_, AppState>) -> CmdResult<Vec<RecentTorrent>> {
    state.db.recent_torrents(30).map_err(anyerr)
}

#[tauri::command]
pub fn forget_torrent(state: State<'_, AppState>, info_hash: String) -> CmdResult<()> {
    state.db.forget_torrent(&info_hash).map_err(anyerr)
}

/// Abre o vídeo no VLC.
#[tauri::command]
pub async fn play(
    app: AppHandle,
    state: State<'_, AppState>,
    info_hash: String,
    file_index: usize,
    title: Option<String>,
) -> CmdResult<PlaybackSession> {
    let settings = state.db.settings().map_err(anyerr)?;
    let Some(vlc) = find_vlc(&settings.vlc_path) else {
        return Err(if settings.vlc_path.trim().is_empty() {
            tr!(
                "Não achei o VLC neste computador. Instale pelo site videolan.org ou informe o caminho dele nas Configurações.",
                "VLC was not found on this computer. Install it from videolan.org or enter its path in Settings.",
                "No se encontró VLC en esta computadora. Instálalo desde videolan.org o indica su ruta en Configuración."
            )
        } else {
            tr!(
                "Não achei o VLC em {}. Confira o caminho nas Configurações.",
                "VLC was not found at {}. Check the path in Settings.",
                "No se encontró VLC en {}. Revisa la ruta en Configuración.",
                settings.vlc_path
            )
        });
    };

    let stored = state
        .db
        .get_torrent(&info_hash)
        .map_err(anyerr)?
        .ok_or_else(|| tr!("Torrent não encontrado.", "Torrent not found.", "Torrent no encontrado."))?;
    let magnet = parse_input(&stored.info.magnet)
        .or_else(|_| parse_input(&info_hash))
        .map_err(anyerr)?;
    let (info, bytes) = ensure_metadata(&state, &magnet).await?;
    let file = info
        .files
        .get(file_index)
        .cloned()
        .ok_or_else(|| tr!("Esse arquivo não existe no torrent.", "This file does not exist in the torrent.", "Este archivo no existe en el torrent."))?;

    let torrent = state
        .engine
        .activate(&info, &bytes, magnet.trackers.clone())
        .await
        .map_err(anyerr)?;
    torrent.keep_alive();
    state.db.touch_torrent(&info_hash).map_err(anyerr)?;

    let url = state.server.url(&info_hash, file_index, &file.name);
    let resume_at = state
        .db
        .resume_position(&info_hash, file_index)
        .map_err(anyerr)?;
    let title = title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| file.name.clone());

    let subs = prepare_subtitles(&state, &torrent, &info, file_index).await;

    // Um vídeo por vez: fecha o VLC anterior.
    state.playback.stop(&state).await;
    let process = VlcProcess::launch(&vlc, &url, &title, resume_at, subs.first.as_deref())
        .await
        .map_err(anyerr)?;
    let session = PlaybackSession {
        info_hash,
        file_index,
        title,
        size: file.size,
        url,
        resume_at,
    };
    state
        .playback
        .start(app, session.clone(), process, subs.dir, subs.pending)
        .await;
    Ok(session)
}

/// Quanto esperar pela legenda preferida antes de abrir o VLC.
const PREFERRED_SUBTITLE_WAIT: Duration = Duration::from_secs(8);
/// Limite para cada uma das outras legendas, baixadas com o vídeo já tocando.
const OTHER_SUBTITLE_WAIT: Duration = Duration::from_secs(120);

struct PreparedSubtitles {
    /// Pasta temporária da sessão (apagada quando o VLC fecha).
    dir: Option<PathBuf>,
    /// Legenda que abre já ativa (`--sub-file`).
    first: Option<PathBuf>,
    /// As demais, entregues ao VLC quando terminarem de baixar.
    pending: Option<tokio::sync::oneshot::Receiver<Vec<PathBuf>>>,
}

fn subtitle_lang() -> &'static str {
    match enxame_shared::lang::current() {
        enxame_shared::lang::Lang::Pt => "pt-BR",
        enxame_shared::lang::Lang::Es => "es",
        enxame_shared::lang::Lang::En => "en",
    }
}

/// Baixa a legenda preferida (com tempo curto) e deixa as outras baixando em segundo plano.
async fn prepare_subtitles(
    state: &AppState,
    torrent: &Arc<ActiveTorrent>,
    info: &TorrentInfo,
    file_index: usize,
) -> PreparedSubtitles {
    let mut out = PreparedSubtitles {
        dir: None,
        first: None,
        pending: None,
    };
    let mut rest = info.subtitles_for(file_index);
    if rest.is_empty() {
        return out;
    }
    let dir = match subtitles::new_session_dir() {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!("sem pasta para as legendas: {e:#}");
            return out;
        }
    };
    if let Some(i) = preferred_subtitle(&rest, subtitle_lang()) {
        let track = rest.remove(i);
        match tokio::time::timeout(
            PREFERRED_SUBTITLE_WAIT,
            subtitles::stage(&state.engine, torrent, &track, &dir),
        )
        .await
        {
            Ok(Ok(path)) => out.first = Some(path),
            Ok(Err(e)) => {
                tracing::warn!(file = track.file_index, "legenda falhou: {e:#}");
                rest.insert(0, track);
            }
            Err(_) => {
                tracing::info!(file = track.file_index, "legenda demorou; vai para o menu do VLC");
                rest.insert(0, track);
            }
        }
    }
    if !rest.is_empty() {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let engine = state.engine.clone();
        let torrent = torrent.clone();
        let session_dir = dir.clone();
        tauri::async_runtime::spawn(async move {
            let mut paths = Vec::new();
            for track in rest {
                match tokio::time::timeout(
                    OTHER_SUBTITLE_WAIT,
                    subtitles::stage(&engine, &torrent, &track, &session_dir),
                )
                .await
                {
                    Ok(Ok(p)) => paths.push(p),
                    Ok(Err(e)) => tracing::warn!(file = track.file_index, "legenda falhou: {e:#}"),
                    Err(_) => tracing::warn!(file = track.file_index, "legenda não baixou a tempo"),
                }
                if tx.is_closed() {
                    return; // o VLC já fechou
                }
            }
            let _ = tx.send(paths);
        });
        out.pending = Some(rx);
    }
    out.dir = Some(dir);
    out
}

// ---------- player embutido (FFmpeg + <video>) ----------

/// Abre o torrent e descobre como tocar o vídeo no `<video>` do app.
#[tauri::command]
pub async fn prepare_web_playback(
    state: State<'_, AppState>,
    info_hash: String,
    file_index: usize,
    title: Option<String>,
) -> CmdResult<WebPlayback> {
    let ffprobe = transcode::find_tool("ffprobe").ok_or_else(|| {
        tr!(
            "Não achei o FFmpeg (ffprobe) neste computador. Instale pelo site ffmpeg.org.",
            "FFmpeg (ffprobe) was not found on this computer. Install it from ffmpeg.org.",
            "No se encontró FFmpeg (ffprobe) en esta computadora. Instálalo desde ffmpeg.org."
        )
    })?;
    let stored = state
        .db
        .get_torrent(&info_hash)
        .map_err(anyerr)?
        .ok_or_else(|| tr!("Torrent não encontrado.", "Torrent not found.", "Torrent no encontrado."))?;
    let magnet = parse_input(&stored.info.magnet)
        .or_else(|_| parse_input(&info_hash))
        .map_err(anyerr)?;
    let (info, bytes) = ensure_metadata(&state, &magnet).await?;
    let file = info
        .files
        .get(file_index)
        .cloned()
        .ok_or_else(|| tr!("Esse arquivo não existe no torrent.", "This file does not exist in the torrent.", "Este archivo no existe en el torrent."))?;
    let torrent = state
        .engine
        .activate(&info, &bytes, magnet.trackers.clone())
        .await
        .map_err(anyerr)?;
    torrent.keep_alive();
    state.db.touch_torrent(&info_hash).map_err(anyerr)?;

    let direct_url = state.server.url(&info_hash, file_index, &file.name);
    let probe = transcode::probe(&ffprobe, &direct_url)
        .await
        .map_err(anyerr)?;
    // Faixa padrão: a marcada como "default", senão a primeira.
    let default_audio = probe.audio.iter().position(|a| a.default).unwrap_or(0);
    let mode = transcode::decide(&probe, &file.name, default_audio);
    let audio_tracks = probe
        .audio
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let mut label = a
                .title
                .clone()
                .or_else(|| a.language.clone())
                .unwrap_or_else(|| format!("#{}", i + 1));
            if let Some(lang) = a.language.as_ref().filter(|l| a.title.as_ref() != Some(*l)) {
                if a.title.is_some() {
                    label = format!("{label} ({lang})");
                }
            }
            label = format!("{label} · {} {}ch", a.codec.to_uppercase(), a.channels);
            WebAudioTrack {
                label,
                transcode: !transcode::audio_ok(&a.codec),
                default: i == default_audio,
            }
        })
        .collect();
    let (subtitle_tracks, default_subtitle) = web_subtitles(&info, file_index, &probe, default_audio);
    let title = title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| file.name.clone());
    Ok(WebPlayback {
        info_hash: info_hash.clone(),
        file_index,
        title,
        mode,
        duration: probe.duration,
        video_codec: probe.video_codec.clone(),
        audio_codec: probe
            .audio
            .get(default_audio)
            .map(|a| a.codec.clone())
            .unwrap_or_default(),
        width: probe.width,
        height: probe.height,
        direct_url,
        stream_url: state.server.transcode_url(&info_hash, file_index),
        resume_at: state
            .db
            .resume_position(&info_hash, file_index)
            .map_err(anyerr)?,
        transcode_video: mode == enxame_shared::WebPlayMode::Transcode,
        audio_tracks,
        subtitle_tracks,
        default_subtitle,
    })
}

/// Legendas de texto do vídeo: arquivos do torrent primeiro, depois as embutidas.
/// A legenda já vem ligada só se o áudio padrão não estiver no idioma da pessoa
/// (ou se houver uma legenda forçada no idioma dela).
fn web_subtitles(
    info: &TorrentInfo,
    file_index: usize,
    probe: &transcode::Probe,
    default_audio: usize,
) -> (Vec<WebSubtitleTrack>, Option<usize>) {
    let mut tracks: Vec<WebSubtitleTrack> = info
        .subtitles_for(file_index)
        .into_iter()
        .filter(|t| {
            let name = info.files.get(t.file_index).map(|f| f.name.to_ascii_lowercase());
            // .sub/.idx são imagens (VobSub): ficam só para o VLC.
            !name.is_some_and(|n| n.ends_with(".sub") || n.ends_with(".idx"))
        })
        .map(|t| WebSubtitleTrack {
            id: format!("x:{}", t.file_index),
            label: t.label,
            lang: t.lang,
            forced: t.forced,
        })
        .collect();
    for (i, s) in probe.subtitles.iter().enumerate() {
        if !s.is_text() {
            continue;
        }
        let lang = s
            .language
            .as_deref()
            .and_then(|l| subcues::lang_from_iso639_2(l, s.title.as_deref()));
        let label = match (&s.title, &lang) {
            (Some(t), Some(l)) if !t.to_lowercase().contains(&l.to_lowercase()) => format!("{t} ({l})"),
            (Some(t), _) => t.clone(),
            (None, Some(l)) => l.clone(),
            (None, None) => format!("#{}", i + 1),
        };
        tracks.push(WebSubtitleTrack {
            id: format!("e:{i}"),
            label: if s.forced { format!("{label} · forced") } else { label },
            lang,
            forced: s.forced,
        });
    }
    let want = subtitle_lang();
    let want_prefix = want.split('-').next().unwrap_or(want);
    let audio_is_mine = probe
        .audio
        .get(default_audio)
        .and_then(|a| a.language.as_deref())
        .and_then(|l| subcues::lang_from_iso639_2(l, None))
        .is_some_and(|l| l.split('-').next() == Some(want_prefix));
    let as_tracks: Vec<SubtitleTrack> = tracks
        .iter()
        .enumerate()
        .map(|(i, t)| SubtitleTrack {
            file_index: i,
            label: t.label.clone(),
            lang: t.lang.clone(),
            forced: t.forced,
        })
        .collect();
    let default = if audio_is_mine {
        // Só a forçada no idioma da pessoa (falas em outra língua).
        tracks.iter().position(|t| {
            t.forced && t.lang.as_deref().and_then(|l| l.split('-').next()) == Some(want_prefix)
        })
    } else {
        preferred_subtitle(&as_tracks, want)
    };
    (tracks, default)
}

/// Legenda em andamento no player embutido (só uma por vez).
static SUBTITLE_JOB: std::sync::Mutex<Option<tauri::async_runtime::JoinHandle<()>>> =
    std::sync::Mutex::new(None);

fn stop_subtitle_job() {
    if let Some(job) = SUBTITLE_JOB.lock().unwrap_or_else(|e| e.into_inner()).take() {
        // Solta o processo: o FFmpeg morre junto (kill_on_drop).
        job.abort();
    }
}

/// Começa a mandar as falas da legenda `track_id` pelo evento `subtitle-cues`.
/// Embutidas começam em `start`; arquivos vêm inteiros.
#[tauri::command]
pub fn start_subtitles(
    app: AppHandle,
    state: State<'_, AppState>,
    info_hash: String,
    file_index: usize,
    track_id: String,
    start: f64,
    session: u64,
) -> CmdResult<()> {
    stop_subtitle_job();
    let ffmpeg = transcode::find_tool("ffmpeg").ok_or_else(|| {
        tr!(
            "Não achei o FFmpeg neste computador.",
            "FFmpeg was not found on this computer.",
            "No se encontró FFmpeg en esta computadora."
        )
    })?;
    let torrent = state
        .engine
        .get_active(&info_hash)
        .ok_or_else(|| tr!("O vídeo não está aberto.", "The video is not open.", "El video no está abierto."))?;
    let bad = || tr!("Legenda inválida.", "Invalid subtitle.", "Subtítulo no válido.");
    let (kind, n) = track_id.split_once(':').ok_or_else(bad)?;
    let n: usize = n.parse().map_err(|_| bad())?;
    let engine = state.engine.clone();
    let video_url = {
        let file = torrent.info.files.get(file_index).ok_or_else(bad)?;
        state.server.url(&info_hash, file_index, &file.name)
    };
    let source = match kind {
        "e" => SubSource::Embedded(subcues::embedded_args(&video_url, n, start)),
        "x" => SubSource::File(
            torrent
                .info
                .subtitles_for(file_index)
                .into_iter()
                .find(|t| t.file_index == n)
                .ok_or_else(bad)?,
        ),
        _ => return Err(bad()),
    };
    let job = tauri::async_runtime::spawn(async move {
        use tauri::Emitter;
        let emit = |cues, done, error| {
            let _ = app.emit("subtitle-cues", SubtitleCues { session, cues, done, error });
        };
        let mut tmp_dir = None;
        let args = match source {
            SubSource::Embedded(args) => args,
            SubSource::File(track) => {
                let staged = async {
                    let dir = subtitles::new_session_dir()?;
                    tmp_dir = Some(dir.clone());
                    let path = subtitles::stage(&engine, &torrent, &track, &dir).await?;
                    let data = std::fs::read(&path)?;
                    anyhow::Ok(subcues::file_args(&path, subcues::guess_charenc(&data)))
                };
                match staged.await {
                    Ok(a) => a,
                    Err(e) => {
                        tracing::warn!("legenda não baixou: {e:#}");
                        return emit(Vec::new(), true, Some(e.to_string()));
                    }
                }
            }
        };
        let result = run_subtitle_ffmpeg(&ffmpeg, &args, |cues| emit(cues, false, None)).await;
        if let Some(dir) = tmp_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
        match result {
            Ok(()) => emit(Vec::new(), true, None),
            Err(e) => {
                tracing::warn!("legenda falhou: {e:#}");
                emit(Vec::new(), true, Some(e.to_string()));
            }
        }
    });
    *SUBTITLE_JOB.lock().unwrap_or_else(|e| e.into_inner()) = Some(job);
    Ok(())
}

enum SubSource {
    Embedded(Vec<String>),
    File(SubtitleTrack),
}

/// Roda o FFmpeg e entrega as falas em lotes, conforme saem.
async fn run_subtitle_ffmpeg(
    ffmpeg: &std::path::Path,
    args: &[String],
    mut send: impl FnMut(Vec<enxame_shared::SubtitleCue>),
) -> anyhow::Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt};
    let mut child = subcues::spawn(ffmpeg, args)?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow::anyhow!("sem stdout"))?;
    let mut stderr = child.stderr.take();
    let mut lines = tokio::io::BufReader::new(stdout).lines();
    let mut parser = subcues::SrtParser::default();
    let mut batch = Vec::new();
    let mut last_send = std::time::Instant::now();
    while let Some(line) = lines.next_line().await? {
        if let Some(cue) = parser.push_line(&line) {
            batch.push(cue);
        }
        if !batch.is_empty() && (batch.len() >= 50 || last_send.elapsed() > Duration::from_millis(250)) {
            send(std::mem::take(&mut batch));
            last_send = std::time::Instant::now();
        }
    }
    batch.extend(parser.finish());
    if !batch.is_empty() {
        send(batch);
    }
    let status = child.wait().await?;
    if !status.success() {
        let mut err = String::new();
        if let Some(s) = stderr.as_mut() {
            let _ = s.read_to_string(&mut err).await;
        }
        anyhow::bail!("ffmpeg: {}", err.lines().next().unwrap_or("?"));
    }
    Ok(())
}

#[tauri::command]
pub fn stop_subtitles() {
    stop_subtitle_job();
}

/// Erros da interface (exceções de JavaScript e panics do Rust/WebAssembly) vão para o
/// log do app: o webview do Linux não tem console visível.
#[tauri::command]
pub fn ui_log(message: String) {
    let message: String = message.chars().take(4000).collect();
    tracing::warn!(target: "interface", "{message}");
}

/// Guarda a posição do player embutido e mantém o torrent aberto.
#[tauri::command]
pub fn web_progress(
    state: State<'_, AppState>,
    info_hash: String,
    file_index: usize,
    position: f64,
    duration: f64,
) -> CmdResult<()> {
    if let Some(t) = state.engine.get_active(&info_hash) {
        t.keep_alive();
    }
    if duration > 0.0 {
        state
            .db
            .save_playback(&info_hash, file_index, position, duration)
            .map_err(anyerr)?;
    }
    Ok(())
}

// ---------- informações dos vídeos (preenchidas pela pessoa) ----------

/// Título, descrição e pôster dos vídeos do torrent.
#[tauri::command]
pub fn media_meta(state: State<'_, AppState>, info_hash: String) -> CmdResult<Vec<MediaMeta>> {
    state.db.media_meta_for(&info_hash).map_err(anyerr)
}

fn one_meta(state: &AppState, info_hash: &str, file_index: usize) -> CmdResult<MediaMeta> {
    Ok(state
        .db
        .media_meta_one(info_hash, file_index)
        .map_err(anyerr)?
        .unwrap_or_else(|| MediaMeta {
            info_hash: info_hash.to_string(),
            file_index,
            title: String::new(),
            overview: String::new(),
            poster: None,
            has_backdrop: false,
        }))
}

#[tauri::command]
pub fn save_media_text(
    state: State<'_, AppState>,
    info_hash: String,
    file_index: usize,
    title: String,
    overview: String,
) -> CmdResult<MediaMeta> {
    state
        .db
        .save_media_text(&info_hash, file_index, &title, &overview)
        .map_err(anyerr)?;
    one_meta(&state, &info_hash, file_index)
}

fn art_kind(kind: &str) -> CmdResult<artwork::ArtKind> {
    artwork::ArtKind::parse(kind).ok_or_else(|| "kind".to_string())
}

/// Pede uma imagem ao sistema, converte para AVIF e grava. `None` se a pessoa cancelou.
#[tauri::command]
pub async fn pick_media_image(
    app: AppHandle,
    state: State<'_, AppState>,
    info_hash: String,
    file_index: usize,
    kind: String,
    dialog_title: Option<String>,
    filter_label: Option<String>,
) -> CmdResult<Option<MediaMeta>> {
    let kind = art_kind(&kind)?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title(dialog_title.unwrap_or_else(|| "Image".into()))
        .add_filter(
            filter_label.unwrap_or_else(|| "Images".into()),
            &["jpg", "jpeg", "png", "webp"],
        )
        .pick_file(move |p| {
            let _ = tx.send(p);
        });
    let Some(path) = rx.await.map_err(err)? else {
        return Ok(None);
    };
    let path: PathBuf = path.into_path().map_err(err)?;
    // Converter para AV1 leva alguns segundos: fora da thread do Tauri.
    let avif = tauri::async_runtime::spawn_blocking(move || {
        let data = std::fs::read(&path)?;
        artwork::to_avif(&data, kind)
    })
    .await
    .map_err(err)?
    .map_err(anyerr)?;
    state
        .db
        .set_media_image(&info_hash, file_index, kind, Some(&avif))
        .map_err(anyerr)?;
    one_meta(&state, &info_hash, file_index).map(Some)
}

#[tauri::command]
pub fn remove_media_image(
    state: State<'_, AppState>,
    info_hash: String,
    file_index: usize,
    kind: String,
) -> CmdResult<MediaMeta> {
    let kind = art_kind(&kind)?;
    state
        .db
        .set_media_image(&info_hash, file_index, kind, None)
        .map_err(anyerr)?;
    one_meta(&state, &info_hash, file_index)
}

/// Imagem de fundo como `data:` URL.
#[tauri::command]
pub fn media_backdrop(
    state: State<'_, AppState>,
    info_hash: String,
    file_index: usize,
) -> CmdResult<Option<String>> {
    Ok(state
        .db
        .media_backdrop(&info_hash, file_index)
        .map_err(anyerr)?
        .map(|b| enxame_core::db::avif_data_url(&b)))
}

#[tauri::command]
pub async fn stop_playback(state: State<'_, AppState>) -> CmdResult<()> {
    state.playback.stop(&state).await;
    Ok(())
}

#[tauri::command]
pub async fn current_playback(state: State<'_, AppState>) -> CmdResult<Option<PlaybackSession>> {
    Ok(state.playback.current().await)
}

#[tauri::command]
pub fn stream_stats(
    state: State<'_, AppState>,
    info_hash: String,
    file_index: usize,
) -> CmdResult<StreamStats> {
    Ok(state.engine.stats(&info_hash, file_index))
}

// ---------- bibliotecas ----------

#[tauri::command]
pub fn list_libraries(state: State<'_, AppState>) -> CmdResult<Vec<Library>> {
    state.db.list_libraries().map_err(anyerr)
}

#[tauri::command]
pub fn create_library(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
) -> CmdResult<Library> {
    state
        .db
        .create_library(&name, description.as_deref().unwrap_or(""))
        .map_err(anyerr)
}

#[tauri::command]
pub fn update_library(
    state: State<'_, AppState>,
    id: i64,
    name: String,
    description: String,
) -> CmdResult<Library> {
    state
        .db
        .update_library(id, &name, &description)
        .map_err(anyerr)
}

#[tauri::command]
pub fn delete_library(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    state.db.delete_library(id).map_err(anyerr)
}

#[tauri::command]
pub fn library_items(state: State<'_, AppState>, library_id: i64) -> CmdResult<Vec<LibraryItem>> {
    state.db.library_items(library_id).map_err(anyerr)
}

#[tauri::command]
pub fn add_to_library(
    state: State<'_, AppState>,
    library_id: i64,
    info_hash: String,
    file_index: usize,
    title: String,
) -> CmdResult<bool> {
    state
        .db
        .add_library_item(library_id, &info_hash, file_index, &title)
        .map_err(anyerr)
}

#[tauri::command]
pub fn update_library_item(
    state: State<'_, AppState>,
    item_id: i64,
    title: String,
    notes: String,
) -> CmdResult<()> {
    state
        .db
        .update_library_item(item_id, &title, &notes)
        .map_err(anyerr)
}

#[tauri::command]
pub fn remove_library_item(state: State<'_, AppState>, item_id: i64) -> CmdResult<()> {
    state.db.remove_library_item(item_id).map_err(anyerr)
}

/// Exporta a biblioteca. Devolve o caminho salvo, ou `None` se a pessoa cancelou.
#[tauri::command]
pub async fn export_library(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    dialog_title: Option<String>,
    filter_label: Option<String>,
) -> CmdResult<Option<String>> {
    let lib = state
        .db
        .get_library(id)
        .map_err(anyerr)?
        .ok_or_else(|| tr!("Biblioteca não encontrada.", "Library not found.", "Biblioteca no encontrada."))?;
    let label = filter_label.unwrap_or_else(|| "Enxamecast library".into());
    let safe_name: String = lib
        .name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title(dialog_title.unwrap_or_else(|| "Export library".into()))
        .add_filter(label, &[LIBRARY_EXTENSION])
        .set_file_name(format!("{}.{LIBRARY_EXTENSION}", safe_name.trim()))
        .save_file(move |p| {
            let _ = tx.send(p);
        });
    let Some(path) = rx.await.map_err(err)? else {
        return Ok(None);
    };
    let mut path: PathBuf = path.into_path().map_err(err)?;
    // Nem toda janela de salvar completa a extensão. Sem ela, o arquivo não apareceria ao importar.
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case(LIBRARY_EXTENSION)) {
        let mut name = path.into_os_string();
        name.push(format!(".{LIBRARY_EXTENSION}"));
        path = name.into();
        // A janela só confirmou a troca do nome sem extensão.
        if path.exists() {
            return Err(tr!("Já existe um arquivo {}", "A file already exists at {}", "Ya existe un archivo {}", path.display()));
        }
    }
    library_io::export_file(&state.db, id, &path).map_err(anyerr)?;
    Ok(Some(path.display().to_string()))
}

/// Importa um arquivo .enxamecast. Devolve `None` se a pessoa cancelou.
#[tauri::command]
pub async fn import_library(
    app: AppHandle,
    state: State<'_, AppState>,
    dialog_title: Option<String>,
    filter_label: Option<String>,
) -> CmdResult<Option<ImportReport>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title(dialog_title.unwrap_or_else(|| "Import library".into()))
        .add_filter(
            filter_label.unwrap_or_else(|| "Enxamecast library".into()),
            &[LIBRARY_EXTENSION],
        )
        .pick_file(move |p| {
            let _ = tx.send(p);
        });
    let Some(path) = rx.await.map_err(err)? else {
        return Ok(None);
    };
    let path: PathBuf = path.into_path().map_err(err)?;
    library_io::import_file(&state.db, &path)
        .map(Some)
        .map_err(anyerr)
}

// ---------- termos de uso ----------

#[tauri::command]
pub fn terms_status(state: State<'_, AppState>) -> CmdResult<bool> {
    state.db.terms_accepted().map_err(anyerr)
}

#[tauri::command]
pub fn accept_terms(state: State<'_, AppState>) -> CmdResult<()> {
    state.db.accept_terms().map_err(anyerr)
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

// ---------- configurações ----------

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    state.db.settings().map_err(anyerr)
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<Settings> {
    let saved = state.db.save_settings(&settings).map_err(anyerr)?;
    state.engine.set_buffer_limit(saved.buffer_mb * 1024 * 1024);
    state.engine.set_sharing(crate::sharing_from(&saved));
    Ok(saved)
}

/// Liga ou desliga só o compartilhamento (o botão do player). Vale na hora.
#[tauri::command]
pub fn set_sharing(state: State<'_, AppState>, enabled: bool) -> CmdResult<Settings> {
    let mut settings = state.db.settings().map_err(anyerr)?;
    settings.share_while_watching = enabled;
    save_settings(state, settings)
}
