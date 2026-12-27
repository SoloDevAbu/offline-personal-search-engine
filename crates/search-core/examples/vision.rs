// Real file decoding and ranking, separate from synthetic lookup tiers.
use search_core::{Engine, SemanticAction::*};
use std::{
    env, fs,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}
fn pct(mut xs: Vec<f64>, n: usize) -> f64 {
    xs.sort_by(f64::total_cmp);
    xs[(xs.len() * n - 1) / 100]
}
fn stage(label: &str) {
    println!("{label}");
    thread::sleep(Duration::from_millis(50))
}
fn main() {
    search_core::pdf::init();
    let root = PathBuf::from(env::args_os().nth(1).unwrap());
    let full = env::args().nth(2).unwrap() == "full";
    let folder = root.join("samples");
    fs::create_dir(&folder).unwrap();
    let questions = include_str!("../../../fixtures/visual/queries.txt")
        .lines()
        .collect::<Vec<_>>();
    for i in 0..questions.len() {
        fs::copy(
            format!("fixtures/visual/{i}.png"),
            folder.join(format!("{i}.png")),
        )
        .unwrap();
    }
    fs::write(
        folder.join("rules.md"),
        "Employee payroll, salaries and compensation",
    )
    .unwrap();
    let e =
        Arc::new(Engine::open_with_model(&root.join("db"), "src-tauri/minilm.q8".into()).unwrap());
    e.listen(Default::default(), |_| {}).unwrap();
    let id = e.add(&folder).unwrap();
    e.drain(|_| {}).unwrap();
    let wait = |e: &Engine, concurrent: bool| {
        let start = Instant::now();
        let mut keyword = vec![];
        let mut semantic = vec![];
        loop {
            let state = e.snapshot().unwrap().visual;
            if state.state == "Ready" {
                assert_eq!(state.indexed, questions.len());
                break;
            }
            assert_ne!(state.state, "Unavailable");
            assert!(start.elapsed() < Duration::from_secs(90));
            if concurrent {
                for flag in [false, true] {
                    let page = e
                        .search(&Query {
                            text: "compensation".into(),
                            semantic: flag,
                            ..Default::default()
                        })
                        .unwrap();
                    assert!(!page.rows.is_empty());
                    if flag {
                        semantic.push(page.ms)
                    } else {
                        keyword.push(page.ms)
                    }
                }
            }
            thread::sleep(Duration::from_millis(35));
        }
        (keyword, semantic)
    };
    stage("disabled");
    e.visual_control(Enable { roots: vec![id] }).unwrap();
    let start = Instant::now();
    wait(&e, false);
    let throughput = questions.len() as f64 * 1000. / ms(start);
    stage("active");
    let bytes = e.visual_bytes().unwrap();
    let rev = e.snapshot().unwrap().visual.revision;
    let start = Instant::now();
    e.control(id, search_core::Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    wait(&e, false);
    assert_eq!(e.snapshot().unwrap().visual.revision, rev);
    let rescan = ms(start);
    if full {
        stage("idle");
        thread::sleep(Duration::from_secs(11));
    } else {
        e.interrupt().unwrap();
    }
    let e = if full {
        e
    } else {
        drop(e);
        let e = Arc::new(
            Engine::open_with_model(&root.join("db"), "src-tauri/minilm.q8".into()).unwrap(),
        );
        e.listen(Default::default(), |_| {}).unwrap();
        e
    };
    let search = |s: &str| {
        e.search(&Query {
            visual: true,
            text: s.into(),
            ..Default::default()
        })
        .unwrap()
    };
    stage("unloaded");
    let cold = search(questions[0]).ms;
    stage("warm");
    let mut recall = 0;
    let mut reciprocal = 0.;
    let mut warm = vec![];
    for (i, s) in questions.iter().enumerate() {
        let page = search(s);
        warm.push(page.ms);
        if let Some(rank) = page.rows.iter().position(|h| h.name == format!("{i}.png")) {
            recall += usize::from(rank < 3);
            reciprocal += 1. / (rank + 1) as f64;
        }
    }
    let mrr = reciprocal / questions.len() as f64;
    assert!(recall >= 11 && mrr > 0.8);
    let mut keyword = vec![];
    let mut semantic = vec![];
    if full {
        stage("shared");
        e.semantic_control(Enable { roots: vec![id] }).unwrap();
        let start = Instant::now();
        while e.snapshot().unwrap().semantic.state != "Ready" {
            assert!(start.elapsed() < Duration::from_secs(30));
            thread::sleep(Duration::from_millis(20))
        }
        e.visual_control(Rebuild).unwrap();
        (keyword, semantic) = wait(&e, true);
        e.semantic_control(Clear).unwrap();
    }
    e.visual_control(Clear).unwrap();
    stage("cleared");
    e.interrupt().unwrap();
    let concurrent = |xs: Vec<f64>| (!xs.is_empty()).then(|| pct(xs, 95));
    println!(
        "{}",
        serde_json::json!({"images":questions.len(),"recall3":recall as f64/questions.len() as f64,"mrr":mrr,"indexBytes":bytes,"imagesPerSec":throughput,"rescanMs":rescan,"coldMs":cold,"warmP50Ms":pct(warm.clone(),50),"warmP95Ms":pct(warm,95),"keywordDuringP95Ms":concurrent(keyword),"semanticDuringP95Ms":concurrent(semantic)})
    );
}
