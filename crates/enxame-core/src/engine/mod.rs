//! Motor de torrent do Enxamecast.
//!
//! Cada vídeo aberto vira um "torrent ativo" no librqbit, sem nenhum arquivo
//! selecionado para download: só os pedaços que o player pede (via
//! [`FileReader`]) são baixados, e eles ficam só em memória ([`memory`]).

pub mod memory;
pub mod server;

use enxame_shared::tr;
use std::{
    collections::HashMap,
    num::NonZeroU32,
    path::PathBuf,
    pin::Pin,
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use anyhow::{bail, Context};
use bytes::Bytes;
use enxame_shared::{is_video_name, StreamStats, TorrentFile, TorrentInfo};
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ListenerMode, ListenerOptions,
    ManagedTorrent, Session, SessionOptions,
};
use parking_lot::{Mutex, RwLock};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::magnet::ParsedMagnet;
use memory::{BufferShared, MemoryStorageFactory, PIECE_EVICTED};

/// Tempo máximo esperando os metadados de um magnet.
pub const METADATA_TIMEOUT: Duration = Duration::from_secs(120);
/// Um torrent sem nenhum leitor por esse tempo é fechado (libera memória e conexões).
pub const IDLE_RELEASE_AFTER: Duration = Duration::from_secs(90);
const READ_CHUNK: usize = 256 * 1024;
const MAX_REFETCH_PER_READER: u32 = 4;

/// Metadados resolvidos de um magnet.
pub struct Resolved {
    pub info: TorrentInfo,
    pub torrent_bytes: Vec<u8>,
}

struct Generation {
    handle: Arc<ManagedTorrent>,
    number: u64,
}

pub struct ActiveTorrent {
    pub info_hash: String,
    pub info: TorrentInfo,
    torrent_bytes: Bytes,
    trackers: Vec<String>,
    generation: tokio::sync::Mutex<Option<Generation>>,
    /// Cópia leve da geração atual para leituras rápidas (estatísticas).
    current: RwLock<
        Option<(
            Arc<ManagedTorrent>,
            Arc<BufferShared>,
            Arc<RwLock<Vec<bool>>>,
            u64,
        )>,
    >,
    readers: Arc<Mutex<HashMap<u64, u64>>>,
    next_reader: AtomicU64,
    /// Última posição lida (offset absoluto), para as estatísticas quando ninguém está lendo.
    last_pos: AtomicU64,
    refetches: AtomicU32,
    /// Bytes enviados pelas gerações anteriores (cada reabertura zera o contador do librqbit).
    uploaded_before: AtomicU64,
    last_used: Mutex<Instant>,
    piece_length: u64,
}

/// Se o app envia dados para outros peers enquanto o vídeo toca, e com que limite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sharing {
    pub enabled: bool,
    /// Bytes por segundo; `None` = sem limite. Precisa ser pelo menos 16 KiB/s
    /// (o tamanho de um bloco), senão o limitador do librqbit falha.
    pub upload_limit_bps: Option<u32>,
}

impl Default for Sharing {
    fn default() -> Self {
        Self {
            enabled: true,
            upload_limit_bps: None,
        }
    }
}

impl Sharing {
    const MIN_LIMIT_BPS: u32 = 32 * 1024;

    fn limit(&self) -> Option<NonZeroU32> {
        self.upload_limit_bps
            .and_then(|b| NonZeroU32::new(b.max(Self::MIN_LIMIT_BPS)))
    }
}

/// Configuração do motor.
#[derive(Clone)]
pub struct EngineConfig {
    /// Pasta exigida pelo librqbit (nada de vídeo é gravado nela).
    pub work_dir: PathBuf,
    pub buffer_limit_bytes: u64,
    pub enable_dht: bool,
    pub enable_upnp: bool,
    pub listen_addr: std::net::SocketAddr,
    /// Peers para tentar logo de cara (usado nos testes com seeder local).
    pub initial_peers: Vec<std::net::SocketAddr>,
    pub protect_ahead: u64,
    pub protect_behind: u64,
    pub sharing: Sharing,
}

impl EngineConfig {
    pub fn new(work_dir: PathBuf, buffer_limit_bytes: u64) -> Self {
        Self {
            work_dir,
            buffer_limit_bytes,
            enable_dht: true,
            enable_upnp: true,
            listen_addr: (std::net::Ipv6Addr::UNSPECIFIED, 0).into(),
            initial_peers: Vec::new(),
            protect_ahead: memory::PROTECT_AHEAD_BYTES,
            protect_behind: memory::PROTECT_BEHIND_BYTES,
            sharing: Sharing::default(),
        }
    }
}

pub struct Engine {
    session: Arc<Session>,
    config: EngineConfig,
    active: Mutex<HashMap<String, Arc<ActiveTorrent>>>,
    buffer_limit: AtomicU64,
    /// Limita a reabertura: só uma por torrent ao mesmo tempo.
    open_lock: tokio::sync::Mutex<()>,
}

impl Engine {
    /// Cria a sessão do librqbit. `work_dir` é exigido pelo librqbit, mas nada é gravado lá
    /// porque todo torrent usa o armazenamento em memória.
    pub async fn new(config: EngineConfig) -> anyhow::Result<Arc<Self>> {
        std::fs::create_dir_all(&config.work_dir).ok();
        // Alguns computadores não têm IPv6: se falhar, tenta de novo só com IPv4.
        let session = match Self::make_session(&config, false).await {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("sessão com IPv6 falhou ({e:#}); tentando só IPv4");
                Self::make_session(&config, true).await.map_err(|e2| {
                    anyhow::anyhow!(tr!("Não consegui iniciar o cliente BitTorrent: {e2:#}", "Could not start the BitTorrent client: {e2:#}", "No se pudo iniciar el cliente BitTorrent: {e2:#}"))
                })?
            }
        };
        session.set_upload_paused(!config.sharing.enabled);
        let engine = Arc::new(Self {
            session,
            active: Mutex::new(HashMap::new()),
            buffer_limit: AtomicU64::new(config.buffer_limit_bytes),
            config,
            open_lock: tokio::sync::Mutex::new(()),
        });
        // Fecha torrents parados para devolver a memória.
        let weak = Arc::downgrade(&engine);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(15)).await;
                let Some(e) = weak.upgrade() else { break };
                e.release_idle().await;
            }
        });
        Ok(engine)
    }

    async fn make_session(config: &EngineConfig, ipv4_only: bool) -> anyhow::Result<Arc<Session>> {
        let mut listen_addr = config.listen_addr;
        if ipv4_only && listen_addr.is_ipv6() {
            listen_addr = (std::net::Ipv4Addr::UNSPECIFIED, listen_addr.port()).into();
        }
        Session::new_with_opts(
            config.work_dir.clone(),
            SessionOptions {
                listen: Some(ListenerOptions {
                    mode: ListenerMode::TcpAndUtp,
                    listen_addr,
                    enable_upnp_port_forwarding: config.enable_upnp,
                    ipv4_only,
                    ..Default::default()
                }),
                dht: if config.enable_dht {
                    Some(Default::default())
                } else {
                    None
                },
                disable_local_service_discovery: !config.enable_dht,
                ipv4_only,
                ratelimits: librqbit::limits::LimitsConfig {
                    upload_bps: config.sharing.limit(),
                    download_bps: None,
                },
                fastresume: false,
                persistence: None,
                client_name_and_version: Some(format!(
                    "{}/{}",
                    enxame_shared::APP_NAME,
                    env!("CARGO_PKG_VERSION")
                )),
                ..Default::default()
            },
        )
        .await
    }

    /// Liga, desliga ou limita o envio para outros peers. Vale na hora, inclusive para o
    /// vídeo que está tocando, sem reabrir o torrent.
    pub fn set_sharing(&self, sharing: Sharing) {
        self.session.set_upload_paused(!sharing.enabled);
        self.session.ratelimits.set_upload_bps(sharing.limit());
    }

    /// Endereço onde o BitTorrent escuta conexões de outros peers.
    pub fn listen_addr(&self) -> Option<std::net::SocketAddr> {
        self.session.listen_addr()
    }

    pub fn sharing(&self) -> Sharing {
        Sharing {
            enabled: !self.session.is_upload_paused(),
            upload_limit_bps: self.session.ratelimits.get_upload_bps().map(|b| b.get()),
        }
    }

    pub fn set_buffer_limit(&self, bytes: u64) {
        self.buffer_limit.store(bytes, Ordering::Relaxed);
        for t in self.active.lock().values() {
            if let Some((_, buf, _, _)) = &*t.current.read() {
                buf.set_limit(bytes);
            }
        }
    }

    /// Busca os metadados de um magnet (lista de arquivos) sem baixar nada do vídeo.
    pub async fn resolve(&self, magnet: &ParsedMagnet) -> anyhow::Result<Resolved> {
        let add = self.session.add_torrent(
            AddTorrent::from_url(magnet.magnet.clone()),
            Some(AddTorrentOptions {
                list_only: true,
                initial_peers: (!self.config.initial_peers.is_empty())
                    .then(|| self.config.initial_peers.clone()),
                ..Default::default()
            }),
        );
        let resp = tokio::time::timeout(METADATA_TIMEOUT, add)
            .await
            .map_err(|_| anyhow::anyhow!(tr!("Ninguém respondeu com os dados desse torrent em {} segundos. Ele pode estar sem seeders, ou a sua rede pode estar bloqueando o tráfego UDP do BitTorrent (comum em redes de empresa); nesse caso, um link magnet com um tracker http:// costuma funcionar.", "Nobody answered with this torrent's data within {} seconds. It may have no seeders, or your network may be blocking BitTorrent UDP traffic (common on corporate networks); in that case, a magnet link with an http:// tracker usually works.", "Nadie respondió con los datos de este torrent en {} segundos. Puede que no tenga seeders, o que tu red esté bloqueando el tráfico UDP de BitTorrent (común en redes de empresa); en ese caso, un enlace magnet con un tracker http:// suele funcionar.", METADATA_TIMEOUT.as_secs())))?
            .with_context(|| tr!("Não consegui buscar os dados do torrent", "Could not fetch the torrent's data", "No se pudieron obtener los datos del torrent"))?;
        let (torrent_bytes, info) = match resp {
            AddTorrentResponse::ListOnly(r) => (r.torrent_bytes, r.info),
            AddTorrentResponse::AlreadyManaged(_, h) | AddTorrentResponse::Added(_, h) => {
                let bytes = h
                    .with_metadata(|m| m.torrent_bytes.clone())
                    .with_context(|| tr!("Torrent sem metadados.", "Torrent has no metadata.", "Torrent sin metadatos."))?;
                let info = h
                    .with_metadata(|m| m.info.clone())
                    .with_context(|| tr!("Torrent sem metadados.", "Torrent has no metadata.", "Torrent sin metadatos."))?;
                (bytes, info)
            }
        };
        let info = torrent_info_from(
            &magnet.info_hash,
            &magnet.magnet,
            magnet.name.as_deref(),
            &info,
        )?;
        Ok(Resolved {
            info,
            torrent_bytes: torrent_bytes.to_vec(),
        })
    }

    /// Garante que o torrent está ativo (com o buffer em memória) e devolve ele.
    pub async fn activate(
        &self,
        info: &TorrentInfo,
        torrent_bytes: &[u8],
        trackers: Vec<String>,
    ) -> anyhow::Result<Arc<ActiveTorrent>> {
        let _g = self.open_lock.lock().await;
        if let Some(t) = self.active.lock().get(&info.info_hash).cloned() {
            t.touch();
            return Ok(t);
        }
        let parsed = librqbit::torrent_from_bytes(torrent_bytes)
            .with_context(|| tr!("Arquivo .torrent em cache inválido", "Invalid cached .torrent file", "Archivo .torrent en caché no válido"))?;
        if parsed.info_hash.as_string() != info.info_hash {
            bail!(tr!("O .torrent em cache não bate com o info hash.", "The cached .torrent does not match the info hash.", "El .torrent en caché no coincide con el info hash."));
        }
        let piece_length = parsed.info.data.piece_length as u64;
        let t = Arc::new(ActiveTorrent {
            info_hash: info.info_hash.clone(),
            info: info.clone(),
            torrent_bytes: Bytes::copy_from_slice(torrent_bytes),
            trackers,
            generation: tokio::sync::Mutex::new(None),
            current: RwLock::new(None),
            readers: Arc::new(Mutex::new(HashMap::new())),
            next_reader: AtomicU64::new(1),
            last_pos: AtomicU64::new(u64::MAX),
            refetches: AtomicU32::new(0),
            uploaded_before: AtomicU64::new(0),
            last_used: Mutex::new(Instant::now()),
            piece_length,
        });
        self.start_generation(&t, 0).await?;
        self.active.lock().insert(info.info_hash.clone(), t.clone());
        Ok(t)
    }

    pub fn get_active(&self, info_hash: &str) -> Option<Arc<ActiveTorrent>> {
        self.active.lock().get(info_hash).cloned()
    }

    /// (Re)adiciona o torrent no librqbit com um buffer novo e vazio.
    async fn start_generation(&self, t: &Arc<ActiveTorrent>, number: u64) -> anyhow::Result<()> {
        let mut slot = t.generation.lock().await;
        if let Some(old) = slot.take() {
            t.uploaded_before
                .fetch_add(old.handle.stats().uploaded_bytes, Ordering::Relaxed);
            self.session
                .delete(old.handle.id().into(), false)
                .await
                .ok();
        }
        let buffer = BufferShared::with_windows(
            self.buffer_limit.load(Ordering::Relaxed),
            t.readers.clone(),
            self.config.protect_ahead,
            self.config.protect_behind,
        );
        let factory = MemoryStorageFactory::new(buffer.clone());
        let present = factory.present();
        let resp = self
            .session
            .add_torrent(
                AddTorrent::from_bytes(t.torrent_bytes.clone()),
                Some(AddTorrentOptions {
                    // Nenhum arquivo selecionado: só baixa o que o player ler.
                    only_files: Some(Vec::new()),
                    overwrite: true,
                    storage_factory: Some(librqbit::storage::StorageFactoryExt::boxed(factory)),
                    trackers: (!t.trackers.is_empty()).then(|| t.trackers.clone()),
                    initial_peers: (!self.config.initial_peers.is_empty())
                        .then(|| self.config.initial_peers.clone()),
                    ..Default::default()
                }),
            )
            .await
            .with_context(|| tr!("Não consegui abrir o torrent", "Could not open the torrent", "No se pudo abrir el torrent"))?;
        let handle = match resp {
            AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
            AddTorrentResponse::ListOnly(_) => bail!(tr!("Resposta inesperada do librqbit.", "Unexpected response from librqbit.", "Respuesta inesperada de librqbit.")),
        };
        handle.wait_until_initialized().await?;
        *t.current.write() = Some((handle.clone(), buffer, present, number));
        *slot = Some(Generation { handle, number });
        Ok(())
    }

    /// Reabre o torrent quando um trecho já descartado do buffer é pedido de novo.
    async fn refetch(&self, t: &Arc<ActiveTorrent>, seen_generation: u64) -> anyhow::Result<()> {
        let current = t.generation.lock().await.as_ref().map(|g| g.number);
        if current != Some(seen_generation) {
            return Ok(()); // outro leitor já reabriu
        }
        tracing::info!(info_hash = %t.info_hash, "trecho fora do buffer: reabrindo o torrent");
        t.refetches.fetch_add(1, Ordering::Relaxed);
        self.start_generation(t, seen_generation + 1).await
    }

    /// Abre um leitor do arquivo a partir de `start`, lendo até `end` (exclusivo).
    pub fn reader(
        self: &Arc<Self>,
        t: Arc<ActiveTorrent>,
        file_index: usize,
        start: u64,
        end: u64,
    ) -> FileReader {
        t.touch();
        let id = t.next_reader.fetch_add(1, Ordering::Relaxed);
        let file_offset = t.file_offset(file_index);
        t.readers.lock().insert(id, file_offset + start);
        FileReader {
            engine: self.clone(),
            torrent: t,
            file_index,
            file_offset,
            id,
            pos: start,
            end,
            inner: None,
            refetches: 0,
        }
    }

    pub fn stats(&self, info_hash: &str, file_index: usize) -> StreamStats {
        let Some(t) = self.get_active(info_hash) else {
            return StreamStats {
                state: "parado".into(),
                buffer_limit: self.buffer_limit.load(Ordering::Relaxed),
                sharing: !self.session.is_upload_paused(),
                ..Default::default()
            };
        };
        let Some((handle, buffer, present, _)) = t.current.read().clone() else {
            return StreamStats {
                state: "abrindo".into(),
                sharing: !self.session.is_upload_paused(),
                ..Default::default()
            };
        };
        let mut s = StreamStats {
            buffer_used: buffer.used(),
            buffer_limit: buffer.limit(),
            refetches: t.refetches.load(Ordering::Relaxed),
            sharing: !self.session.is_upload_paused(),
            ..Default::default()
        };
        // As estatísticas do librqbit são serializáveis; pegamos os campos pelo JSON
        // para não depender de tipos internos que mudam entre versões.
        let stats = serde_json::to_value(handle.stats()).unwrap_or_default();
        s.uploaded_bytes = t.uploaded_before.load(Ordering::Relaxed)
            + stats
                .get("uploaded_bytes")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
        s.state = stats
            .get("state")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if let Some(live) = stats.get("live") {
            let mib = 1024.0 * 1024.0;
            s.download_bps = live
                .pointer("/download_speed/mbps")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                * mib;
            s.upload_bps = live
                .pointer("/upload_speed/mbps")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                * mib;
            s.peers = live
                .pointer("/snapshot/peer_stats/live")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            s.seeds = live
                .pointer("/snapshot/peer_stats/live_seeders")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            s.idle_peers = live
                .pointer("/snapshot/peer_stats/not_needed")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
        }
        // Quanto já está pronto, contínuo, a partir do leitor mais adiantado deste arquivo.
        let file_offset = t.file_offset(file_index);
        let file_end = file_offset + t.file_size(file_index);
        let pos = t
            .readers
            .lock()
            .values()
            .copied()
            .filter(|p| *p >= file_offset && *p < file_end)
            .max()
            .or_else(|| {
                let p = t.last_pos.load(Ordering::Relaxed);
                (p >= file_offset && p < file_end).then_some(p)
            });
        if let Some(pos) = pos {
            let pl = t.piece_length;
            let present = present.read();
            let mut idx = (pos / pl) as usize;
            let mut ready = 0u64;
            while idx < present.len() && present[idx] {
                ready += pl;
                idx += 1;
            }
            let into_piece = pos % pl;
            s.ready_ahead = ready.saturating_sub(into_piece).min(file_end - pos);
        }
        s
    }

    /// Fecha um torrent ativo e libera a memória dele.
    pub async fn release(&self, info_hash: &str) {
        let t = self.active.lock().remove(info_hash);
        if let Some(t) = t {
            if let Some(g) = t.generation.lock().await.take() {
                self.session.delete(g.handle.id().into(), false).await.ok();
            }
            *t.current.write() = None;
        }
    }

    pub async fn release_all(&self) {
        let keys: Vec<String> = self.active.lock().keys().cloned().collect();
        for k in keys {
            self.release(&k).await;
        }
    }

    async fn release_idle(&self) {
        let idle: Vec<String> = self
            .active
            .lock()
            .values()
            .filter(|t| {
                t.readers.lock().is_empty() && t.last_used.lock().elapsed() > IDLE_RELEASE_AFTER
            })
            .map(|t| t.info_hash.clone())
            .collect();
        for h in idle {
            tracing::info!(info_hash = %h, "fechando torrent parado");
            self.release(&h).await;
        }
    }

    pub async fn shutdown(&self) {
        self.release_all().await;
        self.session.stop().await;
    }
}

impl ActiveTorrent {
    fn touch(&self) {
        *self.last_used.lock() = Instant::now();
    }

    /// Mantém o torrent vivo (por exemplo, enquanto a tela do player está aberta).
    pub fn keep_alive(&self) {
        self.touch();
    }

    fn file_offset(&self, file_index: usize) -> u64 {
        self.info
            .files
            .iter()
            .take(file_index)
            .map(|f| f.size)
            .sum()
    }

    pub fn file_size(&self, file_index: usize) -> u64 {
        self.info.files.get(file_index).map(|f| f.size).unwrap_or(0)
    }
}

/// O stream de arquivo do librqbit (lê e pula para outra posição).
trait ReadSeek: tokio::io::AsyncRead + tokio::io::AsyncSeek + Send {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncSeek + Send> ReadSeek for T {}

/// Lê um trecho de um arquivo do torrent, reabrindo o torrent se o trecho já saiu do buffer.
pub struct FileReader {
    engine: Arc<Engine>,
    torrent: Arc<ActiveTorrent>,
    file_index: usize,
    file_offset: u64,
    id: u64,
    pos: u64,
    end: u64,
    inner: Option<(Pin<Box<dyn ReadSeek>>, u64)>,
    refetches: u32,
}

impl FileReader {
    /// Próximo pedaço de bytes, ou `None` no fim do trecho.
    pub async fn next_chunk(&mut self) -> anyhow::Result<Option<Bytes>> {
        loop {
            if self.pos >= self.end {
                return Ok(None);
            }
            if self.inner.is_none() {
                let (handle, number) = {
                    let cur = self.torrent.current.read();
                    let (h, _, _, n) = cur.as_ref().with_context(|| tr!("O torrent foi fechado.", "The torrent was closed.", "El torrent se cerró."))?;
                    (h.clone(), *n)
                };
                let mut stream: Pin<Box<dyn ReadSeek>> =
                    Box::pin(handle.stream(self.file_index).await?);
                stream.seek(std::io::SeekFrom::Start(self.pos)).await?;
                self.inner = Some((stream, number));
            }
            let want = READ_CHUNK.min((self.end - self.pos) as usize);
            let mut buf = vec![0u8; want];
            let (stream, number) = self.inner.as_mut().unwrap();
            let number = *number;
            match stream.read(&mut buf).await {
                Ok(0) => return Ok(None),
                Ok(n) => {
                    buf.truncate(n);
                    self.pos += n as u64;
                    self.torrent
                        .readers
                        .lock()
                        .insert(self.id, self.file_offset + self.pos);
                    self.torrent
                        .last_pos
                        .store(self.file_offset + self.pos, Ordering::Relaxed);
                    self.torrent.touch();
                    return Ok(Some(Bytes::from(buf)));
                }
                Err(e) => {
                    self.inner = None;
                    let msg = format!("{e:#}");
                    let recoverable = msg.contains(PIECE_EVICTED)
                        || msg.contains("invalid state")
                        || msg.contains("torrent is not live");
                    if recoverable && self.refetches < MAX_REFETCH_PER_READER {
                        self.refetches += 1;
                        self.engine.refetch(&self.torrent, number).await?;
                        continue;
                    }
                    return Err(anyhow::anyhow!(tr!("Erro lendo o vídeo: {msg}", "Error reading the video: {msg}", "Error al leer el video: {msg}")));
                }
            }
        }
    }
}

impl Drop for FileReader {
    fn drop(&mut self) {
        self.torrent.readers.lock().remove(&self.id);
        self.torrent.touch();
    }
}

/// Monta o [`TorrentInfo`] a partir de um arquivo .torrent.
pub fn info_from_torrent_bytes(bytes: &[u8], magnet: Option<&str>) -> anyhow::Result<TorrentInfo> {
    let t = librqbit::torrent_from_bytes(bytes).with_context(|| tr!("Arquivo .torrent inválido.", "Invalid .torrent file.", "Archivo .torrent no válido."))?;
    let hash = t.info_hash.as_string();
    let magnet = magnet
        .map(str::to_string)
        .unwrap_or_else(|| format!("magnet:?xt=urn:btih:{hash}"));
    let info = t
        .info
        .data
        .clone()
        .validate()
        .with_context(|| tr!("Metadados inválidos.", "Invalid metadata.", "Metadatos no válidos."))?;
    torrent_info_from(&hash, &magnet, None, &info)
}

/// Monta o [`TorrentInfo`] a partir dos metadados do librqbit.
fn torrent_info_from<B: AsRef<[u8]>>(
    info_hash: &str,
    magnet: &str,
    fallback_name: Option<&str>,
    info: &librqbit::ValidatedTorrentMetaV1Info<B>,
) -> anyhow::Result<TorrentInfo> {
    let name = info
        .name()
        .map(|n| n.to_string())
        .or_else(|| fallback_name.map(str::to_string))
        .unwrap_or_else(|| info_hash.to_string());
    let mut files = Vec::new();
    let mut total = 0u64;
    for (index, fd) in info.iter_file_details().enumerate() {
        total += fd.len;
        let path = fd.filename.to_vec().join("/");
        let path = if path.is_empty() { name.clone() } else { path };
        let file_name = path.rsplit('/').next().unwrap_or(&path).to_string();
        let padding = fd.attrs().padding;
        files.push(TorrentFile {
            index,
            is_video: !padding && is_video_name(&file_name),
            name: file_name,
            path,
            size: fd.len,
        });
    }
    Ok(TorrentInfo {
        info_hash: info_hash.to_string(),
        name,
        magnet: magnet.to_string(),
        total_size: total,
        files,
    })
}
