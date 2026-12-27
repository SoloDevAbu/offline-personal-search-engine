// Separate real English model work from synthetic vector retrieval tiers.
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
    let dir = PathBuf::from(env::args_os().nth(1).unwrap());
    let full = env::args().nth(2).unwrap() == "full";
    let data = dir.join("files");
    fs::create_dir(&data).unwrap();
    let mut queries = vec![];
    for (i, line) in include_str!("../../../fixtures/semantic/relevance.tsv")
        .lines()
        .enumerate()
    {
        let mut split = line.split('\t');
        queries.push(split.next().unwrap());
        fs::write(data.join(format!("a{i}.md")), split.next().unwrap()).unwrap();
        fs::write(data.join(format!("b{i}.md")), split.next().unwrap()).unwrap();
    }
    let e =
        Arc::new(Engine::open_with_model(&dir.join("db"), "src-tauri/minilm.q8".into()).unwrap());
    e.listen(Default::default(), |_| {}).unwrap();
    let root = e.add(&data).unwrap();
    e.drain(|_| {}).unwrap();
    let search = |s: &str, semantic: bool| {
        e.search(&Query {
            text: s.into(),
            semantic,
            ..Default::default()
        })
        .unwrap()
    };
    stage("disabled");
    e.semantic_control(Enable { roots: vec![root] }).unwrap();
    let wait = || {
        let mut samples = vec![];
        let t = Instant::now();
        loop {
            let status = e.snapshot().unwrap().semantic;
            if status.state == "Ready" {
                break;
            }
            assert_ne!(status.state, "Unavailable");
            assert!(t.elapsed() < Duration::from_secs(120));
            samples.push(search("staff", false).ms);
            thread::sleep(Duration::from_millis(8));
        }
        samples
    };
    stage("active");
    wait();
    let mut scores = vec![];
    for enable in [false, true] {
        let mut recall = 0.;
        let mut mrr = 0.;
        for (i, s) in queries.iter().enumerate() {
            if let Some(rank) = search(s, enable)
                .rows
                .iter()
                .position(|h| h.name == format!("a{i}.md"))
            {
                mrr += 1. / (rank + 1) as f64;
                recall += f64::from(rank < 3);
            }
        }
        scores.push((recall / queries.len() as f64, mrr / queries.len() as f64));
    }
    assert!(
        scores[1].0 >= 0.75 && scores[1].1 > scores[0].1,
        "{scores:?}"
    );
    let n = if full { 96 } else { 12 };
    for i in 0..n {
        fs::write(
            data.join(format!("long{i}.txt")),
            format!(
                "Chapter {i} about gardens. Trees and fruit bushes are important for healthy soil. "
            )
            .repeat(7),
        )
        .unwrap();
    }
    e.control(root, search_core::Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    wait();
    let chunks = e.snapshot().unwrap().semantic.chunks;
    e.semantic_control(Rebuild).unwrap();
    let start = Instant::now();
    let concurrent = wait();
    let throughput = chunks as f64 * 1000. / ms(start);
    let bytes = e.semantic_bytes().unwrap();
    assert!(bytes > 0);
    // Exercise actual idle unloading in acceptance and a cold restart in smoke.
    if full {
        stage("idle");
        thread::sleep(Duration::from_secs(21));
    } else {
        e.interrupt().unwrap();
    }
    let e = if full {
        e
    } else {
        drop(e);
        let e = Arc::new(
            Engine::open_with_model(&dir.join("db"), "src-tauri/minilm.q8".into()).unwrap(),
        );
        e.listen(Default::default(), |_| {}).unwrap();
        e
    };
    stage("unloaded");
    let search = |s: &str| {
        e.search(&Query {
            text: s.into(),
            semantic: true,
            ..Default::default()
        })
        .unwrap()
        .ms
    };
    let cold = search(queries[0]);
    stage("warm");
    let warm = queries
        .iter()
        .cycle()
        .take(if full { 32 } else { 8 })
        .map(|s| search(s))
        .collect::<Vec<_>>();
    e.semantic_control(Clear).unwrap();
    stage("cleared");
    e.interrupt().unwrap();
    println!(
        "{}",
        serde_json::json!({"examples":queries.len(),"keywordRecall3":scores[0].0,"keywordMRR":scores[0].1,
 "semanticRecall3":scores[1].0,"semanticMRR":scores[1].1,"chunks":chunks,"chunksPerSecond":throughput,
 "coldMs":cold,"warmP50Ms":pct(warm.clone(),50),"warmP95Ms":pct(warm,95),
 "indexBytes":bytes,"keywordDuringP95Ms":pct(concurrent,95)})
    );
}
