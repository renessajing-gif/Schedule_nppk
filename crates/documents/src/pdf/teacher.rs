//! Недельное расписание одного преподавателя, включая нулевые часы.
use super::*;
use schedule_domain::semester::Date;

pub struct TeacherWeek {
    pub teacher: Id,
    pub monday: Date,
    pub week: u8,
    pub weekdays: u8,
    pub start: Date,
    pub end: Date,
}

const DAYS: [&str; 6] = [
    "Понедельник",
    "Вторник",
    "Среда",
    "Четверг",
    "Пятница",
    "Суббота",
];
const X: [f32; 6] = [10., 43., 57., 89., 170., 200.];
type Row = [String; 5];

fn rows(
    special: &SpecialHours,
    c: &Catalogs,
    lessons: &[Lesson],
    req: &TeacherWeek,
) -> Result<Vec<Row>, String> {
    if !(1..=2).contains(&req.week)
        || !(5..=6).contains(&req.weekdays)
        || req.start > req.end
        || req.monday.format("%u").to_string() != "1"
    {
        return Err("Проверьте даты и тип недели".into());
    }
    let mut date = req.monday;
    let mut rows = vec![];
    for day in 1..=req.weekdays {
        if day > 1 {
            date = date.succ_opt().ok_or("Дата вне диапазона")?;
        }
        if !(req.start..=req.end).contains(&date) {
            continue;
        }
        let first = rows.len();
        let label = format!(
            "{}\n{}",
            DAYS[usize::from(day - 1)],
            date.format("%d.%m.%Y")
        );
        for (&id, g) in &c.groups {
            if let Some(h) = special
                .get(day, id)
                .filter(|h| h.teacher == Some(req.teacher))
            {
                let room = h
                    .room
                    .and_then(|id| c.rooms.get(&id))
                    .map(|r| r.number.clone())
                    .unwrap_or_default();
                rows.push([
                    String::new(),
                    "0".into(),
                    g.code.clone(),
                    special_name(day).into(),
                    room,
                ]);
            }
        }
        let mut daily: Vec<_> = lessons
            .iter()
            .filter(|l| {
                l.day == day && l.weeks.includes(req.week) && l.teachers.contains(&req.teacher)
            })
            .collect();
        daily.sort_by_key(|l| l.slot);
        for l in daily {
            if !(1..=last_slot(day)).contains(&l.slot) {
                return Err("Перенесите занятие с недопустимым номером пары перед печатью".into());
            }
            let groups = l
                .attendees
                .iter()
                .map(|a| {
                    let g = c.groups.get(&a.group).ok_or("Неизвестная группа")?;
                    let suffix = match a.subgroup {
                        Subgroup::Whole => "",
                        Subgroup::One => " (п/г 1)",
                        Subgroup::Two => " (п/г 2)",
                    };
                    Ok(format!("{}{suffix}", g.code))
                })
                .collect::<Result<Vec<_>, String>>()?
                .join(", ");
            let subject = c
                .disciplines
                .get(&l.discipline)
                .ok_or("Неизвестная дисциплина")?;
            rows.push([
                String::new(),
                l.slot.to_string(),
                groups,
                subject.name.clone(),
                room(l, c),
            ]);
        }
        if rows.len() == first {
            rows.push([
                String::new(),
                String::new(),
                String::new(),
                "Нет занятий".into(),
                String::new(),
            ]);
        }
        rows[first][0] = label;
    }
    if rows.is_empty() {
        return Err("Неделя вне учебного периода".into());
    }
    Ok(rows)
}

pub fn teacher_week_bytes(
    special: &SpecialHours,
    c: &Catalogs,
    lessons: &[Lesson],
    req: &TeacherWeek,
    font_path: &Path,
) -> Result<Vec<u8>, String> {
    let teacher = c
        .teachers
        .get(&req.teacher)
        .ok_or("Выберите преподавателя")?;
    let name = c
        .teacher_details
        .get(&req.teacher)
        .map(|t| t.full_name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(teacher);
    let rows = rows(special, c, lessons, req)?;
    let font_bytes =
        std::fs::read(font_path).map_err(|e| format!("Не удалось загрузить шрифт PDF: {e}"))?;
    let face = ttf_parser::Face::parse(&font_bytes, 0).map_err(|e| e.to_string())?;
    let title = format!("Расписание преподавателя · {name}");
    let (doc, page, layer) = PdfDocument::new(&title, Mm(210.), Mm(297.), "Неделя");
    let font = doc
        .add_external_font(Cursor::new(&font_bytes))
        .map_err(|e| e.to_string())?;
    let mut layer = doc.get_page(page).get_layer(layer);
    let mut y = 0.;
    let mut day = String::new();
    let mut page_no = 0;
    for row in rows {
        if !row[0].is_empty() {
            day.clone_from(&row[0]);
        }
        let mut cells: Vec<Vec<String>> = row
            .iter()
            .enumerate()
            .map(|(i, text)| {
                text.lines()
                    .flat_map(|line| wrap(&face, line, X[i + 1] - X[i] - 3., 10.))
                    .collect()
            })
            .collect();
        let mut height = cells.iter().map(Vec::len).max().unwrap_or(1) as f32 * 4. + 3.;
        if y - height < 10. {
            if page_no > 0 {
                let (p, l) = doc.add_page(Mm(210.), Mm(297.), "Неделя");
                layer = doc.get_page(p).get_layer(l);
            }
            page_no += 1;
            layer.set_outline_thickness(0.5);
            layer.set_outline_color(Color::Rgb(Rgb::new(0.47, 0.53, 0.59, None)));
            layer.set_fill_color(Color::Rgb(Rgb::new(0.07, 0.18, 0.34, None)));
            y = 282.;
            for line in wrap(&face, &title, 190., 15.) {
                layer.use_text(line, 15., Mm(10.), Mm(y), &font);
                y -= 7.;
            }
            let parity = if req.week == 1 {
                "нечётная"
            } else {
                "чётная"
            };
            layer.use_text(
                format!(
                    "Неделя с {} · {parity}   /   стр. {page_no}",
                    req.monday.format("%d.%m.%Y")
                ),
                11.,
                Mm(10.),
                Mm(y),
                &font,
            );
            y -= 9.;
            for (x, heading) in X
                .iter()
                .zip(["День", "Пара", "Группа", "Дисциплина", "Аудитория"])
            {
                layer.use_text(heading, 10., Mm(x + 1.5), Mm(y), &font);
            }
            y -= 3.;
            draw_line(&layer, X[0], y, X[5], y);
            layer.set_fill_color(Color::Rgb(Rgb::new(0., 0., 0., None)));
            cells[0] = day.lines().map(str::to_owned).collect();
            height = height.max(11.);
            if y - height < 10. {
                return Err("Слишком много текста для одной строки PDF".into());
            }
        }
        for x in X {
            draw_line(&layer, x, y, x, y - height);
        }
        for (x, lines) in X.iter().zip(cells) {
            for (i, line) in lines.into_iter().enumerate() {
                layer.use_text(line, 10., Mm(x + 1.5), Mm(y - 4.7 - 4. * i as f32), &font);
            }
        }
        y -= height;
        draw_line(&layer, X[0], y, X[5], y);
    }
    doc.save_to_bytes().map_err(|e| e.to_string())
}

pub fn save_teacher_week(
    special: &SpecialHours,
    c: &Catalogs,
    lessons: &[Lesson],
    req: &TeacherWeek,
    path: &Path,
) -> Result<(), String> {
    write_pdf(
        path,
        teacher_week_bytes(special, c, lessons, req, &windows_font())?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use schedule_domain::{
        catalogs::*,
        schedule::{Attendance, SpecialHour, Weeks},
    };

    #[test]
    fn week_filters_teacher_and_parity_and_preserves_free_days() {
        let mut c = Catalogs::default();
        c.groups.insert(
            1,
            Group {
                code: "231".into(),
                track: Track {
                    specialty: 1,
                    base: Base::Nine,
                    form: StudyForm::FullTime,
                    course: 2,
                },
                weekly_limit: 18,
                saturday_limit: 3,
            },
        );
        c.disciplines.insert(
            1,
            Discipline {
                name: "Язык".into(),
                category: Category::General,
                remote_allowed: true,
            },
        );
        let mut special = SpecialHours::default();
        special.monday.insert(
            1,
            SpecialHour {
                teacher: Some(7),
                room: None,
            },
        );
        special.thursday.insert(
            1,
            SpecialHour {
                teacher: Some(8),
                room: None,
            },
        );
        let lesson = |slot, weeks, teacher| Lesson {
            id: slot as Id,
            day: 1,
            slot,
            weeks,
            discipline: 1,
            attendees: vec![Attendance {
                group: 1,
                subgroup: Subgroup::Two,
            }],
            teachers: vec![teacher],
            place: Place::Remote(Platform::Moodle),
            locked: false,
            saturday_room_override: false,
            required_room_kind: None,
        };
        let lessons = [
            lesson(4, Weeks::Both, 7),
            lesson(3, Weeks::First, 7),
            lesson(2, Weeks::Both, 8),
            lesson(1, Weeks::Second, 7),
        ];
        let monday = Date::from_ymd_opt(2026, 9, 7).unwrap();
        let mut request = TeacherWeek {
            teacher: 7,
            monday,
            week: 1,
            weekdays: 6,
            start: monday,
            end: Date::from_ymd_opt(2026, 9, 12).unwrap(),
        };
        let first = rows(&special, &c, &lessons, &request).unwrap();
        assert_eq!(first.len(), 8);
        assert_eq!(first[0][3], "Разговоры о важном");
        assert_eq!(first[1], ["", "3", "231 (п/г 2)", "Язык", "Moodle"]);
        assert_eq!(first[2][1], "4");
        assert_eq!(first[7][0], "Суббота\n12.09.2026");
        assert!(first[3..].iter().all(|r| r[3] == "Нет занятий"));
        request.week = 2;
        request.weekdays = 5;
        let second = rows(&special, &c, &lessons, &request).unwrap();
        assert_eq!(second[1][1], "1");
        assert_eq!(second.len(), 7);
        request.start = monday.succ_opt().unwrap();
        assert_eq!(rows(&special, &c, &lessons, &request).unwrap().len(), 4);
    }
}
