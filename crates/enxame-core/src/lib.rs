//! Enxamecast's engine.
//!
//! - [`magnet`]: parses and validates magnet links.
//! - [`db`]: the app's SQLite database.
//! - [`library_io`]: library export and import.
//! - [`engine`]: torrent with a memory-only buffer and the video's local HTTP server.
//! - [`subtitles`]: downloads a video's subtitle files.
//! - [`artwork`]: poster and background image chosen by the user, in JPEG.
//! - [`transcode`]: FFmpeg for playing in the app's `<video>`.

pub mod artwork;
pub mod db;
pub mod engine;
pub mod library_io;
pub mod magnet;
pub mod subcues;
pub mod subtitles;
pub mod transcode;
