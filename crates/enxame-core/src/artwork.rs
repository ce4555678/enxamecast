//! Imagens que a pessoa escolhe para um vídeo (pôster e imagem de fundo).
//!
//! Qualquer JPEG, PNG ou WebP é reduzido (nunca ampliado) e gravado em JPEG,
//! direto no SQLite. Nada é buscado na internet.
//!
//! As primeiras versões gravavam AVIF, que o WebKitGTK de várias distribuições (Ubuntu
//! 24.04, por exemplo) não sabe mostrar. As imagens antigas são convertidas pelo FFmpeg.

use std::{path::Path, process::Stdio, time::Duration};

use anyhow::{bail, Context};
use enxame_shared::tr;
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, ImageFormat, ImageReader};
use tokio::io::AsyncWriteExt;

use crate::{db::Db, transcode};

/// Qualidade do JPEG (0 a 100).
pub const JPEG_QUALITY: u8 = 85;
/// Maior arquivo de imagem aceito.
pub const MAX_INPUT_BYTES: usize = 40 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtKind {
    /// Capa: cabe em 400×600 (proporção de pôster, nítido em telas de alta densidade).
    Poster,
    /// Fundo do player: cabe em 1280×720.
    Backdrop,
}

impl ArtKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "poster" => Some(Self::Poster),
            "backdrop" => Some(Self::Backdrop),
            _ => None,
        }
    }

    pub fn max_size(self) -> (u32, u32) {
        match self {
            Self::Poster => (400, 600),
            Self::Backdrop => (1280, 720),
        }
    }
}

/// Converte uma imagem qualquer para JPEG no tamanho do tipo pedido.
pub fn to_jpeg(data: &[u8], kind: ArtKind) -> anyhow::Result<Vec<u8>> {
    if data.len() > MAX_INPUT_BYTES {
        bail!(tr!(
            "Imagem grande demais (máximo 40 MB).",
            "Image too large (40 MB max).",
            "Imagen demasiado grande (máximo 40 MB)."
        ));
    }
    let img = image::load_from_memory(data).context(tr!(
        "Não consegui ler a imagem. Use JPEG, PNG ou WebP.",
        "Could not read the image. Use JPEG, PNG or WebP.",
        "No se pudo leer la imagen. Usa JPEG, PNG o WebP."
    ))?;
    let (max_w, max_h) = kind.max_size();
    let img = if img.width() > max_w || img.height() > max_h {
        img.resize(max_w, max_h, FilterType::Lanczos3)
    } else {
        img
    };
    // JPEG não tem transparência, e capa/fundo não precisam dela.
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(&img.to_rgb8())
        .context("JPEG")?;
    Ok(out)
}

/// Confere a assinatura de um arquivo AVIF.
pub fn is_avif(data: &[u8]) -> bool {
    data.get(4..12) == Some(b"ftypavif".as_slice())
}

/// Converte um AVIF para JPEG com o FFmpeg, tudo pela memória.
async fn avif_to_jpeg(ffmpeg: &Path, avif: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut child = transcode::command(ffmpeg)
        .args(["-hide_banner", "-v", "error", "-protocol_whitelist", "pipe"])
        .args(["-f", "mov", "-i", "pipe:0", "-frames:v", "1"])
        .args(["-c:v", "mjpeg", "-q:v", "3", "-pix_fmt", "yuvj420p"])
        .args(["-f", "image2pipe", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().context("stdin")?;
    let run = async {
        let write = async {
            // O FFmpeg pode fechar a entrada antes do fim: quem decide é o código de saída.
            let _ = stdin.write_all(avif).await;
            drop(stdin);
        };
        tokio::join!(write, child.wait_with_output()).1
    };
    let out = tokio::time::timeout(Duration::from_secs(30), run).await??;
    if !out.status.success() || !out.stdout.starts_with(JPEG_MAGIC) {
        bail!("FFmpeg: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

/// Troca por JPEG as imagens AVIF do banco (versões antigas e bibliotecas importadas).
///
/// O que não der para converter fica como está. Devolve quantas foram convertidas.
pub async fn convert_old_images(db: &Db) -> anyhow::Result<usize> {
    let old = db.avif_images()?;
    if old.is_empty() {
        return Ok(0);
    }
    let ffmpeg = transcode::find_tool("ffmpeg").context("FFmpeg")?;
    let mut converted = 0;
    for (hash, index, kind) in old {
        let Some(avif) = db.media_image(&hash, index, kind)? else { continue };
        match avif_to_jpeg(&ffmpeg, &avif).await {
            Ok(jpeg) => {
                db.set_media_image(&hash, index, kind, Some(&jpeg))?;
                converted += 1;
            }
            Err(e) => tracing::warn!("não converti a imagem de {hash}/{index}: {e:#}"),
        }
    }
    Ok(converted)
}

const JPEG_MAGIC: &[u8] = &[0xff, 0xd8, 0xff];

/// Maior imagem aceita de uma biblioteca importada (as geradas pelo app ficam bem abaixo).
const MAX_IMPORT_BYTES: usize = 4 * 1024 * 1024;

/// Confere se os bytes têm cara de uma imagem gerada pelo app (JPEG, ou AVIF nas versões
/// antigas): assinatura certa, arquivo pequeno e dimensões dentro do limite do tipo.
/// Não decodifica a imagem.
pub fn is_acceptable_image(data: &[u8], kind: ArtKind) -> bool {
    if data.len() > MAX_IMPORT_BYTES {
        return false;
    }
    let (max_w, max_h) = kind.max_size();
    if data.starts_with(JPEG_MAGIC) {
        return ImageReader::with_format(std::io::Cursor::new(data), ImageFormat::Jpeg)
            .into_dimensions()
            .is_ok_and(|(w, h)| (1..=max_w).contains(&w) && (1..=max_h).contains(&h));
    }
    if !is_avif(data) {
        return false;
    }
    let read = |o: usize| {
        data.get(o..o + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    // Caixa `ispe`: nome, versão/flags, largura e altura.
    let mut sizes = data
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == b"ispe")
        .map(|(i, _)| (read(i + 8), read(i + 12)))
        .peekable();
    sizes.peek().is_some()
        && sizes.all(|size| {
            matches!(size, (Some(w), Some(h)) if (1..=max_w).contains(&w) && (1..=max_h).contains(&h))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
        let mut buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    const OLD_AVIF: &[u8] = include_bytes!("../testdata/antiga.avif");

    fn size(data: &[u8]) -> (u32, u32) {
        let img = image::load_from_memory_with_format(data, ImageFormat::Jpeg).unwrap();
        (img.width(), img.height())
    }

    #[test]
    fn shrinks_and_encodes() {
        let poster = to_jpeg(&png(1000, 1500), ArtKind::Poster).unwrap();
        assert_eq!(size(&poster), (400, 600));

        let backdrop = to_jpeg(&png(1920, 1080), ArtKind::Backdrop).unwrap();
        assert_eq!(size(&backdrop), (1280, 720));

        // Imagem pequena não é ampliada.
        let small = to_jpeg(&png(120, 90), ArtKind::Backdrop).unwrap();
        assert_eq!(size(&small), (120, 90));
    }

    #[test]
    fn checks_imported_images() {
        let backdrop = to_jpeg(&png(420, 24), ArtKind::Backdrop).unwrap();
        assert!(is_acceptable_image(&backdrop, ArtKind::Backdrop));
        assert!(!is_acceptable_image(&backdrop, ArtKind::Poster), "grande demais para capa");
        assert!(is_acceptable_image(OLD_AVIF, ArtKind::Poster), "AVIF de versões antigas");
        assert!(!is_acceptable_image(&png(10, 10), ArtKind::Poster));
        assert!(!is_acceptable_image(b"", ArtKind::Poster));
        assert!(!is_acceptable_image(JPEG_MAGIC, ArtKind::Poster));
        assert!(!is_acceptable_image(b"\0\0\0\x20ftypavif....ispe", ArtKind::Poster));
    }

    #[tokio::test]
    async fn converts_old_avif() {
        if transcode::find_tool("ffmpeg").is_none() {
            eprintln!("sem FFmpeg: teste pulado");
            return;
        }
        let db = Db::open_in_memory().unwrap();
        db.set_media_image("bom", 0, ArtKind::Poster, Some(OLD_AVIF)).unwrap();
        db.set_media_image("ruim", 0, ArtKind::Backdrop, Some(b"\0\0\0\x20ftypavif....")).unwrap();
        assert_eq!(convert_old_images(&db).await.unwrap(), 1);
        let jpeg = db.media_image("bom", 0, ArtKind::Poster).unwrap().unwrap();
        assert_eq!(size(&jpeg), (40, 60));
        // A que não abre continua lá, sem impedir as outras.
        assert_eq!(db.avif_images().unwrap().len(), 1);
    }

    #[test]
    fn rejects_garbage() {
        assert!(to_jpeg(b"isto nao e imagem", ArtKind::Poster).is_err());
    }
}
