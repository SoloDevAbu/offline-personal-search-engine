// Calendar arithmetic stays in civil dates until the final conversion.
// A span has two inclusive calendar days. Rolling hours use epoch seconds.
use super::*;
use chrono::{Datelike, Months, NaiveTime};

const INVALID: &str = "Check the calendar date and year";
const LIMIT: &str = "Choose a duration between 1 and 9,999";
const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const WEEKDAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

#[derive(Clone, Copy)]
struct Span {
    first: NaiveDate,
    last: NaiveDate,
}
impl Span {
    fn day(d: NaiveDate) -> Self {
        Self { first: d, last: d }
    }
    fn month(d: NaiveDate) -> Result<Self, String> {
        let first = d.with_day(1).ok_or(INVALID)?;
        let last = first
            .checked_add_months(Months::new(1))
            .and_then(|d| d.pred_opt())
            .ok_or(INVALID)?;
        Ok(Self { first, last })
    }
}
fn month(s: &str) -> Option<u32> {
    MONTHS.iter().position(|m| *m == s).map(|i| i as u32 + 1)
}
fn year(s: &str) -> Option<i32> {
    (s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}
fn number(s: &str) -> Option<u32> {
    match s {
        "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        "ten" => Some(10),
        "thirty" => Some(30),
        _ => s.parse().ok(),
    }
}
fn amount(s: &str) -> Result<u32, String> {
    number(s)
        .filter(|n| (1..=9999).contains(n))
        .ok_or_else(|| LIMIT.into())
}
fn absolute(w: Words<'_>) -> Result<Option<(Span, usize)>, String> {
    let (a, b, c) = (w.at(0), w.at(1), w.at(2));
    let (m, d, y, count) = if let Some(m) = month(a) {
        if let Some(y) = year(b) {
            (m, None, y, 2)
        } else if let (Ok(d), Some(y)) = (b.trim_end_matches(',').parse::<u32>(), year(c)) {
            (m, Some(d), y, 3)
        } else {
            return Ok(None);
        }
    } else if let (Ok(d), Some(m), Some(y)) = (a.parse::<u32>(), month(b), year(c)) {
        (m, Some(d), y, 3)
    } else {
        return Ok(None);
    };
    let date = NaiveDate::from_ymd_opt(y, m, d.unwrap_or(1))
        .filter(|_| y > 0)
        .ok_or(INVALID)?;
    Ok(Some((
        if d.is_some() {
            Span::day(date)
        } else {
            Span::month(date)?
        },
        count,
    )))
}
fn span(w: Words<'_>, today: NaiveDate) -> Result<Option<(Span, usize)>, String> {
    let (a, b, c) = (w.at(0), w.at(1), w.at(2));
    let earlier = |n: u32| today.checked_sub_days(Days::new(n.into())).ok_or(INVALID);
    let week = |back: u32| earlier(today.weekday().num_days_from_monday() + 7 * back);
    let (period, count) = match a {
        "today" => (Span::day(today), 1),
        "yesterday" => (Span::day(earlier(1)?), 1),
        "this" if part(b).is_some() => (Span::day(today), 1),
        "last" | "this" => {
            let back = u32::from(a == "last");
            let p = match b {
                "week" | "weekend" => {
                    let mon = week(back)?;
                    Span {
                        first: if b == "weekend" {
                            mon + Days::new(5)
                        } else {
                            mon
                        },
                        last: mon + Days::new(6),
                    }
                }
                "month" => Span::month(
                    today
                        .with_day(1)
                        .unwrap()
                        .checked_sub_months(Months::new(back))
                        .ok_or(INVALID)?,
                )?,
                "year" => {
                    let y = today.year() - back as i32;
                    Span {
                        first: NaiveDate::from_ymd_opt(y, 1, 1).ok_or(INVALID)?,
                        last: NaiveDate::from_ymd_opt(y, 12, 31).ok_or(INVALID)?,
                    }
                }
                _ => {
                    let Some(d) = WEEKDAYS.iter().position(|v| *v == b) else {
                        return Ok(None);
                    };
                    let weekday = today.weekday().num_days_from_monday();
                    let target = d as u32;
                    let day = if a == "this" {
                        week(0)? + Days::new(target.into())
                    } else {
                        earlier((weekday + 6 - target) % 7 + 1)?
                    };
                    Span::day(day)
                }
            };
            (p, 2)
        }
        _ if c == "ago"
            && matches!(b, "day" | "days" | "week" | "weeks")
            && number(a).is_some() =>
        {
            let n = amount(a)?;
            (
                if b.starts_with("week") {
                    let first = week(n)?;
                    Span {
                        first,
                        last: first + Days::new(6),
                    }
                } else {
                    Span::day(earlier(n)?)
                },
                3,
            )
        }
        _ => return absolute(w),
    };
    Ok(Some((period, count)))
}
fn part(word: &str) -> Option<(u32, u32)> {
    match word {
        "morning" => Some((6, 12)),
        "afternoon" => Some((12, 18)),
        "evening" => Some((18, 22)),
        _ => None,
    }
}
fn time(w: Words<'_>) -> Result<Option<(NaiveTime, usize)>, String> {
    let token = w.at(0);
    let (digits, suffix, n) = if let Some(d) = token.strip_suffix("am") {
        (d, "am", 1)
    } else if let Some(d) = token.strip_suffix("pm") {
        (d, "pm", 1)
    } else {
        (token, w.at(1), 2)
    };
    if !matches!(suffix, "am" | "pm") || !digits.starts_with(|c: char| c.is_ascii_digit()) {
        return Ok(None);
    }
    let (h, m) = digits.split_once(':').unwrap_or((digits, "00"));
    let bad = "Use a valid time such as 5 PM or 9:30 AM";
    let hour = h
        .parse::<u32>()
        .ok()
        .filter(|v| (1..=12).contains(v))
        .ok_or(bad)?;
    let minute = m.parse::<u32>().ok().filter(|_| m.len() == 2).ok_or(bad)?;
    let t = NaiveTime::from_hms_opt(hour % 12 + if suffix == "pm" { 12 } else { 0 }, minute, 0)
        .ok_or(bad)?;
    Ok(Some((t, n)))
}
type Window = (Option<NaiveTime>, Option<NaiveTime>, usize);
fn time_window(w: Words<'_>) -> Result<Option<Window>, String> {
    if let Some((a, b)) = part(w.at(0)) {
        return Ok(Some((
            NaiveTime::from_hms_opt(a, 0, 0),
            NaiveTime::from_hms_opt(b, 0, 0),
            1,
        )));
    }
    if !matches!(w.at(0), "before" | "after" | "between") {
        return Ok(None);
    }
    let Some((t, n)) = time(w.skip(1))? else {
        return Ok(None);
    };
    Ok(Some(match w.at(0) {
        "before" => (None, Some(t), 1 + n),
        "after" => (Some(t), None, 1 + n),
        _ => {
            if w.at(n + 1) != "and" {
                return Err("Use between 2 PM and 6 PM".into());
            }
            let (end, k) = time(w.skip(n + 2))?.ok_or("Add the ending time")?;
            (Some(t), Some(end), n + k + 2)
        }
    }))
}

fn between(w: Words<'_>, today: NaiveDate) -> Result<Option<(Span, usize)>, String> {
    // January and March 2025 share the year. No inference across a year break.
    let (first, n) = if let (Some(m), "and", Some(_), Some(y)) =
        (month(w.at(0)), w.at(1), month(w.at(2)), year(w.at(3)))
    {
        (NaiveDate::from_ymd_opt(y, m, 1).ok_or(INVALID)?, 1)
    } else if let Some((p, n)) = span(w, today)? {
        (p.first, n)
    } else {
        return Ok(None);
    };
    if w.at(n) != "and" {
        return Err("Use between January and March 2025".into());
    }
    let (b, k) = span(w.skip(n + 1), today)?.ok_or("Add the ending date")?;
    Ok(Some((
        Span {
            first,
            last: b.last,
        },
        n + 1 + k,
    )))
}

pub(super) fn resolve<T: TimeZone>(
    w: Words<'_>,
    column: Column,
    clock: &Clock<T>,
) -> Result<Option<(Bounds, usize)>, String> {
    let prefix = match (w.at(0), w.at(1), w.at(2)) {
        ("within" | "in", "the", "last" | "past") => 3,
        ("last" | "past", _, _) => 1,
        _ => 0,
    };
    if prefix != 0
        && matches!(w.at(prefix + 1), "day" | "days" | "hour" | "hours")
        && number(w.at(prefix)).is_some()
    {
        let n = amount(w.at(prefix))?;
        let bounds = if w.at(prefix + 1).starts_with("hour") {
            if column == Column::Taken {
                return Err(DAY_ONLY.into());
            }
            Bounds::seconds(
                clock
                    .reference
                    .checked_sub(i64::from(n) * 3600 - 1)
                    .ok_or(INVALID)?,
                clock.reference,
                clock,
            )?
        } else {
            let d = clock.today()?;
            Bounds::days(
                column,
                Some(d - Days::new(u64::from(n - 1))),
                Some(d),
                clock,
            )?
        };
        return Ok(Some((bounds, prefix + 2)));
    }
    let op = w.at(0);
    let skip = usize::from(matches!(op, "before" | "after" | "since" | "between"));
    let rest = w.skip(skip);
    if !matches!(rest.at(0), "today" | "yesterday" | "last" | "this")
        && month(rest.at(0)).is_none()
        && number(rest.at(0)).is_none()
    {
        return Ok(None);
    }
    let today = clock.today()?;
    let Some((p, n)) = (if op == "between" {
        between(rest, today)?
    } else {
        span(rest, today)?
    }) else {
        return Ok(None);
    };
    if p.first > p.last {
        return Err("Start of date range must not exceed its end".into());
    }
    if skip == 0
        && let Some((from, to, k)) = time_window(w.skip(n))?
    {
        if column == Column::Taken {
            return Err(DAY_ONLY.into());
        }
        if p.first != p.last {
            return Err("Specify a single day for a time of day".into());
        }
        let stamp = |t| {
            first_instant(&clock.zone, p.first.and_time(t))
                .ok_or("That local time does not exist in your time zone")
        };
        let lo = match from {
            Some(t) => stamp(t)? + i64::from(w.at(n) == "after"),
            None => midnight(&clock.zone, p.first)?,
        };
        let hi = match to {
            Some(t) => stamp(t)?,
            None => midnight(&clock.zone, p.last.succ_opt().ok_or(INVALID)?)?,
        } - 1;
        if lo > hi {
            return Err("Choose a time range ending after its start".into());
        }
        return Ok(Some((Bounds::seconds(lo, hi, clock)?, n + k)));
    }
    let (start, end) = match op {
        "before" => (None, Some(p.first.pred_opt().ok_or(INVALID)?)),
        "after" => (Some(p.last.succ_opt().ok_or(INVALID)?), None),
        "since" => (Some(p.first), Some(today)),
        _ => (Some(p.first), Some(p.last)),
    };
    Ok(Some((Bounds::days(column, start, end, clock)?, n + skip)))
}
