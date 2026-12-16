//! Редактор внеучебных часов, общих для двух типовых недель.
use crate::{shell::App, theme::*};
use eframe::egui::{self, Color32, RichText};
use schedule_domain::{
    catalogs::Id,
    schedule::{special_name, SpecialHour},
};

pub struct SpecialEditor {
    group: Id,
    day: u8,
    enabled: bool,
    hour: SpecialHour,
}
impl App {
    pub fn special_cell(&mut self, ui: &mut egui::Ui, cell: egui::Rect, group: Id, day: u8) {
        let response = ui.interact(
            cell.shrink(2.),
            ui.id().with(("special", day, group)),
            egui::Sense::click(),
        );
        let assigned = self.project.special.get(day, group);
        let selected = self
            .special_editor
            .as_ref()
            .is_some_and(|e| e.day == day && e.group == group);
        let card = cell.shrink(4.);
        if selected || response.hovered() || assigned.is_some() {
            ui.painter().rect_filled(
                card,
                4.,
                if selected || response.hovered() {
                    TINT
                } else {
                    Color32::from_rgb(237, 246, 243)
                },
            );
        }
        let mut hint = special_name(day).to_owned();
        if let Some(hour) = assigned {
            let c = &self.project.catalogs;
            let details = [
                hour.teacher.and_then(|id| c.teachers.get(&id)),
                hour.room.and_then(|id| c.rooms.get(&id)).map(|r| &r.number),
            ]
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ");
            let painter = ui.painter().with_clip_rect(card);
            let pos = card.left_center() + egui::vec2(6., 0.);
            painter.text(
                pos - egui::vec2(0., if details.is_empty() { 0. } else { 10. }),
                egui::Align2::LEFT_CENTER,
                &hint,
                egui::FontId::proportional(12.),
                GREEN,
            );
            if !details.is_empty() {
                painter.text(
                    pos + egui::vec2(0., 10.),
                    egui::Align2::LEFT_CENTER,
                    &details,
                    egui::FontId::proportional(11.),
                    MUTED,
                );
                hint.push_str(&format!("\n{details}"));
            }
        }
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{hint}\nНажмите для настройки"))
            .clicked()
        {
            self.editor = None;
            self.closing_editor = None;
            self.group = group;
            self.day = day;
            self.special_editor = Some(SpecialEditor {
                group,
                day,
                enabled: true,
                hour: assigned.unwrap_or_default(),
            });
        }
    }
    pub fn special_panel(&mut self, ctx: &egui::Context, bounds: egui::Rect, progress: f32) {
        let Some(mut e) = self.special_editor.take() else {
            return;
        };
        let c = &self.project.catalogs;
        if !c.groups.contains_key(&e.group) {
            return;
        }
        let mut close = false;
        let mut save = false;
        let mut draft = self.project.special.clone();
        egui::Area::new(egui::Id::new("special_drawer"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(bounds.right() - 318. * progress, bounds.top()))
            .constrain(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(bounds.intersect(ctx.screen_rect()));
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .stroke(egui::Stroke::new(1.0_f32, LINE))
                    .inner_margin(16)
                    .show(ui, |ui| {
                        ui.set_width(284.);
                        ui.set_height((bounds.height() - 34.).max(120.));
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.label(RichText::new(special_name(e.day)).size(19.).strong());
                            ui.label(
                                RichText::new("Каждую неделю · вне учебной нагрузки")
                                    .color(MUTED)
                                    .small(),
                            );
                            ui.separator();
                            let old = e.group;
                            egui::ComboBox::from_id_salt("special_group")
                                .width(264.)
                                .selected_text(format!("Группа {}", c.groups[&e.group].code))
                                .show_ui(ui, |ui| {
                                    for (id, g) in &c.groups {
                                        ui.selectable_value(&mut e.group, *id, &g.code);
                                    }
                                });
                            if old != e.group {
                                e.hour = draft.get(e.day, e.group).unwrap_or_default();
                                e.enabled = true;
                            }
                            if e.day == 1 {
                                ui.checkbox(&mut e.enabled, "Поставить «Разговоры о важном»");
                            } else {
                                ui.label("Час куратора установлен для всех групп.");
                            }
                            ui.add_enabled_ui(e.enabled, |ui| {
                                ui.label(if e.day == 1 {
                                    "Преподаватель"
                                } else {
                                    "Куратор"
                                });
                                egui::ComboBox::from_id_salt("special_teacher")
                                    .width(264.)
                                    .selected_text(
                                        e.hour
                                            .teacher
                                            .and_then(|t| c.teachers.get(&t))
                                            .map(String::as_str)
                                            .unwrap_or("Не указан"),
                                    )
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut e.hour.teacher, None, "Не указан");
                                        for (id, t) in &c.teachers {
                                            ui.selectable_value(&mut e.hour.teacher, Some(*id), t);
                                        }
                                    });
                                ui.label("Аудитория");
                                egui::ComboBox::from_id_salt("special_room")
                                    .width(264.)
                                    .selected_text(
                                        e.hour
                                            .room
                                            .and_then(|r| c.rooms.get(&r))
                                            .map(|r| r.number.as_str())
                                            .unwrap_or("Не указана"),
                                    )
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut e.hour.room, None, "Не указана");
                                        for (id, r) in &c.rooms {
                                            if r.is_gym() {
                                                continue;
                                            }
                                            ui.selectable_value(
                                                &mut e.hour.room,
                                                Some(*id),
                                                &r.number,
                                            );
                                        }
                                    });
                            });
                            if e.day == 1 {
                                if e.enabled {
                                    draft.monday.insert(e.group, e.hour);
                                } else {
                                    draft.monday.remove(&e.group);
                                }
                            } else {
                                draft.thursday.insert(e.group, e.hour);
                            }
                            let check = if e
                                .hour
                                .room
                                .and_then(|r| c.rooms.get(&r))
                                .is_some_and(|r| r.is_gym())
                                && (e.enabled || e.day == 4)
                            {
                                Err("С/З доступен только для физкультуры и учебного модуля ФК"
                                    .into())
                            } else {
                                draft.validate(c)
                            };
                            if let Err(msg) = &check {
                                ui.colored_label(Color32::DARK_RED, msg);
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                close = ui.button("Отмена").clicked();
                                ui.add_enabled_ui(check.is_ok(), |ui| {
                                    save = primary(ui, "Сохранить", 145.).clicked()
                                });
                            });
                        });
                    });
            });
        if save {
            let mut candidate = self.project.clone();
            candidate.special = draft;
            match self.commit_candidate(candidate) {
                Ok(()) => self.group = e.group,
                Err(msg) => self.modal = Some(msg),
            }
        } else if !close {
            self.special_editor = Some(e);
        }
    }
}
