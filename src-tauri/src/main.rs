#![cfg_attr(
    all(not(debug_assertions), not(feature = "probe")),
    windows_subsystem = "windows"
)]
fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--check-semantic-model")
    {
        std::process::exit(i32::from(!search_core::check_semantic_model()));
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--check-visual-model")
    {
        std::process::exit(i32::from(!search_core::check_visual_model()));
    }
    search_core::pdf::init();
    offline_search::run()
}
