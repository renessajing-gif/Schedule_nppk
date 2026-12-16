//! Проверяемый перенос одного календарного экземпляра без изменения типовых недель.
use chrono::{Datelike, Duration};
use schedule_domain::{
    calendar::{validate_calendar, DatedLesson, DayRule},
    catalogs::{Catalogs, Id},
    schedule::Place,
    semester::{Date, Semester},
    validation::{Mode, Severity},
};
#[derive(Debug, Clone)]
pub struct Transfer {
    pub source: Date,
    pub lesson: Id,
    pub target: Date,
    pub slot: u8,
    pub place: Place,
    pub allow_other_week: bool,
    pub confirm_limit: bool,
}
#[derive(Debug)]
pub enum TransferResult {
    Ready(Vec<DatedLesson>),
    Rejected(Vec<String>),
    ConfirmationRequired(Vec<String>),
}
/// Сначала проверка всего изменённого календаря, затем возврат нового набора.
/// Исходный календарь остаётся нетронутым даже при ошибке или необходимости подтверждения.
pub fn prepare(
    c: &Catalogs,
    semester: &Semester,
    calendar: &[DatedLesson],
    rules: &[DayRule],
    request: &Transfer,
    mode: Mode,
) -> TransferResult {
    let reject = |s: &str| TransferResult::Rejected(vec![s.into()]);
    if semester.week_on(request.target).is_none() {
        return reject("Дата переноса вне семестра");
    }
    let monday = |d: Date| {
        d.checked_sub_signed(Duration::days(i64::from(
            d.weekday().num_days_from_monday(),
        )))
    };
    if monday(request.source) != monday(request.target) && !request.allow_other_week {
        return reject("Перенос за пределы недели требует отдельного разрешения");
    }
    let indices: Vec<_> = calendar
        .iter()
        .enumerate()
        .filter(|(_, l)| l.date == request.source && l.lesson.id == request.lesson)
        .map(|(i, _)| i)
        .collect();
    if indices.len() != 1 {
        return reject("Исходное занятие не найдено или повторяется");
    }
    let index = indices[0];
    if calendar[index].lesson.locked && mode == Mode::Automatic {
        return reject("Закреплённое занятие нельзя переносить автоматически");
    }
    let mut candidate = calendar.to_vec();
    let item = &mut candidate[index];
    item.date = request.target;
    item.lesson.day = request.target.weekday().number_from_monday() as u8;
    item.lesson.slot = request.slot;
    item.lesson.place = request.place;
    let report = validate_calendar(c, &candidate, rules, mode);
    let mut errors = report.blocked;
    let mut confirmations = vec![];
    for (_, issues) in report.schedule {
        for issue in issues {
            match issue.severity {
                Severity::Error => errors.push(issue.message),
                Severity::Confirmation => confirmations.push(issue.message),
                Severity::Warning => {}
            }
        }
    }
    if !errors.is_empty() {
        return TransferResult::Rejected(errors);
    }
    if !confirmations.is_empty() && !request.confirm_limit {
        return TransferResult::ConfirmationRequired(confirmations);
    }
    TransferResult::Ready(candidate)
}
