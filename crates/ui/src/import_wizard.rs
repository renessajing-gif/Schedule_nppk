//! Предпросмотр приказа с явным выбором сотрудников и соответствий.
use crate::{shell::App, theme::*};
use eframe::egui::{self, RichText};
use schedule_application::staff_import::{self, ReviewRow};
use schedule_domain::catalogs::StaffDocument;
use std::sync::mpsc::{self, Receiver, TryRecvError};
pub struct StaffWizard {
    source: String,
    baseline: String,
    receiver: Option<Receiver<Result<StaffDocument, String>>>,
    document: Option<StaffDocument>,
    rows: Vec<ReviewRow>,
    error: Option<String>,
}
impl StaffWizard {
    pub fn from_document(
        catalogs: &schedule_domain::catalogs::Catalogs,
        source: String,
        document: StaffDocument,
    ) -> Self {
        let rows = staff_import::review(catalogs, &document);
        Self {
            source,
            baseline: serde_json::to_string(catalogs).unwrap_or_default(),
            receiver: None,
            document: Some(document),
            rows,
            error: None,
        }
    }
}
impl App {
    pub fn open_staff_import(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Приказ о составе кафедр", &["docx"])
            .pick_file()
        else {
            return;
        };
        let source = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(schedule_documents::department_docx::read(&path));
            ctx.request_repaint();
        });
        self.staff_import = Some(StaffWizard {
            source,
            baseline: String::new(),
            receiver: Some(rx),
            document: None,
            rows: vec![],
            error: None,
        });
    }
    pub fn staff_import_window(&mut self, ctx: &egui::Context) {
        let Some(mut wizard) = self.staff_import.take() else {
            return;
        };
        if let Some(rx) = &wizard.receiver {
            let result = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("Чтение документа прервано".into())),
            };
            if let Some(result) = result {
                wizard.receiver = None;
                match result {
                    Ok(document) => {
                        wizard = StaffWizard::from_document(
                            &self.project.catalogs,
                            wizard.source.clone(),
                            document,
                        );
                    }
                    Err(e) => wizard.error = Some(e),
                }
            }
        }
        let mut close = false;
        let mut import = false;
        egui::Modal::new(egui::Id::new("staff_import")).show(ctx,|ui|{
   ui.set_width((ctx.screen_rect().width()-70.0).clamp(580.0,1120.0));
   ui.heading("Импорт кафедр и преподавателей");ui.label(&wizard.source);
   if wizard.receiver.is_some(){ui.spinner();ui.label("Чтение документа…");}
   if let Some(document)=&wizard.document {
    let selected=wizard.rows.iter().filter(|r|r.selected).count();let updated=wizard.rows.iter().filter(|r|r.selected && r.target.is_some()).count();
    ui.label(format!("Кафедр: {} · сотрудников в документе: {} · выбрано: {selected} (новых: {}, обновлений: {updated})",document.departments.len(),wizard.rows.len(),selected-updated));
    egui::CollapsingHeader::new("Кафедры").show(ui,|ui|{for name in &document.departments {let existing=self.project.catalogs.departments.values().any(|d|schedule_domain::catalogs::normalized(&d.name)==schedule_domain::catalogs::normalized(name));ui.label(format!("{} — {}",name,if existing{"существующая"}else{"новая"}));}});
    ui.horizontal_wrapped(|ui|{
     if ui.button("Выбрать всех").clicked(){for r in &mut wizard.rows{r.selected=true;}}
     if ui.button("Снять выбор").clicked(){for r in &mut wizard.rows{r.selected=false;}}
    });
    egui::ScrollArea::both().max_height((ctx.screen_rect().height()-300.0).max(140.0)).show(ui,|ui|{
     egui::Grid::new("import_staff_rows").num_columns(5)
                            .max_col_width(280.0).striped(true).spacing([12.0,10.0]).show(ui,|ui|{
      for label in ["Импорт","ФИО / замечания","Кафедра","Должность","Соответствие"]{ui.label(RichText::new(label).strong());}ui.end_row();
      for (i,row) in wizard.rows.iter_mut().enumerate(){
       ui.checkbox(&mut row.selected,"");
       ui.vertical(|ui|{ui.set_width(250.0);ui.add(egui::TextEdit::singleline(&mut row.record.name).id(ui.id().with(("name",i))).desired_width(250.0));for warning in &row.record.warnings{ui.add(egui::Label::new(RichText::new(warning).small().color(egui::Color32::from_rgb(154,94,20))).wrap()).on_hover_text(warning);}});
       ui.vertical(|ui|{ui.set_width(230.0);ui.add(egui::Label::new(&row.record.department).wrap());});
       ui.vertical(|ui|{ui.set_width(200.0);ui.add(egui::Label::new(&row.record.position).wrap());ui.checkbox(&mut row.record.leader,"Руководитель");});
       egui::ComboBox::from_id_salt(("existing_teacher",i)).width(190.0).selected_text(row.target.and_then(|id|self.project.catalogs.teachers.get(&id)).map(String::as_str).unwrap_or("Новая запись")).show_ui(ui,|ui|{
        ui.selectable_value(&mut row.target,None,"Новая запись");
        for (id,name) in &self.project.catalogs.teachers{let full=self.project.catalogs.teacher_details.get(id).map(|d|d.full_name.as_str()).unwrap_or(name);ui.selectable_value(&mut row.target,Some(*id),full);}
       });ui.end_row();
      }
     });
    });
   }
   if let Some(error)=&wizard.error{ui.colored_label(egui::Color32::DARK_RED,error);}
   ui.add_space(10.0);ui.horizontal(|ui|{
    if ui.button("Отмена").clicked(){close=true;}
    ui.add_enabled_ui(wizard.document.is_some() && wizard.receiver.is_none(),|ui|{if primary(ui,"Подтвердить импорт",190.0).clicked(){import=true;}});
   });
  });
        if import
            && serde_json::to_string(&self.project.catalogs)
                .ok()
                .as_deref()
                != Some(wizard.baseline.as_str())
        {
            wizard.error=Some("Справочники изменились во время предпросмотра. Закройте окно и откройте импорт заново.".into());
            import = false;
        }
        if import {
            if let Some(document) = &wizard.document {
                match staff_import::apply(
                    &self.project.catalogs,
                    &document.departments,
                    &wizard.rows,
                ) {
                    Err(e) => wizard.error = Some(e),
                    Ok(catalogs) => {
                        let mut candidate = self.project.clone();
                        candidate.catalogs = catalogs;
                        let issues = candidate.issues();
                        if issues
                            .iter()
                            .any(|i| i.severity == schedule_domain::validation::Severity::Error)
                        {
                            wizard.error=Some("Импорт нарушает связи или ограничения расписания. Данные не изменены.".into());
                        } else if self.save_blocked {
                            wizard.error=Some("Сначала откройте корректный проект или сохраните его отдельную копию".into());
                        } else {
                            match candidate.save(&self.path) {
                                Err(e) => {
                                    wizard.error = Some(format!(
                                        "Не удалось сохранить импорт: {e}. Данные не изменены."
                                    ))
                                }
                                Ok(()) => {
                                    self.snapshot();
                                    self.project = candidate;
                                    self.dirty = false;
                                    self.filter.clear();
                                    self.catalog_kind = 0;
                                    self.modal=Some(format!("Импорт завершён. Выбрано сотрудников: {}. Кафедр в документе: {}.",wizard.rows.iter().filter(|r|r.selected).count(),document.departments.len()));
                                    close = true;
                                }
                            }
                        }
                    }
                }
            }
        }
        if !close {
            self.staff_import = Some(wizard);
        }
    }
}
