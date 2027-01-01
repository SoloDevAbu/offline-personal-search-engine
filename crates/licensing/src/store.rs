use super::{LIMIT, Receipt, Result, Trust};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
const IO: &str = "Cannot access the local license. Check folder permissions and free space.";
const PENDING: &str = ".pending";
const NAME: &str = "installed.abu-license";

pub struct Store {
    dir: PathBuf,
    trust: Trust,
}

fn safe(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0 {
            return false;
        }
    }
    !meta.is_symlink()
}

fn inspect(path: &Path) -> Result<Option<fs::Metadata>> {
    match path.symlink_metadata() {
        Ok(m) if safe(&m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        _ => Err(IO),
    }
}

impl Store {
    pub fn new(local: &Path, trust: Trust) -> Self {
        Self {
            dir: local.join(if trust.commercial {
                "licensing"
            } else {
                "licensing-sample"
            }),
            trust,
        }
    }

    fn exists(&self) -> Result<bool> {
        match inspect(&self.dir)? {
            None => Ok(false),
            Some(m) if m.is_dir() => Ok(true),
            _ => Err(IO),
        }
    }

    fn path(&self) -> Result<PathBuf> {
        let path = self.dir.join(NAME);
        if inspect(&path)?.is_some_and(|m| !m.is_file()) {
            return Err(IO);
        }
        Ok(path)
    }

    // Serialise installers across processes. A crash releases the advisory
    // lock. A leftover staging file is never activation evidence.
    fn begin_write(&self) -> Result<File> {
        let lock = self.dir.join("writer.lock");
        if inspect(&lock)?.is_some_and(|m| !m.is_file()) {
            return Err(IO);
        }
        let guard = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock)
            .map_err(|_| IO)?;
        guard.try_lock().map_err(|_| "License busy. Try again.")?;
        let pending = self.dir.join(PENDING);
        if let Some(m) = inspect(&pending)? {
            if !m.is_file() {
                return Err(IO);
            }
            fs::remove_file(pending).map_err(|_| IO)?;
        }
        Ok(guard)
    }

    pub fn load(&self) -> Result<Option<Receipt>> {
        if !self.exists()? {
            return Ok(None);
        }
        if self.dir.join(PENDING).try_exists().unwrap_or(false) {
            // A concurrent writer may still be staging a valid replacement.
            let _ = self.begin_write();
        }
        let path = self.path()?;
        let file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(IO),
        };
        let mut bytes = Vec::new();
        file.take(LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| IO)?;
        self.trust
            .verify(std::str::from_utf8(&bytes).map_err(|_| super::FORMAT)?)
            .map(Some)
    }

    pub fn install(&self, encoded: &str) -> Result<Receipt> {
        let receipt = self.trust.verify(encoded)?;
        if !self.exists()? {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.recursive(true).create(&self.dir).map_err(|_| IO)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700)).map_err(|_| IO)?;
        }
        let _guard = self.begin_write()?;
        let path = self.path()?;
        let mut file = tempfile::Builder::new()
            .prefix(PENDING)
            .rand_bytes(0)
            .tempfile_in(&self.dir)
            .map_err(|_| IO)?;
        file.write_all(encoded.trim().as_bytes()).map_err(|_| IO)?;
        file.as_file().sync_all().map_err(|_| IO)?;
        file.persist(path).map_err(|_| IO)?;
        self.sync();
        Ok(receipt)
    }

    fn sync(&self) {
        // The rename/unlink has committed even if a filesystem lacks directory fsync.
        #[cfg(unix)]
        if let Ok(dir) = File::open(&self.dir) {
            let _ = dir.sync_all();
        }
    }

    pub fn remove(&self) -> Result<()> {
        if self.exists()? {
            let _guard = self.begin_write()?;
            match fs::remove_file(self.path()?) {
                Ok(()) => self.sync(),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return Err(IO),
            }
        }
        Ok(())
    }
}
