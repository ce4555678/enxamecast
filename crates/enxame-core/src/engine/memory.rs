//! Armazenamento do torrent só em memória, com limite de tamanho.
//!
//! Funciona como o buffer de um player de vídeo comum: os pedaços (pieces)
//! que chegam ficam na RAM, e quando o total passa do limite os pedaços que
//! já ficaram para trás da posição de leitura são descartados, começando
//! pelos usados há mais tempo. Nada é gravado no disco.
//!
//! O librqbit continua achando que tem os pedaços descartados. Se o player
//! voltar para um trecho descartado, a leitura falha com [`PIECE_EVICTED`] e o
//! motor ([`super::Engine`]) reabre o torrent para baixar aquele trecho de novo.

use enxame_shared::tr;
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use anyhow::Context;
use librqbit::{
    storage::{StorageFactory, StorageFactoryExt, TorrentStorage},
    FileInfos, ManagedTorrentShared, TorrentMetadata,
};
use librqbit_core::lengths::{Lengths, ValidPieceIndex};
use parking_lot::{Mutex, RwLock};

/// Mensagem do erro de leitura de um pedaço que já saiu do buffer.
pub const PIECE_EVICTED: &str = "enxamecast: piece evicted from memory buffer";

/// Quanto à frente da posição de leitura o buffer protege (o librqbit pede 32 MB adiante).
pub const PROTECT_AHEAD_BYTES: u64 = 48 * 1024 * 1024;
/// Quanto atrás da posição de leitura o buffer evita descartar.
pub const PROTECT_BEHIND_BYTES: u64 = 4 * 1024 * 1024;

/// Estado compartilhado entre o armazenamento e o motor de um torrent.
pub struct BufferShared {
    limit: AtomicU64,
    used: AtomicU64,
    /// Posição (offset absoluto no torrent) de cada leitor ativo.
    readers: Arc<Mutex<HashMap<u64, u64>>>,
    protect_ahead: u64,
    protect_behind: u64,
}

impl BufferShared {
    pub fn new(limit: u64, readers: Arc<Mutex<HashMap<u64, u64>>>) -> Arc<Self> {
        Self::with_windows(limit, readers, PROTECT_AHEAD_BYTES, PROTECT_BEHIND_BYTES)
    }
    pub fn with_windows(
        limit: u64,
        readers: Arc<Mutex<HashMap<u64, u64>>>,
        protect_ahead: u64,
        protect_behind: u64,
    ) -> Arc<Self> {
        Arc::new(Self {
            limit: AtomicU64::new(limit),
            used: AtomicU64::new(0),
            readers,
            protect_ahead,
            protect_behind,
        })
    }
    pub fn used(&self) -> u64 {
        self.used.load(Ordering::Relaxed)
    }
    pub fn limit(&self) -> u64 {
        self.limit.load(Ordering::Relaxed)
    }
    pub fn set_limit(&self, limit: u64) {
        self.limit.store(limit, Ordering::Relaxed)
    }
}

#[derive(Clone)]
pub struct MemoryStorageFactory {
    shared: Arc<BufferShared>,
    /// Bitfield de pedaços completos em memória, para as estatísticas.
    present: Arc<RwLock<Vec<bool>>>,
}

impl MemoryStorageFactory {
    pub fn new(shared: Arc<BufferShared>) -> Self {
        Self {
            shared,
            present: Arc::new(RwLock::new(Vec::new())),
        }
    }
    /// Quais pedaços estão completos na memória agora.
    pub fn present(&self) -> Arc<RwLock<Vec<bool>>> {
        self.present.clone()
    }
}

impl StorageFactory for MemoryStorageFactory {
    type Storage = MemoryStorage;

    fn create(
        &self,
        _shared: &ManagedTorrentShared,
        metadata: &TorrentMetadata,
    ) -> anyhow::Result<MemoryStorage> {
        let lengths = *metadata.lengths();
        *self.present.write() = vec![false; lengths.total_pieces() as usize];
        Ok(MemoryStorage::new(
            lengths,
            metadata.file_infos.clone(),
            self.shared.clone(),
            self.present.clone(),
        ))
    }

    fn clone_box(&self) -> librqbit::storage::BoxStorageFactory {
        self.clone().boxed()
    }
}

struct Piece {
    bytes: Box<[u8]>,
    complete: bool,
    touched: u64,
}

struct Pieces {
    map: HashMap<u32, Piece>,
    tick: u64,
}

pub struct MemoryStorage {
    lengths: Lengths,
    file_infos: FileInfos,
    pieces: RwLock<Pieces>,
    shared: Arc<BufferShared>,
    present: Arc<RwLock<Vec<bool>>>,
}

impl MemoryStorage {
    fn new(
        lengths: Lengths,
        file_infos: FileInfos,
        shared: Arc<BufferShared>,
        present: Arc<RwLock<Vec<bool>>>,
    ) -> Self {
        Self {
            lengths,
            file_infos,
            pieces: RwLock::new(Pieces {
                map: HashMap::new(),
                tick: 0,
            }),
            shared,
            present,
        }
    }

    fn piece_index(&self, abs: u64) -> anyhow::Result<(ValidPieceIndex, usize)> {
        let pl = self.lengths.default_piece_length() as u64;
        let idx: u32 = (abs / pl).try_into()?;
        let idx = self
            .lengths
            .validate_piece_index(idx)
            .with_context(|| tr!("Posição fora do torrent.", "Offset outside the torrent.", "Posición fuera del torrent."))?;
        Ok((idx, (abs % pl) as usize))
    }

    /// Descarta pedaços completos até ficar abaixo do limite, sem mexer perto dos leitores.
    fn evict(&self) {
        let limit = self.shared.limit();
        if self.shared.used() <= limit {
            return;
        }
        let target = limit / 10 * 9;
        let pl = self.lengths.default_piece_length() as u64;
        let windows: Vec<(u64, u64)> = self
            .shared
            .readers
            .lock()
            .values()
            .map(|&pos| {
                let from = pos.saturating_sub(self.shared.protect_behind) / pl;
                let to = (pos + self.shared.protect_ahead) / pl;
                (from, to)
            })
            .collect();
        let protected = |idx: u32| {
            windows
                .iter()
                .any(|&(a, b)| (idx as u64) >= a && (idx as u64) <= b)
        };

        let mut g = self.pieces.write();
        let mut candidates: Vec<(u64, u32)> = g
            .map
            .iter()
            .filter(|(idx, p)| p.complete && !protected(**idx))
            .map(|(idx, p)| (p.touched, *idx))
            .collect();
        candidates.sort_unstable();
        let mut present = self.present.write();
        for (_, idx) in candidates {
            if self.shared.used() <= target {
                break;
            }
            if let Some(p) = g.map.remove(&idx) {
                self.shared
                    .used
                    .fetch_sub(p.bytes.len() as u64, Ordering::Relaxed);
                if let Some(slot) = present.get_mut(idx as usize) {
                    *slot = false;
                }
                tracing::debug!(piece = idx, "pedaço descartado do buffer");
            }
        }
    }
}

impl TorrentStorage for MemoryStorage {
    fn pread_exact(&self, file_id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        let fi = self.file_infos.get(file_id).with_context(|| tr!("Arquivo inválido.", "Invalid file.", "Archivo no válido."))?;
        let mut abs = fi.offset_in_torrent + offset;
        let mut done = 0;
        let mut g = self.pieces.write();
        g.tick += 1;
        let tick = g.tick;
        while done < buf.len() {
            let (idx, off) = self.piece_index(abs)?;
            let piece = g
                .map
                .get_mut(&idx.get())
                .ok_or_else(|| anyhow::anyhow!(PIECE_EVICTED))?;
            piece.touched = tick;
            let n = (piece.bytes.len() - off).min(buf.len() - done);
            buf[done..done + n].copy_from_slice(&piece.bytes[off..off + n]);
            done += n;
            abs += n as u64;
        }
        Ok(())
    }

    fn pwrite_all(&self, file_id: usize, offset: u64, buf: &[u8]) -> anyhow::Result<()> {
        let fi = self.file_infos.get(file_id).with_context(|| tr!("Arquivo inválido.", "Invalid file.", "Archivo no válido."))?;
        let mut abs = fi.offset_in_torrent + offset;
        let mut done = 0;
        let mut g = self.pieces.write();
        g.tick += 1;
        let tick = g.tick;
        while done < buf.len() {
            let (idx, off) = self.piece_index(abs)?;
            let len = self.lengths.piece_length(idx) as usize;
            let piece = g.map.entry(idx.get()).or_insert_with(|| {
                self.shared.used.fetch_add(len as u64, Ordering::Relaxed);
                Piece {
                    bytes: vec![0u8; len].into_boxed_slice(),
                    complete: false,
                    touched: tick,
                }
            });
            piece.touched = tick;
            let n = (len - off).min(buf.len() - done);
            piece.bytes[off..off + n].copy_from_slice(&buf[done..done + n]);
            done += n;
            abs += n as u64;
        }
        Ok(())
    }

    fn on_piece_completed(&self, piece_index: ValidPieceIndex) -> anyhow::Result<()> {
        {
            let mut g = self.pieces.write();
            if let Some(p) = g.map.get_mut(&piece_index.get()) {
                p.complete = true;
            }
        }
        if let Some(slot) = self.present.write().get_mut(piece_index.get_usize()) {
            *slot = true;
        }
        self.evict();
        Ok(())
    }

    fn remove_file(&self, _file_id: usize, _filename: &Path) -> anyhow::Result<()> {
        Ok(())
    }

    fn remove_directory_if_empty(&self, _path: &Path) -> anyhow::Result<()> {
        Ok(())
    }

    fn ensure_file_length(&self, _file_id: usize, _length: u64) -> anyhow::Result<()> {
        Ok(())
    }

    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        let pieces = std::mem::replace(
            &mut *self.pieces.write(),
            Pieces {
                map: HashMap::new(),
                tick: 0,
            },
        );
        Ok(Box::new(Self {
            lengths: self.lengths,
            file_infos: self.file_infos.clone(),
            pieces: RwLock::new(pieces),
            shared: self.shared.clone(),
            present: self.present.clone(),
        }))
    }

    fn init(
        &mut self,
        _shared: &ManagedTorrentShared,
        _metadata: &TorrentMetadata,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

impl Drop for MemoryStorage {
    fn drop(&mut self) {
        let freed: u64 = self
            .pieces
            .get_mut()
            .map
            .values()
            .map(|p| p.bytes.len() as u64)
            .sum();
        self.shared
            .used
            .fetch_sub(freed.min(self.shared.used()), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use librqbit::FileInfos;
    use librqbit_core::torrent_metainfo::FileDetailsAttrs;
    use std::path::PathBuf;

    const PL: u32 = 1024;

    fn storage(
        limit: u64,
        pieces: u32,
        readers: Arc<Mutex<HashMap<u64, u64>>>,
    ) -> (MemoryStorage, Arc<BufferShared>) {
        let total = PL as u64 * pieces as u64;
        let lengths = Lengths::new(total, PL).unwrap();
        let fi: FileInfos = vec![librqbit::file_info::FileInfo {
            relative_filename: PathBuf::from("video.mp4"),
            offset_in_torrent: 0,
            piece_range: 0..pieces,
            attrs: FileDetailsAttrs::default(),
            len: total,
        }]
        .into();
        // Janelas pequenas, na escala dos pedaços de 1 KB do teste.
        let shared = BufferShared::with_windows(limit, readers, 2 * PL as u64, PL as u64);
        let present = Arc::new(RwLock::new(vec![false; pieces as usize]));
        (
            MemoryStorage::new(lengths, fi, shared.clone(), present),
            shared,
        )
    }

    fn fill(s: &MemoryStorage, idx: u32) {
        let data = vec![idx as u8; PL as usize];
        s.pwrite_all(0, idx as u64 * PL as u64, &data).unwrap();
        s.on_piece_completed(s.lengths.validate_piece_index(idx).unwrap())
            .unwrap();
    }

    #[test]
    fn keeps_under_limit_and_evicts_oldest_behind_reader() {
        // Limite de 8 pedaços; o leitor está lá na frente, então o que ficou para trás pode sair.
        let readers = Arc::new(Mutex::new(HashMap::new()));
        let (s, shared) = storage(8 * PL as u64, 200, readers.clone());
        for i in 0..8 {
            fill(&s, i);
        }
        assert_eq!(shared.used(), 8 * PL as u64);
        readers.lock().insert(1, 199 * PL as u64);
        fill(&s, 8);
        assert!(
            shared.used() <= 8 * PL as u64,
            "voltou para baixo do limite: {}",
            shared.used()
        );
        // O pedaço 0 (mais antigo) saiu e a leitura dele falha com o erro de descarte.
        let mut buf = [0u8; 10];
        let err = s.pread_exact(0, 0, &mut buf).unwrap_err();
        assert!(err.to_string().contains(PIECE_EVICTED));
        // O pedaço mais novo continua lá.
        s.pread_exact(0, 8 * PL as u64, &mut buf).unwrap();
        assert_eq!(buf, [8u8; 10]);
    }

    #[test]
    fn never_evicts_incomplete_or_protected() {
        let readers = Arc::new(Mutex::new(HashMap::new()));
        let (s, shared) = storage(PL as u64, 10, readers.clone());
        // Leitor no pedaço 1: protege do pedaço 0 ao 3 (1 atrás, 2 à frente).
        readers.lock().insert(1, PL as u64);
        for i in 0..4 {
            fill(&s, i);
        }
        assert_eq!(
            shared.used(),
            4 * PL as u64,
            "acima do limite, mas nada pode sair"
        );
        fill(&s, 9);
        assert_eq!(
            shared.used(),
            4 * PL as u64,
            "o pedaço 9, fora da janela, foi o que saiu"
        );
        // Escrita parcial (pedaço incompleto) também nunca sai.
        let (s2, shared2) = storage(PL as u64, 10, Arc::new(Mutex::new(HashMap::new())));
        s2.pwrite_all(0, 0, &[1u8; 100]).unwrap();
        s2.pwrite_all(0, PL as u64, &[1u8; 100]).unwrap();
        assert_eq!(shared2.used(), 2 * PL as u64);
    }

    #[test]
    fn reads_and_writes_across_piece_boundary() {
        let (s, _) = storage(u64::MAX, 4, Arc::new(Mutex::new(HashMap::new())));
        let data: Vec<u8> = (0..(PL * 2) as usize).map(|i| (i % 251) as u8).collect();
        s.pwrite_all(0, 512, &data).unwrap();
        let mut back = vec![0u8; data.len()];
        s.pread_exact(0, 512, &mut back).unwrap();
        assert_eq!(back, data);
    }

    #[test]
    fn drop_releases_memory_count() {
        let shared;
        {
            let (s, sh) = storage(u64::MAX, 4, Arc::new(Mutex::new(HashMap::new())));
            fill(&s, 0);
            fill(&s, 1);
            shared = sh;
            assert_eq!(shared.used(), 2 * PL as u64);
        }
        assert_eq!(shared.used(), 0);
    }
}
