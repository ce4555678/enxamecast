//! Downloads a video's subtitles and writes them to a temporary folder, for FFmpeg to read.
//!
//! Subtitles are only a few KB: they are read whole by the same reader as the video
//! (only their pieces are downloaded) and deleted once converted.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::Context;
use enxame_shared::{subtitles::MAX_SUBTITLE_SIZE, SubtitleTrack, TorrentFile};
use rand::{distr::Alphanumeric, Rng};

use crate::engine::{ActiveTorrent, Engine};

/// Parent folder of the temporary subtitles.
pub fn temp_root() -> PathBuf {
    std::env::temp_dir().join("enxamecast-subs")
}

/// Deletes subtitles left over from previous runs.
pub fn clean_temp_root() {
    let _ = std::fs::remove_dir_all(temp_root());
}

/// Creates a new folder for a session's subtitles.
pub fn new_session_dir() -> anyhow::Result<PathBuf> {
    let id: String = rand::rng()
        .sample_iter(&Alphanumeric)
        .take(12)
        .map(char::from)
        .collect();
    let dir = temp_root().join(id);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Safe file name: the name comes from the torrent and is not trusted.
pub fn safe_file_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    out = out.trim_matches([' ', '.']).to_string();
    if out.is_empty() {
        out = "legenda".into();
    }
    if out.chars().count() > 120 {
        let (stem, ext) = match out.rsplit_once('.') {
            Some((s, e)) if e.len() <= 8 => (s.to_string(), format!(".{e}")),
            _ => (out.clone(), String::new()),
        };
        out = stem.chars().take(110).collect::<String>() + &ext;
    }
    out
}

async fn read_whole(
    engine: &Arc<Engine>,
    torrent: &Arc<ActiveTorrent>,
    file: &TorrentFile,
) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(file.size <= MAX_SUBTITLE_SIZE, "legenda grande demais");
    let mut reader = engine.reader(torrent.clone(), file.index, 0, file.size);
    let mut data = Vec::with_capacity(file.size as usize);
    while let Some(chunk) = reader.next_chunk().await? {
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

/// Downloads a subtitle (and the `.sub` that goes with an `.idx`) to its own subfolder
/// of `session_dir`. Returns the path of the main file.
///
/// Uses `create_dir` (not `_all`): if the session has ended and the folder was deleted, it
/// fails instead of leaving files behind.
pub async fn stage(
    engine: &Arc<Engine>,
    torrent: &Arc<ActiveTorrent>,
    track: &SubtitleTrack,
    session_dir: &Path,
) -> anyhow::Result<PathBuf> {
    let file = torrent
        .info
        .files
        .get(track.file_index)
        .context("legenda fora do torrent")?;
    let dir = session_dir.join(track.file_index.to_string());
    std::fs::create_dir(&dir).or_else(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => Ok(()),
        _ => Err(e),
    })?;
    let main = dir.join(safe_file_name(&file.name));
    let data = read_whole(engine, torrent, file).await?;
    std::fs::write(&main, data)?;
    if let Some(pair) = torrent.info.vobsub_pair(file) {
        // VobSub readers find the .sub by having the same name as the .idx, in the same folder.
        let stem = main
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "legenda".into());
        let ext = pair.name.rsplit_once('.').map(|(_, e)| e).unwrap_or("sub");
        let data = read_whole(engine, torrent, pair).await?;
        std::fs::write(dir.join(format!("{stem}.{ext}")), data)?;
    }
    Ok(main)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sanitized() {
        assert_eq!(safe_file_name("Ep01.pt-BR.srt"), "Ep01.pt-BR.srt");
        assert_eq!(safe_file_name("..\\..\\evil.srt"), "_.._evil.srt");
        assert_eq!(safe_file_name(".."), "legenda");
        assert_eq!(safe_file_name("a:b?.srt"), "a_b_.srt");
        let long = format!("{}.srt", "x".repeat(300));
        let s = safe_file_name(&long);
        assert!(s.ends_with(".srt") && s.chars().count() <= 120);
    }
}
