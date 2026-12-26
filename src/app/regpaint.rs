//! Region Painter как в TES CS: карта внешних ячеек, регион выбирается из списка и «закрашивается» на карте;
//! изменения применяются кнопкой Done (до этого их можно откатить кнопкой Undo или закрытием окна)
use super::i18n::tl;
use super::mainwin::cell_region;
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};
use serde_json::Value;
use std::collections::HashMap;

pub struct RegPaint {
    regs: Vec<(String, Color32, Vec<(&'static str, i64)>)>,
    base: HashMap<(i32, i32), String>,
    pending: HashMap<(i32, i32), String>,
    undo: Vec<Vec<((i32, i32), Option<String>)>>,
    stroke: Vec<((i32, i32), Option<String>)>,
    sel: usize,
    bounds: (i32, i32, i32, i32),
}

const WEATHER: [(&str, &str); 8] = [("clear", "Clear:"), ("cloudy", "Cloudy:"), ("foggy", "Foggy:"), ("overcast", "Overcast:"), ("rain", "Rain:"), ("thunder", "Thunder:"), ("ash", "Ash:"), ("blight", "Blight:")];

fn xy_of(extra: &str) -> Option<(i32, i32)> {
    let mut it = extra.split(',');
    Some((it.next()?.trim().parse().ok()?, it.next()?.trim().parse().ok()?))
}

impl App {
    /// ячейки внешнего мира: координаты → (файл, запись); при повторах побеждает поздний файл
    fn ext_cell_map(&self) -> HashMap<(i32, i32), (usize, usize)> {
        let mut m = HashMap::new();
        for (f, r) in self.cell_list() {
            let rec = &self.files[f].recs[r];
            if rec.extra.is_empty() || rec.deleted() { continue; }
            if let Some(xy) = xy_of(&rec.extra) { m.insert(xy, (f, r)); }
        }
        m
    }

    pub fn open_region_paint(&mut self) {
        let mut regs: Vec<(String, Color32, Vec<(&'static str, i64)>)> = vec![];
        let list: Vec<(usize, usize)> = self.by_type.get(b"REGN").cloned().unwrap_or_default();
        for (f, r) in list {
            if self.files[f].recs[r].deleted() { continue; }
            let Ok(v) = self.files[f].record_json(r) else { continue };
            let id = self.files[f].recs[r].id.clone();
            let c = Color32::from_rgb(w::gi(&v, "/map_color/0") as u8, w::gi(&v, "/map_color/1") as u8, w::gi(&v, "/map_color/2") as u8);
            let wt = WEATHER.iter().map(|(k, _)| (*k, w::gi(&v, &format!("/weather_chances/{k}")))).collect();
            if let Some(x) = regs.iter_mut().find(|x| x.0.eq_ignore_ascii_case(&id)) { *x = (id, c, wt); } else { regs.push((id, c, wt)); }
        }
        let cells = self.ext_cell_map();
        let mut base = HashMap::new();
        let (mut x0, mut x1, mut y0, mut y1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for (&(x, y), &(f, r)) in &cells {
            base.insert((x, y), cell_region(&self.files[f], r));
            x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y);
        }
        if cells.is_empty() { (x0, x1, y0, y1) = (0, 0, 0, 0); }
        self.rp = Some(RegPaint { regs, base, pending: HashMap::new(), undo: vec![], stroke: vec![], sel: 0, bounds: (x0, x1, y0, y1) });
    }

    pub fn region_paint_window(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.rp.take() else { return };
        let mut open = true;
        let mut done = false;
        let sep = self.st.sep_windows;
        super::ui::top_win(ctx, sep, "regpaint", tl("Region Painter"), egui::Window::new(tl("Region Painter")).id(egui::Id::new("regpaint")).default_size([1000.0, 720.0]).collapsible(false), 1000.0, Some(Vec2::new(1020.0, 760.0)), Some(&mut open), |ui| {
            let (x0, x1, y0, y1) = p.bounds;
            let (cw, ch) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
            let side = 300.0;
            let avail = ui.available_size();
            let map_w = (avail.x - side - 16.0).max(200.0);
            let map_h = (avail.y - 80.0).max(200.0);
            let sq = (map_w / cw).min(map_h / ch).clamp(4.0, 20.0);
            let mut cur_cell: Option<(i32, i32)> = None;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    let (rc, resp) = ui.allocate_exact_size(Vec2::new(map_w, map_h), Sense::click_and_drag());
                    ui.painter().rect_filled(rc, 0.0, Color32::BLACK);
                    let org = rc.min + Vec2::new(((map_w - cw * sq) / 2.0).max(0.0), ((map_h - ch * sq) / 2.0).max(0.0));
                    let pos_of = |x: i32, y: i32| egui::pos2(org.x + (x - x0) as f32 * sq, org.y + (y1 - y) as f32 * sq);
                    let painter = ui.painter().with_clip_rect(rc);
                    let find = |p: &RegPaint, id: &str| p.regs.iter().find(|r| r.0.eq_ignore_ascii_case(id)).map(|r| r.1);
                    for (&(x, y), base_reg) in p.base.iter() {
                        let reg = p.pending.get(&(x, y)).unwrap_or(base_reg);
                        let col = if reg.is_empty() { Color32::WHITE } else { find(&p, reg).unwrap_or(Color32::WHITE) };
                        painter.rect_filled(egui::Rect::from_min_size(pos_of(x, y), Vec2::splat((sq - 1.0).max(1.0))), 0.0, col);
                    }
                    if let Some(pt) = resp.hover_pos().or(resp.interact_pointer_pos()) {
                        let cx = ((pt.x - org.x) / sq).floor() as i32 + x0;
                        let cy = y1 - ((pt.y - org.y) / sq).floor() as i32;
                        if p.base.contains_key(&(cx, cy)) { cur_cell = Some((cx, cy)); }
                    }
                    if (resp.dragged() || resp.clicked() || resp.drag_started()) && ui.input(|i| i.pointer.primary_down() || i.pointer.primary_clicked()) {
                        if let (Some(cc), Some(rg)) = (cur_cell, p.regs.get(p.sel).map(|r| r.0.clone())) {
                            let now = p.pending.get(&cc).unwrap_or(&p.base[&cc]).clone();
                            if !now.eq_ignore_ascii_case(&rg) {
                                let prev = p.pending.get(&cc).cloned();
                                p.stroke.push((cc, prev));
                                p.pending.insert(cc, rg);
                            }
                        }
                    }
                    if resp.drag_stopped() || (resp.clicked() && !p.stroke.is_empty()) { let s = std::mem::take(&mut p.stroke); if !s.is_empty() { p.undo.push(s); } }
                    let cur_txt = cur_cell.map(|c| format!("{}, {}  {}", c.0, c.1, p.pending.get(&c).unwrap_or(&p.base[&c]))).unwrap_or_default();
                    ui.label(format!("{} {cur_txt}", tl("Current Cell:")));
                });
                ui.vertical(|ui| {
                    ui.set_width(side);
                    ui.label(tl("Regions:"));
                    egui::ScrollArea::vertical().id_salt("rp_list").max_height(avail.y * 0.5).show(ui, |ui| {
                        for (i, (id, col, _)) in p.regs.clone().iter().enumerate() {
                            ui.horizontal(|ui| {
                                let (rc, _) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::hover());
                                ui.painter().rect_filled(rc, 0.0, *col);
                                if ui.selectable_label(p.sel == i, id).clicked() { p.sel = i; }
                            });
                        }
                    });
                    ui.add_space(6.0);
                    w::group(ui, tl("Paint Region Info"), |ui| {
                        if let Some((id, col, wt)) = p.regs.get(p.sel) {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(id).strong());
                                let (rc, _) = ui.allocate_exact_size(Vec2::new(40.0, 20.0), Sense::hover());
                                ui.painter().rect_filled(rc, 0.0, *col);
                                ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, Color32::from_gray(120)), egui::StrokeKind::Inside);
                            });
                            egui::Grid::new("rp_weather").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
                                for (i, (k, lab)) in WEATHER.iter().enumerate() {
                                    ui.label(tl(lab));
                                    ui.label(wt.iter().find(|x| x.0 == *k).map(|x| x.1).unwrap_or(0).to_string());
                                    if i % 2 == 1 { ui.end_row(); }
                                }
                            });
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if w::button_sz(ui, Some([110.0, 28.0]), !p.undo.is_empty(), tl("Undo")).clicked() {
                            if let Some(s) = p.undo.pop() { for (xy, prev) in s.into_iter().rev() { match prev { Some(v) => { p.pending.insert(xy, v); } None => { p.pending.remove(&xy); } } } }
                        }
                        if w::button_sz(ui, Some([110.0, 28.0]), true, tl("Done")).clicked() { done = true; }
                    });
                    ui.label(RichText::new(format!("{}: {}", tl("Changed cells"), p.pending.len())).weak());
                });
            });
        });
        if done {
            let changes: Vec<((i32, i32), String)> = p.pending.iter().map(|(k, v)| (*k, v.clone())).collect();
            let mut n = 0;
            for (xy, reg) in changes {
                let Some(&(f, r)) = self.ext_cell_map().get(&xy) else { continue };
                let Ok(mut v) = self.files[f].record_json(r) else { continue };
                v["region"] = Value::String(reg);
                // копия ячейки мастера в плагине несёт только свои поля: чужие объекты в ней стали бы новыми, вторыми
                if self.active != Some(f) { v["references"] = serde_json::json!([]); }
                if self.edit_commit(f, r, v).is_some() { n += 1; }
            }
            self.status = (if super::i18n::is_ru() { format!("Регионы ячеек изменены: {n}") } else { format!("Cell regions changed: {n}") });
            return;
        }
        if open { self.rp = Some(p); }
    }
}
