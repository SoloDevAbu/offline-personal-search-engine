//! Best effort only. Never reclaim focus after an outside click or an Open.
pub type Restore = Box<dyn FnOnce() + Send>;

#[cfg(windows)]
pub fn previous() -> Option<Restore> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
    };
    let mut owner = 0;
    // SAFETY: no pointers are dereferenced here. Win32 validates each opaque
    // handle. Check the owning process again before requesting activation.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() || unsafe { GetWindowThreadProcessId(hwnd, &mut owner) } == 0 {
        return None;
    }
    let address = hwnd as isize;
    Some(Box::new(move || {
        let mut now = 0;
        let mut target = 0;
        // SAFETY: each output points at a local u32 for the duration of the call.
        unsafe {
            let foreground = GetForegroundWindow();
            GetWindowThreadProcessId(foreground, &mut now);
            let previous = address as *mut std::ffi::c_void;
            GetWindowThreadProcessId(previous, &mut target);
            if owner == target && (foreground.is_null() || now == std::process::id()) {
                SetForegroundWindow(previous);
            }
        }
    }))
}
#[cfg(target_os = "macos")]
pub fn previous() -> Option<Restore> {
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    if NSRunningApplication::currentApplication().isActive() {
        return None;
    }
    Some(Box::new(move || {
        if NSRunningApplication::currentApplication().isActive() {
            let _ = app.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }))
}
#[cfg(target_os = "linux")]
pub fn previous() -> Option<Restore> {
    None
}
