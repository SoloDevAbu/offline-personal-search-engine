#[cfg(feature = "commercial")]
#[path = "src/distribution.rs"]
mod distribution;
fn main() {
    #[cfg(feature = "commercial")]
    licensing::Trust::commercial(distribution::RELEASE_KEYS)
        .expect("Missing or invalid Abu Store commercial verification configuration");
    tauri_build::build()
}
