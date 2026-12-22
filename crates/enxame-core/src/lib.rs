//! Motor do Enxamecast.
//!
//! - [`magnet`]: lê e valida links magnet.
//! - [`db`]: banco SQLite do app.
//! - [`library_io`]: exportar e importar bibliotecas.
//! - [`engine`]: torrent com buffer só em memória e servidor HTTP local do vídeo.
//! - [`subtitles`]: baixa os arquivos de legenda de um vídeo.
//! - [`artwork`]: pôster e imagem de fundo escolhidos pela pessoa, em AVIF.
//! - [`transcode`]: FFmpeg para tocar no `<video>` do app.

pub mod artwork;
pub mod db;
pub mod engine;
pub mod library_io;
pub mod magnet;
pub mod subcues;
pub mod subtitles;
pub mod transcode;
