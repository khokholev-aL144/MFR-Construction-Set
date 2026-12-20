//! окна Magic Effects / Sounds / Sound Gen в раскладке оригинального CS (координаты в «пикселях CS», масштабируются с окном)
use super::dialogs::Lay;
use super::i18n::tl;
use super::lists::{Row, SelWin, LK, SNDG_TYPES};
use super::lookups::SCHOOLS;
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, TextEdit, Ui, Vec2};
use mfrcs::core::*;
use serde_json::{json, Value};
use std::cmp::Ordering;

#[cfg(windows)]
mod snd {
    use std::sync::Mutex;
    static BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    #[link(name = "winmm")]
    extern "system" { fn PlaySoundA(psz: *const u8, hmod: *mut std::ffi::c_void, fdw: u32) -> i32; }
    /// проигрывает WAV из памяти (асинхронно)
    pub fn play(data: Vec<u8>) {
        let mut g = BUF.lock().unwrap();
        unsafe { PlaySoundA(std::ptr::null(), std::ptr::null_mut(), 0); }
        *g = data;
        unsafe { PlaySoundA(g.as_ptr(), std::ptr::null_mut(), 0x0004 | 0x0001 | 0x0002); }
    }
}
#[cfg(not(windows))]
mod snd { pub fn play(_d: Vec<u8>) {} }


fn cmp_f(a: &str, b: &str) -> Ordering { a.parse::<f64>().unwrap_or(0.0).partial_cmp(&b.parse::<f64>().unwrap_or(0.0)).unwrap_or(Ordering::Equal) }

/// сортирует строки по колонке (col = usize::MAX — порядок по умолчанию задаёт вызывающий)
pub fn apply_sort(rows: &mut [Row], lk: LK, sort: (usize, bool)) {
    let (col, desc) = sort;
    if col == usize::MAX { return; }
    rows.sort_by(|a, b| {
        let (x, y) = (&a.2[col], &b.2[col]);
        let o = match (lk, col) {
            (LK::SoundGen, 1) => { let i = |s: &str| SNDG_TYPES.iter().position(|t| *t == s).unwrap_or(99); i(x).cmp(&i(y)) }
            (LK::Sound, 2) | (LK::Mgef, 2) => cmp_f(x, y),
            _ => x.to_lowercase().cmp(&y.to_lowercase()),
        };
        // при равенстве — по остальным колонкам, чтобы порядок был стабильным и понятным
        let o = o.then_with(|| a.2.iter().zip(b.2.iter()).map(|(p, q)| p.to_lowercase().cmp(&q.to_lowercase())).find(|o| *o != Ordering::Equal).unwrap_or(Ordering::Equal));
        if desc { o.reverse() } else { o }
    });
}

/// таблица с кнопками-заголовками для сортировки; (выбор изменился, нажатая колонка)
fn stable(ui: &mut Ui, salt: &str, heads: &[(&str, f32)], rows: &[Row], filter: &str, sel: &mut Option<(usize, usize)>, sort: (usize, bool), height: f32, reveal: bool) -> (bool, Option<usize>) {
    let flt = filter.to_lowercase();
    let view: Vec<usize> = (0..rows.len()).filter(|&i| flt.is_empty() || rows[i].2.iter().any(|c| c.to_lowercase().contains(&flt))).collect();
    let mut changed = false;
    let mut clicked = None;
    let mut tb = egui_extras::TableBuilder::new(ui).id_salt(salt).striped(true).resizable(true).sense(Sense::click()).max_scroll_height(height).min_scrolled_height(height)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
    for (i, (_, wd)) in heads.iter().enumerate() {
        tb = if i + 1 == heads.len() { tb.column(egui_extras::Column::remainder().at_least(40.0).clip(true)) } else { tb.column(egui_extras::Column::initial(*wd).at_least(30.0).clip(true).resizable(true)) };
    }
    if reveal {
        if let Some(row) = view.iter().position(|&i| *sel == Some((rows[i].0, rows[i].1))) {
            tb = tb.scroll_to_row(row, Some(egui::Align::Center));
        }
    }
    tb.header(22.0, |mut h| {
        for (i, (n, _)) in heads.iter().enumerate() {
            h.col(|ui| {
                if i > 0 { ui.add_space(5.0); }
                let r = ui.add(egui::Button::new(RichText::new(*n).strong()).frame(false)).on_hover_text(tl("Click to sort by this column (click again to reverse)"));
                if r.clicked() { clicked = Some(i); }
                if sort.0 == i {
                    let c = Pos2::new(r.rect.right() + 8.0, r.rect.center().y);
                    let pts = if sort.1 { vec![c + Vec2::new(-4.0, -2.5), c + Vec2::new(4.0, -2.5), c + Vec2::new(0.0, 3.0)] } else { vec![c + Vec2::new(-4.0, 2.5), c + Vec2::new(4.0, 2.5), c + Vec2::new(0.0, -3.0)] };
                    ui.painter().add(egui::Shape::convex_polygon(pts, ui.visuals().text_color(), Stroke::NONE));
                }
            });
        }
    }).body(|body| {
        body.rows(19.0, view.len(), |mut row| {
            let r = &rows[view[row.index()]];
            row.set_selected(*sel == Some((r.0, r.1)));
            for (ci, c) in r.2.iter().take(heads.len()).enumerate() { row.col(|ui| { if ci > 0 { ui.add_space(5.0); } ui.add(egui::Label::new(c).selectable(false).truncate()); }); }
            if row.response().clicked() { *sel = Some((r.0, r.1)); changed = true; }
        });
    });
    (changed, clicked)
}

impl App {
    fn pick_file(&mut self, v: &mut Value, p: &str, kind: &str, exts: &[&str]) {
        let mut dlg = rfd::FileDialog::new().set_title(kind.to_string()).add_filter(kind, exts);
        if let Some(base) = self.assets.browse_dir(kind) { dlg = dlg.set_directory(base); }
        if let Some(f) = dlg.pick_file() {
            if let Some(rel) = self.assets.relative_file(kind, &f) {
                w::set(v, p, Value::String(rel));
            } else {
                self.log(super::i18n::tl("The file is outside the configured data directories."));
            }
        }
    }

    fn play_rel(&mut self, rel: &str) {
        if let Some(b) = self.assets.read("Sound", rel) { snd::play(b); }
    }

    /// превью текстуры/иконки в рамке (как в CS)
    fn tex_box(&mut self, ui: &mut Ui, l: &Lay, v: &Value, p: &str, kind: &str, x: f32, y: f32, sz: f32) {
        let rc = l.r(x, y, sz, sz);
        ui.painter().rect_filled(rc, 0.0, Color32::from_gray(20));
        ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
        let ctx = ui.ctx().clone();
        let rel = w::gs(v, p);
        if let Some(t) = self.assets.texture(&ctx, kind, &rel) {
            let s = t.size_vec2();
            let k = (rc.width() / s.x).min(rc.height() / s.y).min(4.0);
            let k = if kind == "Icons" && k >= 1.0 { k.floor() } else { k };
            ui.painter().image(t.id(), Rect::from_center_size(rc.center(), s * k), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
    }

    pub fn sel_cs(&mut self, ui: &mut Ui, s: &mut SelWin) -> bool {
        let lk = s.lk;
        let base: [f32; 2] = match lk { LK::Mgef => [1000.0, 545.0], LK::Sound => [780.0, 450.0], _ => [700.0, 450.0] };
        let l = Lay::begin(ui, base, 22.0);
        let mut close = false;
        let heads: Vec<(&str, f32)> = match lk {
            LK::Mgef => vec![(tl("Effect"), 160.0), (tl("School"), 80.0), (tl("Base Cost"), 60.0)],
            LK::Sound => vec![(tl("ID"), 150.0), (tl("Filename"), 190.0), (tl("Volume"), 60.0)],
            _ => vec![(tl("Creature"), 170.0), (tl("Type"), 90.0), (tl("SoundID"), 150.0)],
        };
        let lw = match lk { LK::Mgef => 330.0, LK::Sound => 480.0, _ => 440.0 };
        let sel_before = s.sel;
        // ----- левая часть: фильтр, таблица, кнопки -----
        l.lab(ui, 8.0, 20.0, tl("Filter:"));
        l.at(ui, 52.0, 9.0, lw - 44.0, 22.0, |ui, rw| { ui.add(TextEdit::singleline(&mut s.filter).desired_width(rw)); });
        let th = base[1] - 36.0 - 70.0;
        let rows = std::mem::take(&mut s.rows);
        let reveal = std::mem::take(&mut s.reveal);
        let (chg, clk) = l.atv(ui, 8.0, 36.0, lw, th, |ui, _| stable(ui, "selcs", &heads, &rows, &s.filter, &mut s.sel, s.sort, ui.available_height(), reveal));
        s.rows = rows;
        if let Some(c) = clk {
            s.sort = if s.sort.0 == c { (c, !s.sort.1) } else { (c, false) };
            apply_sort(&mut s.rows, lk, s.sort);
        }
        let by = 36.0 + th + 6.0;
        if lk != LK::Mgef && l.btn(ui, 8.0, by, 70.0, 24.0, tl("New"), true) {
            if let Some(mut v) = template(&lk.tag()) {
                if lk == LK::SoundGen { v["id"] = Value::String(String::new()); }
                s.orig = v.clone(); s.value = v; s.sel = None; s.is_new = true; s.err.clear();
            } else { s.err = (if super::i18n::is_ru() { "Для этого типа создание не поддерживается" } else { "Creating this type is not supported" }).into(); }
        }
        if lk != LK::Mgef && l.btn(ui, 84.0, by, 70.0, 24.0, tl("Delete"), s.sel.is_some()) { if let Some(x) = s.sel { self.confirm_delete = Some(x); } }
        if l.btn(ui, if lk == LK::Mgef { 8.0 } else { 160.0 }, by, if lk == LK::Mgef { 190.0 } else { 150.0 }, 24.0, tl("Default order"), s.sort.0 != usize::MAX) {
            s.sort = (usize::MAX, false);
            s.rows = self.sel_rows(lk);
        }
        let hint = match lk {
            LK::Sound => tl("Default order: as records are stored in the plugins (master files first). Click a column header to sort."),
            LK::SoundGen => tl("Default order: as records are stored in the plugins. '*' = no creature (default sound). Sort by Creature, Type or SoundID with the column headers."),
            _ => tl("Default order: by effect name. Click a column header to sort."),
        };
        l.atv(ui, 8.0, by + 28.0, lw, 36.0, |ui, _| { ui.add(egui::Label::new(RichText::new(hint).weak().small()).wrap()); });
        // выбор записи
        if chg {
            if let Some((f, r)) = s.sel {
                if f == usize::MAX {
                    // виртуальный эффект: готовим новую запись MGEF
                    if let (Some(mut v), Some((_, name))) = (template(b"MGEF"), super::lists::MGEF_VIRTUAL.iter().find(|x| x.0 == r)) {
                        w::set(&mut v, "/effect_id", Value::String(name.to_string()));
                        w::set(&mut v, "/data/school", Value::String("Conjuration".into()));
                        for (i, c) in [192, 192, 192].iter().enumerate() { w::set(&mut v, &format!("/data/color/{i}"), json!(c)); }
                        w::set(&mut v, "/data/speed", json!(1.0)); w::set(&mut v, "/data/size", json!(1.0)); w::set(&mut v, "/data/size_cap", json!(50.0));
                        s.orig = v.clone(); s.value = v; s.is_new = true; s.err.clear();
                    }
                } else if let Ok(v) = self.files[f].record_json(r) { s.value = v.clone(); s.orig = v; s.err.clear(); s.is_new = false; }
            }
            if lk == LK::Sound && s.sel != sel_before { let p = w::gs(&s.value, "/sound_path"); self.play_rel(&p); }
            if lk == LK::SoundGen && s.sel != sel_before { let snd = w::gs(&s.value, "/sound"); self.play_sound_id(&snd); }
        }
        // ----- правая часть -----
        let rx = lw + 22.0;
        let mut v = std::mem::take(&mut s.value);
        if v.is_null() {
            l.atv(ui, rx, 20.0, base[0] - rx - 8.0, 40.0, |ui, _| { ui.label(RichText::new(tl("Select a record on the left or press New")).weak()); });
        } else {
            match lk {
                LK::Sound => self.sound_cs(ui, &l, &mut v, s.is_new, rx, base),
                LK::SoundGen => self.sndg_cs(ui, &l, &mut v, rx, base),
                _ => self.mgef_cs(ui, &l, &mut v, rx, base),
            }
        }
        s.value = v;
        // ----- Save / Revert / OK -----
        let (bx, byy) = match lk { LK::Mgef => (rx, base[1] - 34.0), LK::Sound => (rx, base[1] - 74.0), _ => (rx, base[1] - 74.0) };
        let dirty = s.value != s.orig && !s.value.is_null();
        if !s.err.is_empty() { l.atv(ui, bx, byy - 22.0, base[0] - bx - 8.0, 20.0, |ui, _| { ui.colored_label(w::RED, &s.err); }); }
        if l.btn(ui, bx, byy, 90.0, 26.0, tl("Save"), dirty || s.is_new) { self.sel_save(s); }
        if l.btn(ui, bx + 96.0, byy, 90.0, 26.0, tl("Revert"), dirty) { s.value = s.orig.clone(); s.err.clear(); }
        let ok_x = base[0] - 98.0;
        if l.btn(ui, ok_x, base[1] - 34.0, 90.0, 26.0, tl("OK"), true) { close = true; }
        ui.allocate_rect(l.r(0.0, 0.0, base[0], base[1]), Sense::hover());
        l.finish(match lk { LK::Mgef => "MagicEffects", LK::Sound => "Sounds", _ => "SoundGen" });
        close
    }

    fn sound_cs(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, is_new: bool, rx: f32, base: [f32; 2]) {
        let rw = base[0] - rx - 8.0;
        l.lab(ui, rx, 24.0, tl("ID"));
        l.at(ui, rx + 70.0, 13.0, rw - 70.0, 22.0, |ui, w2| { ui.add_enabled_ui(is_new, |ui| w::text_lim(ui, v, "/id", w2, 31)); });
        l.lab(ui, rx, 62.0, tl("Sound file"));
        let cur = w::gs(v, "/sound_path");
        self.pick_btn(ui, l, v, "/sound_path", rx + 70.0, 46.0, rw - 70.0, 32.0, "Sound");
        if l.btn(ui, rx + 70.0, 84.0, 110.0, 24.0, tl("Play sound"), !cur.is_empty()) { self.play_rel(&cur); }
        let vol = w::gf(v, "/data/volume") / 255.0;
        let mut vf = vol as f32;
        l.lab(ui, rx, 132.0, tl("Volume"));
        l.at(ui, rx + 70.0, 121.0, 90.0, 22.0, |ui, _| { if ui.add(egui::DragValue::new(&mut vf).speed(0.01).range(0.0..=1.0).fixed_decimals(2)).on_hover_cursor(egui::CursorIcon::Text).changed() { w::set(v, "/data/volume", json!((vf * 255.0).round() as i64)); } });
        l.lab(ui, rx, 166.0, tl("Min Range"));
        l.num(ui, v, "/data/range/0", rx + 70.0, 166.0, 90.0);
        l.lab(ui, rx, 196.0, tl("Max Range"));
        l.num(ui, v, "/data/range/1", rx + 70.0, 196.0, 90.0);
    }

    fn sndg_cs(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, rx: f32, base: [f32; 2]) {
        let crea = self.ids(&[b"CREA"]);
        let sounds = self.ids(&[b"SOUN"]);
        let rw = base[0] - rx - 8.0;
        l.lab(ui, rx, 24.0, tl("Creature"));
        l.idc(ui, v, "/creature", &crea, rx + 70.0, 24.0, rw - 70.0);
        l.lab(ui, rx, 58.0, tl("Type"));
        l.at(ui, rx + 70.0, 47.0, rw - 70.0, 22.0, |ui, w2| { w::choice_s(ui, v, "/sound_gen_type", &SNDG_TYPES, w2); });
        l.lab(ui, rx, 92.0, tl("Sound"));
        l.idc(ui, v, "/sound", &sounds, rx + 70.0, 92.0, rw - 70.0);
        let cr = w::gs(v, "/creature");
        let id = format!("{}{:04}", if cr.is_empty() { "DEFAULT".to_string() } else { cr }, SNDG_TYPES.iter().position(|t| *t == w::gs(v, "/sound_gen_type")).unwrap_or(0));
        l.atv(ui, rx, 114.0, rw, 40.0, |ui, _| { ui.label(RichText::new(format!("{} {id}", tl("Record ID will be:"))).weak()); });
        let snd = w::gs(v, "/sound");
        if l.btn(ui, rx + 70.0, 130.0, 110.0, 24.0, tl("Play sound"), !snd.is_empty()) { self.play_sound_id(&snd); }
    }

    /// проигрывает звук по ID записи SOUN (последнее определение в загруженных файлах)
    pub(super) fn play_sound_id(&mut self, snd: &str) {
        let p = self.files.iter().enumerate().rev().find_map(|(fi, f)| f.recs.iter().position(|r| &r.tag == b"SOUN" && !r.deleted() && r.id.eq_ignore_ascii_case(snd)).and_then(|ri| self.files[fi].record_json(ri).ok())).map(|j| w::gs(&j, "/sound_path"));
        if let Some(p) = p { self.play_rel(&p); }
    }

    fn mgef_cs(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, rx: f32, base: [f32; 2]) {
        let sounds = self.ids(&[b"SOUN"]);
        let statics = self.ids(&[b"STAT"]);
        let sc: Vec<(&str, String)> = SCHOOLS.iter().map(|s| (*s, self.names.school(s))).collect();
        let mw = 385.0; // ширина левой колонки справа от списка
        l.lab(ui, rx, 20.0, tl("School"));
        l.cho(ui, v, "/data/school", &sc, rx + 50.0, 20.0, 140.0);
        l.lab(ui, rx + 205.0, 20.0, tl("Base Cost"));
        l.num(ui, v, "/data/base_cost", rx + 270.0, 20.0, 80.0);
        l.group(ui, rx, 40.0, mw, 46.0, tl("Creation Modes"));
        l.fl(ui, v, "/data/flags", "ALLOW_SPELLMAKING", tl("Spellmaking"), rx + 12.0, 66.0);
        l.fl(ui, v, "/data/flags", "ALLOW_ENCHANTING", tl("Enchanting"), rx + 150.0, 66.0);
        for (i, (title, p, kind, exts)) in [(tl("Particle Texture"), "/texture", "Textures", &["tga", "dds", "bmp"][..]), (tl("Effect Icon"), "/icon", "Icons", &["tga", "dds", "bmp"][..])].into_iter().enumerate() {
            let y = 94.0 + 84.0 * i as f32;
            l.group(ui, rx, y, mw, 78.0, title);
            self.tex_box(ui, l, v, p, kind, rx + 10.0, y + 18.0, 54.0);
            let _ = exts;
            // кнопка выбора файла с галочкой ручного ввода пути (красная подсветка, если файла нет), как на других формах
            self.pick_btn(ui, l, v, p, rx + 74.0, y + 24.0, mw - 86.0, 40.0, kind);
        }
        // Scale
        l.group(ui, rx, 262.0, 150.0, 104.0, tl("Scale"));
        for (i, (lb, p)) in [(tl("Speed X"), "/data/speed"), (tl("Size X"), "/data/size"), (tl("Size Cap"), "/data/size_cap")].into_iter().enumerate() {
            let yc = 290.0 + 24.0 * i as f32;
            l.lab(ui, rx + 10.0, yc, lb);
            l.num(ui, v, p, rx + 70.0, yc, 70.0);
        }
        // Lighting Effect
        let lx = rx + 158.0;
        l.group(ui, lx, 262.0, mw - 158.0, 104.0, tl("Lighting Effect"));
        for (i, c) in ["R", "G", "B"].iter().enumerate() {
            let yc = 290.0 + 24.0 * i as f32;
            l.lab(ui, lx + 10.0, yc, c);
            l.num(ui, v, &format!("/data/color/{i}"), lx + 28.0, yc, 50.0);
        }
        let comp = |v: &Value, i: usize| -> u8 { w::gf(v, &format!("/data/color/{i}")).clamp(0.0, 255.0) as u8 };
        let mut col = [comp(v, 0), comp(v, 1), comp(v, 2)];
        let sw = l.r(lx + 90.0, 280.0, 30.0, 30.0);
        ui.painter().rect_filled(sw, 2.0, Color32::from_rgb(col[0], col[1], col[2]));
        ui.painter().rect_stroke(sw, 2.0, Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
        let pid = ui.id().with("mgcolor");
        let mut btn_resp = None;
        l.at(ui, lx + 128.0, 282.0, 90.0, 26.0, |ui, _| { btn_resp = Some(ui.add(egui::Button::new(tl("Select Color")).truncate().min_size(Vec2::new(90.0 * l.r(0.0, 0.0, 1.0, 1.0).width(), 24.0 * l.r(0.0, 0.0, 1.0, 1.0).height())))); });
        if let Some(br) = btn_resp {
            if br.clicked() { ui.memory_mut(|m| m.toggle_popup(pid)); }
            egui::popup_below_widget(ui, pid, &br, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                let mut c = Color32::from_rgb(col[0], col[1], col[2]);
                if egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque) {
                    col = [c.r(), c.g(), c.b()];
                    for i in 0..3 { w::set(v, &format!("/data/color/{i}"), json!(col[i])); }
                }
            });
        }
        // неактивные флажки света из оригинала (в MGEF их нет)
        ui.add_enabled_ui(false, |ui| {
            for (i, t) in ["Fire", "Flicker", "Negative", "Dynamic"].iter().enumerate() {
                let (x, yc) = (lx + 90.0 + (i % 2) as f32 * 68.0, 328.0 + (i / 2) as f32 * 22.0);
                l.at(ui, x, yc - 11.0, 68.0, 22.0, |ui, _| { let mut f = false; ui.checkbox(&mut f, tl(t)); });
            }
        });
        // правая колонка: звуки и визуальные эффекты
        let cx = rx + mw + 12.0;
        let cw = base[0] - cx - 8.0;
        for (i, (t, sk, vk)) in [(tl("Casting Effects"), "/cast_sound", "/cast_visual"), (tl("Bolt Effects"), "/bolt_sound", "/bolt_visual"), (tl("Hit Effects"), "/hit_sound", "/hit_visual"), (tl("Area Effects"), "/area_sound", "/area_visual")].into_iter().enumerate() {
            let y = 8.0 + 98.0 * i as f32;
            l.group(ui, cx, y, cw, 90.0, t);
            l.lab(ui, cx + 8.0, y + 32.0, tl("Sound"));
            l.idc(ui, v, sk, &sounds, cx + 58.0, y + 32.0, cw - 66.0);
            l.lab(ui, cx + 8.0, y + 64.0, tl("Visual"));
            l.idc(ui, v, vk, &statics, cx + 58.0, y + 64.0, cw - 66.0);
            // как в оригинальном CS: пустые поля показывают значения по умолчанию (запись не меняется)
            let sch = w::gs(v, "/data/school");
            let (sn, vn) = match sch.as_str() {
                "Alteration" => ("Alteration", "Alteration"), "Conjuration" => ("Conjuration", "Conjure"),
                "Destruction" => ("Destruction", "Destruct"), "Illusion" => ("Illusion", "Illusion"),
                "Mysticism" => ("Mysticism", "Mysticism"), "Restoration" => ("Restoration", "Restoration"),
                _ => ("", ""),
            };
            let kind = ["Cast", "Bolt", "Hit", "Area"][i];
            let dflt = [
                (w::gs(v, sk).is_empty() && !sn.is_empty(), format!("{sn} {kind}"), y + 32.0),
                (w::gs(v, vk).is_empty() && !vn.is_empty(), if i == 2 { "VFX_DefaultHit".to_string() } else { format!("VFX_{vn}{kind}") }, y + 64.0),
            ];
            for (on, txt, yc) in dflt {
                if on {
                    l.ghost(ui, cx + 58.0 + 6.0, yc, &txt);
                }
            }
        }
        // описание
        let dy = 402.0;
        l.lab(ui, rx, dy, tl("Description:"));
        l.at(ui, rx, dy + 10.0, base[0] - rx - 8.0, 70.0, |ui, rw| { w::multiline(ui, v, "/description", rw, 3); });
    }
}
