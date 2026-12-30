// Generate a fresh, fully committed database with the project's own bundled
// SQLite and migration code. No database from the build machine is imported.
#[path = "src/schema.rs"]
mod schema;
use std::io::Write;
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/schema.rs");
    for file in std::fs::read_dir("src").unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "sql") {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let dir = tempfile::tempdir_in(&out).unwrap();
    let path = dir.path().join("starter.sqlite");
    let mut db = rusqlite::Connection::open(&path).unwrap();
    let mode: String = db
        .query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    db.pragma_update(None, "foreign_keys", true).unwrap();
    let tx = db.transaction().unwrap();
    schema::migrate(&tx, 0).unwrap();
    tx.commit().unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        schema::VERSION
    );
    // Last-connection close checkpoints the WAL into the main file.
    db.close().unwrap();
    let bytes = std::fs::read(path).unwrap();
    let mut output = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    output.write_all(&bytes).unwrap();
    std::fs::write(out.join("empty-wal.z"), output.finish().unwrap()).unwrap();
}
