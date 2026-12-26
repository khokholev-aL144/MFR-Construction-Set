//! Меню Render Window (клавиша Q, как в CSSE): ось привязки, выравнивание и сброс поворота/масштаба, скрытие объектов,
//! ландшафт и вода, QuickStart и положение для проверки в игре
use super::i18n::tl;
use super::r3edit::{CellKey, EOp};
use super::r3math::V3;
use super::ui::*;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Ui, Vec2};

/// команда меню, меняющая выбранные объекты
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuCmd {
    /// подогнать выбранные под последний выбранный: положение, поворот по осям, масштаб
    Align { pos: [bool; 3], rot: [bool; 3], sc: bool },
    /// вернуть поворот по осям и/или масштаб 1
    Reset { rot: [bool; 3], sc: bool },
    /// случайный поворот вокруг Z и/или масштаб
    Rand { rot_z: bool, sc: bool },
}

/// состояние открытого меню: где открыто и какое подменю раскрыто
pub struct MenuSt { pub at: Pos2, pub sub: Option<usize> }

/// диапазон случайного масштаба
pub const RAND_SC: (f32, f32) = (0.8, 1.2);

fn rnd(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13; *seed ^= *seed >> 7; *seed ^= *seed << 17;
    ((*seed >> 11) as f64 / (1u64 << 53) as f64) as f32
}

const W: f32 = 270.0;
const SUBW: f32 = 210.0;
const RH: f32 = 22.0;

/// строка меню: подсветка, текст, галочка или точка слева, стрелка справа у подменю
fn row(ui: &mut Ui, label: &str, mark: u8, en: bool, sub: bool, w: f32) -> (egui::Response, Rect) {
    let (rc, resp) = ui.allocate_exact_size(Vec2::new(w, RH), if en { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let vis = ui.visuals();
    if en && resp.hovered() { p.rect_filled(rc.shrink2(Vec2::new(2.0, 0.0)), 3.0, vis.widgets.hovered.weak_bg_fill); }
    let col = if en { vis.text_color() } else { vis.weak_text_color() };
    p.text(Pos2::new(rc.min.x + 30.0, rc.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.5), col);
    let c = Pos2::new(rc.min.x + 15.0, rc.center().y);
    match mark {
        1 => { let s = egui::Stroke::new(1.6, col); p.line_segment([c + Vec2::new(-4.5, 0.5), c + Vec2::new(-1.5, 4.0)], s); p.line_segment([c + Vec2::new(-1.5, 4.0), c + Vec2::new(5.0, -4.5)], s); }
        2 => { p.circle_filled(c, 2.5, col); }
        _ => {}
    }
    if sub {
        let a = Pos2::new(rc.max.x - 12.0, rc.center().y);
        p.add(egui::Shape::convex_polygon(vec![a + Vec2::new(-2.5, -4.5), a + Vec2::new(-2.5, 4.5), a + Vec2::new(2.5, 0.0)], col, egui::Stroke::NONE));
    }
    (resp, rc)
}

fn sep(ui: &mut Ui, w: f32) {
    let (rc, _) = ui.allocate_exact_size(Vec2::new(w, 7.0), Sense::hover());
    ui.painter().line_segment([Pos2::new(rc.min.x + 8.0, rc.center().y), Pos2::new(rc.max.x - 8.0, rc.center().y)], egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
}

#[derive(Clone, Copy, PartialEq)]
enum Act { None, Cmd(MenuCmd), SnapAxis(u8), GroupScale, WorldRot, Hide, Restore, Layer(usize), HideLand, HideWater, QsSave, QsClear, TestRef, TestCam, Ownership, Undelete, CvSelect }

impl App {
    /// рисует меню и выполняет выбранный пункт; возвращает true, если данные плагина изменились (нужна перезагрузка сцены)
    pub fn r3_menu_ui(&mut self, ctx: &egui::Context, sel_after: &mut Option<Vec<(String, u32)>>) -> bool {
        let Some(mut m) = self.r3.menu.take() else { return false };
        let refs = self.r3.sel_refs();
        let nsel = refs.len();
        let npc = nsel == 1 && &self.r3.insts[refs[0]].tag == b"NPC_";
        let any = nsel >= 1;
        let ghosts = self.r3.sel.iter().any(|&i| self.r3.insts.get(i).is_some_and(|s| s.ghost));
        let mut act = Act::None;
        let mut rects: Vec<Rect> = vec![];
        let mut hover_item: Option<usize> = None;
        let snap = self.st.snap_axis;
        let (gs, wr, hl, hw, qs) = (self.st.group_scale, self.st.world_rot, self.r3.hide_land, self.r3.hide_water, !self.st.qs_cell.is_empty());
        let main = egui::Area::new(egui::Id::new("r3_ctx_menu")).order(egui::Order::Foreground).fixed_pos(m.at).constrain(true).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(4, 4)).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.set_width(W);
                let mut idx = 0usize;
                let mut item = |ui: &mut Ui, label: &str, mark: u8, en: bool, sub: bool, a: Act| {
                    let (r, rc) = row(ui, label, mark, en, sub, W);
                    rects.push(rc);
                    if r.hovered() { hover_item = Some(idx); }
                    if r.clicked() && !sub { act = a; }
                    idx += 1;
                };
                item(ui, tl("Set Snapping Axis"), 0, true, true, Act::None);
                item(ui, tl("Align References"), 0, any, true, Act::None);
                item(ui, tl("Reference Data"), 0, any, true, Act::None);
                item(ui, tl("Use Group Scaling"), gs as u8, true, false, Act::GroupScale);
                item(ui, tl("Use World Rotation Axis"), wr as u8, true, false, Act::WorldRot);
                sep(ui, W);
                item(ui, tl("Hide Selection"), 0, any, false, Act::Hide);
                item(ui, tl("Restore Hidden References"), 0, self.r3.layers.count(super::layers::HIDDEN_ID) > 0, false, Act::Restore);
                item(ui, tl("Assign Selection to Layer"), 0, any, true, Act::None);
                sep(ui, W);
                item(ui, tl("Hide landscape"), hl as u8, true, false, Act::HideLand);
                item(ui, tl("Hide water"), hw as u8, true, false, Act::HideWater);
                sep(ui, W);
                item(ui, tl("Save State to QuickStart"), 0, true, false, Act::QsSave);
                item(ui, tl("Clear QuickStart"), 0, qs, false, Act::QsClear);
                sep(ui, W);
                item(ui, tl("Use reference position for testing"), 0, any, false, Act::TestRef);
                item(ui, tl("Use camera position for testing"), 0, true, false, Act::TestCam);
                if npc { item(ui, tl("Ownership"), 0, true, false, Act::Ownership); }
                // в конце: строки с подменю (индексы 0, 1, 2, 7) не сдвигаются
                if ghosts { sep(ui, W); item(ui, tl("Restore deleted object"), 0, true, false, Act::Undelete); }
                item(ui, tl("Select in Cell View"), 0, any, false, Act::CvSelect);
            });
        });
        let main_rc = main.response.rect;
        let ptr = ctx.input(|i| i.pointer.latest_pos());
        // клавиатура как в CSSE: Q > L > номер слоя (две цифры подряд — слои после 9-го)
        let keys: Vec<egui::Key> = ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Key { key, physical_key, pressed: true, repeat: false, .. } = e { Some(physical_key.unwrap_or(*key)) } else { None }).collect());
        for k in keys {
            if k == egui::Key::L && any { m.sub = Some(7); }
            else if let (Some(d), Some(7)) = (super::layers::digit_key(k), m.sub) {
                let l = &mut self.r3.layers;
                if !l.acc_menu { l.acc = 0; }
                l.acc_menu = true; l.acc = (l.acc * 10 + d).min(999); l.acc_t = ctx.input(|i| i.time);
                // номер уже однозначен (больше слоёв с таким началом нет): сразу
                if (l.acc as usize) * 10 > l.list.len() { l.acc_t = -1.0; }
            }
        }
        let mut picked: Option<usize> = None;
        if self.r3.layers.acc_menu { self.layers_tick(ctx, Some(&mut picked)); }
        if let Some(id) = picked { act = Act::Layer(id); }
        // раскрытое подменю привязано к своей строке
        if let Some(h) = hover_item { if m.sub != Some(h) && ptr.map_or(false, |p| main_rc.contains(p)) { m.sub = if (h == 0) || (h == 1 && any) || ((h == 2 || h == 7) && any) { Some(h) } else { None }; } }
        let mut sub_rc: Option<Rect> = None;
        if let Some(si) = m.sub {
            // главные строки с подменю: индексы 0, 1, 2, 7 (с учётом разделителей)
            let at = Pos2::new(main_rc.max.x - 2.0, rects.get(si).map_or(main_rc.min.y, |r| r.min.y - 4.0));
            let r = egui::Area::new(egui::Id::new("r3_ctx_sub")).order(egui::Order::Foreground).fixed_pos(at).constrain(true).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(4, 4)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.set_width(SUBW);
                    let mut it = |ui: &mut Ui, label: &str, mark: u8, a: Act| { let (r, _) = row(ui, label, mark, true, false, SUBW); if r.clicked() { act = a; } };
                    match si {
                        0 => {
                            for (l, v) in [("+X", 2u8), ("-X", 5), ("+Y", 1), ("-Y", 4), ("+Z", 0), ("-Z", 3)] { it(ui, l, (snap == v) as u8 * 2, Act::SnapAxis(v)); }
                        }
                        1 => {
                            let ax = |i: usize| { let mut a = [false; 3]; a[i] = true; a };
                            let no = [false; 3];
                            it(ui, tl("Align Position X"), 0, Act::Cmd(MenuCmd::Align { pos: ax(0), rot: no, sc: false }));
                            it(ui, tl("Align Position Y"), 0, Act::Cmd(MenuCmd::Align { pos: ax(1), rot: no, sc: false }));
                            it(ui, tl("Align Position Z"), 0, Act::Cmd(MenuCmd::Align { pos: ax(2), rot: no, sc: false }));
                            sep(ui, SUBW);
                            it(ui, tl("Align Rotation X"), 0, Act::Cmd(MenuCmd::Align { pos: no, rot: ax(0), sc: false }));
                            it(ui, tl("Align Rotation Y"), 0, Act::Cmd(MenuCmd::Align { pos: no, rot: ax(1), sc: false }));
                            it(ui, tl("Align Rotation Z"), 0, Act::Cmd(MenuCmd::Align { pos: no, rot: ax(2), sc: false }));
                            sep(ui, SUBW);
                            it(ui, tl("Align Scale"), 0, Act::Cmd(MenuCmd::Align { pos: no, rot: no, sc: true }));
                            sep(ui, SUBW);
                            it(ui, tl("Align All"), 0, Act::Cmd(MenuCmd::Align { pos: [true; 3], rot: [true; 3], sc: true }));
                        }
                        2 => {
                            let ax = |i: usize| { let mut a = [false; 3]; a[i] = true; a };
                            it(ui, tl("Reset Rotation X"), 0, Act::Cmd(MenuCmd::Reset { rot: ax(0), sc: false }));
                            it(ui, tl("Reset Rotation Y"), 0, Act::Cmd(MenuCmd::Reset { rot: ax(1), sc: false }));
                            it(ui, tl("Reset Rotation Z"), 0, Act::Cmd(MenuCmd::Reset { rot: ax(2), sc: false }));
                            sep(ui, SUBW);
                            it(ui, tl("Reset Scale"), 0, Act::Cmd(MenuCmd::Reset { rot: [false; 3], sc: true }));
                            sep(ui, SUBW);
                            it(ui, tl("Reset Rotation X and Y"), 0, Act::Cmd(MenuCmd::Reset { rot: [true, true, false], sc: false }));
                            it(ui, tl("Reset Rotation and Scale"), 0, Act::Cmd(MenuCmd::Reset { rot: [true; 3], sc: true }));
                            sep(ui, SUBW);
                            it(ui, tl("Randomize Rotation Z"), 0, Act::Cmd(MenuCmd::Rand { rot_z: true, sc: false }));
                            it(ui, tl("Randomize Scale"), 0, Act::Cmd(MenuCmd::Rand { rot_z: false, sc: true }));
                            it(ui, tl("Randomize Rotation Z and Scale"), 0, Act::Cmd(MenuCmd::Rand { rot_z: true, sc: true }));
                        }
                        _ => {
                            let ls: Vec<(usize, String)> = self.r3.layers.list.iter().enumerate().map(|(i, l)| (l.id, format!("{}: {}", i + 1, l.name))).collect();
                            for (id, n) in ls { it(ui, &n, 0, Act::Layer(id)); }
                        }
                    }
                });
            });
            sub_rc = Some(r.response.rect);
        }
        // закрытие: Esc, щелчок мимо меню или выбор пункта
        let pressed = ctx.input(|i| i.pointer.any_pressed());
        let outside = pressed && ptr.map_or(true, |p| !main_rc.contains(p) && !sub_rc.map_or(false, |s| s.contains(p)));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let keep = act == Act::None && !outside && !esc;
        ctx.request_repaint();
        if keep { self.r3.menu = Some(m); }
        self.r3_menu_act(act, sel_after)
    }

    fn r3_menu_act(&mut self, act: Act, sel_after: &mut Option<Vec<(String, u32)>>) -> bool {
        let ru = super::i18n::is_ru();
        match act {
            Act::None => false,
            Act::Ownership => { self.open_selected_ownership(); false }
            Act::Undelete => { self.restore_selected_ghosts(); false }
            Act::CvSelect => { self.select_in_cell_view(); false }
            Act::SnapAxis(v) => { self.st.snap_axis = v; self.st.save(); false }
            Act::GroupScale => { self.st.group_scale = !self.st.group_scale; self.st.save(); false }
            Act::WorldRot => { self.st.world_rot = !self.st.world_rot; self.st.save(); false }
            Act::HideLand => { self.r3.hide_land = !self.r3.hide_land; false }
            Act::HideWater => { self.r3.hide_water = !self.r3.hide_water; false }
            Act::Hide => {
                // как в CSSE: выбранные уходят в слой 0 «Hidden», и он скрывается
                use super::layers::HIDDEN_ID;
                if let Some(l) = self.r3.layers.by_id_mut(HIDDEN_ID) { l.hidden = true; }
                let n = self.layers_assign_sel(HIDDEN_ID);
                self.r3.sel.clear();
                self.log(if ru { format!("Скрыто объектов: {}", n) } else { format!("References hidden: {}", n) });
                false
            }
            Act::Restore => {
                use super::layers::HIDDEN_ID;
                let n = self.r3.layers.count(HIDDEN_ID);
                self.r3.layers.clear(HIDDEN_ID);
                self.log(if ru { format!("Возвращено объектов: {}", n) } else { format!("References restored: {}", n) });
                false
            }
            Act::Layer(id) => {
                let n = self.layers_assign_sel(id);
                let name = self.r3.layers.by_id(id).map(|l| l.name.clone()).unwrap_or_default();
                self.log(if ru { format!("В слой «{name}» помещено объектов: {n}") } else { format!("{n} references assigned to layer '{name}'") });
                false
            }
            Act::QsSave => {
                let Some((f, r)) = self.r3.cell else { self.log(if ru { "QuickStart: сначала открой ячейку в Render Window".to_string() } else { "QuickStart: open a cell in the Render Window first".to_string() }); return false };
                let rec = &self.files[f].recs[r];
                self.st.qs_cell = if rec.extra.is_empty() { format!("I|{}", rec.id) } else { format!("E|{}", rec.extra) };
                let c = self.r3.cam;
                self.st.qs_cam = format!("{:.1},{:.1},{:.1},{:.4},{:.4}", c.pos[0], c.pos[1], c.pos[2], c.yaw, c.pitch);
                self.st.save();
                self.log(if ru { format!("QuickStart сохранён: {} и положение камеры. При запуске откроются те же плагины и эта ячейка", self.st.qs_cell) } else { format!("QuickStart saved: {} and the camera. The same plugins and this cell open at startup", self.st.qs_cell) });
                false
            }
            Act::QsClear => {
                self.st.qs_cell.clear(); self.st.qs_cam.clear(); self.st.save();
                self.log(if ru { "QuickStart очищен: при запуске ячейка не открывается".to_string() } else { "QuickStart cleared: no cell opens at startup".to_string() });
                false
            }
            Act::TestRef | Act::TestCam => {
                let Some((f, r)) = self.r3.cell else { return false };
                let rec = &self.files[f].recs[r];
                let cell = if rec.extra.is_empty() { format!("I|{}", rec.id) } else { format!("E|{}", rec.extra) };
                let (kind, p, rz) = if act == Act::TestRef {
                    match self.r3.sel_last.and_then(|i| self.r3.insts.get(i)) { Some(s) => ("ref", s.pos, s.rot[2]), None => return false }
                } else { ("cam", self.r3.cam.pos, -self.r3.cam.yaw) };
                self.st.test_pos = format!("{kind}|{cell}|{:.1},{:.1},{:.1}|{:.4}", p[0], p[1], p[2], rz);
                self.st.save();
                self.log(if ru { format!("Положение для проверки: {} ({:.0}, {:.0}, {:.0})", cell, p[0], p[1], p[2]) } else { format!("Testing position: {} ({:.0}, {:.0}, {:.0})", cell, p[0], p[1], p[2]) });
                false
            }
            Act::Cmd(c) => {
                let refs = self.r3.sel_refs();
                if refs.is_empty() { return false; }
                let last = self.r3.sel_last.filter(|l| self.r3.insts.get(*l).map_or(false, |s| refs.iter().any(|&j| self.r3.insts[j].owner == s.owner && self.r3.insts[j].num == s.num))).map(|l| (self.r3.insts[l].owner.clone(), self.r3.insts[l].num));
                let rf = last.and_then(|(o, n)| refs.iter().copied().find(|&j| self.r3.insts[j].owner == o && self.r3.insts[j].num == n)).unwrap_or(*refs.last().unwrap());
                let (rp, rr, rs) = { let s = &self.r3.insts[rf]; (s.pos, s.rot, s.sc) };
                let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
                let mut ops: Vec<EOp> = vec![];
                for &j in &refs {
                    let s = &self.r3.insts[j];
                    let (mut p, mut r, mut sc): (V3, V3, f32) = (s.pos, s.rot, s.sc);
                    match c {
                        MenuCmd::Align { pos, rot, sc: a } => {
                            if j == rf { continue; }
                            for k in 0..3 { if pos[k] { p[k] = rp[k]; } if rot[k] { r[k] = rr[k]; } }
                            if a { sc = rs; }
                        }
                        MenuCmd::Reset { rot, sc: a } => { for k in 0..3 { if rot[k] { r[k] = 0.0; } } if a { sc = 1.0; } }
                        MenuCmd::Rand { rot_z, sc: a } => {
                            if rot_z { r[2] = rnd(&mut seed) * std::f32::consts::TAU; }
                            if a { sc = RAND_SC.0 + rnd(&mut seed) * (RAND_SC.1 - RAND_SC.0); }
                        }
                    }
                    if p == s.pos && r == s.rot && sc == s.sc { continue; }
                    ops.push(EOp::Set(super::r3edit::RefSrc { owner: s.owner.clone(), num: s.num, file: s.file, rec: s.rec }, p, r, sc.clamp(0.5, 2.0)));
                }
                if ops.is_empty() { return false; }
                self.r3_commit_keep(ops, sel_after);
                true
            }
        }
    }

    /// QuickStart при запуске: открыть сохранённую ячейку и поставить камеру
    pub fn apply_quickstart(&mut self) {
        let Some((kind, key)) = self.st.qs_cell.split_once('|').map(|(a, b)| (a.to_string(), b.to_string())) else { return };
        if self.files.is_empty() { return; }
        let key_l = key.to_lowercase();
        let found = self.cell_list().into_iter().find(|&(f, r)| { let rec = &self.files[f].recs[r]; if kind == "E" { rec.extra == key } else { rec.extra.is_empty() && rec.id.to_lowercase() == key_l } });
        let Some((f, r)) = found else { return };
        let v: Vec<f32> = self.st.qs_cam.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        self.r3_load_cell(f, r);
        if v.len() == 5 { self.r3.cam = super::render::Camera { pos: [v[0], v[1], v[2]], yaw: v[3], pitch: v[4] }; self.r3.fit_cam = None; }
    }
}

#[allow(dead_code)]
fn _unused(_: CellKey, _: Color32) {}
