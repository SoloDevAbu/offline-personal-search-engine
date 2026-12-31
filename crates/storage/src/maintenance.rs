//! Explicit maintenance only. The caller selects the application database
//! and holds its normal writer lock for checks and reclamation.
use rusqlite::{Connection, Error, Result, ffi};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// Byte counts. File lengths are a point-in-time filesystem observation.
/// The page groups describe one committed WAL snapshot and sum to logical.
#[derive(Debug, Default, serde::Serialize)]
pub struct Usage {
    pub database: u64,
    pub wal: u64,
    pub shm: u64,
    pub journal: u64,
    pub total: u64,
    pub logical: u64,
    pub metadata: u64,
    pub names: u64,
    pub documents: u64,
    pub images: u64,
    pub ocr: u64,
    pub semantic: u64,
    pub visual: u64,
    pub other: u64,
    pub reusable: u64,
}

fn failure(code: i32) -> Error {
    Error::SqliteFailure(ffi::Error::new(code), None)
}

fn length(path: &Path, suffix: &str) -> Result<u64> {
    let mut file = path.as_os_str().to_owned();
    file.push(suffix);
    match fs::symlink_metadata(file) {
        Ok(m) if m.is_file() => Ok(m.len()),
        Err(e) if !suffix.is_empty() && e.kind() == ErrorKind::NotFound => Ok(0),
        _ => Err(failure(ffi::SQLITE_IOERR_FSTAT)),
    }
}

fn page_bytes(db: &Connection) -> Result<u64> {
    db.query_row(
        "SELECT page_size * page_count FROM pragma_page_size, pragma_page_count",
        [],
        |r| r.get(0),
    )
}

pub fn usage(db: &Connection, path: &Path) -> Result<Usage> {
    let tx = db.unchecked_transaction()?;
    let mut bytes = Usage {
        logical: page_bytes(&tx)?,
        reusable: tx.query_row(
            "SELECT page_size * freelist_count FROM pragma_page_size, pragma_freelist_count",
            [],
            |r| r.get(0),
        )?,
        ..Usage::default()
    };
    // One aggregate per b-tree. Classify implicit indexes by their table,
    // including autoindexes on FTS shadow tables and vector jobs.
    let mut trees = tx.prepare(
        "SELECT coalesce(s.tbl_name,d.name), d.name, d.pgsize
         FROM dbstat d LEFT JOIN sqlite_schema s ON d.name=s.name
         WHERE d.aggregate=1",
    )?;
    let mut rows = trees.query([])?;
    while let Some(r) = rows.next()? {
        let table: String = r.get(0)?;
        let name: String = r.get(1)?;
        let group = match table.as_str() {
            t if t.starts_with("names_") || name == "filename" => &mut bytes.names,
            t if t.starts_with("docs_") => &mut bytes.documents,
            t if t.starts_with("ocr_") || t.starts_with("recognized_") => &mut bytes.ocr,
            t if t.starts_with("sem_") => &mut bytes.semantic,
            t if t.starts_with("visual_") => &mut bytes.visual,
            "files" | "links" | "locations" => &mut bytes.metadata,
            "images" | "swatches" => &mut bytes.images,
            _ => continue,
        };
        *group += r.get::<_, u64>(2)?;
    }
    // Include the SQLite header/schema, settings, any pointer-map or
    // reserved pages and future unclassified structures in the remainder.
    bytes.other = bytes
        .logical
        .checked_sub(
            bytes.metadata
                + bytes.names
                + bytes.documents
                + bytes.images
                + bytes.ocr
                + bytes.semantic
                + bytes.visual
                + bytes.reusable,
        )
        .ok_or_else(|| failure(ffi::SQLITE_CORRUPT))?;
    bytes.database = length(path, "")?;
    bytes.wal = length(path, "-wal")?;
    bytes.shm = length(path, "-shm")?;
    bytes.journal = length(path, "-journal")?;
    bytes.total = bytes.database + bytes.wal + bytes.shm + bytes.journal;
    Ok(bytes)
}

pub fn check(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    // Never forward integrity_check diagnostics (which can contain data).
    if !tx.query_row("PRAGMA integrity_check(1)", [], |r| {
        Ok(r.get::<_, String>(0)? == "ok")
    })? || tx.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err(failure(ffi::SQLITE_CORRUPT));
    }
    // rank=1 compares external content against actual trigram postings.
    // Roll back all FTS control inserts even on success.
    tx.execute_batch(
        "INSERT INTO names(names, rank) VALUES('integrity-check', 1);
         INSERT INTO docs(docs) VALUES('integrity-check');
         INSERT INTO recognized(recognized) VALUES('integrity-check');",
    )?;
    tx.rollback()
}

// SQLite uses its own Unix VFS search order. Its first fallback is often
// /var/tmp even on systems with a separate /tmp filesystem.
#[cfg(unix)]
fn temporary_directory() -> Result<PathBuf> {
    use std::{env, ffi::CString, os::unix::ffi::OsStrExt};
    [env::var_os("SQLITE_TMPDIR"), env::var_os("TMPDIR")]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .chain(["/var/tmp", "/usr/tmp", "/tmp", "."].map(PathBuf::from))
        .find(|p| {
            p.is_dir()
                && CString::new(p.as_os_str().as_bytes()).is_ok_and(|c| {
                    // SAFETY: access reads the live NUL-terminated directory name.
                    unsafe { libc::access(c.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
                })
        })
        .ok_or_else(|| failure(ffi::SQLITE_IOERR_FSTAT))
}

#[cfg(windows)]
fn temporary_directory() -> Result<PathBuf> {
    Ok(std::env::temp_dir())
}

#[cfg(unix)]
fn available(path: &Path) -> Result<u64> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let path =
        CString::new(path.as_os_str().as_bytes()).map_err(|_| failure(ffi::SQLITE_IOERR_FSTAT))?;
    let mut stats = MaybeUninit::uninit();
    // SAFETY: the C string lives across the call and statvfs initializes
    // the output structure on success. Use unprivileged available blocks.
    if unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
        return Err(failure(ffi::SQLITE_IOERR_FSTAT));
    }
    let stats = unsafe { stats.assume_init() };
    Ok(u64::try_from(u128::from(stats.f_bavail) * u128::from(stats.f_frsize)).unwrap_or(u64::MAX))
}

#[cfg(windows)]
fn available(path: &Path) -> Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let directory: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut bytes = 0;
    let null = std::ptr::null_mut();
    // SAFETY: NUL-terminated UTF-16 native path, valid output and two
    // optional outputs. This value respects the calling user's quota.
    if unsafe { GetDiskFreeSpaceExW(directory.as_ptr(), &mut bytes, null, null) } == 0 {
        return Err(failure(ffi::SQLITE_IOERR_FSTAT));
    }
    Ok(bytes)
}

fn checkpoint(db: &Connection) -> Result<()> {
    let busy = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
        r.get::<_, bool>(0)
    })?;
    if busy {
        return Err(failure(ffi::SQLITE_BUSY));
    }
    Ok(())
}

pub fn reclaim(db: &Connection, path: &Path) -> Result<()> {
    compact(db, path, available)
}

fn compact(db: &Connection, path: &Path, free: impl Fn(&Path) -> Result<u64>) -> Result<()> {
    if !db.is_autocommit() {
        return Err(failure(ffi::SQLITE_BUSY));
    }
    // WAL plus a rebuilt copy, with headroom for frame headers and SQLite
    // bookkeeping. Check the temporary filesystem separately. Actual free
    // space can change, so leave commit and recovery entirely to SQLite.
    let logical = page_bytes(db)?;
    let reserve = logical / 16 + 8 * 1024 * 1024;
    let directory = path.parent().ok_or(Error::InvalidQuery)?;
    let checkpoint_growth = logical.saturating_sub(length(path, "")?);
    if free(directory)? < checkpoint_growth + 2 * logical + reserve
        || free(&temporary_directory()?)? < logical + reserve
    {
        return Err(failure(ffi::SQLITE_FULL));
    }
    checkpoint(db)?;
    db.execute_batch("VACUUM main")?;
    checkpoint(db)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_space_refuses_reclamation_before_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let db = crate::Database::open(&path).unwrap();
        let conn = db.connection();
        conn.execute("UPDATE settings SET cap=17", []).unwrap();
        let wal = length(&path, "-wal").unwrap();
        for low in [dir.path(), &temporary_directory().unwrap()] {
            let err =
                compact(conn, &path, |p| Ok(if p == low { 0 } else { u64::MAX })).unwrap_err();
            assert_eq!(err.sqlite_error_code(), Some(rusqlite::ErrorCode::DiskFull));
            assert_eq!(wal, length(&path, "-wal").unwrap());
        }
        check(conn).unwrap();
    }
}
