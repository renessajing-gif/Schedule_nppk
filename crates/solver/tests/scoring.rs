use schedule_domain::{catalogs::*, schedule::*};
use schedule_solver::scoring::*;
#[test]
fn disabled_weights_do_not_penalize_valid_positions() {
    let mut c = Catalogs::default();
    c.groups.insert(
        1,
        Group {
            code: "100".into(),
            track: Track {
                specialty: 1,
                base: Base::Nine,
                form: StudyForm::FullTime,
                course: 1,
            },
            weekly_limit: 18,
            saturday_limit: 3,
        },
    );
    let l = Lesson {
        id: 1,
        discipline: 1,
        attendees: vec![Attendance {
            group: 1,
            subgroup: Subgroup::Whole,
        }],
        teachers: vec![1],
        day: 1,
        slot: 5,
        weeks: Weeks::Both,
        place: Place::Room(1),
        required_room_kind: None,
        locked: false,
        saturday_room_override: false,
    };
    let weights = Weights {
        group_gaps: 0,
        late_start: 0,
        uneven_discipline: 0,
        difficult_last: 0,
        uneven_days: 0,
        saturday_alternation: 0,
        professional_late: 0,
    };
    assert_eq!(
        evaluate(&c, std::slice::from_ref(&l), &Default::default(), &weights).penalty,
        0
    );
    assert!(evaluate(&c, &[l], &Default::default(), &Weights::default()).penalty > 0);
}
