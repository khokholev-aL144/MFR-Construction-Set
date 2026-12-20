//! Перенос объекта в другую ячейку с сохранением рефа (номера FRMR): запись объекта уходит из одной ячейки и появляется в другой с тем же номером
use super::i18n::is_ru;
use super::r3edit::{rec_cell_key, EOp, RefSrc};
use super::ui::App;
use super::widgets as w;
use eframe::egui::{self, Vec2};

pub struct MoveReq { pub src: RefSrc, pub id: String, pub filter: String, pub pick: Option<(usize, usize)>, pub cells: Vec<(usize, usize, String, String)> }

impl App {
    /// предупреждение при включении переноса объектов в Preferences
    pub fn move_warn_ui(&mut self, ctx: &egui::Context) {
        if !self.move_warn { return; }
        let ru = is_ru();
        let title = if ru { "Перенос объектов между ячейками" } else { "Moving objects between cells" };
        let sep = self.st.sep_windows;
        super::ui::top_win(ctx, sep, "move_warn", title, egui::Window::new(title).id(egui::Id::new("move_warn")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]), 460.0, None, None, |ui| {
            ui.set_max_width(460.0);
            ui.label(if ru { "Объект переносится с тем же номером рефа, но сохранения это не спасает. Сейв запоминает объект в той ячейке, где игрок его оставил, а после загрузки плагин создаёт его ещё раз в новой ячейке. В итоге объект окажется в двух местах (в старой ячейке из сейва и в новой из плагина). Для новой игры проблем нет. Включить функцию?" } else { "The object keeps its ref number, but this does not make saves safe. A save remembers the object in the cell where the player left it, and after loading the plugin creates it again in the new cell. As a result the object appears in two places (the old cell from the save and the new one from the plugin). New games are not affected. Enable the feature?" });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if w::mbtn(ui, if ru { "Да, я всё понял, включить" } else { "Yes, I understand, enable" }).clicked() { self.st.move_cells = true; self.st.save(); self.move_warn = false; }
                if w::mbtn(ui, if ru { "Нет, не включать" } else { "No, keep it off" }).clicked() { self.move_warn = false; }
            });
        });
    }

    pub fn start_move(&mut self, src: RefSrc, id: String) {
        // список ячеек сортируется один раз при открытии окна, а не в каждом кадре
        let from = self.r3_cell_key_of(&src);
        let cells = self.cell_list().into_iter().filter(|&(f, r)| rec_cell_key(&self.files[f], r) != from).map(|(f, r)| {
            let rec = &self.files[f].recs[r];
            let name = if rec.id.is_empty() { self.cell_title(f, r) } else { rec.id.clone() };
            let label = if rec.extra.is_empty() { name } else { format!("{} ({})", name, rec.extra.replace(',', ", ")) };
            let low = label.to_lowercase();
            (f, r, label, low)
        }).collect();
        self.move_req = Some(MoveReq { src, id, filter: String::new(), pick: None, cells });
    }

    /// окно выбора ячейки назначения
    pub fn move_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.move_req.take() else { return };
        let ru = is_ru();
        let mut done = false;
        let mut go: Option<(usize, usize)> = None;
        let title = if ru { "Перенести в ячейку" } else { "Move to Cell" };
        let sep = self.st.sep_windows;
        let mut o = true;
        super::ui::top_win(ctx, sep, "move_to_cell", title, egui::Window::new(title).id(egui::Id::new("move_to_cell")).collapsible(false).resizable(true).default_size([420.0, 480.0]).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]), 420.0, Some(Vec2::new(440.0, 500.0)), Some(&mut o), |ui| {
            ui.label(if ru { format!("Объект «{}» переносится с тем же рефом.", m.id) } else { format!("Object «{}» is moved keeping its ref.", m.id) });
            ui.add_space(4.0);
            ui.horizontal(|ui| { ui.label(if ru { "Фильтр:" } else { "Filter:" }); w::edit(ui, &mut m.filter, 260.0); });
            ui.add_space(4.0);
            let flt = m.filter.to_lowercase();
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(340.0).show(ui, |ui| {
                for (f, r, label, low) in &m.cells {
                    if !flt.is_empty() && !low.contains(&flt) { continue; }
                    if ui.selectable_label(m.pick == Some((*f, *r)), label).clicked() { m.pick = Some((*f, *r)); }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if w::mbtn_en(ui, m.pick.is_some(), if ru { "Перенести" } else { "Move" }).clicked() { go = m.pick; done = true; }
                if w::mbtn(ui, super::i18n::tl("Cancel")).clicked() { done = true; }
            });
            let _ = Vec2::ZERO;
        });
        if !o { done = true; }
        if let Some((f, r)) = go {
            if let Some(key) = rec_cell_key(&self.files[f], r) {
                self.r3_commit(vec![EOp::Move(m.src.clone(), key)]);
                self.cv_gen = u64::MAX;
                self.gen += 1;
                self.log(if ru { format!("Объект «{}» перенесён, реф сохранён", m.id) } else { format!("Object «{}» moved, the ref is kept", m.id) });
            }
        }
        if !done { self.move_req = Some(m); }
    }
}

impl App {
    /// отладка (MFRCS_OPENTOOL=move): переносит первый свой объект первой внутренней ячейки во вторую внутреннюю и сохраняет плагин
    pub fn move_selftest(&mut self) {
        let Some(a) = self.active else { return };
        let owner = self.files[a].name();
        let cells: Vec<usize> = (1..self.files[a].recs.len()).filter(|&r| rec_cell_key(&self.files[a], r).map_or(false, |k| matches!(k, super::r3edit::CellKey::Int(_)))).collect();
        for &r in &cells {
            let Ok(v) = self.files[a].record_json(r) else { continue };
            let Some(it) = v.get("references").and_then(|x| x.as_array()).and_then(|x| x.iter().find(|i| i.get("mast_index").and_then(|m| m.as_u64()) == Some(0))) else { continue };
            let num = it.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let Some(&t) = cells.iter().find(|&&c| c != r) else { return };
            let Some(key) = rec_cell_key(&self.files[a], t) else { return };
            eprintln!("MOVETEST move {owner}#{num} from rec {r} to rec {t}");
            self.r3_commit(vec![EOp::Move(RefSrc { owner: owner.clone(), num, file: a, rec: r }, key)]);
            let chk = |s: &App, rr: usize| s.files[a].record_json(rr).ok().and_then(|v| v.get("references").and_then(|x| x.as_array()).map(|x| x.iter().any(|i| i.get("mast_index").and_then(|m| m.as_u64()) == Some(0) && i.get("refr_index").and_then(|n| n.as_u64()) == Some(num as u64)))).unwrap_or(false);
            eprintln!("MOVETEST src_has={} dst_has={}", chk(self, r), chk(self, t));
            self.do_save(None);
            return;
        }
    }
}
