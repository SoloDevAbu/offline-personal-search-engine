use super::*;
use std::fs;
const ONE: &str = include_str!("../fixtures/individual.txt");
const BUNDLE: &str = include_str!("../fixtures/bundle.txt");

#[test]
fn signed_one_time_entitlements() {
    let trust = Trust::development();
    let one = trust.verify(ONE).unwrap();
    assert_eq!(one.masked, "••••1729");
    assert_eq!(one.purchase, Purchase::Individual);
    assert_eq!(trust.verify(BUNDLE).unwrap().purchase, Purchase::Bundle);
    assert_eq!(
        trust.verify(include_str!("../fixtures/wrong.txt")),
        Err(ENTITLEMENT)
    );
    for bad in [
        include_str!("../fixtures/bad-date.txt"),
        include_str!("../fixtures/wrong-scope.txt"),
        include_str!("../fixtures/invalid.txt"),
    ] {
        assert!(trust.verify(bad).is_err());
    }
}

#[test]
fn malformed_and_modified_input_fails_closed() {
    let t = Trust::development();
    let (message, _) = ONE.rsplit_once('.').unwrap();
    let (_, signature) = BUNDLE.rsplit_once('.').unwrap();
    assert_eq!(t.verify(&format!("{message}.{signature}")), Err(INVALID));
    let altered = ONE.replacen(".ey", ".dy", 1);
    assert_eq!(t.verify(&altered), Err(INVALID));
    for bad in [
        "",
        "abu1",
        "abu1.sample-v1....",
        "Abu Store",
        &"a".repeat(LIMIT + 1),
        &ONE.replace("abu1", "abu2"),
        &ONE.replace("sample-v1", "unknown"),
        &ONE.replace('.', "!"),
    ] {
        let error = t.verify(bad).unwrap_err();
        assert!(!error.contains("example-"));
    }
}

#[test]
fn commercial_configuration_and_rotation() {
    use ed25519_dalek::{Signer, SigningKey};
    assert!(Trust::commercial(&[]).is_err());
    assert!(Trust::commercial(&[("store-fake", SAMPLE)]).is_err());
    assert!(Trust::commercial(&[("store-first", "bad")]).is_err());
    // Ephemeral synthetic issuers. Neither secret material nor signatures leave this test.
    let mut seed = [0; 32];
    let mut fresh = || {
        getrandom::fill(&mut seed).unwrap();
        let secret = SigningKey::from_bytes(&seed);
        let public: &'static str = B64.encode(secret.verifying_key()).leak();
        (secret, public)
    };
    let (first, a) = fresh();
    let (second, b) = fresh();
    let keys = Box::leak(Box::new([("store-1", a), ("store-2", b)]));
    assert!(Trust::commercial(Box::leak(Box::new([("store-1", a), ("store-1", b)]))).is_err());
    let t = Trust::commercial(keys).unwrap();
    assert!(!t.allows_search(false) && t.allows_search(true));
    assert!(t.verify(ONE).is_err());
    assert!(Trust::development().allows_search(false));
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path(), t);
    Store::new(dir.path(), Trust::development())
        .install(ONE)
        .unwrap();
    assert!(store.load().unwrap().is_none());
    for (kid, k) in [("store-1", first), ("store-2", second)] {
        for edition in ["commercial", "sample"] {
            let claims = serde_json::json!({"id":"test-only-123456789","scope":edition,"issued":"2024-02-29","purchase":"individual","products":[PRODUCT]});
            let msg = format!("abu1.{kid}.{}", B64.encode(claims.to_string()));
            let code = format!("{msg}.{}", B64.encode(k.sign(msg.as_bytes()).to_bytes()));
            assert_eq!(store.install(&code).is_ok(), edition == "commercial");
            assert!(Trust::development().verify(&code).is_err());
        }
    }
    assert!(t.allows_search(store.load().unwrap().is_some()));
    store.remove().unwrap();
    assert!(!t.allows_search(store.load().unwrap().is_some()));
}

#[test]
fn atomic_replacement_interruption_restart_corruption_and_removal() {
    let dir = tempfile::tempdir().unwrap();
    let make = || Store::new(dir.path(), Trust::development());
    let db = dir.path().join("foundation.sqlite");
    fs::write(&db, b"synthetic-index-with-consent").unwrap();
    let files = dir.path().join("licensing-sample");
    let path = files.join("installed.abu-license");
    assert_eq!(make().load(), Ok(None));
    let one = make().install(ONE).unwrap();
    assert!(make().install("broken").is_err());
    fs::write(files.join(".pending"), BUNDLE).unwrap();
    assert_eq!(make().load().unwrap().unwrap(), one);
    assert!(!files.join(".pending").exists());
    let lock = fs::File::open(files.join("writer.lock")).unwrap();
    lock.lock().unwrap();
    assert!(make().install(BUNDLE).is_err());
    assert_eq!(make().load().unwrap().unwrap(), one);
    drop(lock);
    let bundle = make().install(BUNDLE).unwrap();
    assert_eq!(make().load().unwrap().unwrap(), bundle);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(
            fs::metadata(&files).unwrap().permissions().mode() & 0o077,
            0
        );
    }
    fs::write(&path, [0xff; 10000]).unwrap();
    assert!(make().load().is_err());
    make().remove().unwrap();
    make().remove().unwrap();
    assert_eq!(make().load(), Ok(None));
    assert!(!path.exists());
    assert_eq!(fs::read(db).unwrap(), b"synthetic-index-with-consent");
}

#[cfg(unix)]
#[test]
fn reject_linked_license_directory() {
    let root = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(root.path(), root.path().join("licensing-sample")).unwrap();
    let store = Store::new(root.path(), Trust::development());
    assert!(store.install(ONE).is_err());
    assert!(store.load().is_err());
    assert!(store.remove().is_err());
}
