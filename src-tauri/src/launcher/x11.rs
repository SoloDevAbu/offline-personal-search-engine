//! On X11 use an event-loop fd source. No hotkey polling thread.
use super::*;
use std::os::fd::AsFd;
use tokio::io::unix::AsyncFd;
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{ConnectionExt, GrabMode, ModMask},
    },
    rust_connection::RustConnection,
};
pub struct Binding(tauri::async_runtime::JoinHandle<()>);
impl Drop for Binding {
    fn drop(&mut self) {
        self.0.abort();
    }
}
pub fn init(_: &AppHandle) {}
pub fn register(app: &AppHandle, combo: &str) -> Result<Binding, String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return Err("Global shortcuts require an X11 session on Linux.".into());
    }
    let (conn, screen) = RustConnection::connect(None).map_err(|_| UNAVAILABLE)?;
    let setup = conn.setup();
    let start = setup.min_keycode;
    let keys = conn
        .get_keyboard_mapping(start, setup.max_keycode - start + 1)
        .map_err(|_| UNAVAILABLE)?
        .reply()
        .map_err(|_| UNAVAILABLE)?;
    let mut mask = ModMask::default();
    let mut symbol = 0;
    for part in combo.split('+') {
        match part {
            "Ctrl" => mask |= ModMask::CONTROL,
            "Alt" => mask |= ModMask::M1,
            "Shift" => mask |= ModMask::SHIFT,
            "Super" => mask |= ModMask::M4,
            "Space" => symbol = 32,
            _ => symbol = part.as_bytes().last().unwrap().to_ascii_lowercase() as u32,
        }
    }
    let code = start
        + keys
            .keysyms
            .chunks(keys.keysyms_per_keycode as usize)
            .position(|v| v.first() == Some(&symbol))
            .ok_or(UNAVAILABLE)? as u8;
    for lock in [
        ModMask::default(),
        ModMask::LOCK,
        ModMask::M2,
        ModMask::LOCK | ModMask::M2,
    ] {
        conn.grab_key(
            false,
            setup.roots[screen].root,
            mask | lock,
            code,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        )
        .map_err(|_| UNAVAILABLE)?
        .check()
        .map_err(|_| CONFLICT)?;
    }
    let handle = app.clone();
    let mut down = false;
    let mut released = None;
    let rt = tauri::async_runtime::handle();
    let _enter = rt.inner().enter();
    let owned = conn
        .stream()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|_| UNAVAILABLE)?;
    // SAFETY: the registration exclusively owns this dup for its whole lifetime.
    let fd = unsafe { AsyncFd::register(owned) }.map_err(|_| UNAVAILABLE)?;
    let key = combo.to_string();
    Ok(Binding(tauri::async_runtime::spawn(async move {
        while let Ok(mut ready) = fd.readable().await {
            ready.clear_ready();
            loop {
                match conn.poll_for_event() {
                    Ok(Some(Event::KeyPress(e))) if e.detail == code => {
                        if !down && released != Some(e.time) {
                            let app = handle.clone();
                            let target = key.clone();
                            let _ = handle.run_on_main_thread(move || {
                                if CURRENT
                                    .with_borrow(|s| s.binding.is_some() && s.value.key == target)
                                {
                                    toggle(&app);
                                }
                            });
                        }
                        down = true;
                    }
                    Ok(Some(Event::KeyRelease(e))) if e.detail == code => {
                        down = false;
                        released = Some(e.time);
                    }
                    Ok(Some(_)) => (),
                    Ok(None) => break,
                    Err(_) => return,
                }
            }
        }
    })))
}
