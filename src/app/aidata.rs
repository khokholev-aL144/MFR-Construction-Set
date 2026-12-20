//! окно AI Data у NPC и существ: пакеты поведения, услуги и пункты назначения (как в TES CS, правки применяются кнопкой Save)
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use serde_json::{json, Value};
use std::rc::Rc;

use super::dialogs::Lay;
use super::i18n::tl;
use super::render::{travel_cell, Focus, TravelDraft};
use super::ui::{App, Kind};
use super::widgets as w;

pub struct AiEd {
    pub parent: u64,
    pub id: String,
    pub npc: bool,
    pub auto: bool,
    pub w: Value,
    pub orig: Value,
    pub tab: usize,
    pub sel: Option<usize>,
    travel_page: usize,
    pub cells: Option<Rc<Vec<String>>>,
    pub ids: Option<Rc<Vec<String>>>,
}

/// биты услуг в AIDT (имя в json, бит)
const SVC: [(&str, u32); 18] = [
    ("BARTERS_WEAPONS", 0x1), ("BARTERS_ARMOR", 0x2), ("BARTERS_CLOTHING", 0x4), ("BARTERS_BOOKS", 0x8), ("BARTERS_INGREDIENTS", 0x10), ("BARTERS_LOCKPICKS", 0x20),
    ("BARTERS_PROBES", 0x40), ("BARTERS_LIGHTS", 0x80), ("BARTERS_APPARATUS", 0x100), ("BARTERS_REPAIR_ITEMS", 0x200), ("BARTERS_MISC_ITEMS", 0x400), ("OFFERS_SPELLS", 0x800),
    ("BARTERS_ENCHANTED_ITEMS", 0x1000), ("BARTERS_ALCHEMY", 0x2000), ("OFFERS_TRAINING", 0x4000), ("OFFERS_SPELLMAKING", 0x8000), ("OFFERS_ENCHANTING", 0x10000), ("OFFERS_REPAIRS", 0x20000),
];

/// услуги в json бывают списком имён «A | B» или числом «0x1c80000» (если есть неизвестные биты): читаем в маску
fn svc_mask(s: &str) -> u32 {
    let t = s.trim();
    if let Some(h) = t.strip_prefix("0x") { return u32::from_str_radix(h, 16).unwrap_or(0); }
    let mut m = 0;
    for p in t.split('|') { let p = p.trim(); if let Some((_, b)) = SVC.iter().find(|(n, _)| *n == p) { m |= b; } }
    m
}
fn svc_is_hex(s: &str) -> bool { s.trim().starts_with("0x") }
fn svc_set(v: &mut Value, bit: u32, on: bool) {
    let cur = w::gs(v, "/ai_data/services");
    let out = if svc_is_hex(&cur) {
        let m = svc_mask(&cur); let m = if on { m | bit } else { m & !bit };
        if m == 0 { String::new() } else { format!("0x{m:x}") }
    } else {
        let name = SVC.iter().find(|(_, b)| *b == bit).map(|x| x.0).unwrap_or("");
        w::with_flag(&cur, name, on)
    };
    w::set(v, "/ai_data/services", Value::String(out));
}

fn new_pkg(kind: &str) -> Value {
    match kind {
        "Travel" => json!({"type": "Travel", "location": [0.0, 0.0, 0.0], "reset": 1}),
        "Wander" => json!({"type": "Wander", "distance": 512, "duration": 5, "game_hour": 0, "idle2": 60, "idle3": 20, "idle4": 10, "idle5": 10, "idle6": 0, "idle7": 0, "idle8": 0, "idle9": 0, "reset": 1}),
        "Escort" | "Follow" => json!({"type": kind, "location": [0.0, 0.0, 0.0], "duration": 0, "target": "", "reset": 1, "cell": ""}),
        _ => json!({"type": "Activate", "target": "", "reset": 1}),
    }
}

/// значения не шире поля записи (u8 / u16), чтобы запись не повредилась
fn clamp_pkgs(v: &mut Value) {
    let Some(Value::Array(a)) = v.get_mut("ai_packages") else { return };
    for p in a.iter_mut() {
        let Some(m) = p.as_object_mut() else { continue };
        for (k, x) in m.iter_mut() {
            let max = match k.as_str() { "distance" | "duration" => 65535, "game_hour" | "reset" => 255, k if k.starts_with("idle") => 255, _ => continue };
            if let Some(n) = x.as_i64() { *x = json!(n.clamp(0, max)); }
        }
    }
}

impl App {
    /// кнопка AI формы NPC / существа: открывает окно AI Data с рабочей копией данных
    pub fn open_ai_data(&mut self, parent: u64, v: &Value, npc: bool) {
        if self.dlgs.iter().chain(self.pending.iter()).any(|d| matches!(&d.kind, Kind::AiData(a) if a.parent == parent)) { return; }
        let id = w::gs(v, "/id");
        let gold = v.pointer("/data/gold").cloned().unwrap_or(json!(0));
        let work = json!({
            "ai_data": v.get("ai_data").cloned().unwrap_or(json!({"hello": 0, "fight": 0, "flee": 0, "alarm": 0, "services": ""})),
            "ai_packages": v.get("ai_packages").cloned().unwrap_or(json!([])),
            "travel_destinations": v.get("travel_destinations").cloned().unwrap_or(json!([])),
            "gold": gold,
        });
        let auto = npc && w::has_flag(&w::gs(v, "/npc_flags"), "AUTO_CALCULATE");
        let sel = if work["ai_packages"].as_array().map_or(false, |a| !a.is_empty()) { Some(0) } else { None };
        let ed = AiEd { parent, id: id.clone(), npc, auto, orig: work.clone(), w: work, tab: 0, sel, travel_page: 0, cells: None, ids: None };
        self.open_dlg(format!("AI Data - {id}"), [640.0, 516.0], Kind::AiData(Box::new(ed)));
    }

    /// записывает результат окна AI Data в открытую форму записи
    pub fn ai_apply_pending(&mut self) {
        let list = std::mem::take(&mut self.ai_apply);
        for (uid, wv) in list {
            for d in self.dlgs.iter_mut().chain(self.pending.iter_mut()) {
                if d.uid != uid { continue }
                if let Kind::Rec(e) = &mut d.kind {
                    for k in ["ai_data", "ai_packages", "travel_destinations"] { if let Some(x) = wv.get(k) { e.value[k] = x.clone(); } }
                    if let (Some(g), Some(dt)) = (wv.get("gold"), e.value.get_mut("data")) { if dt.is_object() { dt["gold"] = g.clone(); } }
                }
            }
        }
    }

    pub fn ai_dialog(&mut self, ui: &mut Ui, a: &mut AiEd) -> bool {
        let l = Lay::begin(ui, [803.0, 642.0], 31.0);
        let dark = ui.visuals().dark_mode;
        let white = ui.visuals().extreme_bg_color;
        let panel = ui.visuals().panel_fill;
        let grey = if dark { Color32::from_gray(70) } else { Color32::from_gray(205) };
        let line = if dark { Color32::from_gray(60) } else { Color32::from_gray(228) };
        let mut close = false;
        if a.cells.is_none() {
            let mut v: Vec<String> = self.cell_list().into_iter().filter_map(|(f, r)| { let rec = &self.files[f].recs[r]; if rec.extra.is_empty() && !rec.id.is_empty() { Some(rec.id.clone()) } else { None } }).collect();
            v.sort_by_key(|s| s.to_lowercase()); v.dedup();
            a.cells = Some(Rc::new(v));
        }
        if a.ids.is_none() { let mut v: Vec<String> = (*self.ids(&[b"NPC_", b"CREA"])).clone(); v.sort_by_key(|s| s.to_lowercase()); a.ids = Some(Rc::new(v)); }

        // панель вкладок
        let body = l.r(18.0, 56.0, 770.0, 502.0);
        ui.painter().rect_filled(body, 0.0, panel);
        l.bevel(ui, body, true);
        for (i, (name, x0, x1)) in [("Packages", 28.0f32, 128.0f32), ("Services", 134.0, 222.0)].iter().enumerate() {
            let on = a.tab == i;
            let rc = l.r(*x0 - if on { 3.0 } else { 0.0 }, if on { 20.0 } else { 24.0 }, *x1 - *x0 + if on { 6.0 } else { 0.0 }, if on { 38.0 } else { 33.0 });
            let rs = ui.interact(rc, ui.id().with(("aitab", i)), Sense::click());
            ui.painter().rect_filled(rc, 0.0, panel);
            let p = ui.painter();
            let (hi, lo) = (if dark { Color32::from_gray(100) } else { Color32::WHITE }, if dark { Color32::from_gray(20) } else { Color32::from_gray(90) });
            p.line_segment([rc.left_bottom(), rc.left_top()], Stroke::new(1.0, hi));
            p.line_segment([rc.left_top(), rc.right_top()], Stroke::new(1.0, hi));
            p.line_segment([rc.right_top(), rc.right_bottom()], Stroke::new(1.0, lo));
            if on { p.line_segment([Pos2::new(rc.min.x + 1.0, rc.max.y), Pos2::new(rc.max.x - 1.0, rc.max.y)], Stroke::new(2.0, panel)); }
            p.text(rc.center(), Align2::CENTER_CENTER, tl(name), FontId::proportional(l.sz_font()), ui.visuals().text_color());
            if rs.clicked() { a.tab = i; }
        }
        if a.tab == 0 { self.ai_packages_tab(ui, &l, a, white, grey, line); } else { self.ai_services_tab(ui, &l, a); }
        // Save / Cancel
        if l.btn(ui, 230.0, 575.0, 116.0, 40.0, tl("Save"), true) {
            let mut wv = a.w.clone();
            clamp_pkgs(&mut wv);
            let dests = wv["travel_destinations"].as_array().cloned().unwrap_or_default();
            wv["travel_destinations"] = json!(dests.into_iter().filter(|d| !(d["cell"].as_str().unwrap_or("").is_empty() && d["translation"].as_array().map_or(true, |t| t.iter().all(|x| x.as_f64() == Some(0.0))))).collect::<Vec<_>>());
            if wv != a.orig { self.ai_apply.push((a.parent, wv)); }
            self.clear_ai_travel(a.parent);
            close = true;
        }
        if l.btn(ui, 441.0, 575.0, 130.0, 40.0, tl("Cancel"), true) { self.clear_ai_travel(a.parent); close = true; }
        close
    }

    fn ai_packages_tab(&mut self, ui: &mut Ui, l: &Lay, a: &mut AiEd, white: Color32, grey: Color32, line: Color32) {
        let sz = l.sz_font();
        let tc = ui.visuals().text_color();
        l.lab(ui, 55.0, 102.0, tl("AI Packages:"));
        // список пакетов: шапка и разлинованные строки на белом поле
        let area = l.r(52.0, 115.0, 303.0, 262.0);
        ui.painter().rect_filled(area, 0.0, white);
        let hh = 30.0 * l.r(0.0, 0.0, 1.0, 1.0).height();
        let c1 = area.min.x + 211.0 * l.r(0.0, 0.0, 1.0, 1.0).width();
        let rh = 22.4 * l.r(0.0, 0.0, 1.0, 1.0).height();
        let n = a.w["ai_packages"].as_array().map_or(0, |x| x.len());
        let rows = ((area.height() - hh) / rh).ceil() as usize;
        for i in 0..rows {
            let y = area.min.y + hh + rh * i as f32;
            let rr = Rect::from_min_max(Pos2::new(area.min.x, y), Pos2::new(area.max.x, (y + rh).min(area.max.y)));
            if i < n && a.sel == Some(i) { ui.painter().rect_filled(rr, 0.0, if ui.visuals().dark_mode { Color32::from_gray(55) } else { Color32::from_gray(232) }); }
            ui.painter().line_segment([Pos2::new(area.min.x, y + rh), Pos2::new(area.max.x, y + rh)], Stroke::new(1.0, line));
            if i < n {
                let ty = w::gs(&a.w, &format!("/ai_packages/{i}/type"));
                ui.painter().with_clip_rect(area).text(Pos2::new(area.min.x + 8.0, rr.center().y), Align2::LEFT_CENTER, tl_pkg(&ty), FontId::proportional(sz), tc);
                let rs = ui.interact(rr, ui.id().with(("aipk", i)), Sense::click());
                if rs.clicked() || rs.secondary_clicked() { a.sel = Some(i); }
            }
        }
        ui.painter().line_segment([Pos2::new(c1, area.min.y + hh), Pos2::new(c1, area.max.y)], Stroke::new(1.0, line));
        // шапка
        let head = Rect::from_min_size(area.min, Vec2::new(area.width(), hh));
        ui.painter().rect_filled(head, 0.0, ui.visuals().panel_fill);
        l.bevel(ui, Rect::from_min_max(head.min, Pos2::new(c1, head.max.y)), true);
        l.bevel(ui, Rect::from_min_max(Pos2::new(c1, head.min.y), head.max), true);
        ui.painter().text(Pos2::new(head.min.x + 8.0, head.center().y), Align2::LEFT_CENTER, tl("AI Pack Type"), FontId::proportional(sz), tc);
        l.bevel(ui, area, false);
        // Del удаляет выбранный пакет
        let mut del: Option<usize> = None;
        if let Some(s) = a.sel { if s < n && ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Delete)) { del = Some(s); } }
        // контекстное меню по списку
        let ctx_rs = ui.interact(area, ui.id().with("aipk_ctx"), Sense::click());
        let sel_now = a.sel.filter(|&s| s < n);
        ctx_rs.context_menu(|ui| { if ui.add_enabled(sel_now.is_some(), egui::Button::new(tl("Delete"))).clicked() { del = sel_now; ui.close_menu(); } });
        if let Some(i) = del {
            if let Some(Value::Array(x)) = a.w.get_mut("ai_packages") { x.remove(i); }
            let n2 = n - 1;
            a.sel = if n2 == 0 { None } else { Some(i.min(n2 - 1)) };
        }
        // добавление пакета
        l.labr(ui, 163.0, 403.0, tl("Add Package:"));
        let mut add: Option<&'static str> = None;
        l.at(ui, 171.0, 387.0, 183.0, 32.0, |ui, rw| {
            w::combo_ui(ui, "ai_add", rw, tl("-Select To Add-"), |ui| {
                let _ = ui.selectable_label(true, tl("-Select To Add-"));
                for k in ["Travel", "Wander", "Escort", "Follow", "Activate"] { if ui.selectable_label(false, tl_pkg(k)).clicked() { add = Some(k); } }
            });
        });
        if let Some(k) = add {
            if let Some(Value::Array(x)) = a.w.get_mut("ai_packages") { x.push(new_pkg(k)); a.sel = Some(x.len() - 1); }
        }
        // подробности выбранного пакета
        l.lab(ui, 390.0, 104.0, tl("Package Details:"));
        let n = a.w["ai_packages"].as_array().map_or(0, |x| x.len());
        let cur = a.sel.filter(|&s| s < n);
        if let Some(i) = cur { let ty = w::gs(&a.w, &format!("/ai_packages/{i}/type")); l.lab(ui, 382.0, 126.0, &format!("{} {}", tl("Type:"), tl_pkg(&ty))); }
        let box_ = l.r(371.0, 158.0, 391.0, 265.0);
        ui.painter().rect_filled(box_, 0.0, white);
        l.bevel(ui, box_, false);
        if let Some(i) = cur {
            let ids = a.ids.clone().unwrap_or_default();
            let k = l.r(0.0, 0.0, 1.0, 1.0).height();
            let ty = w::gs(&a.w, &format!("/ai_packages/{i}/type"));
            l.atv(ui, 371.0, 158.0, 391.0, 265.0, |ui, _| {
                ui.visuals_mut().extreme_bg_color = white;
                egui::ScrollArea::vertical().id_salt(("aipd", i)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0 * k, 11.0 * k);
                    ui.add_space(4.0 * k);
                    let nw = 84.0 * k;
                    let row = |ui: &mut Ui, lab: &str, f: &mut dyn FnMut(&mut Ui)| { ui.horizontal(|ui| { ui.add_space(6.0 * k); ui.label(RichText::new(lab).size(sz)); f(ui); }); };
                    let p = |s: &str| format!("/ai_packages/{i}/{s}");
                    match ty.as_str() {
                        "Wander" => {
                            row(ui, &tl("Distance:").to_string(), &mut |ui| { w::num(ui, &mut a.w, &p("distance"), nw); });
                            row(ui, &tl("Duration:").to_string(), &mut |ui| { w::num(ui, &mut a.w, &p("duration"), nw); });
                            row(ui, &tl("Time of Day:").to_string(), &mut |ui| { w::num(ui, &mut a.w, &p("game_hour"), nw); });
                            ui.horizontal(|ui| { ui.add_space(6.0 * k); ui.label(RichText::new(tl("Idle Chances:")).size(sz)); });
                            for n in 2..=9 { row(ui, &format!("      Idle {n}:"), &mut |ui| { w::num(ui, &mut a.w, &p(&format!("idle{n}")), nw); }); }
                        }
                        "Travel" => {
                            for (j, nm) in ["X", "Y", "Z"].iter().enumerate() { row(ui, &format!("{nm}:"), &mut |ui| { w::num(ui, &mut a.w, &p(&format!("location/{j}")), nw * 1.8); }); }
                        }
                        "Escort" | "Follow" => {
                            row(ui, &tl("Target:").to_string(), &mut |ui| { w::id_combo(ui, &mut a.w, &p("target"), &ids, 200.0 * k); });
                            row(ui, &tl("Duration:").to_string(), &mut |ui| { w::num(ui, &mut a.w, &p("duration"), nw); });
                            for (j, nm) in ["X", "Y", "Z"].iter().enumerate() { row(ui, &format!("{nm}:"), &mut |ui| { w::num(ui, &mut a.w, &p(&format!("location/{j}")), nw * 1.8); }); }
                            row(ui, &tl("Cell:").to_string(), &mut |ui| { w::text(ui, &mut a.w, &p("cell"), 200.0 * k); });
                        }
                        _ => {
                            row(ui, &tl("Target:").to_string(), &mut |ui| { w::text(ui, &mut a.w, &p("target"), 200.0 * k); });
                        }
                    }
                });
            });
        }
        // Fight / Flee / Alarm / Hello
        for (lb, key, xl, xe, we) in [("Fight:", "fight", 95.0f32, 114.0f32, 102.0f32), ("Flee:", "flee", 290.0, 296.0, 104.0), ("Alarm:", "alarm", 480.0, 487.0, 103.0), ("Hello:", "hello", 666.0, 672.0, 101.0)] {
            l.labr(ui, xl, 480.0, tl(lb));
            l.num(ui, &mut a.w, &format!("/ai_data/{key}"), xe, 480.0, we);
        }
    }

    fn ai_services_tab(&mut self, ui: &mut Ui, l: &Lay, a: &mut AiEd) {
        let on_svc = !a.auto;
        l.group(ui, 42.0, 77.0, 726.0, 168.0, tl("Buys / Sells"));
        let cols: [(f32, [&str; 4]); 4] = [(86.0, ["Weapons", "Armor", "Books", "Clothing"]), (250.0, ["Ingredients", "Picks", "Probes", "Lights"]), (415.0, ["Apparatus", "Repair Items", "Miscellaneous", "Spells"]), (592.0, ["Magic Items", "Potions", "", ""])];
        let bits: [[u32; 4]; 4] = [[0x1, 0x2, 0x8, 0x4], [0x10, 0x20, 0x40, 0x80], [0x100, 0x200, 0x400, 0x800], [0x1000, 0x2000, 0, 0]];
        let mask = svc_mask(&w::gs(&a.w, "/ai_data/services"));
        for (ci, (x, names)) in cols.iter().enumerate() {
            for (ri, nm) in names.iter().enumerate() {
                if nm.is_empty() { continue; }
                let bit = bits[ci][ri];
                let mut on = mask & bit != 0;
                let y = 122.0 + 31.0 * ri as f32;
                let ch = l.at(ui, *x, y - 13.0, 170.0, 26.0, |ui, _| { ui.add_enabled_ui(on_svc, |ui| w::cbox(ui, &mut on, tl(nm)).changed()).inner });
                if ch { svc_set(&mut a.w, bit, on); }
            }
        }
        l.lab(ui, 612.0, 185.0, tl("Barter Gold"));
        l.num(ui, &mut a.w, "/gold", 590.0, 218.0, 138.0);
        l.group(ui, 42.0, 255.0, 191.0, 270.0, tl("Other Services"));
        for (i, (nm, bit)) in [("Training", 0x4000u32), ("Spellmaking", 0x8000), ("Enchanting", 0x10000), ("Repair", 0x20000)].iter().enumerate() {
            let mut on = mask & bit != 0;
            let y = 296.0 + 31.5 * i as f32;
            let ch = l.at(ui, 75.0, y - 13.0, 150.0, 26.0, |ui, _| { ui.add_enabled_ui(on_svc, |ui| w::cbox(ui, &mut on, tl(nm)).changed()).inner });
            if ch { svc_set(&mut a.w, *bit, on); }
        }
        l.group(ui, 254.0, 255.0, 511.0, 270.0, tl("Travel Services"));
        let cells = a.cells.clone().unwrap_or_default();
        let ndest = a.w["travel_destinations"].as_array().map_or(0, |x| x.len());
        const PAGE_ROWS: usize = 4;
        // The last page always offers the next route, even when the previous page is full.
        let last_page = ndest / PAGE_ROWS;
        a.travel_page = a.travel_page.min(last_page);
        let start = a.travel_page * PAGE_ROWS;
        for slot in 0..PAGE_ROWS {
            let row = start + slot;
            let y = 302.0 + 43.0 * slot as f32;
            l.lab(ui, 275.0, y, &format!("{}", row + 1));
            let have = row < ndest;
            let curname = if have { let c = w::gs(&a.w, &format!("/travel_destinations/{row}/cell")); if c.is_empty() { tl("Exterior").to_string() } else { format!("{c} - Interior") } } else { "NONE".to_string() };
            let mut pick: Option<Option<String>> = None;
            l.at(ui, 310.0, y - 16.0, 294.0, 32.0, |ui, rw| {
                ui.add_enabled_ui(row <= ndest, |ui| w::combo_ui(ui, ("ai_cell", row), rw, &curname, |ui| {
                    if ui.selectable_label(!have, "NONE").clicked() { pick = Some(None); }
                    for c in cells.iter() { if ui.selectable_label(have && curname == format!("{c} - Interior"), format!("{c} - Interior")).clicked() { pick = Some(Some(c.clone())); } }
                }));
            });
            if let Some(p) = pick {
                if let Some(Value::Array(x)) = a.w.get_mut("travel_destinations") {
                    match p {
                        None => {
                            if row < x.len() {
                                x.remove(row);
                                self.clear_ai_travel(a.parent);
                            }
                        }
                        Some(c) if row == x.len() => x.push(json!({
                            "translation": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0], "cell": c
                        })),
                        Some(c) if w::gs(&x[row], "/cell") != c => {
                            self.clear_ai_travel(a.parent);
                            x[row]["cell"] = json!(c);
                            x[row]["translation"] = json!([0.0, 0.0, 0.0]);
                        }
                        Some(_) => {}
                    }
                }
            }
            if l.btn(ui, 614.0, y - 17.0, 144.0, 34.0, tl("Select Marker"), have) {
                if let Some(route) = a.w["travel_destinations"].get(row) {
                    self.select_travel_marker(a.parent, row, route);
                }
            }
        }
        if l.btn(ui, 274.0, 459.0, 36.0, 30.0, "‹", a.travel_page > 0) { a.travel_page -= 1; }
        l.labc_fit(ui, 343.0, 474.0, &format!("{}/{}", a.travel_page + 1, last_page + 1), 58.0);
        if l.btn(ui, 377.0, 459.0, 36.0, 30.0, "›", a.travel_page < last_page) { a.travel_page += 1; }
        let draft = self.r3.travel_draft.as_ref().filter(|d| d.owner == a.parent);
        if draft.is_some() { l.labc_fit(ui, 510.0, 509.0, tl("Click a surface in the Render Window, then press Return"), 476.0); }
        let selected = draft.and_then(|d| d.pos.map(|p| (d.row, p, d.rot)));
        if l.btn(ui, 614.0, 459.0, 144.0, 30.0, tl("Return"), selected.is_some()) {
            if let Some((row, pos, rot)) = selected {
                if let Some(d) = a.w["travel_destinations"].get_mut(row) {
                    d["translation"] = json!(pos);
                    d["rotation"] = json!(rot);
                }
                self.clear_ai_travel(a.parent);
            }
        }
    }

    pub(super) fn clear_ai_travel(&mut self, owner: u64) {
        if self.r3.travel_draft.as_ref().is_some_and(|d| d.owner == owner) {
            self.r3.clear_travel_draft();
        }
    }

    fn select_travel_marker(&mut self, owner: u64, row: usize, route: &Value) {
        let coords = |key| std::array::from_fn(|i| route[key].get(i).and_then(Value::as_f64).unwrap_or_default() as f32);
        let pos = coords("translation");
        let rot = coords("rotation");
        let name = route["cell"].as_str().unwrap_or_default();
        let cell = travel_cell(name, pos);
        let Some((f, r)) = self.r3_cell_winner(&cell) else {
            self.log(tl("Cell not found"));
            return;
        };
        self.r3.clear_travel_draft();
        self.r3.travel_draft = Some(TravelDraft {
            cell: cell.clone(), owner, row,
            pos: (name.is_empty() || pos != [0.0; 3]).then_some(pos),
            rot,
        });
        if self.r3.cell != Some((f, r)) { self.r3_load_cell(f, r); }
        self.r3.markers = true;
        self.goto_object(&cell, Focus::Travel);
    }
}

fn tl_pkg(t: &str) -> &'static str {
    match t { "Travel" => tl("Travel"), "Wander" => tl("Wander"), "Escort" => tl("Escort"), "Follow" => tl("Follow"), "Activate" => tl("Activate"), _ => "" }
}


#[cfg(test)]
mod travel_tests {
    use super::*;
    use mfrcs::core::PluginFile;

    #[test]
    fn selecting_an_unsaved_route_shows_its_own_marker() {
        let mut app = crate::app::audit_tests::app();
        let rec = app.files[0].insert_new(0, json!({
            "type": "Cell", "flags": "", "name": "Destination",
            "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
            "references": []
        })).unwrap();
        app.rebuild();
        let route = json!({"cell": "Destination", "translation": [200., 300., 400.], "rotation": [0., 0., 0.5]});
        app.r3.markers = false;
        app.select_travel_marker(42, 4, &route);
        assert_eq!(app.r3.cell, Some((0, rec)));
        assert!(app.r3.markers);
        let ctx = egui::Context::default();
        for _ in 0..5 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.render_window(ui));
            });
        }
        let marker = &app.r3.insts[app.r3.sel_last.unwrap()];
        assert_eq!(marker.id, "TravelMarker (AI)");
        assert_eq!(marker.pos, [200., 300., 400.]);
        assert_eq!(marker.rot, [0., 0., 0.5]);
        app.clear_ai_travel(42);
        assert!(app.r3.insts.iter().all(|i| i.id != "TravelMarker (AI)"));
    }

    #[test]
    #[ignore = "requires the local MFR master and marker mesh"]
    fn balmora_loads_the_real_travel_marker_mesh() {
        use super::super::{assets::Assets, r3edit::CellKey};
        let mut app = crate::app::audit_tests::app();
        app.assets = Assets::new("../../../".into());
        app.files = vec![PluginFile::open("../../../Data Files/Morrowind.esm", Some("windows-1251")).unwrap()];
        app.active = None;
        app.st.ext_radius = 1;
        app.rebuild();
        // Balmora's silt strider platform is in the adjacent exterior cell (-3, -3).
        let (f, r) = app.r3_cell_winner(&CellKey::Ext("-3,-2".into())).unwrap();
        app.r3_load_cell(f, r);
        let model = app.r3.insts.iter().find(|i| i.id == "TravelMarker").expect("Balmora travel marker").model;
        while app.r3_pump() {}
        assert!(!app.r3.models[model].parts.is_empty());
        assert!(app.r3.models[model].path.ends_with("marker_travel.nif"));
        assert_ne!(app.r3.models[model].parts, app.r3.models[1].parts);
    }

    #[test]
    fn thirteen_travel_destinations_survive_plugin_round_trip() {
        let mut app = crate::app::audit_tests::app();
        let mut npc = mfrcs::core::template(b"NPC_").unwrap();
        npc["id"] = json!("test_travel_npc");
        let destinations = (0..13).map(|i| json!({
            "cell": format!("Test destination {i}"),
            "translation": [i as f32 * 128.0, 0.0, 32.0],
            "rotation": [0.0, 0.0, 0.5]
        })).collect::<Vec<_>>();
        npc["travel_destinations"] = json!(destinations);
        let rec = app.files[0].insert_new(0, npc).unwrap();
        let routes = app.files[0].record_json(rec).unwrap()["travel_destinations"].clone();
        assert_eq!(routes.as_array().unwrap().len(), 13);
        let plugin = PluginFile::from_bytes("travel.esp", app.files[0].to_bytes(), Some("windows-1251")).unwrap();
        let npc = plugin.recs.iter().position(|r| r.id == "test_travel_npc").unwrap();
        assert_eq!(plugin.record_json(npc).unwrap()["travel_destinations"], routes);
    }
}
