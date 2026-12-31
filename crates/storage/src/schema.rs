use rusqlite::{Error, Result, Transaction};

pub const VERSION: i64 = 8;

// The build-time empty database and upgrades share this transaction body.
pub fn migrate(tx: &Transaction<'_>, old: i64) -> Result<()> {
    // Creating final columns directly avoids four schema reparses and
    // constraint checks on new databases. Upgrades still migrate in place.
    if !(0..=VERSION).contains(&old) {
        return Err(Error::InvalidQuery);
    }
    if old < 2 {
        tx.execute_batch(include_str!("settings.sql"))?;
        tx.execute_batch(include_str!("schema.sql"))?;
    }
    if old < 3 {
        if old == 2 {
            tx.execute_batch(include_str!("upgrade_live.sql"))?;
        }
        tx.execute_batch(include_str!("live.sql"))?;
    }
    if old < 4 {
        if old >= 2 {
            tx.execute_batch(include_str!("upgrade_images.sql"))?;
        }
        tx.execute_batch(include_str!("images.sql"))?;
    }
    if old < 5 {
        tx.execute_batch(include_str!("ocr.sql"))?;
    }
    if old < 6 {
        tx.execute_batch(include_str!("semantic.sql"))?;
    }
    if old < 7 {
        tx.execute_batch(include_str!("vision.sql"))?;
    }
    if old < 8 {
        tx.execute_batch(include_str!("privacy.sql"))?;
    }
    Ok(())
}
