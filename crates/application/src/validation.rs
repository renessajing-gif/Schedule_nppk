//! Атомарное принятие правки: ошибки блокируют, превышения лимитов требуют подтверждения.
use schedule_domain::{
    catalogs::Catalogs,
    schedule::Lesson,
    validation::{self, Issue, Mode, Severity},
};
#[derive(Debug)]
pub enum EditResult {
    Rejected(Vec<Issue>),
    ConfirmationRequired(Vec<Issue>),
    Accepted {
        lessons: Vec<Lesson>,
        notices: Vec<Issue>,
    },
}
pub fn check_edit(
    c: &Catalogs,
    previous: &[Lesson],
    candidate: Vec<Lesson>,
    mode: Mode,
    confirm_limits: bool,
) -> EditResult {
    let issues = validation::validate(c, &candidate, previous, mode);
    if issues.iter().any(|e| e.severity == Severity::Error) {
        return EditResult::Rejected(issues);
    }
    if !confirm_limits && issues.iter().any(|e| e.severity == Severity::Confirmation) {
        return EditResult::ConfirmationRequired(issues);
    }
    EditResult::Accepted {
        lessons: candidate,
        notices: issues,
    }
}
