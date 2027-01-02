#[cfg(feature = "commercial")]
mod distribution;
mod launcher;
mod license;
mod preview;
mod resources;
use launcher::Desk;
use search_core::{Action, Diagnostics, Engine, Failure, Snapshot};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use storage::search::{Page, Query};
use tauri::{Manager, ipc::Channel};

type Index = Arc<Engine>;
#[derive(Clone, Default)]
struct Updates {
    #[cfg(any(windows, test))]
    minimized: Arc<resources::Minimized>,
    hidden: Arc<std::sync::atomic::AtomicBool>,
    main: Arc<Mutex<Option<Channel<Snapshot>>>>,
    privacy: Arc<std::sync::atomic::AtomicU64>,
    launcher: Desk,
}
impl Updates {
    fn publish(&self, s: Snapshot) {
        self.launcher.lock().unwrap().refresh(&s);
        let epoch = self
            .privacy
            .fetch_max(s.privacy, std::sync::atomic::Ordering::AcqRel);
        if epoch >= s.privacy && self.hidden.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        if let Some(channel) = self.main.lock().unwrap().as_ref() {
            let _ = channel.send(s);
        }
    }
}
type CommandResult<T> = Result<T, String>;

#[tauri::command]
async fn diagnostics(app: tauri::AppHandle, initial: Option<bool>) -> Result<Diagnostics, Failure> {
    let version = app.package_info().version.to_string();
    if initial == Some(true) {
        app.state::<Index>().readiness(version)
    } else {
        search_core::diagnose(app.state::<PathBuf>().inner(), version)
    }
    .inspect_err(|kind| eprintln!("Diagnostics failed: {kind:?}"))
}
#[tauri::command]
async fn connect(app: tauri::AppHandle, updates: Channel<Snapshot>) -> CommandResult<Snapshot> {
    *app.state::<Updates>().main.lock().unwrap() = Some(updates);
    let snapshot = app
        .state::<Index>()
        .snapshot()
        .map_err(|_| "Cannot read local index")?;
    // No existing records to upgrade on first launch. Avoid a worker, 13
    // empty extension seeks, two more snapshots and their completion event.
    if snapshot.interrupted {
        let recovery = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let e = recovery.state::<Index>();
            if e.recover_privacy().is_ok() {
                let _ = launch(&recovery);
                upgrade(&recovery);
            }
        });
    } else if snapshot.total > 0 {
        upgrade(&app);
    }
    Ok(snapshot)
}
fn upgrade(app: &tauri::AppHandle) {
    let engine = app.state::<Index>().inner().clone();
    let sink = app.state::<Updates>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if engine
            .backfill(|s| {
                sink.publish(s);
            })
            .is_err()
        {
            eprintln!("Document upgrade interrupted")
        }
    });
}
#[tauri::command]
async fn semantic_bytes(app: tauri::AppHandle) -> CommandResult<u64> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Index>()
            .semantic_bytes()
            .map_err(|_| "Cannot measure semantic storage".into())
    })
    .await
    .map_err(|_| "Measurement failed")?
}
// Settings applies command responses by sequence. An independent push is
// still required for revocation and inspector retry, even if the caller
// navigates away before the command resolves.
fn control_result(app: &tauri::AppHandle, engine: &Engine, push: bool) -> CommandResult<Snapshot> {
    launcher::revoke(app);
    let snapshot = || {
        engine
            .snapshot()
            .map_err(|_| "Cannot read index".to_owned())
    };
    if push {
        let updates = app.state::<Updates>();
        let channel = updates.main.lock().unwrap().clone();
        if let Some(channel) = channel {
            let _ = channel.send(snapshot()?);
        }
    }
    snapshot()
}

#[tauri::command]
async fn semantic_control(
    app: tauri::AppHandle,
    request: search_core::SemanticAction,
) -> CommandResult<Snapshot> {
    tauri::async_runtime::spawn_blocking(move || {
        let e = app.state::<Index>();
        let revoke = matches!(
            request,
            search_core::SemanticAction::Disable | search_core::SemanticAction::Clear
        );
        e.inner()
            .semantic_control(request)
            .map_err(|_| "Check the selected folders and text budget.")?;
        control_result(&app, &e, revoke)
    })
    .await
    .map_err(|_| "Semantic search settings failed")?
}
#[tauri::command]
async fn visual_bytes(app: tauri::AppHandle) -> CommandResult<u64> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Index>()
            .visual_bytes()
            .map_err(|_| "Cannot measure visual storage".into())
    })
    .await
    .map_err(|_| "Measurement failed")?
}
#[tauri::command]
async fn visual_control(
    app: tauri::AppHandle,
    request: search_core::SemanticAction,
) -> CommandResult<Snapshot> {
    tauri::async_runtime::spawn_blocking(move || {
        let e = app.state::<Index>();
        let revoke = matches!(
            request,
            search_core::SemanticAction::Disable | search_core::SemanticAction::Clear
        );
        e.inner()
            .visual_control(request)
            .map_err(|_| "Check the selected folders and image analysis setting.")?;
        control_result(&app, &e, revoke)
    })
    .await
    .map_err(|_| "Visual search settings failed")?
}
#[tauri::command]
async fn visual_thumbnail(
    app: tauri::AppHandle,
    id: i64,
    job: i64,
    request: u64,
) -> CommandResult<tauri::ipc::Response> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Index>()
            .visual_thumbnail(id, job, request)
            .map(tauri::ipc::Response::new)
            .map_err(|_| "Thumbnail unavailable".to_owned())
    })
    .await
    .map_err(|_| "Thumbnail cancelled")?
}
#[tauri::command]
async fn ocr_control(
    app: tauri::AppHandle,
    request: search_core::OcrAction,
) -> CommandResult<Snapshot> {
    tauri::async_runtime::spawn_blocking(move || {
        let e = app.state::<Index>();
        let push = matches!(
            request,
            search_core::OcrAction::Retry { .. } | search_core::OcrAction::Disable
        );
        e.ocr_control(request)
            .map_err(|_| "Check the text budget, enabled folders and OCR choices.")?;
        control_result(&app, &e, push)
    })
    .await
    .map_err(|_| "OCR settings task failed")?
}

#[tauri::command]
async fn copy_recognized(app: tauri::AppHandle, id: i64) -> CommandResult<()> {
    let engine = app.state::<Index>().inner().clone();
    let epoch = engine
        .privacy_read()
        .map_err(|_| "Updating privacy settings")?;
    let text = tauri::async_runtime::spawn_blocking(move || engine.recognized_for_copy(id))
        .await
        .map_err(|_| "Copy failed")?
        .map_err(|_| "Recognized text unavailable")?;
    clipboard(app, text, epoch).await
}
async fn clipboard(app: tauri::AppHandle, text: String, epoch: u64) -> CommandResult<()> {
    let engine = app.state::<Index>().inner().clone();
    let (tx, rx) = tauri::async_runtime::channel(1);
    app.run_on_main_thread(move || {
        if engine.privacy_verify(epoch).is_err() {
            let _ = tx.try_send(false);
            return;
        }
        #[cfg(target_os = "linux")]
        let ok = {
            let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
            clipboard.set_text(&text);
            clipboard.store();
            true
        };
        #[cfg(not(target_os = "linux"))]
        let ok = arboard::Clipboard::new()
            .and_then(|mut c| c.set_text(text))
            .is_ok();
        let _ = tx.try_send(ok);
    })
    .map_err(|_| "Clipboard unavailable")?;
    let mut rx = rx;
    if rx.recv().await == Some(true) {
        Ok(())
    } else {
        Err("Clipboard unavailable".into())
    }
}

#[tauri::command]
async fn pdf_control(
    app: tauri::AppHandle,
    action: search_core::PdfAction,
) -> CommandResult<Snapshot> {
    let index = app.state::<Index>();
    index
        .pdf_control(action)
        .map_err(|_| "Document upgrade is no longer active")?;
    if matches!(action, search_core::PdfAction::Resume) {
        upgrade(&app)
    }
    index.snapshot().map_err(|_| "Cannot read index".into())
}

#[tauri::command]
async fn retry_pdf(app: tauri::AppHandle, id: i64) -> CommandResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let engine = app.state::<Index>();
        engine.reindex_file(id).map_err(
            |_| "Check that the file is available, indexing is enabled and the indexer is idle.",
        )?;
        let snapshot = engine.snapshot().map_err(|_| "Cannot read index")?;
        launcher::revoke(&app);
        if let Some(channel) = app.state::<Updates>().main.lock().unwrap().as_ref() {
            let _ = channel.send(snapshot);
        }
        Ok(())
    })
    .await
    .map_err(|_| "Document task failed")?
}

fn launch(app: &tauri::AppHandle) -> CommandResult<Snapshot> {
    let engine = app.state::<Index>().inner().clone();
    let sink = app.state::<Updates>().inner().clone();
    launcher::revoke(app);
    let snapshot = engine.snapshot().map_err(|_| "Cannot read index")?;
    if snapshot
        .locations
        .iter()
        .any(|l| matches!(l.state.as_str(), "Queued" | "Cancelling"))
    {
        tauri::async_runtime::spawn_blocking(move || {
            if engine
                .drain(|s| {
                    sink.publish(s);
                })
                .is_err()
            {
                eprintln!("Indexing interrupted")
            }
        });
    }
    Ok(snapshot)
}
#[tauri::command]
async fn manage(app: tauri::AppHandle, id: i64, action: Action) -> CommandResult<Snapshot> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Index>()
            .control(id, action)
            .map_err(|_| "Could not update location")?;
        launch(&app)
    })
    .await
    .map_err(|_| "Location task failed")?
}
#[tauri::command]
fn cancel_inventory(index: tauri::State<'_, Index>, request: u64) {
    index.cancel_usage(request);
}

#[tauri::command]
async fn rule_impact(
    app: tauri::AppHandle,
    location: Option<i64>,
    rules: String,
) -> CommandResult<(usize, usize, bool)> {
    Engine::validate_exclusions(&rules)?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Index>()
            .rule_impact(location, &rules)
            .map_err(|_| "Cannot preview these rules right now.".into())
    })
    .await
    .map_err(|_| "Preview unavailable")?
}

#[tauri::command]
async fn inventory(app: tauri::AppHandle, request: u64) -> CommandResult<search_core::Inventory> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Index>()
            .measure_usage(request)
            .map_err(|_| "Cannot measure storage right now. Try again.".into())
    })
    .await
    .map_err(|_| "Storage report unavailable")?
}

#[tauri::command]
async fn current_rules(app: tauri::AppHandle, id: i64) -> CommandResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Index>()
            .current_rules(id)
            .map_err(|_| "Location unavailable".into())
    })
    .await
    .map_err(|_| "Location unavailable")?
}

#[tauri::command]
async fn location_rules(app: tauri::AppHandle, id: i64, rules: String) -> CommandResult<Snapshot> {
    Engine::validate_exclusions(&rules)?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Index>()
            .location_rules(id, &rules)
            .map_err(|_| "Could not update folder exclusions")?;
        launch(&app)
    })
    .await
    .map_err(|_| "Location unavailable")?
}

#[tauri::command]
async fn maintenance(
    app: tauri::AppHandle,
    operation: search_core::Maintenance,
) -> CommandResult<Snapshot> {
    tauri::async_runtime::spawn_blocking(move || {
        let retry = matches!(operation, search_core::Maintenance::Recover);
        app.state::<Index>()
            .maintain(operation)
            .map_err(search_core::maintenance_message)?;
        if retry {
            upgrade(&app);
        }
        launch(&app)
    })
    .await
    .map_err(|_| "Maintenance interrupted")?
}

#[tauri::command]
async fn preferences(
    app: tauri::AppHandle,
    theme: String,
    cap: Option<usize>,
    exclusions: Option<String>,
    images: Option<bool>,
) -> CommandResult<Snapshot> {
    tauri::async_runtime::spawn_blocking(move || {
        let (cap, exclusions) = match (cap, exclusions, images) {
            (None, None, None) => {
                let engine = app.state::<Index>();
                engine
                    .set_theme(&theme)
                    .map_err(|_| "Could not save appearance")?;
                return engine.snapshot().map_err(|_| "Settings unavailable".into());
            }
            (Some(cap), Some(exclusions), _) => (cap, exclusions),
            _ => return Err("Incomplete indexing settings".into()),
        };
        if app
            .state::<Index>()
            .snapshot()
            .map_err(|_| "Settings unavailable")?
            .exclusions
            != exclusions
        {
            Engine::validate_exclusions(&exclusions.to_lowercase())?;
        }
        app.state::<Index>()
            .configure_images(&theme, cap, &exclusions, images)
            .map_err(|_| "Could not save settings")?;
        upgrade(&app);
        launch(&app)
    })
    .await
    .map_err(|_| "Settings task failed")?
}
#[tauri::command]
async fn add_folder(app: tauri::AppHandle, suggestion: String) -> CommandResult<Snapshot> {
    let start = match suggestion.as_str() {
        "Documents" => app.path().document_dir().ok(),
        "Desktop" => app.path().desktop_dir().ok(),
        "Downloads" => app.path().download_dir().ok(),
        _ => None,
    };
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        #[cfg(target_os = "linux")]
        let selected = {
            use gtk::prelude::*;
            let dialog = gtk::FileChooserNative::new(
                Some("Choose an indexed folder"),
                None::<&gtk::Window>,
                gtk::FileChooserAction::SelectFolder,
                Some("Add folder"),
                Some("Cancel"),
            );
            if let Some(p) = start {
                dialog.set_current_folder(p);
            }
            if dialog.run() == gtk::ResponseType::Accept {
                dialog.filename()
            } else {
                None
            }
        };
        #[cfg(not(target_os = "linux"))]
        let selected = {
            let mut dialog = rfd::FileDialog::new().set_title("Choose an indexed folder");
            if let Some(p) = start {
                dialog = dialog.set_directory(p)
            }
            dialog.pick_folder()
        };
        let _ = tx.send(selected);
    })
    .map_err(|_| "Folder picker unavailable")?;
    if let Some(path) = tauri::async_runtime::spawn_blocking(move || rx.recv())
        .await
        .map_err(|_| "Picker closed")?
        .map_err(|_| "Picker unavailable")?
    {
        app.state::<Index>().add(&path).map_err(
            |_| "Select an accessible, non-excluded folder that hasn’t already been added.",
        )?;
    }
    launch(&app)
}
#[derive(serde::Deserialize)]
struct Request {
    request: u64,
    #[serde(flatten)]
    query: Query,
}
#[tauri::command]
async fn search(app: tauri::AppHandle, query: Request) -> CommandResult<Page> {
    license::require(&app)?;
    #[cfg(feature = "probe")]
    let start = std::time::Instant::now();
    let index = app.state::<Index>().inner().clone();
    let answer = tauri::async_runtime::spawn_blocking(move || {
        index.search_request(query.request, &query.query)
    })
    .await
    .map_err(|_| "Search unavailable")?;
    #[cfg(feature = "probe")]
    if std::env::var_os("PROFILE_MODE").is_some()
        && let Ok(page) = &answer
    {
        let rust_ms = start.elapsed().as_secs_f64() * 1000.;
        let timer = std::time::Instant::now();
        // Estimate serialization independently without changing the Tauri wire format.
        let _body = tauri::ipc::IpcResponse::body(page).map_err(|_| "Serialization failed")?;
        println!(
            "SQL {} {} {}",
            page.ms,
            rust_ms,
            timer.elapsed().as_secs_f64() * 1000.
        );
    }
    license::require(&app)?;
    answer
}
#[tauri::command]
async fn extensions(app: tauri::AppHandle) -> CommandResult<Vec<String>> {
    license::require(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Index>()
            .extensions()
            .map_err(|_| "Extensions unavailable".to_owned())
    })
    .await
    .map_err(|_| "Extensions unavailable")?
}
#[tauri::command]
fn cancel_search(index: tauri::State<'_, Index>, request: u64) {
    index.cancel_request(request)
}
#[tauri::command]
async fn file_action(app: tauri::AppHandle, id: i64, action: String) -> CommandResult<String> {
    let index = app.state::<Index>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || operate(&index, id, &action))
        .await
        .map_err(|_| "File task failed")?
}
fn operate(index: &Engine, id: i64, action: &str) -> CommandResult<String> {
    let p = index
        .authorized(id)
        .map_err(|_| "File changed or unavailable. Rescan this folder.")?;
    if matches!(action, "copy" | "copyName" | "copyParent") {
        return match action {
            "copyName" => p.file_name(),
            "copyParent" => p.parent().map(|p| p.as_os_str()),
            _ => Some(p.as_os_str()),
        }
        .and_then(|v| v.to_str())
        .map(str::to_owned)
        .ok_or("Path cannot be represented as text".into());
    }
    let reveal = action == "reveal";
    if !reveal {
        let ext = p
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if action != "open"
            || !matches!(
                ext.as_str(),
                "txt"
                    | "md"
                    | "pdf"
                    | "docx"
                    | "pptx"
                    | "xlsx"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "gif"
                    | "webp"
                    | "bmp"
                    | "tif"
                    | "tiff"
                    | "mp3"
                    | "wav"
                    | "mp4"
                    | "mov"
                    | "flac"
                    | "heic"
                    | "json"
            )
        {
            return Err("For safety, reveal this file and open it manually.".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if p.metadata()
                .map_err(|_| "Unavailable")?
                .permissions()
                .mode()
                & 0o111
                != 0
            {
                return Err("Reveal executable files to open manually".into());
            }
        }
    }
    #[cfg(target_os = "linux")]
    let status = std::process::Command::new("xdg-open")
        .arg(if reveal { p.parent().unwrap() } else { &p })
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    #[cfg(target_os = "macos")]
    let status = {
        let mut cmd = std::process::Command::new("open");
        if reveal {
            cmd.arg("-R");
        }
        cmd.arg(p)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
    };
    #[cfg(windows)]
    let status = {
        let mut cmd = std::process::Command::new("explorer.exe");
        if reveal {
            cmd.arg("/select,");
        }
        cmd.arg(p).spawn().map(|_| ())
    };
    #[cfg(not(windows))]
    if !status.is_ok_and(|s| s.success()) {
        return Err("No application could open this item".into());
    }
    #[cfg(windows)]
    status.map_err(|_| "Explorer unavailable")?;
    Ok(String::new())
}

#[cfg(feature = "probe")]
#[tauri::command]
async fn probe_folder(app: tauri::AppHandle, policies: Option<bool>) -> CommandResult<bool> {
    let Some(dir) = std::env::var_os("OFFLINE_SEARCH_FIXTURE") else {
        return Ok(false);
    };
    let engine = app.state::<Index>();
    engine
        .add(&if policies == Some(true) {
            PathBuf::from(dir).with_file_name("Policies")
        } else {
            PathBuf::from(dir)
        })
        .map_err(|_| "fixture unavailable")?;
    launch(&app)?;
    Ok(true)
}
#[cfg(feature = "probe")]
#[tauri::command]
fn profile_mode() -> String {
    let Some(dir) = std::env::var_os("PROBE_DB").map(PathBuf::from) else {
        return String::new();
    };
    let Some(fixture) = std::env::var_os("OFFLINE_SEARCH_FIXTURE").map(PathBuf::from) else {
        return String::new();
    };
    if dir.is_absolute() && dir.ends_with("profile") && fixture == dir.with_file_name("Field notes")
    {
        let mode = std::env::var("PROFILE_MODE").unwrap_or_default();
        if mode == "launcher" && std::env::var_os("PROBE_KEY").is_some() {
            return "launcher-key".into();
        }
        if matches!(mode.as_str(), "os" | "picker")
            && (std::env::var("OS_INTERACTIONS").as_deref() != Ok("1")
                || std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true"))
        {
            return String::new();
        }
        mode
    } else {
        String::new()
    }
}
#[cfg(feature = "probe")]
#[tauri::command]
async fn probe_state(app: tauri::AppHandle) -> CommandResult<(Snapshot, usize)> {
    let snapshot = app.state::<Index>().snapshot().map_err(|_| "snapshot")?;
    Ok((snapshot, storage::live_connections()))
}
#[cfg(feature = "probe")]
#[tauri::command]
async fn background(window: tauri::WebviewWindow, minimize: Option<bool>) -> Result<(), String> {
    if minimize == Some(true) {
        window.minimize().map_err(|_| "minimize")?;
    } else {
        window.hide().map_err(|_| "hide")?;
    }
    tauri::async_runtime::spawn_blocking(|| std::thread::sleep(std::time::Duration::from_secs(7)))
        .await
        .map_err(|_| "wait")?;
    if minimize == Some(true) {
        let minimized = window.is_minimized().map_err(|_| "state")?;
        println!("MINIMIZED {minimized}");
        let total = window.state::<Index>().snapshot().map(|s| s.total);
        println!("MINIMIZED_TOTAL {}", total.map_err(|_| "snapshot")?);
        window.unminimize().map_err(|_| "restore")?;
    }
    window.show().map_err(|_| "show".into())
}
#[cfg(feature = "probe")]
#[tauri::command]
fn frame(label: String) {
    println!("SHOT {label}")
}
#[cfg(feature = "probe")]
#[tauri::command]
fn measured(window: tauri::WebviewWindow, ipc: f64, render: f64, done: bool) -> bool {
    if !done && std::env::var_os("OFFLINE_SEARCH_FIXTURE").is_some() {
        return true;
    }
    if window.is_visible().unwrap_or(false) {
        println!("READY {ipc} {render}");
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(6));
            println!("CLOSING");
            window.close().expect("close test window");
        });
    }
    false
}
// A virtual display can expose a DRM card for scanout without exposing
// a render node. Leave ambiguous devices and explicit overrides alone.
#[cfg(target_os = "linux")]
fn software_paint(dri: &std::path::Path) -> bool {
    match std::fs::read_dir(dri) {
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        Ok(mut entries) => entries.all(|entry| {
            entry.is_ok_and(|item| !item.file_name().as_encoded_bytes().starts_with(b"renderD"))
        }),
    }
}

fn configure_rendering(_target: &tauri::WebviewWindow) -> tauri::Result<()> {
    // Without a GPU the accelerated compositor can spin several
    // software raster threads for seconds after each scroll.
    #[cfg(target_os = "linux")]
    if software_paint(std::path::Path::new("/dev/dri"))
        && !std::path::Path::new("/dev/nvidia0").exists()
        && std::env::var_os("WEBKIT_FORCE_COMPOSITING_MODE").is_none()
    {
        _target.with_webview(|webview| {
            use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};
            if let Some(settings) = webview.inner().settings() {
                #[cfg(feature = "probe")]
                println!("SOFTWARE_PAINT");
                settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
            }
        })?;
    }
    Ok(())
}

fn startup_error(error: search_core::OpenError) {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;
        let dialog = gtk::MessageDialog::new(
            None::<&gtk::Window>,
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Warning,
            gtk::ButtonsType::Close,
            &error.to_string(),
        );
        dialog.set_title("Offline Personal Search Engine");
        dialog.run();
        dialog.close();
    }
    #[cfg(not(target_os = "linux"))]
    rfd::MessageDialog::new()
        .set_title("Offline Personal Search Engine")
        .set_level(rfd::MessageLevel::Warning)
        .set_description(error.to_string())
        .show();
}

pub fn run() {
    #[cfg(feature = "probe")]
    let started = std::time::Instant::now();
    let builder = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("localmedia", preview::serve)
        .setup(move |app| {
            #[cfg(feature = "probe")]
            let setup = std::time::Instant::now();
            if let Some(window) = app.get_webview_window("main") {
                configure_rendering(&window)?;
            }
            let dir = app.path().app_local_data_dir()?;
            #[cfg(feature = "probe")]
            let dir = std::env::var_os("PROBE_DB")
                .map(PathBuf::from)
                .unwrap_or(dir);
            #[cfg(feature = "probe")]
            let configured = std::time::Instant::now();
            let engine = match Engine::open(&dir) {
                Ok(engine) => Arc::new(engine),
                Err(error) => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    startup_error(error);
                    app.handle().exit(1);
                    return Ok(());
                }
            };
            #[cfg(feature = "probe")]
            let opened = std::time::Instant::now();
            resources::init(app, &engine, &dir);
            #[cfg(feature = "probe")]
            let preferences = std::time::Instant::now();
            let updates = Updates::default();
            let sink = updates.clone();
            engine.listen(Default::default(), move |s| {
                sink.publish(s);
            })?;
            app.manage(engine);
            app.manage(license::Access::open(&dir));
            app.manage(dir);
            app.manage(updates.launcher.clone());
            app.manage(updates);
            #[cfg(feature = "probe")]
            let listening = std::time::Instant::now();
            launcher::shortcut::start(app.handle());
            #[cfg(feature = "probe")]
            {
                let ms = |time: std::time::Duration| time.as_secs_f64() * 1000.;
                println!(
                    "SHOT startupTiming {} {} {} {} {} {}",
                    ms(setup - started),
                    ms(configured - setup),
                    ms(opened - configured),
                    ms(preferences - opened),
                    ms(listening - preferences),
                    ms(listening.elapsed())
                );
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(any(windows, test))]
            resources::sync_controller(window, event);
            launcher::event(window, event);
        });
    #[cfg(feature = "probe")]
    let main_handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
        license::license,
        resources::background_preferences,
        resources::idle_window,
        launcher::shortcut::shortcut,
        launcher::link_launcher,
        launcher::launcher_preferences,
        diagnostics,
        connect,
        pdf_control,
        ocr_control,
        semantic_control,
        semantic_bytes,
        visual_control,
        visual_bytes,
        visual_thumbnail,
        preview::load_preview,
        preview::read_clip,
        preview::close_preview,
        copy_recognized,
        retry_pdf,
        manage,
        preferences,
        inventory,
        cancel_inventory,
        rule_impact,
        current_rules,
        location_rules,
        maintenance,
        add_folder,
        search,
        cancel_search,
        extensions,
        file_action,
        measured,
        frame,
        profile_mode,
        launcher::probe_toggle,
        probe_state,
        background,
        probe_folder
    ];
    #[cfg(not(feature = "probe"))]
    let main_handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
        license::license,
        resources::background_preferences,
        resources::idle_window,
        launcher::shortcut::shortcut,
        launcher::link_launcher,
        launcher::launcher_preferences,
        diagnostics,
        connect,
        pdf_control,
        ocr_control,
        semantic_control,
        semantic_bytes,
        visual_control,
        visual_bytes,
        visual_thumbnail,
        preview::load_preview,
        preview::read_clip,
        preview::close_preview,
        copy_recognized,
        retry_pdf,
        manage,
        preferences,
        inventory,
        cancel_inventory,
        rule_impact,
        current_rules,
        location_rules,
        maintenance,
        add_folder,
        search,
        cancel_search,
        extensions,
        file_action
    ];
    #[cfg(feature = "probe")]
    let panel_handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
        launcher::listen_launcher,
        launcher::present_launcher,
        launcher::close_launcher,
        launcher::find,
        launcher::cancel,
        launcher::thumbnail,
        launcher::act,
        frame,
        launcher::probe_focus
    ];
    #[cfg(not(feature = "probe"))]
    let panel_handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
        launcher::listen_launcher,
        launcher::present_launcher,
        launcher::close_launcher,
        launcher::find,
        launcher::cancel,
        launcher::thumbnail,
        launcher::act
    ];
    let context = tauri::generate_context!();
    #[cfg(feature = "probe")]
    let context = {
        let mut context = context;
        if std::env::var("PROFILE_MODE").as_deref() == Ok("control") {
            context.config_mut().app.windows[0].url = tauri::WebviewUrl::App("control.html".into());
        }
        context
    };
    builder
        .invoke_handler(move |invoke| match invoke.message.webview_ref().label() {
            "main" => main_handler(invoke),
            "launcher" => panel_handler(invoke),
            _ => false,
        })
        .run(context)
        .expect("desktop runtime failed")
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn virtual_display_without_a_render_node_uses_software_paint() {
    let dir = std::env::temp_dir().join(format!("offline-drm-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("card0"), []).unwrap();
    assert!(software_paint(&dir));
    assert!(!software_paint(&dir.join("card0")));
    std::fs::write(dir.join("renderD128"), []).unwrap();
    assert!(!software_paint(&dir));
    std::fs::remove_dir_all(&dir).unwrap();
}
