//! iCalendar (RFC 5545) files, read for Home > Meeting Details (issue #283).
//!
//! A meeting comes from a calendar file the person chose: one exported from their calendar, or
//! saved from an invitation. NoteCraft reads it and nothing else; it signs in to no calendar
//! service and sends nothing anywhere. This reader takes what a meeting note needs from each
//! `VEVENT`: its title, when it is, where, its link, who organised it, who was asked, what it is
//! about, and whether it repeats. Anything else in the file is passed over.
//!
//! Times are kept the way the file says them. A UTC time (`...Z`) is a moment, shown on the
//! person's clock. A time with a `TZID` is a time on that zone's clock: NoteCraft has no zone
//! database, so it is shown as written with the zone's name beside it, never moved to a clock
//! it is not on. A time with neither is the same on every clock. A whole-day event has a date.

use std::collections::HashSet;

/// How many events one file gives, and how many repeat steps one [`between`] call follows
/// in all. The steps are counted from the window asked for, not from each event's first
/// day: a daily meeting that started in 1900 is jumped to the window arithmetically, so a
/// day view of a full calendar file costs a few steps an event, and the budget only bites
/// on a window or a file far larger than a day view.
const MAX_EVENTS: usize = 5_000;
const MAX_STEPS: i64 = 200_000;

/// When something happens, as the file said it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum When {
    /// A moment, in seconds since 1970 UTC.
    Utc(i64),
    /// A time on a clock: seconds since 1970 as if that clock were UTC, and the zone the file
    /// names for it (`None` for a time that is the same on every clock).
    Local { secs: i64, zone: Option<String> },
    /// A whole day, as days since 1970.
    Day(i64),
}

impl When {
    /// Seconds since 1970 on the person's clock, `offset` seconds ahead of UTC, for putting
    /// events in order and in a day. A time on a named zone's clock is taken as it is written,
    /// which is right when that zone is the person's own.
    pub fn local_secs(&self, offset: i32) -> i64 {
        match self {
            When::Utc(s) => s + i64::from(offset),
            When::Local { secs, .. } => *secs,
            When::Day(d) => d * 86_400,
        }
    }

    /// Moved on by `secs` seconds, or for a whole day by whole days.
    fn plus(&self, secs: i64) -> When {
        match self {
            When::Utc(s) => When::Utc(s + secs),
            When::Local { secs: s, zone } => When::Local { secs: s + secs, zone: zone.clone() },
            When::Day(d) => When::Day(d + secs.div_euclid(86_400)),
        }
    }
}

/// A person on an event: their name when the file gives one, and their address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub name: Option<String>,
    pub address: Option<String>,
}

impl Person {
    /// The name, or the address when there is no name.
    pub fn shown(&self) -> String {
        self.name.clone().or_else(|| self.address.clone()).unwrap_or_default()
    }
}

/// One event in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    pub summary: String,
    pub start: Option<When>,
    pub end: Option<When>,
    pub location: String,
    pub url: String,
    pub description: String,
    pub organizer: Option<Person>,
    pub attendees: Vec<Person>,
    /// The repeat rule as written, when the event repeats.
    pub rule: Option<String>,
    /// Days or times taken out of the repeats (`EXDATE`), as the file's own values.
    excluded: Vec<When>,
    pub cancelled: bool,
    /// Original start of an exception to a recurrence (RECURRENCE-ID).
    recurrence_id: Option<When>,
}

/// Undoes RFC 5545 text escapes: `\n`, `\,`, `\;` and `\\`.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The file's lines with folded lines joined: a line that starts with a space or a tab goes
/// on the end of the one before it.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        match (line.strip_prefix(' ').or_else(|| line.strip_prefix('\t')), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_string()),
        }
    }
    lines
}

/// One content line split into its name, its parameters and its value. Quoted parameter
/// values may hold `:` and `;`.
fn split_line(line: &str) -> Option<(String, Vec<(String, String)>, String)> {
    let mut quoted = false;
    let mut colon = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut start = 0;
    for (i, c) in head.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                parts.push(&head[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&head[start..]);
    let name = parts.first()?.trim().to_ascii_uppercase();
    let params = parts[1..]
        .iter()
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_uppercase(), v.trim().trim_matches('"').to_string()))
        .collect();
    Some((name, params, value.to_string()))
}

fn param<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Days since 1970 for a date.
fn days(y: i64, m: u32, d: u32) -> Option<i64> {
    if !(1..=12).contains(&m) || d == 0 || d > month_len(y, m) {
        return None;
    }
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = i64::from(if m > 2 { m - 3 } else { m + 9 });
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// (year, month, day) for days since 1970.
pub fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn month_len(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A `DATE` (`20261123`) or `DATE-TIME` (`20261123T090000`, `...Z`) value with its parameters.
fn when(value: &str, params: &[(String, String)]) -> Option<When> {
    let v = value.trim();
    let date = v.get(..8)?;
    let (y, m, d): (i64, u32, u32) = (date.get(..4)?.parse().ok()?, date.get(4..6)?.parse().ok()?, date.get(6..8)?.parse().ok()?);
    let day = days(y, m, d)?;
    if param(params, "VALUE").is_some_and(|t| t.eq_ignore_ascii_case("DATE")) || v.len() == 8 {
        return Some(When::Day(day));
    }
    let time = v.get(9..15)?;
    if v.as_bytes().get(8) != Some(&b'T') {
        return None;
    }
    let (h, mi, s): (i64, i64, i64) = (time.get(..2)?.parse().ok()?, time.get(2..4)?.parse().ok()?, time.get(4..6)?.parse().ok()?);
    if h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let secs = day * 86_400 + h * 3_600 + mi * 60 + s;
    if v.ends_with('Z') {
        return Some(When::Utc(secs));
    }
    Some(When::Local { secs, zone: param(params, "TZID").map(str::to_string) })
}

/// The person a `CN` parameter and a `mailto:` value name.
fn person(value: &str, params: &[(String, String)]) -> Person {
    let address = value.trim();
    let address = address.strip_prefix("mailto:").or_else(|| address.strip_prefix("MAILTO:")).unwrap_or(address);
    Person {
        name: param(params, "CN").map(|n| unescape(n).trim().to_string()).filter(|n| !n.is_empty()),
        address: (!address.is_empty()).then(|| address.to_string()),
    }
}

/// Every event in an iCalendar file, in the order the file has them.
pub fn parse(text: &str) -> Vec<Event> {
    let mut out = Vec::new();
    let mut current: Option<Event> = None;
    // Inside a part of an event that is not the event itself (an alarm), whose lines are not
    // the event's.
    let mut nested = 0usize;
    for line in unfold(text) {
        let Some((name, params, value)) = split_line(&line) else { continue };
        match (name.as_str(), value.trim().to_ascii_uppercase().as_str()) {
            ("BEGIN", "VEVENT") if current.is_none() => current = Some(Event::default()),
            ("BEGIN", _) if current.is_some() => nested += 1,
            ("END", "VEVENT") if nested == 0 => {
                if let Some(event) = current.take()
                    && (event.start.is_some() || (event.cancelled && event.recurrence_id.is_some()))
                    && out.len() < MAX_EVENTS
                {
                    out.push(event);
                }
            }
            ("END", _) if current.is_some() => nested = nested.saturating_sub(1),
            _ => {
                let Some(event) = current.as_mut().filter(|_| nested == 0) else { continue };
                match name.as_str() {
                    "UID" => event.uid = value.trim().to_string(),
                    "SUMMARY" => event.summary = unescape(&value).trim().to_string(),
                    "LOCATION" => event.location = unescape(&value).trim().to_string(),
                    "URL" => event.url = value.trim().to_string(),
                    "DESCRIPTION" => event.description = unescape(&value).trim().to_string(),
                    "DTSTART" => event.start = when(&value, &params),
                    "RECURRENCE-ID" => event.recurrence_id = when(&value, &params),
                    "DTEND" => event.end = when(&value, &params),
                    "ORGANIZER" => event.organizer = Some(person(&value, &params)),
                    "ATTENDEE" if event.attendees.len() < 500 => event.attendees.push(person(&value, &params)),
                    "RRULE" => event.rule = Some(value.trim().to_string()),
                    "EXDATE" => event.excluded.extend(value.split(',').filter_map(|v| when(v, &params))),
                    "STATUS" => event.cancelled = value.trim().eq_ignore_ascii_case("CANCELLED"),
                    _ => {}
                }
            }
        }
    }
    out
}

/// One time an event happens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    /// Which event, as its place in what [`parse`] gave.
    pub event: usize,
    pub start: When,
    pub end: Option<When>,
}

/// What a repeat rule says, as far as this reader follows it. `None` for a rule it does not
/// follow, whose event is then shown on its first day only.
struct Rule {
    freq: char,
    interval: i64,
    count: Option<usize>,
    until: Option<When>,
    /// Start of the week, Monday = 0.
    week_start: i64,
    /// Sorted day offsets from the start of the week, for a weekly rule.
    weekdays: Vec<i64>,
}

fn parse_weekday(text: &str) -> Option<i64> {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|day| day.eq_ignore_ascii_case(text.trim())).map(|at| at as i64)
}

fn rule(text: &str) -> Option<Rule> {
    let mut freq = None;
    let mut r = Rule { freq: 'D', interval: 1, count: None, until: None, week_start: 0, weekdays: Vec::new() };
    for part in text.split(';') {
        let (k, v) = part.split_once('=')?;
        match k.trim().to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = Some(match v.trim().to_ascii_uppercase().as_str() {
                    "DAILY" => 'D',
                    "WEEKLY" => 'W',
                    "MONTHLY" => 'M',
                    "YEARLY" => 'Y',
                    _ => return None,
                })
            }
            "INTERVAL" => r.interval = v.trim().parse::<i64>().ok().filter(|n| (1..=1000).contains(n))?,
            "COUNT" => r.count = Some(v.trim().parse::<usize>().ok()?),
            "UNTIL" => r.until = Some(when(v, &[])?),
            "BYDAY" => {
                for day in v.split(',') {
                    // "1MO" (the first Monday) is not followed.
                    r.weekdays.push(parse_weekday(day)?);
                }
            }
            "WKST" => r.week_start = parse_weekday(v)?,
            _ => return None,
        }
    }
    r.freq = freq?;
    if !r.weekdays.is_empty() && r.freq != 'W' {
        return None;
    }
    for day in &mut r.weekdays {
        *day = (*day - r.week_start).rem_euclid(7);
    }
    r.weekdays.sort_unstable();
    r.weekdays.dedup();
    Some(r)
}

/// True when this reader lays out every time the event repeats; false when it repeats in a way
/// only its first time is shown for.
pub fn repeats_followed(event: &Event) -> bool {
    event.rule.as_deref().is_none_or(|r| rule(r).is_some())
}

/// Monday = 0 for days since 1970 (a Thursday).
fn weekday(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}

/// The same time `months` months on, or `None` when that month has no such day.
fn plus_months(start: &When, months: i64) -> Option<When> {
    let (day, secs_in_day) = match start {
        When::Utc(s) | When::Local { secs: s, .. } => (s.div_euclid(86_400), s.rem_euclid(86_400)),
        When::Day(d) => (*d, 0),
    };
    let (y, m, d) = civil(day);
    let total = i64::from(m) - 1 + months;
    let (y, m) = (y + total.div_euclid(12), u32::try_from(total.rem_euclid(12) + 1).ok()?);
    let moved = days(y, m, d)?;
    Some(match start {
        When::Utc(_) => When::Utc(moved * 86_400 + secs_in_day),
        When::Local { zone, .. } => When::Local { secs: moved * 86_400 + secs_in_day, zone: zone.clone() },
        When::Day(_) => When::Day(moved),
    })
}

/// `a / b` rounded up, for a positive `b`; never below zero.
fn ceil_div(a: i64, b: i64) -> i64 {
    if a <= 0 { 0 } else { (a - 1) / b + 1 }
}

fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

/// How many of the first `steps` steps land in one of `months` (0 = January), where step
/// `k` is in month `first_month + k * step_months`, months counted from year 0. The pattern
/// repeats every `12 / gcd(step_months, 12)` steps, so this is arithmetic, not a walk.
fn month_hits(first_month: i64, step_months: i64, steps: i64, months: &[i64]) -> i64 {
    if steps <= 0 {
        return 0;
    }
    let period = 12 / gcd(step_months, 12);
    let hits_in = |n: i64| (0..n).filter(|k| months.contains(&(first_month + k * step_months).rem_euclid(12))).count() as i64;
    steps / period * hits_in(period) + hits_in(steps % period)
}

/// How many of `first, first + step, ...` (n values, step positive) a positive `q` divides.
fn divisible_hits(first: i64, step: i64, n: i64, q: i64) -> i64 {
    if n <= 0 || first.rem_euclid(gcd(step, q)) != 0 {
        return 0;
    }
    let period = q / gcd(step, q);
    let Some(t0) = (0..period).find(|t| (first + t * step).rem_euclid(q) == 0) else { return 0 };
    if t0 >= n { 0 } else { 1 + (n - 1 - t0) / period }
}

/// How many occurrences the first `steps` steps of a monthly or yearly rule make, where a
/// step is `step_months` months on from `start` and a month without the start's day makes
/// none (a 31st in April, a 29th in a February with 28 days). `COUNT` is counted from the
/// first occurrence, so jumping to a window years on needs this number, not a walk.
fn made_before_months(start: &When, step_months: i64, steps: i64) -> usize {
    if steps <= 0 {
        return 0;
    }
    let day = match start {
        When::Utc(s) | When::Local { secs: s, .. } => s.div_euclid(86_400),
        When::Day(d) => *d,
    };
    let (y, m, d) = civil(day);
    if d <= 28 {
        return steps as usize;
    }
    let first_month = y * 12 + i64::from(m) - 1;
    let skipped = match d {
        // February alone is too short for a 30th; February, April, June, September and
        // November for a 31st.
        30 => month_hits(first_month, step_months, steps, &[1]),
        31 => month_hits(first_month, step_months, steps, &[1, 3, 5, 8, 10]),
        // A 29th is skipped only by a February in a year that is not a leap year. The
        // February steps form their own arithmetic run of years.
        _ => {
            let februaries = month_hits(first_month, step_months, steps, &[1]);
            let period = 12 / gcd(step_months, 12);
            let Some(first) = (0..period).find(|k| (first_month + k * step_months).rem_euclid(12) == 1) else { return steps as usize };
            let first_year = (first_month + first * step_months - 1) / 12;
            let year_step = step_months / gcd(step_months, 12);
            let leap = divisible_hits(first_year, year_step, februaries, 4) - divisible_hits(first_year, year_step, februaries, 100)
                + divisible_hits(first_year, year_step, februaries, 400);
            februaries - leap
        }
    };
    (steps - skipped).max(0) as usize
}

/// Where following a repeat rule starts for a window: the first step that could fall in
/// the window (one step early, so nothing on the edge is missed), and how many occurrences
/// the steps before it made, which `COUNT` is counted against. `jump_from` is the window's
/// start less the event's length, so a long whole-day event that covers the window from
/// before it is still found.
fn first_step(r: &Rule, start: &When, jump_from: i64, offset: i32) -> (i64, usize) {
    let start_local = start.local_secs(offset);
    match r.freq {
        'D' | 'W' if r.weekdays.is_empty() => {
            let period = r.interval * if r.freq == 'D' { 86_400 } else { 7 * 86_400 };
            let step = (ceil_div(jump_from - start_local, period) - 1).max(0);
            (step, step as usize)
        }
        'W' => {
            let first = start.local_secs(0).div_euclid(86_400);
            let week = first - (weekday(first) - r.week_start).rem_euclid(7);
            let earliest = start_local + (week + r.weekdays.first().copied().unwrap_or(0) - first) * 86_400;
            let step = (ceil_div(jump_from - earliest, r.interval * 7 * 86_400) - 1).max(0);
            // The first week's days before the start itself make no occurrence; every
            // later week makes one a weekday.
            let before_start = r.weekdays.iter().filter(|wd| week + **wd < first).count() as i64;
            let made = if step == 0 { 0 } else { step * r.weekdays.len() as i64 - before_start };
            (step, made.max(0) as usize)
        }
        _ => {
            let step_months = r.interval * if r.freq == 'M' { 1 } else { 12 };
            let day = match start {
                When::Utc(s) | When::Local { secs: s, .. } => s.div_euclid(86_400),
                When::Day(d) => *d,
            };
            let (y, m, _) = civil(day);
            let (jump_y, jump_m, _) = civil(jump_from.div_euclid(86_400));
            let months = (jump_y * 12 + i64::from(jump_m) - 1) - (y * 12 + i64::from(m) - 1);
            let step = (ceil_div(months, step_months) - 1).max(0);
            (step, made_before_months(start, step_months, step))
        }
    }
}

/// Every time the events happen that starts in `from..to` (seconds on the person's clock,
/// `offset` seconds ahead of UTC), earliest first. Cancelled events are left out.
pub fn between(events: &[Event], from: i64, to: i64, offset: i32) -> Vec<Occurrence> {
    // Exceptions can precede or follow the series in the file. Match the UID and the
    // original occurrence time, not a cancelled component's own DTSTART.
    let cancelled: HashSet<(&str, &When)> = events
        .iter()
        .filter(|event| event.cancelled && !event.uid.is_empty())
        .filter_map(|event| event.recurrence_id.as_ref().map(|at| (event.uid.as_str(), at)))
        .collect();
    let mut out = Vec::new();
    // Repeat steps still to follow in this call, shared by every event, so one file with
    // thousands of old repeating events cannot make a day view walk each rule from its
    // first day. Events that do not repeat are never held back by it.
    let mut budget = MAX_STEPS;
    for (i, event) in events.iter().enumerate() {
        let Some(start) = event.start.clone() else { continue };
        if event.cancelled {
            continue;
        }
        let length = event.end.as_ref().map(|e| e.local_secs(offset) - start.local_secs(offset));
        let mut push = |at: When| {
            let s = at.local_secs(offset);
            // A whole-day event is on every day it covers.
            let reach = length.unwrap_or(0).max(0);
            let in_range = if matches!(at, When::Day(_)) { s < to && s + reach.max(86_400) > from } else { s >= from && s < to };
            let skipped = event.excluded.iter().any(|x| x.local_secs(offset) == s || matches!(x, When::Day(d) if *d == s.div_euclid(86_400)));
            if in_range && !skipped && !cancelled.contains(&(event.uid.as_str(), &at)) {
                out.push(Occurrence { event: i, end: length.map(|l| at.plus(l)), start: at });
            }
        };
        let Some(r) = event.rule.as_deref().and_then(rule) else {
            push(start);
            continue;
        };
        let until = r.until.as_ref().map(|u| u.local_secs(offset));
        // Jump to the window instead of following the rule from its first day, counting
        // the occurrences before the window so `COUNT` still ends the series where it
        // should. A whole-day event can cover the window from before it, so the jump
        // aims a length early.
        let reach = length.unwrap_or(0).max(0).max(if matches!(start, When::Day(_)) { 86_400 } else { 0 });
        let (mut step, mut made) = first_step(&r, &start, from.saturating_sub(reach), offset);
        'repeats: while budget > 0 {
            budget -= 1;
            // The times this step gives: one, or for a weekly rule with weekdays, one a day.
            let times: Vec<When> = match r.freq {
                'D' => vec![start.plus(step * r.interval * 86_400)],
                'W' if r.weekdays.is_empty() => vec![start.plus(step * r.interval * 7 * 86_400)],
                'W' => {
                    // Generate on the event's own clock; the viewer's offset is only
                    // for filtering and display and must not change the weekdays.
                    let first = start.local_secs(0).div_euclid(86_400);
                    let week = first - (weekday(first) - r.week_start).rem_euclid(7) + step * r.interval * 7;
                    r.weekdays
                        .iter()
                        .map(|wd| start.plus((week + wd - first) * 86_400))
                        .filter(|t| t.local_secs(offset) >= start.local_secs(offset))
                        .collect()
                }
                'M' => plus_months(&start, step * r.interval).into_iter().collect(),
                _ => plus_months(&start, step * r.interval * 12).into_iter().collect(),
            };
            step += 1;
            for at in times {
                let s = at.local_secs(offset);
                if until.is_some_and(|u| s > u) || s >= to || r.count.is_some_and(|c| made >= c) {
                    break 'repeats;
                }
                made += 1;
                push(at);
            }
        }
    }
    out.sort_by_key(|o| o.start.local_secs(offset));
    out
}

/// A task, written as a calendar task (`VTODO`) for Home > Follow-up Task (issue #551). Every
/// task list that reads calendar files (Outlook, Thunderbird, Evolution and others) takes one:
/// NoteCraft signs in to none of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Todo {
    pub uid: String,
    pub summary: String,
    pub description: String,
    /// Where the task came from: the note's own `notecraft:` link.
    pub url: String,
    /// The day it is due, as days since 1970, or `None` for no date.
    pub due: Option<i64>,
    /// When the task was made, in seconds since 1970 UTC.
    pub stamp: i64,
}

/// Days since 1970 for a date written `YYYY-MM-DD`, or `None` when it is not a real date.
pub fn parse_date(text: &str) -> Option<i64> {
    let mut parts = text.trim().splitn(3, '-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if !(1..=9999).contains(&y) {
        return None;
    }
    days(y, m, d)
}

/// A day written `YYYY-MM-DD`.
pub fn format_date(day: i64) -> String {
    let (y, m, d) = civil(day);
    format!("{y:04}-{m:02}-{d:02}")
}

/// RFC 5545 text escapes: backslash, `;`, `,` and new lines. A carriage return is dropped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// One content line, folded so no line is longer than 75 octets (RFC 5545, 3.1), never inside
/// a character, and ended with CRLF.
fn fold(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + line.len() / 70 * 3 + 2);
    let mut width = 0;
    for c in line.chars() {
        let n = c.len_utf8();
        if width + n > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += n;
    }
    out.push_str("\r\n");
    out
}

/// A calendar file holding the one task.
pub fn write_todo(todo: &Todo) -> String {
    let (day, secs) = (todo.stamp.div_euclid(86_400), todo.stamp.rem_euclid(86_400));
    let (y, m, d) = civil(day);
    let stamp = format!("{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z", secs / 3_600, secs % 3_600 / 60, secs % 60);
    // A URI is not text: it is written as it is, with only line breaks taken out.
    let url: String = todo.url.chars().filter(|c| !c.is_control()).collect();
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//NoteCraft//Follow-up Task//EN".to_string(),
        "BEGIN:VTODO".to_string(),
        format!("UID:{}", escape(&todo.uid)),
        format!("DTSTAMP:{stamp}"),
        format!("CREATED:{stamp}"),
        format!("SUMMARY:{}", escape(todo.summary.trim())),
    ];
    if let Some(due) = todo.due {
        let (y, m, d) = civil(due);
        lines.push(format!("DUE;VALUE=DATE:{y:04}{m:02}{d:02}"));
    }
    if !todo.description.trim().is_empty() {
        lines.push(format!("DESCRIPTION:{}", escape(todo.description.trim())));
    }
    if !url.is_empty() {
        lines.push(format!("URL:{url}"));
    }
    lines.extend(["STATUS:NEEDS-ACTION".to_string(), "END:VTODO".to_string(), "END:VCALENDAR".to_string()]);
    lines.iter().map(|l| fold(l)).collect()
}

/// The tasks (`VTODO`) in a calendar file: their title, notes, link and the day they are due.
pub fn parse_todos(text: &str) -> Vec<Todo> {
    let mut out = Vec::new();
    let mut current: Option<Todo> = None;
    let mut nested = 0usize;
    for line in unfold(text) {
        let Some((name, params, value)) = split_line(&line) else { continue };
        match (name.as_str(), value.trim().to_ascii_uppercase().as_str()) {
            ("BEGIN", "VTODO") if current.is_none() => current = Some(Todo::default()),
            ("BEGIN", _) if current.is_some() => nested += 1,
            ("END", "VTODO") if nested == 0 => {
                if let Some(todo) = current.take()
                    && out.len() < MAX_EVENTS
                {
                    out.push(todo);
                }
            }
            ("END", _) if current.is_some() => nested = nested.saturating_sub(1),
            _ => {
                let Some(todo) = current.as_mut().filter(|_| nested == 0) else { continue };
                match name.as_str() {
                    "UID" => todo.uid = unescape(&value).trim().to_string(),
                    "SUMMARY" => todo.summary = unescape(&value).trim().to_string(),
                    "DESCRIPTION" => todo.description = unescape(&value).trim().to_string(),
                    "URL" => todo.url = value.trim().to_string(),
                    "DUE" => {
                        todo.due = match when(&value, &params) {
                            Some(When::Day(day)) => Some(day),
                            Some(other) => Some(other.local_secs(0).div_euclid(86_400)),
                            None => None,
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:one@example\r\nSUMMARY:Project review\\, phase 2\r\nDTSTART:20261123T150000Z\r\nDTEND:20261123T160000Z\r\nLOCATION:Room 4\r\nURL:https://meet.example/abc\r\nDESCRIPTION:Agenda:\\n1. Status\\n2. Risks\r\nORGANIZER;CN=\"Lee, Sam\":mailto:sam@example.org\r\nATTENDEE;CN=Ada;ROLE=REQ-PARTICIPANT:mailto:ada@example.org\r\nATTENDEE:mailto:grace@exa\r\n mple.org\r\nBEGIN:VALARM\r\nDESCRIPTION:Not the event's\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Stand-up\r\nDTSTART;TZID=Europe/Berlin:20261123T091500\r\nDTEND;TZID=Europe/Berlin:20261123T093000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=5\r\nEXDATE;TZID=Europe/Berlin:20261125T091500\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261124\r\nDTEND;VALUE=DATE:20261126\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Gone\r\nSTATUS:CANCELLED\r\nDTSTART:20261123T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn day(y: i64, m: u32, d: u32) -> i64 {
        days(y, m, d).expect("a day") * 86_400
    }

    #[test]
    fn an_event_gives_its_title_time_place_link_people_and_agenda() {
        let events = parse(FILE);
        assert_eq!(events.len(), 4);
        let e = &events[0];
        assert_eq!(e.summary, "Project review, phase 2");
        assert_eq!(e.start, Some(When::Utc(day(2026, 11, 23) + 15 * 3600)));
        assert_eq!(e.location, "Room 4");
        assert_eq!(e.url, "https://meet.example/abc");
        assert_eq!(e.description, "Agenda:\n1. Status\n2. Risks", "the alarm's description is not the event's");
        assert_eq!(e.organizer.as_ref().map(Person::shown).as_deref(), Some("Lee, Sam"), "a quoted name may hold a comma");
        assert_eq!(e.attendees.iter().map(Person::shown).collect::<Vec<_>>(), ["Ada", "grace@example.org"], "a folded line is joined");
        assert_eq!(events[1].start, Some(When::Local { secs: day(2026, 11, 23) + 9 * 3600 + 900, zone: Some("Europe/Berlin".into()) }));
        assert_eq!(events[2].start, Some(When::Day(day(2026, 11, 24) / 86_400)));
        assert!(events[3].cancelled);
    }

    #[test]
    fn a_day_shows_the_events_on_it_with_repeats_laid_out_and_cancelled_ones_left_out() {
        let events = parse(FILE);
        let monday = between(&events, day(2026, 11, 23), day(2026, 11, 24), 0);
        assert_eq!(monday.iter().map(|o| events[o.event].summary.as_str()).collect::<Vec<_>>(), ["Stand-up", "Project review, phase 2"]);
        let tuesday = between(&events, day(2026, 11, 24), day(2026, 11, 25), 0);
        assert_eq!(tuesday.iter().map(|o| events[o.event].summary.as_str()).collect::<Vec<_>>(), ["Holiday"]);
        let wednesday = between(&events, day(2026, 11, 25), day(2026, 11, 26), 0);
        assert_eq!(wednesday.iter().map(|o| events[o.event].summary.as_str()).collect::<Vec<_>>(), ["Holiday"], "taken out of the repeats");
        let fortnight = between(&events, day(2026, 11, 23), day(2026, 12, 7), 0);
        let standups: Vec<i64> = fortnight.iter().filter(|o| o.event == 1).map(|o| o.start.local_secs(0) / 86_400).collect();
        // Mon 23, (Wed 25 excluded), Fri 27, Mon 30, Wed 2: five counted, one taken out.
        assert_eq!(standups, [day(2026, 11, 23), day(2026, 11, 27), day(2026, 11, 30), day(2026, 12, 2)].map(|d| d / 86_400));
        // On a clock two hours ahead, the UTC review is at 17:00 the same day.
        let ahead = between(&events, day(2026, 11, 23), day(2026, 11, 24), 7_200);
        assert!(ahead.iter().any(|o| o.event == 0 && o.start.local_secs(7_200) == day(2026, 11, 23) + 17 * 3600));
    }

    #[test]
    fn monthly_repeats_skip_months_without_the_day_and_odd_rules_show_once() {
        let text = "BEGIN:VEVENT\nSUMMARY:Pay\nDTSTART:20260131T090000\nRRULE:FREQ=MONTHLY;UNTIL=20260630T000000\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Odd\nDTSTART:20260105T090000\nRRULE:FREQ=MONTHLY;BYDAY=1MO\nEND:VEVENT\n";
        let events = parse(text);
        let year = between(&events, day(2026, 1, 1), day(2027, 1, 1), 0);
        let pay: Vec<(i64, u32, u32)> = year.iter().filter(|o| o.event == 0).map(|o| civil(o.start.local_secs(0) / 86_400)).collect();
        assert_eq!(pay, [(2026, 1, 31), (2026, 3, 31), (2026, 5, 31)]);
        assert!(!repeats_followed(&events[1]));
        assert_eq!(year.iter().filter(|o| o.event == 1).count(), 1, "shown on its first day only");
    }

    #[test]
    fn a_repeat_that_started_long_ago_still_shows_and_count_still_ends_it() {
        // 2026-06-01 is the 46,173rd day of a daily series from 1900-01-01, counting the
        // first day. The old step cap ran out around 2009 and showed nothing.
        for (rule, shown) in [("RRULE:FREQ=DAILY", 1), ("RRULE:FREQ=DAILY;COUNT=46173", 1), ("RRULE:FREQ=DAILY;COUNT=46172", 0)] {
            let text = format!("BEGIN:VEVENT\nSUMMARY:Old\nDTSTART:19000101T090000\n{rule}\nEND:VEVENT\n");
            let found = between(&parse(&text), day(2026, 6, 1), day(2026, 6, 2), 0);
            assert_eq!(found.len(), shown, "{rule}");
            if shown == 1 {
                assert_eq!(found[0].start.local_secs(0), day(2026, 6, 1) + 9 * 3600, "{rule}");
            }
        }
        // The same for a weekly rule with weekdays: from Wednesday 1900-01-03, Monday
        // 2026-06-01 is the 19,788th Monday, Wednesday or Friday on or after the start.
        for (count, shown) in [(19788, 1), (19787, 0)] {
            let text = format!("BEGIN:VEVENT\nDTSTART:19000103T090000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT={count}\nEND:VEVENT\n");
            assert_eq!(between(&parse(&text), day(2026, 6, 1), day(2026, 6, 2), 0).len(), shown, "COUNT={count}");
        }
        let text = "BEGIN:VEVENT\nDTSTART:19000103T090000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR\nEND:VEVENT\n";
        let week = between(&parse(text), day(2026, 6, 1), day(2026, 6, 8), 0);
        assert_eq!(week.iter().map(|o| civil(o.start.local_secs(0) / 86_400).2).collect::<Vec<_>>(), [1, 3, 5]);
    }

    #[test]
    fn monthly_and_yearly_repeats_from_long_ago_count_the_months_they_skip() {
        // A 31st from 1900-01-31: 2026-05-31 is the 885th month that has a 31st.
        for (count, shown) in [(885, 1), (884, 0)] {
            let text = format!("BEGIN:VEVENT\nDTSTART:19000131T090000\nRRULE:FREQ=MONTHLY;COUNT={count}\nEND:VEVENT\n");
            assert_eq!(between(&parse(&text), day(2026, 5, 1), day(2026, 6, 1), 0).len(), shown, "monthly COUNT={count}");
        }
        // A 29th from 1900-01-29: 2026-03-29 is the 1,419th month that has a 29th, the
        // Februarys of non-leap years making none.
        for (count, shown) in [(1419, 1), (1418, 0)] {
            let text = format!("BEGIN:VEVENT\nDTSTART:19000129T090000\nRRULE:FREQ=MONTHLY;COUNT={count}\nEND:VEVENT\n");
            assert_eq!(between(&parse(&text), day(2026, 3, 1), day(2026, 4, 1), 0).len(), shown, "monthly 29th COUNT={count}");
        }
        // A leap day yearly from 1904: 2028-02-29 is the 32nd.
        for (count, shown) in [(32, 1), (31, 0)] {
            let text = format!("BEGIN:VEVENT\nDTSTART:19040229T090000\nRRULE:FREQ=YEARLY;COUNT={count}\nEND:VEVENT\n");
            assert_eq!(between(&parse(&text), day(2028, 2, 1), day(2028, 3, 1), 0).len(), shown, "yearly COUNT={count}");
        }
    }

    #[test]
    fn a_file_of_old_daily_repeats_is_read_for_one_day_without_walking_each_rule() {
        // Five thousand daily series from 1900. Following each from its first day is
        // about 2 x 10^8 steps for one day view; jumping to the window is a few steps
        // an event, and every event still shows.
        let mut text = String::new();
        for i in 0..5_000 {
            text.push_str(&format!("BEGIN:VEVENT\nUID:old-{i}\nDTSTART:19000101T090000\nRRULE:FREQ=DAILY\nEND:VEVENT\n"));
        }
        let events = parse(&text);
        assert_eq!(events.len(), 5_000);
        assert_eq!(between(&events, day(2026, 6, 1), day(2026, 6, 2), 0).len(), 5_000);
    }

    #[test]
    fn junk_gives_no_events_and_no_panic() {
        assert!(parse("").is_empty());
        assert!(parse("BEGIN:VEVENT\nSUMMARY:No time\nEND:VEVENT\n").is_empty(), "an event with no start is not one");
        assert!(parse("BEGIN:VEVENT\nDTSTART:2026\nDTSTART:20261340T000000\nEND:VEVENT").is_empty());
        assert!(parse(":\n;;;\nBEGIN\nEND:VEVENT\n\u{0}").is_empty());
    }
}

#[cfg(test)]
mod weekly_and_cancelled_tests {
    use super::*;

    fn june(day: u32) -> i64 {
        days(2026, 6, day).expect("June date") * 86_400
    }

    fn june_days(text: &str, from: u32, to: u32, offset: i32) -> Vec<u32> {
        between(&parse(text), june(from), june(to), offset).iter().map(|o| civil(o.start.local_secs(offset).div_euclid(86_400)).2).collect()
    }

    #[test]
    fn weekly_weekdays_are_a_set_and_count_and_window_follow_chronological_order() {
        for days in ["MO,FR", "FR,MO", "FR,MO,FR"] {
            let text = format!("BEGIN:VEVENT\nDTSTART:20260601T090000Z\nRRULE:FREQ=WEEKLY;BYDAY={days};COUNT=4\nEND:VEVENT\n");
            assert_eq!(june_days(&text, 1, 3, 0), [1], "{days}");
            assert_eq!(june_days(&text, 1, 29, 0), [1, 5, 8, 12], "{days}");
        }
    }

    #[test]
    fn a_biweekly_rule_starts_each_week_on_wkst_and_defaults_to_monday() {
        for (week_start, expected) in [("", [2, 7, 16, 21]), (";WKST=SU", [2, 14, 16, 28])] {
            let text = format!("BEGIN:VEVENT\nDTSTART:20260602T090000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;COUNT=4{week_start}\nEND:VEVENT\n");
            assert_eq!(june_days(&text, 1, 30, 0), expected, "{week_start}");
        }
    }

    #[test]
    fn a_utc_weekly_rule_uses_utc_weekdays_even_if_the_viewers_clock_crosses_midnight() {
        let text = "BEGIN:VEVENT\nDTSTART:20260608T013000Z\nRRULE:FREQ=WEEKLY;BYDAY=MO,FR;COUNT=4\nEND:VEVENT\n";
        assert_eq!(june_days(text, 1, 30, 0), [8, 12, 15, 19]);
        assert_eq!(june_days(text, 1, 30, -4 * 3600), [7, 11, 14, 18]);
    }

    #[test]
    fn a_cancelled_exception_without_dtstart_removes_only_its_uid_and_recurrence_id() {
        let text = "BEGIN:VEVENT\nUID:standup\nRECURRENCE-ID;TZID=America/Toronto:20260602T090000\nSTATUS:CANCELLED\nEND:VEVENT\n\
                    BEGIN:VEVENT\nUID:standup\nDTSTART;TZID=America/Toronto:20260601T090000\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\n\
                    BEGIN:VEVENT\nUID:unrelated\nDTSTART;TZID=America/Toronto:20260602T090000\nEND:VEVENT\n";
        let events = parse(text);
        let meetings = between(&events, june(1), june(7), 0);
        assert_eq!(meetings.iter().map(|o| events[o.event].uid.as_str()).collect::<Vec<_>>(), ["standup", "unrelated", "standup"]);
        assert_eq!(meetings.iter().map(|o| civil(o.start.local_secs(0).div_euclid(86_400)).2).collect::<Vec<_>>(), [1, 2, 3]);
    }
}

#[cfg(test)]
mod todo_tests {
    use super::*;

    fn todo() -> Todo {
        Todo {
            uid: "abc@notecraft".into(),
            summary: "Send the budget, v2; check totals".into(),
            description: "Line one\nLine two with a back\\slash".into(),
            url: "notecraft:/Work/Plans/Budget?id=0123".into(),
            due: parse_date("2026-12-04"),
            stamp: 1_796_066_703,
        }
    }

    #[test]
    fn a_task_is_written_as_a_calendar_file_and_reads_back_the_same() {
        let text = write_todo(&todo());
        assert!(text.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"));
        assert!(text.contains("BEGIN:VTODO\r\n") && text.contains("STATUS:NEEDS-ACTION\r\n") && text.ends_with("END:VCALENDAR\r\n"));
        assert!(text.contains("SUMMARY:Send the budget\\, v2\\; check totals\r\n"), "{text}");
        assert!(text.contains("DUE;VALUE=DATE:20261204\r\n"));
        assert!(text.contains("DTSTAMP:20261130T"), "{text}");
        assert!(text.split("\r\n").all(|line| line.len() <= 75), "folded at 75 octets");
        let back = parse_todos(&text);
        assert_eq!(back.len(), 1);
        let want = todo();
        assert_eq!(back[0].summary, want.summary);
        assert_eq!(back[0].description, want.description);
        assert_eq!(back[0].url, want.url);
        assert_eq!(back[0].due, want.due);
        assert_eq!(back[0].uid, want.uid);
        assert!(parse(&text).is_empty(), "a task is not a meeting");
    }

    #[test]
    fn long_text_folds_between_characters_and_a_task_may_have_no_date() {
        let summary = "\u{00e9}t\u{00e9} ".repeat(40);
        let text = write_todo(&Todo { summary: summary.clone(), due: None, description: String::new(), url: String::new(), ..todo() });
        assert!(text.split("\r\n").all(|line| line.len() <= 75));
        assert!(!text.contains("DUE") && !text.contains("DESCRIPTION") && !text.contains("URL:"));
        let back = parse_todos(&text);
        assert_eq!(back[0].summary, summary.trim());
        assert_eq!(back[0].due, None);
    }

    #[test]
    fn dates_are_read_and_written_as_year_month_day() {
        assert_eq!(parse_date("2026-12-04").map(format_date).as_deref(), Some("2026-12-04"));
        assert_eq!(parse_date(" 2024-02-29 ").map(format_date).as_deref(), Some("2024-02-29"));
        for bad in ["2026-02-30", "2026-13-01", "tomorrow", "", "2026-1", "0-01-01"] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
    }
}
