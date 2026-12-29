//! Month grids for calendar pages. Weekdays are numbered 0 for Sunday to 6 for Saturday, and a
//! week may start on any of them. A month has only the weeks it needs (four to six), and a day
//! outside the month is left empty rather than borrowed from the month next to it.

/// The weekday of `day` in `month` of `year`: 0 for Sunday to 6 for Saturday.
pub fn weekday(year: i64, month: u32, day: u32) -> u32 {
    // 1 January 1970, day zero, was a Thursday.
    u32::try_from((crate::time::days_from_civil(year, month, day) + 4).rem_euclid(7)).unwrap_or(0)
}

/// The local year and month now.
pub fn this_month() -> (i64, u32) {
    let (year, month, _) = today();
    (year, month)
}

/// The local date now, as year, month and day.
pub fn today() -> (i64, u32, u32) {
    let secs = crate::time::now_secs() + i64::from(crate::time::local_offset());
    crate::time::civil_from_days(secs.div_euclid(86_400))
}

/// The seven weekdays in the order a week that starts on `week_start` shows them.
pub fn weekday_order(week_start: u32) -> [u32; 7] {
    let start = week_start % 7;
    std::array::from_fn(|i| (start + i as u32) % 7)
}

/// The month after `month` of `year`, December rolling over to January of the next year.
pub fn next_month(year: i64, month: u32) -> (i64, u32) {
    if month >= 12 { (year + 1, 1) } else { (year, month + 1) }
}

/// `month` of `year` as weeks of seven days starting on `week_start`, `None` outside the month.
pub fn month_weeks(year: i64, month: u32, week_start: u32) -> Vec<[Option<u32>; 7]> {
    let offset = (weekday(year, month, 1) + 7 - week_start % 7) % 7;
    let days = crate::time::days_in_month(year, month);
    let mut weeks = vec![[None; 7]; (offset + days).div_ceil(7) as usize];
    for day in 1..=days {
        let slot = (offset + day - 1) as usize;
        weeks[slot / 7][slot % 7] = Some(day);
    }
    weeks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::days_in_month;

    #[test]
    fn the_weekday_of_a_known_date_is_right() {
        assert_eq!(weekday(2026, 11, 1), 0, "1 November 2026 is a Sunday");
        assert_eq!(weekday(2026, 12, 1), 2, "1 December 2026 is a Tuesday");
        assert_eq!(weekday(2000, 1, 1), 6, "1 January 2000 is a Saturday");
        assert_eq!(weekday(2024, 2, 29), 4, "29 February 2024 is a Thursday");
        assert_eq!(weekday(1970, 1, 1), 4, "1 January 1970 is a Thursday");
    }

    #[test]
    fn a_week_lists_its_days_from_the_chosen_start() {
        assert_eq!(weekday_order(0), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(weekday_order(1), [1, 2, 3, 4, 5, 6, 0]);
        assert_eq!(weekday_order(6), [6, 0, 1, 2, 3, 4, 5]);
        for start in 0..7 {
            let order = weekday_order(start);
            assert_eq!(order[0], start);
            let mut sorted = order;
            sorted.sort_unstable();
            assert_eq!(sorted, [0, 1, 2, 3, 4, 5, 6], "each weekday once for start {start}");
        }
    }

    #[test]
    fn the_next_month_rolls_over_the_year() {
        assert_eq!(next_month(2026, 11), (2026, 12));
        assert_eq!(next_month(2026, 12), (2027, 1));
        assert_eq!(next_month(2027, 1), (2027, 2));
    }

    #[test]
    fn february_has_its_leap_day_only_in_a_leap_year() {
        let days = |y| month_weeks(y, 2, 0).iter().flatten().flatten().count();
        assert_eq!(days(2024), 29);
        assert_eq!(days(2000), 29);
        assert_eq!(days(2023), 28);
        assert_eq!(days(2100), 28);
    }

    #[test]
    fn every_day_sits_under_its_weekday_for_every_week_start() {
        for year in [1999, 2000, 2023, 2024, 2026, 2100] {
            for month in 1..=12 {
                for start in 0..7 {
                    let weeks = month_weeks(year, month, start);
                    let order = weekday_order(start);
                    let days: Vec<u32> = weeks.iter().flatten().flatten().copied().collect();
                    let want: Vec<u32> = (1..=days_in_month(year, month)).collect();
                    assert_eq!(days, want, "{year}-{month} start {start}: each day once, in order");
                    for week in &weeks {
                        for (column, cell) in week.iter().enumerate() {
                            if let Some(day) = cell {
                                assert_eq!(order[column], weekday(year, month, *day), "{year}-{month}-{day} start {start}");
                            }
                        }
                    }
                    assert!(weeks.first().is_some_and(|w| w.iter().any(Option::is_some)), "no empty first week");
                    assert!(weeks.last().is_some_and(|w| w.iter().any(Option::is_some)), "no empty last week");
                }
            }
        }
    }

    /// Zeller's congruence, written apart from the code under test: 0 is Sunday.
    fn zeller(year: i64, month: u32, day: u32) -> u32 {
        let (y, m) = if month < 3 { (year - 1, i64::from(month) + 12) } else { (year, i64::from(month)) };
        let h = (i64::from(day) + (13 * (m + 1)) / 5 + y.rem_euclid(100) + y.rem_euclid(100) / 4 + y.div_euclid(100) / 4 + 5 * y.div_euclid(100))
            .rem_euclid(7);
        u32::try_from((h + 6) % 7).unwrap_or(0)
    }

    #[test]
    fn two_centuries_of_months_agree_with_an_independent_formula() {
        for year in 1900..=2100 {
            for month in 1..=12 {
                let days = days_in_month(year, month);
                let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
                let want = match month {
                    2 if leap => 29,
                    2 => 28,
                    4 | 6 | 9 | 11 => 30,
                    _ => 31,
                };
                assert_eq!(days, want, "{year}-{month}");
                for day in [1, days] {
                    assert_eq!(weekday(year, month, day), zeller(year, month, day), "{year}-{month}-{day}");
                }
                for start in 0..7 {
                    let weeks = month_weeks(year, month, start);
                    assert!((4..=6).contains(&weeks.len()), "{year}-{month} start {start}");
                    assert_eq!(weeks[0].iter().position(Option::is_some), Some(((zeller(year, month, 1) + 7 - start) % 7) as usize));
                }
            }
        }
        assert_eq!(days_in_month(1900, 2), 28, "1900 is not a leap year");
        assert_eq!(days_in_month(2000, 2), 29, "2000 is");
    }

    #[test]
    fn a_month_has_only_the_weeks_it_needs() {
        assert_eq!(month_weeks(2015, 2, 0).len(), 4, "February 2015 starts on a Sunday and fills four weeks");
        assert_eq!(month_weeks(2015, 2, 1).len(), 5, "the same month from Monday needs five");
        assert_eq!(month_weeks(2026, 8, 0).len(), 6, "August 2026 starts on a Saturday and needs six");
        assert_eq!(month_weeks(2026, 8, 6).len(), 5, "from Saturday it needs five");
    }
}
