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
    let result = check_fts(&mut db, version)?;
    db.close().map_err(|_| Failure::Shutdown)?;
    Ok(result)
}

fn check_fts(db: &mut storage::Database, version: String) -> Result<Diagnostics, Failure> {
    let sqlite = db.version().map_err(|_| Failure::SQLite)?;
    let fts5 = db.probe("local").map_err(|_| Failure::Fts5)? == "local diagnostics";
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
    fn readiness_reuses_the_engine_and_rolls_back_its_temporary_table() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::open(dir.path()).unwrap();
        for _ in 0..2 {
            let report = engine.readiness("test".into()).unwrap();
            assert!(report.fts5);
            assert_eq!(report.sqlite, storage::VERSION);
            assert_eq!(engine.snapshot().unwrap().total, 0);
        }
        drop(engine);
        assert!(diagnose(dir.path(), "test".into()).unwrap().fts5);
        dir.close().unwrap();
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
mod exclusions;
mod extract;
pub use engine::*;
mod office;
pub mod pdf;
mod photos;

pub mod ocr;
mod process;

pub fn model_path() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let root = if cfg!(target_os = "macos") && dir.ends_with("Contents/MacOS") {
        dir.parent()?.join("Resources")
    } else {
        dir.to_owned()
    };
    Some(root.join(semantic::FILE))
}

pub fn check_semantic_model() -> bool {
    let Some(model) = model_path().and_then(|p| semantic::Model::load(&p).ok()) else {
        return false;
    };
    let encode = |s| model.embed(s, &|| false);
    match (
        encode("employee compensation"),
        encode("staff salaries and payroll benefits"),
        encode("lemon cake recipe"),
    ) {
        (Some(q), Some(a), Some(b)) => {
            semantic::similarity(&q, &a) > semantic::similarity(&q, &b) + 0.15
        }
        _ => false,
    }
}

/// Only bounded raw pixels cross the production smoke-test interface.
pub fn check_visual_model() -> bool {
    use semantic::visual::{Clip, FILE};
    use std::io::Read;
    let Some(model) = model_path().and_then(|p| Clip::load(&p.with_file_name(FILE)).ok()) else {
        return false;
    };
    let mut rgb = vec![0; 224 * 224 * 3];
    if std::io::stdin().read_exact(&mut rgb).is_err() {
        return false;
    }
    match (
        model.image(&rgb, &|| false),
        model.text("a blue dashboard", &|| false),
        model.text("a cup of coffee", &|| false),
    ) {
        (Some(x), Some(a), Some(b)) => semantic::similarity(&x, &a) > semantic::similarity(&x, &b),
        _ => false,
    }
}
