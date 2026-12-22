//! Imagens que a pessoa escolhe para um vídeo (pôster e imagem de fundo).
//!
//! Qualquer JPEG, PNG ou WebP é reduzido (nunca ampliado) e gravado em AVIF com
//! qualidade 70, direto no SQLite. Nada é buscado na internet.

use anyhow::{bail, Context};
use enxame_shared::tr;
use image::{codecs::avif::AvifEncoder, imageops::FilterType, DynamicImage, ImageEncoder};

/// Qualidade do AVIF (0 a 100).
pub const AVIF_QUALITY: u8 = 70;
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

/// Converte uma imagem qualquer para AVIF no tamanho do tipo pedido.
pub fn to_avif(data: &[u8], kind: ArtKind) -> anyhow::Result<Vec<u8>> {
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
    // Sem transparência: AVIF RGB fica menor, e capa/fundo não precisam de alfa.
    let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut out = Vec::new();
    // Velocidade 6: bom equilíbrio entre tempo e tamanho para imagens pequenas.
    AvifEncoder::new_with_speed_quality(&mut out, 6, AVIF_QUALITY)
        .write_image(
            rgb.as_bytes(),
            rgb.width(),
            rgb.height(),
            image::ExtendedColorType::Rgb8,
        )
        .context("AVIF")?;
    Ok(out)
}

/// Maior AVIF aceito de uma biblioteca importada (os gerados pelo app ficam bem abaixo).
const MAX_AVIF_BYTES: usize = 4 * 1024 * 1024;

/// Confere se os bytes têm cara de um AVIF gerado por [`to_avif`]: assinatura certa,
/// arquivo pequeno e dimensões dentro do limite do tipo. Não decodifica a imagem.
pub fn is_acceptable_avif(data: &[u8], kind: ArtKind) -> bool {
    if data.len() > MAX_AVIF_BYTES || data.get(4..12) != Some(b"ftypavif".as_slice()) {
        return false;
    }
    let (max_w, max_h) = kind.max_size();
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
        DynamicImage::ImageRgb8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    /// Lê largura e altura da caixa `ispe` do AVIF.
    fn avif_size(data: &[u8]) -> (u32, u32) {
        let i = data.windows(4).position(|w| w == b"ispe").expect("ispe");
        let n = |o: usize| u32::from_be_bytes(data[o..o + 4].try_into().unwrap());
        (n(i + 8), n(i + 12))
    }

    #[test]
    fn shrinks_and_encodes() {
        let poster = to_avif(&png(1000, 1500), ArtKind::Poster).unwrap();
        assert_eq!(&poster[4..12], b"ftypavif");
        assert_eq!(avif_size(&poster), (400, 600));

        let backdrop = to_avif(&png(1920, 1080), ArtKind::Backdrop).unwrap();
        assert_eq!(avif_size(&backdrop), (1280, 720));

        // Imagem pequena não é ampliada.
        let small = to_avif(&png(120, 90), ArtKind::Backdrop).unwrap();
        assert_eq!(avif_size(&small), (120, 90));
    }

    #[test]
    fn checks_imported_avif() {
        let backdrop = to_avif(&png(420, 24), ArtKind::Backdrop).unwrap();
        assert!(is_acceptable_avif(&backdrop, ArtKind::Backdrop));
        assert!(!is_acceptable_avif(&backdrop, ArtKind::Poster), "grande demais para capa");
        assert!(!is_acceptable_avif(&png(10, 10), ArtKind::Poster));
        assert!(!is_acceptable_avif(b"", ArtKind::Poster));
        assert!(!is_acceptable_avif(b"\0\0\0\x20ftypavif....ispe", ArtKind::Poster));
    }

    #[test]
    fn rejects_garbage() {
        assert!(to_avif(b"isto nao e imagem", ArtKind::Poster).is_err());
    }
}
