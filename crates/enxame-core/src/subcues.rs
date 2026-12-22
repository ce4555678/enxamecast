//! Legendas para o player embutido: o FFmpeg converte qualquer legenda de texto
//! (SRT, ASS, WebVTT, mov_text, embutida no MKV ou em arquivo separado) para
//! SRT na saída padrão, e aqui o SRT vira uma lista de falas com tempo.
//!
//! A interface desenha a fala por cima do vídeo, então o mesmo caminho serve
//! para o modo direto e para o FFmpeg.
//!
//! Legenda embutida: o FFmpeg lê o vídeo pelo servidor local a partir do ponto
//! em que o player está (`-ss`), com `-copyts` para os tempos ficarem
//! absolutos, e no máximo 2x mais rápido que o vídeo (`-readrate`), para não
//! puxar o torrent inteiro na frente do player.

use std::path::Path;

use enxame_shared::SubtitleCue;

/// Lê SRT aos poucos (linha por linha, conforme o FFmpeg escreve).
#[derive(Default)]
pub struct SrtParser {
    times: Option<(f64, f64)>,
    text: Vec<String>,
}

impl SrtParser {
    /// Entrega uma linha. Devolve uma fala quando ela termina (linha em branco).
    pub fn push_line(&mut self, line: &str) -> Option<SubtitleCue> {
        let line = line.trim_end_matches(['\r', '\n']).trim_start_matches('\u{feff}');
        if line.trim().is_empty() {
            return self.finish();
        }
        if let Some(t) = parse_timing(line) {
            // Uma linha de tempo nova antes da linha em branco: fecha a anterior.
            let prev = self.finish();
            self.times = Some(t);
            return prev;
        }
        if self.times.is_some() {
            self.text.push(line.to_string());
        }
        // Sem tempo ainda: é o número da fala, ignora.
        None
    }

    /// Fecha a fala em andamento (chamar também no fim do arquivo).
    pub fn finish(&mut self) -> Option<SubtitleCue> {
        let (start, end) = self.times.take()?;
        let text = clean_text(&std::mem::take(&mut self.text).join("\n"));
        (!text.is_empty() && end > start).then_some(SubtitleCue { start, end, text })
    }
}

/// `00:01:02,345 --> 00:01:04,000` (aceita `.` no lugar da vírgula).
fn parse_timing(line: &str) -> Option<(f64, f64)> {
    let (a, b) = line.split_once("-->")?;
    let b = b.split_whitespace().next()?;
    Some((parse_ts(a.trim())?, parse_ts(b)?))
}

fn parse_ts(s: &str) -> Option<f64> {
    let s = s.replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec) = match parts.as_slice() {
        [h, m, s] => (h.parse::<f64>().ok()?, m.parse::<f64>().ok()?, s.parse::<f64>().ok()?),
        [m, s] => (0.0, m.parse::<f64>().ok()?, s.parse::<f64>().ok()?),
        _ => return None,
    };
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Tira marcações (`<i>`, `<font ...>`, `{\an8}`) e espaços sobrando.
pub fn clean_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut skip: Option<char> = None;
    for c in s.replace("\\N", "\n").replace("\\n", "\n").chars() {
        match (skip, c) {
            (None, '<') => skip = Some('>'),
            (None, '{') => skip = Some('}'),
            (Some(end), c) if c == end => skip = None,
            (Some(_), _) => {}
            (None, c) => out.push(c),
        }
    }
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Abre o FFmpeg com o SRT na stdout (e os erros na stderr). Morre quando `Child` é solto.
pub fn spawn(ffmpeg: &Path, args: &[String]) -> anyhow::Result<tokio::process::Child> {
    use anyhow::Context;
    crate::transcode::command(ffmpeg)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("ffmpeg")
}

fn base_args() -> Vec<String> {
    ["-hide_banner", "-loglevel", "error", "-nostdin"]
        .map(String::from)
        .to_vec()
}

/// FFmpeg para uma legenda embutida (faixa `stream` entre as legendas) a partir de `start`.
pub fn embedded_args(input_url: &str, stream: usize, start: f64) -> Vec<String> {
    let mut a = base_args();
    a.extend(["-readrate", "2", "-readrate_initial_burst", "30", "-copyts"].map(String::from));
    if start > 0.5 {
        a.extend(["-ss".into(), format!("{:.3}", start)]);
    }
    a.extend([
        "-i".into(),
        input_url.into(),
        "-map".into(),
        format!("0:s:{stream}"),
    ]);
    a.extend(["-c:s", "srt", "-f", "srt", "pipe:1"].map(String::from));
    a
}

/// FFmpeg para um arquivo de legenda já baixado.
pub fn file_args(path: &Path, charenc: Option<&str>) -> Vec<String> {
    let mut a = base_args();
    if let Some(enc) = charenc {
        a.extend(["-sub_charenc".into(), enc.into()]);
    }
    a.extend(["-i".into(), path.display().to_string()]);
    a.extend(["-map", "0:s:0", "-c:s", "srt", "-f", "srt", "pipe:1"].map(String::from));
    a
}

/// Legendas brasileiras antigas costumam vir em Windows-1252, não em UTF-8.
pub fn guess_charenc(data: &[u8]) -> Option<&'static str> {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    if data.starts_with(b"\xff\xfe") || data.starts_with(b"\xfe\xff") {
        return None; // UTF-16 com BOM: o FFmpeg reconhece sozinho
    }
    std::str::from_utf8(data).is_err().then_some("CP1252")
}

/// Código de idioma do MKV (ISO 639-2, "por") no formato das legendas avulsas ("pt").
pub fn lang_from_iso639_2(code: &str, title: Option<&str>) -> Option<String> {
    let base = match code.to_ascii_lowercase().as_str() {
        "por" | "pt" => "pt",
        "eng" | "en" => "en",
        "spa" | "es" => "es",
        "fre" | "fra" | "fr" => "fr",
        "ger" | "deu" | "de" => "de",
        "ita" | "it" => "it",
        "jpn" | "ja" => "ja",
        other if other.len() == 2 => return Some(other.to_string()),
        _ => return None,
    };
    let t = title.unwrap_or_default().to_ascii_lowercase();
    if base == "pt" && (t.contains("bra") || t.contains("br")) {
        return Some("pt-BR".into());
    }
    if base == "pt" && t.contains("portugal") {
        return Some("pt-PT".into());
    }
    Some(base.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_srt_incrementally() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Olá</i>, {\\an8}mundo\r\n\r\n2\n00:01:02.250 --> 00:01:04,000 X1:0\nlinha 1\nlinha 2\n\n3\n00:01:05,000 --> 00:01:06,000\n<font color=\"red\"></font>\n\n4\n00:01:07,000 --> 00:01:08,000\nsem linha em branco no fim";
        let mut p = SrtParser::default();
        let mut cues: Vec<_> = srt.lines().filter_map(|l| p.push_line(l)).collect();
        cues.extend(p.finish());
        assert_eq!(cues.len(), 3, "{cues:?}");
        assert_eq!(cues[0], SubtitleCue { start: 1.5, end: 3.0, text: "Olá, mundo".into() });
        assert_eq!(cues[1].start, 62.25);
        assert_eq!(cues[1].text, "linha 1\nlinha 2");
        assert_eq!(cues[2].text, "sem linha em branco no fim");
    }

    #[test]
    fn charset_and_langs() {
        assert_eq!(guess_charenc("ação".as_bytes()), None);
        assert_eq!(guess_charenc(b"a\xe7\xe3o"), Some("CP1252"));
        assert_eq!(lang_from_iso639_2("por", Some("Português (Brasil)")).as_deref(), Some("pt-BR"));
        assert_eq!(lang_from_iso639_2("por", None).as_deref(), Some("pt"));
        assert_eq!(lang_from_iso639_2("eng", Some("SDH")).as_deref(), Some("en"));
        assert_eq!(lang_from_iso639_2("zzz", None), None);
    }

    #[test]
    fn args() {
        let a = embedded_args("http://x/v", 2, 90.0).join(" ");
        assert!(a.contains("-copyts -ss 90.000 -i http://x/v -map 0:s:2"));
        assert!(a.ends_with("-f srt pipe:1"));
        let a = file_args(Path::new("/tmp/a.srt"), Some("CP1252")).join(" ");
        assert!(a.contains("-sub_charenc CP1252 -i /tmp/a.srt"));
    }
}
