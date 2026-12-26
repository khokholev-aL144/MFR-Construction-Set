//! диалоги записей объектов: раскладка 1:1 как в TES CS, всё масштабируется вместе с окном
use super::i18n::tl;
use super::lookups::{pretty_enum, ATTRS, EFFECTS, RANGES, SKILLS};
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Align, Align2, FontId, Layout, Pos2, Rect, RichText, Stroke, Ui, UiBuilder, Vec2};
use serde_json::{json, Value};
use std::rc::Rc;

/// базовый размер клиентской области (как у окна в CS) и высота поля
pub fn dialog_base(tag: &[u8; 4]) -> ([f32; 2], f32) {
    match &tag[..] {
        b"ACTI" => ([600.0, 215.0], 23.0),
        b"DOOR" => ([604.0, 245.0], 26.0),
        b"STAT" => ([548.0, 215.0], 32.0),
        b"APPA" => ([603.0, 240.0], 23.0),
        b"LOCK" | b"PROB" | b"REPA" => ([604.0, 195.0], 22.0),
        b"MISC" => ([604.0, 175.0], 22.0),
        b"WEAP" => ([596.0, 365.0], 22.0),
        b"ARMO" | b"CLOT" => ([610.0, 258.0], 15.0),
        b"BOOK" => ([630.0, 285.0], 15.0),
        b"CONT" => ([606.0, 250.0], 20.0),
        b"LIGH" => ([596.0, 440.0], 24.0),
        b"INGR" => ([615.0, 235.0], 20.0),
        b"BODY" => ([605.0, 275.0], 26.0),
        b"ALCH" => ([608.0, 248.0], 16.0),
        b"SPEL" => ([620.0, 380.0], 18.0),
        b"ENCH" => ([621.0, 405.0], 18.0),
        b"LEVI" => ([606.0, 230.0], 22.0),
        b"LEVC" => ([629.0, 230.0], 24.0),
        b"NPC_" => ([520.0, 520.0], 15.0),
        b"CREA" => ([505.0, 510.0], 19.0),
        _ => ([600.0, 400.0], 22.0),
    }
}

/// высота полоски «Закрепить» над формой записи
pub const PIN_H: f32 = 34.0;

pub fn dialog_size(tag: &[u8; 4]) -> [f32; 2] {
    let (b, fh) = dialog_base(tag);
    let k = (26.0 / fh).min(880.0 / b[1]).min(1500.0 / b[0]).max(1.0);
    // русские подписи длиннее английских: форму слегка растягиваем по ширине, поля и подписи получают больше места
    let stretch = if super::i18n::is_ru() { 1.2 } else { 1.0 };
    [(b[0] * k * stretch).round(), (b[1] * k).round() + PIN_H]
}

/// размер формы записи вместе с блоком Reference Data: блок снизу или (у NPC и существ) справа
pub fn rd_base(b: [f32; 2], tag: &[u8; 4], marker: bool) -> [f32; 2] {
    let k = super::refform::ref_blk(tag, marker);
    if k.side { [b[0] + k.w, b[1].max(k.h + 12.0)] } else { [b[0].max(k.w), b[1] + k.h] }
}

/// размер окна формы объекта из окна рендера: форма записи плюс блок Reference Data
pub fn dialog_size_rd(tag: &[u8; 4], marker: bool) -> [f32; 2] {
    let (b, fh) = dialog_base(tag);
    let b = rd_base(b, tag, marker);
    let k = (26.0 / fh).min(880.0 / b[1]).min(1500.0 / b[0]).max(1.0);
    let stretch = if super::i18n::is_ru() { 1.2 } else { 1.0 };
    [(b[0] * k * stretch).round(), (b[1] * k).round() + PIN_H]
}

const ARMOR_TYPES: [&str; 11] = ["Helmet", "Cuirass", "LeftPauldron", "RightPauldron", "Greaves", "Boots", "LeftGauntlet", "RightGauntlet", "Shield", "LeftBracer", "RightBracer"];
const CLOTH_TYPES: [&str; 10] = ["Pants", "Shoes", "Shirt", "Belt", "Robe", "RightGlove", "LeftGlove", "Skirt", "Ring", "Amulet"];
const WEAP_TYPES: [&str; 14] = ["ShortBladeOneHand", "LongBladeOneHand", "LongBladeTwoClose", "BluntOneHand", "BluntTwoClose", "BluntTwoWide", "SpearTwoWide", "AxeOneHand", "AxeTwoHand", "MarksmanBow", "MarksmanCrossbow", "MarksmanThrown", "Arrow", "Bolt"];
const BIPED: [&str; 25] = ["Head", "Hair", "Neck", "Chest", "Groin", "Skirt", "RightHand", "LeftHand", "RightWrist", "LeftWrist", "Shield", "RightForearm", "LeftForearm", "RightUpperArm", "LeftUpperArm", "RightFoot", "LeftFoot", "RightAnkle", "LeftAnkle", "RightKnee", "LeftKnee", "RightUpperLeg", "LeftUpperLeg", "RightPauldron", "LeftPauldron"];
const PARTS: [&str; 15] = ["Head", "Hair", "Neck", "Chest", "Groin", "Hand", "Wrist", "Forearm", "UpperArm", "Foot", "Ankle", "Knee", "UpperLeg", "Clavicle", "Tail"];
const BLOOD: [&str; 3] = ["Default (Red)", "Skeleton (White)", "Metal Sparks (Gold)"];
pub const ITEM_TAGS: [&[u8; 4]; 13] = [b"MISC", b"WEAP", b"ARMO", b"CLOT", b"BOOK", b"INGR", b"ALCH", b"APPA", b"LOCK", b"PROB", b"REPA", b"LIGH", b"LEVI"];

/// пункты выпадающего списка по алфавиту (по подписи на текущем языке); пустая подпись («нет») остаётся первой
fn by_name<'a>(mut o: Vec<(&'a str, String)>) -> Vec<(&'a str, String)> {
    o.sort_by_cached_key(|(_, l)| (!l.is_empty(), l.to_lowercase()));
    o
}

fn opts(l: &[&'static str]) -> Vec<(&'static str, String)> {
    l.iter().map(|s| (*s, pretty_enum(s))).collect()
}

/// положение нижних элементов диалога
pub struct Foot {
    pub persist: Option<(f32, f32)>,
    pub blocked: (f32, f32),
    pub save: (f32, f32, f32, f32),
    pub cancel: (f32, f32, f32, f32),
    pub save_label: &'static str,
}

thread_local! { static NO_W: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
thread_local! { pub static LAYOUT_LOG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// сетка в координатах CS: x, y, w, h в «пикселях оригинала», масштабируется под окно
pub struct Lay { o: Pos2, sx: f32, sy: f32, sz: f32, fh: f32, bw: f32, bh: f32, log: std::cell::RefCell<Vec<(Rect, bool, String)>>, blocked: std::cell::Cell<bool>, in_foot: std::cell::Cell<bool>, last_lab: std::cell::Cell<Rect> }

/// Размер шрифта форм в точках. Шрифт больше не зависит от размера окна (как в TES CS): масштаб интерфейса
/// (zoom в настройках) увеличивает его вместе со всем остальным, а меньше этого окно сделать нельзя
pub const FORM_FONT: f32 = 13.0;

thread_local! {
    /// самая большая потребность форм окна за кадр: (размер области формы, нужный для читаемого шрифта размер)
    pub static LAY_NEED: std::cell::Cell<Option<(Vec2, Vec2)>> = const { std::cell::Cell::new(None) };
}

/// во сколько раз нужно растянуть сетку формы (fh — высота поля в ее координатах), чтобы шрифт FORM_FONT в ней поместился
pub fn lay_kmin(fh: f32) -> f32 { FORM_FONT / (0.52 * fh) }

impl Lay {
    pub fn begin(ui: &mut Ui, base: [f32; 2], fh: f32) -> Lay {
        let r = ui.available_rect_before_wrap();
        let sx = r.width() / base[0];
        let sy = r.height() / base[1];
        let k = sx.min(sy);
        let kmin = lay_kmin(fh);
        let need = Vec2::new(base[0] * kmin, base[1] * kmin);
        LAY_NEED.with(|c| { let cur = c.get(); let over = |n: Vec2, a: Vec2| (n - a).max(Vec2::ZERO); if cur.map_or(true, |(a, n)| { let o1 = over(n, a); let o2 = over(need, r.size()); o2.x > o1.x || o2.y > o1.y }) { c.set(Some((r.size(), need))); } });
        let sz = FORM_FONT;
        let st = ui.style_mut();
        for (_, f) in st.text_styles.iter_mut() { f.size = sz; }
        st.spacing.item_spacing = Vec2::splat((2.0 * k).max(1.0));
        st.spacing.interact_size = Vec2::new(10.0, (fh * sy * 0.85).max(12.0));
        st.spacing.button_padding = Vec2::new(4.0 * k, 1.0 * k);
        st.spacing.icon_width = (fh * 0.62 * k).max(10.0);
        st.spacing.icon_spacing = 3.0 * k;
        Lay { o: r.min, sx, sy, sz, fh, bw: base[0], bh: base[1], log: Default::default(), blocked: Default::default(), in_foot: Default::default(), last_lab: std::cell::Cell::new(Rect::NOTHING) }
    }

    /// та же сетка с другой высотой поля (блок Reference Data одинаков у всех форм)
    pub fn sub(&self, fh: f32) -> Lay {
        let k = self.sx.min(self.sy);
        Lay { o: self.o, sx: self.sx, sy: self.sy, sz: FORM_FONT, fh, bw: self.bw, bh: self.bh, log: Default::default(), blocked: Default::default(), in_foot: Default::default(), last_lab: std::cell::Cell::new(Rect::NOTHING) }
    }
    pub fn apply_style(&self, ui: &mut Ui) {
        let k = self.sx.min(self.sy);
        let st = ui.style_mut();
        for (_, f) in st.text_styles.iter_mut() { f.size = self.sz; }
        st.spacing.item_spacing = Vec2::splat((2.0 * k).max(1.0));
        st.spacing.interact_size = Vec2::new(10.0, (self.fh * self.sy * 0.85).max(12.0));
        st.spacing.button_padding = Vec2::new(4.0 * k, 1.0 * k);
        st.spacing.icon_width = (self.fh * 0.62 * k).max(10.0);
        st.spacing.icon_spacing = 3.0 * k;
    }
    /// стрелки вверх/вниз у числового поля: +1, -1 или 0
    pub fn spin(&self, ui: &mut Ui, x: f32, y: f32, wd: f32, h: f32, salt: &str) -> i32 {
        let rc = self.r(x, y, wd, h);
        let on = ui.is_enabled() && !self.is_locked();
        let mut out = 0;
        let up = Rect::from_min_max(rc.min, Pos2::new(rc.max.x, rc.center().y));
        let dn = Rect::from_min_max(Pos2::new(rc.min.x, rc.center().y), rc.max);
        for (r, d) in [(up, 1), (dn, -1)] {
            let resp = ui.interact(r, ui.id().with(("spin", salt, d)), if on { egui::Sense::click() } else { egui::Sense::hover() });
            let dark = ui.visuals().dark_mode;
            ui.painter().rect_filled(r, 0.0, if dark { egui::Color32::from_gray(60) } else { egui::Color32::from_gray(225) });
            self.bevel(ui, r, !(on && resp.is_pointer_button_down_on()));
            let c = r.center();
            let (a, b) = (r.width() * 0.22, r.height() * 0.18);
            let col = if on { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
            let pts = if d > 0 { vec![c + Vec2::new(-a, b), c + Vec2::new(a, b), c + Vec2::new(0.0, -b)] } else { vec![c + Vec2::new(-a, -b), c + Vec2::new(a, -b), c + Vec2::new(0.0, b)] };
            ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
            if on && resp.clicked() { out = d; }
        }
        out
    }

    /// отладка вёрстки (переменная MFRCS_AUTOTEST): пишет в файл пересечения подписей и полей формы
    pub fn finish(&self, tag: &str) {
        if !LAYOUT_LOG.with(|c| c.get()) { return; }
        let Ok(path) = std::env::var("MFRCS_AUTOTEST") else { return };
        let log = self.log.borrow();
        let form = Rect::from_min_size(self.o, Vec2::new(self.bw * self.sx, self.bh * self.sy));
        let mut out = String::new();
        for (i, (a, ka, ta)) in log.iter().enumerate() {
            if !*ka {
                if a.max.x > form.max.x + 2.0 || a.min.x < form.min.x - 2.0 { out += &format!("{tag}\tOUT\t{ta}\n"); }
            }
            for (b, kb, tb) in log.iter().skip(i + 1) {
                if *ka && *kb { continue; }
                let ix = a.intersect(*b);
                if ix.width() > 3.0 && ix.height() > 4.0 {
                    let (la, lb) = (if *ka { "W" } else { ta.as_str() }, if *kb { "W" } else { tb.as_str() });
                    out += &format!("{tag}\t{la}\t{lb}\n");
                }
            }
        }
        if !out.is_empty() { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) { let _ = f.write_all(out.as_bytes()); } }
    }

    /// лёгкий объём как в оригинале: поле утоплено, кнопка выпуклая
    pub fn row_h(&self) -> f32 { self.fh * self.sy }
    fn table_row_h(&self) -> f32 { (self.fh * self.sy).clamp(20., 29.) }
    pub fn bevel(&self, ui: &Ui, rc: Rect, raised: bool) { w::bevel(ui.painter(), rc, raised, ui.visuals().dark_mode); }

    /// запись помечена Blocked: все поля формы недоступны для правки (кроме самого флажка Blocked, Save и Cancel), как в CS
    pub fn set_blocked(&self, b: bool) { self.blocked.set(b); }
    pub fn is_locked(&self) -> bool { self.blocked.get() && !self.in_foot.get() }

    pub fn r(&self, x: f32, y: f32, wd: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::new(self.o.x + x * self.sx, self.o.y + y * self.sy), Vec2::new(wd * self.sx, h * self.sy))
    }

    pub fn at<R>(&self, ui: &mut Ui, x: f32, y: f32, wd: f32, h: f32, f: impl FnOnce(&mut Ui, f32) -> R) -> R {
        let rc = self.r(x, y, wd, h);
        let (sz, hp) = (self.sz, rc.height());
        let locked = self.is_locked();
        let out = ui.scope_builder(UiBuilder::new().max_rect(rc).layout(Layout::left_to_right(Align::Center)), |ui| {
            if locked { ui.disable(); }
            // поле, кнопка и список в строке масштабируются вместе с формой: одинаковая высота и размер шрифта
            let st = ui.style_mut();
            st.spacing.interact_size.y = hp;
            st.spacing.item_spacing.x = 1.0;
            st.spacing.button_padding.y = 0.0;
            for t in [egui::TextStyle::Body, egui::TextStyle::Button] { st.text_styles.insert(t, FontId::proportional(sz)); }
            f(ui, rc.width())
        });
        if LAYOUT_LOG.with(|c| c.get()) && !NO_W.with(|c| c.replace(false)) { self.log.borrow_mut().push((out.response.rect, true, String::new())); }
        out.inner
    }

    pub fn atv<R>(&self, ui: &mut Ui, x: f32, y: f32, wd: f32, h: f32, f: impl FnOnce(&mut Ui, f32) -> R) -> R {
        let rc = self.r(x, y, wd, h);
        ui.scope_builder(UiBuilder::new().max_rect(rc).layout(Layout::top_down(Align::LEFT)), |ui| { ui.set_clip_rect(rc.intersect(ui.clip_rect())); f(ui, rc.width()) }).inner
    }

    fn txt(&self, ui: &mut Ui, x: f32, yc: f32, t: &str, a: Align2) {
        let c = if ui.is_enabled() && !self.is_locked() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
        let t = &super::i18n::tld(t);
        let rc = ui.painter().text(Pos2::new(self.o.x + x * self.sx, self.o.y + yc * self.sy), a, t, FontId::proportional(self.sz), c);
        if a == Align2::RIGHT_CENTER { self.last_lab.set(rc); }
        if LAYOUT_LOG.with(|c| c.get()) { self.log.borrow_mut().push((rc, false, t.to_string())); }
    }
    pub fn sz_font(&self) -> f32 { self.sz }
    pub fn lab(&self, ui: &mut Ui, x: f32, yc: f32, t: &str) { self.txt(ui, x, yc, t, Align2::LEFT_CENTER); }
    /// подпись, которая при нехватке места (maxw в пикселях CS) уменьшается, но не меньше 70%
    pub fn lab_fit(&self, ui: &mut Ui, x: f32, yc: f32, t: &str, maxw: f32) {
        let t = &super::i18n::tld(t);
        let c = if ui.is_enabled() && !self.is_locked() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
        let full = ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(self.sz), c).size().x;
        let k = (maxw * self.sx / full.max(1.0)).clamp(0.7, 1.0);
        let rc = ui.painter().text(Pos2::new(self.o.x + x * self.sx, self.o.y + yc * self.sy), Align2::LEFT_CENTER, t, FontId::proportional(self.sz * k), c);
        if LAYOUT_LOG.with(|c| c.get()) { self.log.borrow_mut().push((rc, false, t.to_string())); }
    }
    pub fn labr(&self, ui: &mut Ui, x: f32, yc: f32, t: &str) { self.txt(ui, x, yc, t, Align2::RIGHT_CENTER); }
    pub fn labc(&self, ui: &mut Ui, x: f32, yc: f32, t: &str) { self.txt(ui, x, yc, t, Align2::CENTER_CENTER); }

    pub fn ed(&self, ui: &mut Ui, v: &mut Value, p: &str, x: f32, yc: f32, wd: f32, lim: usize) -> bool {
        let lab = self.last_lab.get();
        let c = self.at(ui, x, yc - self.fh / 2.0, wd, self.fh, |ui, rw| if lim > 0 { w::text_lim(ui, v, p, rw, lim) } else { w::text(ui, v, p, rw) });
        // text_lim сам рисует фаску поля; вторая рамка поверх давала двойной контур и съедала край первой буквы
        // слишком длинный ID / имя: красное «N/31» слева от подписи поля (справа места нет, там соседние элементы формы)
        if lim > 0 {
            let n = w::len_at(v, p);
            if n > lim {
                let fr = self.r(x, yc - self.fh / 2.0, wd, self.fh);
                let right = if lab.is_positive() && (lab.center().y - fr.center().y).abs() < fr.height() && fr.min.x - lab.max.x < 14.0 * self.sx { lab.min.x - 3.0 } else { fr.min.x - 3.0 };
                ui.painter().text(Pos2::new(right, fr.center().y), Align2::RIGHT_CENTER, format!("{n}/{lim}"), FontId::proportional(self.sz * 0.9), w::RED);
            }
        }
        c
    }
    pub fn num(&self, ui: &mut Ui, v: &mut Value, p: &str, x: f32, yc: f32, wd: f32) -> bool {
        self.at(ui, x, yc - self.fh / 2.0, wd, self.fh, |ui, rw| w::num(ui, v, p, rw))
    }
    pub fn cho(&self, ui: &mut Ui, v: &mut Value, p: &str, o: &[(&str, String)], x: f32, yc: f32, wd: f32) -> bool {
        self.at(ui, x, yc - self.fh / 2.0, wd, self.fh, |ui, rw| w::choice(ui, v, p, o, rw))
    }
    /// серый текст-подсказка поверх пустого поля (значение по умолчанию, запись не меняется)
    pub fn ghost(&self, ui: &Ui, x: f32, yc: f32, t: &str) {
        let r = self.r(x, yc, 1.0, 1.0);
        ui.painter().text(egui::pos2(r.left(), r.top()), egui::Align2::LEFT_CENTER, t, FontId::proportional(self.sz), ui.visuals().weak_text_color());
    }
    pub fn idc(&self, ui: &mut Ui, v: &mut Value, p: &str, o: &[String], x: f32, yc: f32, wd: f32) -> bool {
        self.at(ui, x, yc - self.fh / 2.0, wd, self.fh, |ui, rw| w::id_combo(ui, v, p, o, rw))
    }
    /// выбор записи без пустого значения (раса, класс)
    pub fn idc_req(&self, ui: &mut Ui, v: &mut Value, p: &str, o: &[String], x: f32, yc: f32, wd: f32) -> bool {
        self.at(ui, x, yc - self.fh / 2.0, wd, self.fh, |ui, rw| w::id_combo_req(ui, v, p, o, rw))
    }
    /// ширина флажка с подписью в единицах формы (квадрат, отступ и текст)
    pub fn check_w(&self, ui: &Ui, label: &str) -> f32 {
        let t = super::i18n::tld(label);
        let tw = ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(self.sz), egui::Color32::WHITE).size().x;
        (tw + ui.spacing().icon_width + ui.spacing().icon_spacing + 2.0) / self.sx
    }
    /// для проверки вёрстки: настоящая занятая флажком область (а не вся ячейка под него)
    fn log_check(&self, ui: &Ui, label: &str, x: f32, yc: f32) {
        if !LAYOUT_LOG.with(|c| c.get()) || label.is_empty() { return; }
        let rc = self.r(x, yc - self.fh / 2.0, self.check_w(ui, label), self.fh).shrink2(Vec2::new(0.0, 3.0));
        self.log.borrow_mut().push((rc, false, format!("[x] {}", super::i18n::tld(label))));
        NO_W.with(|c| c.set(true));
    }
    pub fn fl(&self, ui: &mut Ui, v: &mut Value, p: &str, name: &str, label: &str, x: f32, yc: f32) -> bool {
        self.log_check(ui, label, x, yc);
        self.at(ui, x, yc - self.fh / 2.0, 260.0, self.fh, |ui, _| w::flag(ui, v, p, name, label))
    }
    pub fn fl_inv(&self, ui: &mut Ui, v: &mut Value, p: &str, name: &str, label: &str, x: f32, yc: f32) -> bool {
        self.log_check(ui, label, x, yc);
        self.at(ui, x, yc - self.fh / 2.0, 260.0, self.fh, |ui, _| w::flag_inv(ui, v, p, name, label))
    }
    /// флажок с подписью слева (так в CS у Female / Essential / Respawn и т.п.)
    pub fn flr(&self, ui: &mut Ui, v: &mut Value, p: &str, name: &str, label: &str, xl: f32, _xb: f32, yc: f32) -> bool {
        let label = &super::i18n::tld(label);
        let c = if ui.is_enabled() && !self.is_locked() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
        let wd = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(self.sz), c).size().x / self.sx;
        self.lab(ui, xl, yc, label);
        self.at(ui, xl + wd + 5.0, yc - self.fh / 2.0, 30.0, self.fh, |ui, _| w::flag(ui, v, p, name, ""))
    }
    /// ряд флажков с подписью слева (Essential / Corpses Persist / Respawn): каждый стоит на своем месте из CS,
    /// но если длинная (русская) подпись не помещается, следующий сдвигается вправо, а при нехватке места до x_end шрифт ряда чуть уменьшается
    pub fn flr_row(&self, ui: &mut Ui, v: &mut Value, p: &str, items: &[(&str, &str, f32)], yc: f32, x_end: f32) {
        let c = if ui.is_enabled() && !self.is_locked() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
        let boxw = (ui.spacing().icon_width + 2.0) / self.sx;
        let widths: Vec<f32> = items.iter().map(|(_, lb, _)| ui.painter().layout_no_wrap(super::i18n::tld(lb).to_string(), FontId::proportional(self.sz), c).size().x / self.sx).collect();
        let place = |k: f32| { let mut xs = Vec::new(); let mut end = f32::MIN; for (i, (_, _, xl)) in items.iter().enumerate() { let x = xl.max(end + 8.0); xs.push(x); end = x + widths[i] * k + 4.0 + boxw; } (xs, end) };
        let mut k = 1.0;
        let (mut xs, mut end) = place(k);
        while end > x_end && k > 0.76 { k -= 0.04; (xs, end) = place(k); }
        for (i, (name, lb, _)) in items.iter().enumerate() {
            let t = super::i18n::tld(lb);
            let rc = ui.painter().text(Pos2::new(self.o.x + xs[i] * self.sx, self.o.y + yc * self.sy), Align2::LEFT_CENTER, &t, FontId::proportional(self.sz * k), c);
            if LAYOUT_LOG.with(|c| c.get()) { self.log.borrow_mut().push((rc, false, t.to_string())); }
            let bx = xs[i] + widths[i] * k + 4.0;
            // "/путь:ФЛАГ" — флажок из другого поля (Corpses Persist у NPC и существ — флаг записи PERSISTENT)
            let (pp, nm) = name.split_once(':').filter(|x| x.0.starts_with('/')).unwrap_or((p, name));
            self.at(ui, bx, yc - self.fh / 2.0, boxw + 2.0, self.fh, |ui, _| w::flag(ui, v, pp, nm, ""));
        }
    }
    /// подпись, прижатая вправо к x; если не помещается в maxw (единицы формы), шрифт уменьшается, но не меньше 72%
    pub fn labr_fit(&self, ui: &mut Ui, x: f32, yc: f32, t: &str, maxw: f32) { self.txt_fit(ui, x, yc, t, Align2::RIGHT_CENTER, maxw); }
    pub fn labc_fit(&self, ui: &mut Ui, x: f32, yc: f32, t: &str, maxw: f32) { self.txt_fit(ui, x, yc, t, Align2::CENTER_CENTER, maxw); }
    fn txt_fit(&self, ui: &mut Ui, x: f32, yc: f32, t: &str, a: Align2, maxw: f32) {
        let t = &super::i18n::tld(t);
        let c = if ui.is_enabled() && !self.is_locked() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
        let full = ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(self.sz), c).size().x;
        let k = (maxw * self.sx / full.max(1.0)).clamp(0.72, 1.0);
        let rc = ui.painter().text(Pos2::new(self.o.x + x * self.sx, self.o.y + yc * self.sy), a, t, FontId::proportional(self.sz * k), c);
        if a == Align2::RIGHT_CENTER { self.last_lab.set(rc); }
        if LAYOUT_LOG.with(|c| c.get()) { self.log.borrow_mut().push((rc, false, t.to_string())); }
    }
    /// флажок, подпись которого должна уместиться в maxw (единицы формы)
    pub fn fl_fit(&self, ui: &mut Ui, v: &mut Value, p: &str, name: &str, label: &str, x: f32, yc: f32, maxw: f32) -> bool {
        let need = self.check_w(ui, label);
        let k = (maxw / need.max(1.0)).clamp(0.72, 1.0);
        if LAYOUT_LOG.with(|c| c.get()) {
            let rc = self.r(x, yc - self.fh / 2.0, need * k, self.fh).shrink2(Vec2::new(0.0, 3.0));
            self.log.borrow_mut().push((rc, false, format!("[x] {}", super::i18n::tld(label))));
            NO_W.with(|c| c.set(true));
        }
        let sz = self.sz * k;
        self.at(ui, x, yc - self.fh / 2.0, maxw.max(need * k), self.fh, |ui, _| {
            for t in [egui::TextStyle::Body, egui::TextStyle::Button] { ui.style_mut().text_styles.insert(t, FontId::proportional(sz)); }
            w::flag(ui, v, p, name, label)
        })
    }
    pub fn cb(&self, ui: &mut Ui, v: &mut Value, p: &str, label: &str, x: f32, yc: f32) -> bool {
        self.log_check(ui, label, x, yc);
        self.at(ui, x, yc - self.fh / 2.0, 260.0, self.fh, |ui, _| w::check(ui, v, p, label))
    }
    pub fn btn(&self, ui: &mut Ui, x: f32, y: f32, wd: f32, h: f32, t: &str, enabled: bool) -> bool {
        let t = &super::i18n::tld(t);
        let sz = Vec2::new(wd * self.sx, h * self.sy);
        // длинная (русская) надпись сначала чуть уменьшается (до 78%), и только потом обрезается
        let full = ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(self.sz), egui::Color32::WHITE).size().x;
        let avail = (sz.x - 2.0 * ui.spacing().button_padding.x - 2.0).max(10.0);
        let fs = if full > avail { (self.sz * avail / full).max(self.sz * 0.78) } else { self.sz };
        let c = self.at(ui, x, y, wd, h, |ui, _| ui.add_enabled(enabled, egui::Button::new(RichText::new(t.as_str()).size(fs)).truncate().min_size(sz)).clicked());
        self.bevel(ui, self.r(x, y, wd, h), true); c
    }
    /// кнопка с длинным текстом (путь к файлу): текст сначала слегка уменьшается, потом обрезается слева («…\\имя.nif»); полный текст в подсказке
    pub fn btn_fit(&self, ui: &mut Ui, x: f32, y: f32, wd: f32, h: f32, t: &str, enabled: bool) -> bool {
        self.btn_path(ui, x, y, wd, h, t, enabled, None, None)
    }
    /// то же с цветом надписи и своей подсказкой
    pub fn btn_path(&self, ui: &mut Ui, x: f32, y: f32, wd: f32, h: f32, t: &str, enabled: bool, color: Option<egui::Color32>, hint: Option<&str>) -> bool {
        let sz = Vec2::new(wd * self.sx, h * self.sy);
        let avail = (wd * self.sx - 10.0).max(10.0);
        let col = ui.visuals().text_color();
        let measure = |s: &str, fs: f32| ui.painter().layout_no_wrap(s.to_string(), FontId::proportional(fs), col).size().x;
        let mut fs = self.sz;
        let full = measure(t, fs);
        if full > avail { fs = (self.sz * avail / full).max(self.sz * 0.8); }
        let mut txt = t.to_string();
        if measure(&txt, fs) > avail {
            let chars: Vec<char> = t.chars().collect();
            let mut start = 1;
            while start < chars.len() { let cand: String = std::iter::once('\u{2026}').chain(chars[start..].iter().copied()).collect(); if measure(&cand, fs) <= avail { txt = cand; break; } start += 1; }
        }
        let cut = txt != t;
        let c = self.at(ui, x, y, wd, h, |ui, _| {
            let mut text = RichText::new(txt).size(fs);
            if let Some(color) = color { text = text.color(color); }
            let r = ui.add_enabled(enabled, egui::Button::new(text).truncate().min_size(sz));
            let r = if let Some(hint) = hint { r.on_hover_text(hint) } else if cut || fs < self.sz { r.on_hover_text(t) } else { r };
            r.clicked()
        });
        self.bevel(ui, self.r(x, y, wd, h), true); c
    }
    pub fn group(&self, ui: &mut Ui, x: f32, y: f32, wd: f32, h: f32, title: &str) {
        let rc = self.r(x, y, wd, h);
        let col = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let tc = ui.visuals().text_color();
        let top = rc.min.y + self.sz * 0.6;
        // «вытравленная» рамка: тёмная линия и светлая под ней
        let fr = Rect::from_min_max(Pos2::new(rc.min.x, top), rc.max);
        let light = if ui.visuals().dark_mode { egui::Color32::from_gray(70) } else { egui::Color32::WHITE };
        ui.painter().rect_stroke(fr.translate(Vec2::splat(1.0)), 0.0, Stroke::new(1.0, light), egui::StrokeKind::Inside);
        ui.painter().rect_stroke(fr, 0.0, Stroke::new(1.0, col), egui::StrokeKind::Inside);
        if !title.is_empty() {
            let g = ui.painter().layout_no_wrap(super::i18n::tld(title), FontId::proportional(self.sz), tc);
            let pos = Pos2::new(rc.min.x + 6.0 * self.sx, rc.min.y);
            ui.painter().rect_filled(Rect::from_min_size(pos - Vec2::new(2.0, 0.0), g.size() + Vec2::new(4.0, 0.0)), 0.0, ui.visuals().panel_fill);
            ui.painter().galley(pos, g, tc);
        }
    }

    /// сообщение об ошибке — плашка по нижнему краю диалога поверх формы
    pub fn err_bar(&self, ui: &mut Ui, err: &str) {
        if err.is_empty() { return; }
        let rc = self.r(0.0, self.bh - 22.0, self.bw, 22.0);
        let dark = ui.visuals().dark_mode;
        ui.painter().rect_filled(rc, 0.0, if dark { egui::Color32::from_rgb(70, 30, 30) } else { egui::Color32::from_rgb(255, 232, 232) });
        ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, w::RED), egui::StrokeKind::Inside);
        ui.painter().with_clip_rect(rc).text(Pos2::new(rc.min.x + 6.0 * self.sx, rc.center().y), Align2::LEFT_CENTER, err, FontId::proportional(self.sz), w::RED);
    }
    /// пустое недоступное поле (когда нечего редактировать)
    pub fn blank(&self, ui: &mut Ui, x: f32, yc: f32, wd: f32) {
        let rc = self.r(x, yc - self.fh / 2.0, wd, self.fh);
        ui.painter().rect_filled(rc, 0.0, ui.visuals().extreme_bg_color.gamma_multiply(0.6));
        self.bevel(ui, rc, false);
    }

    /// нижняя строка: References Persist / Blocked / Save / Cancel; возвращает (save, cancel)
    pub fn footer(&self, ui: &mut Ui, v: &mut Value, f: &Foot, err: &str) -> (bool, bool) {
        if let Some((x, y)) = f.persist { self.fl(ui, v, "/flags", "PERSISTENT", tl("References Persist"), x, y); }
        // Blocked, Save и Cancel остаются доступными и у заблокированной записи
        self.in_foot.set(true);
        let (mut bx, by) = f.blocked;
        let bw = self.check_w(ui, tl("Blocked"));
        for b in [f.save, f.cancel] {
            let same_row = by + self.fh / 2.0 > b.1 && by - self.fh / 2.0 < b.1 + b.3;
            if same_row && bx < b.0 && bx + bw > b.0 - 4.0 { bx = (b.0 - 6.0 - bw).max(4.0); }
        }
        self.fl(ui, v, "/flags", "BLOCKED", tl("Blocked"), bx, by);
        let s = self.btn(ui, f.save.0, f.save.1, f.save.2, f.save.3, tl(f.save_label), true);
        let c = self.btn(ui, f.cancel.0, f.cancel.1, f.cancel.2, f.cancel.3, tl("Cancel"), true);
        self.in_foot.set(false);
        self.err_bar(ui, err);
        (s, c)
    }
}

impl App {
    /// поле выбора файла из Data Files (Meshes / Icons): кнопка с диалогом выбора или, по галочке справа, ручной ввод пути.
    /// При переключении путь не теряется. Введённый вручную путь принимается только если файл существует; пока человек печатает, поле не мешает
    /// кнопка «...» рядом с полем Enchanting: открывает форму привязанного зачарования
    pub fn ench_btn(&mut self, ui: &mut Ui, l: &Lay, v: &Value, x: f32, yc: f32, wd: f32) {
        let id = w::gs(v, "/enchanting");
        let ok = !id.is_empty() && self.find_winner(b"ENCH", &id).is_some();
        if l.btn(ui, x, yc - l.fh / 2.0, wd, l.fh, "...", ok) { self.want_open = Some((*b"ENCH", id)); }
    }
    pub fn pick_btn(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, p: &str, x: f32, y: f32, wd: f32, h: f32, kind: &str) {
        // высота кнопок меша/иконки одинакова на всех формах (как у ингредиента: 1.65 высоты поля); центр кнопки остаётся на прежнем месте
        let (y, h) = (y + (h - l.fh * 1.65) / 2.0, l.fh * 1.65);
        #[derive(Clone, Default)]
        struct PathFld { manual: bool, draft: String, bad: Option<String>, reported: bool }
        let key = egui::Id::new(("pathfld", ui.id(), p));
        let mut st: PathFld = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        let cur = w::gs(v, p);
        let ck = (h * 0.62).clamp(9.0, 15.0);
        let mw = wd - ck - 3.0;
        // галочка «ввести путь вручную» внутри правого края поля
        let was = st.manual;
        let crc = l.r(x + wd - ck - 1.0, y + (h - ck) / 2.0, ck, ck);
        let mut manual = st.manual;
        ui.scope_builder(egui::UiBuilder::new().max_rect(crc), |ui| {
            ui.spacing_mut().icon_width = crc.height();
            ui.spacing_mut().interact_size = Vec2::splat(crc.height());
            ui.add(egui::Checkbox::without_text(&mut manual)).on_hover_text(tl("Type the path manually"));
        });
        if manual != was {
            if !manual && st.bad.is_some() {
                let m = st.bad.clone().unwrap_or_default();
                ui.data_mut(|d| d.insert_temp(egui::Id::new(("pathnote", ui.id())), format!("{m}. {}", tl("Previous path kept"))));
            }
            st.manual = manual; st.draft = cur.clone(); st.bad = None; st.reported = false;
        }
        if !st.manual {
            let shown = if cur.is_empty() { format!("({})", super::i18n::tld(kind)) } else { cur };
            if l.btn_fit(ui, x, y, mw, h, &shown, true) {
                if matches!(kind, "Meshes" | "Icons") { ui.data_mut(|d| { let k = key.with("menu"); let o = d.get_temp::<bool>(k).unwrap_or(false); d.insert_temp(k, !o); }); }
                else { self.pick_file_dialog(v, p, kind); }
            }
            // меню кнопки меша: выбрать файл или открыть модель в NifSkope
            let mk = key.with("menu");
            if ui.data(|d| d.get_temp::<bool>(mk)).unwrap_or(false) {
                let br = l.r(x, y, mw, h);
                let mut close = false;
                let ar = egui::Area::new(key.with("menuarea")).order(egui::Order::Foreground).fixed_pos(Pos2::new(br.min.x, br.max.y)).show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        let bw = br.width().max(180.0) - 16.0;
                        ui.set_min_width(bw);
                        if ui.add(egui::Button::new(tl("Choose file...")).min_size(Vec2::new(bw, 0.0))).clicked() { self.pick_file_dialog(v, p, kind); close = true; }
                        if kind == "Icons" {
                            let path = w::gs(v, p);
                            let has = !path.is_empty();
                            if ui.add_enabled(has, egui::Button::new(tl("Open icon preview")).min_size(Vec2::new(bw, 0.))).clicked() {
                                self.open_dlg("Icon preview", [380., 380.], Kind::IconPreview(path.clone()));
                                close = true;
                            }
                            if ui.add_enabled(has, egui::Button::new(tl("Show in folder")).min_size(Vec2::new(bw, 0.))).clicked() {
                                self.show_in_folder(kind, &path);
                                close = true;
                            }
                            let ready = std::path::Path::new(&self.st.image_editor).is_file();
                            if ui.add_enabled(ready && has, egui::Button::new(tl("Open in image editor")).min_size(Vec2::new(bw, 0.)))
                                .on_disabled_hover_text(tl("Select an image editor in Preferences")).clicked()
                            {
                                self.open_in_image_editor(&path);
                                close = true;
                            }
                            return;
                        }
                        let ns = super::ui::find_nifskope(&self.st.nifskope);
                        let has = !w::gs(v, p).is_empty();
                        let r = ui.add_enabled(ns.is_some() && has, egui::Button::new(tl("Open in NifSkope")).min_size(Vec2::new(bw, 0.0)));
                        let r = if ns.is_none() { r.on_disabled_hover_text(tl("NifSkope not found (set the path in Preferences)")) } else if !has { r.on_disabled_hover_text(tl("No model selected")) } else { r };
                        if r.clicked() { if let Some(ns) = ns { self.open_in_nifskope(&ns, &w::gs(v, p)); } close = true; }
                        let r = ui.add_enabled(has, egui::Button::new(tl("Show in folder")).min_size(Vec2::new(bw, 0.0)));
                        if r.on_disabled_hover_text(tl("No model selected")).clicked() { self.show_in_folder(kind, &w::gs(v, p)); close = true; }
                    });
                });
                let pressed_out = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !ar.response.rect.contains(q) && !br.contains(q)));
                if close || pressed_out || ui.input(|i| i.key_pressed(egui::Key::Escape)) { ui.data_mut(|d| d.insert_temp(mk, false)); }
            }
        } else {
            let editing_id = key.with("edit");
            let focused = ui.memory(|m| m.has_focus(editing_id));
            if !focused && st.bad.is_none() && st.draft != cur { st.draft = cur.clone(); } // значение поменялось снаружи
            let red = st.bad.is_some();
            let (ch, lost) = l.at(ui, x, y, mw, h, |ui, rw| {
                let mut te = egui::TextEdit::singleline(&mut st.draft).id(editing_id).desired_width(rw).vertical_align(Align::Center).hint_text(super::i18n::tld(kind));
                if red { te = te.text_color(w::RED); }
                ui.set_min_height(ui.max_rect().height().max(ui.spacing().interact_size.y));
                let r = w::sunken(ui, te.min_size(Vec2::new(0.0, ui.max_rect().height())));
                if red { ui.painter().rect_stroke(r.rect, 2.0, Stroke::new(1.0, w::RED), egui::StrokeKind::Inside); }
                (r.changed(), r.lost_focus())
            });
            if ch || (lost && st.bad.is_none() && st.draft != cur) {
                // длина пути в плагине не ограничена 31 символом, как у ID; верхняя граница - 255 (MAX_PATH Windows - запас)
                let res = if st.draft.chars().count() > 255 { Err("toolong:".to_string()) } else { self.assets.resolve(kind, &st.draft) };
                match res {
                    Ok(rel) => { if rel != cur { w::set(v, p, Value::String(rel)); } st.bad = None; st.reported = false; }
                    Err(m) => {
                        let msg = if m.starts_with("toolong:") { tl("Path is too long (255 characters max)").to_string() } else if let Some(k) = m.strip_prefix("outside:") { format!("{} Data Files\\{k}", tl("Path must be inside")) } else { format!("{}: Data Files\\{}", tl("File not found"), m.trim_start_matches("notfound:")) };
                        st.bad = Some(msg); st.reported = false;
                    }
                }
            }
            if lost && st.bad.is_some() { st.reported = true; }
        }
        // ошибку показываем после ухода из поля или при попытке сохранить; пока идёт ввод — не мешаем
        if let Some(m) = st.bad.clone() {
            ui.data_mut(|d| {
                let k = egui::Id::new(("pathbad", ui.id()));
                let mut list: Vec<(String, bool)> = d.get_temp(k).unwrap_or_default();
                list.push((m, st.reported)); d.insert_temp(k, list);
            });
        }
        ui.data_mut(|d| d.insert_temp(key, st));
    }

    pub fn pick_file_dialog(&mut self, v: &mut Value, p: &str, kind: &str) {
        let mut dlg = rfd::FileDialog::new().set_title(super::i18n::tld(kind));
        if let Some(base) = self.assets.browse_dir(kind) { dlg = dlg.set_directory(base); }
        dlg = if kind == "Meshes" { dlg.add_filter("NIF", &["nif"]) } else if kind == "Sound" { dlg.add_filter("Sound", &["wav", "mp3"]) } else { dlg.add_filter("Icon", &["tga", "dds", "bmp"]) };
        if let Some(f) = dlg.pick_file() {
            if let Some(rel) = self.assets.relative_file(kind, &f) {
                w::set(v, p, Value::String(rel));
            } else {
                let roots: Vec<String> = self.assets.roots().iter().map(|r| r.join(kind).display().to_string()).collect();
                self.log(format!("{} {} — {} {}", tl("The file is outside the configured data directories."), f.display(), tl("compared with:"), roots.join("; ")));
            }
        }
    }

    /// показывает назначенный файл в проводнике (выделенным); если он в BSA — выделяет архив и пишет об этом
    pub(super) fn show_in_folder(&mut self, kind: &str, rel: &str) {
        let mut cands = vec![rel.to_string()];
        if kind != "Meshes" {
            if let Some((stem, _)) = rel.rsplit_once('.') { for ext in ["tga", "dds", "bmp"] { cands.push(format!("{stem}.{ext}")); } }
        }
        let target = if let Some(p) = cands.iter().find_map(|c| self.assets.loose(kind, c)) { p } else if let Some(bsa) = cands.iter().find_map(|c| self.assets.archive_of(kind, c)) {
            self.log(format!("{} {}", tl("The file is inside the archive"), bsa.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
            bsa
        } else { self.log(tl("File not found")); return };
        show_file(&target);
    }

    /// открывает модель в NifSkope: файл с диска как есть, из BSA - временной копией
    fn open_in_nifskope(&mut self, exe: &std::path::Path, rel: &str) {
        let path = if let Some(loose) = self.assets.loose("Meshes", rel) { loose } else {
            let Some(bytes) = self.assets.read("Meshes", rel) else { self.log(tl("Model file not found")); return; };
            let name = rel.rsplit(['\\', '/']).next().unwrap_or("model.nif");
            let dir = std::env::temp_dir().join("MFRCS_nifskope");
            let _ = std::fs::create_dir_all(&dir);
            let f = dir.join(name);
            if std::fs::write(&f, bytes).is_err() { return; }
            f
        };
        if std::process::Command::new(exe).arg(&path).spawn().is_err() { self.log(tl("Could not start NifSkope")); }
    }

    fn open_in_image_editor(&mut self, rel: &str) {
        let result = self.assets.icon_editor_path(rel).and_then(|path| {
            std::process::Command::new(&self.st.image_editor).arg(path).spawn().map(|_| ())
                .map_err(|err| format!("{} {err}", tl("Could not start the image editor:")))
        });
        if let Err(err) = result { self.log(err); }
    }

    /// превью иконки предмета (как в CS), в лёгкой рамке по квадрату 64×64
    fn icon_prev(&mut self, ui: &mut Ui, l: &Lay, v: &Value, p: &str, x: f32, y: f32, wd: f32, h: f32) {
        let rel = w::gs(v, p);
        let ctx = ui.ctx().clone();
        if let Some(t) = self.assets.texture(&ctx, "Icons", &rel) {
            let rc = l.r(x, y, wd, h);
            let sz = t.size_vec2();
            // У всех форм одна целевая сторона миниатюры, привязанная к масштабу интерфейса.
            let ppp = ui.ctx().pixels_per_point();
            let target = 64.0_f32.min(rc.width()).min(rc.height());
            let k = target / sz.max_elem();
            let c = rc.center();
            let c = Pos2::new((c.x * ppp).round() / ppp, (c.y * ppp).round() / ppp);
            let r2 = Rect::from_center_size(c, sz * k);
            icon_frame(ui.painter(), Rect::from_center_size(c, Vec2::splat(target + 6.0)));
            ui.painter().image(t.id(), r2, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
            ui.interact(rc, ui.id().with(("inventory_icon", p)), egui::Sense::hover())
                .on_hover_text(format!("{} × {} px", sz.x as u32, sz.y as u32));
        }
    }

    pub fn rec_dialog(&mut self, ui: &mut Ui, e: &mut RecEd) -> bool {
        let (mut base, fh) = dialog_base(&e.tag);
        let (x0, y0) = (base[0], base[1]);
        let is_marker = e.rd.as_ref().map_or(false, |r| r.marker.is_some());
        let blk = super::refform::ref_blk(&e.tag, is_marker);
        if e.rd.is_some() { base = rd_base(base, &e.tag, is_marker); }
        let (bx, by) = if blk.side { (x0, 0.0) } else { (0.0, y0) };
        let l = Lay::begin(ui, base, fh);
        let mut v = std::mem::take(&mut e.value);
        let mut fin = (false, false);
        // ручной ввод путей: заметка о переключении и ошибки неверных путей (с прошлого кадра)
        let bad_id = egui::Id::new(("pathbad", ui.id()));
        let note_id = egui::Id::new(("pathnote", ui.id()));
        let perr_id = egui::Id::new(("patherr", ui.id()));
        if let Some(n) = ui.data_mut(|d| d.remove_temp::<String>(note_id)) { e.err = n.clone(); ui.data_mut(|d| d.insert_temp(perr_id, n)); }
        let prev_bad: Vec<(String, bool)> = ui.data_mut(|d| d.remove_temp(bad_id)).unwrap_or_default();
        // ошибка, выставленная проверкой пути, исчезает, когда путь исправлен
        if prev_bad.is_empty() { if ui.data(|d| d.get_temp::<String>(perr_id)).as_deref() == Some(e.err.as_str()) { e.err.clear(); } }
        let err = if !e.err.is_empty() { e.err.clone() } else { prev_bad.iter().find(|b| b.1).map(|b| b.0.clone()).unwrap_or_default() };
        l.set_blocked(w::has_flag(&w::gs(&v, "/flags"), "BLOCKED"));
        self.rec_form(ui, &l, &e.tag, &mut v, &mut e.sub, &err, &mut fin);
        if is_marker { v = e.orig.clone(); }
        if let Some(mut rd) = e.rd.take() {
            self.ref_block(ui, &l, &e.tag, &mut rd, bx, by, blk);
            // кнопки блока и предпросмотр положения в окне рендера
            let act = std::mem::take(&mut rd.act);
            match act {
                1 => self.ref_jump(&mut rd),
                2 => { let tag = e.tag; self.ref_save_block(&tag, &mut rd); }
                3 => self.ref_revert(&mut rd),
                _ => {}
            }
            if self.ref_preview(&mut rd) || matches!(act, 2 | 3) {
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                if self.st.sep_windows {
                    ui.ctx().request_repaint_of(egui::ViewportId::from_hash_of(("mfrcs_main", 1usize, self.layout_gen)));
                }
            }
            e.rd = Some(rd);
        }
        if e.rd.as_ref().map_or(false, |r| r.apply) { if let Some(rd) = e.rd.as_mut() { rd.apply = false; } if let Some(rd) = e.rd.take() { self.ref_apply_owner(&rd); e.rd = Some(rd); } }
        l.finish(&type_title(&e.tag));
        e.value = v;
        if fin.0 {
            // неверный путь в ручном поле не сохраняем
            let now: Vec<(String, bool)> = ui.data(|d| d.get_temp(bad_id)).unwrap_or_default();
            if let Some(b) = now.first() { e.err = b.0.clone(); ui.data_mut(|d| d.insert_temp(perr_id, e.err.clone())); ui.data_mut(|d| { let mut l2 = now.clone(); for x in l2.iter_mut() { x.1 = true; } d.insert_temp(bad_id, l2); }); fin.0 = false; }
        }
        ui.allocate_rect(l.r(0.0, 0.0, base[0], base[1]), egui::Sense::hover());
        // закрытие с несохраненными координатами: предложить Save или Revert
        if fin.1 && e.rd.as_ref().map_or(false, |r| r.dirty()) { if let Some(rd) = e.rd.as_mut() { rd.ask_close = true; } fin.1 = false; }
        if e.rd.as_ref().map_or(false, |r| r.ask_close) {
            let mut choice = 0;
            let rc = ui.max_rect();
            egui::Area::new(egui::Id::new(("askclose", ui.id()))).order(egui::Order::Foreground).fixed_pos(Pos2::new(rc.center().x - 170.0, rc.center().y - 50.0)).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.label(tl("Reference data was changed. Save it or revert?"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if w::button_sz(ui, Some([96.0, 26.0]), true, tl("Save")).clicked() { choice = 1; }
                        if w::button_sz(ui, Some([96.0, 26.0]), true, tl("Revert")).clicked() { choice = 2; }
                        if w::button_sz(ui, Some([110.0, 26.0]), true, tl("Keep editing")).clicked() { choice = 3; }
                    });
                });
            });
            if let Some(mut rd) = e.rd.take() {
                match choice {
                    1 => { let tag = e.tag; self.ref_save_block(&tag, &mut rd); e.rd = Some(rd); return true; }
                    2 => { self.ref_revert(&mut rd); e.rd = Some(rd); return true; }
                    3 => { rd.ask_close = false; }
                    _ => {}
                }
                e.rd = Some(rd);
            }
        }
        if fin.0 && &e.tag == b"NPC_" && e.value != e.orig && w::gs(&e.value, "/mesh").is_empty() {
            // как TES CS: NPC звериной расы (Beast Race) при сохранении из формы получает анимацию base_animKnA.nif
            let race = w::gs(&e.value, "/race");
            if self.race_is_beast(&race) { e.value["mesh"] = Value::String("base_animKnA.nif".into()); }
        }
        if fin.0 {
            // у формы объекта из рендера запись типа сохраняем, только если ее поля менялись
            let base_changed = e.rd.is_none() || (!is_marker && e.value != e.orig);
            if !base_changed || self.save_rec(e) {
                if let Some(rd) = e.rd.take() { let tag = e.tag; self.ref_commit(&tag, &rd); }
                return true;
            }
        }
        fin.1
    }

    /// стандартный набор «ID / Name / Script» с координатами по центрам строк
    fn id_rows(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, x: f32, wd: f32, ys: [f32; 3], name: bool, script: bool, sw: f32) {
        let scripts = self.ids(&[b"SCPT"]);
        l.labr(ui, x - 6.0, ys[0], tl("ID"));
        l.ed(ui, v, "/id", x, ys[0], wd, 31);
        if name { l.labr(ui, x - 6.0, ys[1], tl("Name")); l.ed(ui, v, "/name", x, ys[1], wd, 31); }
        if script {
            l.labr(ui, x - 6.0, ys[2], tl("Script"));
            l.idc(ui, v, "/script", &scripts, x, ys[2], sw);
            if l.btn(ui, x + sw + 8.0, ys[2] - l.fh / 2.0, wd - sw - 8.0, l.fh, "...", true) { self.want_open = Some((*b"SCPT", w::gs(v, "/script"))); }
        }
    }

    pub fn rec_form(&mut self, ui: &mut Ui, l: &Lay, tag: &[u8; 4], v: &mut Value, sub: &mut usize, err: &str, fin: &mut (bool, bool)) {
        let snd = self.ids(&[b"SOUN"]);
        match &tag[..] {
            b"ACTI" => {
                self.id_rows(ui, l, v, 80.0, 205.0, [29.0, 63.0, 98.0], true, true, 155.0);
                self.pick_btn(ui, l, v, "/mesh", 317.0, 15.0, 250.0, 36.0, "Meshes");
                l.btn(ui, 317.0, 70.0, 100.0, 36.0, tl("Animation"), false);
                l.fl(ui, v, "/flags", "PERSISTENT", tl("References Persist"), 435.0, 88.0);
                *fin = l.footer(ui, v, &Foot { persist: None, blocked: (263.0, 181.0), save: (164.0, 128.0, 99.0, 30.0), cancel: (335.0, 128.0, 100.0, 30.0), save_label: "Save" }, err);
            }
            b"DOOR" => {
                let scripts = self.ids(&[b"SCPT"]);
                l.labr(ui, 64.0, 30.0, tl("ID")); l.ed(ui, v, "/id", 70.0, 30.0, 211.0, 31);
                l.labr(ui, 64.0, 67.0, tl("Script")); l.idc(ui, v, "/script", &scripts, 70.0, 67.0, 175.0);
                if l.btn(ui, 255.0, 67.0 - l.fh / 2.0, 32.0, l.fh, "...", true) { self.want_open = Some((*b"SCPT", w::gs(v, "/script"))); }
                l.labr(ui, 64.0, 106.0, tl("Name")); l.ed(ui, v, "/name", 70.0, 106.0, 211.0, 31);
                l.fl(ui, v, "/flags", "PERSISTENT", tl("References Persist"), 82.0, 144.0);
                l.btn(ui, 100.0, 170.0, 98.0, 30.0, tl("Animation"), false);
                self.pick_btn(ui, l, v, "/mesh", 328.0, 16.0, 260.0, 34.0, "Meshes");
                // как в оригинале: две кнопки без подписей под кнопкой меша, список записей открывается по нажатию
                l.at(ui, 328.0, 64.0, 260.0, 29.0, |ui, rw| { let h = ui.available_height(); w::id_button(ui, v, "/open_sound", &snd, tl("Open Sound ID"), rw, h); });
                l.at(ui, 328.0, 107.0, 260.0, 29.0, |ui, rw| { let h = ui.available_height(); w::id_button(ui, v, "/close_sound", &snd, tl("Close Sound ID"), rw, h); });
                *fin = l.footer(ui, v, &Foot { persist: None, blocked: (428.0, 206.0), save: (353.0, 153.0, 100.0, 30.0), cancel: (470.0, 153.0, 100.0, 30.0), save_label: "Save" }, err);
            }
            b"STAT" => {
                l.labr(ui, 70.0, 47.0, tl("ID")); l.ed(ui, v, "/id", 77.0, 47.0, 245.0, 31);
                l.fl(ui, v, "/flags", "PERSISTENT", tl("References Persist"), 77.0, 99.0);
                self.pick_btn(ui, l, v, "/mesh", 22.0, 136.0, 300.0, 44.0, "Meshes");
                *fin = l.footer(ui, v, &Foot { persist: None, blocked: (404.0, 150.0), save: (372.0, 44.0, 154.0, 36.0), cancel: (372.0, 92.0, 154.0, 36.0), save_label: "Save" }, err);
            }
            b"MISC" | b"LOCK" | b"PROB" | b"REPA" | b"APPA" => self.item_form(ui, l, tag, v, err, fin),
            b"BODY" => {
                let races = self.ids(&[b"RACE"]);
                l.labr(ui, 67.0, 34.0, tl("ID")); l.ed(ui, v, "/id", 73.0, 34.0, 218.0, 31);
                l.labr(ui, 67.0, 72.0, tl("Part")); l.cho(ui, v, "/data/part", &opts(&PARTS), 73.0, 72.0, 218.0);
                l.group(ui, 26.0, 103.0, 155.0, 103.0, tl("Part Type"));
                for (i, t) in ["Skin", "Clothing", "Armor"].iter().enumerate() {
                    let cur = w::gs(v, "/data/bodypart_type");
                    let y = 134.0 + 26.0 * i as f32;
                    l.at(ui, 40.0, y - l.fh / 2.0, 130.0, l.fh, |ui, _| { if ui.radio(cur == *t, tl(t)).clicked() { w::set(v, "/data/bodypart_type", json!(t)); } });
                }
                l.fl(ui, v, "/data/flags", "FEMALE", tl("Female"), 208.0, 118.0);
                l.fl_inv(ui, v, "/data/flags", "NOT_PLAYABLE", tl("Playable"), 208.0, 153.0);
                l.group(ui, 326.0, 68.0, 265.0, 102.0, tl("Skin Info"));
                l.lab(ui, 332.0, 108.0, tl("Race")); l.idc(ui, v, "/race", &races, 389.0, 108.0, 178.0);
                l.lab(ui, 332.0, 143.0, tl("Type"));
                l.at(ui, 389.0, 143.0 - l.fh / 2.0, 178.0, l.fh, |ui, rw| {
                    let mut vamp = w::gb(v, "/data/vampire");
                    super::widgets::combo_ui(ui, "skintype", rw, &if vamp { tl("Vampire") } else { tl("Normal") }, |ui| {
                        if ui.selectable_label(!vamp, tl("Normal")).clicked() { vamp = false; w::set(v, "/data/vampire", json!(false)); }
                        if ui.selectable_label(vamp, tl("Vampire")).clicked() { vamp = true; w::set(v, "/data/vampire", json!(true)); }
                    });
                });
                self.pick_btn(ui, l, v, "/mesh", 324.0, 21.0, 267.0, 36.0, "Meshes");
                *fin = l.footer(ui, v, &Foot { persist: None, blocked: (434.0, 241.0), save: (363.0, 185.0, 106.0, 31.0), cancel: (486.0, 185.0, 105.0, 31.0), save_label: "Save" }, err);
            }
            b"BOOK" => {
                let ench = self.ids(&[b"ENCH"]);
                let sk: Vec<(&str, String)> = by_name(std::iter::once(("None", String::new())).chain(SKILLS.iter().map(|s| (*s, self.names.skill(s)))).collect());
                self.id_rows(ui, l, v, 45.0, 164.0, [22.0, 44.0, 67.0], true, true, 132.0);
                l.labr(ui, 46.0, 98.0, tl("Weight")); l.num(ui, v, "/data/weight", 50.0, 98.0, 58.0);
                l.labr(ui, 150.0, 98.0, tl("Value")); l.num(ui, v, "/data/value", 153.0, 98.0, 55.0);
                l.labr(ui, 58.0, 126.0, tl("Teaches")); l.cho(ui, v, "/data/skill", &sk, 62.0, 126.0, 146.0);
                self.pick_btn(ui, l, v, "/mesh", 18.0, 156.0, 135.0, 25.0, "Meshes");
                self.pick_btn(ui, l, v, "/icon", 18.0, 187.0, 135.0, 25.0, "Icons");
                self.icon_prev(ui, l, v, "/icon", 160.0, 155.0, 52.0, 52.0);
                l.at(ui, 22.0, 240.0 - l.fh / 2.0, 100.0, l.fh, |ui, _| {
                    let mut on = w::gs(v, "/data/book_type") == "Scroll";
                    if ui.checkbox(&mut on, tl("Scroll")).changed() { w::set(v, "/data/book_type", json!(if on { "Scroll" } else { "Book" })); }
                });
                l.labr(ui, 172.0, 240.0, tl("Enchantment")); l.num(ui, v, "/data/enchantment", 178.0, 240.0, 30.0);
                l.labr(ui, 74.0, 268.0, tl("Enchanting")); l.idc(ui, v, "/enchanting", &ench, 77.0, 268.0, 117.0); self.ench_btn(ui, l, v, 198.0, 268.0, 22.0);
                l.lab(ui, 228.0, 60.0 - 22.0, tl("Book text:"));
                l.atv(ui, 228.0, 32.0, 387.0, 190.0, |ui, rw| { egui::ScrollArea::vertical().show(ui, |ui| { w::multiline(ui, v, "/text", rw - 12.0, 14); }); });
                *fin = l.footer(ui, v, &Foot { persist: Some((276.0, 255.0)), blocked: (487.0, 273.0), save: (441.0, 239.0, 68.0, 20.0), cancel: (525.0, 239.0, 68.0, 20.0), save_label: "Save" }, err);
            }
            b"ARMO" | b"CLOT" => self.armor_form(ui, l, tag, v, err, fin),
            b"CONT" => {
                let items = self.ids(&ITEM_TAGS);
                self.id_rows(ui, l, v, 58.0, 209.0, [26.0, 55.0, 82.0], true, true, 171.0);
                l.fl(ui, v, "/container_flags", "ORGANIC", tl("Organic Container"), 18.0, 115.0);
                let organic = w::has_flag(&w::gs(v, "/container_flags"), "ORGANIC");
                ui.add_enabled_ui(organic, |ui| { l.fl(ui, v, "/container_flags", "RESPAWNS", tl("Respawns"), 188.0, 115.0); });
                l.labr(ui, 62.0, 145.0, tl("Weight")); l.num(ui, v, "/encumbrance", 67.0, 145.0, 45.0);
                let cur_w = self.inv_weight(v, "/inventory");
                l.lab(ui, 144.0, 145.0, &format!("{} {}/{}", tl("Encumbrance"), cur_w.round() as i64, w::gf(v, "/encumbrance").round() as i64));
                l.btn(ui, 12.0, 168.0, 111.0, 26.0, tl("Animation"), false);
                l.fl(ui, v, "/flags", "PERSISTENT", tl("References Persist"), 140.0, 181.0);
                self.pick_btn(ui, l, v, "/mesh", 12.0, 202.0, 251.0, 30.0, "Meshes");
                let types = self.item_types();
                inv_table(ui, l, v, &self.icons, "/inventory", &items, &types, (283.0, 15.0, 312.0, 182.0), "cont");
                *fin = l.footer(ui, v, &Foot { persist: None, blocked: (310.0, 219.0), save: (390.0, 207.0, 82.0, 26.0), cancel: (510.0, 207.0, 85.0, 26.0), save_label: "Save" }, err);
            }
            b"INGR" => {
                self.id_rows(ui, l, v, 72.0, 216.0, [28.0, 54.0, 81.0], true, true, 183.0);
                l.labr(ui, 66.0, 112.0, tl("Weight")); l.num(ui, v, "/data/weight", 72.0, 112.0, 80.0);
                l.labr(ui, 850.0 - 650.0, 112.0, tl("Value")); l.num(ui, v, "/data/value", 208.0, 112.0, 80.0);
                self.pick_btn(ui, l, v, "/mesh", 21.0, 135.0, 197.0, 33.0, "Meshes");
                self.pick_btn(ui, l, v, "/icon", 21.0, 172.0, 197.0, 33.0, "Icons");
                self.icon_prev(ui, l, v, "/icon", 232.0, 160.0, 56.0, 56.0);
                l.group(ui, 307.0, 13.0, 293.0, 142.0, tl("Effects"));
                for i in 0..4 { self.ingr_effect(ui, l, v, i, 35.0 + 29.0 * i as f32); }
                *fin = l.footer(ui, v, &Foot { persist: Some((382.0, 170.0)), blocked: (317.0, 200.0), save: (405.0, 187.0, 83.0, 26.0), cancel: (514.0, 187.0, 86.0, 26.0), save_label: "Save" }, err);
            }
            b"LIGH" => {
                self.light_form(ui, l, v, &snd, err, fin);
            }
            b"WEAP" => {
                let ench = self.ids(&[b"ENCH"]);
                self.id_rows(ui, l, v, 75.0, 212.0, [25.0, 56.0, 117.0], true, false, 175.0);
                l.labr(ui, 69.0, 86.0, tl("Type")); l.cho(ui, v, "/data/weapon_type", &WEAP_TYPES.iter().map(|s| (*s, s.to_string())).collect::<Vec<_>>(), 75.0, 86.0, 212.0);
                let scripts = self.ids(&[b"SCPT"]);
                l.labr(ui, 69.0, 117.0, tl("Script")); l.idc(ui, v, "/script", &scripts, 75.0, 117.0, 175.0);
                if l.btn(ui, 260.0, 117.0 - l.fh / 2.0, 29.0, l.fh, "...", true) { self.want_open = Some((*b"SCPT", w::gs(v, "/script"))); }
                for (row, (a, ap, b, bp)) in [(tl("Weight"), "/data/weight", tl("Value"), "/data/value"), (tl("Health"), "/data/health", tl("Speed"), "/data/speed"), (tl("Enchantment"), "/data/enchantment", tl("Reach"), "/data/reach")].iter().enumerate() {
                    let y = 166.0 + 32.0 * row as f32;
                    l.labr_fit(ui, 69.0, y, a, 64.0); l.num(ui, v, ap, 75.0, y, 71.0);
                    l.labr_fit(ui, 210.0, y, b, 58.0); l.num(ui, v, bp, 216.0, y, 72.0);
                }
                l.labr(ui, 99.0, 261.0, tl("Enchanting")); l.idc(ui, v, "/enchanting", &ench, 105.0, 261.0, 150.0); self.ench_btn(ui, l, v, 260.0, 261.0, 29.0);
                self.pick_btn(ui, l, v, "/mesh", 304.0, 13.0, 201.0, 33.0, "Meshes");
                self.pick_btn(ui, l, v, "/icon", 304.0, 58.0, 201.0, 35.0, "Icons");
                self.icon_prev(ui, l, v, "/icon", 515.0, 14.0, 72.0, 80.0);
                l.group(ui, 304.0, 120.0, 276.0, 133.0, tl("Damage"));
                l.labc(ui, 421.0, 138.0, tl("Minimum")); l.labc(ui, 515.0, 138.0, tl("Maximum"));
                for (i, k) in ["chop", "slash", "thrust"].iter().enumerate() {
                    let y = 165.0 + 32.0 * i as f32;
                    l.lab(ui, 320.0, y, &pretty_enum(&format!("{}{}", &k[..1].to_uppercase(), &k[1..])));
                    l.num(ui, v, &format!("/data/{k}_min"), 385.0, y, 72.0);
                    l.num(ui, v, &format!("/data/{k}_max"), 479.0, y, 72.0);
                }
                l.fl_fit(ui, v, "/data/flags", "IGNORES_NORMAL_WEAPON_RESISTANCE", tl("Ignores Normal Weapon Resistance"), 12.0, 302.0, 266.0);
                l.fl(ui, v, "/data/flags", "SILVER", tl("Silver Weapon"), 285.0, 302.0);
                *fin = l.footer(ui, v, &Foot { persist: Some((437.0, 302.0)), blocked: (396.0, 274.0), save: (142.0, 330.0, 90.0, 26.0), cancel: (364.0, 330.0, 90.0, 26.0), save_label: "Save" }, err);
            }
            b"LEVC" | b"LEVI" => {
                let lc = tag == b"LEVC";
                let (fk, lk, tags): (&str, &str, Vec<&[u8; 4]>) = if lc { ("/leveled_creature_flags", "/creatures", vec![b"CREA", b"LEVC"]) } else { ("/leveled_item_flags", "/items", ITEM_TAGS.to_vec()) };
                let ids = self.ids(&tags);
                if lc {
                    l.labr(ui, 34.0, 28.0, tl("ID")); l.ed(ui, v, "/id", 45.0, 28.0, 224.0, 31);
                    l.fl(ui, v, fk, "CALCULATE_FROM_ALL_LEVELS", tl("Calculate from all levels <= PC's level"), 20.0, 69.0);
                    l.labr_fit(ui, 131.0, 106.0, tl("Chance None"), 120.0); l.num(ui, v, "/chance_none", 135.0, 106.0, 56.0);
                    *fin = l.footer(ui, v, &Foot { persist: None, blocked: (101.0, 196.0), save: (36.0, 150.0, 89.0, 27.0), cancel: (151.0, 150.0, 91.0, 27.0), save_label: "OK" }, err);
                    let types = self.item_types();
                    lev_table(ui, l, v, &self.icons, lk, &ids, tl("Creature Name"), &types, (288.0, 15.0, 293.0, 190.0));
                } else {
                    l.labr(ui, 40.0, 30.0, tl("ID")); l.ed(ui, v, "/id", 48.0, 30.0, 231.0, 31);
                    l.fl(ui, v, fk, "CALCULATE_FROM_ALL_LEVELS", tl("Calculate from all levels <= PC's level"), 26.0, 73.0);
                    l.fl(ui, v, fk, "CALCULATE_FOR_EACH_ITEM", tl("Calculate for each item in count"), 26.0, 96.0);
                    l.labr_fit(ui, 137.0, 123.0, tl("Chance None"), 128.0); l.num(ui, v, "/chance_none", 141.0, 123.0, 60.0);
                    *fin = l.footer(ui, v, &Foot { persist: None, blocked: (111.0, 204.0), save: (46.0, 155.0, 92.0, 28.0), cancel: (164.0, 155.0, 92.0, 28.0), save_label: "OK" }, err);
                    let types = self.item_types();
                    lev_table(ui, l, v, &self.icons, lk, &ids, tl("Item Name"), &types, (293.0, 15.0, 298.0, 175.0));
                }
            }
            b"SPEL" => {
                // у характеристики, проклятия, болезни и мора эффект постоянный: игра не смотрит на Duration и Spell Cost,
                // поля недоступны и показывают то, что реально записано в плагине (лишнее находит Clean Plugin)
                let constant = matches!(w::gs(v, "/data/spell_type").as_str(), "Ability" | "Curse" | "Disease" | "Blight");
                l.labr(ui, 41.0, 20.0, tl("ID")); l.ed(ui, v, "/id", 47.0, 20.0, 138.0, 31);
                l.labr(ui, 373.0, 19.0, tl("Full Name")); l.ed(ui, v, "/name", 381.0, 19.0, 143.0, 31);
                let g = EffG { y0: 70.0, step: 28.4, ex: 12.0, ew: 140.0, sx: 155.0, sw: 100.0, cx: Some(282.0), rx: Some((308.0, 58.0)), ax: Some((392.0, 24.0)), dx: (423.0, 28.0), mx: (470.0, 30.0, 505.0, 30.0), tx: Some(572.0), hx: Some([(12.0, "Effects"), (276.0, "Cost"), (332.0, "Range"), (385.0, "Area"), (430.0, "Duration"), (485.0, "Magnitude"), (570.0, "Total Cost")]), hy: 48.0, no_dur: constant, mirror: false, potion: false };
                let total = self.effects_ui(ui, l, v, &g);
                let auto = w::has_flag(&w::gs(v, "/data/flags"), "AUTO_CALCULATE");
                if auto && !constant { let c = total.round() as i64; if w::gi(v, "/data/cost") != c { w::set(v, "/data/cost", json!(c)); } }
                let st: Vec<(&str, String)> = ["Spell", "Ability", "Blight", "Disease", "Curse", "Power"].iter().map(|s| (*s, self.names.spell_type(s))).collect();
                l.labr(ui, 44.0, 304.0, tl("Type")); l.cho(ui, v, "/data/spell_type", &st, 48.0, 304.0, 112.0);
                l.labr(ui, 548.0, 298.0, tl("Spell Cost")); ui.add_enabled_ui(!auto && !constant, |ui| { l.num(ui, v, "/data/cost", 553.0, 298.0, 54.0); });
                l.fl(ui, v, "/data/flags", "AUTO_CALCULATE", tl("Auto Calculate Cost"), 22.0, 330.0);
                l.fl(ui, v, "/data/flags", "PC_START_SPELL", tl("PC Start Spell"), 171.0, 330.0);
                l.fl(ui, v, "/data/flags", "ALWAYS_SUCCEEDS", tl("Always Succeeds"), 297.0, 330.0);
                *fin = l.footer(ui, v, &Foot { persist: None, blocked: (493.0, 358.0), save: (438.0, 317.0, 80.0, 24.0), cancel: (534.0, 317.0, 76.0, 24.0), save_label: "Save" }, err);
            }
            b"ENCH" => {
                l.labr(ui, 44.0, 21.0, tl("ID")); l.ed(ui, v, "/id", 50.0, 21.0, 185.0, 31);
                let ct: Vec<(&str, String)> = ["CastOnce", "CastOnStrike", "CastWhenUsed", "ConstantEffect"].iter().map(|s| (*s, self.names.cast_type(s))).collect();
                l.labr(ui, 330.0, 22.0, tl("Cast Type")); l.cho(ui, v, "/data/enchant_type", &ct, 333.0, 22.0, 100.0);
                let g = EffG { y0: 80.0, step: 28.6, ex: 15.0, ew: 133.0, sx: 154.0, sw: 100.0, cx: Some(265.0), rx: Some((316.0, 56.0)), ax: Some((375.0, 24.0)), dx: (412.0, 34.0), mx: (467.0, 34.0, 503.0, 34.0), tx: Some(559.0), hx: Some([(15.0, "Effects"), (267.0, "Cost"), (317.0, "Range"), (375.0, "Area"), (412.0, "Duration"), (467.0, "Magnitude"), (559.0, "Total Cost")]), hy: 58.0, no_dur: false, mirror: false, potion: false };
                let total = self.effects_ui(ui, l, v, &g);
                let auto = w::has_flag(&w::gs(v, "/data/flags"), "AUTO_CALCULATE");
                if auto { let c = total.round() as i64; for k in ["/data/cost", "/data/max_charge"] { if w::gi(v, k) != c { w::set(v, k, json!(c)); } } }
                l.lab(ui, 13.0, 315.0, tl("Charge Amount")); ui.add_enabled_ui(!auto, |ui| { l.num(ui, v, "/data/max_charge", 95.0, 315.0, 41.0); });
                l.labr(ui, 553.0, 310.0, tl("Enchantment Cost")); ui.add_enabled_ui(!auto, |ui| { l.num(ui, v, "/data/cost", 554.0, 310.0, 55.0); });
                l.fl(ui, v, "/data/flags", "AUTO_CALCULATE", tl("Auto Calculate"), 12.0, 350.0);
                *fin = l.footer(ui, v, &Foot { persist: None, blocked: (500.0, 377.0), save: (439.0, 336.0, 85.0, 24.0), cancel: (534.0, 336.0, 84.0, 24.0), save_label: "Save" }, err);
            }
            b"ALCH" => {
                self.id_rows(ui, l, v, 44.0, 136.0, [17.0, 39.0, 60.0], true, true, 103.0);
                self.pick_btn(ui, l, v, "/mesh", 10.0, 82.0, 116.0, 21.0, "Meshes");
                self.pick_btn(ui, l, v, "/icon", 10.0, 119.0, 116.0, 21.0, "Icons");
                self.icon_prev(ui, l, v, "/icon", 132.0, 86.0, 50.0, 50.0);
                l.labr(ui, 79.0, 158.0, tl("Weight")); l.num(ui, v, "/data/weight", 85.0, 158.0, 66.0);
                l.fl(ui, v, "/flags", "PERSISTENT", tl("References Persist"), 50.0, 185.0);
                l.group(ui, 194.0, 4.0, 410.0, 233.0, tl("Results"));
                let g = EffG { y0: 45.0, step: 22.0, ex: 208.0, ew: 125.0, sx: 341.0, sw: 63.0, cx: Some(412.0), rx: None, ax: None, dx: (449.0, 28.0), mx: (496.0, 30.0, 0.0, 0.0), tx: Some(556.0), hx: Some([(208.0, "Effects"), (412.0, "Cost"), (455.0, "Duration"), (499.0, "Magnitude"), (550.0, "Total Cost"), (0.0, ""), (0.0, "")]), hy: 24.0, no_dur: false, mirror: true, potion: true };
                let total = self.effects_ui(ui, l, v, &g);
                let auto = w::has_flag(&w::gs(v, "/data/flags"), "AUTO_CALCULATE");
                if auto { let c = total.floor() as i64; if w::gi(v, "/data/value") != c { w::set(v, "/data/value", json!(c)); } }
                l.fl(ui, v, "/data/flags", "AUTO_CALCULATE", tl("Auto Calculate Value"), 220.0, 224.0);
                l.labr(ui, 542.0, 223.0, tl("Potion Value")); ui.add_enabled_ui(!auto, |ui| { l.num(ui, v, "/data/value", 546.0, 223.0, 52.0); });
                *fin = l.footer(ui, v, &Foot { persist: None, blocked: (72.0, 242.0), save: (11.0, 204.0, 84.0, 22.0), cancel: (115.0, 204.0, 66.0, 22.0), save_label: "Save" }, err);
            }
            b"NPC_" | b"CREA" => self.actor_form(ui, l, tag, v, sub, err, fin),
            _ => { ui.label((if super::i18n::is_ru() { "Для этого типа нет формы" } else { "There is no form for this type" })); *fin = (false, false); }
        }
    }

    /// MISC / LOCK / PROB / REPA / APPA в общей раскладке
    fn item_form(&mut self, ui: &mut Ui, l: &Lay, tag: &[u8; 4], v: &mut Value, err: &str, fin: &mut (bool, bool)) {
        let appa = tag == b"APPA";
        let uses = matches!(&tag[..], b"LOCK" | b"PROB" | b"REPA");
        let misc = tag == b"MISC";
        let (x, wd) = if appa { (81.0, 211.0) } else { (76.0, 211.0) };
        let (y_id, y_name, y_type) = (29.0, 59.0, 89.0);
        let y_script = if appa { 119.0 } else { 89.0 };
        let y_w = y_script + 40.0;
        let y_q = y_w + 34.0;
        self.id_rows(ui, l, v, x, wd, [y_id, y_name, y_script], true, true, 175.0);
        if appa {
            l.labr(ui, x - 6.0, y_type, tl("Type"));
            l.cho(ui, v, "/data/apparatus_type", &[("MortarAndPestle", "Mortar/Pestle".into()), ("Alembic", super::i18n::tld("Alembic")), ("Calcinator", super::i18n::tld("Calcinator")), ("Retort", super::i18n::tld("Retort"))], x, y_type, wd);
        }
        l.labr(ui, x - 6.0, y_w, tl("Weight")); l.num(ui, v, "/data/weight", x, y_w, 72.0);
        l.labr(ui, x + 132.0, y_w, tl("Value")); l.num(ui, v, "/data/value", x + 142.0, y_w, 72.0);
        if uses || appa {
            if uses { l.labr_fit(ui, x - 6.0, y_q, tl("Uses"), x - 10.0); l.num(ui, v, "/data/uses", x, y_q, 72.0); }
            if appa { l.labr(ui, x - 6.0, y_q, tl("Quality")); l.num(ui, v, "/data/quality", x, y_q, 72.0); }
            else { l.labr(ui, x + 132.0, y_q, tl("Quality")); l.num(ui, v, "/data/quality", x + 142.0, y_q, 72.0); }
        }
        let _ = misc;
        self.pick_btn(ui, l, v, "/mesh", 312.0, 13.0, 212.0, 35.0, "Meshes");
        self.pick_btn(ui, l, v, "/icon", 312.0, 60.0, 212.0, 35.0, "Icons");
        self.icon_prev(ui, l, v, "/icon", 540.0, 14.0, 56.0, 80.0);
        if misc { l.fl(ui, v, "/data/flags", "KEY", tl("Is key"), 312.0, 122.0); }
        let (py, by, sy) = if appa { (131.0, 210.0, 161.0) } else if misc { (112.0, 143.0, 126.0) } else { (118.0, 160.0, 146.0) };
        let bx = if appa { 416.0 } else { 312.0 };
        let sv = if appa { (345.0, sy, 97.0, 28.0) } else { (397.0, sy, 87.0, 27.0) };
        let cn = if appa { (458.0, sy, 98.0, 28.0) } else { (514.0, sy, 91.0, 27.0) };
        let pxx = if appa { 380.0 } else { 426.0 };
        *fin = l.footer(ui, v, &Foot { persist: Some((pxx, py)), blocked: (bx, by), save: sv, cancel: cn, save_label: "Save" }, err);
    }

    fn light_form(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, snd: &[String], err: &str, fin: &mut (bool, bool)) {
        let scripts = self.ids(&[b"SCPT"]);
        l.labr(ui, 100.0, 20.0, tl("ID")); l.ed(ui, v, "/id", 111.0, 20.0, 201.0, 31);
        l.labr(ui, 100.0, 53.0, tl("Radius")); l.num(ui, v, "/data/radius", 111.0, 53.0, 74.0);
        l.labr(ui, 100.0, 89.0, tl("Script")); l.idc(ui, v, "/script", &scripts, 111.0, 89.0, 159.0);
        if l.btn(ui, 282.0, 89.0 - l.fh / 2.0, 30.0, l.fh, "...", true) { self.want_open = Some((*b"SCPT", w::gs(v, "/script"))); }
        l.group(ui, 19.0, 112.0, 300.0, 230.0, tl("This light can be carried"));
        l.fl(ui, v, "/data/flags", "CAN_CARRY", tl("Can carry"), 40.0, 146.0);
        l.fl(ui, v, "/data/flags", "OFF_BY_DEFAULT", tl("Off by default"), 158.0, 146.0);
        l.labr(ui, 90.0, 177.0, tl("Name")); l.ed(ui, v, "/name", 97.0, 177.0, 200.0, 31);
        self.pick_btn(ui, l, v, "/icon", 33.0, 208.0, 200.0, 33.0, "Icons");
        self.icon_prev(ui, l, v, "/icon", 245.0, 205.0, 60.0, 40.0);
        l.labr(ui, 80.0, 276.0, tl("Weight")); l.num(ui, v, "/data/weight", 85.0, 276.0, 76.0);
        l.labr(ui, 80.0, 316.0, tl("Time")); l.num(ui, v, "/data/time", 85.0, 316.0, 76.0);
        l.labr(ui, 210.0, 316.0, tl("Value")); l.num(ui, v, "/data/value", 245.0, 316.0, 66.0);
        l.fl(ui, v, "/data/flags", "FIRE", tl("Fire"), 28.0, 362.0);
        l.fl(ui, v, "/data/flags", "NEGATIVE", tl("Negative"), 133.0, 362.0);
        l.fl(ui, v, "/data/flags", "DYNAMIC", tl("Dynamic"), 248.0, 362.0);
        self.pick_btn(ui, l, v, "/mesh", 333.0, 13.0, 226.0, 35.0, "Meshes");
        l.group(ui, 333.0, 60.0, 225.0, 138.0, tl("Color"));
        for (i, c) in ["R", "G", "B"].iter().enumerate() {
            let y = 101.0 + 33.5 * i as f32;
            l.labr(ui, 362.0, y, c);
            l.num(ui, v, &format!("/data/color/{i}"), 370.0, y, 48.0);
        }
        let col = {
            let c = |i: usize| w::gi(v, &format!("/data/color/{i}")).clamp(0, 255) as u8;
            egui::Color32::from_rgb(c(0), c(1), c(2))
        };
        let rc = l.r(460.0, 86.0, 59.0, 47.0);
        ui.painter().rect_filled(rc, 0.0, col);
        ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, egui::Color32::GRAY), egui::StrokeKind::Inside);
        // «Select Color»: палитра как в оригинале (в виде всплывающего окна)
        let pid = egui::Id::new(("lightcol", ui.id()));
        let br = l.r(448.0, 143.0, 82.0, 30.0);
        let br_resp = ui.put(br, egui::Button::new(tl("Select Color")).truncate());
        if br_resp.clicked() { ui.memory_mut(|m| m.toggle_popup(pid)); }
        egui::popup_below_widget(ui, pid, &br_resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            // основные цвета как в стандартном окне выбора цвета Windows
            const BASIC: [[u32; 8]; 6] = [
                [0xFF8080, 0xFFFF80, 0x80FF80, 0x00FF80, 0x80FFFF, 0x0080FF, 0xFF80C0, 0xFF80FF],
                [0xFF0000, 0xFFFF00, 0x80FF00, 0x00FF40, 0x00FFFF, 0x0080C0, 0x8080C0, 0xFF00FF],
                [0x804040, 0xFF8040, 0x00FF00, 0x008080, 0x004080, 0x8080FF, 0x800040, 0xFF0080],
                [0x800000, 0xFF8000, 0x008000, 0x008040, 0x0000FF, 0x0000A0, 0x800080, 0x8000FF],
                [0x400000, 0x804000, 0x004000, 0x004040, 0x000080, 0x000040, 0x400040, 0x400080],
                [0x000000, 0x808000, 0x808040, 0x808080, 0x408080, 0xC0C0C0, 0x400040, 0xFFFFFF],
            ];
            let mut c = col;
            let mut changed = false;
            ui.label(tl("Basic colors"));
            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
            for row in BASIC.iter() {
                ui.horizontal(|ui| {
                    for rgb in row {
                        let cc = egui::Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, *rgb as u8);
                        let (rc, resp) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::click());
                        ui.painter().rect_filled(rc, 0.0, cc);
                        ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, if resp.hovered() { egui::Color32::WHITE } else { egui::Color32::from_gray(110) }), egui::StrokeKind::Inside);
                        if resp.clicked() { c = cc; changed = true; }
                    }
                });
            }
            ui.separator();
            changed |= egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque);
            if changed { for (i, x) in [c.r(), c.g(), c.b()].iter().enumerate() { w::set(v, &format!("/data/color/{i}"), json!(*x as i64)); } }
        });
        l.group(ui, 333.0, 203.0, 225.0, 105.0, tl("Flicker Effect"));
        let cur = w::gs(v, "/data/flags");
        let kinds = [("FLICKER", "Flicker", 349.0, 241.0), ("FLICKER_SLOW", "Flicker Slow", 447.0, 241.0), ("PULSE", "Pulse", 349.0, 266.0), ("PULSE_SLOW", "Pulse Slow", 447.0, 266.0)];
        let active = kinds.iter().find(|k| w::has_flag(&cur, k.0)).map(|k| k.0);
        let strip = |c: &str| { let mut c = c.to_string(); for k in kinds.iter() { c = w::with_flag(&c, k.0, false); } c };
        for (k, lb, x, y) in kinds.iter() {
            l.at(ui, *x, *y - l.fh / 2.0, 120.0, l.fh, |ui, _| { if ui.radio(active == Some(*k), tl(lb)).clicked() { let c = w::with_flag(&strip(&cur), k, true); w::set(v, "/data/flags", json!(c)); } });
        }
        l.at(ui, 405.0, 293.0 - l.fh / 2.0, 100.0, l.fh, |ui, _| { if ui.radio(active.is_none(), tl("None")).clicked() { w::set(v, "/data/flags", json!(strip(&cur))); } });
        // как в оригинале: кнопка со звуком (подпись — выбранный звук), по нажатию список записей
        let cur_snd = w::gs(v, "/sound");
        l.at(ui, 41.0, 392.0, 272.0, 26.0, |ui, rw| { let h = ui.available_height(); let lb = if cur_snd.is_empty() { tl("Sound ID").to_string() } else { cur_snd.clone() }; w::id_button(ui, v, "/sound", snd, &lb, rw, h); });
        *fin = l.footer(ui, v, &Foot { persist: Some((380.0, 333.0)), blocked: (380.0, 359.0), save: (340.0, 390.0, 98.0, 30.0), cancel: (448.0, 390.0, 120.0, 30.0), save_label: "Save" }, err);
    }

    fn armor_form(&mut self, ui: &mut Ui, l: &Lay, tag: &[u8; 4], v: &mut Value, err: &str, fin: &mut (bool, bool)) {
        let arm = tag == b"ARMO";
        let ench = self.ids(&[b"ENCH"]);
        let body = self.ids(&[b"BODY"]);
        let scripts = self.ids(&[b"SCPT"]);
        l.labr(ui, 42.0, 23.0, tl("ID")); l.ed(ui, v, "/id", 46.0, 23.0, 140.0, 31);
        l.labr(ui, 42.0, 43.0, tl("Name")); l.ed(ui, v, "/name", 46.0, 43.0, 140.0, 31);
        l.labr(ui, 42.0, 63.0, tl("Type"));
        if arm { l.cho(ui, v, "/data/armor_type", &opts(&ARMOR_TYPES), 46.0, 63.0, 140.0); } else { l.cho(ui, v, "/data/clothing_type", &opts(&CLOTH_TYPES), 46.0, 63.0, 140.0); }
        l.labr(ui, 42.0, 83.0, tl("Script")); l.idc(ui, v, "/script", &scripts, 46.0, 83.0, 120.0);
        if l.btn(ui, 170.0, 83.0 - l.fh / 2.0, 16.0, l.fh, "...", true) { self.want_open = Some((*b"SCPT", w::gs(v, "/script"))); }
        l.labr(ui, 42.0, 112.0, tl("Weight")); l.num(ui, v, "/data/weight", 46.0, 112.0, 46.0);
        if arm {
            l.labr(ui, 160.0, 112.0, tl("AR")); l.num(ui, v, "/data/armor_rating", 165.0, 112.0, 22.0);
            l.labr(ui, 42.0, 136.0, tl("Health")); l.num(ui, v, "/data/health", 46.0, 136.0, 46.0);
            l.labr(ui, 150.0, 136.0, tl("Value")); l.num(ui, v, "/data/value", 154.0, 136.0, 32.0);
        } else {
            l.labr(ui, 150.0, 112.0, tl("Value")); l.num(ui, v, "/data/value", 154.0, 112.0, 32.0);
        }
        self.pick_btn(ui, l, v, "/mesh", 14.0, 155.0, 127.0, 16.0, "Meshes");
        self.pick_btn(ui, l, v, "/icon", 14.0, 181.0, 127.0, 16.0, "Icons");
        self.icon_prev(ui, l, v, "/icon", 148.0, 153.0, 38.0, 44.0);
        l.labr(ui, 68.0, 217.0, tl("Enchantment")); l.num(ui, v, "/data/enchantment", 73.0, 217.0, 25.0);
        l.labr(ui, 68.0, 238.0, tl("Enchanting")); l.idc(ui, v, "/enchanting", &ench, 72.0, 238.0, 98.0); self.ench_btn(ui, l, v, 174.0, 238.0, 22.0);
        l.group(ui, 200.0, 7.0, 115.0, 200.0, tl("Biped Object"));
        l.group(ui, 322.0, 7.0, 138.0, 200.0, if arm { tl("Male Armor") } else { tl("Male Clothing") });
        l.group(ui, 466.0, 7.0, 142.0, 200.0, if arm { tl("Female Armor") } else { tl("Female Clothing") });
        let n = v.pointer("/biped_objects").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
        for i in 0..7usize {
            let y = 35.0 + 25.7 * i as f32;
            if i < n {
                l.cho(ui, v, &format!("/biped_objects/{i}/biped_object_type"), &opts(&BIPED), 205.0, y, 105.0);
                l.idc(ui, v, &format!("/biped_objects/{i}/male_bodypart"), &body, 327.0, y, 130.0);
                l.idc(ui, v, &format!("/biped_objects/{i}/female_bodypart"), &body, 471.0, y, 132.0);
                // пустая строка = удалить
                if w::gs(v, &format!("/biped_objects/{i}/biped_object_type")).is_empty() { if let Some(Value::Array(a)) = v.pointer_mut("/biped_objects") { a.remove(i); } break; }
            } else if i == n {
                let mut tmp = json!({"t": ""});
                let o: Vec<(&str, String)> = std::iter::once(("", String::new())).chain(BIPED.iter().map(|s| (*s, pretty_enum(s)))).collect();
                if l.cho(ui, &mut tmp, "/t", &o, 205.0, y, 105.0) && !w::gs(&tmp, "/t").is_empty() {
                    let t = w::gs(&tmp, "/t");
                    if let Some(Value::Array(a)) = v.pointer_mut("/biped_objects") { a.push(json!({"biped_object_type": t, "male_bodypart": "", "female_bodypart": ""})); }
                }
            } else {
                ui.add_enabled_ui(false, |ui| { let mut tmp = json!({"t": ""}); l.cho(ui, &mut tmp, "/t", &[], 205.0, y, 105.0); });
            }
        }
        *fin = l.footer(ui, v, &Foot { persist: Some((254.0, 228.0)), blocked: (410.0, 237.0), save: (475.0, 230.0, 60.0, 17.0), cancel: (548.0, 230.0, 60.0, 17.0), save_label: "Save" }, err);
    }

    fn ingr_effect(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, i: usize, y: f32) {
        let ef: Vec<(&str, String)> = by_name(std::iter::once(("None", String::new())).chain(EFFECTS.iter().map(|e| (*e, self.names.effect(e)))).collect());
        let ep = format!("/data/effects/{i}");
        let e = w::gs(v, &ep);
        l.cho(ui, v, &ep, &ef, 318.0, y, 154.0);
        if e.ends_with("Attribute") {
            let at: Vec<(&str, String)> = by_name(ATTRS.iter().map(|a| (*a, self.names.attr(a))).collect());
            l.cho(ui, v, &format!("/data/attributes/{i}"), &at, 480.0, y, 112.0);
        } else if e.ends_with("Skill") {
            let sk: Vec<(&str, String)> = by_name(SKILLS.iter().map(|a| (*a, self.names.skill(a))).collect());
            l.cho(ui, v, &format!("/data/skills/{i}"), &sk, 480.0, y, 112.0);
        }
    }

    /// таблица эффектов заклинания / зачарования / зелья в раскладке CS; возвращает сумму столбца Total Cost
    fn effects_ui(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, g: &EffG) -> f64 {
        let p = "/effects";
        let ef: Vec<(&str, String)> = by_name(std::iter::once(("None", String::new())).chain(EFFECTS.iter().map(|e| (*e, self.names.effect(e)))).collect());
        let rng: Vec<(&str, String)> = RANGES.iter().map(|r| (*r, self.names.range(r))).collect();
        let at: Vec<(&str, String)> = by_name(ATTRS.iter().map(|a| (*a, self.names.attr(a))).collect());
        let sk: Vec<(&str, String)> = by_name(SKILLS.iter().map(|a| (*a, self.names.skill(a))).collect());
        if let Some(h) = &g.hx {
            let xs: Vec<f32> = h.iter().filter(|(_, t)| !t.is_empty()).map(|(x, _)| *x).collect();
            for (x, t) in h.iter() {
                if t.is_empty() { continue; }
                // подпись не должна налезать на следующую (по x) в русской версии
                let next = xs.iter().copied().filter(|nx| *nx > *x + 1.0).fold(f32::MAX, f32::min);
                let maxw = if next == f32::MAX { 80.0 } else { next - *x - 2.0 };
                l.lab_fit(ui, *x, g.hy, tl(t), maxw);
            }
        }
        let n = v.pointer(p).and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0).min(8);
        let mut del: Option<usize> = None;
        let mut total = 0.0f64;
        // пустая строка: недоступные пустые поля (без выпадающих стрелок и нулей)
        let blank = |ui: &mut Ui, l: &Lay, y: f32| {
            let mut cell = |x: f32, wd: f32| { l.at(ui, x, y - l.fh / 2.0, wd, l.fh, |ui, rw| { ui.add_enabled_ui(false, |ui| { w::sunken(ui, egui::TextEdit::singleline(&mut String::new()).desired_width(rw).min_size(Vec2::new(0.0, ui.spacing().interact_size.y))); }); }); };
            cell(g.sx, g.sw);
            if let Some((rx, rw)) = g.rx { cell(rx, rw); }
            if let Some((ax, aw)) = g.ax { cell(ax, aw); }
            cell(g.dx.0, g.dx.1);
            cell(g.mx.0, g.mx.1);
            if !g.mirror { cell(g.mx.2, g.mx.3); }
        };
        for i in 0..8usize {
            let y = g.y0 + g.step * i as f32;
            if i < n {
                let e = w::gs(v, &format!("{p}/{i}/magic_effect"));
                l.cho(ui, v, &format!("{p}/{i}/magic_effect"), &ef, g.ex, y, g.ew);
                let has_attr = e.ends_with("Attribute");
                let has_skill = e.ends_with("Skill");
                // эффект, привязанный к навыку или характеристике: по умолчанию первый пункт списка, пустой выбор сохранить нельзя
                if has_attr && matches!(w::gs(v, &format!("{p}/{i}/attribute")).as_str(), "None" | "") { if let Some(f) = at.first() { w::set(v, &format!("{p}/{i}/attribute"), json!(f.0)); } }
                if has_skill && matches!(w::gs(v, &format!("{p}/{i}/skill")).as_str(), "None" | "") { if let Some(f) = sk.first() { w::set(v, &format!("{p}/{i}/skill"), json!(f.0)); } }
                if has_attr { l.cho(ui, v, &format!("{p}/{i}/attribute"), &at, g.sx, y, g.sw); }
                else if has_skill { l.cho(ui, v, &format!("{p}/{i}/skill"), &sk, g.sx, y, g.sw); }
                else {
                    ui.add_enabled_ui(false, |ui| { let mut tmp = json!({"t": ""}); l.cho(ui, &mut tmp, "/t", &[], g.sx, y, g.sw); });
                }
                // эффекты без магнитуды: всегда 1
                let nomag = super::lookups::no_magnitude(&e);
                if nomag {
                    for k in ["min_magnitude", "max_magnitude"] { if w::gi(v, &format!("{p}/{i}/{k}")) != 1 { w::set(v, &format!("{p}/{i}/{k}"), json!(1)); } }
                }
                let base = self.mgef_cost.get(&e).copied().unwrap_or(0.0);
                let (mn, mx, dur, area) = (w::gf(v, &format!("{p}/{i}/min_magnitude")), w::gf(v, &format!("{p}/{i}/max_magnitude")), w::gf(v, &format!("{p}/{i}/duration")), w::gf(v, &format!("{p}/{i}/area")));
                // зелья: 0.1 * base * ((min+max)*duration + max(1, area)); заклинания и зачарования: ((min+max)*duration + area) * base / 40
                let c = if g.potion { 0.1 * base * ((mn + mx) * dur.max(1.0) + area.max(1.0)) } else { ((mn + mx) * dur.max(1.0) + area) * base / 40.0 };
                total += c;
                if let Some(cx) = g.cx { l.lab(ui, cx, y, &format!("{:.2}", base)); }
                let self_range = w::gs(v, &format!("{p}/{i}/range")) == "OnSelf";
                if let Some((rx, rw)) = g.rx { l.cho(ui, v, &format!("{p}/{i}/range"), &rng, rx, y, rw); }
                if let Some((ax, aw)) = g.ax { ui.add_enabled_ui(!self_range, |ui| { l.num(ui, v, &format!("{p}/{i}/area"), ax, y, aw); }); }
                ui.add_enabled_ui(!g.no_dur, |ui| { l.num(ui, v, &format!("{p}/{i}/duration"), g.dx.0, y, g.dx.1); });
                ui.add_enabled_ui(!nomag, |ui| {
                    if l.num(ui, v, &format!("{p}/{i}/min_magnitude"), g.mx.0, y, g.mx.1) && g.mirror {
                        let m = v.pointer(&format!("{p}/{i}/min_magnitude")).cloned().unwrap_or(json!(0));
                        w::set(v, &format!("{p}/{i}/max_magnitude"), m);
                    }
                    if !g.mirror { l.num(ui, v, &format!("{p}/{i}/max_magnitude"), g.mx.2, y, g.mx.3); }
                });
                if let Some(tx) = g.tx { l.lab(ui, tx, y, &format!("{:.2}", c)); }
                if w::gs(v, &format!("{p}/{i}/magic_effect")) == "None" { del = Some(i); }
            } else if i == n {
                let mut tmp = json!({"x": "None"});
                if l.cho(ui, &mut tmp, "/x", &ef, g.ex, y, g.ew) && w::gs(&tmp, "/x") != "None" {
                    let pick = w::gs(&tmp, "/x");
                    let one = if super::lookups::no_magnitude(&pick) { 1 } else { 1 };
                    if let Some(Value::Array(a)) = v.pointer_mut(p) { a.push(json!({"magic_effect": pick, "skill": "None", "attribute": "None", "range": "OnSelf", "area": 0, "duration": 1, "min_magnitude": one, "max_magnitude": one})); }
                }
                blank(ui, l, y);
            } else {
                l.at(ui, g.ex, y - l.fh / 2.0, g.ew, l.fh, |ui, rw| { ui.add_enabled_ui(false, |ui| { w::sunken(ui, egui::TextEdit::singleline(&mut String::new()).desired_width(rw).min_size(Vec2::new(0.0, ui.spacing().interact_size.y))); }); });
                blank(ui, l, y);
            }
        }
        if let Some(i) = del { if let Some(Value::Array(a)) = v.pointer_mut(p) { a.remove(i); } }
        total
    }

    fn actor_form(&mut self, ui: &mut Ui, l: &Lay, tag: &[u8; 4], v: &mut Value, sub: &mut usize, err: &str, fin: &mut (bool, bool)) {
        if tag == b"NPC_" { self.npc_form(ui, l, v, sub, err, fin); } else { self.crea_form(ui, l, v, sub, err, fin); }
    }

    /// правая часть формы NPC / существа: вкладки Items и Spells
    fn actor_lists(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, sub: &mut usize, x: f32, y: f32, wd: f32, h: f32, tabs_y: f32, npc: bool) {
        let items = self.ids(&ITEM_TAGS);
        let types = self.item_types();
        if l.btn(ui, x, tabs_y - 9.0, 58.0, 18.0, tl("Items"), *sub != 0) { *sub = 0; }
        if l.btn(ui, x + 62.0, tabs_y - 9.0, 58.0, 18.0, tl("Spells"), *sub != 1) { *sub = 1; }
        if *sub == 1 { { let s = format!("{}_sp_{}", if npc { "npc" } else { "crea" }, w::gs(v, "/id")); self.spell_table(ui, l, v, npc, (x, y, wd, h), &s); } }
        else { { let s = format!("{}_inv_{}", if npc { "npc" } else { "crea" }, w::gs(v, "/id")); inv_table(ui, l, v, &self.icons, "/inventory", &items, &types, (x, y, wd, h), &s); } }
    }

    /// вкладка Spells. У NPC: Spell / Type / From Race / Cast Cost / Cast Chance (заклинания расы только показываются), у существа: Spell / Type
    fn spell_table(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, npc: bool, area: (f32, f32, f32, f32), salt: &str) {
        let sp_ids = self.ids(&[b"SPEL"]);
        let own: Vec<String> = v.pointer("/spells").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        let race_sp: Vec<String> = if npc { self.race_info(&w::gs(v, "/race")).map(|r| r.spells.clone()).unwrap_or_default() } else { vec![] };
        // характеристики для шанса успеха заклинания: автопросчёт или заданные вручную
        let (mut skills, mut will, mut luck) = ([0i32; 27], 0, 0);
        if npc {
            let manual = !w::has_flag(&w::gs(v, "/npc_flags"), "AUTO_CALCULATE") && v.pointer("/data/stats").is_some_and(|x| !x.is_null());
            if manual {
                for i in 0..27 { skills[i] = w::gi(v, &format!("/data/stats/skills/{i}")) as i32; }
                will = w::gi(v, "/data/stats/attributes/2") as i32; luck = w::gi(v, "/data/stats/attributes/7") as i32;
            } else if let Some(c) = self.actor_calc(v) { skills = c.skills; will = c.attrs[2]; luck = c.attrs[7]; }
        }
        // как в TES CS: у NPC с Auto Calculate в списке видны и заклинания, которые подбирает игра (в запись они не пишутся и не удаляются)
        let auto_sp: Vec<String> = if npc && w::has_flag(&w::gs(v, "/npc_flags"), "AUTO_CALCULATE") {
            // CS показывает их в обратном порядке подбора
            match self.actor_calc(v) { Some(c) => self.autocalc_npc_spells(&c.attrs, &c.skills, &w::gs(v, "/race")).into_iter().rev().filter(|a| !own.iter().any(|o| o.eq_ignore_ascii_case(a))).collect(), None => vec![] }
        } else { vec![] };
        let mut rows: Vec<(String, String, bool, i32, i32)> = vec![];
        for (k, id) in own.iter().chain(auto_sp.iter()).chain(race_sp.iter()).enumerate() {
            let from_race = k >= own.len() + auto_sp.len();
            match self.spell_info(id) {
                Some(si) => { let ch = if npc { self.cast_chance(&si, &skills, will, luck) } else { 0 }; rows.push((id.clone(), self.names.spell_type(&si.ty), from_race, si.cost, ch)); }
                None => rows.push((id.clone(), String::new(), from_race, 0, 0)),
            }
        }
        let rc = l.r(area.0, area.1, area.2, area.3);
        let locked = l.is_locked();
        if !locked { reg_drop(ui, rc, "/spells", 3); }
        let heads5 = [(tl("Spell"), 0.27f32), (tl("Type"), 0.2), (tl("From Race"), 0.17), (tl("Cast Cost"), 0.17), (tl("Cast Chance"), 0.19)];
        let heads2 = [(tl("Spell"), 0.7f32), (tl("Type"), 0.3)];
        let heads: &[(&str, f32)] = if npc { &heads5 } else { &heads2 };
        let sz = l.sz_font();
        let yes = tl("yes"); let no = tl("no");
        let t = super::cstable::Tbl { salt, area: rc, sz, rh: l.table_row_h(), heads, n: rows.len(), del_max: own.len(), locked, can_add: true, add_label: tl("Add spell by ID..."), sortable: false };
        let icon = self.icons.tab.get(19);
        let out = super::cstable::cs_table(ui, &t, &mut |ui, r, c, cr| {
            let row = &rows[r];
            match c {
                0 => { let dx = super::cstable::cell_icon(ui, cr, icon); super::cstable::cell_text(ui, cr, dx, &row.0, sz); }
                1 => { super::cstable::cell_text(ui, cr, 3.0, &row.1, sz); }
                2 => { super::cstable::cell_text(ui, cr, 3.0, if row.2 { yes } else { no }, sz); }
                3 => { super::cstable::cell_text(ui, cr, 3.0, &row.3.to_string(), sz); }
                _ => { super::cstable::cell_text(ui, cr, 3.0, &format!("{}%", row.4), sz); }
            }
        });
        table_edit(ui, v, "/spells", 3, salt, tl("Add Spell by ID"), &sp_ids, out);
    }

    /// пустое недоступное поле (когда значение показать нечем)
    fn blank_field(&self, ui: &mut Ui, l: &Lay, x: f32, yc: f32, wd: f32) {
        l.at(ui, x, yc - l.fh / 2.0, wd, l.fh, |ui, rw| { ui.add_enabled_ui(false, |ui| { w::sunken(ui, egui::TextEdit::singleline(&mut String::new()).desired_width(rw).min_size(Vec2::new(0.0, ui.spacing().interact_size.y))); }); });
    }

    fn npc_form(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, sub: &mut usize, err: &str, fin: &mut (bool, bool)) {
        let races = self.ids(&[b"RACE"]);
        let classes = self.ids(&[b"CLAS"]);
        let facs = self.ids(&[b"FACT"]);
        let fk = "/npc_flags";
        let scripts = self.ids(&[b"SCPT"]);
        let uid = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("cur_dlg_uid"))).unwrap_or(0);
        l.labr(ui, 44.0, 19.0, tl("ID")); l.ed(ui, v, "/id", 48.0, 19.0, 176.0, 31);
        l.labr(ui, 44.0, 40.0, tl("Name")); l.ed(ui, v, "/name", 48.0, 40.0, 176.0, 31);
        l.labr(ui, 44.0, 62.0, tl("Script")); l.idc(ui, v, "/script", &scripts, 48.0, 62.0, 144.0);
        if l.btn(ui, 198.0, 62.0 - l.fh / 2.0, 26.0, l.fh, "...", true) { self.want_open = Some((*b"SCPT", w::gs(v, "/script"))); }
        l.labr(ui, 44.0, 84.0, tl("Race")); l.idc_req(ui, v, "/race", &races, 48.0, 84.0, 94.0);
        l.flr(ui, v, fk, "FEMALE", tl("Female"), 176.0, 0.0, 84.0);
        l.labr(ui, 44.0, 108.0, tl("Class")); if l.idc_req(ui, v, "/class", &classes, 48.0, 108.0, 94.0) { self.npc_class_services(v); }
        l.labr(ui, 178.0, 108.0, tl("Level")); l.num(ui, v, "/data/level", 184.0, 108.0, 40.0);
        l.labr(ui, 44.0, 126.0, tl("Faction")); l.labr(ui, 44.0, 138.0, tl("& Rank"));
        // смена фракции сбрасывает звание; без фракции поле звания пустое и недоступно
        if l.idc(ui, v, "/faction", &facs, 48.0, 132.0, 94.0) { w::set(v, "/data/rank", json!(0)); }
        let fac = w::gs(v, "/faction").to_lowercase();
        let rnames: Vec<String> = self.ranks.get(&fac).cloned().unwrap_or_default();
        if fac.is_empty() { self.blank_field(ui, l, 150.0, 132.0, 74.0); }
        else if rnames.is_empty() { l.num(ui, v, "/data/rank", 150.0, 132.0, 74.0); }
        else { l.at(ui, 150.0, 132.0 - l.fh / 2.0, 74.0, l.fh, |ui, rw| { w::choice_i(ui, v, "/data/rank", &rnames[..rnames.len().min(10)], rw); }); }
        // списки голов и причёсок (как списки в CS: части тела выбранной расы и пола)
        let (race, female) = (w::gs(v, "/race"), w::has_flag(&w::gs(v, fk), "FEMALE"));
        let heads = self.body_parts("Head", &race, female);
        let hairs = self.body_parts("Hair", &race, female);
        if let Some(p) = super::cstable::list_box(ui, "npchead", l.r(230.0, 9.0, 284.0, 58.0), l.sz_font(), &heads, &w::gs(v, "/head"), l.is_locked()) { w::set(v, "/head", json!(p)); }
        if let Some(p) = super::cstable::list_box(ui, "npchair", l.r(230.0, 86.0, 284.0, 58.0), l.sz_font(), &hairs, &w::gs(v, "/hair"), l.is_locked()) { w::set(v, "/hair", json!(p)); }
        // файл анимации (MODL), как в TES CS: доступен, пока не стоит Blocked; на кнопке путь выбранного файла
        {
            let anim = w::gs(v, "/mesh");
            let en = !w::has_flag(&w::gs(v, "/flags"), "BLOCKED");
            let lbl = if anim.is_empty() { tl("Add Animation File").to_string() } else { anim.clone() };
            let mk = egui::Id::new(("npc_anim_menu", ui.id()));
            if l.btn_fit(ui, 290.0, 153.0, 164.0, 24.0, &lbl, en) {
                if anim.is_empty() { self.pick_file_dialog(v, "/mesh", "Meshes"); }
                else { ui.data_mut(|d| { let o = d.get_temp::<bool>(mk).unwrap_or(false); d.insert_temp(mk, !o); }); }
            }
            if en && !anim.is_empty() && ui.data(|d| d.get_temp::<bool>(mk)).unwrap_or(false) {
                let br = l.r(290.0, 153.0, 164.0, 24.0);
                let mut close = false;
                let ar = egui::Area::new(mk.with("area")).order(egui::Order::Foreground).fixed_pos(Pos2::new(br.min.x, br.max.y)).show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        let bw = br.width().max(200.0) - 16.0;
                        ui.set_min_width(bw);
                        if ui.add(egui::Button::new(tl("Choose file...")).min_size(Vec2::new(bw, 0.0))).clicked() { self.pick_file_dialog(v, "/mesh", "Meshes"); close = true; }
                        let ns = super::ui::find_nifskope(&self.st.nifskope);
                        let r = ui.add_enabled(ns.is_some(), egui::Button::new(tl("Open in NifSkope")).min_size(Vec2::new(bw, 0.0)));
                        let r = if ns.is_none() { r.on_disabled_hover_text(tl("NifSkope not found (set the path in Preferences)")) } else { r };
                        if r.clicked() { if let Some(ns) = ns { self.open_in_nifskope(&ns, &anim); } close = true; }
                        if ui.add(egui::Button::new(tl("Show in folder")).min_size(Vec2::new(bw, 0.0))).clicked() { self.show_in_folder("Meshes", &anim); close = true; }
                        if ui.add(egui::Button::new(tl("Remove Animation File")).min_size(Vec2::new(bw, 0.0))).clicked() { w::set(v, "/mesh", json!("")); close = true; }
                    });
                });
                let pressed_out = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !ar.response.rect.contains(q) && !br.contains(q)));
                if close || pressed_out || ui.input(|i| i.key_pressed(egui::Key::Escape)) { ui.data_mut(|d| d.insert_temp(mk, false)); }
            }
        }
        l.flr_row(ui, v, fk, &[("ESSENTIAL", "Essential", 9.0), ("/flags:PERSISTENT", "Corpses Persist", 75.0), ("RESPAWN", "Respawn", 168.0)], 166.0, 268.0);
        // характеристики: при Auto Calculate показываются рассчитанные значения (недоступны), иначе правятся вручную
        let auto = w::has_flag(&w::gs(v, fk), "AUTO_CALCULATE");
        let has_stats = !v.pointer("/data/stats").map(|x| x.is_null()).unwrap_or(true);
        let editable = !auto && has_stats;
        let calc = if editable { None } else { self.actor_calc(v) };
        let mut tmp = calc.as_ref().map(|c| json!({"stats": c.to_json()})).unwrap_or(Value::Null);
        let shown = editable || calc.is_some();
        let str_now = if editable { w::gi(v, "/data/stats/attributes/0") as i32 } else { calc.as_ref().map(|c| c.attrs[0]).unwrap_or(-1) };
        let cur_w = self.inv_weight(v, "/inventory");
        let cap = if str_now >= 0 { format!("{}", (str_now as f32 * self.gmst_f("fEncumbranceStrMult", 5.0)).round() as i64) } else { "?".to_string() };
        l.labc(ui, 372.0, 191.0, &format!("{} {}/{}", tl("Encumbrance"), cur_w.round() as i64, cap));
        l.group(ui, 6.0, 194.0, 128.0, 110.0, tl("Attributes"));
        let short = ["Str", "Int", "Wil", "Agi", "Spd", "End", "Per", "Luc"];
        let order = [0usize, 4, 1, 5, 2, 6, 3, 7];
        let (tv, base): (&mut Value, &str) = if editable { (&mut *v, "/data/stats") } else { (&mut tmp, "/stats") };
        ui.add_enabled_ui(editable, |ui| {
            for (k, &ai) in order.iter().enumerate() {
                let (col, row) = (k % 2, k / 2);
                let (x, y) = (14.0 + 65.0 * col as f32, 216.0 + 20.3 * row as f32);
                l.lab(ui, x, y, short[ai]);
                if shown { l.num(ui, tv, &format!("{base}/attributes/{ai}"), x + 22.0, y, 28.0); } else { self.blank_field(ui, l, x + 22.0, y, 28.0); }
            }
            for (lb, pp, y) in [(tl("Health"), "health", 205.0f32), (tl("Magicka"), "magicka", 226.0), (tl("Fatigue"), "fatigue", 246.0)] {
                l.labr(ui, 179.0, y, lb);
                if shown { l.num(ui, tv, &format!("{base}/{pp}"), 183.0, y, 36.0); } else { self.blank_field(ui, l, 183.0, y, 36.0); }
            }
        });
        l.labr(ui, 179.0, 265.0, tl("Disp")); l.num(ui, v, "/data/disposition", 183.0, 265.0, 36.0);
        l.labr(ui, 179.0, 286.0, tl("Rep")); l.num(ui, v, "/data/reputation", 183.0, 286.0, 36.0);
        l.lab(ui, 8.0, 311.0, tl("Blood Texture:"));
        self.blood_combo(ui, l, v, 8.0, 329.0, 118.0);
        // Auto Calculate: выключение превращает рассчитанные значения в ручные, включение прячет ручные (при повторном выключении возвращаются)
        l.fl(ui, v, fk, "AUTO_CALCULATE", tl("Auto Calculate Stats"), 134.0, 329.0);
        let auto_now = w::has_flag(&w::gs(v, fk), "AUTO_CALCULATE");
        if auto_now != auto {
            let key = egui::Id::new(("nstats_stash", uid));
            if auto_now {
                if let Some(st) = v.pointer("/data/stats").filter(|x| !x.is_null()).cloned() { ui.data_mut(|d| d.insert_temp(key, st)); }
                if let Some(o) = v.pointer_mut("/data").and_then(|x| x.as_object_mut()) { o.remove("stats"); }
                // галочку вернули: подобранные игрой заклинания снова считаются сами и из списка NPC убираются (как в TES CS)
                if let Some(c) = self.actor_calc(v) {
                    let auto_sp = self.autocalc_npc_spells(&c.attrs, &c.skills, &w::gs(v, "/race"));
                    if let Some(a) = v.pointer_mut("/spells").and_then(|x| x.as_array_mut()) { a.retain(|x| !x.as_str().is_some_and(|s| auto_sp.iter().any(|t| t.eq_ignore_ascii_case(s)))); }
                }
            } else {
                let calc = self.actor_calc(v);
                // как TES CS: снятая галочка оставляет значения, рассчитанные по расе, классу и уровню (прежние ручные — только если расчёт невозможен)
                let st = calc.as_ref().map(|c| c.to_json()).or_else(|| ui.data(|d| d.get_temp::<Value>(key)))
                    .unwrap_or_else(|| json!({"attributes": [50, 50, 50, 50, 50, 50, 50, 50], "skills": vec![5; 27], "health": 50, "magicka": 50, "fatigue": 200}));
                if let Some(o) = v.pointer_mut("/data").and_then(|x| x.as_object_mut()) { o.insert("stats".into(), st); }
                // как TES CS: у NPC с Auto Calculate игра сама подбирает заклинания; при снятии галочки CS записывает их в список NPC,
                // иначе NPC их потерял бы. Подбор по рассчитанным характеристикам, тем же алгоритмом, что у движка
                {
                    if let Some(c) = calc {
                        let race = w::gs(v, "/race");
                        let auto_sp = self.autocalc_npc_spells(&c.attrs, &c.skills, &race);
                        if !auto_sp.is_empty() {
                            if v.pointer("/spells").map_or(true, |x| !x.is_array()) { v["spells"] = json!([]); }
                            if let Some(a) = v.pointer_mut("/spells").and_then(|x| x.as_array_mut()) {
                                for id in auto_sp { if !a.iter().any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(&id))) { a.push(Value::String(id)); } }
                            }
                        }
                    }
                }
            }
        }
        // навыки: таблица «значение / навык»
        let sk_area = (7.0f32, 353.0f32, 209.0f32, 106.0f32);
        let has_stats = !v.pointer("/data/stats").map(|x| x.is_null()).unwrap_or(true);
        let editable = !auto_now && has_stats;
        if !auto_now && !has_stats {
            l.at(ui, sk_area.0, sk_area.1, sk_area.2, 24.0, |ui, _| { if ui.button(tl("Create manual stats")).clicked() { w::set(v, "/data/stats", json!({"attributes": [50, 50, 50, 50, 50, 50, 50, 50], "skills": vec![5; 27], "health": 50, "magicka": 50, "fatigue": 200})); } });
        } else {
            let rc = l.r(sk_area.0, sk_area.1, sk_area.2, sk_area.3);
            let nm: Vec<String> = SKILLS.iter().map(|s| self.names.skill(s)).collect();
            let sz = l.sz_font();
            let heads = [(tl("Stat Value"), 0.3f32), (tl("Skill"), 0.62), ("", 0.08)];
            let skcalc = if editable { None } else { self.actor_calc(v) };
            // при Auto Calculate значения только показываются (обычным цветом, как в CS): полей ввода нет, блокировать таблицу не нужно
            let t = super::cstable::Tbl { salt: "npcsk", area: rc, sz, rh: l.table_row_h(), heads: &heads, n: 27, del_max: 0, locked: l.is_locked(), can_add: false, add_label: "", sortable: true };
            let skv: Vec<i64> = (0..27).map(|i| if editable { w::gi(v, &format!("/data/stats/skills/{i}")) } else { skcalc.as_ref().map(|c| c.skills[i] as i64).unwrap_or(0) }).collect();
            let mut ord = super::cstable::sorted_order(27, super::cstable::sort_state(ui, "npcsk"), |i, c| if c == 0 { (skv[i], String::new()) } else { (0, nm[i].to_lowercase()) });
            // пока вводится число, строки не перескакивают: порядок пересчитается, когда поле потеряет фокус
            let ord_id = egui::Id::new(("npcsk_ord", uid));
            if ui.ctx().wants_keyboard_input() { if let Some(o) = ui.data(|d| d.get_temp::<Vec<usize>>(ord_id)).filter(|o| o.len() == 27) { ord = o; } }
            ui.data_mut(|d| d.insert_temp(ord_id, ord.clone()));
            super::cstable::cs_table(ui, &t, &mut |ui, r, c, cr| {
                let r = ord[r];
                if c == 0 {
                    if editable { ui.visuals_mut().extreme_bg_color = egui::Color32::TRANSPARENT; ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE; ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE; w::num(ui, v, &format!("/data/stats/skills/{r}"), cr.width()); }
                    else if let Some(sc) = &skcalc { super::cstable::cell_text(ui, cr, 3.0, &sc.skills[r].to_string(), sz); }
                } else if c == 1 { super::cstable::cell_text(ui, cr, 3.0, &nm[r], sz); }
            });
        }
        self.actor_lists(ui, l, v, sub, 229.0, 235.0, 285.0, 219.0, 210.0, true);
        if l.btn(ui, 7.0, 465.0, 66.0, 24.0, tl("Dialogue"), true) { self.open_dialogue_for(ui.ctx(), &w::gs(v, "/id")); }
        l.btn(ui, 83.0, 465.0, 66.0, 24.0, tl("Animation"), false);
        if l.btn(ui, 158.0, 465.0, 66.0, 24.0, "AI", true) { let uid = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("cur_dlg_uid"))).unwrap_or(0); self.open_ai_data(uid, v, true); }
        *fin = l.footer(ui, v, &Foot { persist: None, blocked: (283.0, 477.0), save: (365.0, 466.0, 68.0, 22.0), cancel: (446.0, 466.0, 68.0, 22.0), save_label: "Save" }, err);
    }

    fn blood_combo(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, x: f32, yc: f32, wd: f32) {
        l.at(ui, x, yc - l.fh / 2.0, wd, l.fh, |ui, rw| {
            let mut b = w::gi(v, "/blood_type");
            let cur = BLOOD.get(b as usize).copied().unwrap_or("?");
            super::widgets::combo_ui(ui, "blood", rw, &tl(cur), |ui| {
                for (i, n) in BLOOD.iter().enumerate() { if ui.selectable_label(b == i as i64, tl(n)).clicked() { b = i as i64; w::set(v, "/blood_type", json!(b)); } }
            });
        });
    }

    fn crea_form(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, sub: &mut usize, err: &str, fin: &mut (bool, bool)) {
        let fk = "/creature_flags";
        let scripts = self.ids(&[b"SCPT"]);
        let sg = self.ids(&[b"CREA"]);
        l.labr(ui, 46.0, 22.0, tl("ID")); l.ed(ui, v, "/id", 52.0, 22.0, 215.0, 31);
        l.labr(ui, 46.0, 47.0, tl("Name")); l.ed(ui, v, "/name", 52.0, 47.0, 215.0, 31);
        l.labr(ui, 46.0, 72.0, tl("Script")); l.idc(ui, v, "/script", &scripts, 52.0, 72.0, 184.0);
        if l.btn(ui, 244.0, 72.0 - l.fh / 2.0, 23.0, l.fh, "...", true) { self.want_open = Some((*b"SCPT", w::gs(v, "/script"))); }
        l.labr(ui, 46.0, 102.0, tl("Type")); l.cho(ui, v, "/data/creature_type", &[("Normal", tl("Normal").into()), ("Daedra", tl("Daedra").into()), ("Undead", tl("Undead").into()), ("Humanoid", tl("Humanoid").into())], 52.0, 102.0, 114.0);
        l.labr(ui, 220.0, 102.0, tl("Level")); l.num(ui, v, "/data/level", 224.0, 102.0, 43.0);
        l.flr_row(ui, v, fk, &[("ESSENTIAL", "Essential", 14.0), ("/flags:PERSISTENT", "Corpses Persist", 96.0), ("RESPAWN", "Respawn", 205.0)], 140.0, 278.0);
        l.group(ui, 8.0, 171.0, 167.0, 113.0, tl("Attributes"));
        let short = ["Str", "Int", "Wil", "Agi", "Spd", "End", "Per", "Luc"];
        let keys = ["strength", "intelligence", "willpower", "agility", "speed", "endurance", "personality", "luck"];
        let order = [0usize, 4, 1, 5, 2, 6, 3, 7];
        for (k, &ai) in order.iter().enumerate() {
            let col = k % 2; let row = k / 2;
            let x = 14.0 + 80.0 * col as f32; let y = 195.0 + 24.0 * row as f32;
            l.lab(ui, x, y, short[ai]); l.num(ui, v, &format!("/data/{}", keys[ai]), x + 28.0, y, 43.0);
        }
        for (i, (lb, pp)) in [("Health", "health"), ("Spell Pts", "magicka"), ("Fatigue", "fatigue"), ("Soul", "soul")].iter().enumerate() {
            let y = 188.0 + 25.5 * i as f32;
            l.labr(ui, 226.0, y, tl(lb)); l.num(ui, v, &format!("/data/{pp}"), 231.0, y, 36.0);
        }
        l.group(ui, 8.0, 303.0, 105.0, 93.0, tl("Skills"));
        for (i, (lb, pp)) in [("Combat", "combat"), ("Magic", "magic"), ("Stealth", "stealth")].iter().enumerate() {
            let y = 325.0 + 25.0 * i as f32;
            l.labr_fit(ui, 54.0, y, tl(lb), 42.0); l.num(ui, v, &format!("/data/{pp}"), 58.0, y, 41.0);
        }
        l.lab(ui, 190.0, 299.0, "Min"); l.lab(ui, 238.0, 299.0, "Max");
        for i in 1..=3 {
            let y = 321.0 + 27.0 * (i - 1) as f32;
            l.lab(ui, 124.0, y, &format!("{} {i}", tl("Attack")));
            l.num(ui, v, &format!("/data/attack{i}/0"), 183.0, y, 36.0);
            l.num(ui, v, &format!("/data/attack{i}/1"), 233.0, y, 36.0);
        }
        self.pick_btn(ui, l, v, "/mesh", 283.0, 14.0, 209.0, 28.0, "Meshes");
        l.lab_fit(ui, 284.0, 58.0, tl("Scale"), 33.0);
        // у масштаба 1.0 в записи нет поля: показываем 1.00 и добавляем поле, только если значение изменили
        if v.pointer("/scale").is_some() { l.num(ui, v, "/scale", 319.0, 58.0, 57.0); }
        else { let mut tmp = json!({"scale": 1.0}); if l.num(ui, &mut tmp, "/scale", 319.0, 58.0, 57.0) { w::set(v, "/scale", tmp["scale"].clone()); } }
        l.flr(ui, v, fk, "WEAPON_AND_SHIELD", "Weapon & Shield", 388.0, 0.0, 58.0);
        l.group(ui, 284.0, 75.0, 208.0, 56.0, tl("Movement"));
        l.fl(ui, v, fk, "FLIES", tl("Flies"), 294.0, 94.0);
        l.fl(ui, v, fk, "WALKS", tl("Walks"), 352.0, 94.0);
        l.fl(ui, v, fk, "SWIMS", tl("Swims"), 416.0, 94.0);
        l.fl(ui, v, fk, "BIPED", tl("Biped"), 318.0, 116.0);
        l.labc(ui, 388.0, 147.0, &format!("{} ?/250", tl("Encumbrance")));
        self.actor_lists(ui, l, v, sub, 293.0, 192.0, 191.0, 239.0, 172.0, false);
        l.labr(ui, 127.0, 417.0, tl("Blood Texture:")); self.blood_combo(ui, l, v, 132.0, 417.0, 137.0);
        l.labr(ui, 127.0, 444.0, tl("Sound Gen Creature:"));
        l.idc(ui, v, "/sound", &sg, 132.0, 444.0, 137.0);
        if l.btn(ui, 7.0, 468.0, 79.0, 25.0, tl("Dialogue"), true) { self.open_dialogue_for(ui.ctx(), &w::gs(v, "/id")); }
        l.btn(ui, 103.0, 468.0, 82.0, 25.0, tl("Animation"), false);
        if l.btn(ui, 193.0, 468.0, 76.0, 25.0, "AI", true) { let uid = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("cur_dlg_uid"))).unwrap_or(0); self.open_ai_data(uid, v, false); }
        *fin = l.footer(ui, v, &Foot { persist: None, blocked: (276.0, 467.0), save: (358.0, 456.0, 66.0, 22.0), cancel: (430.0, 456.0, 66.0, 22.0), save_label: "Save" }, err);
    }
}


pub struct EffG {
    y0: f32, step: f32, ex: f32, ew: f32, sx: f32, sw: f32,
    cx: Option<f32>, rx: Option<(f32, f32)>, ax: Option<(f32, f32)>,
    dx: (f32, f32), mx: (f32, f32, f32, f32), tx: Option<f32>,
    /// постоянный эффект (заклинание-характеристика, проклятие, болезнь, мор): Duration всегда 0 и недоступна
    no_dur: bool,
    hx: Option<[(f32, &'static str); 7]>, hy: f32, mirror: bool, potion: bool,
}

/// какие записи можно перетащить в список данного вида (0 — инвентарь, 1 — список уровней предметов, 2 — список уровней существ, 3 — заклинания)
pub fn drop_allowed(kind: u8, tag: &[u8; 4]) -> bool {
    match kind { 0 | 1 => ITEM_TAGS.iter().any(|t| *t == tag), 2 => tag == b"CREA" || tag == b"LEVC", 3 => tag == b"SPEL", super::actor_preview::CREATURE_DROP => tag == b"CREA", _ => false }
}

/// добавляет сброшенную запись в список формы
pub fn apply_drop(v: &mut Value, path: &str, kind: u8, id: &str) {
    let Some(Value::Array(a)) = v.pointer_mut(path) else { return };
    match kind {
        0 => {
            if let Some(Value::Array(row)) = a.iter_mut().find(|r| r.pointer("/1").and_then(|x| x.as_str()).map(|s| s.eq_ignore_ascii_case(id)).unwrap_or(false)) {
                let n = row.first().and_then(|x| x.as_i64()).unwrap_or(1);
                row[0] = json!(n + 1);
            } else { a.push(json!([1, id])); }
        }
        1 | 2 => a.push(json!([id, 1])),
        _ => { if !a.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case(id)).unwrap_or(false)) { a.push(json!(id)); } }
    }
}

/// область списка принимает сбрасываемые записи (у заблокированной записи не принимает)
pub fn reg_drop(ui: &Ui, rc: Rect, path: &str, kind: u8) {
    let ctx = ui.ctx();
    let Some(inner) = ctx.input(|i| i.viewport().inner_rect) else { return };
    let Some(uid) = ctx.data(|d| d.get_temp::<u64>(egui::Id::new("cur_dlg_uid"))) else { return };
    let screen = rc.translate(inner.min.to_vec2());
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<(u64, Rect, String, u8)>>(egui::Id::new("drop_registry")).push((uid, screen, path.to_string(), kind)));
}

/// значок вида записи для строки таблицы
fn kind_icon<'a>(icons: &'a super::icons::Icons, tag: Option<[u8; 4]>) -> Option<&'a egui::TextureHandle> {
    tag.and_then(|t| super::icons::tab_index(&t)).and_then(|i| icons.tab.get(i))
}

/// результат добавления записи формой «добавить по ID» (или удаления): общий для всех таблиц содержимого
pub fn table_edit(ui: &mut Ui, v: &mut Value, p: &str, kind: u8, salt: &str, title: &str, opts: &[String], out: super::cstable::TableOut) {
    if let Some(i) = out.del { if let Some(Value::Array(a)) = v.pointer_mut(p) { if i < a.len() { a.remove(i); } } }
    if out.add { super::cstable::open_add(ui, salt); }
    if let Some(id) = super::cstable::add_form(ui, salt, title, opts) {
        apply_drop(v, p, kind, &id);
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("cst_goto_last"), true));
    }
}

/// таблица «Count / Object ID / Type» (контейнер, инвентарь NPC и существа) в стиле CS; добавление — правой кнопкой по таблице
pub fn inv_table(ui: &mut Ui, l: &Lay, v: &mut Value, icons: &super::icons::Icons, p: &str, opts: &[String], types: &std::collections::HashMap<String, ItemKind>, area: (f32, f32, f32, f32), salt: &str) {
    let rc = l.r(area.0, area.1, area.2, area.3);
    let locked = l.is_locked();
    if !locked { reg_drop(ui, rc, p, 0); }
    let n = v.pointer(p).and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
    let heads = [(tl("Count"), 0.18f32), (tl("Object ID"), 0.54), (tl("Type"), 0.28)];
    let sz = l.sz_font();
    let t = super::cstable::Tbl { salt, area: rc, sz, rh: l.table_row_h(), heads: &heads, n, del_max: n, locked, can_add: true, add_label: tl("Add item by ID..."), sortable: false };
    let out = super::cstable::cs_table(ui, &t, &mut |ui, r, c, cr| {
        match c {
            0 => { ui.visuals_mut().extreme_bg_color = egui::Color32::TRANSPARENT; ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE; ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE; w::num(ui, v, &format!("{p}/{r}/0"), cr.width()); }
            1 => {
                let id = w::gs(v, &format!("{p}/{r}/1"));
                let k = types.get(&id.to_lowercase());
                let dx = super::cstable::cell_icon(ui, cr, kind_icon(icons, k.map(|k| k.tag)));
                super::cstable::cell_text(ui, cr, dx, &id, sz);
            }
            2 => { let id = w::gs(v, &format!("{p}/{r}/1")); super::cstable::cell_text(ui, cr, 3.0, types.get(&id.to_lowercase()).map(|k| k.title).unwrap_or(""), sz); }
            _ => {}
        }
    });
    table_edit(ui, v, p, 0, salt, tl("Add Item by ID"), opts, out);
}

/// таблица списка уровней: PC Lvl / название; редактируется уровень, добавление — правой кнопкой по таблице
pub fn lev_table(ui: &mut Ui, l: &Lay, v: &mut Value, icons: &super::icons::Icons, lk: &str, ids: &[String], head: &str, types: &std::collections::HashMap<String, ItemKind>, area: (f32, f32, f32, f32)) {
    let rc = l.r(area.0, area.1, area.2, area.3);
    let locked = l.is_locked();
    let kind = if lk == "/creatures" { 2 } else { 1 };
    if !locked { reg_drop(ui, rc, lk, kind); }
    let n = v.pointer(lk).and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
    let heads = [(tl("PC Lvl"), 0.15f32), (head, 0.73), ("", 0.12)];
    let sz = l.sz_font();
    let t = super::cstable::Tbl { salt: lk, area: rc, sz, rh: l.table_row_h(), heads: &heads, n, del_max: n, locked, can_add: true, add_label: tl("Add item by ID..."), sortable: false };
    let out = super::cstable::cs_table(ui, &t, &mut |ui, r, c, cr| {
        match c {
            0 => { ui.visuals_mut().extreme_bg_color = egui::Color32::TRANSPARENT; ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE; ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE; w::num(ui, v, &format!("{lk}/{r}/1"), cr.width()); }
            1 => {
                let id = w::gs(v, &format!("{lk}/{r}/0"));
                let k = types.get(&id.to_lowercase());
                let dx = super::cstable::cell_icon(ui, cr, kind_icon(icons, k.map(|k| k.tag)));
                super::cstable::cell_text(ui, cr, dx, &id, sz);
            }
            _ => {}
        }
    });
    table_edit(ui, v, lk, kind, lk, tl(if kind == 2 { "Add Creature by ID" } else { "Add Item by ID" }), ids, out);
}

// ---------- блок Reference Data формы объекта из окна рендера ----------
impl App {
    /// блок Reference Data: (x0, y0) - левый верхний угол в координатах формы, k - размер и расположение
    #[allow(clippy::too_many_arguments)]
    pub fn ref_block(&mut self, ui: &mut Ui, l0: &Lay, tag: &[u8; 4], rd: &mut super::refform::RefEd, x0: f32, y0: f32, k: super::refform::Blk) {
        use super::refform::extra_caps;
        let l = l0.sub(l0.fh.clamp(15.0, 26.0));
        let marker = rd.marker.is_some();
        let (mut extra_ok, health_ok, soul_ok, mut tele_ok, lock_ok) = extra_caps(tag);
        if marker { extra_ok = false; tele_ok = false; }
        let uses = matches!(&tag[..], b"LOCK" | b"PROB" | b"REPA" | b"APPA");
        let fh = l.fh;
        let souls = self.ids(&[b"CREA"]);
        let globals = self.ids(&[b"GLOB"]);
        let cells: Vec<String> = {
            let mut c: Vec<String> = self.by_type.get(b"CELL").map(|v| v.iter().filter_map(|&(f, r)| { let rec = &self.files[f].recs[r]; if rec.extra.is_empty() && !rec.id.is_empty() { Some(rec.id.clone()) } else { None } }).collect()).unwrap_or_default();
            c.sort_by_key(|s| s.to_lowercase()); c.dedup();
            let td = w::gs(&rd.rv, "/tdisp");
            if !td.is_empty() { c.insert(0, td); }
            c
        };
        let keys = self.ids(&[b"MISC"]);
        let spells = self.ids(&[b"SPEL"]);
        let (owners, src_faction): (Rc<Vec<String>>, Option<String>) = (rd.owners.clone(), w::gs(&rd.rv, "/owner").strip_prefix("Faction ").map(|s| s.to_string()));
        let ranks: Vec<String> = src_faction.as_ref().and_then(|f| self.ranks.get(&f.to_lowercase()).cloned()).unwrap_or_default();
        // флаг Blocked записи закрывает правку записи, но не положение объекта в ячейке
        let base_locked = false;
        let panel = ui.visuals().panel_fill;
        let dirty = rd.dirty();
        let can_jump = if marker { true } else { w::gb(&rd.rv, "/tele") && rd.item.get("destination").map_or(false, |d| !d.is_null()) };
        let mut act = 0u8;
        let mut apply = false;
        // «Health Left» при включении Extra Data: максимальная прочность (число использований) предмета
        let hdef: i64 = {
            let id = w::gs(&rd.item, "/id").to_lowercase();
            let key = (String::from_utf8_lossy(&tag[..]).to_string(), id);
            let path = if matches!(&tag[..], b"LOCK" | b"PROB" | b"REPA") { "/data/uses" } else { "/data/health" };
            self.win.get(&key).and_then(|&(f, r)| self.files[f].record_json(r).ok()).map(|v| w::gi(&v, path)).unwrap_or(0)
        };
        let item_has_health = rd.item.get("health_left").map_or(false, |x| !x.is_null());
        let rv = &mut rd.rv;
        ui.scope(|ui| {
            l.apply_style(ui);
            let en = |on: bool| l.set_blocked(base_locked || !on);
            en(true);
            // заголовок блока: подпись на линии, это не кнопка
            {
                let c = ui.visuals().weak_text_color();
                let ln = ui.visuals().widgets.noninteractive.bg_stroke.color;
                let t = tl("Reference Data");
                let tw = ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(l.sz), c).size().x / l.sx;
                let (xa, xb, yy) = (x0 + 8.0, x0 + k.w - 8.0, y0 + 14.0);
                ui.painter().line_segment([l.r(xa, yy, 0.0, 0.0).min, l.r(xb, yy, 0.0, 0.0).min], egui::Stroke::new(1.0, ln));
                ui.painter().rect_filled(l.r(x0 + k.w / 2.0 - tw / 2.0 - 8.0, yy - fh / 2.0, tw + 16.0, fh), 0.0, panel);
                l.labc(ui, x0 + k.w / 2.0, yy, t);
            }
            // положение и поворот: у блока справа и у компактного блока рядом, иначе друг под другом
            let (pos_at, rot_at) = if k.wide { ((x0 + 8.0, y0 + 38.0), (x0 + 188.0, y0 + 38.0)) } else if k.side || (!extra_ok && !tele_ok && !lock_ok && !marker) {
                if k.side { ((x0 + 8.0, y0 + 34.0), (x0 + 8.0, y0 + 168.0)) } else { ((x0 + 8.0, y0 + 34.0), (x0 + 188.0, y0 + 34.0)) }
            } else { ((x0 + 8.0, y0 + 38.0), (x0 + 8.0, y0 + 172.0)) };
            for (g, ((gx, gy), title, keys, dec, mp)) in [(pos_at, "Position", ["/px", "/py", "/pz"], 3usize, ["/mpx", "/mpy", "/mpz"]), (rot_at, "Rotation", ["/rx", "/ry", "/rz"], 1usize, ["/mrx", "/mry", "/mrz"])].into_iter().enumerate() {
                l.group(ui, gx, gy, 172.0, 126.0, tl(title));
                for i in 0..3 {
                    let yc = gy + 34.0 + 32.0 * i as f32;
                    l.lab(ui, gx + 8.0, yc, ["X", "Y", "Z"][i]);
                    l.at(ui, gx + 24.0, yc - fh / 2.0, 90.0, fh, |ui, rw| { w::numd(ui, rv, keys[i], rw, dec); });
                    let step = w::gf(rv, mp[i]);
                    let d = l.spin(ui, gx + 116.0, yc - fh / 2.0, 13.0, fh, &format!("{g}{i}"));
                    if d != 0 {
                        let nv = w::gf(rv, keys[i]) + d as f64 * step;
                        let nv = if g == 1 { (nv * 10.0).round() / 10.0 } else { (nv * 1000.0).round() / 1000.0 };
                        w::set(rv, keys[i], json!(nv));
                    }
                    l.at(ui, gx + 132.0, yc - fh / 2.0, 36.0, fh, |ui, rw| { w::num(ui, rv, mp[i], rw); });
                }
            }
            // масштаб, блокировка и кнопки блока: положение зависит от раскладки
            let compact = !k.side && !marker && !extra_ok && !tele_ok && !lock_ok;
            let (scx, scy) = if k.side { (x0 + 16.0, y0 + 312.0) } else if compact { (x0 + 372.0, y0 + 52.0) } else if k.wide { (x0 + 376.0, y0 + 52.0) } else { (x0 + 192.0, y0 + 52.0) };
            en(true);
            l.lab(ui, scx, scy, tl("3D Scale"));
            l.at(ui, scx + 66.0, scy - fh / 2.0, 72.0, fh, |ui, rw| { w::numd(ui, rv, "/sc", rw, 2); });
            let (bcx, bcy) = if k.side { (x0 + 16.0, y0 + 342.0) } else if compact { (x0 + 372.0, y0 + 90.0) } else if k.wide { (x0 + 10.0, y0 + 182.0) } else { (x0 + 10.0, y0 + 318.0) };
            l.cb(ui, rv, "/blocked", tl("Reference Blocked"), bcx, bcy);
            let (sbx, sby, sbw) = if k.side { (x0 + 8.0, y0 + 360.0, 84.0) } else if compact { (x0 + 372.0, y0 + 112.0, 80.0) } else if k.wide { (x0 + 188.0, y0 + 180.0, 84.0) } else { (x0 + k.w - 190.0, y0 + 306.0, 86.0) };
            let (rbx, rby) = if k.side { (x0 + 100.0, sby) } else if compact { (x0 + 460.0, sby) } else if k.wide { (x0 + 280.0, sby) } else { (x0 + k.w - 98.0, sby) };
            if l.btn(ui, sbx, sby, sbw, 24.0, tl("Save"), dirty) { act = 2; }
            if l.btn(ui, rbx, rby, sbw, 24.0, tl("Revert"), dirty) { act = 3; }
            if !(extra_ok || tele_ok || lock_ok || marker) { return; }
            // Extra Data: здоровье и душа только там, где они бывают, владелец у всего, у чего он есть; пустых мест нет
            if extra_ok {
                let xe = x0 + if k.wide { 184.0 } else { 0.0 };
                let ex_on = w::gb(rv, "/extra");
                let rows = if health_ok { 24.0 } else { 0.0 } + if soul_ok { 40.0 } else { 0.0 };
                let ay = y0 + 100.0 + rows;
                en(true);
                l.group(ui, xe + 188.0, y0 + 76.0, 224.0, ay + 134.0 - (y0 + 76.0), "");
                ui.painter().rect_filled(l.r(xe + 192.0, y0 + 76.0 - fh / 2.0, 88.0, fh), 0.0, panel);
                let was_on = w::gb(rv, "/extra");
                l.cb(ui, rv, "/extra", tl("Extra Data"), xe + 194.0, y0 + 76.0);
                if !was_on && w::gb(rv, "/extra") && !item_has_health && w::gi(rv, "/health") == 0 { w::set(rv, "/health", json!(hdef)); }
                let mut yy = y0 + 100.0;
                if health_ok {
                    en(ex_on);
                    l.lab(ui, xe + 232.0, yy, if uses { tl("Uses Left") } else { tl("Health Left") });
                    if ex_on { l.at(ui, xe + 318.0, yy - fh / 2.0, 62.0, fh, |ui, rw| { w::num(ui, rv, "/health", rw); }); } else { l.blank(ui, xe + 318.0, yy, 62.0); }
                    yy += 24.0;
                }
                if soul_ok {
                    en(ex_on);
                    l.labc(ui, xe + 300.0, yy + 2.0, tl("Soul"));
                    l.idc(ui, rv, "/soul", &souls, xe + 196.0, yy + 24.0, 208.0);
                }
                en(ex_on);
                l.group(ui, xe + 194.0, ay, 212.0, 130.0, tl("Assignable Data"));
                l.labc(ui, xe + 300.0, ay + 28.0, tl("Owner"));
                if l.idc(ui, rv, "/owner", &owners, xe + 200.0, ay + 48.0, 200.0) { w::set(rv, "/rank", json!(0)); w::set(rv, "/global", json!("")); }
                l.labc(ui, xe + 300.0, ay + 69.0, tl("Global Variable/Rank"));
                if src_faction.is_some() {
                    if ranks.is_empty() { l.num(ui, rv, "/rank", xe + 200.0, ay + 89.0, 200.0); }
                    else { l.at(ui, xe + 200.0, ay + 89.0 - fh / 2.0, 200.0, fh, |ui, rw| { w::choice_i(ui, rv, "/rank", &ranks[..ranks.len().min(10)], rw); }); }
                } else {
                    l.idc(ui, rv, "/global", &globals, xe + 200.0, ay + 89.0, 200.0);
                }
                let can_apply = ex_on && !w::gs(rv, "/owner").is_empty();
                en(can_apply);
                if l.btn(ui, xe + 214.0, ay + 104.0, 172.0, 24.0, tl("Apply to Selection"), can_apply) { apply = true; }
            }
            // Teleport: у двери настоящий, у стрелки DoorMarker показывает дверь, которая сюда ведет
            if tele_ok || marker {
                let ty = if marker { y0 + 76.0 } else { y0 + 38.0 };
                let tx = if marker { x0 + 188.0 } else { x0 + 420.0 };
                en(tele_ok);
                l.group(ui, tx, ty, 172.0, 112.0, "");
                ui.painter().rect_filled(l.r(tx + 4.0, ty - fh / 2.0, 80.0, fh), 0.0, panel);
                if marker { en(false); l.lab(ui, tx + 26.0, ty, tl("Teleport")); } else { l.cb(ui, rv, "/tele", tl("Teleport"), tx + 6.0, ty); }
                let t_on = marker || w::gb(rv, "/tele");
                en(t_on && !marker);
                l.labc(ui, tx + 86.0, ty + 26.0, tl("Load Cell"));
                l.idc(ui, rv, "/tcell", &cells, tx + 6.0, ty + 48.0, 160.0);
                en(true);
                if l.btn(ui, tx + 26.0, ty + 66.0, 120.0, 26.0, if marker != rd.back.is_some() { tl("Select Door") } else { tl("Select Marker") }, can_jump || rd.back.is_some()) { act = 1; }
            }
            // Locked
            if lock_ok {
                let ly = if tele_ok { y0 + 160.0 } else { y0 + 38.0 };
                en(true);
                l.group(ui, x0 + 420.0, ly, 172.0, 138.0, "");
                ui.painter().rect_filled(l.r(x0 + 424.0, ly - fh / 2.0, 80.0, fh), 0.0, panel);
                l.cb(ui, rv, "/lock", tl("Locked"), x0 + 426.0, ly);
                let k_on = w::gb(rv, "/lock");
                en(k_on);
                l.lab(ui, x0 + 440.0, ly + 30.0, tl("Level"));
                if k_on { l.at(ui, x0 + 492.0, ly + 30.0 - fh / 2.0, 60.0, fh, |ui, rw| { w::num(ui, rv, "/level", rw); }); } else { l.blank(ui, x0 + 492.0, ly + 30.0, 60.0); }
                l.lab(ui, x0 + 428.0, ly + 64.0, tl("Key"));
                l.idc(ui, rv, "/key", &keys, x0 + 462.0, ly + 64.0, 122.0);
                l.lab(ui, x0 + 428.0, ly + 98.0, tl("Trap"));
                l.idc(ui, rv, "/trap", &spells, x0 + 462.0, ly + 98.0, 122.0);
            }
        });
        if apply { rd.apply = true; }
        if act != 0 { rd.act = act; }
    }
}

impl App {
    /// смена класса NPC: услуги в AI Data берутся из класса (как в TES CS: флажки торговли и обучения появляются сами)
    fn npc_class_services(&mut self, v: &mut Value) {
        let cls = w::gs(v, "/class");
        let Some((f, r)) = self.find_winner(b"CLAS", &cls) else { return };
        let Ok(cv) = self.files[f].record_json(r) else { return };
        let svc = cv.pointer("/data/services").and_then(|x| match x { Value::String(s) => Some(s.clone()), Value::Number(n) => Some(format!("0x{:x}", n.as_u64().unwrap_or(0))), _ => None }).unwrap_or_default();
        if v.get("ai_data").map_or(true, |a| a.is_null()) { v["ai_data"] = json!({"hello": 0, "fight": 0, "flee": 0, "alarm": 0, "services": ""}); }
        w::set(v, "/ai_data/services", Value::String(svc));
    }
}

/// лёгкая рамка значка (выбор Эла): подложка чуть темнее фона и светлая линия по контуру
pub(super) fn icon_frame(p: &egui::Painter, r: Rect) {
    let dark = p.ctx().style().visuals.dark_mode;
    let (fill, line) = if dark { (egui::Color32::from_gray(38), egui::Color32::from_gray(70)) } else { (egui::Color32::from_gray(232), egui::Color32::from_gray(200)) };
    p.rect(r, 3.0, fill, egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
}

/// открывает Проводник с выделенным файлом
pub(super) fn show_file(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(not(windows))]
    let _ = path;
}
