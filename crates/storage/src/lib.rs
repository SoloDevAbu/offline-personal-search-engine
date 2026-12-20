use rusqlite::{Connection, Error, Result};
use std::{path::Path, time::Duration};

pub struct Database(Connection);
impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        match tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
            0 => tx.execute_batch("PRAGMA user_version = 1;")?,
            1 => (),
            _ => return Err(Error::InvalidQuery),
        }
        tx.commit()?;
        Ok(Self(db))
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
