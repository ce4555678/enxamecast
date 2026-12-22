//! Leitura e validação de links magnet.

use enxame_shared::tr;
use anyhow::{bail, Context};
use url::Url;

/// Um link magnet já validado.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedMagnet {
    /// Info hash v1 em hexadecimal minúsculo (40 caracteres).
    pub info_hash: String,
    /// Nome sugerido no próprio link (`dn=`), se houver.
    pub name: Option<String>,
    pub trackers: Vec<String>,
    /// Link magnet normalizado (sempre com o hash em hex).
    pub magnet: String,
}

/// Aceita um link `magnet:?xt=urn:btih:...` ou só o info hash (40 hex ou 32 base32).
pub fn parse_input(input: &str) -> anyhow::Result<ParsedMagnet> {
    let input = input.trim();
    if input.is_empty() {
        bail!(tr!("Cole um link magnet.", "Paste a magnet link.", "Pega un enlace magnet."));
    }
    if !input.to_ascii_lowercase().starts_with("magnet:") {
        let hash =
            normalize_btih(input).with_context(|| tr!("Isso não parece um link magnet nem um info hash.", "This doesn't look like a magnet link or an info hash.", "Esto no parece un enlace magnet ni un info hash."))?;
        return Ok(build(hash, None, Vec::new()));
    }

    let url = Url::parse(input).with_context(|| tr!("O link magnet está mal formado.", "The magnet link is malformed.", "El enlace magnet está mal formado."))?;
    let mut hash = None;
    let mut name = None;
    let mut trackers = Vec::new();
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "xt" => {
                let lower = value.to_ascii_lowercase();
                if let Some(rest) = lower.strip_prefix("urn:btih:") {
                    // Mantém o valor original para o base32, que diferencia maiúsculas só por convenção.
                    let original = &value[value.len() - rest.len()..];
                    hash = Some(normalize_btih(original)?);
                }
            }
            "dn" if name.is_none() => {
                let v = value.trim();
                if !v.is_empty() {
                    name = Some(v.chars().take(300).collect());
                }
            }
            "tr" => {
                let v = value.trim();
                let ok = ["udp://", "http://", "https://", "ws://", "wss://"]
                    .iter()
                    .any(|p| v.to_ascii_lowercase().starts_with(p));
                if ok && !trackers.iter().any(|t| t == v) && trackers.len() < 50 {
                    trackers.push(v.to_string());
                }
            }
            _ => {}
        }
    }
    let Some(hash) = hash else {
        bail!(tr!("O link magnet não tem um info hash BitTorrent (xt=urn:btih:...).", "The magnet link has no BitTorrent info hash (xt=urn:btih:...).", "El enlace magnet no tiene un info hash de BitTorrent (xt=urn:btih:...)."));
    };
    Ok(build(hash, name, trackers))
}

fn build(info_hash: String, name: Option<String>, trackers: Vec<String>) -> ParsedMagnet {
    let mut magnet = format!("magnet:?xt=urn:btih:{info_hash}");
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    if let Some(n) = &name {
        ser.append_pair("dn", n);
    }
    for t in &trackers {
        ser.append_pair("tr", t);
    }
    let rest = ser.finish();
    if !rest.is_empty() {
        magnet.push('&');
        magnet.push_str(&rest);
    }
    ParsedMagnet {
        info_hash,
        name,
        trackers,
        magnet,
    }
}

/// Converte um btih (hex de 40 ou base32 de 32) para hex minúsculo.
pub fn normalize_btih(value: &str) -> anyhow::Result<String> {
    let v = value.trim();
    if v.len() == 40 && v.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(v.to_ascii_lowercase());
    }
    if v.len() == 32 {
        if let Some(bytes) = base32_decode(v) {
            if bytes.len() == 20 {
                return Ok(hex::encode(bytes));
            }
        }
    }
    bail!(tr!("O info hash do link é inválido.", "The link's info hash is invalid.", "El info hash del enlace no es válido."))
}

pub fn is_valid_info_hash(value: &str) -> bool {
    value.len() == 40
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

fn base32_decode(input: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut bits: u64 = 0;
    let mut nbits = 0;
    let mut out = Vec::with_capacity(input.len() * 5 / 8);
    for c in input.bytes() {
        let c = c.to_ascii_uppercase();
        let val = ALPHABET.iter().position(|&a| a == c)? as u64;
        bits = (bits << 5) | val;
        nbits += 5;
        if nbits >= 8 {
            nbits -= 8;
            out.push((bits >> nbits) as u8);
            bits &= (1 << nbits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINTEL: &str = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel&tr=udp%3A%2F%2Fexplodie.org%3A6969&tr=wss%3A%2F%2Ftracker.webtorrent.dev&ws=https%3A%2F%2Fwebtorrent.io%2Ftorrents%2F";

    #[test]
    fn parses_full_magnet() {
        let m = parse_input(SINTEL).unwrap();
        assert_eq!(m.info_hash, "08ada5a7a6183aae1e09d831df6748d566095a10");
        assert_eq!(m.name.as_deref(), Some("Sintel"));
        assert_eq!(
            m.trackers,
            vec!["udp://explodie.org:6969", "wss://tracker.webtorrent.dev"]
        );
        assert!(m.magnet.starts_with("magnet:?xt=urn:btih:08ada5a7"));
        // Normalizar de novo dá o mesmo resultado.
        assert_eq!(parse_input(&m.magnet).unwrap(), m);
    }

    #[test]
    fn accepts_bare_hash_and_uppercase() {
        let m = parse_input("  08ADA5A7A6183AAE1E09D831DF6748D566095A10 ").unwrap();
        assert_eq!(m.info_hash, "08ada5a7a6183aae1e09d831df6748d566095a10");
        assert_eq!(
            m.magnet,
            "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10"
        );
    }

    #[test]
    fn accepts_base32() {
        // Base32 de 08ada5a7a6183aae1e09d831df6748d566095a10
        let b32 = "BCW2LJ5GDA5K4HQJ3AY56Z2I2VTASWQQ";
        assert_eq!(
            normalize_btih(b32).unwrap(),
            "08ada5a7a6183aae1e09d831df6748d566095a10"
        );
        let m = parse_input(&format!("magnet:?xt=urn:btih:{b32}")).unwrap();
        assert_eq!(m.info_hash, "08ada5a7a6183aae1e09d831df6748d566095a10");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse_input("").is_err());
        assert!(parse_input("https://exemplo.com").is_err());
        assert!(parse_input("magnet:?dn=sem-hash").is_err());
        assert!(parse_input("magnet:?xt=urn:btih:123").is_err());
        assert!(parse_input("magnet:?xt=urn:btih:zz").is_err());
    }

    #[test]
    fn drops_non_tracker_schemes() {
        let m = parse_input("magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&tr=file%3A%2F%2F%2Fetc%2Fpasswd&tr=javascript%3Aalert(1)").unwrap();
        assert!(m.trackers.is_empty());
    }
}
