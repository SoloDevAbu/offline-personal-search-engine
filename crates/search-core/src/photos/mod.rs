// A short batch amortizes startup. Requests are strictly sequential. No paths,
// filesystem commands, or access to the database cross the worker protocol.
mod colors;
mod decode;
use crate::pdf::{INPUT, STARTED, WORKER, fingerprint};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        atomic::Ordering,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};
use storage::images::Photo;
pub const FLAG: &str = "--offline-image-worker";
const RESPONSE: u64 = 8192;
const COUNT: usize = 32;
const BYTES: u64 = 128 << 20;
type Response = (String, u8, Option<Photo>);
const STATES: [&str; 6] = [
    "Indexed",
    "Dimensions only",
    "Pixel limit",
    "Color unavailable",
    "Failed",
    "Unsupported",
];

pub(super) fn worker() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut budget = BYTES;
    for _ in 0..COUNT {
        let mut header = [0; 4];
        if std::io::BufRead::fill_buf(&mut input)?.is_empty() {
            break;
        }
        input.read_exact(&mut header)?;
        let size = u32::from_le_bytes(header) as u64;
        if size > INPUT.min(budget) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        budget -= size;
        let mut data = vec![0; size as usize];
        input.read_exact(&mut data)?;
        let hash = fingerprint(Sha256::digest(&data));
        let (state, photo) = decode::read(&data);
        serde_json::to_writer(&mut out, &(hash, state, photo))?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    Ok(())
}

struct Process {
    child: Child,
    input: mpsc::SyncSender<(File, u64)>,
    output: mpsc::Receiver<Response>,
    pump: Option<thread::JoinHandle<()>>,
    start: Instant,
    count: usize,
    bytes: u64,
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Close the request channel before joining the pipe thread.
        let (closed, _) = mpsc::sync_channel(0);
        self.input = closed;
        if let Some(pump) = self.pump.take() {
            let _ = pump.join();
        }
    }
}
impl Process {
    fn new() -> Option<Self> {
        let mut cmd = Command::new(WORKER.get()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let child = cmd
            .arg(FLAG)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        STARTED.fetch_add(1, Ordering::Relaxed);
        let (input, files) = mpsc::sync_channel::<(File, u64)>(1);
        let (replies, output) = mpsc::sync_channel(1);
        let mut process = Self {
            child,
            input,
            output,
            pump: None,
            start: Instant::now(),
            count: 0,
            bytes: 0,
        };
        let mut to = process.child.stdin.take()?;
        let mut from = io::BufReader::new(process.child.stdout.take()?);
        process.pump = Some(
            thread::Builder::new()
                .spawn(move || {
                    use std::io::BufRead;
                    for (file, n) in files {
                        if to.write_all(&(n as u32).to_le_bytes()).is_err()
                            || io::copy(&mut file.take(n), &mut to).ok() != Some(n)
                        {
                            break;
                        }
                        let mut buf = Vec::new();
                        if from
                            .by_ref()
                            .take(RESPONSE)
                            .read_until(b'\n', &mut buf)
                            .is_err()
                            || !buf.ends_with(b"\n")
                        {
                            break;
                        }
                        let Ok(reply) = serde_json::from_slice(&buf) else {
                            break;
                        };
                        if replies.send(reply).is_err() {
                            break;
                        }
                    }
                })
                .ok()?,
        );
        Some(process)
    }
    fn request(&mut self, file: File, n: u64, stop: &impl Fn() -> bool) -> Option<Response> {
        self.count += 1;
        self.bytes += n;
        self.input.try_send((file, n)).ok()?;
        let start = Instant::now();
        while !stop() && start.elapsed() < Duration::from_secs(4) {
            match self.output.recv_timeout(Duration::from_millis(5)) {
                Ok(reply) => return Some(reply),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => (),
            }
        }
        None
    }
}

#[derive(Default)]
pub(crate) struct Batch(Option<Process>);
impl Batch {
    pub(crate) fn close(&mut self) {
        self.0 = None
    }
    pub(crate) fn parse(
        &mut self,
        file: File,
        size: u64,
        stop: &impl Fn() -> bool,
    ) -> Option<(String, Option<Photo>)> {
        if size > INPUT || stop() {
            return None;
        }
        if self.0.as_ref().is_some_and(|p| {
            p.count == COUNT
                || p.bytes + size > BYTES
                || p.start.elapsed() >= Duration::from_secs(4)
        }) {
            self.close()
        }
        if self.0.is_none() {
            self.0 = Some(Process::new()?)
        }
        let result = self.0.as_mut()?.request(file, size, stop);
        let Some((hash, state, photo)) = result else {
            self.close();
            return None;
        };
        if hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || photo.as_ref().is_some_and(|p| {
                p.palette.len() > 5
                    || p.palette
                        .iter()
                        .any(|c| c.rgb > 0xffffff || c.weight > 10000)
                    || p.width == 0
                    || p.height == 0
                    || !(1..=8).contains(&p.rotation)
            })
        {
            self.close();
            return None;
        }
        Some((
            format!("IMG1|0|{hash}|{}", STATES.get(state as usize)?),
            photo,
        ))
    }
}
