//! Local HTTP server that delivers the video to the player and to FFmpeg, with `Range`
//! support (that is how they jump to another point in the video).
//!
//! Also delivers the video converted by FFmpeg to the app's `<video>`
//! (`/t/...` route, see [`crate::transcode`]).
//!
//! Listens only on 127.0.0.1 and each address carries a random token, so
//! other programs on the network cannot pull the video.

use std::{net::SocketAddr, path::PathBuf, sync::Arc};

use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use rand::{distr::Alphanumeric, Rng};

use super::Engine;

#[derive(Clone)]
struct AppState {
    engine: Arc<Engine>,
    token: Arc<str>,
    addr: SocketAddr,
    ffmpeg: Option<Arc<PathBuf>>,
}

pub struct StreamServer {
    pub addr: SocketAddr,
    token: String,
}

#[derive(serde::Deserialize)]
struct TranscodeQuery {
    #[serde(default)]
    start: f64,
    /// Audio track (index among the audio tracks).
    #[serde(default)]
    a: usize,
    /// 1: re-encodes the video.
    #[serde(default)]
    tv: u8,
    /// 1: re-encodes the audio to AAC.
    #[serde(default)]
    ta: u8,
}

impl StreamServer {
    pub async fn start(engine: Arc<Engine>) -> anyhow::Result<Self> {
        let token: String = rand::rng()
            .sample_iter(&Alphanumeric)
            .take(32)
            .map(char::from)
            .collect();
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let addr = listener.local_addr()?;
        let ffmpeg = crate::transcode::find_tool("ffmpeg").map(Arc::new);
        let state = AppState {
            engine,
            token: token.clone().into(),
            addr,
            ffmpeg,
        };
        let app = Router::new()
            .route(
                "/v/{token}/{info_hash}/{file_index}/{name}",
                get(serve).head(serve),
            )
            .route("/t/{token}/{info_hash}/{file_index}", get(serve_transcoded))
            .with_state(state);
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                tracing::error!("servidor de vídeo parou: {e:#}");
            }
        });
        Ok(Self { addr, token })
    }

    /// Address of the video for the player.
    pub fn url(&self, info_hash: &str, file_index: usize, file_name: &str) -> String {
        let safe: String = url::form_urlencoded::byte_serialize(file_name.as_bytes()).collect();
        format!(
            "http://{}/v/{}/{}/{}/{}",
            self.addr, self.token, info_hash, file_index, safe
        )
    }

    /// Address of the video converted by FFmpeg (without the parameters).
    pub fn transcode_url(&self, info_hash: &str, file_index: usize) -> String {
        format!(
            "http://{}/t/{}/{}/{}",
            self.addr, self.token, info_hash, file_index
        )
    }
}

/// Video as fragmented MP4, produced by FFmpeg, from `?start=`.
async fn serve_transcoded(
    State(st): State<AppState>,
    Path((token, info_hash, file_index)): Path<(String, String, usize)>,
    Query(q): Query<TranscodeQuery>,
) -> Response {
    if !constant_time_eq(token.as_bytes(), st.token.as_bytes()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(ffmpeg) = st.ffmpeg.clone() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "ffmpeg not found").into_response();
    };
    let Some(torrent) = st.engine.get_active(&info_hash) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if torrent.info.files.get(file_index).is_none() || !q.start.is_finite() {
        return StatusCode::NOT_FOUND.into_response();
    }
    torrent.keep_alive();
    let req = crate::transcode::StreamRequest {
        // FFmpeg reads through this same server, with Range: only the range it uses is downloaded.
        input_url: format!(
            "http://{}/v/{}/{}/{}/video",
            st.addr, st.token, info_hash, file_index
        ),
        start: q.start.max(0.0),
        transcode_video: q.tv == 1,
        audio_index: q.a,
        transcode_audio: q.ta == 1,
    };
    let mut child = match crate::transcode::spawn_ffmpeg(&ffmpeg, &req) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("{e:#}");
            return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
        }
    };
    let Some(stdout) = child.stdout.take() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    tracing::info!(start = req.start, tv = req.transcode_video, ta = req.transcode_audio, "FFmpeg começou");
    // `child` travels with the stream: when the player closes the connection, FFmpeg dies.
    let stream = futures::stream::unfold(
        (tokio_util::io::ReaderStream::with_capacity(stdout, 64 * 1024), child),
        |(mut reader, child)| async move {
            use futures::StreamExt;
            reader.next().await.map(|chunk| (chunk, (reader, child)))
        },
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "video/mp4")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from_stream(stream))
        .unwrap()
}

/// Reads the `Range: bytes=...` header (first range only).
pub fn parse_range(value: &str, size: u64) -> Option<Result<(u64, u64), ()>> {
    let spec = value.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (a, b) = first.split_once('-')?;
    let r = if a.is_empty() {
        // Last N bytes.
        let n: u64 = b.parse().ok()?;
        if n == 0 || size == 0 {
            return Some(Err(()));
        }
        (size.saturating_sub(n), size - 1)
    } else {
        let start: u64 = a.parse().ok()?;
        let end: u64 = if b.is_empty() {
            size.saturating_sub(1)
        } else {
            b.parse::<u64>().ok()?.min(size.saturating_sub(1))
        };
        if start >= size || end < start {
            return Some(Err(()));
        }
        (start, end)
    };
    Some(Ok(r))
}

async fn serve(
    State(st): State<AppState>,
    method: Method,
    headers: HeaderMap,
    Path((token, info_hash, file_index, _name)): Path<(String, String, usize, String)>,
) -> Response {
    if !constant_time_eq(token.as_bytes(), st.token.as_bytes()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(torrent) = st.engine.get_active(&info_hash) else {
        return (
            StatusCode::NOT_FOUND,
            enxame_shared::tr!(
                "Esse vídeo não está aberto no Enxamecast.",
                "This video is not open in Enxamecast.",
                "Este video no está abierto en Enxamecast."
            ),
        )
            .into_response();
    };
    let Some(file) = torrent.info.files.get(file_index) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let size = file.size;
    let mime = enxame_shared::mime_for(&file.name);

    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| parse_range(v, size));
    let (status, start, end) = match range {
        Some(Ok((s, e))) => (StatusCode::PARTIAL_CONTENT, s, e),
        Some(Err(())) => {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{size}"))
                .body(Body::empty())
                .unwrap();
        }
        None => (StatusCode::OK, 0, size.saturating_sub(1)),
    };
    let len = if size == 0 { 0 } else { end - start + 1 };

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, HeaderValue::from_static(mime))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, len)
        .header(header::CACHE_CONTROL, "no-store");
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"));
    }
    if method == Method::HEAD || len == 0 {
        return builder.body(Body::empty()).unwrap();
    }

    let reader = st.engine.reader(torrent, file_index, start, end + 1);
    let stream = futures::stream::unfold(reader, |mut r| async move {
        match r.next_chunk().await {
            Ok(Some(b)) => Some((Ok::<_, std::io::Error>(b), r)),
            Ok(None) => None,
            Err(e) => {
                tracing::warn!("{e:#}");
                Some((Err(std::io::Error::other(e.to_string())), r))
            }
        }
    });
    builder.body(Body::from_stream(stream)).unwrap()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::parse_range;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Some(Ok((0, 99))));
        assert_eq!(parse_range("bytes=10-19", 100), Some(Ok((10, 19))));
        assert_eq!(parse_range("bytes=90-500", 100), Some(Ok((90, 99))));
        assert_eq!(parse_range("bytes=-10", 100), Some(Ok((90, 99))));
        assert_eq!(parse_range("bytes=0-1, 5-6", 100), Some(Ok((0, 1))));
        assert_eq!(parse_range("bytes=100-", 100), Some(Err(())));
        assert_eq!(parse_range("bytes=5-2", 100), Some(Err(())));
        assert_eq!(parse_range("items=0-1", 100), None);
    }
}
