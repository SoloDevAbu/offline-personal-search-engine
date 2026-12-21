#![cfg_attr(
    all(not(debug_assertions), not(feature = "probe")),
    windows_subsystem = "windows"
)]
fn main() {
    search_core::pdf::init();
    offline_search::run()
}
