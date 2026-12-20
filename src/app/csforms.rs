//! окна рас, классов, созвездий и фракций в раскладке оригинального TES CS (координаты сняты со скринов CS, форма масштабируется вместе с окном)
use super::dialogs::{table_edit, Lay};
use super::i18n::tl;
use super::lists::*;
use super::lookups::SKILLS;
use mfrcs::core::template;
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, TextEdit, Ui, UiBuilder, Vec2};
use serde_json::{json, Value};

const FH: f32 = 34.0;

/// что нажали на панели формы
#[derive(Default)]
pub struct PaneAct { pub save: bool, pub revert: bool, pub ok: bool }

fn dark(ui: &Ui) -> bool { ui.visuals().dark_mode }

/// многострочное поле с утопленной фаской и собственной прокруткой
fn memo(ui: &mut Ui, l: &Lay, v: &mut Value, p: &str, x: f32, y: f32, wd: f32, h: f32) {
    let rc = l.r(x, y, wd, h);
    ui.painter().rect_filled(rc, 0.0, if dark(ui) { Color32::from_gray(28) } else { Color32::WHITE });
    l.bevel(ui, rc, false);
    if let Some(Value::String(s)) = v.pointer_mut(p) {
        let mut cu = ui.new_child(UiBuilder::new().max_rect(rc.shrink(3.0)));
        cu.set_clip_rect(rc.shrink(2.0));
        egui::ScrollArea::vertical().id_salt(("memo", p)).auto_shrink([false, false]).show(&mut cu, |ui| {
            ui.add(TextEdit::multiline(s).frame(false).desired_width(f32::INFINITY).desired_rows(3));
        });
    }
}

/// число по правому краю ячейки
fn cell_num(ui: &Ui, cr: Rect, txt: &str, sz: f32) {
    let col = ui.visuals().text_color();
    ui.painter().with_clip_rect(cr.intersect(ui.clip_rect())).text(Pos2::new(cr.max.x - 4.0, cr.center().y), Align2::RIGHT_CENTER, txt, FontId::proportional(sz), col);
}

/// как в CS: в таблице всегда выбрана строка (по умолчанию первая)
fn ensure_sel(ui: &Ui, salt: &str, n: usize) {
    let id = egui::Id::new(("cst_sel", salt));
    let cur = ui.data(|d| d.get_temp::<usize>(id));
    if n > 0 && cur.map_or(true, |c| c >= n) { ui.data_mut(|d| d.insert_temp(id, 0usize)); }
}
fn sel_of(ui: &Ui, salt: &str) -> Option<usize> { ui.data(|d| d.get_temp::<usize>(egui::Id::new(("cst_sel", salt)))) }

fn sorted_ids(rows: &[Row]) -> Vec<String> {
    let mut v: Vec<String> = rows.iter().filter_map(|r| r.2.first().cloned()).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v.dedup();
    v
}

impl App {
    fn pane_begin(ui: &mut Ui, rect: Rect, base: [f32; 2]) -> (Ui, Lay) {
        let mut cu = ui.new_child(UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::LEFT)));
        cu.set_clip_rect(rect.intersect(ui.clip_rect()));
        let l = Lay::begin(&mut cu, base, FH);
        (cu, l)
    }

    /// кнопки Save / Revert над формой (в CS на их месте New / Delete, которые у нас в левом списке)
    fn pane_save_revert(l: &Lay, ui: &mut Ui, act: &mut PaneAct, x: f32, y: f32, wd: f32, gap: f32, dirty: bool) {
        if l.btn(ui, x, y, wd, 34.0, tl("Save"), dirty) { act.save = true; }
        if l.btn(ui, x + wd + gap, y, wd, 34.0, tl("Revert"), dirty) { act.revert = true; }
    }

    // ---------- Race: окно целиком как в CS ----------
    pub fn race_window(&mut self, ui: &mut Ui, s: &mut SelWin) -> bool {
        if s.gen != self.gen { s.rows = self.sel_rows(LK::Race); s.gen = self.gen; }
        // первая запись выбирается сама, как в CS
        if s.value.is_null() && s.sel.is_none() && !s.is_new {
            if let Some((f, r)) = s.rows.iter().min_by_key(|r| r.2.first().map(|x| x.to_lowercase()).unwrap_or_default()).map(|r| (r.0, r.1)) {
                if let Ok(v) = self.files[f].record_json(r) { s.value = v.clone(); s.orig = v; s.sel = Some((f, r)); }
            }
        }
        let rect = ui.available_rect_before_wrap();
        let (mut cu, l) = Self::pane_begin(ui, rect, [1130.0, 585.0]);
        let ui = &mut cu;
        let dirty = s.value != s.orig;
        let ids = sorted_ids(&s.rows);
        let mut v = std::mem::take(&mut s.value);
        let sk = skill_opts(self, true);
        let an = attr_names(self);
        let spells = self.ids(&[b"SPEL"]);
        let mut close = false;
        let mut want: Option<String> = None;
        // ID: выбор записи (у новой записи — поле ввода)
        l.labr(ui, 80.0, 47.0, tl("ID"));
        if s.is_new { l.ed(ui, &mut v, "/id", 89.0, 47.0, 248.0, 31); }
        else {
            let mut cur = w::gs(&v, "/id");
            let before = cur.clone();
            l.at(ui, 89.0, 47.0 - FH / 2.0, 248.0, FH, |ui, rw| { w::id_select_s(ui, &mut cur, &ids, rw, "racesel", false); });
            if cur != before { want = Some(cur); }
        }
        if l.btn(ui, 145.0, 75.0, 86.0, 32.0, tl("New"), true) {
            if let Some(t) = template(b"RACE") { s.orig = t.clone(); v = t; s.sel = None; s.is_new = true; s.err.clear(); }
        }
        if l.btn(ui, 251.0, 75.0, 87.0, 32.0, tl("Delete"), s.sel.is_some() && !s.is_new) { if let Some(x) = s.sel { self.confirm_delete = Some(x); } }
        l.labr(ui, 82.0, 136.0, tl("Name")); l.ed(ui, &mut v, "/name", 89.0, 136.0, 247.0, 31);
        // бонусы к навыкам
        l.group(ui, 22.0, 183.0, 326.0, 364.0, tl("Skill Bonus"));
        let ys = [223.0, 266.0, 309.0, 352.0, 395.0, 437.0, 477.0];
        let mut tot = 0;
        for (i, y) in ys.iter().enumerate() {
            l.cho(ui, &mut v, &format!("/data/skill_bonuses/skill_{i}"), &sk, 37.0, *y, 221.0);
            let none = w::gs(&v, &format!("/data/skill_bonuses/skill_{i}")) == "None";
            if none { l.blank(ui, 283.0, *y, 54.0); } else { l.num(ui, &mut v, &format!("/data/skill_bonuses/bonus_{i}"), 283.0, *y, 54.0); tot += w::gi(&v, &format!("/data/skill_bonuses/bonus_{i}")); }
        }
        l.lab(ui, 37.0, 524.0, tl("Sum of bonuses")); l.labc(ui, 309.0, 524.0, &tot.to_string());
        // базовые атрибуты
        l.group(ui, 376.0, 31.0, 200.0, 430.0, tl("Base Attributes"));
        let ru = !tl("Male").is_ascii();
        l.labc(ui, 464.0, 70.0, if ru { "Муж." } else { "Male" }); l.labc(ui, 527.0, 70.0, if ru { "Жен." } else { "Female" });
        let ays = [97.0, 140.0, 182.0, 225.0, 267.0, 309.0, 352.0, 394.0];
        let (mut sm, mut sf) = (0, 0);
        for (i, k) in ["strength", "intelligence", "willpower", "agility", "speed", "endurance", "personality", "luck"].iter().enumerate() {
            let short = if ru { ["Сил", "Инт", "Вол", "Лов", "Скр", "Вын", "Обя", "Удч"][i] } else { ["Str", "Int", "Wil", "Agi", "Spd", "End", "Per", "Luc"][i] };
            let _ = &an;
            l.labr(ui, 425.0, ays[i], short);
            l.num(ui, &mut v, &format!("/data/{k}/0"), 438.0, ays[i], 49.0);
            l.num(ui, &mut v, &format!("/data/{k}/1"), 502.0, ays[i], 49.0);
            sm += w::gi(&v, &format!("/data/{k}/0")); sf += w::gi(&v, &format!("/data/{k}/1"));
        }
        l.lab_fit(ui, 380.0, 444.0, tl("Sum"), 50.0); l.labc(ui, 462.0, 444.0, &sm.to_string()); l.labc(ui, 526.0, 444.0, &sf.to_string());
        // особые способности
        l.group(ui, 602.0, 31.0, 498.0, 210.0, tl("Specials"));
        self.spell_list_table(ui, &l, &mut v, "/spells", (619.0, 58.0, 468.0, 168.0), "racespells", &spells, &[(tl("Spell"), 0.7), (tl("Type"), 0.3)], true);
        l.group(ui, 602.0, 268.0, 498.0, 187.0, tl("Description"));
        memo(ui, &l, &mut v, "/description", 619.0, 293.0, 469.0, 157.0);
        l.labr(ui, 513.0, 495.0, tl("Male: Height")); l.num(ui, &mut v, "/data/height/0", 520.0, 495.0, 55.0);
        l.labr(ui, 648.0, 495.0, tl("Weight")); l.num(ui, &mut v, "/data/weight/0", 655.0, 495.0, 56.0);
        l.labr(ui, 513.0, 536.0, tl("Female: Height")); l.num(ui, &mut v, "/data/height/1", 520.0, 536.0, 55.0);
        l.labr(ui, 648.0, 536.0, tl("Weight")); l.num(ui, &mut v, "/data/weight/1", 655.0, 536.0, 56.0);
        l.fl(ui, &mut v, "/data/flags", "PLAYABLE", tl("Playable"), 750.0, 494.0);
        l.fl(ui, &mut v, "/data/flags", "BEAST_RACE", tl("Beast Race"), 750.0, 530.0);
        if !s.err.is_empty() { l.err_bar(ui, &s.err); }
        if l.btn(ui, 970.0, 514.0, 130.0, 36.0, tl("OK"), true) { close = true; }
        ui.allocate_rect(l.r(0.0, 0.0, 1130.0, 585.0), egui::Sense::hover());
        s.value = v;
        // правка применяется при смене записи, по OK и при закрытии окна (как в CS)
        if let Some(id) = want {
            if dirty || s.is_new { self.sel_save(s); }
            if s.err.is_empty() {
                if let Some(r) = s.rows.iter().find(|r| r.2.first().is_some_and(|x| x.eq_ignore_ascii_case(&id))) {
                    if let Ok(nv) = self.files[r.0].record_json(r.1) { s.value = nv.clone(); s.orig = nv; s.sel = Some((r.0, r.1)); s.is_new = false; }
                }
            } else { /* ошибка сохранения: остаёмся на текущей записи */ }
        }
        if close { if s.value != s.orig || s.is_new { self.sel_save(s); } return s.err.is_empty(); }
        false
    }

    /// рамка с картинкой текстуры: берётся первая найденная из списка путей (относительно Textures)
    fn tex_preview(&mut self, ui: &mut Ui, l: &Lay, a: (f32, f32, f32, f32), cands: &[String], title: &str) {
        let rc = l.r(a.0, a.1, a.2, a.3);
        ui.painter().rect_filled(rc, 0.0, Color32::from_gray(20));
        l.bevel(ui, rc, false);
        let ctx = ui.ctx().clone();
        let mut shown = false;
        for c in cands.iter().filter(|c| !c.is_empty()) {
            if let Some(t) = self.assets.texture(&ctx, "Textures", c) {
                let s = t.size_vec2();
                let k = ((rc.width() - 4.0) / s.x).min((rc.height() - 4.0) / s.y);
                ui.painter().image(t.id(), Rect::from_center_size(rc.center(), s * k), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                shown = true; break;
            }
        }
        if !shown { ui.painter().text(rc.center(), Align2::CENTER_CENTER, format!("({title}: —)"), FontId::proportional(l.sz_font() * 0.9), Color32::from_gray(150)); }
    }

    /// таблица заклинаний по списку строк-ID (расы, созвездия): значок, название, тип; добавление и удаление правой кнопкой / Delete
    fn spell_list_table(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, p: &str, a: (f32, f32, f32, f32), salt: &str, spells: &[String], heads: &[(&str, f32)], with_type: bool) {
        let own: Vec<String> = v.pointer(p).and_then(|x| x.as_array()).map(|x| x.iter().filter_map(|y| y.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        let rows: Vec<(String, String)> = own.iter().map(|id| (id.clone(), if with_type { self.spell_info(id).map(|si| self.names.spell_type(&si.ty)).unwrap_or_default() } else { String::new() })).collect();
        let sz = l.sz_font();
        if !l.is_locked() { super::dialogs::reg_drop(ui, l.r(a.0, a.1, a.2, a.3), p, 3); }
        let t = super::cstable::Tbl { salt, area: l.r(a.0, a.1, a.2, a.3), sz, rh: l.row_h(), heads, n: rows.len(), del_max: rows.len(), locked: false, can_add: true, add_label: tl("Add spell by ID..."), sortable: false };
        let icon = self.icons.tab.get(19);
        let out = super::cstable::cs_table(ui, &t, &mut |ui, r, c, cr| {
            match c {
                0 => { let dx = super::cstable::cell_icon(ui, cr, icon); super::cstable::cell_text(ui, cr, dx, &rows[r].0, sz); }
                1 => { super::cstable::cell_text(ui, cr, 3.0, &rows[r].1, sz); }
                _ => {}
            }
        });
        table_edit(ui, v, p, 3, salt, tl("Add Spell by ID"), spells, out);
    }

    // ---------- Class: справа раскладка CS, слева наш список ----------
    pub fn class_pane(&mut self, ui: &mut Ui, rect: Rect, v: &mut Value, dirty: bool, err: &str) -> PaneAct {
        let (mut cu, l) = Self::pane_begin(ui, rect, [1075.0, 725.0]);
        let ui = &mut cu;
        let sk = skill_opts(self, false);
        let at = attr_opts(self, false);
        let sp = spec_opts(self);
        let mut act = PaneAct::default();
        l.labr(ui, 60.0, 37.0, tl("ID")); l.ed(ui, v, "/id", 72.0, 37.0, 203.0, 31);
        Self::pane_save_revert(&l, ui, &mut act, 58.0, 72.0, 108.0, 14.0, dirty);
        l.lab(ui, 33.0, 134.0, tl("Name")); l.ed(ui, v, "/name", 30.0, 170.0, 247.0, 31);
        l.lab(ui, 33.0, 220.0, tl("Primary Attributes"));
        l.cho(ui, v, "/data/attribute1", &at, 30.0, 253.0, 247.0);
        l.cho(ui, v, "/data/attribute2", &at, 30.0, 300.0, 247.0);
        l.lab(ui, 33.0, 338.0, tl("Specialization"));
        l.cho(ui, v, "/data/specialization", &sp, 30.0, 377.0, 247.0);
        l.fl(ui, v, "/data/flags", "PLAYABLE", tl("Playable"), 105.0, 429.0);
        l.lab(ui, 308.0, 30.0, tl("Major Skills")); l.lab(ui, 563.0, 30.0, tl("Minor Skills"));
        for (i, y) in [69.0, 109.0, 150.0, 190.0, 228.0].iter().enumerate() {
            l.cho(ui, v, &format!("/data/major{}", i + 1), &sk, 303.0, *y, 222.0);
            l.cho(ui, v, &format!("/data/minor{}", i + 1), &sk, 556.0, *y, 219.0);
        }
        l.lab(ui, 312.0, 272.0, tl("Description:"));
        memo(ui, &l, v, "/description", 307.0, 290.0, 448.0, 157.0);
        // картинка повышения уровня этого класса: Textures\\Levelup\\<ID класса>.dds, у остальных классов стандартная
        let cid = w::gs(v, "/id").to_lowercase();
        let cands = vec![format!("levelup\\{cid}.dds"), format!("levelup\\{}.dds", cid.replace(' ', "")), "levelup\\default.dds".to_string()];
        self.tex_preview(ui, &l, (790.0, 30.0, 270.0, 203.0), &cands, tl("Level-up picture"));
        l.group(ui, 28.0, 474.0, 544.0, 233.0, tl("Auto-Calc Buys / Sells"));
        let cols: [(f32, [(&str, &str); 5]); 3] = [
            (45.0, [("BARTERS_WEAPONS", "Weapons"), ("BARTERS_ARMOR", "Armor"), ("BARTERS_BOOKS", "Books"), ("BARTERS_CLOTHING", "Clothing"), ("BARTERS_INGREDIENTS", "Ingredients")]),
            (208.0, [("BARTERS_LOCKPICKS", "Picks"), ("BARTERS_PROBES", "Probes"), ("BARTERS_LIGHTS", "Lights"), ("BARTERS_APPARATUS", "Apparatus"), ("BARTERS_REPAIR_ITEMS", "Repair Items")]),
            (398.0, [("BARTERS_MISC_ITEMS", "Miscellaneous"), ("OFFERS_SPELLS", "Spells"), ("BARTERS_ENCHANTED_ITEMS", "Magic Items"), ("BARTERS_ALCHEMY", "Potions"), ("", "")]),
        ];
        let ys = [520.0, 560.0, 599.0, 639.0, 679.0];
        for (x, items) in cols.iter() { for (i, (k, lb)) in items.iter().enumerate() { if !k.is_empty() { l.fl(ui, v, "/data/services", k, tl(lb), *x, ys[i]); } } }
        l.group(ui, 588.0, 474.0, 178.0, 159.0, tl("Auto-Calc Other"));
        for (i, (k, lb)) in [("OFFERS_TRAINING", "Training"), ("OFFERS_SPELLMAKING", "Spellmaking"), ("OFFERS_ENCHANTING", "Enchanting"), ("OFFERS_REPAIRS", "Repair")].iter().enumerate() {
            l.fl(ui, v, "/data/services", k, tl(lb), 622.0, [511.0, 542.0, 574.0, 606.0][i]);
        }
        if !err.is_empty() { l.err_bar(ui, err); }
        if l.btn(ui, 617.0, 660.0, 131.0, 36.0, tl("OK"), true) { act.ok = true; }
        ui.allocate_rect(l.r(0.0, 0.0, 790.0, 725.0), egui::Sense::hover());
        act
    }

    // ---------- Birthsign ----------
    pub fn bsgn_pane(&mut self, ui: &mut Ui, rect: Rect, v: &mut Value, dirty: bool, err: &str) -> PaneAct {
        let (mut cu, l) = Self::pane_begin(ui, rect, [953.0, 495.0]);
        let ui = &mut cu;
        let spells = self.ids(&[b"SPEL"]);
        let mut act = PaneAct::default();
        l.lab(ui, 26.0, 40.0, tl("ID")); l.ed(ui, v, "/id", 22.0, 71.0, 326.0, 31);
        Self::pane_save_revert(&l, ui, &mut act, 22.0, 101.0, 96.0, 22.0, dirty);
        l.labr(ui, 108.0, 175.0, tl("Full Name")); l.ed(ui, v, "/name", 122.0, 175.0, 223.0, 31);
        // текстура: кнопка с путём, по нажатию выбор файла
        self.pick_btn(ui, &l, v, "/texture", 26.0, 213.0, 320.0, 50.0, "Textures");
        self.spell_list_table(ui, &l, v, "/spells", (369.0, 26.0, 299.0, 225.0), "bsgnsp", &spells, &[(tl("Spell Name"), 1.0)], false);
        let tex = w::gs(v, "/texture");
        self.tex_preview(ui, &l, (693.0, 26.0, 250.0, 250.0), &[tex], tl("Texture"));
        l.lab(ui, 26.0, 283.0, tl("Description:"));
        memo(ui, &l, v, "/description", 20.0, 300.0, 923.0, 126.0);
        if !err.is_empty() { l.err_bar(ui, err); }
        if l.btn(ui, 411.0, 445.0, 132.0, 41.0, tl("OK"), true) { act.ok = true; }
        ui.allocate_rect(l.r(0.0, 0.0, 953.0, 495.0), egui::Sense::hover());
        act
    }

    // ---------- Region ----------
    pub fn region_pane(&mut self, ui: &mut Ui, rect: Rect, v: &mut Value, dirty: bool, err: &str) -> PaneAct {
        let (mut cu, l) = Self::pane_begin(ui, rect, [996.0, 819.0]);
        let ui = &mut cu;
        let sounds = self.ids(&[b"SOUN"]);
        let creatures = self.ids(&[b"LEVC"]);
        let mut act = PaneAct::default();
        l.labr(ui, 116.0, 70.0, tl("Region ID:")); l.ed(ui, v, "/id", 120.0, 70.0, 350.0, 31);
        l.labr(ui, 556.0, 70.0, tl("Name:")); l.ed(ui, v, "/name", 562.0, 66.0, 420.0, 31);
        Self::pane_save_revert(&l, ui, &mut act, 20.0, 114.0, 130.0, 35.0, dirty);
        if l.btn(ui, 350.0, 114.0, 130.0, 34.0, tl("Undo"), !self.undo.is_empty()) { self.do_undo(); }
        l.labr(ui, 640.0, 132.0, tl("Sleep Creature:")); l.idc(ui, v, "/sleep_creature", &creatures, 655.0, 132.0, 323.0);
        l.group(ui, 20.0, 180.0, 360.0, 265.0, tl("Weather Chances"));
        let rows = [("clear", "Clear:", "thunder", "Thunder:"), ("cloudy", "Cloudy:", "ash", "Ash:"), ("foggy", "Foggy:", "blight", "Blight:"), ("overcast", "Overcast:", "snow", "Snow:"), ("rain", "Rain:", "blizzard", "Blizzard:")];
        for (i, (a, la, b, lb)) in rows.iter().enumerate() {
            let y = [228.0, 268.0, 309.0, 351.0, 392.0][i];
            l.labr(ui, 120.0, y, tl(la)); l.num(ui, v, &format!("/weather_chances/{a}"), 127.0, y, 66.0);
            l.labr(ui, 286.0, y, tl(lb)); l.num(ui, v, &format!("/weather_chances/{b}"), 292.0, y, 70.0);
        }
        if l.btn(ui, 20.0, 470.0, 360.0, 40.0, tl("Region Paint"), true) { self.open_region_paint(); }
        l.group(ui, 20.0, 535.0, 360.0, 190.0, tl("Region Map Color"));
        super::cellwin::rgb_block(ui, &l, v, "/map_color", 50.0, [596.0, 642.0, 690.0], 80.0, (227.0, 578.0, 96.0, 70.0), (205.0, 665.0, 138.0, 42.0), true, "regmap");
        // звуки региона: Chance / Priority (номер строки) / Sound ID
        let n = v.pointer("/sounds").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
        let heads = [(tl("Chance"), 0.15f32), (tl("Priority"), 0.15), (tl("Sound ID"), 0.70)];
        let sz = l.sz_font();
        let t = super::cstable::Tbl { salt: "regsnd", area: l.r(397.0, 185.0, 583.0, 543.0), sz, rh: l.row_h(), heads: &heads, n, del_max: n, locked: false, can_add: true, add_label: tl("Add sound by ID..."), sortable: false };
        let out = super::cstable::cs_table(ui, &t, &mut |ui, r, c, cr| {
            match c {
                0 => { ui.visuals_mut().extreme_bg_color = egui::Color32::TRANSPARENT; ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE; ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE; w::num(ui, v, &format!("/sounds/{r}/1"), cr.width()); }
                1 => { super::cstable::cell_text(ui, cr, 3.0, &(r + 1).to_string(), sz); }
                2 => { let id = w::gs(v, &format!("/sounds/{r}/0")); super::cstable::cell_text(ui, cr, 3.0, &id, sz); }
                _ => {}
            }
        });
        super::dialogs::table_edit(ui, v, "/sounds", 1, "regsnd", tl("Add Sound by ID"), &sounds, out);
        if !err.is_empty() { l.err_bar(ui, err); }
        if l.btn(ui, 405.0, 757.0, 140.0, 41.0, tl("OK"), true) { act.ok = true; }
        ui.allocate_rect(l.r(0.0, 0.0, 996.0, 819.0), egui::Sense::hover());
        act
    }

    // ---------- Faction ----------
    pub fn faction_pane(&mut self, ui: &mut Ui, rect: Rect, v: &mut Value, dirty: bool, err: &str) -> PaneAct {
        let (mut cu, l) = Self::pane_begin(ui, rect, [1003.0, 805.0]);
        let ui = &mut cu;
        let at = attr_opts(self, false);
        let facs = self.ids(&[b"FACT"]);
        let mut act = PaneAct::default();
        l.labr(ui, 73.0, 34.0, tl("ID")); l.ed(ui, v, "/id", 88.0, 34.0, 360.0, 31);
        l.labr(ui, 575.0, 31.0, tl("Name")); l.ed(ui, v, "/name", 587.0, 32.0, 353.0, 31);
        l.fl(ui, v, "/data/flags", "HIDDEN_FROM_PC", tl("Hidden from PC"), 586.0, 88.0);
        Self::pane_save_revert(&l, ui, &mut act, 90.0, 70.0, 171.0, 21.0, dirty);
        l.group(ui, 20.0, 125.0, 965.0, 343.0, tl("Requirements"));
        l.lab_fit(ui, 40.0, 165.0, tl("Favored attributes"), 140.0);
        l.cho(ui, v, "/data/favored_attributes/0", &at, 183.0, 165.0, 142.0);
        l.cho(ui, v, "/data/favored_attributes/1", &at, 342.0, 165.0, 143.0);
        // значения выбранного ранга
        // как в CS, всегда десять строк рангов: название ранга можно вписать в пустую строку (ранг появится), стереть последнее название (ранг исчезнет)
        let nrank = 10usize;
        ensure_sel(ui, "fct_ranks", nrank);
        let rank = sel_of(ui, "fct_ranks").unwrap_or(0);
        let rank = rank.min(nrank.saturating_sub(1));
        let paths = ["attributes/0", "attributes/1", "primary_skill", "favored_skill", "reputation"];
        for (i, x) in [505.0, 597.0, 688.0, 781.0, 871.0].iter().enumerate() {
            if nrank == 0 || w::gs(v, &format!("/rank_names/{rank}")).is_empty() { l.blank(ui, *x, 165.0, 60.0); } else { l.num(ui, v, &format!("/data/requirements/{rank}/{}", paths[i]), *x, 165.0, 60.0); }
        }
        // любимые навыки фракции: семь выпадающих списков (в записи семь мест)
        let sko = skill_opts(self, true);
        for i in 0..7 { l.cho(ui, v, &format!("/data/favored_skills/{i}"), &sko, 28.0, 219.0 + 38.0 * i as f32, 177.0); }
        // ранги
        let sz = l.sz_font();
        let heads = [(tl("Rank Name"), 0.254f32), (tl("Attrib 1"), 0.139), (tl("Attrib 2"), 0.139), (tl("Pri Skill"), 0.143), (tl("Fav Skill"), 0.14), (tl("Fact Rep"), 0.137), ("", 0.048)];
        let t = super::cstable::Tbl { salt: "fct_ranks", area: l.r(217.0, 201.0, 750.0, 262.0), sz, rh: l.row_h(), heads: &heads, n: nrank, del_max: 0, locked: false, can_add: false, add_label: "", sortable: false };
        let vv: &Value = v;
        let mut rn_edit: Option<(usize, String)> = None;
        super::cstable::cs_table(ui, &t, &mut |ui, r, c, cr| {
            match c {
                0 => {
                    // название ранга правится прямо в ячейке
                    let mut txt = w::gs(vv, &format!("/rank_names/{r}"));
                    let before = txt.clone();
                    ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT; ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE; ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
                    ui.add(TextEdit::singleline(&mut txt).desired_width(cr.width()).frame(false).vertical_align(egui::Align::Center));
                    if txt != before { rn_edit = Some((r, txt)); }
                }
                _ if w::gs(vv, &format!("/rank_names/{r}")).is_empty() => {} // ранга нет: пустая строка без нулей
                1 | 2 => cell_num(ui, cr, &w::gi(vv, &format!("/data/requirements/{r}/attributes/{}", c - 1)).to_string(), sz),
                3 => cell_num(ui, cr, &w::gi(vv, &format!("/data/requirements/{r}/primary_skill")).to_string(), sz),
                4 => cell_num(ui, cr, &w::gi(vv, &format!("/data/requirements/{r}/favored_skill")).to_string(), sz),
                5 => cell_num(ui, cr, &w::gi(vv, &format!("/data/requirements/{r}/reputation")).to_string(), sz),
                _ => {}
            }
        });
        if let Some((r, t)) = rn_edit {
            if let Some(Value::Array(a)) = v.pointer_mut("/rank_names") {
                if a.len() <= r { a.resize(r + 1, Value::String(String::new())); }
                a[r] = Value::String(t);
                while a.last().is_some_and(|x| x.as_str().is_some_and(|s| s.is_empty())) { a.pop(); }
            }
        }
        // реакции
        l.lab(ui, 40.0, 496.0, tl("Reactions"));
        let nre = v.pointer("/reactions").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
        ensure_sel(ui, "fct_react", nre);
        let rows: Vec<(String, i64)> = (0..nre).map(|i| (w::gs(v, &format!("/reactions/{i}/faction")), w::gi(v, &format!("/reactions/{i}/reaction")))).collect();
        let heads2 = [(tl("Faction"), 0.51f32), (tl("Reaction"), 0.256), ("", 0.234)];
        let t2 = super::cstable::Tbl { salt: "fct_react", area: l.r(36.0, 516.0, 688.0, 262.0), sz, rh: l.row_h(), heads: &heads2, n: nre, del_max: nre, locked: false, can_add: true, add_label: tl("Add reaction by ID..."), sortable: false };
        ui.data_mut(|d| d.insert_temp(egui::Id::new(("cst_newlbl", "fct_react")), tl("New").to_string()));
        let out = super::cstable::cs_table(ui, &t2, &mut |ui, r, c, cr| {
            match c { 0 => { super::cstable::cell_text(ui, cr, 3.0, &rows[r].0, sz); } 1 => cell_num(ui, cr, &rows[r].1.to_string(), sz), _ => {} }
        });
        if let Some(i) = out.del { if let Some(Value::Array(a)) = v.pointer_mut("/reactions") { if i < a.len() { a.remove(i); } } }
        if out.add { super::cstable::open_add(ui, "fct_react_add"); }
        // New: добавляет первую фракцию списка, дальше её меняют выпадающим списком справа
        if out.new_row {
            if let (Some(first), Some(Value::Array(a))) = (facs.first(), v.pointer_mut("/reactions")) { a.push(json!({"faction": first, "reaction": 0})); ui.ctx().data_mut(|d| { d.insert_temp(egui::Id::new("cst_goto_last"), true); d.insert_temp(egui::Id::new(("cst_sel", "fct_react")), nre); }); }
        }
        if let Some(id) = super::cstable::add_form(ui, "fct_react_add", tl("Add Reaction by ID"), &facs) {
            if let Some(Value::Array(a)) = v.pointer_mut("/reactions") { a.push(json!({"faction": id, "reaction": 0})); ui.ctx().data_mut(|d| { d.insert_temp(egui::Id::new("cst_goto_last"), true); d.insert_temp(egui::Id::new(("cst_sel", "fct_react")), nre); }); }
        }
        if let Some(sr) = sel_of(ui, "fct_react").filter(|&i| i < nre) {
            l.idc(ui, v, &format!("/reactions/{sr}/faction"), &facs, 750.0, 570.0, 238.0);
            l.num(ui, v, &format!("/reactions/{sr}/reaction"), 907.0, 619.0, 81.0);
        } else { l.blank(ui, 750.0, 570.0, 238.0); l.blank(ui, 907.0, 619.0, 81.0); }
        if !err.is_empty() { l.err_bar(ui, err); }
        if l.btn(ui, 859.0, 761.0, 129.0, 39.0, tl("OK"), true) { act.ok = true; }
        ui.allocate_rect(l.r(0.0, 0.0, 1003.0, 805.0), egui::Sense::hover());
        act
    }

    /// список любимых навыков фракции: выбранные идут первыми, клик по строке включает и выключает навык (не больше шести)
    fn skill_pick_list(&mut self, ui: &mut Ui, l: &Lay, v: &mut Value, a: (f32, f32, f32, f32)) {
        let rc = l.r(a.0, a.1, a.2, a.3);
        ui.painter().rect_filled(rc, 0.0, if dark(ui) { Color32::from_gray(28) } else { Color32::WHITE });
        l.bevel(ui, rc, false);
        let chosen: Vec<String> = (0..6).map(|i| w::gs(v, &format!("/data/favored_skills/{i}"))).filter(|s| s != "None" && !s.is_empty()).collect();
        let mut order: Vec<&str> = chosen.iter().filter_map(|c| SKILLS.iter().find(|s| *s == c).copied()).collect();
        for s in SKILLS.iter() { if !order.contains(s) { order.push(s); } }
        let rh = l.row_h() * 0.72;
        let sz = l.sz_font();
        let mut toggle: Option<&str> = None;
        let mut cu = ui.new_child(UiBuilder::new().max_rect(rc.shrink(2.0)));
        cu.set_clip_rect(rc.shrink(2.0));
        cu.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::vertical().id_salt("fct_skills").auto_shrink([false, false]).show_rows(&mut cu, rh, order.len(), |ui, range| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for i in range {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rh), egui::Sense::click());
                let on = chosen.iter().any(|c| c == order[i]);
                if on { ui.painter().rect_filled(r, 0.0, ui.visuals().selection.bg_fill); }
                let col = if on { Color32::WHITE } else { ui.visuals().text_color() };
                ui.painter().with_clip_rect(r).text(Pos2::new(r.min.x + 3.0, r.center().y), Align2::LEFT_CENTER, self.names.skill(order[i]), FontId::proportional(sz * 0.9), col);
                if resp.clicked() { toggle = Some(order[i]); }
            }
        });
        if let Some(sk) = toggle {
            if let Some(i) = (0..6).find(|i| w::gs(v, &format!("/data/favored_skills/{i}")) == sk) { w::set(v, &format!("/data/favored_skills/{i}"), Value::String("None".into())); }
            else if let Some(i) = (0..6).find(|i| { let g = w::gs(v, &format!("/data/favored_skills/{i}")); g == "None" || g.is_empty() }) { w::set(v, &format!("/data/favored_skills/{i}"), Value::String(sk.into())); }
        }
    }
}
