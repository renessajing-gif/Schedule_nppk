//! Проведение занятия подтверждается явно, а не определяется по прошедшей дате.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Scheduled,
    Conducted,
    Transferred,
    NotConducted,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct HourBalance {
    pub planned: u32,
    pub conducted: u32,
    pub transferred: u32,
    pub not_conducted: u32,
    pub scheduled: u32,
}
impl HourBalance {
    pub fn from_statuses(planned: u32, statuses: impl IntoIterator<Item = Status>) -> Self {
        let mut b = Self {
            planned,
            ..Self::default()
        };
        for status in statuses {
            match status {
                Status::Scheduled => b.scheduled += 2,
                Status::Conducted => b.conducted += 2,
                Status::Transferred => b.transferred += 2,
                Status::NotConducted => b.not_conducted += 2,
            }
        }
        b
    }
}
