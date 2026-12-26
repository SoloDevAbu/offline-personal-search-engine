// The application executable doubles as a disposable parser. No path, password,
// database or webview crosses this boundary. Only the already-open input handle.
use lopdf::{Document, LoadOptions};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

const MIB: usize = 1024 * 1024;
pub(crate) const INPUT: u64 = 32 * MIB as u64;
const PAGES: usize = 256;
const STREAM: usize = 8 * MIB;
const FLAG: &str = "--offline-pdf-worker";
pub(crate) static WORKER: OnceLock<PathBuf> = OnceLock::new();
pub(crate) static STARTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Aggregate worker count for rescan and cancellation regression tests.
pub fn started() -> usize {
    STARTED.load(std::sync::atomic::Ordering::Relaxed)
}
#[global_allocator]
static HEAP: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);

/// Register only the trusted executable before initializing the desktop.
pub fn init() {
    let flag = std::env::args_os().nth(1);
    let images = flag.as_deref() == Some(crate::photos::FLAG.as_ref());
    let ocr = flag.as_deref() == Some(crate::ocr::FLAG.as_ref());
    let preview = flag.as_deref() == Some(crate::photos::preview::FLAG.as_ref());
    if preview || ocr || images || flag.as_deref() == Some(FLAG.as_ref()) {
        std::panic::set_hook(Box::new(|_| {}));
        if HEAP.set_limit(192 * MIB).is_err() {
            std::process::exit(2);
        }
        #[cfg(unix)]
        {
            // SAFETY: the limit is initialized and applies to this child only.
            let limit = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            unsafe {
                libc::setrlimit(libc::RLIMIT_CORE, &limit);
            }
        }
        // Also bound an orphan if the parent exits during parsing.
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(if ocr {
                65
            } else if images || preview {
                10
            } else {
                6
            }));
            std::process::exit(2);
        });
        let result = if ocr {
            thread::Builder::new()
                .stack_size(8 << 20)
                .spawn(crate::ocr::worker)
                .and_then(|job| {
                    job.join()
                        .unwrap_or_else(|_| Err(std::io::ErrorKind::InvalidData.into()))
                })
        } else if preview {
            crate::photos::preview::worker()
        } else if images {
            crate::photos::worker()
        } else {
            worker()
        };
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    if let Ok(exe) = std::env::current_exe() {
        register(exe);
    }
}

/// Integration harnesses have a separate Cargo-built entry point.
#[doc(hidden)]
pub fn register(exe: PathBuf) {
    let _ = WORKER.set(exe);
}

const STATES: [&str; 8] = [
    "Indexed",
    "Partial",
    "Truncated",
    "Protected",
    "No extractable text",
    "Unsupported",
    "Failed",
    "Resource limit",
];
fn parse(bytes: &[u8], cap: usize) -> (usize, usize, String) {
    let empty = |code| (code, 0, String::new());
    if !bytes.starts_with(b"%PDF-")
        || !bytes[bytes.len().saturating_sub(1024)..]
            .windows(5)
            .any(|w| w == b"%%EOF")
    {
        return empty(6);
    }
    let options = LoadOptions {
        strict: true,
        ..LoadOptions::with_max_decompressed_size(STREAM)
    };
    let doc = match Document::load_mem_with_options(bytes, options) {
        Ok(doc) => doc,
        Err(lopdf::Error::InvalidPassword | lopdf::Error::Decryption(_)) => return empty(3),
        Err(_) => return empty(6),
    };
    // Includes documents with an empty user password. Never extract these.
    if doc.trailer.has(b"Encrypt") || doc.encryption_state.is_some() || doc.is_encrypted() {
        return empty(3);
    }
    let ids = doc.page_iter().take(4097).collect::<Vec<_>>();
    let count = ids.len();
    if count == 0 {
        return empty(6);
    }
    if count > 4096 {
        return empty(5);
    }
    let mut body = String::new();
    let mut truncated = count > PAGES;
    let mut unsupported = false;
    'pages: for page in 1..=count.min(PAGES) {
        if page > 1 {
            if body.len() == cap {
                truncated = true;
                break;
            }
            body.push('\x0c');
        }
        let before = body.len();
        let mut space = None;
        for chunk in doc.extract_text_chunks_with_limit(&[page as u32], STREAM) {
            let Ok(chunk) = chunk else {
                unsupported = true;
                continue;
            };
            for c in chunk.chars() {
                if c == '\u{fffd}' {
                    unsupported = true;
                }
                if c.is_whitespace() || c.is_control() {
                    if matches!(c, '\n' | '\r') {
                        space = Some('\n')
                    } else if space.is_none() {
                        space = Some(' ')
                    }
                    continue;
                }
                let sep = space
                    .take()
                    .filter(|_| !body.is_empty() && !body.ends_with('\x0c'));
                if body.len() + usize::from(sep.is_some()) + c.len_utf8() > cap {
                    truncated = true;
                    break 'pages;
                }
                if let Some(s) = sep {
                    body.push(s)
                }
                body.push(c);
            }
        }
        // Some missing font encodings produce no chunks rather than an error.
        if body.len() == before {
            let ops = doc
                .get_page_content_with_limit(ids[page - 1], STREAM)
                .and_then(|data| lopdf::content::Content::decode(&data));
            unsupported |= ops.map_or(true, |stream| {
                stream
                    .operations
                    .iter()
                    .any(|op| matches!(op.operator.as_str(), "Tj" | "TJ" | "'" | "\""))
            });
        }
    }
    if body.trim().is_empty() {
        body.clear()
    }
    let state = if truncated {
        2
    } else if unsupported {
        if body.is_empty() { 5 } else { 1 }
    } else if body.is_empty() {
        4
    } else {
        0
    };
    (state, count, body)
}

fn worker() -> io::Result<()> {
    let cap = std::env::args_os()
        .nth(2)
        .and_then(|s| s.to_str()?.parse::<usize>().ok())
        .filter(|n| (1..=2 * MIB).contains(n))
        .ok_or(io::ErrorKind::InvalidInput)?;
    let mut input = Vec::new();
    io::stdin().take(INPUT + 1).read_to_end(&mut input)?;
    if input.len() as u64 > INPUT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let (state, count, text) = match std::env::args_os()
        .nth(3)
        .as_deref()
        .and_then(|s| s.to_str())
    {
        None | Some("pdf") => parse(&input, cap),
        Some(kind @ ("docx" | "xlsx" | "pptx")) => crate::office::parse(&input, cap, kind),
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "{state} {count} {}",
        fingerprint(Sha256::digest(&input))
    )?;
    out.write_all(text.as_bytes())?;
    out.flush()
}

pub(crate) fn extract(
    file: File,
    cap: usize,
    stop: &impl Fn() -> bool,
    kind: &str,
) -> Option<(String, Option<String>)> {
    if stop() {
        return None;
    }
    let mut cmd = Command::new(WORKER.get()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .arg(FLAG)
        .arg(cap.to_string())
        .arg(kind)
        .stdin(file)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let pipe = child.stdout.take()?;
    let read = thread::Builder::new().spawn(move || {
        let mut data = String::new();
        pipe.take((cap + 128) as u64)
            .read_to_string(&mut data)
            .ok()?;
        Some(data)
    });
    let ok = wait(
        &mut child,
        &|| read.is_err() || stop(),
        Duration::from_secs(4),
    );
    let data = read.ok()?.join().ok()??;
    if !ok || stop() {
        return None;
    }
    let (header, body) = data.split_once('\n')?;
    let mut fields = header.split_whitespace();
    let state = STATES.get(fields.next()?.parse::<usize>().ok()?)?;
    let pages = fields.next()?.parse::<usize>().ok()?;
    let hash = fields.next()?;
    if pages > 4096
        || hash.len() != 64
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
        || body.len() > cap
    {
        return None;
    }
    Some((
        format!(
            "{}|{pages}|{hash}|{state}",
            if kind == "pdf" { "PDF1" } else { "OFF1" }
        ),
        (!body.is_empty()).then(|| body.to_owned()),
    ))
}

pub(crate) fn fingerprint(hash: sha2::digest::Output<Sha256>) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(64);
    for byte in hash {
        let _ = write!(s, "{byte:02x}");
    }
    s
}

fn wait(child: &mut std::process::Child, stop: &impl Fn() -> bool, timeout: Duration) -> bool {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if !stop() && start.elapsed() < timeout => {
                thread::sleep(Duration::from_millis(5))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    }
}

#[cfg(test)]
mod timeout {
    use super::*;
    #[test]
    fn blocked_input_is_terminated_and_reaped() {
        if std::env::var_os("TEST_BLOCKED_CHILD").is_some() {
            thread::sleep(Duration::from_secs(5));
            return;
        }
        // A stalled child with an open pipe must not hold the reader thread.
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "pdf::timeout::blocked_input_is_terminated_and_reaped",
            ])
            .env("TEST_BLOCKED_CHILD", "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let start = Instant::now();
        assert!(!wait(&mut child, &|| false, Duration::from_millis(25)));
        assert!(child.try_wait().unwrap().is_some());
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
