use super::*;
use crate::search::Query;
use chrono::{FixedOffset, Utc};
fn query(s: &str) -> Query {
    Query {
        text: s.into(),
        ..Default::default()
    }
}
fn at(s: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp()
}
const NOW: &str = "2026-12-29T10:30:00Z"; // Tuesday
fn parse(s: &str) -> Expr {
    parse_at(&query(s), Utc, at(NOW)).unwrap().0
}

#[test]
fn calendar_and_structured_filters_agree() {
    for (words, iso) in [
        ("today", "modified:2026-12-29"),
        ("yesterday", "modified:2026-12-28"),
        ("last Tuesday", "modified:2026-12-22"),
        ("last Sunday", "modified:2026-12-27"),
        ("this week", "modified:2026-12-28..2027-01-03"),
        ("last week", "modified:2026-12-21..2026-12-27"),
        ("last weekend", "modified:2026-12-26..2026-12-27"),
        ("last month", "modified:2026-11-01..2026-11-30"),
        ("this month", "modified:2026-12-01..2026-12-31"),
        ("last year", "modified:2025-01-01..2025-12-31"),
        ("this year", "modified:2026-01-01..2026-12-31"),
        ("3 days ago", "modified:2026-12-26"),
        ("2 weeks ago", "modified:2026-12-14..2026-12-20"),
        ("within the last 7 days", "modified:week"),
        ("last seven days", "modified:2026-12-23..2026-12-29"),
        ("in the past 30 days", "modified:month"),
        ("December 2025", "modified:2025-12-01..2025-12-31"),
        ("December 15, 2025", "modified:2025-12-15"),
        ("15 December 2025", "modified:2025-12-15"),
        ("before January 2025", "modified:<2025-01-01"),
        ("after March 2025", "modified:>=2025-04-01"),
        ("since last Monday", "modified:2026-12-28..2026-12-29"),
        (
            "between January and March 2025",
            "modified:2025-01-01..2025-03-31",
        ),
        (
            "between December 2024 AND February 2025",
            "modified:2024-12-01..2025-02-28",
        ),
        (
            "changed within the last 3 days",
            "modified:2026-12-27..2026-12-29",
        ),
        ("captured February 29, 2024", "taken:2024-02-29"),
        ("photographed last Tuesday", "taken:2026-12-22"),
        (
            "(invoice OR receipt) from last week",
            "(invoice OR receipt) modified:2026-12-21..2026-12-27",
        ),
        (
            "content:\"distributed systems\" modified this year",
            "content:\"distributed systems\" modified:2026-01-01..2026-12-31",
        ),
        (
            "ocr:\"payment successful\" from last month",
            "ocr:\"payment successful\" modified:2026-11-01..2026-11-30",
        ),
        (
            "ext:pdf modified last month",
            "ext:pdf modified:2026-11-01..2026-11-30",
        ),
        ("files from last week", "modified:2026-12-21..2026-12-27"),
        (
            "invoices from December 2025",
            "invoices modified:2025-12-01..2025-12-31",
        ),
        (
            "updated yesterday OR NOT today",
            "modified:yesterday OR NOT modified:today",
        ),
    ] {
        assert_eq!(parse(words), parse(iso), "{words}");
    }
    for (words, field) in [
        ("presentations", "ext:ppt,pptx"),
        ("PDFs", "ext:pdf"),
        ("photos", "type:image"),
        ("images", "type:image"),
        ("videos", "type:video"),
        ("audio files", "type:audio"),
        ("Excel files", "ext:xls,xlsx"),
        ("documents", "type:document"),
        ("spreadsheets", "ext:xls,xlsx,ods,csv,tsv"),
        ("archives", "type:archive"),
    ] {
        assert_eq!(
            parse(&format!("{words} created yesterday")),
            parse(&format!("{field} created:yesterday"))
        );
    }
}
#[test]
fn hours_and_clock() {
    for (words, a, b) in [
        (
            "this morning",
            "2026-12-29T06:00:00Z",
            "2026-12-29T12:00:00Z",
        ),
        (
            "today afternoon",
            "2026-12-29T12:00:00Z",
            "2026-12-29T18:00:00Z",
        ),
        (
            "yesterday evening",
            "2026-12-28T18:00:00Z",
            "2026-12-28T22:00:00Z",
        ),
        (
            "yesterday after 5 PM",
            "2026-12-28T17:00:01Z",
            "2026-12-29T00:00:00Z",
        ),
        (
            "today before 10 AM",
            "2026-12-29T00:00:00Z",
            "2026-12-29T10:00:00Z",
        ),
        (
            "last Friday between 2 PM and 6 PM",
            "2026-12-25T14:00:00Z",
            "2026-12-25T18:00:00Z",
        ),
        (
            "today between 12:30am and 12 PM",
            "2026-12-29T00:30:00Z",
            "2026-12-29T12:00:00Z",
        ),
        (
            "last 24 hours",
            "2026-12-28T10:30:01Z",
            "2026-12-29T10:30:01Z",
        ),
    ] {
        assert_eq!(
            parse(words),
            Expr::Meta(Filter::Range(
                Column::Modified,
                Some(at(a)),
                Some(at(b) - 1)
            )),
            "{words}"
        )
    }
    let zone = FixedOffset::east_opt(19800).unwrap(); // Asia/Kolkata
    let (expr, meta) = parse_at(&query("yesterday"), zone, at("2024-02-29T19:00:00Z")).unwrap();
    assert_eq!(
        expr,
        Expr::Meta(Filter::Range(
            Column::Modified,
            Some(at("2024-02-28T18:30:00Z")),
            Some(at("2024-02-29T18:29:59Z"))
        ))
    );
    assert_eq!(meta.unwrap().next, at("2024-03-01T18:30:00Z"));
}
#[test]
fn controlled_interpretation() {
    for s in [
        "May",
        "Friday",
        "March",
        "last",
        "edited last",
        "invoices",
        "today.txt",
        "last-week.md",
        "Projects/May",
        "name:today",
        "content:\"last month\"",
        "path:\"Projects/May\"",
        "\"last Tuesday\"",
        "name:\"December report\"",
        "ocr:yesterday",
        "December report",
        "report 2025",
    ] {
        assert!(
            parse_at(&query(s), Utc, at(NOW)).unwrap().1.is_none(),
            "{s}"
        );
    }
    for s in [
        "taken this morning",
        "captured last 24 hours",
        "yesterday after 13 PM",
        "today before 10:83 AM",
        "today between 6 PM and 2 PM",
        "February 29, 2025",
        "last 0 days",
        "last 10000 days",
        "between June and March 2025",
        "February 31, 2024",
        "between yesterday and",
    ] {
        assert!(parse_at(&query(s), Utc, at(NOW)).is_err(), "{s}");
    }
    let mut q = query("presentations edited last Tuesday");
    let chips = parse_at(&q, Utc, at(NOW)).unwrap().1.unwrap().chips;
    assert_eq!(chips[0].label, "PowerPoint presentations");
    assert_eq!(chips[1].label, "Modified · Dec 22, 2026");
    q.dates.removed.push(0);
    q.dates.edits.push(DateEdit {
        index: 1,
        from: "2026-12-01".into(),
        to: "2026-12-02".into(),
    });
    assert_eq!(
        parse_at(&q, Utc, at(NOW)).unwrap().0,
        parse("modified:2026-12-01..2026-12-02")
    );
    q.dates.literal = true;
    assert_eq!(
        parse_at(&q, Utc, at(NOW)).unwrap().0,
        Expr::And(
            ["presentations", "edited", "last", "tuesday"]
                .map(|text| Expr::Text(Term {
                    field: Scope::All,
                    text: text.into(),
                    quoted: false
                }))
                .to_vec()
        )
    );
    let (_, details) = parse_at(&query("NOT (invoice OR yesterday) today"), Utc, at(NOW)).unwrap();
    let chips = details.unwrap().chips;
    assert!(chips[0].label.starts_with("Inside NOT"));
    assert!(!chips[1].label.starts_with("Inside NOT"));
    let mut branch = query("receipt OR NOT (today)");
    branch.dates.removed.push(0);
    assert_eq!(parse_at(&branch, Utc, at(NOW)).unwrap().0, parse("receipt"));
    assert!(parse_at(&query("last 24 hours"), Utc, i64::MIN).is_err());
}

// A fresh process per TZ avoids mutating the test runner's process-wide timezone.
#[cfg(unix)]
#[test]
fn local_zones() {
    let Ok(zone) = std::env::var("OPSE_TEST_ZONE") else {
        for zone in ["Asia/Kolkata", "UTC", "America/New_York", "Europe/Berlin"] {
            assert!(
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "search::parser::date_tests::local_zones"])
                    .env("TZ", zone)
                    .env("OPSE_TEST_ZONE", zone)
                    .status()
                    .unwrap()
                    .success(),
                "{zone}"
            );
        }
        return;
    };
    let range = |words, now| {
        let (expr, _) = parse_at(&query(words), Local, at(now)).unwrap();
        let Expr::Meta(Filter::Range(_, Some(a), Some(b))) = expr else {
            panic!()
        };
        (a, b + 1)
    };
    let (spring, fall) = match zone.as_str() {
        "Asia/Kolkata" | "UTC" => {
            let offset = if zone == "UTC" { 0 } else { 19800 };
            assert_eq!(range("today", NOW).0, at("2026-12-29T00:00:00Z") - offset);
            return;
        }
        "America/New_York" => {
            let a = "2025-03-09T12:00:00Z";
            let b = "2025-11-02T12:00:00Z";
            assert!(parse_at(&query("today before 2:30 AM"), Local, at(a)).is_err());
            assert_eq!(
                range("today before 1:30 AM", b).1,
                at("2025-11-02T05:30:00Z")
            );
            (a, b)
        }
        _ => ("2025-03-30T12:00:00Z", "2025-10-26T12:00:00Z"),
    };
    for (now, hours) in [(spring, 23), (fall, 25)] {
        let (a, b) = range("today", now);
        assert_eq!(b - a, hours * 3600);
        let (a, b) = range("last 24 hours", now);
        assert_eq!(b - a, 86400);
    }
}
