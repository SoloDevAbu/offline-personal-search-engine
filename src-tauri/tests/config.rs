#[test]
fn desktop_identity_matches_build() {
    let config: tauri::Context<tauri::Wry> = tauri::generate_context!();
    let app = config.config();
    assert_eq!(app.identifier, "com.solodevabu.offlinesearch");
    assert_eq!(app.version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(app.app.windows.len(), 1);
    assert!(app.app.security.csp.is_some());
}
