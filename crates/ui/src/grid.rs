use crate::{shell::App, theme::*};
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Stroke, StrokeKind};
use schedule_domain::{catalogs::Id, schedule::*};
pub const DAYS: [&str; 6] = [
    "Понедельник",
    "Вторник",
    "Среда",
    "Четверг",
    "Пятница",
    "Суббота",
];
pub const TIMES: [&str; 6] = ["08:30", "10:10", "12:00", "13:40", "15:20", "17:00"];
pub fn place_label(p: &Place, c: &schedule_domain::catalogs::Catalogs) -> String {
    match p {
        Place::Room(id) => c
            .rooms
            .get(id)
            .map(|r| r.number.clone())
            .unwrap_or_default(),
        Place::Remote(Platform::Max) => "MAX".into(),
        Place::Remote(Platform::Moodle) => "Moodle".into(),
        Place::Remote(Platform::MaxAndMoodle) => "MAX + Moodle".into(),
    }
}
fn text(ui: &egui::Ui, rect: Rect, value: &str, size: f32, color: Color32) {
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        rect.left_center() + egui::vec2(9.0, 0.0),
        Align2::LEFT_CENTER,
        value,
        FontId::proportional(size),
        color,
    );
}
impl App {
    pub fn schedule_grid(&mut self, ui: &mut egui::Ui) {
        if self.project.catalogs.groups.is_empty() {
            ui.label("Нет учебных групп");
            return;
        }
        let columns: Vec<(Id, u8, String, String)> = if self.day_view {
            self.project
                .catalogs
                .groups
                .iter()
                .map(|(id, g)| {
                    (
                        *id,
                        self.day,
                        format!("Группа {}", g.code),
                        format!(
                            "{} / {}",
                            self.project.count(*id, self.week(), None),
                            self.project.weekly_limit(*id)
                        ),
                    )
                })
                .collect()
        } else {
            (1..=self.project.settings.weekdays)
                .map(|day| {
                    (
                        self.group,
                        day,
                        DAYS[usize::from(day - 1)].to_string(),
                        (self.monday() + chrono::Duration::days(i64::from(day - 1)))
                            .format("%d")
                            .to_string(),
                    )
                })
                .collect()
        };
        let width = ui.available_width().max(if self.day_view {
            columns.len() as f32 * 180.0 + 54.0
        } else {
            640.0
        });
        let gutter = 54.0;
        let cw = (width - gutter) / columns.len() as f32;
        let header = 42.0;
        let rh = 54.0;
        let first = if self.day_view {
            first_slot(self.day)
        } else {
            0
        };
        let legacy = self.project.lessons.iter().any(|l| {
            l.day == 4
                && l.slot == 6
                && l.weeks.includes(self.week())
                && (self.day_view || l.attendees.iter().any(|a| a.group == self.group))
        });
        let last = if self.day_view && !legacy {
            last_slot(self.day)
        } else {
            6
        };
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(width, header + f32::from(last - first + 1) * rh),
            egui::Sense::hover(),
        );
        ui.painter().rect_filled(rect, 6.0, Color32::WHITE);
        ui.painter()
            .rect_stroke(rect, 6.0, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
        let gutter_rect =
            Rect::from_min_max(rect.min, egui::pos2(rect.left() + gutter, rect.bottom()));
        ui.painter().rect_filled(gutter_rect, 0.0, BG);
        text(
            ui,
            Rect::from_min_size(rect.min, egui::vec2(gutter, header)),
            "Пара",
            12.0,
            MUTED,
        );
        for (col, (group, day, name, date)) in columns.iter().enumerate() {
            let x = rect.left() + gutter + col as f32 * cw;
            let head = Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(cw, header));
            ui.painter()
                .rect_filled(head, 0.0, if *day == self.day { TINT } else { BG });
            text(
                ui,
                head.shrink2(egui::vec2(0.0, 0.0)),
                if cw < 130.0 && !self.day_view {
                    ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб"][usize::from(*day - 1)]
                } else {
                    name
                },
                12.0,
                if *day == self.day { BLUE } else { INK },
            );
            ui.painter().text(
                head.right_center() - egui::vec2(10.0, 0.0),
                Align2::RIGHT_CENTER,
                date,
                FontId::proportional(12.0),
                MUTED,
            );
            ui.painter()
                .vline(x, rect.y_range(), Stroke::new(1.0_f32, LINE));
            let date = self.monday() + chrono::Duration::days(i64::from(*day - 1));
            let (start, end) = self.project.schedule_dates();
            let in_period = date >= start && date <= end;
            for slot in first..=last {
                let cell = Rect::from_min_size(
                    egui::pos2(x, rect.top() + header + f32::from(slot - first) * rh),
                    egui::vec2(cw, rh),
                );
                if slot < first_slot(*day) || (slot > last_slot(*day) && !legacy) {
                    ui.painter().rect_filled(cell, 0., BG);
                    continue;
                }
                if !in_period {
                    ui.painter().rect_filled(cell, 0.0, BG);
                    text(ui, cell, "—", 12.0, MUTED);
                    continue;
                }
                if slot == 0 {
                    self.special_cell(ui, cell, *group, *day);
                    continue;
                }
                if *day == 6 {
                    ui.painter()
                        .rect_filled(cell, 0.0, Color32::from_rgb(248, 250, 253));
                }
                let mut lessons: Vec<_> = self
                    .project
                    .lessons
                    .iter()
                    .filter(|l| {
                        l.day == *day
                            && l.slot == slot
                            && l.weeks.includes(self.week())
                            && l.attendees.iter().any(|a| a.group == *group)
                    })
                    .cloned()
                    .collect();
                if slot > last_slot(*day) && lessons.is_empty() {
                    ui.painter().rect_filled(cell, 0., BG);
                    continue;
                }
                if lessons.is_empty() {
                    let response = ui.interact(
                        cell.shrink(3.0),
                        ui.id().with(("cell", *group, *day, slot)),
                        egui::Sense::click(),
                    );
                    let selected = self.editor.as_ref().is_some_and(|e| {
                        e.group == *group && e.day == *day && e.slot == slot && e.id.is_none()
                    });
                    if selected || response.hovered() {
                        ui.painter().rect_filled(cell.shrink(4.0), 3.0, TINT);
                        ui.painter().rect_stroke(
                            cell.shrink(4.0),
                            3.0,
                            Stroke::new(1.0_f32, BLUE),
                            StrokeKind::Inside,
                        );
                        text(ui, cell, "+ Добавить занятие", 11.5, BLUE);
                    }
                    if response.clicked() {
                        self.select(*group, *day, slot, None);
                    }
                } else {
                    let half = |l: &Lesson| {
                        l.attendees
                            .iter()
                            .find(|a| a.group == *group)
                            .map_or(Subgroup::Whole, |a| a.subgroup)
                    };
                    lessons.sort_by_key(half);
                    let single_half = lessons.len() == 1 && half(&lessons[0]) != Subgroup::Whole;
                    let card_height = (rh - 8.0)
                        / if single_half {
                            2.
                        } else {
                            lessons.len() as f32
                        };
                    if single_half {
                        let free = Rect::from_min_size(
                            cell.min + egui::vec2(4., 4. + card_height),
                            egui::vec2(cw - 8., card_height),
                        );
                        let missing = if half(&lessons[0]) == Subgroup::One {
                            Subgroup::Two
                        } else {
                            Subgroup::One
                        };
                        let label = if missing == Subgroup::Two {
                            "+ Подгруппа 2"
                        } else {
                            "+ Подгруппа 1"
                        };
                        text(ui, free, label, 11., BLUE);
                        if ui
                            .interact(
                                free,
                                ui.id().with(("other_half", *group, *day, slot)),
                                egui::Sense::click(),
                            )
                            .clicked()
                        {
                            self.select(*group, *day, slot, None);
                            if let Some(e) = self.editor.as_mut() {
                                e.subgroup = missing;
                                e.discipline = lessons[0].discipline;
                                e.weeks = lessons[0].weeks;
                                self.project.fill_assignment(e, date);
                                e.subgroup = missing;
                            }
                        }
                    }
                    for (i, l) in lessons.iter().enumerate() {
                        let card = Rect::from_min_size(
                            cell.min + egui::vec2(4.0, 4.0 + i as f32 * card_height),
                            egui::vec2(cw - 8.0, card_height),
                        );
                        let selected = self.editor.as_ref().is_some_and(|e| e.id == Some(l.id));
                        ui.painter().rect_filled(
                            card,
                            3.0,
                            if selected {
                                TINT
                            } else {
                                Color32::from_rgb(237, 243, 250)
                            },
                        );
                        ui.painter().vline(
                            card.left(),
                            card.y_range(),
                            Stroke::new(
                                2.0_f32,
                                if selected {
                                    BLUE
                                } else {
                                    Color32::from_rgb(177, 200, 230)
                                },
                            ),
                        );
                        let response = ui.interact(
                            card,
                            ui.id().with(("lesson", *group, l.id)),
                            egui::Sense::click(),
                        );
                        let name = self
                            .project
                            .catalogs
                            .disciplines
                            .get(&l.discipline)
                            .map(|d| d.name.as_str())
                            .unwrap_or("Занятие");
                        let mut title = name.to_string();
                        if slot > last_slot(*day) {
                            title = format!("Перенести: {title}");
                        }
                        if l.locked {
                            title = format!("• {title}");
                        }
                        let teacher = l
                            .teachers
                            .iter()
                            .filter_map(|t| self.project.catalogs.teachers.get(t))
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ");
                        let place = place_label(&l.place, &self.project.catalogs);
                        let subgroup = l
                            .attendees
                            .iter()
                            .find(|a| a.group == *group)
                            .map(|a| match a.subgroup {
                                Subgroup::Whole => "",
                                Subgroup::One => " · п/г 1",
                                Subgroup::Two => " · п/г 2",
                            })
                            .unwrap_or("");
                        let detail = format!("{teacher} · {place}{subgroup}");
                        if lessons.len() == 1 && !single_half {
                            text(
                                ui,
                                Rect::from_min_size(card.min, egui::vec2(card.width(), 23.0)),
                                &title,
                                12.0,
                                INK,
                            );
                            text(
                                ui,
                                Rect::from_min_size(
                                    card.min + egui::vec2(0.0, 23.0),
                                    egui::vec2(card.width(), 19.0),
                                ),
                                &detail,
                                10.5,
                                MUTED,
                            );
                        } else {
                            let short = if title.starts_with("Иностранный язык") {
                                "Ин.язык"
                            } else {
                                &title
                            };
                            text(
                                ui,
                                card,
                                &format!("{place} · {short} · {teacher}"),
                                10.5,
                                INK,
                            );
                        }
                        if response
                            .on_hover_text(format!(
                                "{title}
{detail}
Нажмите, чтобы изменить"
                            ))
                            .clicked()
                        {
                            self.select(*group, *day, slot, Some(l.id));
                        }
                    }
                }
            }
        }
        for slot in first..=last {
            let y = rect.top() + header + f32::from(slot - first) * rh;
            ui.painter()
                .hline(rect.x_range(), y, Stroke::new(1.0_f32, LINE));
            ui.painter().text(
                egui::pos2(rect.left() + gutter / 2.0, y + rh / 2.0),
                Align2::CENTER_CENTER,
                if slot == 0 && self.day_view && self.day == 1 {
                    String::new()
                } else {
                    slot.to_string()
                },
                FontId::proportional(14.0),
                INK,
            );
        }
        ui.painter()
            .rect_stroke(rect, 6.0, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
    }
    pub fn remaining(&mut self, ui: &mut egui::Ui) {
        if !self.project.catalogs.groups.contains_key(&self.group) {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Остаток пар на неделю").strong().size(17.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} из {} пар",
                        self.project.count(self.group, self.week(), None),
                        self.project.weekly_limit(self.group)
                    ))
                    .color(MUTED)
                    .size(12.0),
                );
            });
        });
        let width = ui.available_width().max(560.0);
        let columns = [width * 0.53, width * 0.155, width * 0.155, width * 0.16];
        let disciplines: Vec<_> = self
            .project
            .catalogs
            .disciplines
            .iter()
            .filter(|(id, _)| {
                self.project.active_term.is_none()
                    || self.project.assignments.iter().any(|a| {
                        a.group == self.group
                            && a.discipline == **id
                            && a.teacher.is_some()
                            && Some(a.term()) == self.project.active_term
                    })
                    || self.project.lessons.iter().any(|l| {
                        l.discipline == **id && l.attendees.iter().any(|a| a.group == self.group)
                    })
            })
            .map(|(id, d)| (*id, d.name.clone()))
            .collect();
        let h = 28.0;
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(width, (disciplines.len() + 1) as f32 * h),
            egui::Sense::hover(),
        );
        ui.painter().rect_filled(rect, 5.0, Color32::WHITE);
        let header = Rect::from_min_size(rect.min, egui::vec2(width, h));
        ui.painter().rect_filled(header, 0.0, BG);
        let mut x = rect.left();
        for (i, t) in ["Дисциплина", "Ориентир", "В расписании", "Осталось"]
            .iter()
            .enumerate()
        {
            text(
                ui,
                Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(columns[i], h)),
                t,
                11.0,
                MUTED,
            );
            x += columns[i];
        }
        let date = self.monday() + chrono::Duration::days(i64::from(self.day - 1));
        for (i, (id, name)) in disciplines.iter().enumerate() {
            let row = Rect::from_min_size(
                rect.min + egui::vec2(0.0, (i + 1) as f32 * h),
                egui::vec2(width, h),
            );
            let selected = self.editor.as_ref().is_some_and(|e| e.discipline == *id);
            if selected {
                ui.painter().rect_filled(row, 0.0, TINT);
                ui.painter()
                    .vline(row.left(), row.y_range(), Stroke::new(2.0_f32, BLUE));
            }
            let count = self.project.count(self.group, self.week(), Some(*id));
            let target = self.project.week_target(self.group, *id, date, self.week());
            let remaining = if count < target {
                format!("{} пар", target - count)
            } else if count == target {
                "—".into()
            } else {
                format!("+{} сверх", count - target)
            };
            let values = [
                name.clone(),
                target.to_string(),
                count.to_string(),
                remaining,
            ];
            let mut x = row.left();
            for (j, v) in values.iter().enumerate() {
                text(
                    ui,
                    Rect::from_min_size(egui::pos2(x, row.top()), egui::vec2(columns[j], h)),
                    v,
                    12.0,
                    if selected { BLUE } else { INK },
                );
                x += columns[j];
            }
            ui.painter()
                .hline(row.x_range(), row.bottom(), Stroke::new(1.0_f32, LINE));
            if ui
                .interact(row, ui.id().with(("remaining", id)), egui::Sense::click())
                .clicked()
            {
                self.special_editor = None;
                let e = self.editor.get_or_insert_with(|| {
                    crate::state::Editor::empty(self.group, self.day, 1, *id)
                });
                e.discipline = *id;
                self.project.fill_assignment(e, date);
            }
        }
        ui.painter()
            .rect_stroke(rect, 5.0, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
    }
}
