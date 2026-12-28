//! All registration and teardown happens on the native event-loop thread.
use super::*;
use serde::Serialize;
use std::{
    cell::RefCell,
    io::{Read, Write},
    path::Path,
};

const SUGGESTED: &str = if cfg!(target_os = "macos") {
    "Shift+Super+Space"
} else {
    "Ctrl+Alt+Space"
};
const CONFLICT: &str = "This shortcut is already in use. Try a different combination.";
const UNAVAILABLE: &str = "The system could not register this shortcut. Check system shortcuts and try another combination.";

#[derive(Clone, Serialize)]
pub struct Preference {
    enabled: bool,
    key: String,
    suggested: &'static str,
    error: Option<String>,
}
impl Default for Preference {
    fn default() -> Self {
        Self {
            enabled: false,
            key: SUGGESTED.into(),
            suggested: SUGGESTED,
            error: None,
        }
    }
}
fn validate(combo: &str) -> Result<(), String> {
    let mut parts = combo.split('+').collect::<Vec<_>>();
    let key = parts.pop().unwrap_or("");
    let valid = key == "Space"
        || key
            .strip_prefix("Key")
            .is_some_and(|c| c.len() == 1 && c.as_bytes()[0].is_ascii_uppercase())
        || key
            .strip_prefix("Digit")
            .is_some_and(|c| c.len() == 1 && c.as_bytes()[0].is_ascii_digit());
    let order = ["Ctrl", "Alt", "Shift", "Super"];
    let canonical = order
        .into_iter()
        .filter(|m| parts.contains(m))
        .collect::<Vec<_>>();
    if !valid || parts != canonical || !parts.iter().any(|&m| m != "Shift") {
        return Err("Use Ctrl, Alt or Command with a letter, number or Space.".into());
    }
    Ok(())
}
fn load(path: &Path) -> Result<(bool, String), String> {
    let mut text = String::new();
    let bad = "Cannot read the saved shortcut. Reset it in Settings.";
    match std::fs::File::open(path) {
        Ok(f) => {
            f.take(65).read_to_string(&mut text).map_err(|_| bad)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((false, SUGGESTED.into())),
        Err(_) => return Err(bad.into()),
    }
    let (flag, key) = text.split_once('\n').ok_or(bad)?;
    if !matches!(flag, "0" | "1") {
        return Err(bad.into());
    }
    validate(key)?;
    Ok((flag == "1", key.into()))
}
fn save(path: &Path, enable: bool, key: &str) -> std::io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    write!(temp, "{}\n{}", u8::from(enable), key)?;
    temp.persist(path)?;
    Ok(())
}
struct Shortcut<B> {
    value: Preference,
    binding: Option<B>,
}
impl<B> Default for Shortcut<B> {
    fn default() -> Self {
        Self {
            value: Preference::default(),
            binding: None,
        }
    }
}
impl<B> Shortcut<B> {
    fn replace(
        &mut self,
        enabled: bool,
        key: String,
        register: impl FnOnce(&str) -> Result<B, String>,
        persist: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        validate(&key)?;
        let reuse = enabled && self.binding.is_some() && self.value.key == key;
        // Keep the old grab until both registration and atomic persistence succeed.
        let next = if enabled && !reuse {
            Some(register(&key)?)
        } else {
            None
        };
        persist()?;
        if !reuse {
            self.binding = next;
        }
        self.value = Preference {
            enabled,
            key,
            ..Default::default()
        };
        Ok(())
    }
}
thread_local! {static CURRENT:RefCell<Shortcut<native::Binding>>=RefCell::default();}
pub fn start(app: &AppHandle) {
    native::init(app);
    let path = app.state::<PathBuf>().join("shortcut.v1");
    CURRENT.with_borrow_mut(|s| {
        let result = load(&path).and_then(|(enabled, key)| {
            s.value.key = key.clone();
            s.replace(enabled, key, |k| native::register(app, k), || Ok(()))
        });
        s.value.error = result.err();
    });
}
pub fn stop() {
    CURRENT.with_borrow_mut(|s| s.binding = None);
}

#[tauri::command]
pub async fn shortcut(
    app: AppHandle,
    enabled: Option<bool>,
    key: Option<String>,
) -> Result<Preference, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = CURRENT.with_borrow_mut(|s| {
            if let (Some(enable), Some(key)) = (enabled, key) {
                let path = handle.state::<PathBuf>().join("shortcut.v1");
                s.replace(
                    enable,
                    key.clone(),
                    |k| native::register(&handle, k),
                    || {
                        save(&path, enable, &key)
                            .map_err(|_| "Could not save shortcut settings.".to_owned())
                    },
                )?;
                if !enable {
                    dismiss(&handle, None, false);
                }
            }
            Ok(s.value.clone())
        });
        let _ = tx.send(result);
    })
    .map_err(|_| UNAVAILABLE)?;
    rx.await.map_err(|_| UNAVAILABLE)?
}

#[cfg(not(target_os = "linux"))]
mod native {
    use super::*;
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
    use std::rc::Rc;
    pub struct Binding {
        manager: Rc<GlobalHotKeyManager>,
        key: HotKey,
    }
    impl Drop for Binding {
        fn drop(&mut self) {
            let _ = self.manager.unregister(self.key);
        }
    }
    thread_local! {static MANAGER:RefCell<Option<Rc<GlobalHotKeyManager>>>=const {RefCell::new(None)};}
    pub fn init(app: &AppHandle) {
        let app = app.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state != HotKeyState::Pressed {
                return;
            }
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                let active = CURRENT
                    .with_borrow(|s| s.binding.as_ref().is_some_and(|b| b.key.id() == event.id));
                if active {
                    toggle(&handle);
                }
            });
        }));
    }
    pub fn register(_app: &AppHandle, combo: &str) -> Result<Binding, String> {
        let key = combo.parse::<HotKey>().map_err(|_| UNAVAILABLE)?;
        MANAGER.with_borrow_mut(|slot| {
            if slot.is_none() {
                *slot = Some(Rc::new(
                    GlobalHotKeyManager::new().map_err(|_| UNAVAILABLE)?,
                ));
            }
            let manager = slot.as_ref().unwrap().clone();
            manager.register(key).map_err(|e| match e {
                global_hotkey::Error::AlreadyRegistered(_) => CONFLICT,
                _ => UNAVAILABLE,
            })?;
            Ok(Binding { manager, key })
        })
    }
}

#[cfg(target_os = "linux")]
#[path = "x11.rs"]
mod native;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_conflict_persistence_and_release() {
        for key in [
            "KeyK",
            "Shift+KeyK",
            "Ctrl+Ctrl+Space",
            "Alt+Enter",
            "Ctrl+F1",
            "Ctrl+KeyK+KeyL",
        ] {
            assert!(validate(key).is_err())
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shortcut.v1");
        assert!(!load(&path).unwrap().0);
        let mut s = Shortcut::default();
        let count = std::rc::Rc::new(());
        s.replace(
            true,
            SUGGESTED.into(),
            |_| Ok(count.clone()),
            || save(&path, true, SUGGESTED).map_err(|e| e.to_string()),
        )
        .unwrap();
        assert_eq!(load(&path).unwrap(), (true, SUGGESTED.into()));
        assert!(
            s.replace(
                true,
                "Ctrl+KeyK".into(),
                |_| Err(CONFLICT.into()),
                || panic!()
            )
            .is_err()
        );
        assert!(
            s.replace(
                true,
                "Alt+Space".into(),
                |_| Ok(count.clone()),
                || Err("disk".into())
            )
            .is_err()
        );
        assert_eq!(std::rc::Rc::strong_count(&count), 2);
        assert_eq!(s.value.key, SUGGESTED);
        s.replace(false, SUGGESTED.into(), |_| panic!(), || Ok(()))
            .unwrap();
        assert_eq!(std::rc::Rc::strong_count(&count), 1);
    }
}
