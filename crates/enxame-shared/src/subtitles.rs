//! Legendas em arquivo separado: qual legenda pertence a qual vídeo do torrent.
//!
//! Regras, da mais forte para a mais fraca:
//! 1. Mesma pasta e mesmo nome base: `Ep01.mkv` ↔ `Ep01.srt`, `Ep01.pt-BR.srt`.
//! 2. Pasta com o nome do vídeo: `Subs/Ep01/2_English.srt`.
//! 3. Único vídeo da pasta da legenda (ou da pasta acima de `Subs/`, `Legendas/`…),
//!    ou único vídeo do torrent.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{TorrentFile, TorrentInfo};

/// Extensões tratadas como legenda.
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "smi", "sami"];

/// Legendas maiores que isso são ignoradas (nenhuma legenda de texto chega perto).
pub const MAX_SUBTITLE_SIZE: u64 = 16 * 1024 * 1024;

/// Nomes comuns de pastas de legendas.
const SUB_FOLDERS: &[&str] = &[
    "sub",
    "subs",
    "subtitle",
    "subtitles",
    "legenda",
    "legendas",
    "subtitulo",
    "subtitulos",
    "subtítulos",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrack {
    pub file_index: usize,
    /// Nome mostrado (idioma ou o que sobrou do nome do arquivo).
    pub label: String,
    /// Código do idioma, quando reconhecido: "pt-BR", "pt", "en", "es"…
    pub lang: Option<String>,
    /// Legenda "forçada" (só as falas em outra língua).
    pub forced: bool,
}

pub fn is_subtitle_name(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((_, ext)) => SUBTITLE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()),
        None => false,
    }
}

fn ext_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn stem_of(name: &str) -> &str {
    name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name)
}

/// Pasta do arquivo, em minúsculas ("" na raiz).
fn dir_of(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(d, _)| d.to_lowercase())
        .unwrap_or_default()
}

fn is_sep(c: char) -> bool {
    matches!(c, '.' | '_' | '-' | ' ' | '[' | ']' | '(' | ')')
}

/// Se `sub_stem` é `video_stem` seguido de separador (ou igual), devolve o resto.
fn suffix_after<'a>(sub_stem: &'a str, video_stem: &str) -> Option<&'a str> {
    let lower = sub_stem.to_lowercase();
    let v = video_stem.to_lowercase();
    if !lower.starts_with(&v) || lower.len() != sub_stem.len() {
        return None;
    }
    let rest = sub_stem.get(v.len()..)?;
    match rest.chars().next() {
        None => Some(""),
        Some(c) if is_sep(c) => Some(rest),
        _ => None,
    }
}

/// Lê o idioma e o "forçada" de um trecho como `.pt-BR.forced` ou `2_English`.
fn parse_tags(text: &str) -> (Option<String>, bool) {
    let tokens: Vec<String> = text
        .split(is_sep)
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect();
    let forced = tokens
        .iter()
        .any(|t| t == "forced" || t == "forcada" || t == "forçada");
    let mut lang = None;
    for (i, t) in tokens.iter().enumerate() {
        let next = tokens.get(i + 1).map(String::as_str);
        let found = match t.as_str() {
            "pt" | "por" if next == Some("br") => Some("pt-BR"),
            "ptbr" | "pob" | "brazilian" | "brazil" | "brasil" | "brasileiro" => Some("pt-BR"),
            "pt" | "por" | "portuguese" | "português" | "portugues" => Some("pt"),
            "en" | "eng" | "english" | "ingles" | "inglês" => Some("en"),
            "es" | "spa" | "esp" | "spanish" | "español" | "espanol" | "espanhol" | "latino" => {
                Some("es")
            }
            "fr" | "fre" | "fra" | "french" => Some("fr"),
            "de" | "ger" | "deu" | "german" => Some("de"),
            "it" | "ita" | "italian" => Some("it"),
            "ja" | "jpn" | "japanese" => Some("ja"),
            _ => None,
        };
        if let Some(code) = found {
            // "Brazilian Portuguese": o mais específico ganha.
            if lang.is_none() || code == "pt-BR" {
                lang = Some(code.to_string());
            }
        }
    }
    (lang, forced)
}

fn make_track(file: &TorrentFile, tag_text: &str) -> SubtitleTrack {
    let (lang, forced) = parse_tags(tag_text);
    let cleaned = tag_text.trim_matches(is_sep).to_string();
    let label = if cleaned.is_empty() {
        file.name.clone()
    } else {
        cleaned
    };
    SubtitleTrack {
        file_index: file.index,
        label,
        lang,
        forced,
    }
}

impl TorrentInfo {
    /// Legendas de cada vídeo (chave: índice do vídeo).
    pub fn subtitle_map(&self) -> HashMap<usize, Vec<SubtitleTrack>> {
        let videos: Vec<&TorrentFile> = self.videos().collect();
        let mut map: HashMap<usize, Vec<SubtitleTrack>> = HashMap::new();
        for sub in &self.files {
            if !is_subtitle_name(&sub.name) || sub.size == 0 || sub.size > MAX_SUBTITLE_SIZE {
                continue;
            }
            // .sub com um .idx ao lado é a parte binária do VobSub: vai junto com o .idx.
            if ext_of(&sub.name) == "sub" && self.vobsub_pair(sub).is_some() {
                continue;
            }
            if let Some((video, tags)) = owner_of(sub, &videos) {
                map.entry(video).or_default().push(make_track(sub, tags));
            }
        }
        for tracks in map.values_mut() {
            tracks.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
        }
        map
    }

    /// Legendas de um vídeo, na ordem de exibição.
    pub fn subtitles_for(&self, video_index: usize) -> Vec<SubtitleTrack> {
        self.subtitle_map().remove(&video_index).unwrap_or_default()
    }

    /// Para um `.idx`, o `.sub` de mesmo nome na mesma pasta (e vice-versa).
    pub fn vobsub_pair(&self, file: &TorrentFile) -> Option<&TorrentFile> {
        let want = match ext_of(&file.name).as_str() {
            "idx" => "sub",
            "sub" => "idx",
            _ => return None,
        };
        let stem = stem_of(&file.path).to_lowercase();
        self.files.iter().find(|f| {
            f.index != file.index
                && ext_of(&f.name) == want
                && stem_of(&f.path).to_lowercase() == stem
        })
    }
}

/// Acha o vídeo dono da legenda e o trecho do nome que descreve a legenda.
fn owner_of<'a>(sub: &'a TorrentFile, videos: &[&TorrentFile]) -> Option<(usize, &'a str)> {
    let sub_dir = dir_of(&sub.path);
    let sub_stem = stem_of(&sub.name);

    // 1. Mesma pasta, nome começando pelo nome do vídeo (o nome mais longo ganha).
    let best = videos
        .iter()
        .filter(|v| dir_of(&v.path) == sub_dir)
        .filter_map(|v| suffix_after(sub_stem, stem_of(&v.name)).map(|rest| (v, rest)))
        .max_by_key(|(v, _)| stem_of(&v.name).len());
    if let Some((v, rest)) = best {
        return Some((v.index, rest));
    }

    // 2. Uma das pastas da legenda tem o nome do vídeo.
    let components: Vec<&str> = sub_dir.split('/').collect();
    let best = videos
        .iter()
        .filter(|v| {
            let s = stem_of(&v.name).to_lowercase();
            components.iter().any(|c| *c == s)
        })
        .max_by_key(|v| stem_of(&v.name).len());
    if let Some(v) = best {
        return Some((v.index, sub_stem));
    }

    // 3. Único vídeo da pasta (subindo de "Subs/" e afins), ou do torrent.
    let mut base = sub_dir.clone();
    while let Some((parent, last)) = base.rsplit_once('/') {
        if SUB_FOLDERS.contains(&last) {
            base = parent.to_string();
        } else {
            break;
        }
    }
    if SUB_FOLDERS.contains(&base.as_str()) {
        base.clear();
    }
    let in_base: Vec<_> = videos.iter().filter(|v| dir_of(&v.path) == base).collect();
    if in_base.len() == 1 {
        return Some((in_base[0].index, sub_stem));
    }
    if videos.len() == 1 {
        return Some((videos[0].index, sub_stem));
    }
    None
}

/// Escolhe a legenda que deve ficar ativa: o idioma pedido (não forçada),
/// depois qualquer não forçada. `None` se não houver legendas.
pub fn preferred_subtitle(tracks: &[SubtitleTrack], lang: &str) -> Option<usize> {
    let lang = lang.to_ascii_lowercase();
    let prefix = lang.split(['-', '_']).next().unwrap_or("").to_string();
    let score = |t: &SubtitleTrack| -> u8 {
        let l = t.lang.as_deref().map(str::to_ascii_lowercase);
        let mut s = match l.as_deref() {
            Some(l) if l == lang => 4,
            Some(l) if l.split('-').next() == Some(prefix.as_str()) => 3,
            None => 1,
            _ => 0,
        };
        if !t.forced {
            s = s * 2 + 1;
        } else {
            s *= 2;
        }
        s
    };
    (0..tracks.len()).max_by_key(|&i| (score(&tracks[i]), std::cmp::Reverse(i)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::is_video_name;

    fn info(paths: &[&str]) -> TorrentInfo {
        let files = paths
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let name = p.rsplit('/').next().unwrap().to_string();
                TorrentFile {
                    index: i,
                    is_video: is_video_name(&name),
                    name,
                    path: p.to_string(),
                    size: 1000,
                }
            })
            .collect();
        TorrentInfo {
            info_hash: "h".into(),
            name: "t".into(),
            magnet: String::new(),
            total_size: 0,
            files,
        }
    }

    #[test]
    fn same_stem_with_language() {
        let i = info(&[
            "Ep01.mkv",
            "Ep01.pt-BR.srt",
            "Ep01.eng.forced.srt",
            "Ep10.mkv",
            "Ep10.srt",
        ]);
        let a = i.subtitles_for(0);
        assert_eq!(a.len(), 2);
        assert_eq!(
            a.iter()
                .find(|t| t.file_index == 1)
                .unwrap()
                .lang
                .as_deref(),
            Some("pt-BR")
        );
        let f = a.iter().find(|t| t.file_index == 2).unwrap();
        assert!(f.forced);
        assert_eq!(f.lang.as_deref(), Some("en"));
        let b = i.subtitles_for(3);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].file_index, 4);
    }

    #[test]
    fn folder_named_after_video() {
        let i = info(&[
            "Show/E01.mkv",
            "Show/E02.mkv",
            "Show/Subs/E01/2_English.srt",
            "Show/Subs/E02/3_Brazilian.srt",
        ]);
        let a = i.subtitles_for(0);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].lang.as_deref(), Some("en"));
        let b = i.subtitles_for(1);
        assert_eq!(b[0].lang.as_deref(), Some("pt-BR"));
    }

    #[test]
    fn single_video_takes_all() {
        let i = info(&[
            "Movie/Movie.2010.1080p.mkv",
            "Movie/Subs/English.srt",
            "Movie/Subs/Spanish.srt",
        ]);
        assert_eq!(i.subtitles_for(0).len(), 2);
    }

    #[test]
    fn ambiguous_left_unmatched() {
        let i = info(&["A.mkv", "B.mkv", "random.srt"]);
        assert!(i.subtitle_map().is_empty());
    }

    #[test]
    fn vobsub_pairs() {
        let i = info(&["M.mkv", "M.idx", "M.sub"]);
        let t = i.subtitles_for(0);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].file_index, 1);
        assert_eq!(i.vobsub_pair(&i.files[1]).unwrap().index, 2);
    }

    #[test]
    fn prefix_must_end_at_separator() {
        assert_eq!(suffix_after("Ep10", "Ep1"), None);
        assert_eq!(suffix_after("Ep1.en", "ep1"), Some(".en"));
        assert_eq!(suffix_after("Ep1", "Ep1"), Some(""));
    }

    #[test]
    fn preference() {
        let t = |lang: Option<&str>, forced| SubtitleTrack {
            file_index: 0,
            label: String::new(),
            lang: lang.map(str::to_string),
            forced,
        };
        let tracks = vec![
            t(Some("en"), false),
            t(Some("pt-BR"), true),
            t(Some("pt-BR"), false),
        ];
        assert_eq!(preferred_subtitle(&tracks, "pt-BR"), Some(2));
        assert_eq!(preferred_subtitle(&tracks, "pt"), Some(2));
        assert_eq!(preferred_subtitle(&tracks, "en"), Some(0));
        assert_eq!(preferred_subtitle(&tracks, "fr"), Some(0));
        assert_eq!(preferred_subtitle(&[], "en"), None);
    }
}
