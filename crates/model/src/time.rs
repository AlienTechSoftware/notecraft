//! UTC timestamps without a date library.

// std's own SystemTime panics on wasm32-unknown-unknown, which has no clock; web_time is
// the same type everywhere else and Date.now() there. See the workspace Cargo.toml.
use web_time::{SystemTime, UNIX_EPOCH};

pub fn iso_now() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| i64::try_from(d.as_secs()).unwrap_or(0)).unwrap_or(0);
    iso_from_secs(secs)
}

pub fn iso_from_secs(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Days since 1970-01-01 to (year, month, day). Howard Hinnant's algorithm.
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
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

const WEEKDAYS: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const PT_BR_WEEKDAYS: [&str; 7] = ["quinta-feira", "sexta-feira", "sábado", "domingo", "segunda-feira", "terça-feira", "quarta-feira"];
const PT_BR_MONTHS: [&str; 12] =
    ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];

fn portuguese_brazilian(locale: &str) -> bool {
    locale.eq_ignore_ascii_case("pt-br") || locale.eq_ignore_ascii_case("pt_br") || locale.eq_ignore_ascii_case("pt")
}

/// How far the user's clock is ahead of UTC, in seconds. Timestamps are kept in UTC; this is
/// only for showing them (issue #133). Zero until the app sets it, so tests and the command
/// line read the same everywhere.
static LOCAL_OFFSET: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Sets how far the user's clock is ahead of UTC, in seconds, for showing timestamps.
pub fn set_local_offset(seconds: i32) {
    LOCAL_OFFSET.store(seconds, std::sync::atomic::Ordering::Relaxed);
}

/// How far the user's clock is ahead of UTC, in seconds, as set with [`set_local_offset`].
pub fn local_offset() -> i32 {
    LOCAL_OFFSET.load(std::sync::atomic::Ordering::Relaxed)
}

/// The day alone, as a note writes it: "Saturday, 17 October 2026".
pub fn date_from_iso(iso: &str) -> Option<String> {
    let whole = long_from_iso(iso)?;
    Some(whole.rsplit_once(", ")?.0.to_string())
}

/// The clock alone: "18:29".
pub fn clock_from_iso(iso: &str) -> Option<String> {
    Some(long_from_iso(iso)?.rsplit_once(", ")?.1.to_string())
}

/// A timestamp the way a note shows it, under the page title: "Saturday, 17 October 2026,
/// 18:29". English only for now. A UTC timestamp (one ending in `Z`, as every one NoteCraft
/// writes does) is shown on the user's clock; one written with no zone is shown as written.
pub fn long_from_iso(iso: &str) -> Option<String> {
    long_from_iso_at(iso, local_offset())
}

/// [`long_from_iso`] using the requested display language.
pub fn long_from_iso_for(iso: &str, locale: &str) -> Option<String> {
    long_from_iso_at_for(iso, local_offset(), locale)
}

/// [`long_from_iso`] for a clock `offset` seconds ahead of UTC.
pub fn long_from_iso_at(iso: &str, offset: i32) -> Option<String> {
    long_from_iso_at_for(iso, offset, "en")
}

/// [`long_from_iso_at`] using the requested display language.
pub fn long_from_iso_at_for(iso: &str, offset: i32, locale: &str) -> Option<String> {
    let utc = iso.trim_end().ends_with('Z');
    let (date, time) = iso.split_once('T')?;
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let hm = time.get(..5).filter(|s| {
        let b = s.as_bytes();
        b.get(2) == Some(&b':') && b.iter().enumerate().all(|(i, c)| i == 2 || c.is_ascii_digit())
    })?;
    let (hours, minutes): (i64, i64) = (hm[..2].parse().ok()?, hm[3..].parse().ok()?);
    if hours > 23 || minutes > 59 {
        return None;
    }
    // Moved onto the user's clock, which can also move the day, the month or the year.
    let shift = if utc { i64::from(offset) } else { 0 };
    let at = days_from_civil(y, m, d) * 86_400 + hours * 3_600 + minutes * 60 + shift;
    let days = at.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let rem = at.rem_euclid(86_400);
    // 1970-01-01 was a Thursday, so the weekday follows from the day count.
    let (weekdays, months) = if portuguese_brazilian(locale) { (&PT_BR_WEEKDAYS, &PT_BR_MONTHS) } else { (&WEEKDAYS, &MONTHS) };
    let weekday = weekdays.get(days.rem_euclid(7) as usize)?;
    let month = months.get((m - 1) as usize)?;
    let date = if portuguese_brazilian(locale) { format!("{weekday}, {d} de {month} de {y}") } else { format!("{weekday}, {d} {month} {y}") };
    Some(format!("{date}, {:02}:{:02}", rem / 3_600, rem % 3_600 / 60))
}

/// Seconds since 1970 for a timestamp NoteCraft writes ("2026-11-14T10:00:00Z", seconds
/// optional). One written with no zone is taken as UTC. `None` when it cannot be read.
pub fn secs_from_iso(iso: &str) -> Option<i64> {
    let (date, time) = iso.trim().split_once('T')?;
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let clock = time.trim_end_matches('Z');
    let mut hms = clock.split(':');
    let h: i64 = hms.next()?.parse().ok()?;
    let min: i64 = hms.next()?.parse().ok()?;
    let sec: i64 = hms.next().map_or(Some(0.0), |s| s.parse::<f64>().ok())?.floor() as i64;
    if h > 23 || min > 59 || sec > 60 {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400 + h * 3_600 + min * 60 + sec)
}

/// Seconds since 1970 now.
pub fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| i64::try_from(d.as_secs()).unwrap_or(0)).unwrap_or(0)
}

/// The inverse of [`civil_from_days`].
pub(crate) fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from(if m > 2 { m - 3 } else { m + 9 });
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// True for a line that reads like one of our long date stamps: the weekday, then the
/// rest. Used to tell a page's date line from an ordinary paragraph, so it can be drawn
/// as the stamp it is.
pub fn is_long_date(text: &str) -> bool {
    let text = text.trim();
    WEEKDAYS.iter().chain(PT_BR_WEEKDAYS.iter()).any(|w| text.starts_with(w) && text[w.len()..].starts_with(", "))
}

/// The date and time a page's stamp shows below its title (issue #541): either may be left off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// Year, month and day.
    pub date: Option<(i64, u32, u32)>,
    /// Hours and minutes, on a 24-hour clock.
    pub time: Option<(u32, u32)>,
}

/// Reads a page's stamp as [`long_from_iso`] writes it, `Thursday, 26 November 2026, 11:40`, or
/// with the date or the time left off (`Thursday, 26 November 2026`, `11:40`). `None` for
/// anything else, a date that does not exist included.
pub fn parse_stamp(text: &str) -> Option<Stamp> {
    let text = text.trim();
    let clock = |t: &str| -> Option<(u32, u32)> {
        let (h, m) = t.split_once(':')?;
        if h.is_empty() || h.len() > 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        (h <= 23 && m <= 59).then_some((h, m))
    };
    if let Some(time) = clock(text) {
        return Some(Stamp { date: None, time: Some(time) });
    }
    let weekday = WEEKDAYS.iter().chain(PT_BR_WEEKDAYS.iter()).find(|w| text.starts_with(**w) && text[w.len()..].starts_with(", "))?;
    let rest = &text[weekday.len() + 2..];
    let (date, time) = match rest.rsplit_once(", ") {
        Some((date, time)) if clock(time).is_some() => (date, clock(time)),
        _ => (rest, None),
    };
    let mut words = date.split_whitespace();
    let d: u32 = words.next()?.parse().ok()?;
    let month = words.next()?;
    let month = if month == "de" { words.next()? } else { month };
    let year = words.next()?;
    let y: i64 = if year == "de" { words.next()?.parse().ok()? } else { year.parse().ok()? };
    // Years a calendar can be written for, and the date dialog offers.
    if words.next().is_some() || !(1..=9999).contains(&y) {
        return None;
    }
    let m = u32::try_from(MONTHS.iter().chain(PT_BR_MONTHS.iter()).position(|n| *n == month)? % 12 + 1).ok()?;
    if !(1..=31).contains(&d) || civil_from_days(days_from_civil(y, m, d)) != (y, m, d) {
        return None;
    }
    Some(Stamp { date: Some((y, m, d)), time })
}

/// Writes a page's stamp in the form [`parse_stamp`] reads: the weekday worked out from the date.
/// Empty when both are left off.
pub fn format_stamp(stamp: Stamp) -> String {
    format_stamp_for(stamp, "en")
}

/// Writes a page stamp using the requested display language.
pub fn format_stamp_for(stamp: Stamp, locale: &str) -> String {
    let date = stamp.date.filter(|(y, m, d)| (1..=9999).contains(y) && (1..=12).contains(m) && (1..=31).contains(d)).and_then(|(y, m, d)| {
        let days = days_from_civil(y, m, d);
        let (weekdays, months) = if portuguese_brazilian(locale) { (&PT_BR_WEEKDAYS, &PT_BR_MONTHS) } else { (&WEEKDAYS, &MONTHS) };
        let weekday = weekdays.get(days.rem_euclid(7) as usize)?;
        let month = months.get(m.checked_sub(1)? as usize)?;
        if portuguese_brazilian(locale) { Some(format!("{weekday}, {d} de {month} de {y}")) } else { Some(format!("{weekday}, {d} {month} {y}")) }
    });
    let time = stamp.time.map(|(h, m)| format!("{h:02}:{m:02}"));
    match (date, time) {
        (Some(date), Some(time)) => format!("{date}, {time}"),
        (Some(date), None) => date,
        (None, Some(time)) => time,
        (None, None) => String::new(),
    }
}

/// How many days a month has, for a date picker.
pub fn days_in_month(y: i64, m: u32) -> u32 {
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    u32::try_from(next - days_from_civil(y, m, 1)).unwrap_or(31)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #541: a page's stamp is read and written with its date, its time, or both, the
    /// weekday following the date; a date that does not exist is not a stamp.
    #[test]
    fn a_stamp_reads_and_writes_with_either_part_left_off() {
        let both = parse_stamp("Thursday, 26 November 2026, 11:40").expect("both");
        assert_eq!(both, Stamp { date: Some((2026, 11, 26)), time: Some((11, 40)) });
        assert_eq!(format_stamp(both), "Thursday, 26 November 2026, 11:40");
        let date = parse_stamp("Thursday, 26 November 2026").expect("date");
        assert_eq!(date.time, None);
        assert_eq!(parse_stamp("09:05"), Some(Stamp { date: None, time: Some((9, 5)) }));
        assert_eq!(format_stamp(Stamp { date: Some((2026, 12, 25)), time: None }), "Friday, 25 December 2026", "the weekday follows the date");
        assert_eq!(format_stamp(Stamp { date: None, time: None }), "");
        for bad in [
            "",
            "Thursday, 1 January -9223372036854775808",
            "Thursday, 1 January 0",
            "Thursday, 31 November 2026",
            "Someday, 1 May 2026",
            "25:00",
            "11:4",
            "Thursday, 26 Nov 2026",
            "hello",
        ] {
            assert_eq!(parse_stamp(bad), None, "{bad}");
        }
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
    }

    #[test]
    fn brazilian_portuguese_dates_use_the_local_long_format() {
        let iso = "2026-12-11T10:00:00Z";
        assert_eq!(long_from_iso_for(iso, "pt-BR").as_deref(), Some("sexta-feira, 11 de dezembro de 2026, 10:00"));
        let stamp = parse_stamp("sexta-feira, 11 de dezembro de 2026, 10:00").expect("PT-BR stamp");
        assert_eq!(format_stamp_for(stamp, "pt-BR"), "sexta-feira, 11 de dezembro de 2026, 10:00");
    }

    #[test]
    fn secs_from_iso_reads_back_what_iso_from_secs_wrote() {
        for secs in [0, 1, 86_399, 1_794_790_520, 951_782_400] {
            assert_eq!(secs_from_iso(&iso_from_secs(secs)), Some(secs));
        }
        assert_eq!(secs_from_iso("2026-11-14T10:00Z"), secs_from_iso("2026-11-14T10:00:00Z"));
        assert_eq!(secs_from_iso("2026-11-14T10:00:00.75Z"), secs_from_iso("2026-11-14T10:00:00Z"));
        assert_eq!(secs_from_iso("yesterday"), None);
        assert_eq!(secs_from_iso("2026-13-01T00:00:00Z"), None);
    }

    #[test]
    fn long_dates_read_like_a_note() {
        assert_eq!(long_from_iso("2026-10-17T18:29:00Z").as_deref(), Some("Saturday, 17 October 2026, 18:29"));
        assert_eq!(long_from_iso("1970-01-01T00:00:00Z").as_deref(), Some("Thursday, 1 January 1970, 00:00"));
        assert_eq!(long_from_iso("2024-02-29T23:59:59Z").as_deref(), Some("Thursday, 29 February 2024, 23:59"));
        assert_eq!(long_from_iso("2000-12-25T09:05:00Z").as_deref(), Some("Monday, 25 December 2000, 09:05"));
        // Junk is None, never a panic.
        for bad in ["", "2026-10-17", "x", "2026-13-01T00:00:00Z", "2026-10-99T00:00:00Z", "2026-10-17Txx:yy", "----T::"] {
            assert_eq!(long_from_iso(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_day_alone_and_the_clock_alone_are_the_two_halves_of_it() {
        let iso = "2026-10-17T18:29:00Z";
        assert_eq!(date_from_iso(iso).as_deref(), Some("Saturday, 17 October 2026"));
        assert_eq!(clock_from_iso(iso).as_deref(), Some("18:29"));
        // The two halves put back together are the whole, which is what makes them halves.
        let (day, clock) = (date_from_iso(iso).expect("day"), clock_from_iso(iso).expect("clock"));
        assert_eq!(format!("{day}, {clock}"), long_from_iso(iso).expect("whole"));
        for bad in ["", "2026-10-17", "x", "2026-13-01T00:00:00Z"] {
            assert_eq!(date_from_iso(bad), None, "{bad}");
            assert_eq!(clock_from_iso(bad), None, "{bad}");
        }
    }

    /// Issue #133: a UTC timestamp is shown on the user's clock, which can move the day, the
    /// month and the year, and one written with no zone is shown as written.
    #[test]
    fn a_timestamp_is_shown_on_the_users_clock() {
        let iso = "2026-11-12T17:18:00Z";
        assert_eq!(long_from_iso_at(iso, 0).as_deref(), Some("Thursday, 12 November 2026, 17:18"));
        assert_eq!(long_from_iso_at(iso, -7 * 3_600).as_deref(), Some("Thursday, 12 November 2026, 10:18"), "Denver in November");
        assert_eq!(long_from_iso_at(iso, 5 * 3_600 + 30 * 60).as_deref(), Some("Thursday, 12 November 2026, 22:48"), "a half hour zone");
        assert_eq!(long_from_iso_at("2026-11-12T02:00:00Z", -7 * 3_600).as_deref(), Some("Wednesday, 11 November 2026, 19:00"), "the day before");
        assert_eq!(long_from_iso_at("2026-12-31T23:30:00Z", 3_600).as_deref(), Some("Friday, 1 January 2027, 00:30"), "the next year");
        assert_eq!(long_from_iso_at("2024-03-01T00:30:00Z", -3_600).as_deref(), Some("Thursday, 29 February 2024, 23:30"), "a leap day");
        assert_eq!(long_from_iso_at("2026-11-12T17:18:00", -7 * 3_600).as_deref(), Some("Thursday, 12 November 2026, 17:18"), "no zone: as written");
        assert_eq!(long_from_iso_at("2026-11-12T25:00:00Z", 0), None, "an hour that is not one");
        assert_eq!(long_from_iso("2026-11-12T17:18:00Z"), long_from_iso_at("2026-11-12T17:18:00Z", local_offset()));
    }

    #[test]
    fn the_day_count_round_trips() {
        for secs in [0_i64, 1_000_000, 1_700_000_000, -86_400 * 365] {
            let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
            assert_eq!(days_from_civil(y, m, d), secs.div_euclid(86_400));
        }
    }

    #[test]
    fn dates() {
        assert_eq!(iso_from_secs(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_secs(19_723 * 86_400), "2024-01-01T00:00:00Z");
        assert_eq!(iso_from_secs(-1), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn now_looks_like_iso() {
        let n = iso_now();
        assert_eq!(n.len(), 20);
        assert!(n.ends_with('Z'));
    }
}

/// User-selected presentation for a page stamp or a new date/time insertion.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StampFormats {
    pub date: String,
    pub time: String,
    /// What goes between the date and the time when a stamp has both (issue #1047): a single
    /// space, a dash, nothing but what the person typed. Empty is the built-in `, `.
    pub between: String,
}

/// A stable date and time for live format previews.
pub const FORMAT_EXAMPLE: Stamp = Stamp { date: Some((2001, 2, 3)), time: Some((17, 8)) };

impl StampFormats {
    /// Whether both patterns can be used. An empty field selects the built-in format.
    pub fn is_valid(&self) -> bool {
        FORMAT_EXAMPLE.date.is_some_and(|date| format_date_pattern(&self.date, date).is_some())
            && FORMAT_EXAMPLE.time.is_some_and(|time| format_time_pattern(&self.time, time).is_some())
            && self.between.len() <= 96
            && !self.between.chars().any(char::is_control)
    }

    /// Formats a stamp in the current preferences. Empty or invalid patterns use the default.
    pub fn display(&self, stamp: Stamp) -> String {
        self.display_for(stamp, "en")
    }

    /// Formats a stamp using the requested display language.
    pub fn display_for(&self, stamp: Stamp, locale: &str) -> String {
        let date = stamp.date.map(|date| {
            format_date_pattern_for(&self.date, date, locale)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format_stamp_for(Stamp { date: Some(date), time: None }, locale))
        });
        let time =
            stamp.time.map(|(h, m)| format_time_pattern(&self.time, (h, m)).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{h:02}:{m:02}")));
        match (date, time) {
            (Some(date), Some(time)) => {
                let between = if self.between.is_empty() { ", " } else { self.between.as_str() };
                format!("{date}{between}{time}")
            }
            (Some(date), None) => date,
            (None, Some(time)) => time,
            (None, None) => String::new(),
        }
    }
}

/// Fills in a pattern's directives. `%-` before a number's letter (`%-d`, `%-H`) drops its
/// leading zero (issue #1047): `specifier` is told so with its second argument.
fn format_pattern(pattern: &str, specifier: impl Fn(char, bool) -> Option<String>) -> Option<String> {
    if pattern.is_empty() {
        return Some(String::new());
    }
    if pattern.len() > 96 || pattern.chars().any(char::is_control) {
        return None;
    }
    let mut result = String::new();
    let mut pattern = pattern.chars();
    let mut has_value = false;
    while let Some(ch) = pattern.next() {
        if ch != '%' {
            result.push(ch);
        } else {
            let code = pattern.next()?;
            if code == '%' {
                result.push('%');
            } else if code == '-' {
                result.push_str(&specifier(pattern.next()?, true)?);
                has_value = true;
            } else {
                result.push_str(&specifier(code, false)?);
                has_value = true;
            }
        }
    }
    has_value.then_some(result)
}

/// A date pattern uses these strftime directives: %Y %y %m %d %e %A %a %B %b and %%, and
/// %-y %-m %-d for the numbers without a leading zero.
pub fn format_date_pattern(pattern: &str, (y, m, d): (i64, u32, u32)) -> Option<String> {
    format_date_pattern_for(pattern, (y, m, d), "en")
}

/// Formats a date pattern using the requested display language.
pub fn format_date_pattern_for(pattern: &str, (y, m, d): (i64, u32, u32), locale: &str) -> Option<String> {
    if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let day = days_from_civil(y, m, d);
    if civil_from_days(day) != (y, m, d) {
        return None;
    }
    let (weekdays, months) = if portuguese_brazilian(locale) { (&PT_BR_WEEKDAYS, &PT_BR_MONTHS) } else { (&WEEKDAYS, &MONTHS) };
    let weekday = weekdays.get(day.rem_euclid(7) as usize)?;
    let month = months.get(usize::try_from(m.checked_sub(1)?).ok()?)?;
    format_pattern(pattern, |code, bare| {
        Some(match code {
            'y' | 'm' | 'd' | 'e' if bare => match code {
                'y' => y.rem_euclid(100).to_string(),
                'm' => m.to_string(),
                _ => d.to_string(),
            },
            _ if bare => return None,
            'Y' => format!("{y:04}"),
            'y' => format!("{:02}", y.rem_euclid(100)),
            'm' => format!("{m:02}"),
            'd' => format!("{d:02}"),
            'e' => format!("{d:2}"),
            'A' => (*weekday).to_owned(),
            'a' => weekday.get(..3)?.to_owned(),
            'B' => (*month).to_owned(),
            'b' => month.get(..3)?.to_owned(),
            _ => return None,
        })
    })
}

/// A clock pattern uses these strftime directives: %H %I %M %p and %%, and %-H %-I %-M for
/// the numbers without a leading zero.
pub fn format_time_pattern(pattern: &str, (h, m): (u32, u32)) -> Option<String> {
    if h > 23 || m > 59 {
        return None;
    }
    let twelve = if h % 12 == 0 { 12 } else { h % 12 };
    format_pattern(pattern, |code, bare| {
        Some(match code {
            'H' if bare => h.to_string(),
            'I' if bare => twelve.to_string(),
            'M' if bare => m.to_string(),
            _ if bare => return None,
            'H' => format!("{h:02}"),
            'I' => format!("{:02}", if h % 12 == 0 { 12 } else { h % 12 }),
            'M' => format!("{m:02}"),
            'p' => if h < 12 { "AM" } else { "PM" }.to_owned(),
            _ => return None,
        })
    })
}

#[cfg(test)]
#[test]
fn custom_stamp_patterns_support_literals_and_reject_invalid_directives() {
    let stamp = FORMAT_EXAMPLE;
    let custom = StampFormats { date: "%d/%m/%y".into(), time: "%I.%M %p %%".into(), ..Default::default() };
    assert_eq!(custom.display(stamp), "03/02/01, 05.08 PM %");
    let date = (2001, 2, 3);
    assert_eq!(format_date_pattern("%a %e %b %Y", date).as_deref(), Some("Sat  3 Feb 2001"));
    for invalid in ["Only a literal", "%", "%H", "%Q", "%m\n%d"] {
        assert_eq!(format_date_pattern(invalid, date), None);
    }
    assert_eq!(format_time_pattern("%d", (17, 8)), None);
    assert_eq!(StampFormats::default().display(stamp), format_stamp(stamp));
}

#[cfg(test)]
#[test]
fn numbers_can_drop_their_leading_zero_and_the_separator_is_the_persons() {
    // Issue #1047: a Finnish stamp, 3.2.2001 9.08, with nothing but a space between.
    let finnish = StampFormats { date: "%-d.%-m.%Y".into(), time: "%-H.%M".into(), between: " ".into() };
    assert_eq!(finnish.display(Stamp { date: Some((2001, 2, 3)), time: Some((9, 8)) }), "3.2.2001 9.08");
    assert_eq!(format_time_pattern("%-I:%-M %p", (0, 5)).as_deref(), Some("12:5 AM"));
    assert_eq!(format_date_pattern("%-y/%-e", (2009, 1, 7)).as_deref(), Some("9/7"));
    assert_eq!(format_date_pattern("%-A", (2001, 2, 3)), None, "only a number has a zero to drop");
    assert_eq!(format_date_pattern("%-", (2001, 2, 3)), None);
    let dash = StampFormats { between: " - ".into(), ..Default::default() };
    assert!(dash.display(FORMAT_EXAMPLE).ends_with(" - 17:08"), "{}", dash.display(FORMAT_EXAMPLE));
    assert_eq!(StampFormats::default().display(FORMAT_EXAMPLE), format_stamp(FORMAT_EXAMPLE), "empty is the comma it always was");
}
