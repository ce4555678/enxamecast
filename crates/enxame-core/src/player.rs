//! Toca os vídeos no VLC.
//!
//! O VLC abre na janela dele, lendo o vídeo do servidor local do Enxamecast.
//! A interface HTTP do próprio VLC (só em 127.0.0.1, com senha aleatória)
//! é usada para saber a posição e guardar de onde continuar.

use enxame_shared::tr;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use anyhow::{bail, Context};
use enxame_shared::PlayerStatus;
use rand::{distr::Alphanumeric, Rng};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
};

/// Onde o VLC costuma estar instalado em cada sistema.
pub fn default_vlc_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(target_os = "windows")]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Ok(dir) = std::env::var(var) {
                v.push(
                    PathBuf::from(dir)
                        .join("VideoLAN")
                        .join("VLC")
                        .join("vlc.exe"),
                );
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        v.push(PathBuf::from("/usr/bin/vlc"));
        v.push(PathBuf::from("/usr/local/bin/vlc"));
        v.push(PathBuf::from("/snap/bin/vlc"));
        v.push(PathBuf::from(
            "/var/lib/flatpak/exports/bin/org.videolan.VLC",
        ));
        if let Some(home) = std::env::var_os("HOME") {
            v.push(PathBuf::from(home).join(".local/share/flatpak/exports/bin/org.videolan.VLC"));
        }
    }
    // Qualquer "vlc" no PATH.
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            v.push(dir.join(if cfg!(windows) { "vlc.exe" } else { "vlc" }));
        }
    }
    v
}

/// Acha o VLC: primeiro o caminho configurado, depois os lugares comuns.
pub fn find_vlc(configured: &str) -> Option<PathBuf> {
    let configured = configured.trim();
    if !configured.is_empty() {
        let p = PathBuf::from(configured);
        return p.is_file().then_some(p);
    }
    default_vlc_candidates().into_iter().find(|p| p.is_file())
}

pub struct VlcProcess {
    child: Child,
    http_port: u16,
    password: String,
}

impl VlcProcess {
    /// Abre o VLC tocando `url`.
    pub async fn launch(
        vlc: &Path,
        url: &str,
        title: &str,
        start_at: Option<f64>,
        sub_file: Option<&Path>,
    ) -> anyhow::Result<Self> {
        let password: String = rand::rng()
            .sample_iter(&Alphanumeric)
            .take(24)
            .map(char::from)
            .collect();
        let http_port = {
            let l = std::net::TcpListener::bind(("127.0.0.1", 0))?;
            l.local_addr()?.port()
        };
        let mut cmd = Command::new(vlc);
        cmd.arg(url)
            .arg(format!("--meta-title={title}"))
            .arg("--play-and-exit")
            .arg("--no-video-title-show")
            // Um pouco mais de cache de rede ajuda quando os peers oscilam.
            .arg("--network-caching=3000")
            .arg("--extraintf=http")
            .arg("--http-host=127.0.0.1")
            .arg(format!("--http-port={http_port}"))
            .arg(format!("--http-password={password}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        if let Some(t) = start_at {
            cmd.arg(format!("--start-time={}", t.floor() as u64));
        }
        // Legenda já ativa ao abrir (as outras entram depois por `add_subtitle`).
        if let Some(sub) = sub_file {
            let mut arg = std::ffi::OsString::from("--sub-file=");
            arg.push(sub.as_os_str());
            cmd.arg(arg);
        }
        let child = cmd
            .spawn()
            .with_context(|| tr!("Não consegui abrir o VLC em {}", "Could not open VLC at {}", "No se pudo abrir VLC en {}", vlc.display()))?;
        Ok(Self {
            child,
            http_port,
            password,
        })
    }

    /// `true` se o VLC ainda está aberto.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub async fn wait(&mut self) {
        let _ = self.child.wait().await;
    }

    pub async fn stop(&mut self) {
        let _ = self.child.kill().await;
    }

    /// Lê posição e estado pela interface HTTP do VLC.
    pub async fn status(&self) -> anyhow::Result<PlayerStatus> {
        let body = tokio::time::timeout(
            Duration::from_secs(2),
            http_get_status(self.http_port, &self.password),
        )
        .await
        .with_context(|| tr!("O VLC não respondeu.", "VLC did not respond.", "VLC no respondió."))??;
        parse_status(&body)
    }

    /// Adiciona uma legenda ao menu do VLC (sem ativar). Precisa do vídeo já aberto.
    pub async fn add_subtitle(&self, path: &Path) -> anyhow::Result<()> {
        let query = format!(
            "command=addsubtitle&val={}",
            percent_encode(&path.to_string_lossy())
        );
        tokio::time::timeout(
            Duration::from_secs(2),
            http_get(self.http_port, &self.password, &query),
        )
        .await
        .with_context(|| tr!("O VLC não respondeu.", "VLC did not respond.", "VLC no respondió."))??;
        Ok(())
    }
}

/// Codifica para a query string do VLC. Espaço vira `%20`: o VLC não entende `+`.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn http_get_status(port: u16, password: &str) -> anyhow::Result<String> {
    http_get(port, password, "").await
}

async fn http_get(port: u16, password: &str, query: &str) -> anyhow::Result<String> {
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
    let auth = base64_encode(format!(":{password}").as_bytes());
    let q = if query.is_empty() {
        String::new()
    } else {
        format!("?{query}")
    };
    let req = format!(
        "GET /requests/status.json{q} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Basic {auth}\r\nConnection: close\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await?;
    let mut raw = Vec::new();
    s.take(4 * 1024 * 1024).read_to_end(&mut raw).await?;
    let text = String::from_utf8_lossy(&raw);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        bail!(tr!("Resposta inválida do VLC.", "Invalid response from VLC.", "Respuesta no válida de VLC."))
    };
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        bail!(
            "o VLC recusou o pedido: {}",
            head.lines().next().unwrap_or("")
        );
    }
    Ok(body.to_string())
}

/// Lê o `status.json` do VLC.
pub fn parse_status(body: &str) -> anyhow::Result<PlayerStatus> {
    let v: serde_json::Value = serde_json::from_str(body).with_context(|| tr!("Status do VLC inválido.", "Invalid VLC status.", "Estado de VLC no válido."))?;
    let num = |k: &str| {
        v.get(k)
            .and_then(|x| {
                x.as_f64()
                    .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
            })
            .unwrap_or(0.0)
    };
    let length = num("length");
    // "position" vai de 0 a 1 e é mais preciso que "time" (em segundos inteiros).
    let position = v
        .get("position")
        .and_then(|x| x.as_f64())
        .filter(|_| length > 0.0)
        .map(|p| p * length)
        .unwrap_or_else(|| num("time"));
    Ok(PlayerStatus {
        running: true,
        state: v
            .get("state")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        position_sec: position,
        length_sec: length,
    })
}

fn base64_encode(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b64() {
        assert_eq!(base64_encode(b":abc"), "OmFiYw==");
        assert_eq!(base64_encode(b":senha12"), "OnNlbmhhMTI=");
    }

    #[test]
    fn status_json() {
        let s = parse_status(r#"{"state":"playing","time":61,"length":888,"position":0.0693}"#)
            .unwrap();
        assert_eq!(s.state, "playing");
        assert!((s.position_sec - 61.5384).abs() < 0.01);
        assert_eq!(s.length_sec, 888.0);
        let s = parse_status(r#"{"state":"stopped","time":0,"length":0}"#).unwrap();
        assert_eq!(s.position_sec, 0.0);
    }

    #[test]
    fn encode_path() {
        assert_eq!(percent_encode("/tmp/a b+c.srt"), "/tmp/a%20b%2Bc.srt");
        assert_eq!(percent_encode("C:\\x\\é.srt"), "C%3A%5Cx%5C%C3%A9.srt");
    }

    #[test]
    fn configured_path_must_exist() {
        assert!(find_vlc("/caminho/que/nao/existe/vlc").is_none());
    }
}
