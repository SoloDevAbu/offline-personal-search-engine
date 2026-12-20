#![cfg_attr(
    all(not(debug_assertions), not(feature = "probe")),
    windows_subsystem = "windows"
)]
fn main() {
    offline_search::run()
}
