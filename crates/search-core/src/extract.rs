use std::{
    fs::{self, Metadata},
    io::Read,
    path::Path,
    time::UNIX_EPOCH,
};
use storage::Entry;

pub fn excluded(p: &Path, rules: &str) -> bool {
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    matches!(
        name.as_str(),
        "node_modules"
            | ".git"
            | ".svn"
            | ".hg"
            | "target"
            | "dist"
            | "build"
            | "__pycache__"
            | ".venv"
            | "cache"
            | "caches"
            | ".cache"
            | "appdata"
            | "tmp"
            | "temp"
            | "windows"
            | "system"
            | "system volume information"
            | "program files"
            | "program files (x86)"
            | "library"
            | "$recycle.bin"
            | ".trash"
            | ".trashes"
            | "trash"
            | ".ssh"
            | ".aws"
            | ".gnupg"
            | ".azure"
            | ".kube"
            | ".config"
            | ".npmrc"
            | ".netrc"
            | ".docker"
            | "credentials"
            | "id_rsa"
            | "id_ed25519"
            | "etc"
            | "usr"
            | "proc"
            | "dev"
            | "sys"
            | "private"
            | "var"
            | "com.solodevabu.offlinesearch"
    ) || name.starts_with(".env")
        || name.starts_with("~$")
        || name.starts_with(".~lock.")
        || name.starts_with("foundation.sqlite")
        || name.starts_with(".trash-")
        || [".key", ".pem", ".p12", ".pfx", ".kdbx", ".icloud", ".tmp"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        || rules
            .lines()
            .any(|s| !s.trim().is_empty() && name == s.trim())
}
pub fn unsafe_entry(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0 {
            return true;
        }
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        if m.st_flags() & 0x40000000 != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}
pub fn identity(m: &Metadata) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        format!("{}:{}", m.dev(), m.ino())
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        format!("{}", m.creation_time())
    }
}
pub fn stamp(m: &Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |v| v.as_nanos() as i64)
}
pub(crate) fn kind(ext: &str) -> (&'static str, bool) {
    match ext {
        "txt" | "md" | "markdown" | "csv" | "tsv" | "json" | "xml" | "rs" | "py" | "js" | "jsx"
        | "ts" | "tsx" | "go" | "c" | "h" | "cpp" | "cs" | "java" | "css" | "html" | "sh"
        | "rb" | "swift" | "php" | "toml" | "yaml" | "yml" | "sql" | "kt" => ("document", true),
        "pdf" | "docx" | "doc" | "ppt" | "pptx" | "xls" | "xlsx" | "odt" | "rtf" => {
            ("document", false)
        }
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "heic" | "heif" | "avif" | "webp" | "bmp"
        | "tif" | "tiff" => ("image", false),
        "mp4" | "mov" | "mkv" | "avi" | "webm" => ("video", false),
        "mp3" | "wav" | "flac" | "m4a" | "ogg" => ("audio", false),
        "zip" | "tar" | "gz" | "rar" | "7z" => ("archive", false),
        _ => ("other", false),
    }
}
pub fn extract(
    p: &Path,
    m: &Metadata,
    cap: usize,
    images: bool,
    parsers: &mut crate::photos::Batch,
    stop: impl Fn() -> bool,
) -> Entry {
    let (category, supported) = kind(
        &p.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase(),
    );
    let mut entry = Entry {
        image: None,
        path: p.to_owned(),
        size: m.len() as i64,
        created: m
            .created()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|t| t.as_secs() as i64),
        stamp: stamp(m),
        identity: identity(m),
        category,
        status: "Metadata only".into(),
        text: None,
    };
    let format = document_format(p);
    let photo = images && is_photo(p);
    if (photo || (format.is_some() && cap > 0)) && m.len() > crate::pdf::INPUT {
        entry.status = "Input too large".into();
        return entry;
    }
    if !photo && ((!supported && format.is_none()) || cap == 0) {
        return entry;
    }
    entry.status = "Unreadable".into();
    let Some(mut f) = open(p, &entry.identity) else {
        return entry;
    };
    if photo {
        let result = parsers.parse(f, m.len(), &stop);
        if !stop() && stable(p, m) {
            if let Some((status, metadata)) = result {
                entry.status = status.into();
                entry.image = metadata.map(Box::new);
            } else {
                entry.status = "Parser stopped".into()
            }
        }
        return entry;
    }
    if let Some(kind) = format {
        parsers.close();
        let result = crate::pdf::extract(f, cap, &stop, kind);
        if !stop() && stable(p, m) {
            if let Some((status, text)) = result {
                entry.status = status.into();
                entry.text = text;
            } else {
                entry.status = "Parser stopped".into();
            }
        }
        return entry;
    }
    let mut buf = Vec::new();
    let mut chunk = [0; 16384];
    while buf.len() < cap {
        if stop() {
            return entry;
        }
        let n = chunk.len().min(cap - buf.len());
        match f.read(&mut chunk[..n]) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return entry,
        }
    }
    // An atomic rename can leave the open handle unchanged while the
    // selected path refers to a different file. Retry on next rescan.
    if !p.symlink_metadata().is_ok_and(|now| {
        now.is_file()
            && !unsafe_entry(&now)
            && identity(&now) == entry.identity
            && now.len() == m.len()
            && stamp(&now) == entry.stamp
    }) {
        return entry;
    }
    let truncated = m.len() > cap as u64;
    if truncated
        && let Err(e) = std::str::from_utf8(&buf)
        && e.error_len().is_none()
    {
        buf.truncate(e.valid_up_to());
    }
    let (text, _, errors) = encoding_rs::UTF_8.decode(&buf);
    if errors {
        entry.status = "Invalid encoding".into()
    } else if text.chars().any(|c| c.is_control() && !c.is_whitespace()) {
        entry.status = "Binary".into()
    } else {
        entry.status = if truncated { "Truncated" } else { "Indexed" }.into();
        entry.text = Some(text.into_owned())
    }
    entry
}

pub fn is_photo(p: &Path) -> bool {
    p.extension().is_some_and(|e| {
        [
            "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "svg",
        ]
        .iter()
        .any(|s| e.eq_ignore_ascii_case(s))
    })
}
pub fn is_parsed(p: &Path) -> bool {
    is_photo(p) || is_document(p)
}
pub fn is_document(p: &Path) -> bool {
    document_format(p).is_some()
}
fn document_format(p: &Path) -> Option<&'static str> {
    let ext = p.extension()?;
    ["pdf", "docx", "xlsx", "pptx"]
        .into_iter()
        .find(|kind| ext.eq_ignore_ascii_case(kind))
}
pub fn stable(p: &Path, m: &Metadata) -> bool {
    p.symlink_metadata().is_ok_and(|now| {
        now.is_file()
            && !unsafe_entry(&now)
            && identity(&now) == identity(m)
            && stamp(&now) == stamp(m)
            && now.len() == m.len()
    }) && p.canonicalize().ok().as_deref() == Some(p)
}
pub(crate) fn open(p: &Path, expected: &str) -> Option<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL
        options.custom_flags(0x00200000 | 0x00100000);
    }
    let f = options.open(p).ok()?;
    f.metadata()
        .is_ok_and(|now| now.is_file() && !unsafe_entry(&now) && identity(&now) == expected)
        .then_some(f)
}

// Live reconciliation must catch replacements with identical size and time.
// Only a previously indexed document needs a byte comparison.
pub fn matches_parsed(p: &Path, m: &Metadata, status: &str, active: &dyn Fn() -> bool) -> bool {
    use sha2::{Digest, Sha256};
    if m.len() > crate::pdf::INPUT {
        return status == "Input too large";
    }
    let Some(hash) = status
        .strip_prefix("PDF1|")
        .or_else(|| status.strip_prefix("OFF1|"))
        .or_else(|| status.strip_prefix("IMG1|"))
        .and_then(|s| s.split('|').nth(1))
    else {
        return false;
    };
    if status.ends_with("|Failed") {
        return false;
    }
    let Some(f) = open(p, &identity(m)) else {
        return false;
    };
    let mut f = f.take(m.len());
    let mut buf = [0u8; 32768];
    let mut digest = Sha256::new();
    while active() {
        match f.read(&mut buf) {
            Ok(0) => return stable(p, m) && crate::pdf::fingerprint(digest.finalize()) == hash,
            Ok(n) => digest.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn replacement_during_read_cannot_publish_old_text() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("draft.txt");
        let replacement = tmp.path().join("replacement.txt");
        fs::write(&p, "old content".repeat(4096)).unwrap();
        fs::write(&replacement, "changed").unwrap();
        let calls = Cell::new(0);
        let entry = extract(
            &p,
            &p.metadata().unwrap(),
            65536,
            false,
            &mut Default::default(),
            || {
                calls.set(calls.get() + 1);
                if calls.get() == 2 {
                    fs::rename(&replacement, &p).unwrap();
                }
                false
            },
        );
        assert_eq!(entry.status, "Unreadable");
        assert!(entry.text.is_none());
    }
    #[test]
    fn placeholder_and_key_names_are_excluded() {
        for name in [".note.icloud", "doc.iCloud", "secret.pem", "ID_ED25519"] {
            assert!(excluded(Path::new(name), ""));
        }
    }
}
