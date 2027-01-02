use search_core::{Action, Engine, OpenError};
use std::{env, fs, process::Command, sync::Arc};

#[test]
fn profile_ownership() {
    // Run the same test binary as an independent OS client. Only the parent
    // creates fixtures. Exit without destructors to simulate a crashed owner.
    const MODE: &str = "OPSE_TEST_PROFILE_CLIENT";
    let profile = "data";
    if let Ok(mode) = env::var(MODE) {
        let opened = Engine::open(profile.as_ref());
        if mode == "crash" {
            let engine = opened.unwrap();
            engine
                .control(engine.snapshot().unwrap().locations[0].id, Action::Rescan)
                .unwrap();
            std::process::exit(42);
        }
        assert!(matches!(opened, Err(OpenError::InUse)));
        std::process::exit(23);
    }

    #[cfg(windows)]
    let temp = tempfile::tempdir_in(env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join(profile);
    let other = temp.path().join("other");
    let child = |mode| {
        Command::new(env::current_exe().unwrap())
            .args(["--exact", "profile_ownership"])
            .current_dir(temp.path())
            .env(MODE, mode)
            .status()
            .unwrap()
            .code()
    };
    let root = temp.path().join("work");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("note.txt"), "sample").unwrap();
    let engine = Arc::new(Engine::open(&dir).unwrap());
    let id = engine.add(&root).unwrap();
    assert!(Engine::open(&other).is_ok());
    assert!(matches!(
        Engine::open(&other.join("../data")),
        Err(OpenError::InUse)
    ));
    assert_eq!(child("duplicate"), Some(23));
    assert_eq!(engine.snapshot().unwrap().locations[0].state, "Queued");
    engine.drain(|_| {}).unwrap();
    assert_eq!(engine.snapshot().unwrap().total, 1);
    engine.control(id, Action::Rescan).unwrap();
    engine
        .drain(|s| {
            if s.locations[0].state == "Indexing" {
                assert!(matches!(Engine::open(&dir), Err(OpenError::InUse)));
            }
        })
        .unwrap();
    assert_eq!(engine.snapshot().unwrap().locations[0].state, "Completed");

    let worker = engine.clone();
    engine.interrupt().unwrap();
    drop(engine);
    assert_eq!(child("duplicate"), Some(23));
    drop(worker);
    assert_eq!(child("crash"), Some(42));
    let recovered = Engine::open(&dir).unwrap();
    assert_eq!(
        recovered.snapshot().unwrap().locations[0].state,
        "Interrupted"
    );
    recovered.control(id, Action::Rescan).unwrap();
    recovered.drain(|_| {}).unwrap();
    assert_eq!(recovered.snapshot().unwrap().total, 1);
    assert_eq!(fs::read_to_string(root.join("note.txt")).unwrap(), "sample");
}

#[test]
fn lock_failure_precedes_database_creation() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("profile.lock")).unwrap();
    assert!(matches!(
        Engine::open(dir.path()),
        Err(OpenError::Unavailable)
    ));
    assert!(!dir.path().join("foundation.sqlite").exists());
}
