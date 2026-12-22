fn main() {
    search_core::ocr::fixture_model(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-tauri/eng.traineddata"
    ));
    search_core::pdf::init();
}
