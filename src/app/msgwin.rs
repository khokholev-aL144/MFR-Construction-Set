//! Небольшие окна-сообщения: отчёт Search/Replace (как в TES CS) и подтверждение Import Data
use super::dialogs::Lay;
use super::i18n::{is_ru, tl};
use super::ui::*;
use eframe::egui::{self, Ui};
use serde_json::Value;

/// разобранный файл импорта, ждущий подтверждения
pub struct ImpJob { pub label: String, pub plan: mfrcs::csexport::ImportPlan, pub keys: Vec<(String, String)> }

pub struct MsgWin { pub lines: Vec<String>, pub imp: Option<Box<ImpJob>>, pub size: [f32; 2] }

impl MsgWin {
    pub fn info(lines: Vec<String>) -> MsgWin { let h = 130.0 + 22.0 * lines.len().min(14) as f32; MsgWin { lines, imp: None, size: [440.0, h] } }
    pub fn import(job: ImpJob, lines: Vec<String>) -> MsgWin { let h = 130.0 + 22.0 * lines.len().min(16) as f32; MsgWin { lines, imp: Some(Box::new(job)), size: [520.0, h] } }
}

impl App {
    pub fn show_report(&mut self, title: &str, lines: Vec<String>) {
        let m = MsgWin::info(lines);
        let sz = m.size;
        self.open_dlg(title, sz, Kind::Msg(m));
    }

    pub fn msg_dialog(&mut self, ui: &mut Ui, m: &mut MsgWin) -> bool {
        let l = Lay::begin(ui, m.size, 28.0);
        let (w, h) = (m.size[0], m.size[1]);
        l.at(ui, 24.0, 20.0, w - 48.0, h - 100.0, |ui, _| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| { ui.vertical(|ui| { for t in &m.lines { ui.label(t); } }); });
        });
        let mut close = false;
        if m.imp.is_some() {
            if l.btn(ui, w / 2.0 - 130.0, h - 56.0, 120.0, 36.0, if is_ru() { "Импортировать" } else { "Import" }, true) {
                if let Some(job) = m.imp.take() { self.apply_import(*job); }
                close = true;
            }
            if l.btn(ui, w / 2.0 + 10.0, h - 56.0, 120.0, 36.0, tl("Cancel"), true) { close = true; }
        } else if l.btn(ui, w / 2.0 - 60.0, h - 56.0, 120.0, 36.0, tl("OK"), true) { close = true; }
        close
    }

    /// записывает разобранный импорт: сначала правки в активном плагине (на месте), затем копии записей из мастеров, одна группа отмены
    pub fn apply_import(&mut self, job: ImpJob) {
        let Some(a) = self.active_or_new() else { self.log((if super::i18n::is_ru() { "Нет активного файла" } else { "No active file" })); return };
        let grp = self.new_undo_group();
        self.undo_group = grp;
        self.defer_rebuild = true;
        let mut done = 0;
        let mut items: Vec<(&mfrcs::csexport::Change, &(String, String))> = job.plan.changes.iter().zip(job.keys.iter()).collect();
        // сначала записи, которые сейчас выигрывают в активном плагине: они правятся на месте и ничего не сдвигают
        let in_active = |app: &App, k: &(String, String)| app.win.get(k).map_or(false, |&(f, _)| f == a);
        items.sort_by_key(|(_, k)| !in_active(self, k));
        for (c, k) in items {
            let Some(&(wf, wr)) = self.win.get(k) else { continue };
            let prev_topic = self.topic;
            if c.tg == "INFO" {
                // реплика из мастера ляжет под заголовок своей темы
                let f = &self.files[wf];
                let mut p = wr;
                while p > 0 && &f.recs[p].tag != b"DIAL" { p -= 1; }
                if p > 0 { self.topic = Some((wf, p)); }
            }
            if self.edit_commit(wf, wr, c.value.clone()).is_some() { done += 1; }
            self.topic = prev_topic;
        }
        self.defer_rebuild = false;
        self.undo_group = 0;
        self.rebuild_pending = false;
        self.rebuild();
        self.rows.clear();
        self.gen += 1;
        self.status = if is_ru() { format!("Import Data: {} — изменено записей: {done}", job.label) } else { format!("Import Data: {} — records changed: {done}", job.label) };
        let _ = Value::Null;
    }
}
