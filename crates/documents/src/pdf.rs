//! Печатная форма по образцу колледжа: семь групп, у каждой № / занятие / аудитория.
use printpdf::*;
use schedule_domain::{
    catalogs::{Catalogs, Id},
    schedule::{
        first_slot, last_slot, special_name, Lesson, Place, Platform, SpecialHours, Subgroup,
    },
};
use std::{io::Cursor, path::Path};
mod teacher;
pub use teacher::{save_teacher_week, teacher_week_bytes, TeacherWeek};
#[derive(Debug, Clone)]
pub struct DailyRequest {
    pub day: u8,
    pub week: u8,
    pub date_label: String,
    pub groups: Vec<Id>,
}
struct Entry {
    text: Vec<String>,
    room: Vec<String>,
}
fn room(l: &Lesson, c: &Catalogs) -> String {
    match l.place {
        Place::Room(id) => c
            .rooms
            .get(&id)
            .map(|r| r.number.clone())
            .unwrap_or_else(|| "?".into()),
        Place::Remote(Platform::Max) => "MAX".into(),
        Place::Remote(Platform::Moodle) => "Moodle".into(),
        Place::Remote(Platform::MaxAndMoodle) => "MAX + Moodle".into(),
    }
}
fn subgroup(lesson: &Lesson, group: Id) -> Subgroup {
    lesson
        .attendees
        .iter()
        .find(|a| a.group == group)
        .map_or(Subgroup::Whole, |a| a.subgroup)
}

fn subject_title(name: &str) -> &str {
    match schedule_domain::catalogs::normalized(name).as_str() {
        "иностранный язык" | "иностранный язык в профессиональной деятельности" => {
            "Ин.язык"
        }
        _ => name,
    }
}
fn width(face: &ttf_parser::Face<'_>, text: &str, size: f32) -> f32 {
    text.chars()
        .map(|ch| {
            face.glyph_index(ch)
                .and_then(|g| face.glyph_hor_advance(g))
                .unwrap_or(0) as f32
        })
        .sum::<f32>()
        / f32::from(face.units_per_em())
        * size
        * 25.4
        / 72.0
}
fn wrap(face: &ttf_parser::Face<'_>, text: &str, max: f32, size: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if width(face, &candidate, size) <= max {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        for ch in word.chars() {
            let candidate = format!("{line}{ch}");
            if width(face, &candidate, size) > max && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            line.push(ch);
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}
fn draw_line(layer: &PdfLayerReference, x1: f32, y1: f32, x2: f32, y2: f32) {
    layer.add_line(Line {
        points: vec![
            (Point::new(Mm(x1), Mm(y1)), false),
            (Point::new(Mm(x2), Mm(y2)), false),
        ],
        is_closed: false,
    });
}
/// Шрифт берётся из Windows и встраивается в PDF: кириллица переносится на другой ПК.
/// Таблица сохраняет ширину семи групп даже на последней неполной странице.
pub fn daily_bytes(
    c: &Catalogs,
    lessons: &[Lesson],
    request: &DailyRequest,
    font_path: &Path,
) -> Result<Vec<u8>, String> {
    daily_bytes_with_hours(&SpecialHours::default(), c, lessons, request, font_path)
}
pub fn daily_bytes_with_hours(
    special: &SpecialHours,
    c: &Catalogs,
    lessons: &[Lesson],
    request: &DailyRequest,
    font_path: &Path,
) -> Result<Vec<u8>, String> {
    if !(1..=6).contains(&request.day)
        || !(1..=2).contains(&request.week)
        || request.groups.is_empty()
    {
        return Err("Выберите день, неделю и хотя бы одну группу".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for id in &request.groups {
        if !c.groups.contains_key(id) || !seen.insert(*id) {
            return Err("Список групп содержит неизвестную или повторную группу".into());
        }
    }
    if request.day == 4
        && lessons.iter().any(|l| {
            l.day == 4
                && l.slot > last_slot(4)
                && l.weeks.includes(request.week)
                && l.attendees
                    .iter()
                    .any(|a| request.groups.contains(&a.group))
        })
    {
        return Err(
            "В четверг есть шестая пара из старого проекта. Перенесите её перед печатью.".into(),
        );
    }
    let font_bytes =
        std::fs::read(font_path).map_err(|e| format!("Не удалось загрузить шрифт PDF: {e}"))?;
    let face = ttf_parser::Face::parse(&font_bytes, 0).map_err(|e| e.to_string())?;
    let title = format!("Расписание на {}", request.date_label);
    let (doc, first_page, first_layer) =
        PdfDocument::new(&title, Mm(297.0), Mm(210.0), "Расписание");
    let font = doc
        .add_external_font(Cursor::new(&font_bytes))
        .map_err(|e| e.to_string())?;
    let group_width = 287.0 / 7.0;
    let number_width = 5.5;
    let room_width = 8.0;
    let content_width = group_width - number_width - room_width;
    let size = 8.0;
    let leading = 3.2;
    for (page_index, groups) in request.groups.chunks(7).enumerate() {
        let (page, layer) = if page_index == 0 {
            (first_page, first_layer)
        } else {
            doc.add_page(Mm(297.0), Mm(210.0), "Расписание")
        };
        let layer = doc.get_page(page).get_layer(layer);
        let mut rows: Vec<Vec<Vec<Entry>>> = Vec::new();
        let mut heights = Vec::new();
        for slot in first_slot(request.day)..=last_slot(request.day) {
            let mut cells = Vec::new();
            let mut height = 10.0_f32;
            for group in groups {
                let mut entries = Vec::new();
                if slot == 0 {
                    if let Some(hour) = special.get(request.day, *group) {
                        let mut title = special_name(request.day).to_owned();
                        if let Some(teacher) = hour.teacher.and_then(|id| c.teachers.get(&id)) {
                            title.push_str(" /");
                            title.push_str(teacher);
                        }
                        let number = hour
                            .room
                            .and_then(|id| c.rooms.get(&id))
                            .map(|r| r.number.as_str())
                            .unwrap_or_default();
                        entries.push(Entry {
                            text: wrap(&face, &title, content_width - 1.4, size),
                            room: wrap(&face, number, room_width - 1., size),
                        });
                    }
                }
                let mut matching: Vec<_> = lessons
                    .iter()
                    .filter(|l| {
                        l.day == request.day
                            && l.slot == slot
                            && l.weeks.includes(request.week)
                            && l.attendees.iter().any(|a| a.group == *group)
                    })
                    .collect();
                matching.sort_by_key(|l| subgroup(l, *group));
                let parallel = matches!(matching.as_slice(), [a,b] if a.discipline == b.discipline
                    && subgroup(a,*group) == Subgroup::One && subgroup(b,*group) == Subgroup::Two);
                if parallel {
                    let d = c
                        .disciplines
                        .get(&matching[0].discipline)
                        .ok_or("Неизвестная дисциплина")?;
                    entries.push(Entry {
                        text: wrap(&face, subject_title(&d.name), content_width - 1.4, size),
                        room: vec![],
                    });
                }
                for l in matching {
                    let d = c
                        .disciplines
                        .get(&l.discipline)
                        .ok_or("Неизвестная дисциплина")?;
                    let suffix = match subgroup(l, *group) {
                        Subgroup::Whole => "",
                        Subgroup::One => " (п/г 1)",
                        Subgroup::Two => " (п/г 2)",
                    };
                    if !parallel {
                        let title = format!("{}{suffix}", subject_title(&d.name));
                        entries.push(Entry {
                            text: wrap(&face, &title, content_width - 1.4, size),
                            room: vec![],
                        });
                    }
                    for id in &l.teachers {
                        let teacher = c.teachers.get(id).ok_or("Неизвестный преподаватель")?;
                        entries.push(Entry {
                            text: wrap(&face, teacher, content_width - 1.4, size),
                            room: wrap(&face, &room(l, c), room_width - 1., size),
                        });
                    }
                }
                let cell_height: f32 = entries
                    .iter()
                    .map(|e| e.text.len().max(e.room.len()) as f32 * leading + 1.0)
                    .sum();
                height = height.max(cell_height + 1.0);
                cells.push(entries);
            }
            heights.push(height);
            rows.push(cells);
        }
        let bottom = 205.0 - 4.0 - heights.iter().sum::<f32>();
        if bottom < 5.0 {
            return Err(
                "Слишком много текста для страницы: сократите названия дисциплин или ФИО".into(),
            );
        }
        layer.set_outline_color(Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)));
        layer.set_outline_thickness(0.55);
        let top = 205.0;
        let header_bottom = top - 4.0;
        for col in 0..=7 {
            let x = 5.0 + col as f32 * group_width;
            draw_line(&layer, x, top, x, bottom);
        }
        for col in 0..7 {
            let x = 5.0 + col as f32 * group_width;
            draw_line(
                &layer,
                x + number_width,
                header_bottom,
                x + number_width,
                bottom,
            );
            draw_line(
                &layer,
                x + group_width - room_width,
                header_bottom,
                x + group_width - room_width,
                bottom,
            );
            if let Some(group) = groups.get(col) {
                let code = &c.groups[group].code;
                let text_width = width(&face, code, size);
                layer.set_fill_color(Color::Rgb(Rgb::new(0.8, 0.0, 0.0, None)));
                layer.use_text(
                    code,
                    size,
                    Mm(x + (group_width - text_width) / 2.0),
                    Mm(top - 2.8),
                    &font,
                );
            }
        }
        layer.set_fill_color(Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)));
        draw_line(&layer, 5.0, top, 292.0, top);
        draw_line(&layer, 5.0, header_bottom, 292.0, header_bottom);
        let mut y = header_bottom;
        for (row, cells) in rows.iter().enumerate() {
            for col in 0..7 {
                let x = 5.0 + col as f32 * group_width;
                let number = first_slot(request.day) + row as u8;
                if col < groups.len() && !(request.day == 1 && number == 0) {
                    layer.use_text(
                        number.to_string(),
                        size,
                        Mm(x + 1.8),
                        Mm(y - heights[row] / 2.0 - 1.0),
                        &font,
                    );
                }
                if let Some(entries) = cells.get(col) {
                    let mut text_y = y - 3.0;
                    for entry in entries {
                        for (i, line) in entry.text.iter().enumerate() {
                            layer.use_text(
                                line,
                                size,
                                Mm(x + number_width + 0.7),
                                Mm(text_y - i as f32 * leading),
                                &font,
                            );
                        }
                        for (i, line) in entry.room.iter().enumerate() {
                            layer.use_text(
                                line,
                                size,
                                Mm(x + group_width - room_width + 0.5),
                                Mm(text_y - i as f32 * leading),
                                &font,
                            );
                        }
                        text_y -= entry.text.len().max(entry.room.len()) as f32 * leading + 1.0;
                    }
                }
            }
            y -= heights[row];
            draw_line(&layer, 5.0, y, 292.0, y);
        }
    }
    doc.save_to_bytes().map_err(|e| e.to_string())
}
pub fn windows_font() -> std::path::PathBuf {
    std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/Windows".into())
        .join("Fonts/times.ttf")
}
pub fn save_daily(
    c: &Catalogs,
    lessons: &[Lesson],
    request: &DailyRequest,
    path: &Path,
) -> Result<(), String> {
    save_daily_with_hours(&SpecialHours::default(), c, lessons, request, path)
}
pub fn save_daily_with_hours(
    special: &SpecialHours,
    c: &Catalogs,
    lessons: &[Lesson],
    request: &DailyRequest,
    path: &Path,
) -> Result<(), String> {
    let bytes = daily_bytes_with_hours(special, c, lessons, request, &windows_font())?;
    write_pdf(path, bytes)
}
fn write_pdf(path: &Path, bytes: Vec<u8>) -> Result<(), String> {
    let temp = path.with_extension("pdf.tmp");
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(temp, path).map_err(|e| e.to_string())
}
