//! Baixa as legendas de um vídeo e grava numa pasta temporária, para o FFmpeg ler.
//!
//! Legendas têm poucos KB: são lidas inteiras pelo mesmo leitor do vídeo
//! (só os pedaços delas são baixados) e apagadas depois de convertidas.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::Context;
use enxame_shared::{subtitles::MAX_SUBTITLE_SIZE, SubtitleTrack, TorrentFile};
use rand::{distr::Alphanumeric, Rng};

use crate::engine::{ActiveTorrent, Engine};

/// Pasta-mãe das legendas temporárias.
pub fn temp_root() -> PathBuf {
    std::env::temp_dir().join("enxamecast-subs")
}

/// Apaga legendas que sobraram de execuções anteriores.
pub fn clean_temp_root() {
    let _ = std::fs::remove_dir_all(temp_root());
}

/// Cria uma pasta nova para as legendas de uma sessão.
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

/// Nome de arquivo seguro: o nome vem do torrent e não é confiável.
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

/// Baixa uma legenda (e o `.sub` que acompanha um `.idx`) para uma subpasta própria
/// de `session_dir`. Devolve o caminho do arquivo principal.
///
/// Usa `create_dir` (não `_all`): se a sessão já terminou e a pasta foi apagada, falha
/// em vez de deixar arquivos para trás.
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
        // Os leitores de VobSub acham o .sub pelo mesmo nome do .idx, na mesma pasta.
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
