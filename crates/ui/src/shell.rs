use crate::{
    state::{Editor, Project},
    theme::*,
};
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{self, Color32, RichText};
use schedule_domain::catalogs::Id;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Schedule,
    Reports,
    Catalogs,
    Settings,
}
pub struct App {
    pub project: Project,
    pub database: crate::database::DatabaseState,
    pub path: std::path::PathBuf,
    pub save_blocked: bool,
    pub dirty: bool,
    pub tab: Tab,
    pub group: Id,
    pub week_offset: i32,
    pub today: NaiveDate,
    last_clock_check: std::time::Instant,
    pub day_view: bool,
    pub day: u8,
    pub editor: Option<Editor>,
    pub special_editor: Option<crate::special::SpecialEditor>,
    pub auto: Option<crate::automatic::AutoDialog>,
    pub(crate) auto_term: Option<(crate::terms::Term, crate::terms::TermOptions)>,
    pub closing_editor: Option<Editor>,
    pub undo: Vec<Project>,
    pub redo: Vec<Project>,
    pub status: String,
    pub modal: Option<String>,
    pub delete: bool,
    pub print_open: bool,
    pub print_all: bool,
    pub print_week: bool,
    pub print_teacher: Option<Id>,
    pub logo: Option<egui::TextureHandle>,
    pub filter: String,
    pub catalog_kind: usize,
    pub workload: crate::workload::WorkloadUi,
    pub reports: crate::reports::ReportState,
    pub settings_tab: usize,
    pub staff_import: Option<crate::import_wizard::StaffWizard>,
    pub settings_draft: Option<crate::preferences::ProjectSettings>,
    pub(crate) settings_saved: Option<std::time::Instant>,
}
impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::install(&cc.egui_ctx);
        cc.egui_ctx
            .animate_bool_with_time(egui::Id::new("editor_slide"), false, 0.0);
        let path = crate::state::data_path();
        let mut status = "Изменения сохраняются на этом компьютере".into();
        let mut save_blocked = false;
        let project = match Project::open_or_create(&path) {
            Ok(p) => p,
            Err(e) => {
                save_blocked = true;
                status = format!(
                    "Не удалось открыть или создать {}: {e}. Сохраните отдельную копию.",
                    path.display()
                );
                Project::empty()
            }
        };
        let group = *project.catalogs.groups.keys().next().unwrap_or(&1);
        let today = chrono::Local::now().date_naive();
        let day = crate::calendar::current_day(today);
        let mut app = Self {
            project,
            database: crate::database::DatabaseState::new(),
            path,
            save_blocked,
            dirty: false,
            tab: Tab::Schedule,
            group,
            week_offset: crate::calendar::current_week_offset(today),
            today,
            last_clock_check: std::time::Instant::now(),
            day_view: false,
            day,
            editor: None,
            special_editor: None,
            auto: None,
            auto_term: None,
            closing_editor: None,
            undo: vec![],
            redo: vec![],
            status: status.clone(),
            modal: if save_blocked {
                Some(status.clone())
            } else {
                None
            },
            delete: false,
            print_open: false,
            print_all: true,
            print_week: false,
            print_teacher: None,
            logo: None,
            filter: String::new(),
            catalog_kind: 0,
            workload: Default::default(),
            reports: Default::default(),
            settings_tab: 0,
            staff_import: None,
            settings_draft: None,
            settings_saved: None,
        };
        app.reset_week();
        app.reload_logo(&cc.egui_ctx);
        app.database_startup(&cc.egui_ctx);
        app
    }
    pub fn first_allowed_date(&self) -> NaiveDate {
        self.project.initial_date(self.today)
    }
    pub(crate) fn reset_week(&mut self) {
        let date = self.first_allowed_date();
        self.week_offset =
            crate::calendar::date_week_offset(date).clamp(self.minimum_week(), self.maximum_week());
        self.day = date.weekday().number_from_monday() as u8;
        self.editor = None;
        self.closing_editor = None;
        self.special_editor = None;
    }
    pub fn minimum_week(&self) -> i32 {
        let start = if self.project.active_term.is_some() {
            self.project.schedule_dates().0
        } else {
            self.first_allowed_date()
        };
        crate::calendar::date_week_offset(start)
    }
    pub fn maximum_week(&self) -> i32 {
        crate::calendar::date_week_offset(self.project.schedule_dates().1).max(self.minimum_week())
    }
    pub fn week(&self) -> u8 {
        self.week_offset.rem_euclid(2) as u8 + 1
    }
    pub fn monday(&self) -> NaiveDate {
        crate::calendar::anchor() + Duration::weeks(i64::from(self.week_offset))
    }
    pub fn date_label(&self) -> String {
        format!(
            "{} — {}",
            self.monday().format("%d.%m"),
            (self.monday() + Duration::days(5)).format("%d.%m.%Y")
        )
    }
    pub fn snapshot(&mut self) {
        self.undo.push(self.project.clone());
        if self.undo.len() > 50 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub(crate) fn commit_candidate(&mut self, p: Project) -> Result<(), String> {
        p.special.validate(&p.catalogs)?;
        p.validate_other_terms()?;
        if self.save_blocked {
            return Err("Сохранение заблокировано. Откройте исправный проект.".into());
        }
        if let Some(err) = p.issues().iter().find(|i| {
            i.severity == schedule_domain::validation::Severity::Error
                && !(matches!(
                    i.code,
                    schedule_domain::validation::Code::DailyLimit
                        | schedule_domain::validation::Code::GymDiscipline
                ) && p.settings.max_per_day == self.project.settings.max_per_day
                    && p.lessons == self.project.lessons)
        }) {
            return Err(err.message.clone());
        }
        let term_changed = p.active_term != self.project.active_term;
        p.save(&self.path)?;
        self.snapshot();
        self.project = p;
        if term_changed {
            self.reset_week();
        }
        self.dirty = false;
        self.settings_draft = None;
        self.editor = None;
        self.special_editor = None;
        self.closing_editor = None;
        if !self.project.catalogs.groups.contains_key(&self.group) {
            self.group = *self.project.catalogs.groups.keys().next().unwrap_or(&1);
        }
        Ok(())
    }
    pub fn persist(&mut self) {
        self.dirty = true;
        if self.save_blocked {
            self.modal = Some(
                "Не удалось открыть исходный проект. Сохраните отдельную копию в настройках."
                    .into(),
            );
            return;
        }
        match self.project.save(&self.path) {
            Ok(()) => {
                self.dirty = false;
                self.status = "Изменения сохранены на этом компьютере".into();
            }
            Err(e) => {
                self.status =
                    format!("Не удалось сохранить: {e}. Нажмите «Сохранить копию» в настройках.");
                self.modal = Some(self.status.clone())
            }
        }
    }
    pub fn history(&mut self, redo: bool, ctx: &egui::Context) {
        let state = if redo {
            self.redo.pop()
        } else {
            self.undo.pop()
        };
        if let Some(state) = state {
            if redo {
                self.undo.push(self.project.clone());
            } else {
                self.redo.push(self.project.clone());
            }
            self.special_editor = None;
            let term_changed = state.active_term != self.project.active_term;
            self.project = state;
            if term_changed {
                self.reset_week();
            }
            self.settings_draft = None;
            if !self.project.catalogs.groups.contains_key(&self.group) {
                self.group = *self.project.catalogs.groups.keys().next().unwrap_or(&1);
            }
            self.reload_logo(ctx);
            self.editor = None;
            self.persist();
        }
    }
    pub fn select(&mut self, group: Id, day: u8, slot: u8, id: Option<Id>) {
        if self.project.catalogs.groups.is_empty()
            || self.project.catalogs.teachers.is_empty()
            || self.project.catalogs.disciplines.is_empty()
        {
            self.modal = Some("Сначала заполните группы, преподавателей и дисциплины".into());
            return;
        }

        let date = self.monday() + Duration::days(i64::from(day - 1));
        let (start, end) = self.project.schedule_dates();
        if date < start || date > end {
            self.modal = Some("Дата вне выбранного учебного периода".into());
            return;
        }

        self.special_editor = None;
        self.group = group;
        self.day = day;
        self.editor = Some(
            if let Some(l) = id.and_then(|id| self.project.lessons.iter().find(|l| l.id == id)) {
                Editor::from_lesson(l, group)
            } else {
                let discipline = self
                    .editor
                    .as_ref()
                    .map(|e| e.discipline)
                    .or_else(|| {
                        self.project
                            .assignments
                            .iter()
                            .find(|a| {
                                a.group == group
                                    && self.project.in_schedule(a, date)
                                    && a.teacher.is_some()
                            })
                            .map(|a| a.discipline)
                    })
                    .unwrap_or_else(|| {
                        *self
                            .project
                            .catalogs
                            .disciplines
                            .keys()
                            .next()
                            .unwrap_or(&1)
                    });
                let mut e = Editor::empty(group, day, slot, discipline);
                self.project.fill_assignment(&mut e, date);
                e
            },
        );
    }
    pub fn reload_logo(&mut self, ctx: &egui::Context) {
        self.logo = crate::branding::logo().ok().map(|rgba| {
            ctx.load_texture(
                "institution_logo",
                egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                ),
                egui::TextureOptions::LINEAR,
            )
        });
    }
    fn navigation(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("navigation")
            .exact_height(60.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(246, 248, 252))
                    .inner_margin(egui::Margin::symmetric(22, 10)),
            )
            .show(ctx, |ui| {
                ui.painter().hline(
                    ctx.screen_rect().x_range(),
                    ui.max_rect().bottom() + 9.0,
                    egui::Stroke::new(1.0_f32, LINE),
                );
                ui.horizontal_centered(|ui| {
                    if let Some(tex) = &self.logo {
                        ui.add(
                            egui::Image::new(tex)
                                .max_size(egui::vec2(90.0, 38.0))
                                .sense(egui::Sense::hover()),
                        );
                    } else {
                        ui.add_sized(
                            [72.0, 36.0],
                            egui::Label::new(RichText::new(&self.project.institution).strong())
                                .sense(egui::Sense::hover()),
                        );
                    }
                    ui.add_space(10.0);
                    let compact = ctx.screen_rect().width() < 900.0;
                    let tabs = [
                        (Tab::Schedule, "Расписание"),
                        (Tab::Reports, "Отчёты"),
                        (Tab::Catalogs, "Справочники"),
                    ];
                    if compact {
                        let current = tabs
                            .iter()
                            .find(|(tab, _)| *tab == self.tab)
                            .map(|(_, name)| *name)
                            .unwrap_or("Разделы");
                        egui::ComboBox::from_id_salt("compact_navigation")
                            .width(190.0)
                            .selected_text(current)
                            .show_ui(ui, |ui| {
                                for (tab, label) in tabs {
                                    if ui.selectable_value(&mut self.tab, tab, label).clicked() {
                                        self.filter.clear();
                                    }
                                }
                            });
                    }
                    for (tab, label) in tabs {
                        if compact {
                            continue;
                        }
                        let active = self.tab == tab;
                        let r = tab_button(ui, label, active);
                        if active {
                            ui.painter().hline(
                                r.rect.x_range(),
                                ui.max_rect().bottom() + 9.0,
                                egui::Stroke::new(2.0_f32, BLUE),
                            );
                        }
                        if r.clicked() {
                            self.tab = tab;
                            self.filter.clear();
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let response = tab_button(ui, "Настройки", self.tab == Tab::Settings);
                        if self.tab == Tab::Settings {
                            ui.painter().hline(
                                response.rect.x_range(),
                                ui.max_rect().bottom() + 9.0,
                                egui::Stroke::new(2.0_f32, BLUE),
                            );
                        }
                        if response.clicked() {
                            self.tab = Tab::Settings;
                        }
                    });
                });
            });
    }
    fn toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar")
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                if self.tab == Tab::Reports {
                    let can_export = !self.project.catalogs.teachers.is_empty()
                        && !self.project.catalogs.groups.is_empty();
                    if self
                        .reports
                        .toolbar(ui, &self.project.assignments, can_export)
                    {
                        if let Some(term) = self
                            .reports
                            .term
                            .filter(|&t| self.project.active_term != Some(t))
                        {
                            self.project.switch_term(term);
                            self.reset_week();
                        }
                        self.print_week = true;
                        self.print();
                    }
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    match self.tab {
                        Tab::Catalogs => {
                            let old = self.catalog_kind;
                            section_tabs(
                                ui,
                                &mut self.catalog_kind,
                                &[
                                    "Преподаватели",
                                    "Дисциплины",
                                    "Аудитории",
                                    "Кафедры",
                                    "Группы",
                                    "Учебная нагрузка",
                                ],
                            );
                            if old != self.catalog_kind {
                                self.filter.clear();
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut self.filter)
                                    .hint_text("Поиск…")
                                    .desired_width(174.),
                            );
                            if self.catalog_kind == 5 {
                                self.workload_tools(ui);
                            } else if matches!(self.catalog_kind, 0 | 3)
                                && ui.button("Импорт DOCX").clicked()
                            {
                                self.open_staff_import(ctx);
                            }
                            return;
                        }
                        Tab::Settings => {
                            section_tabs(
                                ui,
                                &mut self.settings_tab,
                                &["Общие", "Расписание", "Данные проекта", "База данных"],
                            );
                            return;
                        }
                        _ => {}
                    }
                    ui.selectable_value(&mut self.day_view, false, "Неделя");
                    ui.selectable_value(&mut self.day_view, true, "День");
                    if let Some(active) = self.project.active_term {
                        let mut selected = active;
                        egui::ComboBox::from_id_salt("schedule_term")
                            .width(185.)
                            .selected_text(crate::terms::label(active))
                            .show_ui(ui, |ui| {
                                for term in self.project.terms() {
                                    ui.selectable_value(
                                        &mut selected,
                                        term,
                                        crate::terms::label(term),
                                    );
                                }
                            });
                        if selected != active {
                            self.project.switch_term(selected);
                            self.reset_week();
                        }
                    }
                    let old = self.group;
                    egui::ComboBox::from_id_salt("group")
                        .width(130.0)
                        .selected_text(
                            self.project
                                .catalogs
                                .groups
                                .get(&self.group)
                                .map(|g| format!("Группа {}", g.code))
                                .unwrap_or_else(|| "Нет групп".into()),
                        )
                        .show_ui(ui, |ui| {
                            for (id, g) in &self.project.catalogs.groups {
                                ui.selectable_value(&mut self.group, *id, &g.code);
                            }
                        });
                    if old != self.group {
                        self.editor = None;
                    }
                    ui.horizontal(|ui| {
                        let minimum = self.minimum_week();
                        if ui
                            .add_enabled(self.week_offset > minimum, egui::Button::new("‹"))
                            .clicked()
                        {
                            self.week_offset -= 1;
                            self.editor = None;
                        }
                        ui.label(RichText::new(self.date_label()).strong());
                        if ui
                            .add_enabled(
                                self.week_offset < self.maximum_week(),
                                egui::Button::new("›"),
                            )
                            .clicked()
                        {
                            self.week_offset += 1;
                            self.editor = None;
                        }
                    });
                    let mut selected_week = self.week();
                    egui::ComboBox::from_id_salt("week_parity")
                        .width(168.0)
                        .selected_text(if selected_week == 1 {
                            "Нечётная неделя"
                        } else {
                            "Чётная неделя"
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut selected_week, 1, "Нечётная неделя");
                            ui.selectable_value(&mut selected_week, 2, "Чётная неделя");
                        });
                    if selected_week != self.week() {
                        self.week_offset = crate::calendar::select_week(
                            self.week_offset,
                            self.minimum_week(),
                            selected_week,
                        );
                        if self.week_offset > self.maximum_week() {
                            self.week_offset -= 2;
                        }
                        self.week_offset = self.week_offset.max(self.minimum_week());
                        self.editor = None;
                    }
                    if self.day_view {
                        egui::ComboBox::from_id_salt("day")
                            .width(110.0)
                            .selected_text(crate::grid::DAYS[usize::from(self.day - 1)])
                            .show_ui(ui, |ui| {
                                for (i, name) in crate::grid::DAYS
                                    .iter()
                                    .take(self.project.settings.weekdays as usize)
                                    .enumerate()
                                {
                                    ui.selectable_value(&mut self.day, i as u8 + 1, *name);
                                }
                            });
                    }
                    let font = egui::TextStyle::Button.resolve(ui.style());
                    let width = [
                        "Экспорт в PDF",
                        "Проверить",
                        "Автосоставление",
                        "Опубликовать",
                    ]
                    .iter()
                    .map(|label| {
                        ui.painter()
                            .layout_no_wrap((*label).to_string(), font.clone(), INK)
                            .size()
                            .x
                            + 2.0 * ui.spacing().button_padding.x
                    })
                    .sum::<f32>()
                        + 3.0 * ui.spacing().item_spacing.x
                        + 4.0;
                    let available =
                        (ui.max_rect().right() - ui.next_widget_position().x - 1.0).max(0.0);
                    let block_width = if available >= width {
                        available
                    } else {
                        (ui.max_rect().width() - 1.0).max(width)
                    };
                    ui.allocate_ui_with_layout(
                        egui::vec2(block_width, 34.0),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(width, 34.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| self.action_buttons(ui),
                            );
                        },
                    );
                });
            });
    }
    fn action_buttons(&mut self, ui: &mut egui::Ui) {
        if ui
            .add_enabled(
                !self.project.catalogs.groups.is_empty(),
                egui::Button::new("Экспорт в PDF"),
            )
            .clicked()
        {
            self.print();
        }
        if ui.button("Проверить").clicked() {
            self.show_validation();
        }
        if ui.button("Автосоставление").clicked() {
            self.start_auto();
        }
        ui.add_enabled(false, egui::Button::new("Опубликовать"))
            .on_hover_text("Недоступно");
    }
    pub fn show_validation(&mut self) {
        let issues = self.project.issues();
        self.modal = Some(if issues.is_empty() {
            "Проверка завершена

Конфликтов нет в обеих типовых неделях. Проверены преподаватели, аудитории, группы, подгруппы, окна, лимиты и формат занятий.".into()
        } else {
            format!(
                "Найдено замечаний: {}

{}",
                issues.len(),
                issues
                    .iter()
                    .map(|i| format!("Неделя {} · {}", i.week.unwrap_or(1), i.message))
                    .collect::<Vec<_>>()
                    .join(
                        "
"
                    )
            )
        });
    }
    fn windows(&mut self, ctx: &egui::Context) {
        if let Some(created) = self.settings_saved {
            if created.elapsed() < std::time::Duration::from_secs(3) {
                egui::Area::new(egui::Id::new("save_toast"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18., -18.))
                    .interactable(false)
                    .show(ctx, |ui| {
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(235, 246, 240))
                            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(154, 203, 178)))
                            .corner_radius(7)
                            .inner_margin(egui::Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("✓  Настройки успешно сохранены")
                                        .strong()
                                        .color(GREEN),
                                );
                            });
                    });
                ctx.request_repaint_after(
                    std::time::Duration::from_secs(3).saturating_sub(created.elapsed()),
                );
            } else {
                self.settings_saved = None;
            }
        }
        if let Some(text) = self.modal.clone() {
            egui::Modal::new(egui::Id::new("info_modal")).show(ctx, |ui| {
                ui.set_max_width(480.0);
                ui.label(text);
                ui.add_space(12.0);
                if primary(ui, "Понятно", 120.0).clicked() {
                    self.modal = None;
                }
            });
        }
        if self.delete {
            egui::Modal::new(egui::Id::new("delete_modal")).show(ctx, |ui| {
                ui.label(
                    "Занятие будет удалено из выбранных типовых недель.
Действие можно отменить сочетанием Ctrl+Z.",
                );
                ui.horizontal(|ui| {
                    if ui.button("Отмена").clicked() {
                        self.delete = false;
                    }
                    if primary(ui, "Удалить", 100.0).clicked() {
                        if let Some(id) = self.editor.as_ref().and_then(|e| e.id) {
                            self.snapshot();
                            self.project.lessons.retain(|l| l.id != id);
                            self.persist();
                        }
                        self.editor = None;
                        self.delete = false;
                    }
                });
            });
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_secs(30));
        if self.last_clock_check.elapsed() >= std::time::Duration::from_secs(30) {
            self.last_clock_check = std::time::Instant::now();
            let today = chrono::Local::now().date_naive();
            if today != self.today {
                let followed_current = self.week_offset
                    == crate::calendar::date_week_offset(self.first_allowed_date());
                self.today = today;
                let minimum = self.minimum_week();
                if followed_current || self.week_offset < minimum {
                    self.reset_week();
                }
                self.editor = None;
            }
        }
        self.database_poll(ctx);
        self.week_offset = self
            .week_offset
            .clamp(self.minimum_week(), self.maximum_week());
        self.day = self.day.clamp(1, self.project.settings.weekdays);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S)) {
            self.persist();
        }
        if !ctx.wants_keyboard_input()
            && !self.workload.dialog_open()
            && self.auto.is_none()
            && self.auto_term.is_none()
        {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Z)) {
                self.history(false, ctx);
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Y)) {
                self.history(true, ctx);
            }
            if self.tab == Tab::Schedule
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete))
                && self.editor.as_ref().is_some_and(|e| e.id.is_some())
            {
                self.delete = true;
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5)) {
            self.show_validation();
        }
        let previous = (
            self.tab,
            self.group,
            self.day,
            self.week_offset,
            self.day_view,
        );
        self.navigation(ctx);
        self.toolbar(ctx);
        if previous
            != (
                self.tab,
                self.group,
                self.day,
                self.week_offset,
                self.day_view,
            )
        {
            self.special_editor = None;
        }
        if self.tab == Tab::Schedule {
            if self.editor.is_some() {
                self.closing_editor = self.editor.clone();
            }
            let open = self.editor.is_some() || self.special_editor.is_some();
            let progress = ctx.animate_bool_with_time(egui::Id::new("editor_slide"), open, 0.24);
            let editor_bounds = ctx.available_rect();
            let wide = ctx.screen_rect().width() >= 1100.0;
            if wide && progress > 0.001 {
                egui::SidePanel::right("editor_space")
                    .resizable(false)
                    .show_separator_line(false)
                    .exact_width(318.0 * progress)
                    .frame(egui::Frame::NONE)
                    .show(ctx, |_| {});
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(BG).inner_margin(14))
                .show(ctx, |ui| {
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.schedule_grid(ui);
                            ui.add_space(20.0);
                            self.remaining(ui);
                        });
                });
            if progress > 0.001 {
                if self.special_editor.is_some() {
                    self.special_panel(ctx, editor_bounds, progress);
                } else {
                    self.editor_panel(ctx, editor_bounds, progress);
                }
            } else {
                self.closing_editor = None;
            }
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(BG).inner_margin(28))
                .show(ctx, |ui| {
                    if matches!(self.tab, Tab::Catalogs | Tab::Reports) {
                        self.other_tab(ui, ctx);
                    } else {
                        egui::ScrollArea::both().show(ui, |ui| self.other_tab(ui, ctx));
                    }
                });
        }
        self.windows(ctx);
        self.print_options(ctx);
        self.staff_import_window(ctx);
        self.workload_windows(ctx);
        self.auto_dialog(ctx);
    }
}
pub fn launch() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1400.0, 900.0])
        .with_maximized(true)
        .with_min_inner_size([720.0, 520.0]);
    if let Some(icon) = crate::branding::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Составитель расписания",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

// Разделы используют ту же строку и подсветку, что переключатель «Неделя / День».
pub(crate) fn section_tabs(ui: &mut egui::Ui, selected: &mut usize, titles: &[&str]) {
    for (index, title) in titles.iter().enumerate() {
        ui.selectable_value(selected, index, *title);
    }
}
