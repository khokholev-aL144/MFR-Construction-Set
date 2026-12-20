//! окна Interior Cell и Exterior Cell: список слева (наш), форма свойств как в TES CS, справа объекты ячейки
use super::dialogs::Lay;
use super::editor;
use super::i18n::tl;
use super::r3edit::rec_cell_key;
use super::render::{masters_of, Focus};
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, TextEdit, Ui, UiBuilder, Vec2};
use mfrcs::core::*;
use serde_json::{json, Value};

const FH: f32 = 30.0;

/// число 0..255 со стрелками вверх и вниз, как поле со счётчиком в CS
pub(super) fn spin(ui: &mut Ui, l: &Lay, v: &mut Value, p: &str, x: f32, yc: f32, wd: f32, enabled: bool) -> bool {
    let mut ch = false;
    l.at(ui, x, yc - FH / 2.0, wd, FH, |ui, rw| {
        ui.add_enabled_ui(enabled, |ui| {
            let aw = 18.0f32.min(rw * 0.35);
            if w::num(ui, v, p, rw - aw - 1.0) { ch = true; }
            let h = ui.spacing().interact_size.y;
            let (rc, _) = ui.allocate_exact_size(Vec2::new(aw, h), Sense::hover());
            for (k, up) in [(0, true), (1, false)] {
                let half = Rect::from_min_size(egui::pos2(rc.min.x, rc.min.y + k as f32 * h / 2.0), Vec2::new(aw, h / 2.0));
                let r = ui.interact(half, ui.id().with(("spin", p, k)), Sense::click());
                let dark = ui.visuals().dark_mode;
                ui.painter().rect_filled(half, 0.0, if dark { Color32::from_gray(55) } else { Color32::from_gray(225) });
                w::bevel(ui.painter(), half, !r.is_pointer_button_down_on(), dark);
                let c = half.center();
                let col = if ui.is_enabled() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
                let pts = if up { vec![c + egui::vec2(-2.5, 1.0), c + egui::vec2(2.5, 1.0), c + egui::vec2(0.0, -1.5)] } else { vec![c + egui::vec2(-2.5, -1.0), c + egui::vec2(2.5, -1.0), c + egui::vec2(0.0, 1.5)] };
                ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
                if r.clicked() { let n = (w::gi(v, p) + if up { 1 } else { -1 }).clamp(0, 255); w::set(v, p, json!(n)); ch = true; }
            }
        });
    });
    if ch { let n = w::gi(v, p).clamp(0, 255); w::set(v, p, json!(n)); }
    ch
}

fn color_of(v: &Value, p: &str) -> Color32 { Color32::from_rgb(w::gi(v, &format!("{p}/0")) as u8, w::gi(v, &format!("{p}/1")) as u8, w::gi(v, &format!("{p}/2")) as u8) }

/// R/G/B со счётчиками, образец цвета и кнопка Select Color
pub(super) fn rgb_block(ui: &mut Ui, l: &Lay, v: &mut Value, p: &str, xl: f32, ys: [f32; 3], xs: f32, prev: (f32, f32, f32, f32), sel: (f32, f32, f32, f32), enabled: bool, salt: &str) -> bool {
    let mut ch = false;
    for (i, name) in ["R", "G", "B"].iter().enumerate() {
        l.lab(ui, xl, ys[i], name);
        ch |= spin(ui, l, v, &format!("{p}/{i}"), xs, ys[i], 75.0, enabled);
    }
    let rc = l.r(prev.0, prev.1, prev.2, prev.3);
    ui.painter().rect_filled(rc, 0.0, if enabled { color_of(v, p) } else { ui.visuals().extreme_bg_color.gamma_multiply(0.6) });
    l.bevel(ui, rc, false);
    let pid = egui::Id::new(("cellcol", salt));
    if l.btn(ui, sel.0, sel.1, sel.2, sel.3, tl("Select Color"), enabled) { ui.data_mut(|d| { let o = d.get_temp::<bool>(pid).unwrap_or(false); d.insert_temp(pid, !o); }); }
    if ui.data(|d| d.get_temp::<bool>(pid)).unwrap_or(false) {
        let pos = l.r(sel.0, sel.1 + sel.3, 1.0, 1.0).min;
        let mut c = color_of(v, p);
        let area = egui::Area::new(pid.with("area")).order(egui::Order::Foreground).fixed_pos(pos).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| { if egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque) { ch = true; } });
        });
        if ch { w::set(v, &format!("{p}/0"), json!(c.r())); w::set(v, &format!("{p}/1"), json!(c.g())); w::set(v, &format!("{p}/2"), json!(c.b())); }
        if ui.input(|i| i.pointer.any_pressed()) && !area.response.rect.contains(ui.input(|i| i.pointer.interact_pos()).unwrap_or_default()) && !l.r(sel.0, sel.1, sel.2, sel.3).contains(ui.input(|i| i.pointer.interact_pos()).unwrap_or_default()) {
            ui.data_mut(|d| d.insert_temp(pid, false));
        }
    }
    ch
}

/// флажок-заголовок на линии рамки: линия под ним прерывается, как у групп CS
fn title_cb(ui: &mut Ui, l: &Lay, x: f32, yc: f32, wd: f32, label: &str, v: &mut bool) {
    let bg = l.r(x - 4.0, yc - FH / 2.0 + 5.0, wd, FH - 10.0);
    ui.painter().rect_filled(bg, 0.0, ui.visuals().panel_fill);
    l.at(ui, x, yc - FH / 2.0 + 2.0, wd, FH, |ui, _| { w::cbox(ui, v, label); });
}

/// ячейка таблицы фиксированной ширины: текст обрезается по границе, а не раздвигает соседние столбцы
fn fixed_label(ui: &mut Ui, wd: f32, h: f32, sel: bool, text: &str) -> egui::Response {
    let (rc, resp) = ui.allocate_exact_size(Vec2::new(wd, h), Sense::click());
    if sel { ui.painter().rect_filled(rc, 2.0, ui.visuals().selection.bg_fill.linear_multiply(0.5)); }
    else if resp.hovered() { ui.painter().rect_filled(rc, 2.0, ui.visuals().widgets.hovered.weak_bg_fill); }
    let col = ui.visuals().text_color();
    ui.painter().with_clip_rect(rc).text(egui::pos2(rc.min.x + 4.0, rc.center().y), Align2::LEFT_CENTER, text, egui::TextStyle::Body.resolve(ui.style()), col);
    resp
}

fn ensure_atmo(v: &mut Value) {
    if v.get("atmosphere_data").map_or(true, |x| x.is_null()) {
        v["atmosphere_data"] = json!({"ambient_color": [0, 0, 0, 0], "sunlight_color": [0, 0, 0, 0], "fog_color": [0, 0, 0, 0], "fog_density": 1.0});
    }
}

fn cell_title(rec: &Rec) -> String {
    if rec.extra.is_empty() { rec.id.clone() } else {
        let xy = rec.extra.split(',').map(|s| s.trim()).collect::<Vec<_>>().join(", ");
        if rec.id.is_empty() { format!("({xy})") } else { format!("{} - ({xy})", rec.id) }
    }
}

impl App {
    /// открывает Interior Cell или Exterior Cell по типу ячейки (внутренняя ячейка не имеет координат)
    pub fn open_cell_window(&mut self, f: usize, r: usize) {
        let ext = !self.files[f].recs[r].extra.is_empty();
        let prev = self.cell.take();
        self.open_cell(f, r);
        let new = self.cell.take();
        if ext { self.cell_e = new; self.cell = prev; } else { self.cell = new; }
        if self.files[f].recs[r].extra.is_empty() { self.open_tool(Kind::CellI, "Interior Cell", [1600.0, 780.0]); }
        else { self.open_tool(Kind::CellE, "Exterior Cell", [1600.0, 700.0]); }
    }

    /// ячейки нужного типа (интерьеры или экстерьеры)
    fn cells_of(&self, ext: bool) -> Vec<(usize, usize)> {
        self.cell_list().into_iter().filter(|&(f, r)| self.files[f].recs[r].extra.is_empty() != ext).collect()
    }

    fn new_interior_cell(&mut self, name: String) -> Option<(usize, usize)> {
        let v = json!({"type": "Cell", "flags": "", "name": name, "data": {"flags": "IS_INTERIOR", "grid": [0, 0]}, "water_height": 0.0,
            "atmosphere_data": {"ambient_color": [0, 0, 0, 0], "sunlight_color": [0, 0, 0, 0], "fog_color": [0, 0, 0, 0], "fog_density": 1.0}, "references": []});
        match self.insert_value(*b"CELL", v) { Ok(loc) => Some(loc), Err(e) => { self.log((if super::i18n::is_ru() { format!("Не удалось создать ячейку: {e}") } else { format!("Failed to create the cell: {e}") })); None } }
    }

    /// интерьер, который добавляет активный плагин (его нет ни в одном другом загруженном файле): номер записи
    /// в активном плагине. Локации мастеров удалять нельзя
    pub(super) fn own_cell(&self, f: usize, r: usize) -> Option<usize> {
        let a = self.active?;
        let rec = self.files.get(f)?.recs.get(r)?;
        if &rec.tag != b"CELL" || !rec.extra.is_empty() || rec.hidden || f != a { return None; }
        if self.dup_keys.contains(&key_of(rec)) { return None; }
        Some(r)
    }

    /// удалить локацию активного плагина целиком (с её сеткой путей) одним шагом отмены
    pub(super) fn delete_own_cell(&mut self, f: usize, r: usize) -> bool {
        let Some(r) = self.own_cell(f, r) else { return false };
        let a = f;
        let name = self.files[a].recs[r].id.clone();
        let mut recs = vec![r];
        recs.extend(self.files[a].recs.iter().enumerate().skip(1).filter(|(_, x)| !x.hidden && &x.tag == b"PGRD" && x.extra.is_empty() && x.id.eq_ignore_ascii_case(&name)).map(|(i, _)| i));
        // двери этого плагина, ведущие сюда (остаются как есть, о них сообщается)
        let low = name.to_lowercase();
        let doors: usize = (1..self.files[a].recs.len()).filter(|&i| i != r && !self.files[a].recs[i].hidden && &self.files[a].recs[i].tag == b"CELL")
            .filter_map(|i| self.files[a].record_json(i).ok())
            .map(|v| v["references"].as_array().map_or(0, |refs| refs.iter().filter(|x| x["destination"]["cell"].as_str().is_some_and(|c| c.to_lowercase() == low)).count())).sum();
        let grp = self.new_undo_group();
        let prev = std::mem::replace(&mut self.undo_group, grp);
        for &ri in &recs { self.push_undo(a, ri); self.files[a].recs[ri].hidden = true; }
        self.undo_group = prev;
        if self.r3.cell == Some((a, r)) { self.r3.cell = None; self.r3.edit = None; self.r3.sel.clear(); self.r3.reset_scene(); }
        if self.cv_sel == Some((a, r)) { self.cv_sel = None; self.cv_objs.clear(); }
        self.cv_gen = u64::MAX;
        self.rebuild(); self.recount_refs(); self.rows.clear(); self.close_rec_dlgs(); self.cell = None; self.cell_e = None;
        self.dl_refresh_all();
        let ru = super::i18n::is_ru();
        let mut msg = if ru { format!("Локация «{name}» удалена (Ctrl+Z вернёт)") } else { format!("Cell \"{name}\" deleted (Ctrl+Z restores)") };
        if doors > 0 { msg += &if ru { format!(". Дверей, ведущих сюда: {doors} — они не изменены") } else { format!(". Doors leading here: {doors}; they are left as they are") }; }
        self.log(msg);
        true
    }

    pub fn cell_window(&mut self, ui: &mut Ui, ext: bool) -> bool {
        let mut close = false;
        // у Interior Cell и Exterior Cell своя редактируемая ячейка, иначе при двух открытых формах они переключают её друг у друга
        if ext { std::mem::swap(&mut self.cell, &mut self.cell_e); }
        let list = self.cells_of(ext);
        let cur_ok = self.cell.as_ref().map_or(false, |c| self.files.get(c.file).and_then(|f| f.recs.get(c.rec)).map_or(false, |r| r.extra.is_empty() != ext));
        if !cur_ok {
            if let Some(&(f, r)) = list.first() { if self.cell.as_ref().map_or(true, |c| !c.dirty) { self.open_cell(f, r); } }
        }
        let full = ui.available_rect_before_wrap();
        let lw = 290.0;
        let base_h: f32 = if ext { 480.0 } else { 850.0 };
        // форма ячейки такого размера, при котором шрифт формы читаем; справа список объектов забирает все остальное место
        let kmin = super::dialogs::lay_kmin(FH);
        let form_w: f32 = 672.0 * kmin;
        let form_h = (base_h * kmin).min(full.height());
        let left = Rect::from_min_size(full.min, Vec2::new(lw, full.height()));
        let form_rc = Rect::from_min_size(egui::pos2(left.max.x + 14.0, full.min.y + 4.0), Vec2::new(form_w, form_h));
        let obj_rc = Rect::from_min_max(egui::pos2(form_rc.max.x + 14.0, full.min.y), full.max);
        ui.allocate_rect(full, Sense::hover());

        // --- список ячеек слева ---
        let mut pick: Option<(usize, usize)> = None;
        {
            let mut lu = ui.new_child(UiBuilder::new().max_rect(left).layout(egui::Layout::top_down(egui::Align::LEFT)));
            lu.set_clip_rect(left.intersect(ui.clip_rect()));
            let lu = &mut lu;
            lu.add_space(4.0);
            lu.label(if ext { tl("Cells: exterior") } else { tl("Cells: interior") });
            lu.add_space(2.0);
            w::sunken(lu, TextEdit::singleline(&mut self.cell_filter).hint_text(tl("filter by name or X,Y")).desired_width(lw - 16.0).vertical_align(egui::Align::Center).min_size(Vec2::new(0.0, lu.spacing().interact_size.y)));
            lu.add_space(4.0);
            let filter_id = egui::Id::new(("cell_form_modified", ext));
            let mut only_modified = lu.data(|data| data.get_temp::<bool>(filter_id)).unwrap_or(false);
            if lu.add(egui::Button::new(tl("Show modified only")).selected(only_modified)).clicked() {
                only_modified = !only_modified;
                lu.data_mut(|data| data.insert_temp(filter_id, only_modified));
            }
            lu.add_space(8.0);
            let flt = self.cell_filter.to_lowercase();
            let rows: Vec<_> = list.iter().copied().filter(|&(f, r)| {
                let rec = &self.files[f].recs[r];
                (!only_modified || Some(f) == self.active)
                    && (flt.is_empty() || rec.id.to_lowercase().contains(&flt) || rec.extra.contains(&flt))
            }).collect();
            // список как в CS: белое поле с утопленной рамкой, выбранная строка синяя во всю ширину
            let area = Rect::from_min_max(egui::pos2(left.min.x + 2.0, lu.cursor().min.y), egui::pos2(left.max.x - 4.0, left.max.y - 4.0));
            let dark = lu.visuals().dark_mode;
            lu.painter().rect_filled(area, 0.0, if dark { Color32::from_gray(28) } else { Color32::WHITE });
            let mut bui = lu.new_child(UiBuilder::new().max_rect(area.shrink(2.0)).layout(egui::Layout::top_down(egui::Align::LEFT)));
            bui.set_clip_rect(area.shrink(1.0).intersect(lu.clip_rect()));
            bui.visuals_mut().extreme_bg_color = if dark { Color32::from_gray(45) } else { Color32::from_gray(226) };
            bui.spacing_mut().scroll.foreground_color = true;
            bui.spacing_mut().item_spacing = Vec2::ZERO;
            let rh = 21.0;
            let font = egui::TextStyle::Body.resolve(bui.style());
            egui::ScrollArea::vertical().id_salt(("cellsl", ext)).auto_shrink([false, false]).max_height(area.height() - 4.0).show_rows(&mut bui, rh, rows.len(), |ui, range| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for i in range {
                    let (f, r) = rows[i];
                    let rec = &self.files[f].recs[r];
                    let name = if rec.extra.is_empty() { rec.id.clone() } else if rec.id.is_empty() { format!("[{}]", rec.extra) } else { format!("{} [{}]", rec.id, rec.extra) };
                    let sel = self.cell.as_ref().map(|c| (c.file, c.rec)) == Some((f, r));
                    let (mark, col) = state_mark(&self.files[f], rec, false);
                    let (rc, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rh), Sense::click());
                    if sel { ui.painter().rect_filled(rc, 0.0, ui.visuals().selection.bg_fill); }
                    let tc = if sel { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
                    let p = ui.painter().with_clip_rect(rc);
                    if !mark.is_empty() { p.text(egui::pos2(rc.min.x + 3.0, rc.center().y), Align2::LEFT_CENTER, mark, font.clone(), if sel { tc } else { col }); }
                    p.text(egui::pos2(rc.min.x + 16.0, rc.center().y), Align2::LEFT_CENTER, name, font.clone(), tc);
                    if resp.clicked() { pick = Some((f, r)); }
                }
            });
            w::bevel(lu.painter(), area, false, dark);
        }

        let mut ce = self.cell.take();
        let mut apply = false;
        let mut reload = false;
        let mut new_cell = false;
        let mut del_cell: Option<(usize, usize)> = None;
        let mut ok = false;
        if let Some(c) = ce.as_mut().filter(|_| cur_ok) {
            // --- форма свойств как в TES CS ---
            let mut fu = ui.new_child(UiBuilder::new().max_rect(form_rc).layout(egui::Layout::top_down(egui::Align::LEFT)));
            fu.set_clip_rect(form_rc.intersect(ui.clip_rect()));
            let fu = &mut fu;
            let l = Lay::begin(fu, [672.0, base_h], FH);
            // предел уменьшения окна: список ячеек, форма и узкая полоса списка объектов (а не вся нынешняя ширина окна)
            super::dialogs::LAY_NEED.with(|c| c.set(Some((full.size(), Vec2::new(lw + 14.0 + form_w + 14.0 + 440.0, (form_h + 8.0).min(base_h * kmin + 8.0))))));
            let v = &mut c.value;
            let y0 = if ext { 62.0 } else { 56.0 };
            // y в координатах скриншота CS минус шапка окна
            let yy = |y: f32| y - if ext { 50.0 } else { 50.0 };
            let _ = y0;
            l.lab(fu, 26.0, yy(84.0), tl("Cell Description:"));
            // ID (имя) ячейки правится здесь: выбор ячейки идёт из списка слева
            c.dirty |= l.ed(fu, v, "/name", 26.0, yy(125.0), 624.0, 255);
            let hf = |flags: &str, f: &str| w::has_flag(flags, f);
            let flags = w::gs(v, "/data/flags");
            if !ext {
                if l.btn(fu, 26.0, yy(158.0), 130.0, 38.0, tl("New"), self.active.is_some() || !self.files.is_empty()) { new_cell = true; }
                // удалить можно только локацию, которую добавил активный плагин
                if l.btn(fu, 170.0, yy(158.0), 130.0, 38.0, tl("Delete"), self.own_cell(c.file, c.rec).is_some()) { del_cell = Some((c.file, c.rec)); }
                // Ambient / Sunlight / Fog
                ensure_atmo(v);
                l.group(fu, 18.0, yy(220.0), 300.0, 198.0, tl("Ambient"));
                c.dirty |= rgb_block(fu, &l, v, "/atmosphere_data/ambient_color", 44.0, [yy(258.0), yy(304.0), yy(357.0)], 68.0, (185.0, yy(240.0), 82.0, 64.0), (158.0, yy(332.0), 140.0, 40.0), true, "amb");
                l.group(fu, 357.0, yy(220.0), 270.0, 198.0, tl("Sunlight"));
                c.dirty |= rgb_block(fu, &l, v, "/atmosphere_data/sunlight_color", 380.0, [yy(258.0), yy(304.0), yy(357.0)], 398.0, (515.0, yy(240.0), 82.0, 64.0), (488.0, yy(332.0), 140.0, 40.0), true, "sun");
                l.group(fu, 18.0, yy(424.0), 300.0, 234.0, tl("Fog"));
                c.dirty |= rgb_block(fu, &l, v, "/atmosphere_data/fog_color", 44.0, [yy(463.0), yy(508.0), yy(555.0)], 68.0, (185.0, yy(446.0), 82.0, 64.0), (158.0, yy(532.0), 140.0, 40.0), true, "fog");
                l.lab(fu, 90.0, yy(615.0) - 46.0 + 46.0, tl("Density"));
                let mut dens = w::gf(v, "/atmosphere_data/fog_density");
                l.at(fu, 167.0, yy(594.0), 75.0, 38.0, |ui, rw| { let mut s = format!("{:.2}", dens); if w::edit(ui, &mut s, rw).changed() { if let Ok(x) = s.trim().replace(',', ".").parse::<f64>() { dens = x; } } });
                if (dens - w::gf(v, "/atmosphere_data/fog_density")).abs() > 1e-9 { w::set(v, "/atmosphere_data/fog_density", json!(dens as f32 as f64)); c.dirty = true; }
                // вода и сон
                let mut water = hf(&flags, "HAS_WATER");
                let mut nf = flags.clone();
                l.at(fu, 368.0, yy(472.0) - FH / 2.0, 130.0, FH, |ui, _| { w::cbox(ui, &mut water, tl("Has Water")); });
                if water != hf(&flags, "HAS_WATER") { nf = w::with_flag(&nf, "HAS_WATER", water); if water && v.get("water_height").map_or(true, |x| x.is_null()) { v["water_height"] = json!(0.0); } }
                l.lab(fu, 398.0, yy(505.0), tl("Water height:"));
                if water { l.at(fu, 524.0, yy(490.0), 94.0, 36.0, |ui, rw| { c.dirty |= w::num(ui, v, "/water_height", rw); }); } else { l.blank(fu, 524.0, yy(508.0), 94.0); }
                let mut ill = hf(&flags, "RESTING_IS_ILLEGAL");
                l.at(fu, 368.0, yy(584.0) - FH / 2.0, 260.0, FH, |ui, _| { w::cbox(ui, &mut ill, tl("Illegal To Sleep Here")); });
                if ill != hf(&flags, "RESTING_IS_ILLEGAL") { nf = w::with_flag(&nf, "RESTING_IS_ILLEGAL", ill); }
                // Behave Like Exterior + регион
                l.group(fu, 18.0, yy(715.0), 634.0, 84.0, "");
                let mut bhv = hf(&flags, "BEHAVES_LIKE_EXTERIOR");
                title_cb(fu, &l, 40.0, yy(715.0), 230.0, tl("Behave Like Exterior"), &mut bhv);
                if bhv != hf(&flags, "BEHAVES_LIKE_EXTERIOR") { nf = w::with_flag(&nf, "BEHAVES_LIKE_EXTERIOR", bhv); }
                l.lab(fu, 58.0, yy(759.0), tl("Region (Weather Type):"));
                let regs = self.ids(&[b"REGN"]);
                if bhv {
                    if !v.get("region").map_or(false, |x| x.is_string()) { v["region"] = json!(""); }
                    c.dirty |= l.idc(fu, v, "/region", &regs, 278.0, yy(759.0), 330.0);
                } else { l.blank(fu, 278.0, yy(759.0), 330.0); }
                if nf != flags { w::set(v, "/data/flags", json!(nf)); c.dirty = true; }
                if l.btn(fu, 106.0, yy(835.0), 130.0, 40.0, tl("Apply"), c.dirty) { apply = true; }
                if l.btn(fu, 271.0, yy(835.0), 130.0, 40.0, tl("Revert"), c.dirty) { reload = true; }
                if l.btn(fu, 436.0, yy(835.0), 130.0, 40.0, tl("OK"), true) { ok = true; apply = c.dirty; }
            } else {
                l.lab(fu, 35.0, yy(214.0) - 32.0, tl("Region (Weather Type):"));
                let regs = self.ids(&[b"REGN"]);
                c.dirty |= l.idc(fu, v, "/region", &regs, 35.0, yy(250.0) - 32.0, 291.0);
                let mut nf = flags.clone();
                let mut ill = hf(&flags, "RESTING_IS_ILLEGAL");
                l.at(fu, 68.0, yy(325.0) - 32.0 - FH / 2.0, 260.0, FH, |ui, _| { w::cbox(ui, &mut ill, tl("Illegal To Sleep Here")); });
                if ill != hf(&flags, "RESTING_IS_ILLEGAL") { nf = w::with_flag(&nf, "RESTING_IS_ILLEGAL", ill); }
                if nf != flags { w::set(v, "/data/flags", json!(nf)); c.dirty = true; }
                // Map Color
                l.group(fu, 360.0, yy(186.0) - 32.0, 292.0, 196.0, "");
                let has_map = v.get("map_color").map_or(false, |x| !x.is_null());
                let mut on = has_map;
                title_cb(fu, &l, 372.0, yy(186.0) - 32.0, 120.0, tl("Map Color"), &mut on);
                if on != has_map { if on { v["map_color"] = json!([0, 0, 0, 0]); } else { v.as_object_mut().map(|o| o.remove("map_color")); } c.dirty = true; }
                if on { c.dirty |= rgb_block(fu, &l, v, "/map_color", 386.0, [yy(233.0) - 32.0, yy(280.0) - 32.0, yy(330.0) - 32.0], 405.0, (525.0, yy(215.0) - 32.0, 80.0, 62.0), (490.0, yy(305.0) - 32.0, 145.0, 40.0), true, "map"); }
                else {
                    // без цвета на карте: тот же блок R/G/B, но недоступный (как в CS)
                    let mut tmp = json!({"map_color": [0, 0, 0, 0]});
                    rgb_block(fu, &l, &mut tmp, "/map_color", 386.0, [yy(233.0) - 32.0, yy(280.0) - 32.0, yy(330.0) - 32.0], 405.0, (525.0, yy(215.0) - 32.0, 80.0, 62.0), (490.0, yy(305.0) - 32.0, 145.0, 40.0), false, "map_off");
                }
                if l.btn(fu, 106.0, yy(383.0) - 32.0 + 56.0, 130.0, 38.0, tl("Apply"), c.dirty) { apply = true; }
                if l.btn(fu, 271.0, yy(383.0) - 32.0 + 56.0, 130.0, 38.0, tl("Revert"), c.dirty) { reload = true; }
                if l.btn(fu, 436.0, yy(383.0) - 32.0 + 56.0, 130.0, 38.0, tl("OK"), true) { ok = true; apply = c.dirty; }
            }
            // --- объекты ячейки ---
            let mut ou = ui.new_child(UiBuilder::new().max_rect(obj_rc).layout(egui::Layout::top_down(egui::Align::LEFT)));
            ou.set_clip_rect(obj_rc.intersect(ui.clip_rect()));
            let ui2 = &mut ou;
            self.cell_objects(ui2, c, form_w * 0.93);
        } else {
            // пустое окно (плагин не загружен или ячеек нет) открывается того же компактного размера, что и с формой
            super::dialogs::LAY_NEED.with(|c| c.set(Some((full.size(), Vec2::new(lw + 14.0 + form_w + 14.0 + 440.0, (form_h + 8.0).min(base_h * kmin + 8.0))))));
            let mut ou = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(form_rc.min, full.max)).layout(egui::Layout::top_down(egui::Align::LEFT)));
            ou.label(if list.is_empty() { tl("No cells of this type.") } else { tl("Select a cell on the left.") });
        }
        if apply {
            if let Some(c) = ce.as_mut() {
                let (f, r, v) = (c.file, c.rec, c.value.clone());
                if let Some((nf, nr)) = self.edit_commit(f, r, v) {
                    c.file = nf; c.rec = nr; c.dirty = false;
                    if let Ok(nv) = self.files[nf].record_json(nr) { c.value = nv; }
                    self.status = tl("Cell changed (written to the file on save)").into();
                }
            }
        }
        // Esc: закрывает окно, но не отнимает неприменённые правки молча
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new("dlg_is_top"))).unwrap_or(true) && !ui.memory(|m| m.any_popup_open());
        if esc {
            if ce.as_ref().map_or(false, |c| c.dirty) { self.status = tl("Unapplied changes: press Apply or Revert, then Esc").into(); } else { close = true; }
        }
        if ok && !ce.as_ref().map_or(false, |c| c.dirty) { close = true; }
        self.cell = ce;
        if reload { if let Some(c) = self.cell.as_ref().map(|c| (c.file, c.rec)) { self.cell = None; self.open_cell(c.0, c.1); } }
        if let Some((f, r)) = del_cell { self.delete_own_cell(f, r); }
        let nk = egui::Id::new("new_cell_name");
        if new_cell { ui.data_mut(|d| d.insert_temp(nk, String::new())); }
        if let Some(mut nm) = ui.data(|d| d.get_temp::<String>(nk)) {
            let mut keep = true;
            let dup = self.win.contains_key(&("CELL".to_string(), nm.to_lowercase()));
            egui::Window::new(tl("New Interior Cell")).id(egui::Id::new("new_cell_win")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                ui.label(tl("Cell ID:"));
                let r = ui.add(TextEdit::singleline(&mut nm).desired_width(320.0).hint_text(tl("Name of the new cell")));
                if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
                if dup { ui.colored_label(w::RED, tl("A cell with this name already exists")); }
                let can = !nm.trim().is_empty() && !dup;
                ui.horizontal(|ui| {
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (w::button_sz(ui, Some([110.0, 28.0]), can, tl("Create")).clicked() || (enter && can)) {
                        if let Some((f, r)) = self.new_interior_cell(nm.trim().to_string()) { self.open_cell(f, r); }
                        keep = false;
                    }
                    if w::button_sz(ui, Some([110.0, 28.0]), true, tl("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) { keep = false; }
                });
            });
            if keep { ui.data_mut(|d| d.insert_temp(nk, nm)); } else { ui.data_mut(|d| d.remove::<String>(nk)); }
        }
        else if let Some((f, r)) = pick { if self.cell.as_ref().map_or(true, |c| !c.dirty || (c.file, c.rec) == (f, r)) { self.open_cell(f, r); } else { self.status = tl("Unapplied changes: press Apply or Revert").into(); } }
        if ext { std::mem::swap(&mut self.cell, &mut self.cell_e); }
        close
    }

    /// таблица объектов ячейки: выровненные столбцы, меню «Коп.»: копия объекта или координаты для скрипта
    fn cell_objects(&mut self, ui: &mut Ui, ce: &mut CellEdit, fw: f32) {
        let refs = ce.value.get_mut("references").map(|r| r.take());
        let mut refs: Vec<Value> = match refs { Some(Value::Array(a)) => a, _ => vec![] };
        ui.add_space(4.0);
        ui.label(format!("{} {}", tl("Objects:"), refs.len()));
        ui.add_space(2.0);
        w::sunken(ui, TextEdit::singleline(&mut ce.filter).hint_text(tl("Filter by object ID")).desired_width(fw).vertical_align(egui::Align::Center).min_size(Vec2::new(0.0, ui.spacing().interact_size.y)));
        ui.add_space(8.0);
        let flt = ce.filter.to_lowercase();
        let mut idxs: Vec<usize> = (0..refs.len()).filter(|&i| flt.is_empty() || refs[i].get("id").and_then(|x| x.as_str()).map(|s| s.to_lowercase().contains(&flt)).unwrap_or(false)).collect();
        // сортировка списка: по Ref или по ID, повторный щелчок меняет направление
        let interior = w::gs(&ce.value, "/data/flags").contains("IS_INTERIOR");
        let sort_id = egui::Id::new(("refs_sort", interior));
        let mut sort: Option<(u8, bool)> = ui.data(|d| d.get_temp(sort_id)).flatten();
        if let Some((col, asc)) = sort {
            let refkey = |r: &Value| (r.get("mast_index").and_then(|x| x.as_u64()).unwrap_or(0), r.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0));
            let idkey = |r: &Value| r.get("id").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
            if col == 0 { idxs.sort_by_key(|&i| refkey(&refs[i])); } else { idxs.sort_by(|&a, &b| idkey(&refs[a]).cmp(&idkey(&refs[b])).then(refkey(&refs[a]).cmp(&refkey(&refs[b])))); }
            if !asc { idxs.reverse(); }
        }
        let mut show_ref = None;
        let mut del: Option<usize> = None;
        let mut dup: Option<usize> = None;
        let sel_key = egui::Id::new(("ref_sel", interior));
        let mut selected: Option<usize> = ui.data(|d| d.get_temp(sel_key));
        let cell_name = w::gs(&ce.value, "/name");
        let rh = 26.0;
        let (c_ref, c_num, c_rot, c_btn, c_del, gap) = (70.0f32, 72.0f32, 60.0f32, 74.0f32, 28.0f32, 3.0f32);
        let fixed = c_ref + c_num * 3.0 + c_rot * 2.0 + c_btn + c_del + gap * 9.0 + 16.0;
        let c_id = (ui.available_width() - fixed).clamp(120.0, 340.0);
        let cols = [c_ref, c_id, c_num, c_num, c_num, c_rot, c_rot, c_btn + c_del + gap];
        let total: f32 = cols.iter().sum::<f32>() + gap * 8.0 + 16.0;
        let dark = ui.visuals().dark_mode;
        let font = egui::TextStyle::Body.resolve(ui.style());
        // шапка как в списках CS: выпуклые ячейки
        let (hrc, _) = ui.allocate_exact_size(Vec2::new(total, 22.0), Sense::hover());
        let mut x = hrc.min.x;
        for (k, t) in ["Ref", "ID", "X", "Y", "Z", "Rot", "Scale", ""].into_iter().enumerate() {
            let rc = Rect::from_min_size(egui::pos2(x, hrc.min.y), Vec2::new(if k == 7 { hrc.max.x - x } else { cols[k] + gap }, 22.0));
            x = rc.max.x;
            let resp = ui.interact(rc, ui.id().with(("refs_head", k)), if k <= 1 { Sense::click() } else { Sense::hover() });
            ui.painter().rect_filled(rc, 0.0, ui.visuals().widgets.inactive.bg_fill);
            w::bevel(ui.painter(), rc, !resp.is_pointer_button_down_on(), dark);
            let col = ui.visuals().text_color();
            ui.painter().with_clip_rect(rc).text(egui::pos2(rc.min.x + 5.0, rc.center().y), Align2::LEFT_CENTER, tl(t), font.clone(), col);
            if k > 1 { continue; }
            if let Some((_, asc)) = sort.filter(|s| s.0 as usize == k) {
                let c = egui::pos2(rc.max.x - 10.0, rc.center().y);
                let pts = if asc { vec![c + egui::vec2(-4.0, 2.5), c + egui::vec2(4.0, 2.5), c + egui::vec2(0.0, -2.5)] } else { vec![c + egui::vec2(-4.0, -2.5), c + egui::vec2(4.0, -2.5), c + egui::vec2(0.0, 2.5)] };
                ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
            }
            if resp.on_hover_text(tl("Click to sort")).clicked() { sort = Some(match sort { Some((c, a)) if c as usize == k => (c, !a), _ => (k as u8, true) }); ui.data_mut(|d| d.insert_temp(sort_id, sort)); }
        }
        // строки в белом поле с утопленной рамкой
        let h = (ui.available_height() - 24.0 - if selected.is_some() { 226.0 } else { 0.0 }).max(150.0);
        let body = Rect::from_min_size(ui.cursor().min, Vec2::new(total, h));
        ui.painter().rect_filled(body, 0.0, if dark { Color32::from_gray(28) } else { Color32::WHITE });
        let mut bui = ui.new_child(UiBuilder::new().max_rect(body.shrink(2.0)).layout(egui::Layout::top_down(egui::Align::LEFT)));
        bui.set_clip_rect(body.shrink(1.0).intersect(ui.clip_rect()));
        bui.visuals_mut().extreme_bg_color = if dark { Color32::from_gray(40) } else { Color32::WHITE };
        bui.spacing_mut().scroll.foreground_color = true;
        bui.spacing_mut().item_spacing = Vec2::new(gap, 2.0);
        // число в утопленном поле; правка применяется при каждом изменении текста
        fn fedit(ui: &mut Ui, id: egui::Id, val: &mut f64, wd: f32, h: f32, dec: usize, suffix: &str) -> bool {
            let focused = ui.memory(|m| m.has_focus(id));
            let shown = { let s = format!("{:.*}", dec, *val); let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }; format!("{s}{suffix}") };
            let mut buf: String = if focused { ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| shown.trim_end_matches(suffix).to_string()) } else { shown };
            let r = ui.allocate_ui(Vec2::new(wd, h), |ui| w::sunken(ui, TextEdit::singleline(&mut buf).id(id).desired_width(wd - 10.0).horizontal_align(egui::Align::RIGHT).vertical_align(egui::Align::Center).min_size(Vec2::new(0.0, h - 4.0)))).inner;
            let mut ch = false;
            if r.changed() { if let Ok(f) = buf.trim().trim_end_matches(suffix).replace(',', ".").parse::<f64>() { *val = f; ch = true; } }
            if r.has_focus() { ui.data_mut(|d| d.insert_temp(id, buf)); } else if r.lost_focus() { ui.data_mut(|d| d.remove::<String>(id)); }
            ch
        }
        egui::ScrollArea::vertical().id_salt(("refs_scroll", interior)).max_height(h - 4.0).auto_shrink([false, false]).show_rows(&mut bui, rh + 2.0, idxs.len(), |ui, range| {
            for k in range {
                let i = idxs[k];
                let item = &mut refs[i];
                ui.horizontal(|ui| {
                    let num = item.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0);
                    let mi = item.get("mast_index").and_then(|x| x.as_u64()).unwrap_or(0);
                    if fixed_label(ui, c_ref, rh, selected == Some(i), &format!("{mi}:{num}")).clicked() { selected = Some(i); }
                    let id = item.get("id").and_then(|x| x.as_str()).unwrap_or("");
                    let label = fixed_label(ui, c_id, rh, selected == Some(i), id)
                        .on_hover_text(tl("Double-click to show in Render Window"));
                    if label.clicked() { selected = Some(i); }
                    if label.double_clicked() && num != 0 && item.get("deleted").is_none() {
                        show_ref = Some((mi as usize, num as u32));
                    }
                    let tr: Vec<f64> = item.get("translation").and_then(|x| x.as_array()).map(|a| a.iter().map(|n| n.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
                    for axis in 0..3 {
                        let mut f = tr.get(axis).copied().unwrap_or(0.0);
                        if fedit(ui, egui::Id::new(("refpos", interior, i, axis)), &mut f, c_num, rh, 2, "") {
                            if let (Some(Value::Array(t)), Some(nn)) = (item.get_mut("translation"), serde_json::Number::from_f64(f)) { if axis < t.len() { t[axis] = Value::Number(nn); ce.dirty = true; } }
                        }
                    }
                    let mut rz = item.get("rotation").and_then(|x| x.get(2)).and_then(|x| x.as_f64()).unwrap_or(0.0).to_degrees();
                    if fedit(ui, egui::Id::new(("refrot", interior, i)), &mut rz, c_rot, rh, 1, "°") {
                        if let (Some(Value::Array(t)), Some(nn)) = (item.get_mut("rotation"), serde_json::Number::from_f64(rz.to_radians())) { if t.len() > 2 { t[2] = Value::Number(nn); ce.dirty = true; } }
                    }
                    let mut sc = item.get("scale").and_then(|x| x.as_f64()).unwrap_or(1.0);
                    if fedit(ui, egui::Id::new(("refsc", interior, i)), &mut sc, c_rot, rh, 2, "") {
                        if let (Some(o), Some(nn)) = (item.as_object_mut(), serde_json::Number::from_f64(sc)) { o.insert("scale".into(), Value::Number(nn)); ce.dirty = true; }
                    }
                    let fmt = |x: f64| { let s = format!("{:.2}", x); s.trim_end_matches('0').trim_end_matches('.').to_string() };
                    let br = w::button_sz(ui, Some([c_btn, rh]), true, tl("Copy..."));
                    let pid = ui.id().with(("refcopy", i));
                    if br.clicked() { ui.memory_mut(|m| m.toggle_popup(pid)); }
                    egui::popup::popup_below_widget(ui, pid, &br, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                        ui.set_min_width(220.0);
                        if ui.button(tl("Duplicate object")).clicked() { dup = Some(i); }
                        let (x, y, z) = (tr.first().copied().unwrap_or(0.0), tr.get(1).copied().unwrap_or(0.0), tr.get(2).copied().unwrap_or(0.0));
                        if ui.button(tl("Copy position for script")).clicked() {
                            let line = if interior || !cell_name.is_empty() { format!("PositionCell {}, {}, {}, {}, \"{}\"", fmt(x), fmt(y), fmt(z), fmt(rz), cell_name) } else { format!("Position {}, {}, {}, {}", fmt(x), fmt(y), fmt(z), fmt(rz)) };
                            ui.ctx().copy_text(line);
                        }
                        if ui.button(tl("Copy X, Y, Z")).clicked() { ui.ctx().copy_text(format!("{}, {}, {}", fmt(x), fmt(y), fmt(z))); }
                    });
                    if w::button_sz(ui, Some([c_del, rh]), true, "✖").on_hover_text(tl("Delete object")).clicked() { del = Some(i); }
                });
            }
        });
        w::bevel(ui.painter(), body, false, dark);
        ui.allocate_rect(body, Sense::hover());
        ui.data_mut(|d| d.insert_temp(sel_key, selected));
        if let Some(i) = selected.filter(|&i| i < refs.len()) {
            ui.separator();
            egui::ScrollArea::vertical().id_salt(("ref_detail", interior)).max_height(200.0).show(ui, |ui| {
                ui.label(RichText::new(format!("{} #{i}", tl("Object properties"))).strong());
                if editor::value_ui(ui, &mut refs[i], ".references", "Cell", &self.vocab, 1) { ce.dirty = true; }
            });
        }
        if let Some(i) = dup {
            if let Some(n) = self.next_ref() {
                let mut c = refs[i].clone();
                if let Some(o) = c.as_object_mut() { o.insert("refr_index".into(), n.into()); o.insert("mast_index".into(), 0.into()); }
                refs.insert(i + 1, c);
                ce.dirty = true;
            }
        }
        if let Some(i) = del { refs.remove(i); ce.dirty = true; ui.data_mut(|d| d.insert_temp::<Option<usize>>(sel_key, None)); }
        if let Some(o) = ce.value.as_object_mut() { o.insert("references".into(), Value::Array(refs)); }
        if let Some((master, number)) = show_ref {
            self.show_cell_reference(ui.ctx(), ce, master, number);
        }
    }

    fn show_cell_reference(&mut self, ctx: &egui::Context, cell: &CellEdit, master: usize, number: u32) {
        let file = &self.files[cell.file];
        let Some(key) = rec_cell_key(file, cell.rec) else { return };
        let owner = if master == 0 {
            file.name().to_lowercase()
        } else {
            let Some(owner) = masters_of(file).into_iter().nth(master - 1) else { return };
            owner
        };
        self.goto_object(&key, Focus::Obj(owner, number));
        self.focus_render_window(ctx);
    }

    pub(super) fn focus_render_window(&self, ctx: &egui::Context) {
        if self.st.sep_windows {
            let render = egui::ViewportId::from_hash_of(("mfrcs_main", 1usize, self.layout_gen));
            ctx.send_viewport_cmd_to(render, egui::ViewportCommand::Focus);
            ctx.request_repaint_of(render);
        } else {
            let render = super::mainwin::desktop_window_id(ctx, 1, self.layout_gen);
            ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, render));
        }
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires the installed Doors of Oblivion ESP"]
fn cell_reference_uses_the_clicked_instance_even_when_ids_repeat() {
    let mut app = super::audit_tests::app();
    app.files = vec![PluginFile::open("../../../Data Files/EDIT_The Doors of Oblivion 1.4_RUS.esp", Some("windows-1251")).unwrap()];
    app.active = Some(0);
    app.st.sep_windows = false;
    app.rebuild();
    let (_, record) = app.cell_list().into_iter().find(|&(f, r)| app.files[f].recs[r].id == "Oblivion, Clavicus Vile's Realm").unwrap();
    app.open_cell(0, record);
    let cell = app.cell.take().unwrap();
    let candidates: Vec<_> = cell.value["references"].as_array().unwrap().iter()
        .filter(|item| item["id"].as_str().is_some_and(|id| id.eq_ignore_ascii_case("terrain_rock_ai_03")))
        .filter_map(|item| Some((item["mast_index"].as_u64()? as usize, item["refr_index"].as_u64()? as u32)))
        .collect();
    assert!(candidates.len() > 1);
    let (master, reference) = candidates[1];
    assert_ne!(candidates[0].1, reference);
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.show_cell_reference(ctx, &cell, master, reference));
    assert_eq!(app.r3.cell, Some((0, record)));
    assert!(matches!(&app.r3.focus, Some(Focus::Obj(owner, num))
        if owner == &app.files[0].name().to_lowercase() && *num == reference));
}
