//! Tipos que trafegam entre o backend (Tauri) e a interface (Leptos).
//!
//! Tudo aqui é serializado em JSON pelo `invoke` do Tauri, por isso os
//! campos usam camelCase do lado do JavaScript.

use serde::{Deserialize, Serialize};

pub mod lang;
pub mod subtitles;

pub use subtitles::{is_subtitle_name, preferred_subtitle, SubtitleTrack};

/// Nome do app em um lugar só. Troque aqui para renomear tudo que é visível.
pub const APP_NAME: &str = "Enxamecast";

/// Versão dos termos de uso. Aumente quando o texto mudar, para pedir o aceite de novo.
pub const TERMS_VERSION: i64 = 1;
/// Texto dos termos de uso em português (o mesmo do arquivo TERMOS.md).
pub const TERMS_MD: &str = include_str!("../../../TERMOS.md");
/// Termos de uso em inglês (TERMS.md).
pub const TERMS_EN_MD: &str = include_str!("../../../TERMS.md");
/// Termos de uso em espanhol (TERMINOS.md).
pub const TERMS_ES_MD: &str = include_str!("../../../TERMINOS.md");

/// Versão do formato dos arquivos de biblioteca exportados.
pub const LIBRARY_FORMAT_VERSION: i64 = 1;
/// Extensão dos arquivos de biblioteca (sem o ponto).
pub const LIBRARY_EXTENSION: &str = "enxamecast";

/// Limite padrão do buffer em memória, em MB.
pub const DEFAULT_BUFFER_MB: u64 = 256;
/// Menor e maior limite aceitos para o buffer, em MB.
pub const MIN_BUFFER_MB: u64 = 64;
pub const MAX_BUFFER_MB: u64 = 4096;

/// Limite padrão de upload enquanto o vídeo toca, em kbit/s (5 Mbps).
pub const DEFAULT_UPLOAD_LIMIT_KBPS: u32 = 5_000;
/// Opções de limite de upload oferecidas na interface, em kbit/s (0 = sem limite).
pub const UPLOAD_LIMIT_CHOICES_KBPS: &[u32] = &[1_000, 5_000, 20_000, 0];
/// Menor limite aceito, em kbit/s. Abaixo disso o limitador do librqbit não consegue
/// liberar nem um bloco de 16 KiB por segundo.
pub const MIN_UPLOAD_LIMIT_KBPS: u32 = 256;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFile {
    pub index: usize,
    pub path: String,
    pub name: String,
    pub size: u64,
    pub is_video: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentInfo {
    pub info_hash: String,
    pub name: String,
    pub magnet: String,
    pub total_size: u64,
    pub files: Vec<TorrentFile>,
}

impl TorrentInfo {
    pub fn videos(&self) -> impl Iterator<Item = &TorrentFile> {
        self.files.iter().filter(|f| f.is_video)
    }

    /// Vídeos na ordem em que aparecem na tela e tocam em sequência.
    pub fn ordered_videos(&self) -> Vec<&TorrentFile> {
        let mut videos: Vec<_> = self.videos().collect();
        videos.sort_by(|a, b| natural_cmp(&a.path, &b.path));
        videos
    }

    /// O vídeo que vem depois deste no torrent.
    pub fn next_video(&self, file_index: usize) -> Option<&TorrentFile> {
        let videos = self.ordered_videos();
        let i = videos.iter().position(|f| f.index == file_index)?;
        videos.get(i + 1).copied()
    }
}

/// Compara nomes sem diferenciar maiúsculas e com os números pelo valor
/// ("Episódio 2" vem antes de "Episódio 10").
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    fn split_number(s: &str) -> (&str, &str) {
        let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        (s[..end].trim_start_matches('0'), &s[end..])
    }

    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.as_str(), b.as_str());
    loop {
        let (Some(cx), Some(cy)) = (x.chars().next(), y.chars().next()) else {
            // Um acabou. No empate ("01" e "1") decide o texto, para a ordem ser sempre a mesma.
            return x.len().cmp(&y.len()).then_with(|| a.cmp(&b));
        };
        let order = if cx.is_ascii_digit() && cy.is_ascii_digit() {
            let ((nx, rx), (ny, ry)) = (split_number(x), split_number(y));
            (x, y) = (rx, ry);
            nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny))
        } else {
            (x, y) = (&x[cx.len_utf8()..], &y[cy.len_utf8()..]);
            cx.cmp(&cy)
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// Torrent já aberto alguma vez, para a lista de recentes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecentTorrent {
    pub info_hash: String,
    pub name: String,
    pub total_size: u64,
    pub video_count: usize,
    pub last_opened_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub item_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    pub id: i64,
    pub library_id: i64,
    pub info_hash: String,
    pub file_index: usize,
    pub title: String,
    pub notes: String,
    pub size: u64,
    pub torrent_name: String,
    pub added_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StreamStats {
    pub download_bps: f64,
    pub upload_bps: f64,
    pub peers: usize,
    /// Quantos dos peers conectados têm o torrent completo.
    #[serde(default)]
    pub seeds: usize,
    /// Peers que o motor desconectou porque não falta baixar nada por enquanto.
    #[serde(default)]
    pub idle_peers: usize,
    /// Bytes do vídeo guardados agora na memória.
    pub buffer_used: u64,
    pub buffer_limit: u64,
    /// Quantos bytes contínuos já estão prontos a partir da posição atual.
    pub ready_ahead: u64,
    /// Quantas vezes o torrent foi reaberto para buscar trechos já descartados.
    pub refetches: u32,
    pub state: String,
    /// O app está enviando dados para outros peers (opção "compartilhar enquanto assisto").
    pub sharing: bool,
    /// Bytes já enviados para outros peers neste vídeo.
    pub uploaded_bytes: u64,
}

/// Saúde do torrent, pelos seeds conectados agora (não é o total do enxame).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedHealth {
    /// Ninguém conectado ainda: não dá para avaliar.
    Unknown,
    /// Nada para baixar agora: o motor soltou os seeds e volta a eles quando precisar.
    Idle,
    /// Há peers, mas nenhum tem o torrent completo.
    NoSeeds,
    Weak,
    Fair,
    Good,
}

impl StreamStats {
    pub fn seed_health(&self) -> SeedHealth {
        match (self.seeds, self.peers) {
            (0, _) if self.idle_peers > 0 => SeedHealth::Idle,
            (0, 0) => SeedHealth::Unknown,
            (0, _) => SeedHealth::NoSeeds,
            (1..=2, _) => SeedHealth::Weak,
            (3..=9, _) => SeedHealth::Fair,
            _ => SeedHealth::Good,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub buffer_mb: u64,
    /// Envia para outros peers os trechos que estão na memória enquanto o vídeo toca.
    #[serde(default = "default_true")]
    pub share_while_watching: bool,
    /// Limite de upload em kbit/s; 0 = sem limite.
    #[serde(default = "default_upload_limit")]
    pub upload_limit_kbps: u32,
}

fn default_true() -> bool {
    true
}

fn default_upload_limit() -> u32 {
    DEFAULT_UPLOAD_LIMIT_KBPS
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            buffer_mb: DEFAULT_BUFFER_MB,
            share_while_watching: true,
            upload_limit_kbps: DEFAULT_UPLOAD_LIMIT_KBPS,
        }
    }
}

impl Settings {
    /// Limite de upload em bytes por segundo (`None` = sem limite).
    pub fn upload_limit_bytes_per_sec(&self) -> Option<u32> {
        (self.upload_limit_kbps > 0)
            .then(|| self.upload_limit_kbps.max(MIN_UPLOAD_LIMIT_KBPS).saturating_mul(1000 / 8))
    }
}

/// Filme ou série encontrado para um vídeo do torrent (Wikidata, Wikipédia, TVmaze).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaMeta {
    pub info_hash: String,
    pub file_index: usize,
    /// Título escolhido pela pessoa (vazio: usa o nome do arquivo).
    pub title: String,
    pub overview: String,
    /// Pôster como `data:` URL (pequeno, vem junto na lista).
    pub poster: Option<String>,
    /// Tem imagem de fundo (ela é pedida à parte: é maior).
    pub has_backdrop: bool,
}

/// Como o vídeo chega ao `<video>` do app.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WebPlayMode {
    /// O arquivo já toca no webview: vai direto, com Range.
    Direct,
    /// O FFmpeg só troca o container (e talvez o áudio). Gasta pouco.
    Remux,
    /// O FFmpeg recodifica o vídeo para H.264. Gasta processador.
    Transcode,
}

/// Vídeo pronto para o player embutido.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebPlayback {
    pub info_hash: String,
    pub file_index: usize,
    pub title: String,
    pub mode: WebPlayMode,
    /// Duração em segundos (0 se o FFmpeg não soube dizer).
    pub duration: f64,
    pub video_codec: String,
    pub audio_codec: String,
    pub width: u32,
    pub height: u32,
    /// Endereço do arquivo original (modo direto).
    pub direct_url: String,
    /// Endereço do FFmpeg; a interface acrescenta `start`, `a`, `tv` e `ta` (ver [`WebPlayback::stream_at`]).
    pub stream_url: String,
    pub resume_at: Option<f64>,
    /// O vídeo precisa ser recodificado (não é H.264 de 8 bits).
    pub transcode_video: bool,
    pub audio_tracks: Vec<WebAudioTrack>,
    /// Legendas de texto: embutidas no arquivo e arquivos do torrent.
    pub subtitle_tracks: Vec<WebSubtitleTrack>,
    /// Legenda que já abre ligada (índice em `subtitle_tracks`).
    pub default_subtitle: Option<usize>,
}

/// Legenda que a pessoa pode escolher no player embutido.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebSubtitleTrack {
    /// "e:N" (N-ésima legenda embutida) ou "x:N" (arquivo N do torrent).
    pub id: String,
    pub label: String,
    pub lang: Option<String>,
    pub forced: bool,
}

impl WebSubtitleTrack {
    /// Embutida: precisa ser lida junto com o vídeo, a partir da posição atual.
    pub fn is_embedded(&self) -> bool {
        self.id.starts_with("e:")
    }
}

/// Uma fala da legenda, em segundos desde o começo do vídeo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Evento `subtitle-cues`: falas que acabaram de sair do FFmpeg.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCues {
    /// Número escolhido pela interface ao pedir a legenda (descarta respostas antigas).
    pub session: u64,
    pub cues: Vec<SubtitleCue>,
    /// A legenda terminou (ou falhou).
    pub done: bool,
    pub error: Option<String>,
}

/// Faixa de áudio que a pessoa pode escolher no player embutido.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebAudioTrack {
    pub label: String,
    /// O áudio precisa virar AAC (AC3, DTS, Opus...).
    pub transcode: bool,
    pub default: bool,
}

impl WebPlayback {
    /// Endereço do FFmpeg começando em `start` segundos, com a faixa de áudio `audio`.
    pub fn stream_at(&self, start: f64, audio: usize) -> String {
        let ta = self.audio_tracks.get(audio).is_some_and(|t| t.transcode);
        format!(
            "{}?start={:.3}&a={audio}&tv={}&ta={}",
            self.stream_url,
            start.max(0.0),
            u8::from(self.transcode_video),
            u8::from(ta)
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub library_id: i64,
    pub library_name: String,
    pub items_added: usize,
    pub items_skipped: usize,
    pub torrents_added: usize,
}

/// Extensões tratadas como vídeo.
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "mpg", "mpeg", "ts", "m2ts", "ogv",
    "3gp",
];

pub fn is_video_name(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((_, ext)) => VIDEO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()),
        None => false,
    }
}

/// Tipo MIME usado para servir o arquivo ao player.
pub fn mime_for(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        // Muitos webviews só tentam tocar MKV quando ele chega como WebM.
        "mkv" => "video/webm",
        "mov" => "video/quicktime",
        "ogv" => "video/ogg",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "flv" => "video/x-flv",
        "mpg" | "mpeg" => "video/mpeg",
        "ts" | "m2ts" => "video/mp2t",
        "3gp" => "video/3gpp",
        "srt" => "application/x-subrip",
        "vtt" => "text/vtt",
        _ => "application/octet-stream",
    }
}

/// Formata bytes em texto legível (pt-BR).
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_detection() {
        assert!(is_video_name("Filme.MKV"));
        assert!(is_video_name("a/b/c.mp4"));
        assert!(!is_video_name("legenda.srt"));
        assert!(!is_video_name("sem_extensao"));
    }

    #[test]
    fn videos_play_in_order() {
        let paths = ["s/E10.mkv", "s/e2.mkv", "s/E01.mkv", "s/leia.txt", "s/Extra.mkv", "S/e1.mkv"];
        let info = TorrentInfo {
            info_hash: "h".into(),
            name: "s".into(),
            magnet: String::new(),
            total_size: 0,
            files: paths
                .iter()
                .enumerate()
                .map(|(index, p)| TorrentFile {
                    index,
                    path: p.to_string(),
                    name: p.to_string(),
                    size: 1,
                    is_video: is_video_name(p),
                })
                .collect(),
        };
        let order: Vec<_> = info.ordered_videos().iter().map(|f| f.index).collect();
        assert_eq!(order, [2, 5, 1, 0, 4]);
        assert_eq!(info.next_video(1).map(|f| f.index), Some(0));
        assert_eq!(info.next_video(4), None, "último");
        assert_eq!(info.next_video(3), None, "não é vídeo");
    }

    #[test]
    fn seed_health_levels() {
        let health = |seeds, peers| {
            StreamStats {
                seeds,
                peers,
                ..Default::default()
            }
            .seed_health()
        };
        assert_eq!(health(0, 0), SeedHealth::Unknown);
        assert_eq!(health(0, 5), SeedHealth::NoSeeds);
        assert_eq!(health(1, 1), SeedHealth::Weak);
        assert_eq!(health(2, 9), SeedHealth::Weak);
        assert_eq!(health(3, 9), SeedHealth::Fair);
        assert_eq!(health(9, 9), SeedHealth::Fair);
        assert_eq!(health(10, 40), SeedHealth::Good);
        let idle = StreamStats {
            peers: 2,
            idle_peers: 3,
            ..Default::default()
        };
        assert_eq!(idle.seed_health(), SeedHealth::Idle);
    }

    #[test]
    fn bytes() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1536), "1,5 KB");
        assert_eq!(human_bytes(3 * 1024 * 1024 * 1024), "3,0 GB");
    }
}
