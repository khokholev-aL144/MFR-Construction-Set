//! Edit -> Find / Find Next / Find Prev как в TES CS: окно Find Object, показ первого найденного объекта в окне рендера и обход всех копий по ячейкам
use super::i18n::{is_ru, tl};
use super::r3edit::CellKey;
use super::render::Focus;
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Ui};
use std::collections::BTreeSet;

/// найденные копии объекта; idx - показанная сейчас, settled - объект уже стал выбранным в рендере (до этого сброс по выбору не работает)
pub struct FindSt { pub id: String, pub hits: Vec<(CellKey, String, u32)>, pub idx: usize, pub settled: bool }

const PLACEABLE: [&[u8; 4]; 18] = [b"STAT", b"ACTI", b"ALCH", b"APPA", b"ARMO", b"BOOK", b"CLOT", b"CONT", b"CREA", b"DOOR", b"INGR", b"LIGH", b"LOCK", b"MISC", b"NPC_", b"PROB", b"REPA", b"WEAP"];

impl App {
    /// ID объектов, которые можно положить в ячейку, содержащие строку q (без учета регистра)
    fn find_ids(&self, q: &str) -> Vec<String> {
        let lq = q.to_lowercase();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut out: Vec<String> = vec![];
        for f in &self.files {
            for r in f.recs.iter().skip(1) {
                if r.hidden || !PLACEABLE.iter().any(|t| **t == r.tag) { continue; }
                let l = r.id.to_lowercase();
                if (lq.is_empty() || l.contains(&lq)) && seen.insert(l) { out.push(r.id.clone()); }
            }
        }
        out.sort_by_key(|s| s.to_lowercase());
        out
    }

    /// все копии объектов с этим ID (точное совпадение, а если такого ID нет, то ID, содержащие строку)
    fn find_collect(&self, text: &str) -> Vec<(CellKey, String, u32)> {
        let t = text.trim();
        let all = self.find_ids(t);
        let ids: Vec<String> = match all.iter().find(|s| s.eq_ignore_ascii_case(t)) { Some(s) => vec![s.clone()], None => all };
        self.find_placed_ids(&ids, false)
    }

    pub(super) fn first_placed_id(&self, id: &str) -> Option<(CellKey, String, u32)> {
        self.find_placed_ids(&[id.to_string()], true).pop()
    }

    fn find_placed_ids(&self, ids: &[String], first_only: bool) -> Vec<(CellKey, String, u32)> {
        let mut groups: Vec<_> = self.cell_groups().into_iter().collect();
        groups.sort_by_key(|(k, _)| match k { CellKey::Int(n) => (1, n.clone()), CellKey::Ext(g) => { let mut it = g.split(','); let (x, y): (i32, i32) = (it.next().and_then(|v| v.parse().ok()).unwrap_or(0), it.next().and_then(|v| v.parse().ok()).unwrap_or(0)); (0, format!("{:+06}{:+06}", x, y)) } });
        let mut hits = vec![];
        for (key, recs) in groups {
            if recs.last().is_some_and(|&(f, r)| self.files[f].recs[r].deleted()) { continue; }
            for id in ids {
                let lid = id.to_ascii_lowercase();
                let needle = |fi: usize| self.files[fi].enc.encode(&lid).0.to_vec().to_ascii_lowercase();
                if !recs.iter().any(|&(fi, ri)| super::usereport::contains_ci(self.files[fi].raw(ri), &needle(fi))) { continue; }
                for (ow, n, _, _) in super::render::cell_refs(&self.files, &recs, id) { hits.push((key.clone(), ow, n)); if first_only { return hits; } }
            }
        }
        hits
    }

    fn find_show(&mut self) {
        let Some(fs) = self.find.as_mut() else { return };
        if fs.hits.is_empty() { return; }
        fs.settled = false;
        let (key, ow, n) = fs.hits[fs.idx].clone();
        let (i, m) = (fs.idx + 1, fs.hits.len());
        self.status = if is_ru() { format!("Найдено: {i} из {m}") } else { format!("Found: {i} of {m}") };
        self.goto_object(&key, Focus::Obj(ow, n));
    }

    pub fn find_run(&mut self, text: &str) -> bool {
        let hits = self.find_collect(text);
        if hits.is_empty() {
            self.find = None;
            self.status = if is_ru() { format!("Объект «{}» не найден ни в одной ячейке", text.trim()) } else { format!("Object \"{}\" is not placed in any cell", text.trim()) };
            return false;
        }
        self.find = Some(FindSt { id: text.trim().to_string(), hits, idx: 0, settled: false });
        self.find_show();
        true
    }

    /// F3 (forward) / F2 (backward): следующая или предыдущая копия, по кругу
    pub fn find_step(&mut self, forward: bool) {
        let Some(fs) = self.find.as_mut() else { return };
        let n = fs.hits.len();
        if n == 0 { return; }
        fs.idx = if forward { (fs.idx + 1) % n } else { (fs.idx + n - 1) % n };
        self.find_show();
    }

    /// выбор другого объекта в рендере сбрасывает поиск (Find Next и Find Prev гаснут)
    pub fn find_track(&mut self) {
        let Some(fs) = self.find.as_mut() else { return };
        let (_, ow, n) = &fs.hits[fs.idx];
        let on = self.r3.sel.iter().any(|&i| self.r3.insts.get(i).map_or(false, |s| &s.owner == ow && s.num == *n));
        if on { fs.settled = true; } else if fs.settled { self.find = None; }
    }

    pub fn find_dialog(&mut self, ui: &mut Ui, t: &mut String) -> bool {
        let mut go = false;
        let mut cancel = false;
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(tl("Search for"));
            let bw = 26.0;
            let ew = (ui.available_width() - bw - 18.0).max(80.0);
            let r = ui.add(egui::TextEdit::singleline(t).desired_width(ew).id(egui::Id::new("find_obj_text")));
            if !ui.memory(|m| m.has_focus(r.id)) && ui.data(|d| d.get_temp::<bool>(egui::Id::new("find_focus_done"))).is_none() { r.request_focus(); ui.data_mut(|d| d.insert_temp(egui::Id::new("find_focus_done"), true)); }
            let pid = egui::Id::new("find_obj_popup");
            let b = ui.add_sized([bw, r.rect.height()], egui::Button::new(""));
            { let c = b.rect.center(); let col = ui.visuals().text_color(); ui.painter().add(egui::Shape::convex_polygon(vec![egui::pos2(c.x - 4.5, c.y - 2.5), egui::pos2(c.x + 4.5, c.y - 2.5), egui::pos2(c.x, c.y + 3.5)], col, egui::Stroke::NONE)); }
            if b.clicked() { ui.memory_mut(|m| m.toggle_popup(pid)); }
            let mut wr = b.clone(); wr.rect = r.rect.union(b.rect);
            egui::popup_below_widget(ui, pid, &wr, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                ui.set_min_width(ew + bw);
                let list = self.find_ids(t);
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for id in list.iter().take(400) { if ui.selectable_label(false, id).clicked() { *t = id.clone(); ui.memory_mut(|m| m.close_popup()); } }
                    if list.is_empty() { ui.weak(if is_ru() { "Нет таких ID" } else { "No such IDs" }); }
                });
            });
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { go = true; }
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 190.0).max(0.0));
            if w::mbtn(ui, tl("OK")).clicked() { go = true; }
            if w::mbtn(ui, tl("Cancel")).clicked() { cancel = true; }
        });
        if go && !t.trim().is_empty() {
            ui.data_mut(|d| d.remove::<bool>(egui::Id::new("find_focus_done")));
            let q = t.clone();
            return self.find_run(&q);
        }
        if cancel { ui.data_mut(|d| d.remove::<bool>(egui::Id::new("find_focus_done"))); }
        cancel
    }
}
