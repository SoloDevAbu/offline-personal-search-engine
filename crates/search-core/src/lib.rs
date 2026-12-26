use serde::Serialize;
use std::path::Path;
#[derive(Debug, Serialize, PartialEq)]
pub enum Failure {
    Directory,
    SQLite,
    Fts5,
    Shutdown,
}
#[derive(Debug, Serialize)]
pub struct Diagnostics {
    pub platform: &'static str,
    pub arch: &'static str,
    pub version: String,
    pub sqlite: i64,
    pub fts5: bool,
}
pub fn diagnose(dir: &Path, version: String) -> Result<Diagnostics, Failure> {
    if !dir.is_absolute() {
        return Err(Failure::Directory);
    }
    std::fs::create_dir_all(dir).map_err(|_| Failure::Directory)?;
    let mut db =
        storage::Database::open(&dir.join("foundation.sqlite")).map_err(|_| Failure::SQLite)?;
    let sqlite = db.version().map_err(|_| Failure::SQLite)?;
    let fts5 = db.probe("local").map_err(|_| Failure::Fts5)? == "local diagnostics";
    db.close().map_err(|_| Failure::Shutdown)?;
    Ok(Diagnostics {
        platform: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        version,
        sqlite,
        fts5,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_relative() {
        assert_eq!(
            diagnose(Path::new("relative"), String::new()).unwrap_err(),
            Failure::Directory
        )
    }
    #[test]
    fn lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        for _ in 0..2 {
            let d = diagnose(&dir.path().join("data"), "test".into()).unwrap();
            assert!(d.fts5);
            assert_eq!(d.sqlite, storage::VERSION);
            assert_eq!(d.version, "test");
        }
        dir.close().unwrap();
    }
}
mod engine;
mod extract;
pub use engine::*;
mod office;
pub mod pdf;
mod photos;

pub mod ocr;
mod process;
