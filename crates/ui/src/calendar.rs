//! Навигация по учебным неделям от локальной даты компьютера.
use chrono::{Datelike, Duration, NaiveDate};
pub fn anchor() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 7).expect("Valid academic week anchor")
}
pub fn current_week_offset(today: NaiveDate) -> i32 {
    let weekday = today.weekday().num_days_from_monday();
    let monday = if weekday == 6 {
        today + Duration::days(1)
    } else {
        today - Duration::days(i64::from(weekday))
    };
    (monday - anchor()).num_weeks() as i32
}
pub fn current_day(today: NaiveDate) -> u8 {
    let day = today.weekday().number_from_monday() as u8;
    if day == 7 {
        1
    } else {
        day
    }
}
pub fn select_week(current: i32, minimum: i32, week: u8) -> i32 {
    let mut offset = current.div_euclid(2) * 2 + i32::from(week - 1);
    if offset < minimum {
        offset += 2;
    }
    if offset > minimum + 520 {
        offset -= 2;
    }
    offset
}
pub fn date_week_offset(date: NaiveDate) -> i32 {
    (date - anchor()).num_days().div_euclid(7) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    fn date(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    #[test]
    fn sunday_opens_next_school_week() {
        assert_eq!(current_week_offset(date("2026-12-12")), 0);
        assert_eq!(current_week_offset(date("2026-12-13")), 1);
        assert_eq!(current_day(date("2026-12-13")), 1);
    }
    #[test]
    fn parity_selection_never_returns_to_past_week() {
        assert_eq!(select_week(1, 1, 1), 2);
        assert_eq!(select_week(1, 1, 2), 1);
        assert_eq!(select_week(-1, -1, 1), 0);
        assert_eq!(select_week(520, 0, 2), 519);
    }
    #[test]
    fn year_boundary_keeps_week_sequence() {
        assert_eq!(current_week_offset(date("2027-01-01")), 3);
        assert_eq!(current_week_offset(date("2027-01-03")), 4);
    }
}
