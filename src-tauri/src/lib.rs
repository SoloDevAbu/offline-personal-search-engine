use search_core::{Diagnostics, Failure};
use tauri::Manager;

#[tauri::command]
async fn diagnostics(app: tauri::AppHandle) -> Result<Diagnostics, Failure> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|_| Failure::Directory)?;
    let version = app.package_info().version.to_string();
    search_core::diagnose(&dir, version)
        .inspect_err(|kind| eprintln!("Diagnostics failed: {kind:?}"))
}

#[cfg(feature = "probe")]
#[tauri::command]
fn measured(window: tauri::WebviewWindow, ipc: f64, render: f64) {
    if window.is_visible().unwrap_or(false) {
        println!("READY {ipc} {render}");
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(6));
            window.close().expect("close test window");
        });
    }
}
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(feature = "probe")]
    let builder = builder.invoke_handler(tauri::generate_handler![diagnostics, measured]);
    #[cfg(not(feature = "probe"))]
    let builder = builder.invoke_handler(tauri::generate_handler![diagnostics]);
    builder
        .run(tauri::generate_context!())
        .expect("desktop runtime failed")
}
