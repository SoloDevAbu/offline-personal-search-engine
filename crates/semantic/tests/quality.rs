use semantic::*;
use std::{path::Path, time::Instant};
#[test]
fn quality() {
    let t = Instant::now();
    let m = Model::load(Path::new("../../src-tauri/minilm.q8")).unwrap();
    println!("load {:?}", t.elapsed());
    let encode = |text: &str| m.embed(text, &|| false).unwrap();
    let docs=["Refund policy for customer purchases and returns. Reimbursement is issued to the original card.",
 "Payroll schedule, salaries, wages and staff benefits.",
 "Web performance optimization guide for reducing page load time and caching HTML resources.",
 "Leadership practices for a distributed workforce collaborating across time zones.",
 "How to get a bank loan and save money for retirement.",
 "A beginner's guide to building a website with HTML.",
 "Guide to programming television remote controls.",
 "Staff parking permits and building access badges."].map(encode);
    for (i, q) in [
        "Getting my money back",
        "Employee compensation",
        "Making websites faster",
        "Managing remote teams",
    ]
    .iter()
    .enumerate()
    {
        let v = encode(q);
        let scores = docs.map(|d| similarity(&v, &d));
        println!("{q} {scores:?}");
        assert_eq!(
            scores[i],
            scores.into_iter().fold(f32::NEG_INFINITY, f32::max)
        );
    }
    println!("total {:?}", t.elapsed());
}

#[test]
fn integrity_chunking_and_interruption() {
    let path = Path::new("../../src-tauri/minilm.q8");
    let dir = std::env::temp_dir().join(format!("invalid-mini-{}", std::process::id()));
    assert!(Model::load(&dir).is_err());
    let mut bytes = std::fs::read(path).unwrap();
    bytes[812] ^= 1;
    std::fs::write(&dir, bytes).unwrap();
    assert!(Model::load(&dir).is_err());
    std::fs::remove_file(dir).unwrap();
    let model = Model::load(path).unwrap();
    let s = "Café development. ".repeat(80) + "\x0cAnother page";
    let a = model.tokenizer.next(&s, 0).unwrap();
    let b = model.tokenizer.next(&s, a.next).unwrap();
    assert!(a.ids.len() <= 126 && a.next < a.end && b.start == a.next);
    assert!(model.encode(&a.ids, &|| true).is_none());
    assert_eq!(
        model.embed("Café", &|| false),
        model.embed("cafe", &|| false)
    );
    let mut last = b;
    while let Some(next) = model.tokenizer.next(&s, last.next) {
        assert!(next.start >= last.start && next.next > last.next);
        last = next;
    }
    assert_eq!(&s[last.start..], "Another page");
}
