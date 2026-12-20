//! Удалённые объекты мастеров: объекты мастеров, которые активный плагин пометил удалёнными (DELE у ссылки на мастер).
//! Показ в рендере и Cell View, восстановление (запись об удалении убирается из ячейки плагина) и отчёт по всему плагину
use super::grid::{grid, GCell};
use super::r3edit::{rec_cell_key, CellKey, RefSrc};
use super::render::{masters_of, parse_cell, CellInfo, Focus, RefE};
use super::rescleanup::tr;
use super::ui::*;
use eframe::egui::{self, Ui, Vec2};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// удалённый активным плагином объект мастера
#[derive(Clone, Debug)]
pub struct DelRef {
    /// запись ячейки активного плагина, где лежит пометка удаления
    pub rec: usize,
    pub cell: CellKey,
    pub cell_title: String,
    /// мастер (имя файла в нижнем регистре) и номер объекта в нём
    pub owner: String,
    pub num: u32,
    /// ID в записи об удалении
    pub id: String,
    /// ID объекта с этим номером в мастере; None - номера в мастере нет (мастер пересохраняли со сдвигом номеров)
    pub master_id: Option<String>,
}

impl DelRef {
    /// номер в мастере указывает не на тот объект или на пустое место
    pub fn suspicious(&self) -> bool { self.master_id.as_ref().is_none_or(|m| !m.eq_ignore_ascii_case(&self.id)) }
    pub fn note(&self) -> String {
        match &self.master_id {
            None => tr("в мастере нет объекта с таким номером: мастер, видимо, пересохраняли", "the master has no object with this number: it was probably re-saved").to_string(),
            Some(m) if !m.eq_ignore_ascii_case(&self.id) => if super::i18n::is_ru() { format!("в мастере под этим номером «{m}»") } else { format!("the master has «{m}» under this number") },
            _ => String::new(),
        }
    }
}

#[derive(Default)]
pub struct DelWin {
    pub only: Option<CellKey>, pub only_title: String, pub rows: Option<Vec<DelRef>>,
    sel: HashSet<usize>, anchor: Option<usize>, confirm: bool, notice: String,
    /// поиск запущен кнопкой «Сканировать»: дальше список обновляется сам после восстановления и смены отбора
    scanned: bool,
}

fn is_zero(v: Option<&Value>) -> bool {
    v.and_then(Value::as_array).is_none_or(|a| a.iter().all(|x| x.as_f64().unwrap_or(0.0) == 0.0))
}

impl App {
    /// удалённые активным плагином объекты мастеров (во всём плагине или в одной ячейке)
    pub(super) fn deleted_master_refs(&self, only: Option<&CellKey>) -> Vec<DelRef> {
        let Some(a) = self.active else { return vec![] };
        let af = &self.files[a];
        let a_name = af.name().to_lowercase();
        let mut groups: Option<HashMap<CellKey, Vec<(usize, usize)>>> = None;
        let mut out = vec![];
        for ri in 1..af.recs.len() {
            let r = &af.recs[ri];
            if r.hidden || &r.tag != b"CELL" { continue; }
            let Some(key) = rec_cell_key(af, ri) else { continue };
            if only.is_some_and(|k| k != &key) { continue; }
            let mut own: Vec<RefE> = vec![];
            parse_cell(af, a, ri, &masters_of(af), &a_name, &mut own, &mut HashMap::new(), &mut CellInfo::default());
            let dels: Vec<&RefE> = own.iter().filter(|e| e.deleted && e.owner != a_name).collect();
            if dels.is_empty() { continue; }
            let groups = groups.get_or_insert_with(|| self.cell_groups());
            // та же ячейка в более ранних файлах: последняя версия каждого объекта до активного плагина
            let mut earlier: Vec<RefE> = vec![];
            let mut ix: HashMap<(String, u32), usize> = HashMap::new();
            for &(fi, fr) in groups.get(&key).into_iter().flatten() {
                if fi >= a { continue; }
                let f = &self.files[fi];
                parse_cell(f, fi, fr, &masters_of(f), &f.name().to_lowercase(), &mut earlier, &mut ix, &mut CellInfo::default());
            }
            let title = {
                let rec = &af.recs[ri];
                let name = if rec.id.is_empty() { self.cell_title(a, ri) } else { rec.id.clone() };
                if rec.extra.is_empty() { name } else { format!("{name} ({})", rec.extra.split(',').map(str::trim).collect::<Vec<_>>().join(", ")) }
            };
            for e in dels {
                let prev = ix.get(&(e.owner.clone(), e.num)).map(|&i| &earlier[i]);
                // объект уже удалён более ранним файлом: восстанавливать нечего
                if prev.is_some_and(|p| p.deleted) { continue; }
                out.push(DelRef { rec: ri, cell: key.clone(), cell_title: title.clone(), owner: e.owner.clone(), num: e.num,
                    id: e.id.clone(), master_id: prev.map(|p| p.id.clone()) });
            }
        }
        out.sort_by(|x, y| (x.cell_title.to_lowercase(), x.id.to_lowercase(), x.num).cmp(&(y.cell_title.to_lowercase(), y.id.to_lowercase(), y.num)));
        out
    }

    /// вернуть объекты: из ячейки активного плагина убирается пометка удаления (одним шагом отмены).
    /// Заглушка CS с нулевым положением или копия без отличий от мастера убирается целиком, изменённая плагином копия остаётся без пометки
    pub(super) fn restore_deleted(&mut self, items: &[(String, u32, usize)]) -> usize {
        let Some(a) = self.active else { return 0 };
        let mut by_rec: Vec<(usize, Vec<(String, u32)>)> = vec![];
        for (owner, num, rec) in items {
            match by_rec.iter_mut().find(|g| g.0 == *rec) { Some(g) => g.1.push((owner.clone(), *num)), None => by_rec.push((*rec, vec![(owner.clone(), *num)])) }
        }
        let grp = self.new_undo_group();
        let prev_grp = std::mem::replace(&mut self.undo_group, grp);
        let groups = self.cell_groups();
        let mut done = 0;
        let mut delta: Vec<(String, i32)> = vec![];
        for (rec, list) in by_rec {
            if self.files[a].recs.get(rec).is_none_or(|r| r.hidden || &r.tag != b"CELL") { continue; }
            let Ok(mut v) = self.files[a].record_json(rec) else { continue };
            let Some(key) = rec_cell_key(&self.files[a], rec) else { continue };
            let mut refs: Vec<Value> = v.get("references").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut changed = false;
            for (owner, num) in list {
                let Some(want) = self.mast_for(a, &owner) else { continue };
                if want == 0 { continue; }
                let Some(p) = refs.iter().position(|it| it.get("mast_index").and_then(Value::as_u64) == Some(want as u64)
                    && it.get("refr_index").and_then(Value::as_u64) == Some(num as u64) && it.get("deleted").is_some()) else { continue };
                let mut e = refs[p].clone();
                if let Some(o) = e.as_object_mut() { o.remove("deleted"); }
                // версия объекта в мастере (последний более ранний файл, где он есть)
                let mut cache = HashMap::new();
                let master = groups.get(&key).into_iter().flatten().filter(|&&(fi, _)| fi < a).rev()
                    .find_map(|&(fi, fr)| self.r3_item_json(&RefSrc { owner: owner.clone(), num, file: fi, rec: fr }, &mut cache));
                let same = master.as_ref().is_some_and(|m| {
                    let (mut x, mut y) = (m.clone(), e.clone());
                    for z in [&mut x, &mut y] { if let Some(o) = z.as_object_mut() { o.remove("mast_index"); o.remove("deleted"); } }
                    x == y
                });
                let id = master.as_ref().and_then(|m| m.get("id")).or(e.get("id")).and_then(Value::as_str).unwrap_or("").to_lowercase();
                if same || (is_zero(e.get("translation")) && is_zero(e.get("rotation"))) { refs.remove(p); } else { refs[p] = e; }
                if !id.is_empty() { delta.push((id, 1)); }
                changed = true;
                done += 1;
            }
            if !changed { continue; }
            v["references"] = Value::Array(refs);
            if self.edit_commit(a, rec, v).is_none() { done = 0; break; }
        }
        self.undo_group = prev_grp;
        if !delta.is_empty() { self.recount_delta(&delta); self.rows.clear(); }
        self.cell = None; self.cell_e = None;
        if done > 0 {
            if let Some((f, r)) = self.r3.cell { self.r3_load_cell(f, r); }
            if let Some(p) = self.cv_sel { self.load_cv_objects(p); }
            self.log(if super::i18n::is_ru() { format!("Восстановлено объектов мастеров: {done} (Ctrl+Z вернёт удаление)") } else { format!("Master objects restored: {done} (Ctrl+Z deletes them again)") });
        }
        done
    }

    /// восстановить удалённые объекты, выбранные в окне рендера
    pub(super) fn restore_selected_ghosts(&mut self) -> usize {
        let mut items: Vec<(String, u32, usize)> = vec![];
        for &i in &self.r3.sel {
            let Some(s) = self.r3.insts.get(i) else { continue };
            if s.ghost && !items.iter().any(|x| x.0 == s.owner && x.1 == s.num) { items.push((s.owner.clone(), s.num, s.rec)); }
        }
        self.restore_deleted(&items)
    }

    /// запись этой ячейки в активном плагине
    pub(super) fn active_cell_rec(&self, key: &CellKey) -> Option<usize> {
        let a = self.active?;
        let f = &self.files[a];
        (1..f.recs.len()).find(|&r| !f.recs[r].hidden && rec_cell_key(f, r).as_ref() == Some(key))
    }

    pub(super) fn set_show_deleted(&mut self, on: bool) {
        self.r3.show_deleted = on;
        if let Some((f, r)) = self.r3.cell { self.r3_load_cell(f, r); }
        if let Some(p) = self.cv_sel { self.load_cv_objects(p); }
    }

    pub(super) fn open_deleted_report(&mut self, only: Option<(CellKey, String)>) {
        let mut w = DelWin::default();
        if let Some((k, t)) = only { w.only = Some(k); w.only_title = t; }
        // окно одно: повторный вызов заменяет его содержимое (другая ячейка или весь плагин)
        if let Some(d) = self.dlgs.iter_mut().chain(self.pending.iter_mut()).find(|d| d.open && matches!(d.kind, Kind::DeletedRefs(_))) {
            d.kind = Kind::DeletedRefs(Box::new(w));
            let uid = d.uid;
            self.raise_req.push(uid);
            return;
        }
        self.open_tool(Kind::DeletedRefs(Box::new(w)), "Deleted Master Objects…", [900., 640.]);
    }

    pub(super) fn deleted_dialog(&mut self, ui: &mut Ui, w: &mut DelWin) -> bool {
        ui.spacing_mut().item_spacing = egui::vec2(10., 7.);
        ui.spacing_mut().button_padding = egui::vec2(12., 5.);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            ui.heading(tr("Удалённые объекты мастеров", "Deleted Master Objects"));
            ui.label(tr("Объекты мастеров, которые активный плагин пометил удалёнными. «Восстановить» убирает запись об удалении из плагина, остальные его правки остаются.",
                "Master objects that the active plugin marks as deleted. Restore removes the deletion record from the plugin; its other changes stay."));
            ui.weak(tr("Если мастер пересохраняли в TES CS без исправления реф-индексов, номер может указывать на другой объект: такие строки отмечены в последнем столбце.",
                "If the master was re-saved in TES CS without the reference index fix, the number can point to another object: such rows are marked in the last column."));
            let active = self.active;
            match active {
                Some(a) => { ui.label(format!("{} {}", tr("Активный плагин:", "Active plugin:"), self.files[a].name())); }
                None => { ui.colored_label(ui.visuals().error_fg_color, tr("Нет активного плагина.", "No active plugin.")); }
            }
            ui.horizontal_wrapped(|ui| {
                if w.only.is_some() {
                    ui.label(format!("{} {}", tr("Ячейка:", "Cell:"), w.only_title));
                    if ui.button(tr("Весь плагин", "Whole plugin")).clicked() { w.only = None; w.only_title.clear(); w.rows = None; }
                }
                if ui.add_enabled(active.is_some() && !w.confirm, egui::Button::new(if w.scanned { tr("Обновить список", "Refresh List") } else { tr("Сканировать", "Scan") })).clicked() { w.rows = None; w.scanned = true; }
            });
            if w.rows.is_none() && w.scanned && active.is_some() { w.rows = Some(self.deleted_master_refs(w.only.as_ref())); w.sel.clear(); w.anchor = None; }
            if let Some(rows) = &w.rows {
                let bad = rows.iter().filter(|r| r.suspicious()).count();
                ui.label(if super::i18n::is_ru() { format!("Удалённых объектов мастеров: {} · Сомнительных номеров: {bad}", rows.len()) } else { format!("Deleted master objects: {} · Suspicious numbers: {bad}", rows.len()) });
            }
            if !w.notice.is_empty() { ui.label(&w.notice); }
            ui.separator();
            let height = (ui.available_height() - if w.confirm { 120. } else { 52. }).max(70.);
            let mut go: Option<usize> = None;
            let mut restore_rows: Option<Vec<usize>> = None;
            super::widgets::report_panel(ui, |ui| {
                let size = Vec2::new(ui.available_width(), height);
                match &w.rows {
                    Some(rows) if !rows.is_empty() => {
                        let heads = [tr("Ячейка", "Cell"), tr("ID объекта", "Object ID"), tr("Мастер", "Master"), tr("Номер", "Number"), tr("Замечание", "Note")].map(String::from);
                        let sel = w.sel.clone();
                        let warn = ui.visuals().warn_fg_color;
                        let out = grid(ui, egui::Id::new("deleted_refs_grid"), size, &heads, &[200., 200., 140., 70., 260.], rows.len(), 17.0, 20.0, None,
                            &|i| sel.contains(&i),
                            &mut |i, c| {
                                let r = &rows[i];
                                let mut g = GCell::new(match c { 0 => r.cell_title.clone(), 1 => r.id.clone(), 2 => r.owner.clone(), 3 => r.num.to_string(), _ => r.note() });
                                if c == 4 && r.suspicious() { g.color = Some(warn); }
                                g
                            },
                            &mut |ui, i| {
                                if i >= rows.len() { ui.close_menu(); return; }
                                if ui.button(tr("Показать в окне рендера", "Show in Render Window")).clicked() { go = Some(i); ui.close_menu(); }
                                let label = if sel.len() > 1 && sel.contains(&i) { format!("{} ({})", tr("Восстановить выбранные", "Restore selected"), sel.len()) } else { tr("Восстановить", "Restore").to_string() };
                                if ui.button(label).clicked() { restore_rows = Some(if sel.contains(&i) { sel.iter().copied().collect() } else { vec![i] }); ui.close_menu(); }
                            });
                        if let Some(i) = out.click.or(out.drag) {
                            let m = ui.input(|x| x.modifiers);
                            if m.shift { if let Some(a) = w.anchor { w.sel = (a.min(i)..=a.max(i)).collect(); } }
                            else if m.command { if !w.sel.remove(&i) { w.sel.insert(i); } w.anchor = Some(i); }
                            else { w.sel = [i].into(); w.anchor = Some(i); }
                        }
                        if ui.input(|x| x.pointer.secondary_pressed()) { if let Some(i) = out.hover { if !w.sel.contains(&i) { w.sel = [i].into(); w.anchor = Some(i); } } }
                        if let Some(i) = out.dbl { go = Some(i); }
                    }
                    other => {
                        egui::ScrollArea::vertical().id_salt("deleted_refs_empty").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                            ui.label(if other.is_some() { tr("Плагин не удаляет объекты мастеров.", "The plugin deletes no master objects.") } else if active.is_none() { tr("Нет активного плагина.", "No active plugin.") } else { tr("Нажми «Сканировать», чтобы найти удалённые объекты мастеров.", "Click Scan to find deleted master objects.") });
                        });
                    }
                }
            });
            if let Some(r) = go.and_then(|i| w.rows.as_ref().and_then(|rows| rows.get(i)).cloned()) {
                if !self.r3.show_deleted { self.set_show_deleted(true); }
                self.goto_object(&r.cell, Focus::Obj(r.owner.clone(), r.num));
            }
            fn take(w: &mut DelWin, app: &mut App, rows: Vec<usize>) {
                let Some(list) = &w.rows else { return };
                let items: Vec<(String, u32, usize)> = rows.iter().filter_map(|&i| list.get(i)).map(|r| (r.owner.clone(), r.num, r.rec)).collect();
                let n = app.restore_deleted(&items);
                w.rows = None;
                w.notice = if super::i18n::is_ru() { format!("Восстановлено: {n}. Проверь результат и сохрани плагин; Ctrl+Z вернёт удаление.") } else { format!("Restored: {n}. Check the result and save the plugin; Ctrl+Z deletes them again.") };
            }
            if let Some(rows) = restore_rows { take(w, self, rows); }
            ui.separator();
            let total = w.rows.as_ref().map_or(0, |r| r.len());
            if w.confirm {
                ui.strong(format!("{} {total}?", tr("Восстановить все удалённые объекты мастеров в списке:", "Restore all deleted master objects in the list:")));
                ui.label(tr("Записи об удалении убираются из плагина одним шагом: проверь результат и сохрани плагин, Ctrl+Z вернёт удаление.", "Deletion records are removed from the plugin as one step: check the result and save the plugin; Ctrl+Z deletes them again."));
            }
            let mut close = false;
            ui.horizontal_wrapped(|ui| {
                if w.confirm {
                    if ui.button(tr("Да, восстановить", "Yes, restore")).clicked() { w.confirm = false; take(w, self, (0..total).collect()); }
                    if ui.button(tr("Отмена", "Cancel")).clicked() { w.confirm = false; }
                } else {
                    if ui.add_enabled(total > 0, egui::Button::new(tr("Сохранить список TXT", "Save TXT List"))).clicked() {
                        if let Some(rows) = &w.rows {
                            let mut body = format!("MFRCS — {}\n\n", tr("Удалённые объекты мастеров", "Deleted master objects"));
                            for r in rows { body.push_str(&format!("{}\t{}\t{}\t{}\t{}\n", r.cell_title, r.id, r.owner, r.num, r.note())); }
                            let p = exe_dir().join("MFRCS_deleted_master_objects.txt");
                            w.notice = mfrcs::fileio::atomic_write(&p, body.as_bytes(), None).map_or_else(|e| e.to_string(), |_| p.display().to_string());
                        }
                    }
                    if ui.add_enabled(!w.sel.is_empty(), egui::Button::new(format!("{} ({})", tr("Восстановить выбранные", "Restore Selected"), w.sel.len()))).clicked() {
                        let rows = w.sel.iter().copied().collect();
                        take(w, self, rows);
                    }
                    if ui.add_enabled(total > 0, egui::Button::new(tr("Восстановить все…", "Restore All…"))).clicked() { w.confirm = true; }
                    close = ui.button(tr("Закрыть", "Close")).clicked();
                }
            });
            close
        }).inner
    }
}
