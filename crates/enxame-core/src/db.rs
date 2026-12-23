//! The app's SQLite database: known torrents, libraries, progress and settings.
//!
//! The same schema (`SCHEMA`) is used in exported library files, so an
//! exported file is an ordinary SQLite database that can be opened in
//! any tool.

use enxame_shared::tr;
use std::path::Path;

use anyhow::{bail, Context};
use enxame_shared::{
    is_video_name, Category, Library, LibraryItem, MediaMeta, RecentTorrent, Settings, TorrentFile, TorrentInfo,
    MAX_BUFFER_MB, MIN_BUFFER_MB,
};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};

use crate::magnet::is_valid_info_hash;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS torrents (
    info_hash      TEXT PRIMARY KEY,
    name           TEXT NOT NULL,
    magnet         TEXT NOT NULL,
    total_size     INTEGER NOT NULL DEFAULT 0,
    torrent_file   BLOB,
    added_at       TEXT NOT NULL DEFAULT (datetime('now')),
    last_opened_at TEXT
);
CREATE TABLE IF NOT EXISTS torrent_files (
    info_hash  TEXT NOT NULL REFERENCES torrents(info_hash) ON DELETE CASCADE,
    file_index INTEGER NOT NULL,
    path       TEXT NOT NULL,
    name       TEXT NOT NULL,
    size       INTEGER NOT NULL,
    is_video   INTEGER NOT NULL,
    PRIMARY KEY (info_hash, file_index)
);
CREATE TABLE IF NOT EXISTS libraries (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
    cover       BLOB
);
CREATE TABLE IF NOT EXISTS library_items (
    id         INTEGER PRIMARY KEY,
    library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
    info_hash  TEXT NOT NULL REFERENCES torrents(info_hash),
    file_index INTEGER NOT NULL,
    title      TEXT NOT NULL,
    notes      TEXT NOT NULL DEFAULT '',
    added_at   TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (library_id, info_hash, file_index)
);
CREATE INDEX IF NOT EXISTS idx_library_items_library ON library_items(library_id);
"#;

/// Tables that exist only in the app's database (they do not go into exported files).
const LOCAL_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS playback (
    info_hash    TEXT NOT NULL,
    file_index   INTEGER NOT NULL,
    position_sec REAL NOT NULL,
    duration_sec REAL NOT NULL,
    updated_at   TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (info_hash, file_index)
);
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

/// Title, description and images the user fills in. Also goes into exported files.
pub const MEDIA_META_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS media_meta (
    info_hash  TEXT NOT NULL,
    file_index INTEGER NOT NULL,
    title      TEXT NOT NULL DEFAULT '',
    overview   TEXT NOT NULL DEFAULT '',
    poster     BLOB,
    backdrop   BLOB,
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (info_hash, file_index)
);
"#;

/// Categories the user creates and assigns to videos. Also go into exported files.
///
/// They are tied to the video (`info_hash` + `file_index`), like `media_meta`: the same video
/// has the same categories in any library.
pub const CATEGORIES_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS categories (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    -- Lowercase name (from Rust, which handles accents; SQLite's NOCASE only handles ASCII).
    name_key   TEXT NOT NULL UNIQUE,
    color      TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE IF NOT EXISTS media_categories (
    info_hash   TEXT NOT NULL,
    file_index  INTEGER NOT NULL,
    category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    PRIMARY KEY (info_hash, file_index, category_id)
);
CREATE INDEX IF NOT EXISTS idx_media_categories_category ON media_categories(category_id);
"#;

/// Maximum number of categories (in the app and in an imported file).
pub const MAX_CATEGORIES: usize = 1000;

const SCHEMA_VERSION: i64 = 2;

pub struct Db {
    conn: Mutex<Connection>,
}

/// Torrent stored in the database, with the .torrent file cached (opens without refetching metadata).
pub struct StoredTorrent {
    pub info: TorrentInfo,
    pub torrent_file: Option<Vec<u8>>,
}

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| tr!("Não consegui abrir o banco em {}", "Could not open the database at {}", "No se pudo abrir la base de datos en {}", path.display()))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> anyhow::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> anyhow::Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        conn.execute_batch(SCHEMA)?;
        // Old versions stored metadata fetched from the internet (TMDB, Wikidata).
        // It was only a cache: the table starts over, now with what the user fills in.
        let old_meta = conn
            .prepare("SELECT 1 FROM pragma_table_info('media_meta') WHERE name = 'kind'")?
            .exists([])?;
        if old_meta {
            conn.execute_batch("DROP TABLE media_meta")?;
        }
        // Version 2: library cover.
        if !column_exists(&conn, "libraries", "cover")? {
            conn.execute_batch("ALTER TABLE libraries ADD COLUMN cover BLOB")?;
        }
        conn.execute_batch(LOCAL_SCHEMA)?;
        conn.execute_batch(MEDIA_META_SCHEMA)?;
        conn.execute_batch(CATEGORIES_SCHEMA)?;
        conn.execute("DELETE FROM settings WHERE key = 'tmdb_key'", [])?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Direct access to the connection (used by export/import).
    pub fn with_conn<R>(&self, f: impl FnOnce(&mut Connection) -> R) -> R {
        f(&mut self.conn.lock())
    }

    // ---------- torrents ----------

    pub fn upsert_torrent(
        &self,
        info: &TorrentInfo,
        torrent_file: Option<&[u8]>,
    ) -> anyhow::Result<()> {
        self.with_conn(|c| upsert_torrent_in(c, info, torrent_file))
    }

    pub fn touch_torrent(&self, info_hash: &str) -> anyhow::Result<()> {
        self.with_conn(|c| {
            c.execute(
                "UPDATE torrents SET last_opened_at = datetime('now') WHERE info_hash = ?1",
                [info_hash],
            )?;
            Ok(())
        })
    }

    pub fn get_torrent(&self, info_hash: &str) -> anyhow::Result<Option<StoredTorrent>> {
        self.with_conn(|c| get_torrent_in(c, info_hash))
    }

    pub fn recent_torrents(&self, limit: usize) -> anyhow::Result<Vec<RecentTorrent>> {
        self.with_conn(|c| {
            let mut st = c.prepare(
                "SELECT t.info_hash, t.name, t.total_size, t.last_opened_at,
                        (SELECT count(*) FROM torrent_files f WHERE f.info_hash = t.info_hash AND f.is_video = 1)
                 FROM torrents t
                 WHERE t.last_opened_at IS NOT NULL
                 ORDER BY t.last_opened_at DESC LIMIT ?1",
            )?;
            let rows = st.query_map([limit as i64], |r| {
                Ok(RecentTorrent {
                    info_hash: r.get(0)?,
                    name: r.get(1)?,
                    total_size: r.get::<_, i64>(2)? as u64,
                    last_opened_at: r.get(3)?,
                    video_count: r.get::<_, i64>(4)? as usize,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    /// Removes the torrent from recents. If it is not in any library, deletes it for good.
    pub fn forget_torrent(&self, info_hash: &str) -> anyhow::Result<()> {
        self.with_conn(|c| {
            let tx = c.transaction()?;
            let used: i64 = tx.query_row(
                "SELECT count(*) FROM library_items WHERE info_hash = ?1",
                [info_hash],
                |r| r.get(0),
            )?;
            if used == 0 {
                tx.execute("DELETE FROM playback WHERE info_hash = ?1", [info_hash])?;
                tx.execute("DELETE FROM media_meta WHERE info_hash = ?1", [info_hash])?;
                tx.execute("DELETE FROM media_categories WHERE info_hash = ?1", [info_hash])?;
                tx.execute("DELETE FROM torrents WHERE info_hash = ?1", [info_hash])?;
            } else {
                tx.execute(
                    "UPDATE torrents SET last_opened_at = NULL WHERE info_hash = ?1",
                    [info_hash],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    // ---------- libraries ----------

    pub fn list_libraries(&self) -> anyhow::Result<Vec<Library>> {
        self.with_conn(|c| {
            let mut st = c.prepare(
                "SELECT l.id, l.name, l.description, l.created_at, l.updated_at,
                        (SELECT count(*) FROM library_items i WHERE i.library_id = l.id),
                        l.cover IS NOT NULL
                 FROM libraries l ORDER BY l.name COLLATE NOCASE",
            )?;
            let rows = st.query_map([], library_from_row)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    pub fn get_library(&self, id: i64) -> anyhow::Result<Option<Library>> {
        self.with_conn(|c| get_library_in(c, id))
    }

    pub fn create_library(&self, name: &str, description: &str) -> anyhow::Result<Library> {
        let name = clean_name(name)?;
        self.with_conn(|c| {
            c.execute(
                "INSERT INTO libraries (name, description) VALUES (?1, ?2)",
                params![name, description.trim()],
            )?;
            let id = c.last_insert_rowid();
            get_library_in(c, id)?.with_context(|| tr!("Biblioteca não encontrada.", "Library not found.", "Biblioteca no encontrada."))
        })
    }

    pub fn update_library(
        &self,
        id: i64,
        name: &str,
        description: &str,
    ) -> anyhow::Result<Library> {
        let name = clean_name(name)?;
        self.with_conn(|c| {
            let n = c.execute(
                "UPDATE libraries SET name = ?2, description = ?3, updated_at = datetime('now') WHERE id = ?1",
                params![id, name, description.trim()],
            )?;
            if n == 0 {
                bail!(tr!("Biblioteca não encontrada.", "Library not found.", "Biblioteca no encontrada."));
            }
            get_library_in(c, id)?.with_context(|| tr!("Biblioteca não encontrada.", "Library not found.", "Biblioteca no encontrada."))
        })
    }

    pub fn delete_library(&self, id: i64) -> anyhow::Result<()> {
        self.with_conn(|c| {
            c.execute("DELETE FROM libraries WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    pub fn library_items(&self, library_id: i64) -> anyhow::Result<Vec<LibraryItem>> {
        self.with_conn(|c| {
            let mut st = c.prepare(
                "SELECT i.id, i.library_id, i.info_hash, i.file_index, i.title, i.notes, i.added_at,
                        coalesce(f.size, 0), t.name,
                        (SELECT group_concat(mc.category_id) FROM media_categories mc
                         WHERE mc.info_hash = i.info_hash AND mc.file_index = i.file_index)
                 FROM library_items i
                 JOIN torrents t ON t.info_hash = i.info_hash
                 LEFT JOIN torrent_files f ON f.info_hash = i.info_hash AND f.file_index = i.file_index
                 WHERE i.library_id = ?1
                 ORDER BY i.title COLLATE NOCASE",
            )?;
            let rows = st.query_map([library_id], |r| {
                Ok(LibraryItem {
                    id: r.get(0)?,
                    library_id: r.get(1)?,
                    info_hash: r.get(2)?,
                    file_index: r.get::<_, i64>(3)? as usize,
                    title: r.get(4)?,
                    notes: r.get(5)?,
                    added_at: r.get(6)?,
                    size: r.get::<_, i64>(7)? as u64,
                    torrent_name: r.get(8)?,
                    category_ids: parse_id_list(r.get::<_, Option<String>>(9)?.as_deref()),
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    /// Adds a torrent's video to the library. Returns `false` if it was already there.
    pub fn add_library_item(
        &self,
        library_id: i64,
        info_hash: &str,
        file_index: usize,
        title: &str,
    ) -> anyhow::Result<bool> {
        self.with_conn(|c| {
            let exists: Option<i64> = c
                .query_row(
                    "SELECT 1 FROM torrent_files WHERE info_hash = ?1 AND file_index = ?2",
                    params![info_hash, file_index as i64],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_none() {
                bail!(tr!("Esse vídeo não está no banco. Abra o link magnet antes.", "This video is not in the database. Open the magnet link first.", "Este video no está en la base de datos. Abre el enlace magnet primero."));
            }
            let n = c.execute(
                "INSERT OR IGNORE INTO library_items (library_id, info_hash, file_index, title)
                 VALUES (?1, ?2, ?3, ?4)",
                params![library_id, info_hash, file_index as i64, title.trim()],
            )?;
            c.execute(
                "UPDATE libraries SET updated_at = datetime('now') WHERE id = ?1",
                [library_id],
            )?;
            Ok(n > 0)
        })
    }

    pub fn update_library_item(
        &self,
        item_id: i64,
        title: &str,
        notes: &str,
    ) -> anyhow::Result<()> {
        let title = clean_name(title)?;
        self.with_conn(|c| {
            c.execute(
                "UPDATE library_items SET title = ?2, notes = ?3 WHERE id = ?1",
                params![item_id, title, notes.trim()],
            )?;
            Ok(())
        })
    }

    pub fn remove_library_item(&self, item_id: i64) -> anyhow::Result<()> {
        self.with_conn(|c| {
            c.execute("DELETE FROM library_items WHERE id = ?1", [item_id])?;
            Ok(())
        })
    }

    /// Stores (or deletes, with `None`) the library cover, already converted with `artwork::to_jpeg`.
    pub fn set_library_cover(&self, id: i64, jpeg: Option<&[u8]>) -> anyhow::Result<()> {
        self.with_conn(|c| {
            let n = c.execute(
                "UPDATE libraries SET cover = ?2, updated_at = datetime('now') WHERE id = ?1",
                params![id, jpeg],
            )?;
            if n == 0 {
                bail!(tr!("Biblioteca não encontrada.", "Library not found.", "Biblioteca no encontrada."));
            }
            Ok(())
        })
    }

    /// Library cover, as stored.
    pub fn library_cover(&self, id: i64) -> anyhow::Result<Option<Vec<u8>>> {
        self.with_conn(|c| {
            Ok(c.query_row("SELECT cover FROM libraries WHERE id = ?1", [id], |r| {
                r.get::<_, Option<Vec<u8>>>(0)
            })
            .optional()?
            .flatten())
        })
    }

    // ---------- categories ----------

    pub fn list_categories(&self) -> anyhow::Result<Vec<Category>> {
        self.with_conn(|c| {
            let mut st = c.prepare(
                "SELECT k.id, k.name, k.color,
                        (SELECT count(*) FROM media_categories m WHERE m.category_id = k.id)
                 FROM categories k ORDER BY k.name_key",
            )?;
            let rows = st.query_map([], category_from_row)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    /// Creates a category. If one with the same name already exists (ignoring
    /// case), returns the existing one.
    pub fn create_category(&self, name: &str, color: &str) -> anyhow::Result<Category> {
        let name = clean_category_name(name)?;
        let color = clean_color(color)?;
        self.with_conn(|c| {
            if let Some(id) = category_id_by_name(c, &name)? {
                return get_category_in(c, id);
            }
            let count: i64 = c.query_row("SELECT count(*) FROM categories", [], |r| r.get(0))?;
            if count as usize >= MAX_CATEGORIES {
                bail!(tr!(
                    "Limite de {MAX_CATEGORIES} categorias atingido.",
                    "Limit of {MAX_CATEGORIES} categories reached.",
                    "Se alcanzó el límite de {MAX_CATEGORIES} categorías."
                ));
            }
            c.execute(
                "INSERT INTO categories (name, name_key, color) VALUES (?1, ?2, ?3)",
                params![name, category_key(&name), color],
            )?;
            get_category_in(c, c.last_insert_rowid())
        })
    }

    pub fn update_category(&self, id: i64, name: &str, color: &str) -> anyhow::Result<Category> {
        let name = clean_category_name(name)?;
        let color = clean_color(color)?;
        self.with_conn(|c| {
            if category_id_by_name(c, &name)?.is_some_and(|other| other != id) {
                bail!(tr!(
                    "Já existe uma categoria com esse nome.",
                    "A category with this name already exists.",
                    "Ya existe una categoría con ese nombre."
                ));
            }
            let n = c.execute(
                "UPDATE categories SET name = ?2, name_key = ?3, color = ?4 WHERE id = ?1",
                params![id, name, category_key(&name), color],
            )?;
            if n == 0 {
                bail!(tr!("Categoria não encontrada.", "Category not found.", "Categoría no encontrada."));
            }
            get_category_in(c, id)
        })
    }

    /// Deletes the category and removes it from all videos (the videos stay).
    pub fn delete_category(&self, id: i64) -> anyhow::Result<()> {
        self.with_conn(|c| {
            c.execute("DELETE FROM categories WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    /// Ids of a video's categories.
    pub fn media_categories(&self, info_hash: &str, file_index: usize) -> anyhow::Result<Vec<i64>> {
        self.with_conn(|c| {
            let mut st = c.prepare(
                "SELECT category_id FROM media_categories
                 WHERE info_hash = ?1 AND file_index = ?2 ORDER BY category_id",
            )?;
            let rows = st.query_map(params![info_hash, file_index as i64], |r| r.get(0))?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    /// Replaces a video's categories with those in the list (an empty list removes them all).
    pub fn set_media_categories(
        &self,
        info_hash: &str,
        file_index: usize,
        category_ids: &[i64],
    ) -> anyhow::Result<()> {
        self.with_conn(|c| {
            let tx = c.transaction()?;
            tx.execute(
                "DELETE FROM media_categories WHERE info_hash = ?1 AND file_index = ?2",
                params![info_hash, file_index as i64],
            )?;
            for id in category_ids {
                let exists = tx
                    .prepare_cached("SELECT 1 FROM categories WHERE id = ?1")?
                    .exists([id])?;
                if !exists {
                    bail!(tr!("Categoria não encontrada.", "Category not found.", "Categoría no encontrada."));
                }
                tx.execute(
                    "INSERT OR IGNORE INTO media_categories (info_hash, file_index, category_id) VALUES (?1, ?2, ?3)",
                    params![info_hash, file_index as i64, id],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    // ---------- progress ----------

    pub fn save_playback(
        &self,
        info_hash: &str,
        file_index: usize,
        position: f64,
        duration: f64,
    ) -> anyhow::Result<()> {
        if !position.is_finite() || !duration.is_finite() {
            return Ok(());
        }
        self.with_conn(|c| {
            c.execute(
                "INSERT INTO playback (info_hash, file_index, position_sec, duration_sec, updated_at)
                 VALUES (?1, ?2, ?3, ?4, datetime('now'))
                 ON CONFLICT (info_hash, file_index) DO UPDATE SET
                   position_sec = excluded.position_sec,
                   duration_sec = excluded.duration_sec,
                   updated_at = excluded.updated_at",
                params![info_hash, file_index as i64, position, duration],
            )?;
            Ok(())
        })
    }

    /// Position to resume from, if it makes sense (past the start and not at the end).
    pub fn resume_position(
        &self,
        info_hash: &str,
        file_index: usize,
    ) -> anyhow::Result<Option<f64>> {
        self.with_conn(|c| {
            let row: Option<(f64, f64)> = c
                .query_row(
                    "SELECT position_sec, duration_sec FROM playback WHERE info_hash = ?1 AND file_index = ?2",
                    params![info_hash, file_index as i64],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            Ok(row.and_then(|(pos, dur)| (pos > 15.0 && (dur <= 0.0 || pos < dur - 30.0)).then_some(pos)))
        })
    }

    // ---------- video information (filled in by the user) ----------

    /// Title, description and poster of a torrent's videos that have any information.
    pub fn media_meta_for(&self, info_hash: &str) -> anyhow::Result<Vec<MediaMeta>> {
        self.with_conn(|c| {
            let mut st = c.prepare(
                "SELECT info_hash, file_index, title, overview, poster, backdrop IS NOT NULL
                 FROM media_meta WHERE info_hash = ?1 ORDER BY file_index",
            )?;
            let rows = st.query_map([info_hash], meta_from_row)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
    }

    pub fn media_meta_one(&self, info_hash: &str, file_index: usize) -> anyhow::Result<Option<MediaMeta>> {
        self.with_conn(|c| {
            Ok(c.query_row(
                "SELECT info_hash, file_index, title, overview, poster, backdrop IS NOT NULL
                 FROM media_meta WHERE info_hash = ?1 AND file_index = ?2",
                params![info_hash, file_index as i64],
                meta_from_row,
            )
            .optional()?)
        })
    }

    /// Stores title and description (without touching the images).
    pub fn save_media_text(
        &self,
        info_hash: &str,
        file_index: usize,
        title: &str,
        overview: &str,
    ) -> anyhow::Result<()> {
        let title: String = title.trim().chars().take(300).collect();
        let overview: String = overview.trim().chars().take(5000).collect();
        self.with_conn(|c| {
            c.execute(
                "INSERT INTO media_meta (info_hash, file_index, title, overview, updated_at)
                 VALUES (?1, ?2, ?3, ?4, datetime('now'))
                 ON CONFLICT (info_hash, file_index) DO UPDATE SET
                   title = excluded.title, overview = excluded.overview, updated_at = excluded.updated_at",
                params![info_hash, file_index as i64, title, overview],
            )?;
            prune_meta(c, info_hash, file_index)
        })
    }

    /// Stores (or deletes, with `None`) the poster or background image, already converted.
    pub fn set_media_image(
        &self,
        info_hash: &str,
        file_index: usize,
        kind: crate::artwork::ArtKind,
        avif: Option<&[u8]>,
    ) -> anyhow::Result<()> {
        let col = art_column(kind);
        self.with_conn(|c| {
            c.execute(
                &format!(
                    "INSERT INTO media_meta (info_hash, file_index, {col}, updated_at)
                     VALUES (?1, ?2, ?3, datetime('now'))
                     ON CONFLICT (info_hash, file_index) DO UPDATE SET
                       {col} = excluded.{col}, updated_at = excluded.updated_at"
                ),
                params![info_hash, file_index as i64, avif],
            )?;
            prune_meta(c, info_hash, file_index)
        })
    }

    /// Poster or background image, as stored.
    pub fn media_image(
        &self,
        info_hash: &str,
        file_index: usize,
        kind: crate::artwork::ArtKind,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        let col = art_column(kind);
        self.with_conn(|c| {
            Ok(c.query_row(
                &format!("SELECT {col} FROM media_meta WHERE info_hash = ?1 AND file_index = ?2"),
                params![info_hash, file_index as i64],
                |r| r.get::<_, Option<Vec<u8>>>(0),
            )
            .optional()?
            .flatten())
        })
    }

    /// Images still in AVIF.
    pub fn avif_images(&self) -> anyhow::Result<Vec<(String, usize, crate::artwork::ArtKind)>> {
        use crate::artwork::ArtKind;
        self.with_conn(|c| {
            let mut found = Vec::new();
            for kind in [ArtKind::Poster, ArtKind::Backdrop] {
                let col = art_column(kind);
                let mut st = c.prepare(&format!(
                    "SELECT info_hash, file_index FROM media_meta WHERE substr({col}, 5, 8) = CAST('ftypavif' AS BLOB)"
                ))?;
                let rows = st.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize, kind)))?;
                for row in rows {
                    found.push(row?);
                }
            }
            Ok(found)
        })
    }

    // ---------- terms of use ----------

    /// `true` if the user has already accepted the current version of the terms.
    pub fn terms_accepted(&self) -> anyhow::Result<bool> {
        self.with_conn(|c| {
            let v: Option<String> = c
                .query_row(
                    "SELECT value FROM settings WHERE key = 'terms_version'",
                    [],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(v.and_then(|v| v.parse::<i64>().ok())
                .is_some_and(|v| v >= enxame_shared::TERMS_VERSION))
        })
    }

    pub fn accept_terms(&self) -> anyhow::Result<()> {
        self.with_conn(|c| {
            c.execute(
                "INSERT INTO settings (key, value) VALUES ('terms_version', ?1)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                [enxame_shared::TERMS_VERSION.to_string()],
            )?;
            c.execute(
                "INSERT INTO settings (key, value) VALUES ('terms_accepted_at', datetime('now'))
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                [],
            )?;
            Ok(())
        })
    }

    // ---------- settings ----------

    pub fn settings(&self) -> anyhow::Result<Settings> {
        self.with_conn(|c| {
            let mut s = Settings::default();
            let mut st = c.prepare("SELECT key, value FROM settings")?;
            let rows =
                st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (k, v) = row?;
                match k.as_str() {
                    "buffer_mb" => {
                        if let Ok(n) = v.parse::<u64>() {
                            s.buffer_mb = n.clamp(MIN_BUFFER_MB, MAX_BUFFER_MB);
                        }
                    }
                    "share_while_watching" => s.share_while_watching = v != "0",
                    "upload_limit_kbps" => {
                        if let Ok(n) = v.parse::<u32>() {
                            s.upload_limit_kbps = normalize_upload_limit(n);
                        }
                    }
                    _ => {}
                }
            }
            Ok(s)
        })
    }

    pub fn save_settings(&self, s: &Settings) -> anyhow::Result<Settings> {
        let buffer = s.buffer_mb.clamp(MIN_BUFFER_MB, MAX_BUFFER_MB);
        self.with_conn(|c| {
            let tx = c.transaction()?;
            for (k, v) in [
                ("buffer_mb", buffer.to_string()),
                (
                    "share_while_watching",
                    u8::from(s.share_while_watching).to_string(),
                ),
                (
                    "upload_limit_kbps",
                    normalize_upload_limit(s.upload_limit_kbps).to_string(),
                ),
            ] {
                tx.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                    params![k, v],
                )?;
            }
            tx.commit()?;
            Ok::<_, anyhow::Error>(())
        })?;
        self.settings()
    }
}

fn art_column(kind: crate::artwork::ArtKind) -> &'static str {
    match kind {
        crate::artwork::ArtKind::Poster => "poster",
        crate::artwork::ArtKind::Backdrop => "backdrop",
    }
}

/// `data:` URL of a stored image (JPEG, or an old AVIF that could not be converted).
pub fn image_data_url(bytes: &[u8]) -> String {
    use base64::Engine;
    let mime = if crate::artwork::is_avif(bytes) { "avif" } else { "jpeg" };
    format!(
        "data:image/{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn meta_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MediaMeta> {
    Ok(MediaMeta {
        info_hash: r.get(0)?,
        file_index: r.get::<_, i64>(1)? as usize,
        title: r.get(2)?,
        overview: r.get(3)?,
        poster: r.get::<_, Option<Vec<u8>>>(4)?.map(|b| image_data_url(&b)),
        has_backdrop: r.get(5)?,
    })
}

/// A row with nothing filled in does not need to exist.
fn prune_meta(c: &Connection, info_hash: &str, file_index: usize) -> anyhow::Result<()> {
    c.execute(
        "DELETE FROM media_meta WHERE info_hash = ?1 AND file_index = ?2
           AND title = '' AND overview = '' AND poster IS NULL AND backdrop IS NULL",
        params![info_hash, file_index as i64],
    )?;
    Ok(())
}

pub(crate) fn column_exists(c: &Connection, table: &str, column: &str) -> anyhow::Result<bool> {
    Ok(c
        .prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2")?
        .exists([table, column])?)
}

/// Comma-separated list of ids (output of `group_concat`).
fn parse_id_list(s: Option<&str>) -> Vec<i64> {
    let mut ids: Vec<i64> = s
        .unwrap_or_default()
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    ids.sort_unstable();
    ids
}

/// Category name: no line breaks or control characters, up to 60 characters.
pub(crate) fn clean_category_name(name: &str) -> anyhow::Result<String> {
    let n: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(60)
        .collect();
    if n.is_empty() {
        bail!(tr!("O nome não pode ficar vazio.", "The name cannot be empty.", "El nombre no puede quedar vacío."));
    }
    Ok(n)
}

/// `#rrggbb` color (stored in lowercase) or empty.
pub(crate) fn clean_color(color: &str) -> anyhow::Result<String> {
    let c = color.trim();
    if c.is_empty() {
        return Ok(String::new());
    }
    let ok = c.len() == 7
        && c.starts_with('#')
        && c[1..].chars().all(|ch| ch.is_ascii_hexdigit());
    if !ok {
        bail!(tr!(
            "Cor inválida (use o formato #rrggbb).",
            "Invalid color (use the #rrggbb format).",
            "Color no válido (usa el formato #rrggbb)."
        ));
    }
    Ok(c.to_ascii_lowercase())
}

/// Key used to compare category names ignoring case.
pub(crate) fn category_key(name: &str) -> String {
    name.to_lowercase()
}

pub(crate) fn category_id_by_name(c: &Connection, name: &str) -> anyhow::Result<Option<i64>> {
    Ok(c.query_row(
        "SELECT id FROM categories WHERE name_key = ?1",
        [category_key(name)],
        |r| r.get(0),
    )
    .optional()?)
}

fn category_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Category> {
    Ok(Category {
        id: r.get(0)?,
        name: r.get(1)?,
        color: r.get(2)?,
        item_count: r.get(3)?,
    })
}

fn get_category_in(c: &Connection, id: i64) -> anyhow::Result<Category> {
    c.query_row(
        "SELECT k.id, k.name, k.color,
                (SELECT count(*) FROM media_categories m WHERE m.category_id = k.id)
         FROM categories k WHERE k.id = ?1",
        [id],
        category_from_row,
    )
    .optional()?
    .with_context(|| tr!("Categoria não encontrada.", "Category not found.", "Categoría no encontrada."))
}

fn clean_name(name: &str) -> anyhow::Result<String> {
    let n = name.trim();
    if n.is_empty() {
        bail!(tr!("O nome não pode ficar vazio.", "The name cannot be empty.", "El nombre no puede quedar vacío."));
    }
    Ok(n.chars().take(200).collect())
}

fn library_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Library> {
    Ok(Library {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        created_at: r.get(3)?,
        updated_at: r.get(4)?,
        item_count: r.get(5)?,
        has_cover: r.get(6)?,
    })
}

pub(crate) fn get_library_in(c: &Connection, id: i64) -> anyhow::Result<Option<Library>> {
    Ok(c.query_row(
        "SELECT l.id, l.name, l.description, l.created_at, l.updated_at,
                (SELECT count(*) FROM library_items i WHERE i.library_id = l.id),
                l.cover IS NOT NULL
         FROM libraries l WHERE l.id = ?1",
        [id],
        library_from_row,
    )
    .optional()?)
}

pub(crate) fn upsert_torrent_in(
    c: &mut Connection,
    info: &TorrentInfo,
    torrent_file: Option<&[u8]>,
) -> anyhow::Result<()> {
    if !is_valid_info_hash(&info.info_hash) {
        bail!(tr!("Info hash inválido.", "Invalid info hash.", "Info hash no válido."));
    }
    let tx = c.transaction()?;
    tx.execute(
        "INSERT INTO torrents (info_hash, name, magnet, total_size, torrent_file)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (info_hash) DO UPDATE SET
           name = excluded.name,
           magnet = excluded.magnet,
           total_size = excluded.total_size,
           torrent_file = coalesce(excluded.torrent_file, torrents.torrent_file)",
        params![
            info.info_hash,
            info.name,
            info.magnet,
            info.total_size as i64,
            torrent_file
        ],
    )?;
    if !info.files.is_empty() {
        tx.execute(
            "DELETE FROM torrent_files WHERE info_hash = ?1",
            [&info.info_hash],
        )?;
        let mut st = tx.prepare(
            "INSERT INTO torrent_files (info_hash, file_index, path, name, size, is_video)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for f in &info.files {
            st.execute(params![
                info.info_hash,
                f.index as i64,
                f.path,
                f.name,
                f.size as i64,
                f.is_video as i64
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn get_torrent_in(
    c: &Connection,
    info_hash: &str,
) -> anyhow::Result<Option<StoredTorrent>> {
    let row: Option<(String, String, i64, Option<Vec<u8>>)> = c
        .query_row(
            "SELECT name, magnet, total_size, torrent_file FROM torrents WHERE info_hash = ?1",
            [info_hash],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((name, magnet, total_size, torrent_file)) = row else {
        return Ok(None);
    };
    let mut st = c.prepare(
        "SELECT file_index, path, name, size FROM torrent_files WHERE info_hash = ?1 ORDER BY file_index",
    )?;
    let files = st
        .query_map([info_hash], |r| {
            let name: String = r.get(2)?;
            Ok(TorrentFile {
                index: r.get::<_, i64>(0)? as usize,
                path: r.get(1)?,
                is_video: is_video_name(&name),
                name,
                size: r.get::<_, i64>(3)? as u64,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(StoredTorrent {
        info: TorrentInfo {
            info_hash: info_hash.to_string(),
            name,
            magnet,
            total_size: total_size as u64,
            files,
        },
        torrent_file,
    }))
}

/// 0 means "no limit"; any other value is kept between the accepted minimum and 1 Gbps.
fn normalize_upload_limit(kbps: u32) -> u32 {
    if kbps == 0 {
        0
    } else {
        kbps.clamp(enxame_shared::MIN_UPLOAD_LIMIT_KBPS, 1_000_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample_info(hash: &str) -> TorrentInfo {
        TorrentInfo {
            info_hash: hash.to_string(),
            name: "Sintel".into(),
            magnet: format!("magnet:?xt=urn:btih:{hash}"),
            total_size: 300,
            files: vec![
                TorrentFile {
                    index: 0,
                    path: "Sintel/Sintel.mp4".into(),
                    name: "Sintel.mp4".into(),
                    size: 200,
                    is_video: true,
                },
                TorrentFile {
                    index: 1,
                    path: "Sintel/Sintel.en.srt".into(),
                    name: "Sintel.en.srt".into(),
                    size: 100,
                    is_video: false,
                },
            ],
        }
    }

    const H: &str = "08ada5a7a6183aae1e09d831df6748d566095a10";

    #[test]
    fn torrent_roundtrip_and_recent() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_torrent(&sample_info(H), Some(b"d4:infoe"))
            .unwrap();
        assert!(db.recent_torrents(10).unwrap().is_empty());
        db.touch_torrent(H).unwrap();
        let recent = db.recent_torrents(10).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].video_count, 1);
        let t = db.get_torrent(H).unwrap().unwrap();
        assert_eq!(t.info, sample_info(H));
        assert_eq!(t.torrent_file.as_deref(), Some(&b"d4:infoe"[..]));
        // Updating without a .torrent file keeps what was cached.
        db.upsert_torrent(&sample_info(H), None).unwrap();
        assert!(db.get_torrent(H).unwrap().unwrap().torrent_file.is_some());
    }

    #[test]
    fn libraries_and_items() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_torrent(&sample_info(H), None).unwrap();
        let lib = db.create_library("  Filmes livres ", "Blender").unwrap();
        assert_eq!(lib.name, "Filmes livres");
        assert!(db.add_library_item(lib.id, H, 0, "Sintel").unwrap());
        assert!(
            !db.add_library_item(lib.id, H, 0, "Sintel").unwrap(),
            "duplicado é ignorado"
        );
        assert!(
            db.add_library_item(lib.id, H, 9, "x").is_err(),
            "arquivo inexistente"
        );
        let items = db.library_items(lib.id).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].size, 200);
        assert_eq!(db.list_libraries().unwrap()[0].item_count, 1);

        // Forgetting a torrent that is in a library only removes it from recents.
        db.touch_torrent(H).unwrap();
        db.forget_torrent(H).unwrap();
        assert!(db.get_torrent(H).unwrap().is_some());
        assert!(db.recent_torrents(5).unwrap().is_empty());

        db.update_library_item(items[0].id, "Sintel (2010)", "curta")
            .unwrap();
        assert_eq!(db.library_items(lib.id).unwrap()[0].title, "Sintel (2010)");
        db.delete_library(lib.id).unwrap();
        assert!(db.list_libraries().unwrap().is_empty());
        db.forget_torrent(H).unwrap();
        assert!(db.get_torrent(H).unwrap().is_none());
    }

    #[test]
    fn categories() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_torrent(&sample_info(H), None).unwrap();
        let lib = db.create_library("Filmes", "").unwrap();
        db.add_library_item(lib.id, H, 0, "Sintel").unwrap();

        let doc = db.create_category("  Documentário\n ", "#AABBCC").unwrap();
        assert_eq!((doc.name.as_str(), doc.color.as_str()), ("Documentário", "#aabbcc"));
        // The same name ignoring case returns the same category.
        assert_eq!(db.create_category("DOCUMENTÁRIO", "").unwrap().id, doc.id);
        assert!(db.create_category(" ", "").is_err());
        assert!(db.create_category("x", "red").is_err());
        let anim = db.create_category("Animação", "").unwrap();
        assert!(db.update_category(anim.id, "documentário", "").is_err(), "nome repetido");
        let anim = db.update_category(anim.id, "Animação 3D", "#00ff00").unwrap();
        assert_eq!(anim.name, "Animação 3D");

        db.set_media_categories(H, 0, &[anim.id, doc.id]).unwrap();
        assert!(db.set_media_categories(H, 0, &[999]).is_err());
        let mut ids = vec![anim.id, doc.id];
        ids.sort();
        assert_eq!(db.media_categories(H, 0).unwrap(), ids, "erro não apaga o que estava");
        assert_eq!(db.library_items(lib.id).unwrap()[0].category_ids, ids);
        let list = db.list_categories().unwrap();
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|c| c.item_count == 1));

        // Deleting the category removes it from the videos, but the video stays.
        db.delete_category(doc.id).unwrap();
        assert_eq!(db.media_categories(H, 0).unwrap(), vec![anim.id]);
        db.set_media_categories(H, 0, &[]).unwrap();
        assert!(db.library_items(lib.id).unwrap()[0].category_ids.is_empty());

        // Forgetting a torrent outside the libraries deletes its categories.
        db.set_media_categories(H, 0, &[anim.id]).unwrap();
        db.delete_library(lib.id).unwrap();
        db.forget_torrent(H).unwrap();
        assert!(db.media_categories(H, 0).unwrap().is_empty());
        assert_eq!(db.list_categories().unwrap()[0].item_count, 0);
    }

    #[test]
    fn library_cover() {
        let db = Db::open_in_memory().unwrap();
        let lib = db.create_library("Filmes", "").unwrap();
        assert!(!lib.has_cover);
        db.set_library_cover(lib.id, Some(b"jpeg")).unwrap();
        assert!(db.get_library(lib.id).unwrap().unwrap().has_cover);
        assert!(db.list_libraries().unwrap()[0].has_cover);
        assert_eq!(db.library_cover(lib.id).unwrap().as_deref(), Some(&b"jpeg"[..]));
        db.set_library_cover(lib.id, None).unwrap();
        assert!(db.library_cover(lib.id).unwrap().is_none());
        assert!(db.set_library_cover(999, None).is_err());
    }

    #[test]
    fn migrates_v1_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("enxamecast.db");
        {
            // Database as version 0.1.1 created it: `libraries` without the `cover` column.
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE libraries (
                    id INTEGER PRIMARY KEY, name TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now')));
                 INSERT INTO libraries (name) VALUES ('Antiga');
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let libs = db.list_libraries().unwrap();
        assert_eq!(libs[0].name, "Antiga");
        assert!(!libs[0].has_cover);
        db.set_library_cover(libs[0].id, Some(b"x")).unwrap();
        db.create_category("Nova", "").unwrap();
        drop(db);
        // Opening again does not try to migrate a second time.
        let db = Db::open(&path).unwrap();
        assert!(db.list_libraries().unwrap()[0].has_cover);
        let v: i64 = db.with_conn(|c| c.query_row("PRAGMA user_version", [], |r| r.get(0))).unwrap();
        assert_eq!(v, SCHEMA_VERSION);
    }

    #[test]
    fn sharing_settings() {
        let db = Db::open_in_memory().unwrap();
        let s = db.settings().unwrap();
        assert!(s.share_while_watching, "compartilha por padrão");
        assert_eq!(s.upload_limit_kbps, enxame_shared::DEFAULT_UPLOAD_LIMIT_KBPS);
        let s = db
            .save_settings(&Settings {
                share_while_watching: false,
                upload_limit_kbps: 10,
                ..Settings::default()
            })
            .unwrap();
        assert!(!s.share_while_watching);
        assert_eq!(s.upload_limit_kbps, enxame_shared::MIN_UPLOAD_LIMIT_KBPS);
        let s = db
            .save_settings(&Settings {
                upload_limit_kbps: 0,
                ..Settings::default()
            })
            .unwrap();
        assert!(s.share_while_watching);
        assert_eq!(s.upload_limit_kbps, 0, "0 é sem limite");
        assert_eq!(s.upload_limit_bytes_per_sec(), None);
    }

    #[test]
    fn playback_and_settings() {
        let db = Db::open_in_memory().unwrap();
        db.save_playback(H, 0, 5.0, 600.0).unwrap();
        assert_eq!(db.resume_position(H, 0).unwrap(), None, "muito no começo");
        db.save_playback(H, 0, 120.0, 600.0).unwrap();
        assert_eq!(db.resume_position(H, 0).unwrap(), Some(120.0));
        db.save_playback(H, 0, 590.0, 600.0).unwrap();
        assert_eq!(db.resume_position(H, 0).unwrap(), None, "já no fim");

        assert!(!db.terms_accepted().unwrap());
        db.accept_terms().unwrap();
        assert!(db.terms_accepted().unwrap());

        assert_eq!(db.settings().unwrap(), Settings::default());
        let s = db
            .save_settings(&Settings {
                buffer_mb: 10,
                ..Settings::default()
            })
            .unwrap();
        assert_eq!(s.buffer_mb, MIN_BUFFER_MB);

        // Video information: text, images and cleanup of the empty row.
        use crate::artwork::ArtKind;
        db.save_media_text("h", 1, "  Meu Filme ", "Sinopse").unwrap();
        db.set_media_image("h", 1, ArtKind::Poster, Some(b"jpeg")).unwrap();
        let m = db.media_meta_one("h", 1).unwrap().unwrap();
        assert_eq!(m.title, "Meu Filme");
        assert_eq!(m.poster.as_deref(), Some("data:image/jpeg;base64,anBlZw=="));
        assert!(!m.has_backdrop);
        db.set_media_image("h", 1, ArtKind::Backdrop, Some(b"bg")).unwrap();
        assert_eq!(db.media_image("h", 1, ArtKind::Backdrop).unwrap().as_deref(), Some(&b"bg"[..]));
        db.save_media_text("h", 1, "", "").unwrap();
        db.set_media_image("h", 1, ArtKind::Poster, None).unwrap();
        db.set_media_image("h", 1, ArtKind::Backdrop, None).unwrap();
        assert!(db.media_meta_for("h").unwrap().is_empty());
    }
}
