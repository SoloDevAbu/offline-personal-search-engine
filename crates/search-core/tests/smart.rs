#[path = "../examples/smart/fixture.rs"]
mod fixture;
use fixture::*;
use search_core::{Action, OcrAction, SemanticAction::*, pdf};
use std::{fs, path::Path};

#[test]
fn mixed_library() {
    pdf::register(env!("CARGO_BIN_EXE_pdf-worker").into());
    #[cfg(windows)]
    let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let dir = tempfile::tempdir().unwrap();
    let (e, id) = populate(dir.path(), Path::new("../.."));
    let find = |text: &str| e.search(&q(text)).unwrap();
    let pdf = find("The PDF where I read about distributed systems");
    assert_eq!(pdf.rows[0].name, "02.pdf");
    assert_eq!(pdf.rows[0].page, Some(1));
    assert!(pdf.rows[0].evidence.contains(&"Document content"));
    assert_eq!(pdf.interpretation.unwrap().chips[0].label, "PDFs");
    assert_eq!(
        find("The presentation I edited last Tuesday").rows[0].name,
        "03.pptx"
    );
    assert!(find("Payment successful").rows.is_empty());
    assert_eq!(find("Amazon invoice").rows[0].name, "Amazon invoice.txt");
    // No optional work before explicit resume, even with valid grants.
    e.set_resources(search_core::ResourcePreferences {
        automatic: true,
        ..Default::default()
    });
    e.power_source(Some(true));
    enable(&e, id);
    assert!(!e.resources().text_loaded && !e.resources().visual_loaded);
    assert_eq!(e.snapshot().unwrap().ocr.completed, 0);
    e.power_source(Some(false));
    ready(&e);
    println!("{}", measure(&e));
    let ocr = find("Payment successful ext:png");
    assert!(ocr.rows[0].evidence.contains(&"Recognized text"));
    assert!(
        find("Amazon invoice -draft")
            .rows
            .iter()
            .all(|h| !h.name.contains("draft"))
    );
    assert!(find("employee compensation location:987").rows.is_empty());
    assert!(find("a cat width:>9999").rows.is_empty());
    assert!(find("a cat color:blue ext:pdf").rows.is_empty());
    let reference = find("That screenshot containing a blue dashboard");
    assert_eq!(reference.rows[0].name, "00.png");
    assert!(reference.rows[0].visual_job.is_some());
    assert!(find("ocr:\"payment successful\"").rows[0].ocr_match);
    let mut literal = q("Documents about employee compensation");
    literal.dates.literal = true;
    assert!(e.search(&literal).unwrap().rows.is_empty());
    let mut removed = q("The PDF where I read about distributed systems");
    removed.dates.removed = vec![0];
    assert!(
        e.search(&removed)
            .unwrap()
            .rows
            .iter()
            .any(|h| h.name.ends_with(".pptx"))
    );
    let mut names = vec![];
    let mut request = q("employee compensation");
    assert_eq!(e.search(&request).unwrap().rows[0].name, "02.md");
    assert!(e.resources().text_loaded);
    e.release_idle();
    assert!(!e.resources().text_loaded && !e.resources().visual_loaded);
    assert_eq!(e.search(&request).unwrap().rows[0].name, "02.md");
    assert!(e.resources().text_loaded);
    // Equal IDs from the two surfaces are independent, even under inference.
    std::thread::scope(|scope| {
        let main = scope.spawn(|| e.search_request(498, &request));
        let launcher = scope.spawn(|| e.launcher_request(498, &request));
        assert_eq!(
            main.join().unwrap().unwrap().rows[0].id,
            launcher.join().unwrap().unwrap().rows[0].id
        );
    });
    e.cancel_launcher(499);
    assert!(e.launcher_request(499, &request).is_err());
    assert!(e.search_request(499, &request).is_ok());
    e.cancel_request(500);
    assert!(e.launcher_request(500, &request).is_ok());
    assert!(e.search_request(499, &request).is_err());
    e.ocr_control(OcrAction::Disable).unwrap();
    assert!(find("ocr:\"payment successful\"").rows.is_empty());
    e.visual_control(Clear).unwrap();
    assert!(find("a close up of a cat").rows.is_empty());
    let folder = dir.path().join("collection");
    fs::write(
        folder.join("02.md"),
        "Vanilla pudding and homemade custard.",
    )
    .unwrap();
    e.semantic_control(Pause).unwrap();
    for i in 0..152 {
        fs::write(
            folder.join(format!("staff-{i:03}.txt")),
            "employee compensation",
        )
        .unwrap();
    }
    e.control(id, Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    loop {
        let page = e.search(&request).unwrap();
        for hit in page.rows {
            assert_ne!(hit.name, "02.md");
            names.push(hit.name);
        }
        if !page.more {
            break;
        }
        request.offset += 60;
        assert!(request.offset < 300);
    }
    assert_eq!(
        names.iter().filter(|n| n.starts_with("staff-")).count(),
        152
    );
    let n = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), n);
    e.control(id, Action::Disable).unwrap();
    assert!(find("employee compensation").rows.is_empty());
    assert!(
        e.launcher_request(600, &q("employee compensation"))
            .unwrap()
            .rows
            .is_empty()
    );
    e.interrupt().unwrap();
}
