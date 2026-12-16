//! Календарная неделя отсчитывается от понедельника недели начала семестра.
pub use chrono::NaiveDate as Date;
use chrono::{Datelike, Duration};
#[derive(Debug, Clone)]
pub struct Semester {
    pub start: Date,
    pub end: Date,
    pub first_week: u8,
}
impl Semester {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.end < self.start || !(1..=2).contains(&self.first_week) {
            Err("Неверные границы семестра или первая неделя")
        } else {
            Ok(())
        }
    }
    pub fn week_on(&self, date: Date) -> Option<u8> {
        if self.validate().is_err() || date < self.start || date > self.end {
            return None;
        }
        let monday = self.start.checked_sub_signed(Duration::days(i64::from(
            self.start.weekday().num_days_from_monday(),
        )))?;
        Some(
            ((date - monday).num_days() / 7 + i64::from(self.first_week) - 1).rem_euclid(2) as u8
                + 1,
        )
    }
}
