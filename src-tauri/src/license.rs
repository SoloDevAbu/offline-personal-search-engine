//! Only the main window has access to activation and browser handoff.
use super::{CommandResult, launcher};
use licensing::{Receipt, Store, Trust};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Manager};

// Reviewed deployment inputs. Never populate with private keys, API tokens or
// user-provided URLs. Distribution cannot be changed by the running process.
#[cfg(feature = "commercial")]
use crate::distribution::RELEASE_KEYS;

#[cfg(all(feature = "commercial", feature = "probe"))]
compile_error!("Commercial and verification builds must be separate");
const OFFICIAL_HOSTS: &[&str] = &[];
const PRODUCT_URL: &str = "";
const SUPPORT_URL: &str = "";

fn approved<'a>(url: &'a str, hosts: &[&str]) -> Option<&'a str> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    // Only canonical ASCII hosts and simple static paths. No credentials,
    // ports, query, fragments, escapes or redirect parameters.
    if host.is_empty()
        || !hosts.contains(&host)
        || !host
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'.'))
        || path.split('/').any(|p| matches!(p, "." | ".."))
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'-' | b'_' | b'.'))
    {
        return None;
    }
    Some(url)
}

fn browse(url: &str) -> CommandResult<()> {
    let url = approved(url, OFFICIAL_HOSTS).ok_or("This Abu Store link is not configured.")?;
    #[cfg(windows)]
    let opened = {
        let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated fixed https URL with no arguments, valid for this call.
        unsafe {
            use std::ptr::{null, null_mut};
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                null_mut(),
                null(),
                wide.as_ptr(),
                null(),
                null(),
                1,
            ) as isize
                > 32
        }
    };
    #[cfg(not(windows))]
    let opened = {
        use std::process::{Command, Stdio};
        Command::new(if cfg!(target_os = "macos") {
            "/usr/bin/open"
        } else {
            "xdg-open"
        })
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    };
    opened
        .then_some(())
        .ok_or_else(|| "Could not open the system browser.".into())
}

pub struct Access {
    store: Mutex<Store>,
    allowed: AtomicBool,
    trust: Trust,
}

const REQUIRED: &str = "Activate your license in Settings → License and purchases to search.";
impl Access {
    pub fn open(dir: &Path) -> Self {
        #[cfg(feature = "commercial")]
        let trust =
            Trust::commercial(RELEASE_KEYS).expect("Invalid commercial public key configuration");
        #[cfg(not(feature = "commercial"))]
        let trust = Trust::development();
        #[cfg(feature = "probe")]
        let probe = dir.join("verification");
        #[cfg(feature = "probe")]
        let dir = probe.as_path();
        Self::new(Store::new(dir, trust), trust)
    }

    fn new(store: Store, trust: Trust) -> Self {
        let enabled = trust.allows_search(false) || matches!(store.load(), Ok(Some(_)));
        Self {
            store: Mutex::new(store),
            allowed: AtomicBool::new(enabled),
            trust,
        }
    }

    fn require(&self) -> CommandResult<()> {
        self.allowed
            .load(Ordering::Acquire)
            .then_some(())
            .ok_or_else(|| REQUIRED.into())
    }

    fn apply(&self, op: Operation, code: Option<String>) -> CommandResult<Status> {
        let store = self
            .store
            .lock()
            .map_err(|_| "License unavailable. Restart the application.")?;
        let result = match op {
            Operation::Install => Ok(Some(store.install(&code.ok_or("Enter a license.")?)?)),
            Operation::Remove => {
                store.remove()?;
                Ok(None)
            }
            Operation::Status => store.load(),
            _ => return Err("Unsupported license action.".into()),
        };
        self.allowed.store(
            self.trust.allows_search(matches!(result, Ok(Some(_)))),
            Ordering::Release,
        );
        let error = result.as_ref().err().copied();
        Ok(Status {
            receipt: result.ok().flatten(),
            error,
            development: self.trust.allows_search(false),
            purchase: approved(PRODUCT_URL, OFFICIAL_HOSTS).is_some(),
            support: approved(SUPPORT_URL, OFFICIAL_HOSTS).is_some(),
        })
    }
}

#[inline]
pub fn require(app: &AppHandle) -> CommandResult<()> {
    if cfg!(feature = "commercial") {
        app.state::<Access>().require()?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub enum Operation {
    Status,
    Install,
    Remove,
    Purchase,
    Support,
}
#[derive(Serialize)]
pub struct Status {
    receipt: Option<Receipt>,
    error: Option<&'static str>,
    development: bool,
    purchase: bool,
    support: bool,
}

#[tauri::command]
pub async fn license(
    app: AppHandle,
    op: Operation,
    code: Option<String>,
) -> CommandResult<Option<Status>> {
    tauri::async_runtime::spawn_blocking(move || {
        match op {
            Operation::Purchase => browse(PRODUCT_URL)?,
            Operation::Support => browse(SUPPORT_URL)?,
            _ => {
                let gate = app.state::<Access>();
                let before = gate.allowed.load(Ordering::Acquire);
                let status = gate.apply(op, code)?;
                if before != gate.allowed.load(Ordering::Acquire) {
                    launcher::revoke(&app);
                }
                return Ok(Some(status));
            }
        }
        Ok(None)
    })
    .await
    .map_err(|_| "License operation failed.")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destinations_are_static_https_only() {
        let hosts = ["store.example"];
        assert!(
            approved(
                "https://store.example/products/offline-personal-search",
                &hosts
            )
            .is_some()
        );
        for link in [
            "",
            "http://store.example/",
            "https://store.example.evil/",
            "https://store.example@evil/",
            "file:///",
            "https://store.example:444/",
            "https://store.example/?redirect=evil",
            "https://store.example/../",
            "https://store.example/%2e",
            "https://store.example/\\evil",
        ] {
            assert!(approved(link, &hosts).is_none());
        }
    }
    #[test]
    fn licensing_does_not_modify_the_index_or_consent() {
        use std::fs;
        let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let folder = dir.path().join("work");
        fs::create_dir(&folder).unwrap();
        let original = folder.join("sample.md");
        fs::write(&original, "privacyfixture").unwrap();
        let home = dir.path().join("db");
        let engine = search_core::Engine::open(&home).unwrap();
        engine.configure("Dark", 32768, "ext:log").unwrap();
        engine.add(&folder).unwrap();
        engine.drain(|_| {}).unwrap();
        let q = storage::search::Query {
            text: "privacyfixture".into(),
            ..Default::default()
        };
        let id = engine.search(&q).unwrap().rows[0].id;
        let before = serde_json::to_value(engine.snapshot().unwrap()).unwrap();
        let access = Access::open(&home);
        access
            .apply(
                Operation::Install,
                Some(include_str!("../../crates/licensing/fixtures/bundle.txt").into()),
            )
            .unwrap();
        access.apply(Operation::Remove, None).unwrap();
        let after = serde_json::to_value(engine.snapshot().unwrap()).unwrap();
        for k in [
            "privacy",
            "locations",
            "ocr",
            "semantic",
            "visual",
            "cap",
            "images",
            "exclusions",
            "theme",
            "total",
        ] {
            assert_eq!(before[k], after[k], "{k}");
        }
        assert_eq!(engine.search(&q).unwrap().rows[0].id, id);
        assert_eq!(fs::read_to_string(original).unwrap(), "privacyfixture");
    }

    #[test]
    fn development_never_locks_search_and_status_is_redacted() {
        let dir = tempfile::tempdir().unwrap();
        let access = Access::open(dir.path());
        access.require().unwrap();
        let sample = include_str!("../../crates/licensing/fixtures/individual.txt");
        let status = access
            .apply(Operation::Install, Some(sample.to_string()))
            .unwrap();
        let output = serde_json::to_string(&status).unwrap();
        assert!(
            output.contains("1729") && !output.contains("example-") && !output.contains("abu1")
        );
        assert!(
            access
                .apply(Operation::Install, Some("bad".into()))
                .is_err()
        );
        assert!(
            access
                .apply(Operation::Status, None)
                .unwrap()
                .receipt
                .is_some()
        );
        access.apply(Operation::Remove, None).unwrap();
        access.require().unwrap();
    }
}
