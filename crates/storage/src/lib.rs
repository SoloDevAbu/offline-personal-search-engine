use rusqlite::{Connection, Result};
use std::{path::Path, time::Duration};

pub mod images;
pub mod maintenance;
pub mod office;
pub mod search;
pub const SEMANTIC_ENABLED: &str = include_str!("semantic_enabled.sql");
pub const OCR_ENABLED: &str = include_str!("ocr_enabled.sql");
pub const VISION_ENABLED: &str = include_str!("vision_enabled.sql");
mod schema;
pub use schema::VERSION;
#[cfg(feature = "probe")]
static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(feature = "probe")]
struct ConnectionGuard;
#[cfg(feature = "probe")]
impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}
pub struct Database(Connection, #[cfg(feature = "probe")] ConnectionGuard);
#[cfg(feature = "probe")]
pub fn live_connections() -> usize {
    LIVE.load(std::sync::atomic::Ordering::Relaxed)
}
// Changing journal_mode on a newly-created database incurs a separate
// rollback-journal commit before WAL can handle the schema transaction.
// Publish only a complete, synced, empty SQLite starter in the same directory.
// No existing database, URI or in-memory connection gets replaced.
fn seed(path: &Path) -> Result<()> {
    use std::io::{ErrorKind, Read, Write};
    if !path.is_absolute()
        || !path
            .symlink_metadata()
            .is_err_and(|e| e.kind() == ErrorKind::NotFound)
    {
        return Ok(());
    }
    let Some(dir) = path.parent() else {
        return Ok(());
    };
    // Leave unusual filesystem states (including recovery sidecars) to SQLite.
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        if !std::fs::symlink_metadata(sidecar).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
            return Ok(());
        }
    }
    #[cfg(unix)]
    let Ok(directory) = std::fs::File::open(dir) else {
        return Ok(());
    };
    let publish = || -> std::io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        let encoded = include_bytes!(concat!(env!("OUT_DIR"), "/empty-wal.z"));
        let mut bytes = Vec::with_capacity(384 * 1024);
        flate2::read::ZlibDecoder::new(&encoded[..]).read_to_end(&mut bytes)?;
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        // Close before publication. Dropping a descriptor after a concurrent
        // opener acquires POSIX locks on this inode can release those locks.
        file.into_temp_path().persist_noclobber(path)?;
        Ok(())
    };
    // A competing opener may win, or the filesystem may lack atomic
    // no-clobber publication. Either way, use ordinary SQLite open.
    if publish().is_err() {
        return Ok(());
    }
    #[cfg(unix)]
    if let Err(e) = directory.sync_all() {
        // Some Unix filesystems reject fsync on directories. SQLite's Unix
        // VFS tolerates these too. Propagate real I/O failures and always
        // require sync_all on the starter file itself before publishing.
        if !matches!(e.kind(), ErrorKind::InvalidInput | ErrorKind::Unsupported) {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_IOERR_DIR_FSYNC),
                None,
            ));
        }
    }
    Ok(())
}

impl Database {
    fn track(db: Connection) -> Self {
        #[cfg(feature = "probe")]
        LIVE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self(
            db,
            #[cfg(feature = "probe")]
            ConnectionGuard,
        )
    }
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_observed(path, |_| {})
    }

    /// Release probe companion to open. The normal path compiles out the observer.
    #[doc(hidden)]
    pub fn open_observed(path: &Path, mut stage: impl FnMut(&'static str)) -> Result<Self> {
        seed(path)?;
        stage("seed");
        let mut db = Connection::open(path)?;
        stage("connect");
        db.busy_timeout(Duration::from_secs(2))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        stage("wal");
        db.pragma_update(None, "foreign_keys", true)?;
        db.pragma_update(None, "cache_size", -8192)?;
        let version = db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?;
        stage("setup");
        if version == VERSION {
            return Ok(Self::track(db));
        }
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let old = tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?;
        stage("lock");
        schema::migrate(&tx, old)?;
        stage("schema");
        tx.commit()?;
        stage("commit");
        Ok(Self::track(db))
    }
    pub fn version(&self) -> Result<i64> {
        self.0.query_row("PRAGMA user_version", [], |r| r.get(0))
    }
    pub fn probe(&mut self, term: &str) -> Result<String> {
        let tx = self.0.transaction()?;
        tx.execute_batch("CREATE VIRTUAL TABLE temp.check_fts USING fts5(body)")?;
        tx.execute(
            "INSERT INTO check_fts(body) VALUES (?1)",
            ["local diagnostics"],
        )?;
        let result = tx.query_row(
            "SELECT body FROM check_fts WHERE check_fts MATCH ?1",
            [term],
            |r| r.get(0),
        )?;
        tx.rollback()?;
        Ok(result)
    }
    pub fn close(self) -> Result<()> {
        self.0.close().map_err(|(_, e)| e)
    }
}

#[cfg(unix)]
pub fn key(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().to_owned()
}
#[cfg(unix)]
pub fn path(bytes: Vec<u8>) -> std::path::PathBuf {
    use std::os::unix::ffi::OsStringExt;
    std::ffi::OsString::from_vec(bytes).into()
}
#[cfg(windows)]
pub fn key(p: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}
#[cfg(windows)]
pub fn path(bytes: Vec<u8>) -> std::path::PathBuf {
    use std::os::windows::ffi::OsStringExt;
    std::ffi::OsString::from_wide(
        &bytes
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .collect::<Vec<_>>(),
    )
    .into()
}
pub struct Entry {
    pub image: Option<Box<images::Photo>>,
    pub path: std::path::PathBuf,
    pub size: i64,
    pub created: Option<i64>,
    pub stamp: i64,
    pub identity: String,
    pub category: &'static str,
    pub status: std::borrow::Cow<'static, str>,
    pub text: Option<String>,
}
impl Database {
    pub fn connection(&self) -> &Connection {
        &self.0
    }
    pub fn transaction(&mut self) -> Result<rusqlite::Transaction<'_>> {
        self.0.transaction()
    }
    pub fn reader(p: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(2))?;
        Ok(Self::track(db))
    }
    pub fn unchanged(
        &self,
        p: &Path,
        size: i64,
        stamp: i64,
        identity: &str,
    ) -> Result<Option<i64>> {
        use rusqlite::OptionalExtension;
        self.0.prepare_cached("SELECT id FROM files WHERE path=? AND size=? AND stamp=? AND identity=? AND status!='Unreadable' AND NOT (status='Metadata only' AND ((ext IN ('pdf','docx','xlsx','pptx') AND (SELECT cap FROM settings)>0) OR (ext IN ('jpg','jpeg','png','webp','gif','bmp','tif','tiff','svg') AND (SELECT images FROM settings))))")?.query_row(rusqlite::params![key(p),size,stamp,identity],|r|r.get(0)).optional()
    }
}
pub fn save(tx: &rusqlite::Transaction<'_>, entry: &Entry) -> Result<i64> {
    let p = &entry.path;
    let norm = |s: &std::ffi::OsStr| s.to_string_lossy().to_lowercase();
    let path = key(p);
    let modified = entry.stamp / 1_000_000_000;
    // An allocated AUTOINCREMENT row has no earlier document or palette.
    // SQLite restores last_insert_rowid after triggers and the transaction
    // exclusively owns this connection throughout the batch.
    let inserted = tx.prepare_cached(
        "INSERT INTO files(path,name,parent,ext,category,size,created,modified,stamp,identity,indexed,status)
         VALUES(?,?,?,?,?,?,?,?,?,?,unixepoch(),?) ON CONFLICT(path) DO NOTHING"
    )?.execute(rusqlite::params![
        path,norm(p.file_name().unwrap_or_default()),norm(p.parent().unwrap_or(Path::new("")).as_os_str()),
        norm(p.extension().unwrap_or_default()),entry.category,entry.size,entry.created,
        modified,entry.stamp,entry.identity,entry.status
    ])? == 1;
    let id = if inserted {
        tx.last_insert_rowid()
    } else {
        tx.prepare_cached(
            "UPDATE files SET category=?,size=?,created=?,modified=?,stamp=?,
            identity=?,indexed=unixepoch(),status=? WHERE path=? RETURNING id",
        )?
        .query_row(
            rusqlite::params![
                entry.category,
                entry.size,
                entry.created,
                modified,
                entry.stamp,
                entry.identity,
                entry.status,
                path
            ],
            |r| r.get(0),
        )?
    };
    if let Some(ref text) = entry.text {
        // A timestamp-only edit still updates identity and fires all consent
        // and invalidation triggers. Keep identical FTS content in place.
        if inserted
            || !tx
                .prepare_cached("SELECT 1 FROM docs WHERE rowid=? AND body=?")?
                .exists((id, text))?
        {
            if !inserted {
                tx.prepare_cached("DELETE FROM docs WHERE rowid=?")?
                    .execute([id])?;
            }
            tx.prepare_cached("INSERT INTO docs(rowid,body) VALUES(?,?)")?
                .execute((id, text))?;
        }
    } else if !inserted {
        tx.prepare_cached("DELETE FROM docs WHERE rowid=?")?
            .execute([id])?;
    }
    if entry.category == "image" || entry.image.is_some() {
        if !inserted {
            tx.prepare_cached("DELETE FROM images WHERE file=?")?
                .execute([id])?;
        }
        if let Some(photo) = &entry.image {
            images::save(tx, id, photo)?;
        }
    }
    Ok(id)
}

// Native byte range for a directory's descendants, excluding sibling prefixes.
// Both supported encodings end a separator in a byte strictly below 255.
pub fn descendants(dir: &Path) -> (Vec<u8>, Vec<u8>) {
    let mut lower = key(dir);
    lower.extend(key(Path::new(std::path::MAIN_SEPARATOR_STR)));
    let mut upper = lower.clone();
    *upper.last_mut().unwrap() += 1;
    (lower, upper)
}

pub fn relocate(tx: &rusqlite::Transaction<'_>, id: i64, entry: &Entry) -> Result<()> {
    let p = &entry.path;
    let norm = |s: &std::ffi::OsStr| s.to_string_lossy().to_lowercase();
    if entry.category != "image" {
        tx.prepare_cached("DELETE FROM images WHERE file=?")?
            .execute([id])?;
    }
    tx.prepare_cached("UPDATE files SET path=?,name=?,parent=?,ext=?,category=? WHERE id=?")?
        .execute(rusqlite::params![
            key(p),
            norm(p.file_name().unwrap_or_default()),
            norm(p.parent().unwrap_or(Path::new("")).as_os_str()),
            norm(p.extension().unwrap_or_default()),
            entry.category,
            id
        ])?;
    Ok(())
}
