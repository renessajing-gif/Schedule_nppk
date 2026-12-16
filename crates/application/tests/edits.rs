use schedule_application::{transfers::*, validation::*};
use schedule_domain::{
    calendar::DatedLesson, catalogs::*, schedule::*, semester::*, validation::Mode,
};
fn data() -> (Catalogs, Lesson) {
    let mut c = Catalogs::default();
    c.teachers.insert(1, "Иванов".into());
    c.disciplines.insert(
        1,
        Discipline {
            name: "История".into(),
            category: Category::General,
            remote_allowed: true,
        },
    );
    c.specialties.insert(
        1,
        Specialty {
            name: "ИС".into(),
            admissions: std::collections::BTreeSet::from([(Base::Nine, StudyForm::FullTime)]),
        },
    );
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
            weekly_limit: 1,
            saturday_limit: 3,
        },
    );
    c.rooms.insert(
        1,
        Room {
            number: "101".into(),
            building: "А".into(),
            kind: "обычная".into(),
            manager: None,
            mode: RoomMode::Common,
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
        slot: 1,
        weeks: Weeks::Both,
        place: Place::Room(1),
        required_room_kind: None,
        locked: false,
        saturday_room_override: false,
    };
    (c, l)
}
#[test]
fn manual_confirmation_does_not_bypass_conflicts() {
    let (c, a) = data();
    let mut b = a.clone();
    b.id = 2;
    b.slot = 2;
    assert!(matches!(
        check_edit(&c, &[], vec![a.clone(), b.clone()], Mode::Manual, false),
        EditResult::ConfirmationRequired(_)
    ));
    assert!(matches!(
        check_edit(&c, &[], vec![a.clone(), b.clone()], Mode::Manual, true),
        EditResult::Accepted { .. }
    ));
    b.slot = 1;
    assert!(matches!(
        check_edit(&c, &[], vec![a, b], Mode::Manual, true),
        EditResult::Rejected(_)
    ));
}
fn date(s: &str) -> Date {
    s.parse().unwrap()
}
#[test]
fn transfer_protects_locked_and_outside_week_without_mutating_source() {
    let (c, mut l) = data();
    l.locked = true;
    let s = Semester {
        start: date("2026-09-07"),
        end: date("2026-09-30"),
        first_week: 1,
    };
    let original = vec![DatedLesson {
        date: s.start,
        lesson: l,
    }];
    let mut request = Transfer {
        source: s.start,
        lesson: 1,
        target: date("2026-09-08"),
        slot: 1,
        place: Place::Room(1),
        allow_other_week: false,
        confirm_limit: false,
    };
    assert!(matches!(
        prepare(&c, &s, &original, &[], &request, Mode::Automatic),
        TransferResult::Rejected(_)
    ));
    request.target = date("2026-09-14");
    assert!(matches!(
        prepare(&c, &s, &original, &[], &request, Mode::Manual),
        TransferResult::Rejected(_)
    ));
    assert_eq!(original[0].date, s.start);
}
#[test]
fn valid_transfer_returns_new_calendar() {
    let (c, l) = data();
    let s = Semester {
        start: date("2026-09-07"),
        end: date("2026-09-30"),
        first_week: 1,
    };
    let original = vec![DatedLesson {
        date: s.start,
        lesson: l,
    }];
    let request = Transfer {
        source: s.start,
        lesson: 1,
        target: date("2026-09-08"),
        slot: 2,
        place: Place::Room(1),
        allow_other_week: false,
        confirm_limit: false,
    };
    let TransferResult::Ready(candidate) =
        prepare(&c, &s, &original, &[], &request, Mode::Automatic)
    else {
        panic!("Transfer rejected")
    };
    assert_eq!(candidate[0].date, request.target);
    assert_eq!(original[0].date, s.start);
}
