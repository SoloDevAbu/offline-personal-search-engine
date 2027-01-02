//! One lazily created launcher. Odd generations are open, even ones retired.
mod focus;
pub mod shortcut;
use super::{CommandResult, Index, PathBuf, Snapshot};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, ipc::Channel,
};

const LABEL: &str = "launcher";
const STRIDE: u64 = 1_000_000;
const CLOSED: &str = "Launcher closed";
const FAILURE: &str = "Could not open the launcher. Try the shortcut again.";

#[derive(Default)]
pub struct Panel {
    session: u64,
    building: bool,
    focused: bool,
    prior: Option<focus::Restore>,
    channel: Option<Channel<Signal>>,
    main: Option<Channel<Handoff>>,
    revision: Option<(u64, u64, u64, u64)>,
    eviction: Option<tauri::async_runtime::JoinHandle<()>>,
    theme: String,
    mode: String,
    height: u32,
}
pub type Desk = Arc<Mutex<Panel>>;
#[derive(Serialize)]
#[serde(tag = "kind")]
pub enum Signal {
    Open {
        session: u64,
        theme: String,
        mode: String,
    },
    Clear,
    Refresh,
}
#[derive(Serialize, Deserialize)]
pub struct Handoff {
    pub text: String,
    pub mode: String,
    reference: Option<i64>,
}
impl Panel {
    fn active(&self) -> bool {
        self.session % 2 == 1
    }
    fn send_open(&self) {
        if self.active()
            && let Some(channel) = &self.channel
        {
            let _ = channel.send(Signal::Open {
                session: self.session,
                theme: self.theme.clone(),
                mode: self.mode.clone(),
            });
        }
    }
    pub fn refresh(&mut self, s: &Snapshot) {
        if !self.active() {
            return;
        }
        let revision = (
            s.updates[0],
            s.visual.revision,
            s.semantic.revision,
            s.preview,
        );
        if self.revision.replace(revision) != Some(revision)
            && let Some(channel) = &self.channel
        {
            let _ = channel.send(Signal::Refresh);
        }
    }
    fn check(&self, id: u64) -> CommandResult<()> {
        if self.active() && self.session == id {
            Ok(())
        } else {
            Err(CLOSED.into())
        }
    }
}
pub fn request(app: &AppHandle, id: u64, request: u64) -> CommandResult<u64> {
    app.state::<Desk>().lock().unwrap().check(id)?;
    if request >= STRIDE {
        return Err(CLOSED.into());
    }
    Ok(id * STRIDE + request)
}
pub fn revoke(app: &AppHandle) {
    let state = app.state::<Desk>();
    let p = state.lock().unwrap();
    if p.active()
        && let Some(channel) = &p.channel
    {
        let _ = channel.send(Signal::Refresh);
    }
}
#[tauri::command]
pub fn link_launcher(desk: tauri::State<'_, Desk>, main: Channel<Handoff>) {
    desk.lock().unwrap().main = Some(main);
}
#[tauri::command]
pub fn launcher_preferences(desk: tauri::State<'_, Desk>, theme: String, mode: String) {
    let mut p = desk.lock().unwrap();
    p.theme = theme;
    p.mode = mode;
}
#[tauri::command]
pub fn listen_launcher(desk: tauri::State<'_, Desk>, channel: Channel<Signal>) {
    let mut p = desk.lock().unwrap();
    p.channel = Some(channel);
    p.building = false;
    p.send_open();
}
fn geometry(size: (u32, u32), scale: f64, height: u32) -> (i32, i32, u32, u32) {
    let px = |n: u32| (scale * n as f64).round() as u32;
    let w = px(684).min(size.0.saturating_sub(px(24)).max(1));
    let y = (size.1 / 6).min(size.1.saturating_sub(px(580)) / 2);
    let h = px(height.clamp(68, 570)).min(size.1.saturating_sub(y + px(8)).max(1));
    ((size.0.saturating_sub(w) / 2) as i32, y as i32, w, h)
}
fn position(window: &WebviewWindow, height: u32, opening: bool) -> tauri::Result<()> {
    let app = window.app_handle();
    let monitor = if opening {
        app.cursor_position()
            .ok()
            .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
    } else {
        window.current_monitor()?
    };
    let Some(m) = monitor.or(app.primary_monitor()?) else {
        return Ok(());
    };
    let area = m.work_area();
    let (dx, dy, w, h) = geometry(
        (area.size.width, area.size.height),
        m.scale_factor(),
        height,
    );
    let pos = PhysicalPosition::new(area.position.x + dx, area.position.y + dy);
    if opening || window.outer_position().ok() != Some(pos) {
        window.set_position(pos)?;
    }
    window.set_size(PhysicalSize::new(w, h))
}
#[tauri::command]
pub fn present_launcher(
    window: WebviewWindow,
    session: u64,
    height: u32,
    opening: bool,
) -> CommandResult<()> {
    let desk = window.state::<Desk>();
    {
        let mut p = desk.lock().unwrap();
        p.check(session)?;
        p.height = height;
    }
    position(&window, height, opening).map_err(|_| FAILURE)?;
    if opening {
        desk.lock().unwrap().check(session)?;
        window
            .show()
            .and_then(|_| window.set_focus())
            .map_err(|_| FAILURE)?;
        // GTK maps windows asynchronously. Request focus once the show
        // message has reached the main loop, including on bare X servers.
        #[cfg(target_os = "linux")]
        {
            let copy = window.clone();
            window
                .run_on_main_thread(move || {
                    use gtk::prelude::*;
                    if copy.state::<Desk>().lock().unwrap().check(session).is_ok()
                        && let Ok(widget) = copy.gtk_window()
                    {
                        widget.set_accept_focus(true);
                        widget.present();
                        let _ = copy.with_webview(|view| view.inner().grab_focus());
                        if let Some(surface) = widget.window() {
                            surface.focus(0);
                        }
                    }
                })
                .map_err(|_| FAILURE)?;
        }
    }
    Ok(())
}
#[cfg(feature = "probe")]
#[tauri::command]
pub fn probe_toggle(app: AppHandle, show: bool) -> Result<(u64, bool), String> {
    let desk = app.state::<Desk>();
    if show {
        if desk.lock().unwrap().active() {
            return Err("Duplicate activation".into());
        }
        println!("SHOT trigger");
        toggle(&app);
    }
    let session = desk.lock().unwrap().session;
    Ok((session, app.get_webview_window(LABEL).is_some()))
}
#[cfg(feature = "probe")]
#[tauri::command]
pub fn probe_focus(window: WebviewWindow) -> (bool, bool) {
    (
        window.is_focused().unwrap_or(false),
        cfg!(target_os = "linux") && std::env::var_os("PROBE_KEY").is_some(),
    )
}
fn toggle(app: &AppHandle) {
    let desk = app.state::<Desk>();
    let mut p = desk.lock().unwrap();
    if p.active() {
        drop(p);
        dismiss(app, None, true);
        return;
    }
    if let Some(task) = p.eviction.take() {
        task.abort();
    }
    p.session += 1;
    p.prior = focus::previous();
    p.focused = false;
    p.revision = None;
    if p.channel.is_some() {
        p.send_open();
        return;
    }
    if p.building {
        return;
    }
    p.building = true;
    drop(p);
    let app = app.clone();
    // Creating WebView2 synchronously from its own event callback can deadlock.
    tauri::async_runtime::spawn_blocking(move || {
        let result =
            WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("launcher.html".into()))
                .title("Offline Search Launcher")
                .inner_size(684., 68.)
                .visible(false)
                .decorations(false)
                .shadow(true)
                .resizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible_on_all_workspaces(true)
                .disable_drag_drop_handler()
                .build();
        if let Ok(window) = &result {
            let _ = crate::configure_rendering(window);
        }
        if result.is_err() {
            let desk = app.state::<Desk>();
            let mut p = desk.lock().unwrap();
            p.building = false;
            if p.active() {
                p.session += 1;
            }
            if let Some(main) = &p.main {
                let _ = main.send(Handoff {
                    text: String::new(),
                    mode: "error".into(),
                    reference: None,
                });
            }
        }
    });
}
fn dismiss(app: &AppHandle, session: Option<u64>, restore: bool) {
    let desk = app.state::<Desk>();
    let mut p = desk.lock().unwrap();
    if !p.active() || session.is_some_and(|s| s != p.session) {
        return;
    }
    p.session += 1;
    p.focused = false;
    let closed = p.session;
    let previous = p.prior.take();
    app.state::<Index>().cancel_launcher(closed * STRIDE - 1);
    let channel = p.channel.clone();
    let handle = app.clone();
    let retention = crate::resources::retention(&app.state::<Index>());
    p.eviction = Some(tauri::async_runtime::spawn(async move {
        tokio::time::sleep(retention).await;
        let app = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            let desk = app.state::<Desk>();
            let mut p = desk.lock().unwrap();
            if p.session != closed {
                return;
            }
            p.channel = None;
            drop(p);
            if let Some(w) = app.get_webview_window(LABEL) {
                let _ = w.destroy();
                #[cfg(feature = "probe")]
                println!("SHOT panelDisposed");
            }
        });
    }));
    drop(p);
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.hide();
    }
    if restore && let Some(previous) = previous {
        previous();
    }
    if let Some(channel) = channel {
        let _ = channel.send(Signal::Clear);
    }
}
#[tauri::command]
pub fn close_launcher(
    app: AppHandle,
    session: u64,
    transfer: Option<Handoff>,
    acted: Option<bool>,
) -> CommandResult<()> {
    let desk = app.state::<Desk>();
    desk.lock().unwrap().check(session)?;
    let restore = transfer.is_none() && !acted.unwrap_or(false);
    if let Some(t) = transfer {
        if t.text.len() > 4096
            || !matches!(t.mode.as_str(), "keyword" | "smart" | "semantic" | "visual")
        {
            return Err("Invalid search".into());
        }
        let main = app.get_webview_window("main").ok_or(FAILURE)?;
        let channel = desk
            .lock()
            .unwrap()
            .main
            .clone()
            .ok_or("Main window is starting")?;
        channel
            .send(t)
            .map_err(|_| "Could not transfer this search")?;
        main.unminimize()
            .and_then(|_| main.show())
            .and_then(|_| main.set_focus())
            .map_err(|_| FAILURE)?;
    }
    dismiss(&app, Some(session), restore);
    Ok(())
}

pub fn event(window: &tauri::Window, event: &tauri::WindowEvent) {
    use tauri::WindowEvent::*;
    let app = window.app_handle();
    if window.label() == "main" {
        if matches!(event, Destroyed) {
            shortcut::stop();
            if let Some(w) = app.get_webview_window(LABEL) {
                let _ = w.destroy();
            }
            // A rejected second launch never acquired a profile.
            if let Some(engine) = window.try_state::<Index>() {
                let _ = engine.interrupt();
            }
        }
        return;
    }
    if window.label() != LABEL {
        return;
    }
    let desk = app.state::<Desk>();
    match event {
        Focused(focus) => {
            let mut p = desk.lock().unwrap();
            if !p.active() {
                return;
            }
            if *focus {
                p.focused = true;
            } else if p.focused {
                p.focused = false;
                let session = p.session;
                let handle = app.clone();
                // Mapping a resized WebView and opening native menus can emit
                // transient blur. Only dismiss a still-unfocused current session.
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(85)).await;
                    let app = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        let desk = app.state::<Desk>();
                        {
                            let p = desk.lock().unwrap();
                            if p.session != session || p.focused {
                                return;
                            }
                        }
                        if app
                            .get_webview_window(LABEL)
                            .is_some_and(|w| !w.is_focused().unwrap_or(false))
                        {
                            dismiss(&app, Some(session), false);
                        }
                    });
                });
            }
        }
        CloseRequested { api, .. } => {
            api.prevent_close();
            dismiss(app, None, true);
        }
        Destroyed => {
            let mut p = desk.lock().unwrap();
            p.channel = None;
            p.building = false;
            if p.active() {
                p.session += 1;
                app.state::<Index>().cancel_launcher(p.session * STRIDE - 1);
            }
        }
        ScaleFactorChanged { .. } | Moved(_) => {
            let p = desk.lock().unwrap();
            if p.active()
                && p.focused
                && let Some(w) = app.get_webview_window(LABEL)
            {
                let height = p.height;
                drop(p);
                let _ = position(&w, height, false);
            }
        }
        _ => {}
    }
}
#[tauri::command]
pub async fn find(
    app: AppHandle,
    session: u64,
    query: super::Request,
) -> CommandResult<super::Page> {
    super::license::require(&app)?;
    let id = request(&app, session, query.request)?;
    if query.query.text.trim().is_empty()
        || query.query.offset != 0
        || query.query.similar.is_some()
    {
        return Err("Enter a search.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut page = app.state::<Index>().launcher_request(id, &query.query)?;
        super::license::require(&app)?;
        app.state::<Desk>().lock().unwrap().check(session)?;
        page.more |= page.rows.len() > 8;
        page.rows.truncate(8);
        Ok(page)
    })
    .await
    .map_err(|_| "Search unavailable")?
}
#[tauri::command]
pub fn cancel(app: AppHandle, session: u64, serial: u64) {
    if let Ok(id) = request(&app, session, serial) {
        app.state::<Index>().cancel_launcher(id);
    }
}
#[tauri::command]
pub async fn thumbnail(
    app: AppHandle,
    session: u64,
    serial: u64,
    id: i64,
    job: i64,
) -> CommandResult<tauri::ipc::Response> {
    let key = request(&app, session, serial)?;
    tauri::async_runtime::spawn_blocking(move || {
        let data = app
            .state::<Index>()
            .launcher_thumbnail(id, job, key)
            .map_err(|_| "Thumbnail unavailable")?;
        app.state::<Desk>().lock().unwrap().check(session)?;
        Ok(tauri::ipc::Response::new(data))
    })
    .await
    .map_err(|_| "Thumbnail unavailable")?
}
#[tauri::command]
pub async fn act(app: AppHandle, session: u64, id: i64, action: String) -> CommandResult<()> {
    let handle = app.clone();
    let epoch = app.state::<Index>().privacy_read().map_err(|_| CLOSED)?;
    let copy = action == "copy";
    if !copy && !matches!(action.as_str(), "open" | "reveal") {
        return Err("Unavailable action".into());
    }
    let text = tauri::async_runtime::spawn_blocking(move || {
        handle.state::<Desk>().lock().unwrap().check(session)?;
        super::operate(&handle.state::<Index>(), id, &action)
    })
    .await
    .map_err(|_| "File action failed")??;
    if copy {
        app.state::<Desk>().lock().unwrap().check(session)?;
        super::clipboard(app, text, epoch).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_bounds() {
        for (w, h, s) in [
            (1920, 1080, 1.),
            (800, 600, 1.25),
            (3024, 1964, 2.),
            (520, 380, 1.5),
        ] {
            let (x, y, width, height) = geometry((w, h), s, 570);
            assert!(x >= 0 && y >= 0 && x as u32 + width <= w && y as u32 + height <= h);
            assert_eq!(x, geometry((w, h), s, 68).0);
        }
    }
}
