//! Local preferences and event-driven OS notifications. No polling or power assertions.
use super::{CommandResult, Index, Snapshot, Updates};
use search_core::{Engine, ResourceMode, ResourcePreferences};
use std::{
    io::Read,
    path::Path,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tauri::{AppHandle, Manager};

struct Settings(Mutex<std::path::PathBuf>);
fn load(path: &Path) -> std::io::Result<ResourcePreferences> {
    let f = std::fs::File::open(path)?;
    Ok(serde_json::from_reader(f.take(512))?)
}
fn save(path: &Path, prefs: &ResourcePreferences) -> std::io::Result<()> {
    let temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer(temp.as_file(), prefs)?;
    temp.persist(path)?;
    Ok(())
}
pub fn init(app: &tauri::App, engine: &Index, dir: &Path) {
    let path = dir.join("resources.v1");
    match load(&path) {
        Ok(p) => engine.set_resources(p),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        // A damaged preference must not silently restart paused tasks.
        Err(_) => engine.set_resources(ResourcePreferences {
            paused: true,
            ..Default::default()
        }),
    }
    app.manage(Settings(Mutex::new(path)));
    native::start(Arc::downgrade(engine));
}
#[tauri::command]
pub async fn background_preferences(
    app: AppHandle,
    preferences: ResourcePreferences,
) -> CommandResult<Snapshot> {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = app.state::<Settings>();
        let path = settings.0.lock().unwrap();
        save(&path, &preferences).map_err(|_| "Unable to save resource settings")?;
        let engine = app.state::<Index>();
        engine.set_resources(preferences);
        engine.snapshot().map_err(|_| "Cannot read index".into())
    })
    .await
    .map_err(|_| "Settings unavailable")?
}
#[tauri::command]
pub fn idle_window(app: AppHandle, hidden: bool) {
    let updates = app.state::<Updates>().inner().clone();
    updates
        .hidden
        .store(hidden, std::sync::atomic::Ordering::Release);
    let engine = app.state::<Index>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if hidden {
            if updates.hidden.load(std::sync::atomic::Ordering::Acquire) {
                engine.release_idle();
            }
        } else if let Ok(s) = engine.snapshot() {
            updates.publish(s);
        }
    });
}
pub fn retention(engine: &Engine) -> Duration {
    retention_with_pressure(engine, native::pressure())
}
fn retention_with_pressure(engine: &Engine, pressure: bool) -> Duration {
    if pressure {
        engine.release_idle();
        return Duration::ZERO;
    }
    Duration::from_secs(match engine.resources().effective {
        ResourceMode::Performance => 15,
        ResourceMode::Balanced => 8,
        ResourceMode::BatterySaver => 2,
    })
}

#[cfg(target_os = "linux")]
mod native {
    use super::*;
    use gio::prelude::*;
    use std::{
        cell::RefCell,
        sync::atomic::{AtomicBool, Ordering},
    };
    thread_local! {
        static POWER:RefCell<Option<gio::DBusProxy>>=const{RefCell::new(None)};
        static MEMORY:RefCell<Option<gio::MemoryMonitor>>=const{RefCell::new(None)};
    }
    static PRESSURE: AtomicBool = AtomicBool::new(false);
    pub fn pressure() -> bool {
        PRESSURE.swap(false, Ordering::AcqRel)
    }
    fn update(proxy: &gio::DBusProxy, engine: &Weak<Engine>) {
        if let Some(e) = engine.upgrade() {
            let state = proxy
                .cached_property("OnBattery")
                .and_then(|v| v.get::<bool>());
            tauri::async_runtime::spawn_blocking(move || e.power_source(state));
        }
    }
    pub fn start(engine: Weak<Engine>) {
        let monitor = gio::MemoryMonitor::dup_default();
        let weak = engine.clone();
        monitor.connect_low_memory_warning(move |_, _| {
            PRESSURE.store(true, Ordering::Release);
            if let Some(e) = weak.upgrade() {
                tauri::async_runtime::spawn_blocking(move || e.release_idle());
            }
        });
        MEMORY.set(Some(monitor));
        gio::DBusProxy::for_bus(
            gio::BusType::System,
            gio::DBusProxyFlags::DO_NOT_AUTO_START,
            None,
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower",
            "org.freedesktop.UPower",
            None::<&gio::Cancellable>,
            move |result| {
                let Ok(proxy) = result else { return };
                update(&proxy, &engine);
                proxy.connect_local("g-properties-changed", false, move |args| {
                    if let Ok(p) = args[0].get::<gio::DBusProxy>() {
                        update(&p, &engine)
                    }
                    None
                });
                POWER.set(Some(proxy));
            },
        );
    }
}
// Wry adjusts WebView2 bounds on WM_SIZE but skips SIZE_MINIMIZED. Hiding
// only the child controller informs Chromium of the real visibility change.
// The native window, command channels and page stay alive throughout.
#[cfg(any(windows, test))]
#[derive(Default)]
pub(super) struct Minimized(std::sync::atomic::AtomicBool);

#[cfg(any(windows, test))]
impl Minimized {
    fn sync(&self, minimized: bool, apply: impl FnOnce(bool) -> bool) {
        use std::sync::atomic::Ordering;
        let previous = self.0.swap(minimized, Ordering::AcqRel);
        if previous != minimized && !apply(minimized) {
            // Retry a failed dispatch on the next event. Do not undo a
            // reentrant state change while calling the native controller.
            let _ =
                self.0
                    .compare_exchange(minimized, previous, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}

#[cfg(any(windows, test))]
pub(super) fn sync_controller(window: &tauri::Window, event: &tauri::WindowEvent) {
    use tauri::WindowEvent::{Focused, Resized, ScaleFactorChanged};
    if window.label() != "main"
        || !matches!(
            event,
            Resized(_) | Focused(true) | ScaleFactorChanged { .. }
        )
    {
        return;
    }
    let Some(updates) = window.try_state::<Updates>() else {
        return;
    };
    // Recheck IsIconic rather than trusting stale dimensions. A restore
    // from launcher handoff or a scale change may not change the bounds.
    let minimized = window.is_minimized().unwrap_or(false);
    updates.minimized.sync(minimized, |hide| {
        let Some(main) = window.get_webview_window("main") else {
            return false;
        };
        let view: &tauri::Webview = main.as_ref();
        let result = if hide { view.hide() } else { view.show() };
        #[cfg(feature = "probe")]
        if result.is_ok() {
            println!("CONTROLLER_HIDDEN {hide}");
        }
        result.is_ok()
    });
}

#[test]
fn controller_retries_on_focus_and_reuses_the_same_window() {
    let state = Minimized::default();
    let mut changes = Vec::new();
    for minimized in [false, true, true, false, false, true] {
        state.sync(minimized, |hide| {
            changes.push(hide);
            true
        });
    }
    assert_eq!(changes, [true, false, true]);
    state.sync(false, |_| false);
    state.sync(false, |hide| {
        changes.push(hide);
        true
    });
    assert_eq!(changes, [true, false, true, false]);
    state.sync(true, |_| {
        state.sync(false, |_| true);
        true
    });
    state.sync(false, |_| panic!("already restored"));
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{ffi::c_void, sync::OnceLock};
    use windows_sys::Win32::{
        System::{
            Power::*,
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            SystemServices::GUID_ACDC_POWER_SOURCE,
        },
        UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK,
    };
    static OWNER: OnceLock<Weak<Engine>> = OnceLock::new();
    struct Subscription(isize);
    impl Drop for Subscription {
        fn drop(&mut self) {
            // SAFETY: the handle was returned by PowerSettingRegisterNotification.
            unsafe {
                PowerSettingUnregisterNotification(self.0);
            }
        }
    }
    thread_local! {static WATCH:std::cell::RefCell<Option<Subscription>>=const{std::cell::RefCell::new(None)};}
    fn sample() -> Option<bool> {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: the OS fills a stack-allocated output structure.
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return None;
        }
        match status.ACLineStatus {
            0 => Some(true),
            1 => Some(false),
            _ => None,
        }
    }
    unsafe extern "system" fn event(_: *const c_void, _: u32, _: *const c_void) -> u32 {
        if let Some(e) = OWNER.get().and_then(Weak::upgrade) {
            tauri::async_runtime::spawn_blocking(move || e.power_source(sample()));
        }
        0
    }
    pub fn start(engine: Weak<Engine>) {
        if let Some(e) = engine.upgrade() {
            e.power_source(sample());
        }
        let _ = OWNER.set(engine);
        let mut params = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(event),
            Context: std::ptr::null_mut(),
        };
        let mut handle = std::ptr::null_mut();
        // SAFETY: Windows copies the callback registration. It receives no
        // borrowed context, and the callback uses only a weak process handle.
        if unsafe {
            PowerSettingRegisterNotification(
                &GUID_ACDC_POWER_SOURCE,
                DEVICE_NOTIFY_CALLBACK,
                std::ptr::from_mut(&mut params).cast(),
                &mut handle,
            )
        } == 0
        {
            WATCH.set(Some(Subscription(handle as isize)));
        }
    }
    pub fn pressure() -> bool {
        let mut memory = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: correctly sized caller-owned buffer, queried only at dismissal.
        unsafe { GlobalMemoryStatusEx(&mut memory) != 0 && memory.dwMemoryLoad >= 90 }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use std::{
        ffi::{c_char, c_void},
        sync::OnceLock,
    };
    type Ref = *const c_void;
    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPSCopyPowerSourcesInfo() -> Ref;
        fn IOPSGetProvidingPowerSourceType(info: Ref) -> Ref;
        fn IOPSNotificationCreateRunLoopSource(callback: extern "C" fn(Ref), context: Ref) -> Ref;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringGetCString(value: Ref, out: *mut c_char, len: isize, encoding: u32) -> u8;
        fn CFRelease(value: Ref);
        fn CFRunLoopGetMain() -> Ref;
        fn CFRunLoopAddSource(run_loop: Ref, source: Ref, mode: Ref);
        fn CFRunLoopRemoveSource(run_loop: Ref, source: Ref, mode: Ref);
        static kCFRunLoopCommonModes: Ref;
    }
    static OWNER: OnceLock<Weak<Engine>> = OnceLock::new();
    struct Subscription(Ref);
    impl Drop for Subscription {
        fn drop(&mut self) {
            // SAFETY: matching remove and release of the owned run-loop source.
            unsafe {
                CFRunLoopRemoveSource(CFRunLoopGetMain(), self.0, kCFRunLoopCommonModes);
                CFRelease(self.0);
            }
        }
    }
    thread_local! {static WATCH:std::cell::RefCell<Option<Subscription>>=const{std::cell::RefCell::new(None)};}
    fn sample() -> Option<bool> {
        let mut buf = [0u8; 64];
        // SAFETY: type is borrowed from the owned snapshot. Copy it before
        // release, passing the exact stack buffer capacity and UTF-8 encoding.
        unsafe {
            let info = IOPSCopyPowerSourcesInfo();
            if info.is_null() {
                return None;
            }
            let kind = IOPSGetProvidingPowerSourceType(info);
            let valid = !kind.is_null()
                && CFStringGetCString(kind, buf.as_mut_ptr().cast(), 64, 0x08000100) != 0;
            CFRelease(info);
            if !valid {
                return None;
            }
        }
        match buf.split(|b| *b == 0).next()? {
            b"AC Power" => Some(false),
            b"Battery Power" | b"UPS Power" => Some(true),
            _ => None,
        }
    }
    extern "C" fn event(_: Ref) {
        if let Some(e) = OWNER.get().and_then(Weak::upgrade) {
            tauri::async_runtime::spawn_blocking(move || e.power_source(sample()));
        }
    }
    pub fn start(engine: Weak<Engine>) {
        let _ = OWNER.set(engine);
        // SAFETY: static callback with no borrowed context, installed on main.
        unsafe {
            let source = IOPSNotificationCreateRunLoopSource(event, std::ptr::null());
            if !source.is_null() {
                CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
                WATCH.set(Some(Subscription(source)));
            }
        }
        event(std::ptr::null());
    }
    pub fn pressure() -> bool {
        false
    }
}

#[test]
fn saved_policy_and_retention_are_independent_of_index_content() {
    let dir = tempfile::tempdir().unwrap();
    let e = Engine::open(dir.path()).unwrap();
    let file = dir.path().join("resources.v1");
    assert_eq!(retention_with_pressure(&e, false).as_secs(), 8);
    assert_eq!(retention_with_pressure(&e, true), Duration::ZERO);
    for (mode, seconds) in [
        (ResourceMode::Performance, 15),
        (ResourceMode::BatterySaver, 2),
    ] {
        let prefs = ResourcePreferences {
            mode,
            automatic: true,
            paused: true,
        };
        save(&file, &prefs).unwrap();
        e.set_resources(load(&file).unwrap());
        assert_eq!(e.resources().preferences, prefs);
        assert_eq!(retention_with_pressure(&e, false).as_secs(), seconds);
    }
    std::fs::write(&file, "wrong").unwrap();
    assert!(load(&file).is_err());
}
