//! Exportar e importar bibliotecas (arquivos `.enxamecast`).
//!
//! Por dentro, o arquivo é um banco SQLite pequeno com o mesmo esquema do app,
//! contendo só a biblioteca, os vídeos dela, os torrents de que eles precisam
//! (incluindo o .torrent em cache, para abrir sem esperar os metadados) e o
//! título, a descrição e as imagens que a pessoa preencheu.
//!
//! Arquivos importados vêm de outras pessoas, então são tratados como dados
//! não confiáveis: são abertos só para leitura e cada linha é validada antes
//! de entrar no banco do app.

use enxame_shared::tr;
use std::{collections::HashSet, path::Path};

use anyhow::{bail, Context};
use enxame_shared::{is_video_name, ImportReport, APP_NAME, LIBRARY_FORMAT_VERSION};
use rusqlite::{limits::Limit, params, Connection, OpenFlags, OptionalExtension};

use crate::{
    artwork::{is_acceptable_image, ArtKind},
    db::{Db, MEDIA_META_SCHEMA, SCHEMA},
    magnet::{is_valid_info_hash, parse_input},
};

const META_TABLE: &str = "enxamecast_export";
const MAX_IMPORT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_TORRENT_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Preenche `out` (um banco vazio) com a biblioteca pedida, ou com todas (`None`).
fn write_export(db: &Db, library_id: Option<i64>, out: &Connection) -> anyhow::Result<()> {
    out.execute_batch(SCHEMA)?;
    out.execute_batch(MEDIA_META_SCHEMA)?;
    out.execute_batch(&format!(
        "CREATE TABLE {META_TABLE} (key TEXT PRIMARY KEY, value TEXT NOT NULL);"
    ))?;
    out.execute(
        &format!("INSERT INTO {META_TABLE} (key, value) VALUES ('app', ?1), ('format_version', ?2), ('exported_at', datetime('now'))"),
        params![APP_NAME, LIBRARY_FORMAT_VERSION.to_string()],
    )?;

    db.with_conn(|src| -> anyhow::Result<()> {
        let mut st = src.prepare(
            "SELECT id, name, description, created_at, updated_at FROM libraries
             WHERE ?1 IS NULL OR id = ?1 ORDER BY id",
        )?;
        let mut rows = st.query([library_id])?;
        let mut count = 0;
        while let Some(r) = rows.next()? {
            out.execute(
                "INSERT INTO libraries (id, name, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?
                ],
            )?;
            count += 1;
        }
        if count == 0 {
            bail!(tr!("Biblioteca não encontrada.", "Library not found.", "Biblioteca no encontrada."));
        }

        let mut st = src.prepare(
            "SELECT info_hash, name, magnet, total_size, torrent_file, added_at FROM torrents
             WHERE info_hash IN (SELECT info_hash FROM library_items WHERE ?1 IS NULL OR library_id = ?1)",
        )?;
        let mut rows = st.query([library_id])?;
        while let Some(r) = rows.next()? {
            out.execute(
                "INSERT INTO torrents (info_hash, name, magnet, total_size, torrent_file, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<Vec<u8>>>(4)?,
                    r.get::<_, String>(5)?
                ],
            )?;
        }

        let mut st = src.prepare(
            "SELECT info_hash, file_index, path, name, size, is_video FROM torrent_files
             WHERE info_hash IN (SELECT info_hash FROM library_items WHERE ?1 IS NULL OR library_id = ?1)",
        )?;
        let mut rows = st.query([library_id])?;
        while let Some(r) = rows.next()? {
            out.execute(
                "INSERT INTO torrent_files (info_hash, file_index, path, name, size, is_video) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?
                ],
            )?;
        }

        let mut st = src.prepare(
            "SELECT library_id, info_hash, file_index, title, notes, added_at FROM library_items
             WHERE ?1 IS NULL OR library_id = ?1 ORDER BY id",
        )?;
        let mut rows = st.query([library_id])?;
        while let Some(r) = rows.next()? {
            out.execute(
                "INSERT INTO library_items (library_id, info_hash, file_index, title, notes, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?
                ],
            )?;
        }

        // Só dos vídeos que estão na biblioteca, não do torrent inteiro. O mesmo vídeo pode
        // estar em mais de uma, por isso `EXISTS` e não `JOIN`.
        let mut st = src.prepare(
            "SELECT m.info_hash, m.file_index, m.title, m.overview, m.poster, m.backdrop, m.updated_at
             FROM media_meta m WHERE EXISTS (
               SELECT 1 FROM library_items i
               WHERE i.info_hash = m.info_hash AND i.file_index = m.file_index
                 AND (?1 IS NULL OR i.library_id = ?1))",
        )?;
        let mut rows = st.query([library_id])?;
        while let Some(r) = rows.next()? {
            out.execute(
                "INSERT INTO media_meta (info_hash, file_index, title, overview, poster, backdrop, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<Vec<u8>>>(4)?,
                    r.get::<_, Option<Vec<u8>>>(5)?,
                    r.get::<_, String>(6)?
                ],
            )?;
        }
        Ok(())
    })
}

/// Exporta uma biblioteca, ou todas (`None`), como um arquivo `.enxamecast`.
///
/// Escreve num arquivo temporário ao lado e só troca no fim: se algo falhar,
/// um arquivo que já existia no destino continua intacto.
pub fn export_file(db: &Db, library_id: Option<i64>, dest: &Path) -> anyhow::Result<()> {
    let dir = dest
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".enxamecast-{:016x}.tmp", rand::random::<u64>()));
    let result = (|| {
        let mut out = Connection::open(&tmp)?;
        let tx = out.transaction()?;
        write_export(db, library_id, &tx)?;
        tx.commit()?;
        out.close().map_err(|(_, e)| e)?;
        std::fs::rename(&tmp, dest)
            .with_context(|| tr!("Não consegui gravar {}", "Could not write {}", "No se pudo guardar {}", dest.display()))
    })();
    if result.is_err() {
        std::fs::remove_file(&tmp).ok();
    }
    result
}

/// Importa um arquivo `.enxamecast` (exportado por este app ou por outra pessoa).
pub fn import_file(db: &Db, path: &Path) -> anyhow::Result<ImportReport> {
    let meta = std::fs::metadata(path).with_context(|| tr!("Não achei {}", "Could not find {}", "No se encontró {}", path.display()))?;
    if meta.len() > MAX_IMPORT_BYTES {
        bail!(tr!("O arquivo é grande demais para ser uma biblioteca.", "The file is too large to be a library.", "El archivo es demasiado grande para ser una biblioteca."));
    }
    let mut head = Vec::new();
    {
        use std::io::Read;
        std::fs::File::open(path)?.take(16).read_to_end(&mut head)?;
    }
    if head != b"SQLite format 3\0" {
        bail!(tr!("Esse arquivo não é uma biblioteca do {APP_NAME}.", "This file is not an {APP_NAME} library.", "Este archivo no es una biblioteca de {APP_NAME}."));
    }
    let src = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    harden(&src)?;
    merge(db, &src)
}

fn harden(c: &Connection) -> anyhow::Result<()> {
    // Sem anexar outros arquivos e com o modo defensivo do SQLite ligado.
    c.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    c.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    c.set_db_config(
        rusqlite::config::DbConfig::SQLITE_DBCONFIG_TRIGGER_EQP,
        false,
    )
    .ok();
    Ok(())
}

fn table_exists(c: &Connection, name: &str) -> anyhow::Result<bool> {
    Ok(c.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
        [name],
        |_| Ok(()),
    )
    .optional()?
    .is_some())
}

fn truncate(s: &str, max: usize) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(max)
        .collect()
}

struct SrcTorrent {
    info_hash: String,
    name: String,
    magnet: String,
    total_size: i64,
    torrent_file: Option<Vec<u8>>,
}

/// Confere se os bytes são um .torrent válido deste info hash.
fn torrent_file_matches(bytes: &[u8], info_hash: &str) -> bool {
    if bytes.len() > MAX_TORRENT_FILE_BYTES {
        return false;
    }
    match librqbit::torrent_from_bytes(bytes) {
        Ok(t) => t.info_hash.as_string() == info_hash,
        Err(_) => false,
    }
}

fn merge(db: &Db, src: &Connection) -> anyhow::Result<ImportReport> {
    for t in ["libraries", "library_items", "torrents", "torrent_files"] {
        if !table_exists(src, t)? {
            bail!(tr!("Esse arquivo não é uma biblioteca do {APP_NAME} (falta a tabela {t}).", "This file is not an {APP_NAME} library (table {t} is missing).", "Este archivo no es una biblioteca de {APP_NAME} (falta la tabla {t})."));
        }
    }
    if table_exists(src, META_TABLE)? {
        let version: Option<String> = src
            .query_row(
                &format!("SELECT value FROM {META_TABLE} WHERE key = 'format_version'"),
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(v) = version.and_then(|v| v.parse::<i64>().ok()) {
            if v > LIBRARY_FORMAT_VERSION {
                bail!(tr!("Essa biblioteca foi feita numa versão mais nova do {APP_NAME}. Atualize o app para importar.", "This library was made with a newer version of {APP_NAME}. Update the app to import it.", "Esta biblioteca se hizo con una versión más nueva de {APP_NAME}. Actualiza la app para importarla."));
            }
        }
    }

    let has_meta = table_exists(src, "media_meta")?;

    // Lê as listas da origem antes de mexer no banco do app.
    let libraries: Vec<(i64, String, String)> = {
        let mut st =
            src.prepare("SELECT id, name, description FROM libraries ORDER BY id LIMIT 1000")?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            ))
        })?;
        rows.collect::<Result<_, _>>()?
    };
    if libraries.is_empty() {
        bail!(tr!("O arquivo não tem nenhuma biblioteca.", "The file has no library.", "El archivo no tiene ninguna biblioteca."));
    }

    let torrents: Vec<SrcTorrent> = {
        let mut st = src.prepare(
            "SELECT info_hash, name, magnet, total_size, torrent_file FROM torrents LIMIT 100000",
        )?;
        let rows = st.query_map([], |r| {
            Ok(SrcTorrent {
                info_hash: r.get::<_, String>(0)?.to_ascii_lowercase(),
                name: r.get(1)?,
                magnet: r.get(2)?,
                total_size: r.get(3)?,
                torrent_file: r.get(4)?,
            })
        })?;
        rows.collect::<Result<_, _>>()?
    };

    let files: Vec<(String, i64, String, String, i64)> = {
        let mut st = src.prepare(
            "SELECT info_hash, file_index, path, name, size FROM torrent_files LIMIT 2000000",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?.to_ascii_lowercase(),
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
            ))
        })?;
        rows.collect::<Result<_, _>>()?
    };

    let items: Vec<(i64, String, i64, String, String)> = {
        let mut st = src.prepare("SELECT library_id, info_hash, file_index, title, notes FROM library_items ORDER BY id LIMIT 1000000")?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get::<_, String>(1)?.to_ascii_lowercase(),
                r.get(2)?,
                r.get(3)?,
                r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            ))
        })?;
        rows.collect::<Result<_, _>>()?
    };

    let mut report = ImportReport {
        library_id: 0,
        library_name: String::new(),
        items_added: 0,
        items_skipped: 0,
        torrents_added: 0,
    };

    db.with_conn(|c| -> anyhow::Result<()> {
        let tx = c.transaction()?;

        let mut valid_hashes = HashSet::new();
        for t in &torrents {
            if !is_valid_info_hash(&t.info_hash) {
                continue;
            }
            let name = {
                let n = truncate(&t.name, 300);
                if n.is_empty() { t.info_hash.clone() } else { n }
            };
            // O magnet salvo tem que apontar para o mesmo hash; se não, refaz a partir do hash.
            let magnet = match parse_input(&t.magnet) {
                Ok(m) if m.info_hash == t.info_hash => m.magnet,
                _ => parse_input(&t.info_hash)?.magnet,
            };
            let torrent_file = t
                .torrent_file
                .as_deref()
                .filter(|b| torrent_file_matches(b, &t.info_hash));
            let exists: Option<Option<Vec<u8>>> = tx
                .query_row("SELECT torrent_file FROM torrents WHERE info_hash = ?1", [&t.info_hash], |r| r.get(0))
                .optional()?;
            match exists {
                None => {
                    tx.execute(
                        "INSERT INTO torrents (info_hash, name, magnet, total_size, torrent_file) VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![t.info_hash, name, magnet, t.total_size.max(0), torrent_file],
                    )?;
                    report.torrents_added += 1;
                }
                Some(None) if torrent_file.is_some() => {
                    tx.execute(
                        "UPDATE torrents SET torrent_file = ?2 WHERE info_hash = ?1",
                        params![t.info_hash, torrent_file],
                    )?;
                }
                _ => {}
            }
            valid_hashes.insert(t.info_hash.clone());
        }

        for (hash, index, path, name, size) in &files {
            if !valid_hashes.contains(hash) || *index < 0 || *index > 1_000_000 {
                continue;
            }
            let name = truncate(name, 500);
            tx.execute(
                "INSERT OR IGNORE INTO torrent_files (info_hash, file_index, path, name, size, is_video) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![hash, index, truncate(path, 2000), name, (*size).max(0), is_video_name(&name) as i64],
            )?;
        }

        let mut names = Vec::new();
        for (src_id, lib_name, description) in &libraries {
            let base = {
                let n = truncate(lib_name, 200);
                if n.is_empty() { tr!("Biblioteca importada", "Imported library", "Biblioteca importada") } else { n }
            };
            let mut name = base.clone();
            let mut k = 1;
            while tx
                .query_row("SELECT 1 FROM libraries WHERE name = ?1", [&name], |_| Ok(()))
                .optional()?
                .is_some()
            {
                name = if k == 1 { tr!("{base} (importada)", "{base} (imported)", "{base} (importada)") } else { tr!("{base} (importada {k})", "{base} (imported {k})", "{base} (importada {k})") };
                k += 1;
            }
            tx.execute(
                "INSERT INTO libraries (name, description) VALUES (?1, ?2)",
                params![name, truncate(description, 5000)],
            )?;
            let new_id = tx.last_insert_rowid();
            if report.library_id == 0 {
                report.library_id = new_id;
            }
            names.push(name);

            for (lib_id, hash, index, title, notes) in items.iter().filter(|i| i.0 == *src_id) {
                let _ = lib_id;
                let has_file = tx
                    .query_row(
                        "SELECT 1 FROM torrent_files WHERE info_hash = ?1 AND file_index = ?2",
                        params![hash, index],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some();
                if !valid_hashes.contains(hash) || !has_file {
                    report.items_skipped += 1;
                    continue;
                }
                let title = {
                    let t = truncate(title, 300);
                    if t.is_empty() { tr!("Vídeo {index}", "Video {index}", "Video {index}") } else { t }
                };
                let n = tx.execute(
                    "INSERT OR IGNORE INTO library_items (library_id, info_hash, file_index, title, notes) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![new_id, hash, index, title, truncate(notes, 5000)],
                )?;
                if n > 0 {
                    report.items_added += 1;
                } else {
                    report.items_skipped += 1;
                }
            }
        }
        if has_meta {
            import_media_meta(src, &tx)?;
        }
        report.library_name = names.join(", ");
        tx.commit()?;
        Ok(())
    })?;

    Ok(report)
}

/// Traz título, descrição e imagens dos vídeos importados.
///
/// O que a pessoa já preencheu não é trocado: só os campos vazios recebem o
/// valor do arquivo. As imagens são lidas uma linha por vez, por causa do tamanho.
fn import_media_meta(src: &Connection, tx: &Connection) -> anyhow::Result<()> {
    let mut st = src.prepare(
        "SELECT info_hash, file_index, title, overview, poster, backdrop FROM media_meta LIMIT 1000000",
    )?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let hash = r.get::<_, String>(0)?.to_ascii_lowercase();
        let index: i64 = r.get(1)?;
        let in_library = tx
            .prepare_cached("SELECT 1 FROM library_items WHERE info_hash = ?1 AND file_index = ?2")?
            .exists(params![hash, index])?;
        if !in_library {
            continue;
        }
        let title = truncate(&r.get::<_, String>(2)?, 300);
        let overview = truncate(&r.get::<_, String>(3)?, 5000);
        let poster = r
            .get::<_, Option<Vec<u8>>>(4)?
            .filter(|b| is_acceptable_image(b, ArtKind::Poster));
        let backdrop = r
            .get::<_, Option<Vec<u8>>>(5)?
            .filter(|b| is_acceptable_image(b, ArtKind::Backdrop));
        if title.is_empty() && overview.is_empty() && poster.is_none() && backdrop.is_none() {
            continue;
        }
        tx.execute(
            "INSERT INTO media_meta (info_hash, file_index, title, overview, poster, backdrop)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (info_hash, file_index) DO UPDATE SET
               title = CASE WHEN title = '' THEN excluded.title ELSE title END,
               overview = CASE WHEN overview = '' THEN excluded.overview ELSE overview END,
               poster = COALESCE(poster, excluded.poster),
               backdrop = COALESCE(backdrop, excluded.backdrop)",
            params![hash, index, title, overview, poster, backdrop],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use enxame_shared::{TorrentFile, TorrentInfo};

    const H: &str = "08ada5a7a6183aae1e09d831df6748d566095a10";

    fn seeded() -> (Db, i64) {
        let db = Db::open_in_memory().unwrap();
        db.upsert_torrent(
            &TorrentInfo {
                info_hash: H.into(),
                name: "Sintel".into(),
                magnet: format!("magnet:?xt=urn:btih:{H}&dn=Sintel"),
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
                        path: "Sintel/poster.jpg".into(),
                        name: "poster.jpg".into(),
                        size: 100,
                        is_video: false,
                    },
                ],
            },
            // Não é um .torrent de verdade: tem que ser descartado na importação.
            Some(b"lixo"),
        )
        .unwrap();
        let lib = db
            .create_library("Curtas abertos", "Filmes do Blender")
            .unwrap();
        db.add_library_item(lib.id, H, 0, "Sintel (it's 2010)")
            .unwrap();
        (db, lib.id)
    }

    #[test]
    fn file_roundtrip() {
        let (db, id) = seeded();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("curtas.enxamecast");
        export_file(&db, Some(id), &file).unwrap();

        // O arquivo exportado é um SQLite comum.
        let check = Connection::open(&file).unwrap();
        let n: i64 = check
            .query_row("SELECT count(*) FROM library_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        drop(check);

        let other = Db::open_in_memory().unwrap();
        let rep = import_file(&other, &file).unwrap();
        assert_eq!(rep.items_added, 1);
        assert_eq!(rep.torrents_added, 1);
        assert_eq!(rep.library_name, "Curtas abertos");
        let items = other.library_items(rep.library_id).unwrap();
        assert_eq!(items[0].title, "Sintel (it's 2010)");
        assert_eq!(items[0].size, 200);
        let t = other.get_torrent(H).unwrap().unwrap();
        assert!(t.torrent_file.is_none(), ".torrent inválido é descartado");
        assert_eq!(t.info.files.len(), 2);

        // Importar de novo cria outra biblioteca com nome diferente e não duplica torrents.
        let rep2 = import_file(&other, &file).unwrap();
        assert_eq!(rep2.library_name, "Curtas abertos (imported)");
        assert_eq!(rep2.torrents_added, 0);
    }

    fn jpeg(w: u32, h: u32, kind: ArtKind) -> Vec<u8> {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(w, h)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        crate::artwork::to_jpeg(png.get_ref(), kind).unwrap()
    }

    #[test]
    fn media_info_roundtrip() {
        let (db, id) = seeded();
        let poster = jpeg(40, 60, ArtKind::Poster);
        let backdrop = jpeg(64, 36, ArtKind::Backdrop);
        db.save_media_text(H, 0, "Sintel", "Uma garota e um dragão").unwrap();
        db.set_media_image(H, 0, ArtKind::Poster, Some(&poster)).unwrap();
        db.set_media_image(H, 0, ArtKind::Backdrop, Some(&backdrop)).unwrap();
        // Arquivo do mesmo torrent que não está na biblioteca: não é exportado.
        db.save_media_text(H, 1, "fora da biblioteca", "").unwrap();

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("curtas.enxamecast");
        // Exportar por cima de um arquivo existente funciona e não deixa temporários.
        std::fs::write(&file, "antigo").unwrap();
        export_file(&db, Some(id), &file).unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        let other = Db::open_in_memory().unwrap();
        import_file(&other, &file).unwrap();
        let m = other.media_meta_one(H, 0).unwrap().unwrap();
        assert_eq!((m.title.as_str(), m.overview.as_str()), ("Sintel", "Uma garota e um dragão"));
        assert!(m.poster.is_some());
        assert_eq!(other.media_image(H, 0, ArtKind::Backdrop).unwrap(), Some(backdrop));
        assert!(other.media_meta_one(H, 1).unwrap().is_none());

        // O que a pessoa já escreveu fica; só o que está vazio é preenchido.
        let mine = Db::open_in_memory().unwrap();
        mine.save_media_text(H, 0, "Meu título", "").unwrap();
        import_file(&mine, &file).unwrap();
        let m = mine.media_meta_one(H, 0).unwrap().unwrap();
        assert_eq!((m.title.as_str(), m.overview.as_str()), ("Meu título", "Uma garota e um dragão"));
        assert!(m.has_backdrop);
    }

    #[test]
    fn bad_images_are_dropped() {
        let (db, id) = seeded();
        db.save_media_text(H, 0, "Sintel", "").unwrap();
        db.set_media_image(H, 0, ArtKind::Poster, Some(b"<svg onload=x>")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.enxamecast");
        export_file(&db, Some(id), &file).unwrap();
        let other = Db::open_in_memory().unwrap();
        import_file(&other, &file).unwrap();
        let m = other.media_meta_one(H, 0).unwrap().unwrap();
        assert_eq!(m.title, "Sintel");
        assert!(m.poster.is_none());
    }

    #[test]
    fn exports_all_libraries() {
        let (db, _) = seeded();
        // O mesmo vídeo em duas bibliotecas, com informações preenchidas.
        let second = db.create_library("Favoritos", "").unwrap();
        db.add_library_item(second.id, H, 0, "Sintel de novo").unwrap();
        db.save_media_text(H, 0, "Sintel", "").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("todas.enxamecast");
        export_file(&db, None, &file).unwrap();

        let other = Db::open_in_memory().unwrap();
        let rep = import_file(&other, &file).unwrap();
        assert_eq!((rep.items_added, rep.torrents_added), (2, 1));
        let libs = other.list_libraries().unwrap();
        assert_eq!(libs.len(), 2);
        let fav = libs.iter().find(|l| l.name == "Favoritos").unwrap();
        assert_eq!(other.library_items(fav.id).unwrap()[0].title, "Sintel de novo");

        // Sem nenhuma biblioteca não há o que exportar.
        assert!(export_file(&Db::open_in_memory().unwrap(), None, &file).is_err());
    }

    #[test]
    fn failed_export_keeps_old_file() {
        let (db, _) = seeded();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.enxamecast");
        std::fs::write(&file, "antigo").unwrap();
        assert!(export_file(&db, Some(999), &file).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"antigo");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn rejects_other_files() {
        let db = Db::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.enxamecast");
        for bad in ["", "CREATE TABLE libraries (id INTEGER);"] {
            std::fs::write(&file, bad).unwrap();
            assert!(import_file(&db, &file).is_err(), "{bad}");
        }
        // SQLite que não é uma biblioteca.
        std::fs::remove_file(&file).unwrap();
        Connection::open(&file).unwrap().execute_batch("CREATE TABLE a (x)").unwrap();
        assert!(import_file(&db, &file).is_err());
    }

    #[test]
    fn rejects_bad_rows() {
        let db = Db::open_in_memory().unwrap();
        let sql = format!(
            "{SCHEMA}
             INSERT INTO libraries (id, name) VALUES (7, '');
             INSERT INTO torrents (info_hash, name, magnet, total_size) VALUES ('nao-e-hash', 'x', 'magnet:?xt=urn:btih:zz', 1);
             INSERT INTO torrents (info_hash, name, magnet, total_size) VALUES ('{H}', 'ok', 'magnet:?xt=urn:btih:ffffffffffffffffffffffffffffffffffffffff', 10);
             INSERT INTO torrent_files VALUES ('{H}', 0, 'a.mkv', 'a.mkv', 10, 1);
             INSERT INTO library_items (library_id, info_hash, file_index, title) VALUES (7, '{H}', 0, 'A');
             INSERT INTO library_items (library_id, info_hash, file_index, title) VALUES (7, '{H}', 5, 'sem arquivo');
             INSERT INTO library_items (library_id, info_hash, file_index, title) VALUES (7, 'nao-e-hash', 0, 'hash ruim');"
        );
        let src = Connection::open_in_memory().unwrap();
        src.execute_batch(&sql).unwrap();
        // Sem a tabela media_meta também importa.
        let rep = merge(&db, &src).unwrap();
        assert_eq!(rep.library_name, "Imported library");
        assert_eq!(rep.items_added, 1);
        assert_eq!(rep.items_skipped, 2);
        // O magnet com hash diferente foi refeito a partir do hash certo.
        let t = db.get_torrent(H).unwrap().unwrap();
        assert!(t.info.magnet.contains(H));
    }
}
