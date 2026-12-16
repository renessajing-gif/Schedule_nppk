//! Решатель использует тот же набор жёстких правил, что ручной редактор.
use schedule_domain::{
    catalogs::Catalogs,
    schedule::Lesson,
    validation::{self, Issue, Mode},
};
pub fn check(catalogs: &Catalogs, candidate: &[Lesson], previous: &[Lesson]) -> Vec<Issue> {
    validation::validate(catalogs, candidate, previous, Mode::Automatic)
}
