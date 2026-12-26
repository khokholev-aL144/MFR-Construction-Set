//! Info (Use Report) как в TES CS: где используется объект. Слева сверху - записи, которые на него ссылаются, снизу - ячейки с его копиями
use super::grid::{grid, GCell};
use super::i18n::tl;
use super::r3edit::CellKey;
use super::render::Focus;
use super::ui::*;
use eframe::egui::{self, Ui, Vec2};
use mfrcs::core::*;
use serde_json::Value;
use std::collections::HashMap;

pub struct UseBy { pub tag: String, pub id: String, pub count: u32, pub file: usize, pub rec: usize }
pub struct UseCell { pub name: String, pub grid: String, pub count: u32, pub key: CellKey, pub first: Option<(String, u32)> }

pub struct UseRep { pub tag: [u8; 4], pub id: String, pub by: Vec<UseBy>, pub cells: Vec<UseCell>, pub sel_by: Option<usize>, pub sel_cell: Option<usize> }

pub(super) fn contains_ci(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || hay.len() < needle.len() { return false; }
    let n0 = needle[0];
    for i in 0..=hay.len() - needle.len() {
        if hay[i].to_ascii_lowercase() != n0 { continue; }
        if hay[i..i + needle.len()].iter().zip(needle).all(|(a, b)| a.to_ascii_lowercase() == *b) { return true; }
    }
    false
}

/// сколько раз ID встречается в значениях записи (поля-ссылки верхнего уровня и все вложенные списки: инвентарь, списки уровней, заклинания)
fn count_json(v: &Value, lid: &str, top: bool) -> u32 {
    const REF_KEYS: [&str; 9] = ["script", "enchanting", "race", "class", "faction", "birthsign", "sound", "region", "creature"];
    match v {
        Value::String(s) => if s.eq_ignore_ascii_case(lid) { 1 } else { 0 },
        Value::Array(a) => a.iter().map(|x| count_json(x, lid, false)).sum(),
        Value::Object(o) => o.iter().map(|(k, x)| {
            if top && !matches!(x, Value::Array(_) | Value::Object(_)) { return if REF_KEYS.contains(&k.as_str()) { count_json(x, lid, false) } else { 0 }; }
            count_json(x, lid, false)
        }).sum(),
        _ => 0,
    }
}

/// копия записи без строк уровневого списка или инвентаря, ссылающихся на ID (None, если таких строк нет)
pub(super) fn strip_list_entries(v: &Value, lid: &str) -> Option<Value> {
    let mut out = v.clone();
    let mut changed = false;
    for key in ["items", "creatures", "inventory"] {
        let Some(Value::Array(list)) = out.get_mut(key) else { continue };
        let before = list.len();
        list.retain(|e| !e.as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(lid)))));
        changed |= list.len() != before;
    }
    changed.then_some(out)
}

impl App {
    /// все записи ячеек из всех файлов, сгруппированные по ячейке (в порядке загрузки файлов)
    pub(super) fn cell_groups(&self) -> HashMap<CellKey, Vec<(usize, usize)>> {
        let mut cand: HashMap<CellKey, Vec<(usize, usize)>> = HashMap::new();
        for (fi, file) in self.files.iter().enumerate() {
            for ri in 1..file.recs.len() {
                if file.recs[ri].hidden { continue; }
                if let Some(k) = super::r3edit::rec_cell_key(file, ri) { cand.entry(k).or_default().push((fi, ri)); }
            }
        }
        cand
    }

    /// строит отчёт по записи (f, r): использование в записях и ячейках загруженных файлов
    pub fn build_use_report(&mut self, f: usize, r: usize) -> UseRep {
        let id = self.files[f].recs[r].id.clone();
        // ASCII, как и сравнения ниже: Unicode-нижний регистр не совпал бы с байтами «Меч» в записи
        let lid = id.to_ascii_lowercase();
        let needle = |fi: usize| -> Vec<u8> { self.files[fi].enc.encode(&lid).0.to_vec().to_ascii_lowercase() };
        let needles: Vec<Vec<u8>> = (0..self.files.len()).map(needle).collect();
        let mut by: Vec<UseBy> = vec![];
        for (tag, list) in self.by_type.iter() {
            if matches!(tag, b"CELL" | b"SCPT" | b"INFO" | b"DIAL" | b"LAND" | b"PGRD" | b"TES3") { continue; }
            for &(fi, ri) in list {
                if (fi, ri) == (f, r) { continue; }
                let rec = &self.files[fi].recs[ri];
                if rec.deleted() { continue; }
                if !contains_ci(self.files[fi].raw(ri), &needles[fi]) { continue; }
                let Ok(v) = self.files[fi].record_json(ri) else { continue };
                let c = count_json(&v, &lid, true);
                if c > 0 { by.push(UseBy { tag: String::from_utf8_lossy(&tag[..]).to_string(), id: rec.id.clone(), count: c, file: fi, rec: ri }); }
            }
        }
        by.sort_by(|a, b| (a.tag.as_str(), a.id.to_lowercase()).cmp(&(b.tag.as_str(), b.id.to_lowercase())));
        let cand = self.cell_groups();
        let mut cells: Vec<UseCell> = vec![];
        for (key, recs) in cand {
            if !recs.iter().any(|&(fi, ri)| contains_ci(self.files[fi].raw(ri), &needles[fi])) { continue; }
            let (count, first) = super::render::cell_use(&self.files, &recs, &id);
            if count == 0 { continue; }
            let grid = match &key { CellKey::Int(_) => "Interior".to_string(), CellKey::Ext(g) => g.replace(',', ", ") };
            let name = match &key {
                CellKey::Int(_) => self.cell_display(&key),
                CellKey::Ext(_) => { let d = self.cell_display(&key); d.rsplit_once(" (").map(|x| x.0.to_string()).unwrap_or_default() }
            };
            cells.push(UseCell { name, grid, count, key, first });
        }
        cells.sort_by(|a, b| (a.grid != "Interior", a.name.to_lowercase(), a.grid.clone()).cmp(&(b.grid != "Interior", b.name.to_lowercase(), b.grid.clone())));
        UseRep { tag: self.files[f].recs[r].tag, id, by, cells, sel_by: None, sel_cell: None }
    }

    /// ссылки на ID, которые TES CS после удаления записи считает битыми: размещённые копии в ячейках
    /// и строки уровневых списков и инвентарей. Возвращает (копии в ячейках, записи со списками)
    pub(super) fn dangling_uses(&self, id: &str) -> (Vec<super::r3edit::RefSrc>, Vec<(usize, usize)>) {
        let lid = id.to_ascii_lowercase();
        if lid.is_empty() { return (vec![], vec![]); }
        let needles: Vec<Vec<u8>> = self.files.iter().map(|f| f.enc.encode(&lid).0.to_vec().to_ascii_lowercase()).collect();
        let mut refs = vec![];
        for recs in self.cell_groups().into_values() {
            if !recs.iter().any(|&(fi, ri)| contains_ci(self.files[fi].raw(ri), &needles[fi])) { continue; }
            for (owner, num, file, rec) in super::render::cell_refs(&self.files, &recs, id) {
                refs.push(super::r3edit::RefSrc { owner, num, file, rec });
            }
        }
        let mut lists = vec![];
        for tag in [b"LEVI", b"LEVC", b"CONT", b"NPC_", b"CREA"] {
            for &(fi, ri) in self.by_type.get(tag).map(|v| &v[..]).unwrap_or(&[]) {
                let rec = &self.files[fi].recs[ri];
                if rec.deleted() || rec.id.eq_ignore_ascii_case(id) || !contains_ci(self.files[fi].raw(ri), &needles[fi]) { continue; }
                let Ok(v) = self.files[fi].record_json(ri) else { continue };
                if strip_list_entries(&v, &lid).is_some() { lists.push((fi, ri)); }
            }
        }
        (refs, lists)
    }

    /// убирает найденные dangling_uses: копии из ячеек (своих — вырезает, из мастеров — помечает удалёнными в активном плагине),
    /// строки списков — правкой записи в активном плагине. Всё входит в группу отмены последней правки
    pub(super) fn remove_dangling_uses(&mut self, id: &str) -> (usize, usize) {
        let (refs, lists) = self.dangling_uses(id);
        let lid = id.to_ascii_lowercase();
        // в одну группу с только что сделанным удалением записи: один Ctrl+Z возвращает всё
        let grp = match self.undo.last().map(|u| u.grp) {
            Some(g) if g != 0 => g,
            Some(_) => { let g = self.new_undo_group(); if let Some(u) = self.undo.last_mut() { u.grp = g; } g }
            None => self.new_undo_group(),
        };
        let prev = std::mem::replace(&mut self.undo_group, grp);
        let n_refs = refs.len();
        if !refs.is_empty() { self.r3_commit(refs.into_iter().map(super::r3edit::EOp::Del).collect()); }
        let mut n_lists = 0;
        for (fi, ri) in lists {
            let Ok(v) = self.files[fi].record_json(ri) else { continue };
            if let Some(nv) = strip_list_entries(&v, &lid) { if self.edit_commit(fi, ri, nv).is_some() { n_lists += 1; } }
        }
        self.undo_group = prev;
        (n_refs, n_lists)
    }

    pub fn open_use_report(&mut self, f: usize, r: usize) {
        let rep = self.build_use_report(f, r);
        // отчёт этой записи уже открыт (возможно, под другим окном): обновляется и поднимается он, второй такой же не нужен
        if let Some((uid, old)) = self.dlgs.iter_mut().chain(self.pending.iter_mut()).filter(|d| d.open)
            .find_map(|d| { let uid = d.uid; match &mut d.kind { Kind::Use(u) if u.tag == rep.tag && u.id.eq_ignore_ascii_case(&rep.id) => Some((uid, u)), _ => None } })
        {
            *old = rep;
            self.raise_req.push(uid);
            return;
        }
        let title = format!("Use Report: {}", rep.id);
        self.open_dlg(title, [580.0, 690.0], Kind::Use(rep));
    }

    pub fn use_dialog(&mut self, ui: &mut Ui, u: &mut UseRep) -> bool {
        use super::dialogs::Lay;
        let l = Lay::begin(ui, [580.0, 690.0], 28.0);
        let mut close = false;
        let mut open_rec: Option<(usize, usize)> = None;
        let mut open_cell: Option<(CellKey, Option<(String, u32)>)> = None;
        l.lab(ui, 20.0, 24.0, tl("Used by these objects:"));
        let rc = l.r(20.0, 44.0, 540.0, 262.0);
        let heads: Vec<String> = ["Type", "Object ID", "Ref Count"].iter().map(|s| tl(s).to_string()).collect();
        // у каждого отчёта свои таблицы: клавиши и выбор не переходят в другой открытый отчёт
        let (id_by, id_cells) = (egui::Id::new(("use_by", u.tag, u.id.as_str())), egui::Id::new(("use_cells", u.tag, u.id.as_str())));
        ui.data_mut(|d| { d.insert_temp(id_by.with("hlines"), true); d.insert_temp(id_cells.with("hlines"), true); });
        let sel_by = u.sel_by;
        let out = ui.scope_builder(egui::UiBuilder::new().max_rect(rc), |ui| {
            grid(ui, id_by, Vec2::new(rc.width(), rc.height()), &heads, &[100.0, 300.0, 120.0], u.by.len(), 24.0 * l.r(0.0, 0.0, 1.0, 1.0).height(), 28.0 * l.r(0.0, 0.0, 1.0, 1.0).height(), None,
                &|i| sel_by == Some(i),
                &mut |i, c| { let b = &u.by[i]; GCell::new(match c { 0 => b.tag.clone(), 1 => b.id.clone(), _ => b.count.to_string() }) },
                &mut |_ui, _i| {})
        }).inner;
        l.bevel(ui, rc, false);
        if let Some(i) = out.click { u.sel_by = Some(i); }
        if let Some(i) = out.dbl { open_rec = Some((u.by[i].file, u.by[i].rec)); }
        l.lab(ui, 20.0, 330.0, tl("Used in these Cells:"));
        let rc = l.r(20.0, 350.0, 540.0, 262.0);
        let heads: Vec<String> = ["Cell Name", "Grid", "Ref Count"].iter().map(|s| tl(s).to_string()).collect();
        let sel_cell = u.sel_cell;
        let out = ui.scope_builder(egui::UiBuilder::new().max_rect(rc), |ui| {
            grid(ui, id_cells, Vec2::new(rc.width(), rc.height()), &heads, &[300.0, 120.0, 120.0], u.cells.len(), 24.0 * l.r(0.0, 0.0, 1.0, 1.0).height(), 28.0 * l.r(0.0, 0.0, 1.0, 1.0).height(), None,
                &|i| sel_cell == Some(i),
                &mut |i, c| { let b = &u.cells[i]; GCell::new(match c { 0 => b.name.clone(), 1 => b.grid.clone(), _ => b.count.to_string() }) },
                &mut |_ui, _i| {})
        }).inner;
        l.bevel(ui, rc, false);
        if let Some(i) = out.click { u.sel_cell = Some(i); }
        if let Some(i) = out.dbl { open_cell = Some((u.cells[i].key.clone(), u.cells[i].first.clone())); }
        if l.btn(ui, 220.0, 632.0, 140.0, 42.0, tl("OK"), true) { close = true; }
        if let Some((f, r)) = open_rec { self.open_editor(f, r); }
        if let Some((key, first)) = open_cell {
            match first { Some((ow, n)) => self.goto_object(&key, Focus::Obj(ow, n)), None => {} }
        }
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn click(ctx: &egui::Context, app: &mut App, t: &mut f64, at: egui::Pos2, times: usize) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1800.0, 1000.0));
        let mut frame = |events: Vec<egui::Event>| {
            *t += 0.03;
            let _ = ctx.run(egui::RawInput { time: Some(*t), screen_rect: Some(screen), events, ..Default::default() }, |ctx| app.show_dialogs(ctx));
        };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![]);
        for _ in 0..times {
            for pressed in [true, false] { frame(vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]); }
        }
        frame(vec![]);
        *t += 1.0;
    }

    /// два открытых отчёта: строки обоих выделяются щелчком и открываются двойным щелчком
    #[test]
    fn two_open_reports_both_answer_clicks() {
        let mut app = crate::app::audit_tests::app();
        app.st.sep_windows = false;
        for id in ["ur_a", "ur_b"] {
            app.insert_value(*b"MISC", json!({ "type": "MiscItem", "flags": "", "id": id, "name": "", "script": "", "mesh": "", "icon": "", "data": { "weight": 1.0, "value": 1, "flags": "" } })).unwrap();
            app.insert_value(*b"LEVI", json!({ "type": "LeveledItem", "flags": "", "id": format!("list_{id}"), "leveled_item_flags": "", "chance_none": 0, "items": [[id, 1]] })).unwrap();
        }
        app.rebuild();
        let rec = |app: &App, id: &str| app.win[&("MISC".to_string(), id.to_string())];
        let (a, b) = (rec(&app, "ur_a"), rec(&app, "ur_b"));
        app.open_use_report(a.0, a.1);
        app.open_use_report(b.0, b.1);
        app.open_use_report(a.0, a.1);
        assert_eq!(app.dlgs.len() + app.pending.len(), 2, "повторный вызов поднимает уже открытый отчёт");
        let ctx = egui::Context::default();
        let mut t = 1.0;
        click(&ctx, &mut app, &mut t, egui::pos2(1790.0, 990.0), 1);
        app.dlgs[0].pos = Some(egui::pos2(20.0, 20.0));
        let uids: Vec<u64> = app.dlgs.iter().map(|d| d.uid).collect();
        // первая строка верхней таблицы ищется перебором точек сверху вниз
        for uid in uids {
            app.raise_req.push(uid);
            click(&ctx, &mut app, &mut t, egui::pos2(1790.0, 990.0), 1);
            let sel = |app: &App| app.dlgs.iter().find(|d| d.uid == uid).and_then(|d| match &d.kind { Kind::Use(u) => u.sel_by, _ => None });
            let pos = app.dlgs.iter().find(|d| d.uid == uid).unwrap().pos.unwrap();
            let mut hit = None;
            for y in (60..170).step_by(8) {
                let at = pos + egui::vec2(150.0, y as f32);
                click(&ctx, &mut app, &mut t, at, 1);
                if sel(&app).is_some() { hit = Some(at); break; }
            }
            let at = hit.expect("щелчок выделяет строку отчёта");
            let n = app.dlgs.len();
            click(&ctx, &mut app, &mut t, at, 2);
            let form = app.dlgs.iter().chain(&app.pending).position(|d| matches!(d.kind, Kind::Rec(_))).expect("двойной щелчок открывает список");
            assert_eq!(app.dlgs.len() + app.pending.len(), n + 1);
            if form < app.dlgs.len() { app.dlgs.remove(form); } else { app.pending.clear(); }
        }
    }

    /// звук существа и фракция открываются в своём окне-списке на нужной записи, а не пустой формой
    #[test]
    fn records_edited_in_list_windows_open_there() {
        use crate::app::lists::LK;
        let mut app = crate::app::audit_tests::app();
        app.st.sep_windows = false;
        for i in ["a", "b"] { app.insert_value(*b"SNDG", json!({ "type": "SoundGen", "flags": "", "id": format!("cr000{i}"), "sound_gen_type": "Moan", "creature": "", "sound": "" })).unwrap(); }
        app.rebuild();
        let at = app.win[&("SNDG".to_string(), "cr000b".to_string())];
        app.open_editor(at.0, at.1);
        let (ctx, mut t) = (egui::Context::default(), 1.0);
        click(&ctx, &mut app, &mut t, egui::pos2(1790.0, 990.0), 1);
        let open: Vec<_> = app.dlgs.iter().chain(&app.pending).map(|d| match &d.kind { Kind::Sel(s) => (s.lk == LK::SoundGen, s.sel), _ => (false, None) }).collect();
        assert_eq!(open, [(true, Some(at))]);
    }
}
