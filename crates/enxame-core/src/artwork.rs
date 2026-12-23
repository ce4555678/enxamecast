//! Images the user chooses for a video (poster and background image).
//!
//! Any JPEG, PNG or WebP is scaled down (never up) and stored as JPEG,
//! directly in SQLite. Nothing is fetched from the internet.
//!
//! The first versions stored AVIF, which WebKitGTK on several distributions (Ubuntu
//! 24.04, for example) cannot display. Old images are converted by FFmpeg.

use std::{path::Path, process::Stdio, time::Duration};

use anyhow::{bail, Context};
use enxame_shared::tr;
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, ImageFormat, ImageReader};
use tokio::io::AsyncWriteExt;

use crate::{db::Db, transcode};

/// JPEG quality (0 to 100).
pub const JPEG_QUALITY: u8 = 85;
/// Largest image file accepted.
pub const MAX_INPUT_BYTES: usize = 40 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtKind {
    /// Cover: fits in 400×600 (poster ratio, sharp on high-density screens).
    Poster,
    /// Player background: fits in 1280×720.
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

/// Converts any image to JPEG at the size of the requested kind.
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
    // JPEG has no transparency, and covers/backgrounds do not need it.
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(&img.to_rgb8())
        .context("JPEG")?;
    Ok(out)
}

/// Checks the signature of an AVIF file.
pub fn is_avif(data: &[u8]) -> bool {
    data.get(4..12) == Some(b"ftypavif".as_slice())
}

/// Converts an AVIF to JPEG with FFmpeg, entirely in memory.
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
            // FFmpeg may close its input before the end: the exit code is what decides.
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

/// Replaces the database's AVIF images with JPEG (old versions and imported libraries).
///
/// Whatever cannot be converted stays as it is. Returns how many were converted.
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

/// Largest image accepted from an imported library (those made by the app are well below this).
const MAX_IMPORT_BYTES: usize = 4 * 1024 * 1024;

/// Checks whether the bytes look like an image made by the app (JPEG, or AVIF in old
/// versions): correct signature, small file and dimensions within the kind's limit.
/// Does not decode the image.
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
    // `ispe` box: name, version/flags, width and height.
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

        // A small image is not scaled up.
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
        // The one that does not open stays there, without blocking the others.
        assert_eq!(db.avif_images().unwrap().len(), 1);
    }

    #[test]
    fn rejects_garbage() {
        assert!(to_jpeg(b"isto nao e imagem", ArtKind::Poster).is_err());
    }
}
