//! Фоновый расчёт без записи в проект до явного подтверждения.
use crate::{
    shell::App,
    terms::{label, Term, TermOptions},
    theme::*,
};
use eframe::egui;
use schedule_solver::search::{generate, Limits, Plan};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(90);
pub struct AutoDialog {
    receiver: Receiver<Result<Plan, String>>,
    cancelled: Arc<AtomicBool>,
    started: Instant,
    baseline: Vec<u8>,
    result: Option<Result<Plan, String>>,
    term: Term,
    options: TermOptions,
    rebuild: bool,
}
impl App {
    pub fn start_auto(&mut self) {
        if self.auto.is_some() {
            return;
        }
        if self.project.assignments.is_empty() {
            self.modal = Some("Сначала загрузите Excel в «Справочники → Учебная нагрузка».".into());
            return;
        }
        if self.save_blocked {
            self.modal = Some("Откройте исправный проект перед расчётом.".into());
            return;
        }
        self.auto_term = self
            .project
            .active_term
            .or_else(|| self.project.terms().first().copied())
            .map(|term| (term, self.project.options_for(term)));
    }

    fn auto_options(&mut self, ctx: &egui::Context, mut term: Term, mut options: TermOptions) {
        let mut action = None;
        let mut close = false;
        egui::Modal::new(egui::Id::new("automatic_options")).show(ctx, |ui| {
            ui.set_width(560.);
            ui.heading("Автосоставление · обе типовые недели");
            let old = term;
            egui::ComboBox::from_id_salt("auto_term")
                .width(245.)
                .selected_text(label(term))
                .show_ui(ui, |ui| {
                    for t in self.project.terms() {
                        ui.selectable_value(&mut term, t, label(t));
                    }
                });
            if old != term {
                options = self.project.options_for(term);
            }
            let rows = self.project.assignments.iter()
                .filter(|a| a.term() == term && a.teacher.is_some());
            let active: std::collections::BTreeSet<_> = rows.clone().map(|a| a.group).collect();
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Групп: {} · Назначений: {}", active.len(), rows.count()));
                if let Some((first, last)) = self.project.term_dates(term) {
                    ui.label(format!("· {} — {}", first.format("%d.%m.%Y"), last.format("%d.%m.%Y")));
                }
            });
            if active.is_empty() {
                ui.label("Нет назначенных преподавателей в этом семестре.");
            }
            let lessons = self.project.lessons_for(term);
            let gym_conflict = self.project.has_gym_conflict(lessons);
            if gym_conflict {
                ui.colored_label(egui::Color32::DARK_RED, "Физкультура и учебный модуль ФК должны быть только в С/З, остальные дисциплины — в других кабинетах. Смените кабинет или пересоставьте расписание.");
            }
            if self.project.settings.weekdays == 6 {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Суббота:");
                    ui.radio_value(&mut options.saturday_in_person, false, "Дистанционно");
                    ui.radio_value(&mut options.saturday_in_person, true, "Очно в аудиториях");
                });
                ui.label("На субботу сначала ставятся обычные предметы, МДК — по возможности в будни.");
            }
            let groups = self.project.extra_pair_groups(term);
            options.extra_pair.retain(|id| groups.contains(id));
            if !groups.is_empty() {
                let codes = groups.iter().map(|id| self.project.catalogs.groups[id].code.as_str())
                    .collect::<Vec<_>>().join(", ");
                let mut enabled = options.extra_pair == groups;
                ui.label(format!("План превышает 18 пар в неделю: {codes}."));
                if ui.checkbox(&mut enabled, "Разрешить этим группам до 19 пар в неделю в этом семестре").changed() {
                    if enabled {
                        options.extra_pair = groups;
                    } else {
                        options.extra_pair.clear();
                    }
                }
            }
            let overloaded = !schedule_domain::validation::daily_limits(
                lessons, &[], self.project.settings.max_per_day
            ).is_empty();
            if overloaded {
                ui.label("Превышен дневной лимит. Пересоставьте расписание или перенесите лишние пары вручную.");
            }
            let existing = !lessons.is_empty();
            let format_changed = self.project.settings.weekdays == 6 && lessons.iter().any(|l| {
                l.day == 6 && !l.locked && matches!(l.place, schedule_domain::schedule::Place::Room(_)) != options.saturday_in_person
            });
            if existing {
                ui.label("«Пересоставить» заменит незакреплённые пары этого семестра, включая ручные. Перед заменой сохранится копия.");
            }
            ui.horizontal_wrapped(|ui| {
                close = ui.button("Отмена").clicked();
                ui.add_enabled_ui(!active.is_empty(), |ui| {
                    let label = if existing { "Дополнить" } else { "Рассчитать" };
                    if !overloaded && !gym_conflict && !format_changed && ui.button(label).clicked() {
                        action = Some(false);
                    }
                    if existing && ui.button("Пересоставить").clicked() {
                        action = Some(true);
                    }
                });
            });
        });
        if let Some(rebuild) = action {
            self.run_auto(ctx, term, options, rebuild);
        } else if !close {
            self.auto_term = Some((term, options));
        }
    }
    fn run_auto(&mut self, ctx: &egui::Context, term: Term, options: TermOptions, rebuild: bool) {
        let mut p = self.project.clone();
        p.switch_term(term);
        p.term_options = options.clone();
        let s = &p.settings;
        let week = if self.project.active_term == Some(term) {
            self.week()
        } else {
            let date = p.initial_date(self.today);
            crate::calendar::date_week_offset(date).rem_euclid(2) as u8 + 1
        };
        let limits = Limits {
            term,
            first: s.auto_first,
            last: s.auto_last,
            days: s.weekdays,
            daily: s.max_per_day,
            teacher_priority: s.teacher_room_priority,
            saturday_in_person: options.saturday_in_person,
            week,
        };
        let started = Instant::now();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let (sender, receiver) = mpsc::channel();
        if rebuild {
            p.lessons.retain(|l| l.locked);
        }
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = generate(
                &p.schedule_catalogs(),
                &p.lessons,
                &p.assignments,
                &limits,
                started + TIMEOUT,
                &stop,
            );
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        self.auto = Some(AutoDialog {
            receiver,
            cancelled,
            started,
            baseline: serde_json::to_vec(&self.project).unwrap_or_default(),
            result: None,
            term,
            options,
            rebuild,
        });
    }
    pub fn auto_dialog(&mut self, ctx: &egui::Context) {
        if let Some((term, options)) = self.auto_term.take() {
            self.auto_options(ctx, term, options);
            return;
        }
        let Some(mut job) = self.auto.take() else {
            return;
        };
        if job.result.is_none() {
            job.result = match job.receiver.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Disconnected) => {
                    Some(Err("Расчёт прерван. Проект не изменён.".into()))
                }
                Err(TryRecvError::Empty) if job.started.elapsed() >= TIMEOUT => {
                    job.cancelled.store(true, Ordering::Relaxed);
                    Some(Err("Лимит в 90 секунд истёк. Проект не изменён.".into()))
                }
                Err(TryRecvError::Empty) => None,
            };
        }
        if serde_json::to_vec(&self.project).ok().as_ref() != Some(&job.baseline) {
            job.cancelled.store(true, Ordering::Relaxed);
            self.modal = Some("Проект изменился. Запустите расчёт заново.".into());
            return;
        }
        let mut close = false;
        let mut apply = false;
        egui::Modal::new(egui::Id::new("automatic")).show(ctx, |ui| {
            ui.set_width(545.);
            ui.heading("Автосоставление расписания");
            ui.label(format!("{} · обе типовые недели", label(job.term)));
            if self.project.settings.weekdays == 6 {
                ui.label(if job.options.saturday_in_person {
                    "Суббота: очно в аудиториях"
                } else {
                    "Суббота: дистанционно"
                });
            }
            if !job.options.extra_pair.is_empty() {
                ui.label(format!(
                    "До 19 пар в неделю: {}",
                    job.options
                        .extra_pair
                        .iter()
                        .filter_map(|id| self.project.catalogs.groups.get(id))
                        .map(|g| g.code.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            match &job.result {
                None => {
                    ctx.request_repaint_after(Duration::from_millis(150));
                    let elapsed = job.started.elapsed().as_secs();
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!(
                            "Подбор свободных пар и кабинетов · {elapsed} из 90 с"
                        ));
                    });
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::DARK_RED, e);
                }
                Some(Ok(plan)) => self.show_plan(ui, plan, job.rebuild),
            }
            ui.separator();
            ui.horizontal(|ui| {
                close = ui.button("Отмена").clicked();
                if matches!(&job.result,Some(Ok(plan)) if !plan.added.is_empty()) {
                    apply = primary(ui, "Применить", 145.).clicked();
                }
            });
        });
        if close {
            job.cancelled.store(true, Ordering::Relaxed);
            return;
        }
        if apply {
            if let Some(Ok(plan)) = job.result {
                let mut p = self.project.clone();
                p.switch_term(job.term);
                p.term_options = job.options;
                if job.rebuild {
                    if let Err(e) = self
                        .project
                        .save(&self.path.with_file_name("before-rebuild.json"))
                    {
                        self.modal = Some(format!("Не удалось сохранить резервную копию: {e}"));
                        return;
                    }
                    p.lessons.retain(|l| l.locked);
                }
                p.lessons.extend(plan.added);
                if let Err(e) = self.commit_candidate(p) {
                    self.modal = Some(e);
                }
            }
        } else {
            self.auto = Some(job);
        }
    }

    fn show_plan(&self, ui: &mut egui::Ui, plan: &Plan, rebuild: bool) {
        let [first, second] = plan.counts;
        ui.label(format!(
            "Новых пар: {}  ·  нечётная: {first}  ·  чётная: {second}",
            first + second
        ));
        if plan.active == 0 {
            ui.label("В выбранном семестре нет нагрузки с преподавателями.");
        } else if plan.added.is_empty() && plan.unplaced.is_empty() {
            ui.label("Вся назначенная нагрузка уже размещена.");
        }
        if plan.vacancies > 0 {
            ui.label(format!(
                "Без преподавателя: {}. Вакансии пропущены.",
                plan.vacancies
            ));
        }
        if !plan.unplaced.is_empty() {
            ui.colored_label(
                egui::Color32::from_rgb(154, 94, 20),
                "Неразмещённые пары и причины:",
            );
        }
        let height = (ui.ctx().screen_rect().height() - 415.).max(90.);
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                for warning in &plan.limit_warnings {
                    ui.colored_label(egui::Color32::from_rgb(154, 94, 20), warning);
                }
                for warning in &plan.saturday_warnings {
                    ui.colored_label(egui::Color32::from_rgb(154, 94, 20), warning);
                }
                for line in &plan.unplaced {
                    ui.label(line);
                }
                if !plan.added.is_empty() {
                    ui.collapsing("Показать новые пары", |ui| {
                        let c = &self.project.catalogs;
                        for l in &plan.added {
                            let group = &c.groups[&l.attendees[0].group].code;
                            let d = &c.disciplines[&l.discipline].name;
                            let t = &c.teachers[&l.teachers[0]];
                            let day = crate::grid::DAYS[usize::from(l.day - 1)];
                            let week = if l.weeks.includes(1) {
                                "Нечёт."
                            } else {
                                "Чёт."
                            };
                            let place = crate::grid::place_label(&l.place, c);
                            ui.label(format!(
                                "{group} · {week} {day}, {} · {d} · {t} · {place}",
                                l.slot
                            ));
                        }
                    });
                }
            });
        ui.label(if rebuild {
            "Будут заменены все незакреплённые пары обеих недель выбранного семестра. Отмена — Ctrl+Z."
        } else {
            "Существующие занятия не изменятся. Отмена добавления — Ctrl+Z."
        });
    }
}
