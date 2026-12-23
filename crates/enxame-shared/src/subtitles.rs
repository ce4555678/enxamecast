//! Subtitles in separate files: which subtitle belongs to which video in the torrent.
//!
//! Rules, from strongest to weakest:
//! 1. Same folder and same base name: `Ep01.mkv` ↔ `Ep01.srt`, `Ep01.pt-BR.srt`.
//! 2. Folder named after the video: `Subs/Ep01/2_English.srt`.
//! 3. Only video in the subtitle's folder (or in the folder above `Subs/`, `Legendas/`…),
//!    or only video in the torrent.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{TorrentFile, TorrentInfo};

/// Extensions treated as subtitles.
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "smi", "sami"];

/// Subtitles larger than this are ignored (no text subtitle comes close).
pub const MAX_SUBTITLE_SIZE: u64 = 16 * 1024 * 1024;

/// Common names of subtitle folders.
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
    /// Displayed name (language or what is left of the file name).
    pub label: String,
    /// Language code, when recognized: "pt-BR", "pt", "en", "es"…
    pub lang: Option<String>,
    /// "Forced" subtitle (only the lines in another language).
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

/// The file's folder, in lowercase ("" at the root).
fn dir_of(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(d, _)| d.to_lowercase())
        .unwrap_or_default()
}

fn is_sep(c: char) -> bool {
    matches!(c, '.' | '_' | '-' | ' ' | '[' | ']' | '(' | ')')
}

/// If `sub_stem` is `video_stem` followed by a separator (or equal), returns the rest.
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

/// Reads the language and the "forced" flag from a piece such as `.pt-BR.forced` or `2_English`.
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
            // "Brazilian Portuguese": the most specific wins.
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
    /// Subtitles of each video (key: the video's index).
    pub fn subtitle_map(&self) -> HashMap<usize, Vec<SubtitleTrack>> {
        let videos: Vec<&TorrentFile> = self.videos().collect();
        let mut map: HashMap<usize, Vec<SubtitleTrack>> = HashMap::new();
        for sub in &self.files {
            if !is_subtitle_name(&sub.name) || sub.size == 0 || sub.size > MAX_SUBTITLE_SIZE {
                continue;
            }
            // A .sub with an .idx alongside is the binary part of VobSub: it goes with the .idx.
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

    /// A video's subtitles, in display order.
    pub fn subtitles_for(&self, video_index: usize) -> Vec<SubtitleTrack> {
        self.subtitle_map().remove(&video_index).unwrap_or_default()
    }

    /// For an `.idx`, the `.sub` with the same name in the same folder (and vice versa).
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

/// Finds the video that owns the subtitle and the part of the name that describes the subtitle.
fn owner_of<'a>(sub: &'a TorrentFile, videos: &[&TorrentFile]) -> Option<(usize, &'a str)> {
    let sub_dir = dir_of(&sub.path);
    let sub_stem = stem_of(&sub.name);

    // 1. Same folder, name starting with the video's name (the longest name wins).
    let best = videos
        .iter()
        .filter(|v| dir_of(&v.path) == sub_dir)
        .filter_map(|v| suffix_after(sub_stem, stem_of(&v.name)).map(|rest| (v, rest)))
        .max_by_key(|(v, _)| stem_of(&v.name).len());
    if let Some((v, rest)) = best {
        return Some((v.index, rest));
    }

    // 2. One of the subtitle's folders has the video's name.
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

    // 3. Only video in the folder (going up from "Subs/" and the like), or in the torrent.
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

/// Chooses the subtitle that should be active: the requested language (not forced),
/// then any non-forced one. `None` if there are no subtitles.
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
