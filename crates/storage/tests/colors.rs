use storage::{
    Database, Entry,
    images::{Photo, Swatch, lab},
    search::Query,
};
#[test]
fn indexed_sphere_and_order_match_brute_force() {
    let mut db = Database::open(std::path::Path::new(":memory:")).unwrap();
    let mut expected = vec![];
    let tx = db.transaction().unwrap();
    for i in 0..1000u32 {
        let rgb = if i % 8 == 0 {
            0x4070b0
        } else {
            i.wrapping_mul(0xaf1937) & 0xffffff
        };
        let weight = (i % 400) * 10 + 6000;
        let second = 0xfee0ac;
        let p = Photo {
            format: "PNG".into(),
            taken: (i == 0).then_some(20251215),
            width: 1920,
            height: 1080,
            rotation: 1,
            palette: vec![
                Swatch {
                    rgb,
                    weight: weight as u16,
                },
                Swatch {
                    rgb: second,
                    weight: (10000 - weight) as u16,
                },
            ],
            ..Default::default()
        };
        let id = storage::save(
            &tx,
            &Entry {
                image: Some(Box::new(p)),
                path: format!("img{i:04}.png").into(),
                size: i.into(),
                created: None,
                stamp: (1000 - i64::from(i)) * 1_000_000_000,
                identity: i.to_string(),
                category: "image",
                status: "Indexed".into(),
                text: None,
            },
        )
        .unwrap();
        let distance = lab(rgb)
            .into_iter()
            .zip(lab(0x4070b0))
            .map(|(a, b)| (a - b).pow(2))
            .sum::<i32>();
        if distance <= 120 * 120 {
            expected.push((i64::from(weight) * 14400 - 40000 * i64::from(distance), id))
        }
    }
    tx.commit().unwrap();
    let photos = db
        .search(&Query {
            text: "color:#4070b0 photos captured December 2025".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(photos.rows.len(), 1);
    assert_eq!(photos.rows[0].name, "img0000.png");
    expected.sort_unstable_by(|a, b| b.cmp(a));
    let mut query = Query {
        text: "type:image color:#4070B0 width:>=1920 ratio:16:9".into(),
        ..Default::default()
    };
    let plan = db.explain(&query).unwrap();
    assert!(
        plan.iter()
            .any(|s| s.contains("COVERING INDEX gamut") && s.contains("SEARCH")),
        "{plan:?}"
    );
    let mut got = Vec::new();
    loop {
        let page = db.search(&query).unwrap();
        got.extend(page.rows.iter().map(|h| h.id));
        if !page.more {
            break;
        }
        query.offset += 60;
    }
    assert_eq!(got, expected.iter().map(|&(_, id)| id).collect::<Vec<_>>());
    // The top candidates can all fail a selective metadata constraint.
    // Continue in ranked order until the page is full or candidates run out.
    let filtered = db
        .search(&Query {
            text: "color:#4070b0 size:<200B".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        filtered.rows.iter().map(|h| h.id).collect::<Vec<_>>(),
        expected
            .iter()
            .filter(|(_, id)| *id <= 200)
            .take(60)
            .map(|&(_, id)| id)
            .collect::<Vec<_>>()
    );
    query.sort = "name".into();
    query.offset = 0;
    assert!(
        db.search(&query)
            .unwrap()
            .rows
            .windows(2)
            .all(|w| w[0].name < w[1].name)
    );
    for text in [
        "color:green,blue",
        "color:#ff5733",
        "dominant:purple",
        "color:#4070b0 OR name:img0001",
        "(color:red OR color:orange) ext:png",
        "name:img -color:#aa5733",
        "color:blue AND color:red",
    ] {
        db.search(&Query {
            text: text.into(),
            ..Default::default()
        })
        .unwrap();
    }
    for text in [
        "color:#ggx",
        "color:blue~31",
        "color:red,",
        "dominant:#fff",
        "width:1MB",
        "height:1.3",
        "width:4294967296",
        "dimensions:1x0",
        "ratio:1:0",
        "orientation:wide",
        "grayscale:maybe",
        "brightness:dim",
        "taken:2025-02-29",
    ] {
        assert!(
            db.search(&Query {
                text: text.into(),
                ..Default::default()
            })
            .is_err(),
            "{text}"
        );
    }
}
