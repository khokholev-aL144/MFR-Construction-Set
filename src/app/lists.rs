//! окна со списком слева и формой справа: расы, классы, навыки, эффекты, звуки, глобальные, игровые настройки и т.д.
use super::i18n::tl;
use super::lookups::{ATTRS, SCHOOLS, SKILLS, SPECS};
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, RichText, TextEdit, Ui, Vec2};
use mfrcs::core::*;
use mfrcs::mwscript;
use std::collections::HashMap;
use serde_json::{json, Value};

pub type Row = (usize, usize, Vec<String>);

fn snap_step_controls(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, step: f32, default: f32, k: f32) -> bool {
    let old = *value;
    let (min, max) = (*range.start(), *range.end());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0 * k;
        if w::button_sz(ui, Some([25.0 * k, 24.0 * k]), *value > min, "−").clicked() {
            *value = (*value - step).max(min);
        }
        ui.add_sized([64.0 * k, 24.0 * k], egui::DragValue::new(value).range(range).speed(step).max_decimals(1)).on_hover_cursor(egui::CursorIcon::Text);
        if w::button_sz(ui, Some([25.0 * k, 24.0 * k]), *value < max, "+").clicked() {
            *value = (*value + step).min(max);
        }
        if w::button_sz(ui, Some([48.0 * k, 24.0 * k]), *value != default, &default.to_string())
            .on_hover_text(tl("Reset snapping step")).clicked() {
            *value = default;
        }
    });
    *value != old
}

#[derive(Clone, Copy, PartialEq)]
pub enum LK { Race, Class, Birthsign, Faction, Region, Skill, Mgef, Sound, SoundGen }

impl LK {
    pub fn tag(self) -> [u8; 4] {
        *match self { LK::Race => b"RACE", LK::Class => b"CLAS", LK::Birthsign => b"BSGN", LK::Faction => b"FACT", LK::Region => b"REGN", LK::Skill => b"SKIL", LK::Mgef => b"MGEF", LK::Sound => b"SOUN", LK::SoundGen => b"SNDG" }
    }
    pub fn title(self) -> &'static str {
        match self { LK::Race => "Race", LK::Class => "Class", LK::Birthsign => "Birthsigns", LK::Faction => "Faction", LK::Region => "Regions", LK::Skill => "Skills", LK::Mgef => "Magic Effects", LK::Sound => "Sounds", LK::SoundGen => "Sound Gen" }
    }
    pub fn size(self) -> [f32; 2] {
        match self { LK::Race => [1000.0, 530.0], LK::Class => [1700.0, 780.0], LK::Birthsign => [1450.0, 560.0], LK::Faction => [1500.0, 800.0], LK::Region => [1050.0, 700.0], LK::Skill => [900.0, 640.0], LK::Mgef => [1180.0, 592.0], LK::Sound => [980.0, 600.0], LK::SoundGen => [900.0, 600.0] }
    }
}

pub struct SelWin { pub lk: LK, pub rows: Vec<Row>, pub gen: u64, pub sel: Option<(usize, usize)>, pub value: Value, pub orig: Value, pub filter: String, pub err: String, pub is_new: bool, pub sort: (usize, bool), pub playable_only: bool, pub reveal: bool }
pub struct GlobWin { pub ren: Option<String>, pub rows: Vec<Row>, pub gen: u64, pub sel: Option<(usize, usize)>, pub filter: String, pub ty: String, pub val: String, pub new_id: String, pub err: String }
pub struct GmstWin { pub rows: Vec<Row>, pub gen: u64, pub sel: Option<(usize, usize)>, pub filter: String, pub tab: usize, pub ty: String, pub val: String, pub err: String, pub new_id: String }
pub struct StartWin { pub rows: Vec<Row>, pub gen: u64, pub sel: Option<(usize, usize)>, pub pick: String, pub err: String }
pub struct ScriptWin { pub rows: Vec<Row>, pub gen: u64, pub sel: Option<(usize, usize)>, pub filter: String, pub only_mod: bool, pub text: String, pub orig: String, pub msgs: Vec<(u8, String)>, pub new_id: String, pub title: String, pub new_open: bool, pub focus_filter: bool, pub focus_new: bool,
    /// строка курсора в прошлом кадре (для подсветки пары if/endif), строка ошибки и текст, к которому она относится, строка, куда перевести курсор
    pub cur_line: usize, pub err_line: Option<usize>, pub err_text: String, pub goto: Option<usize>,
    /// сообщения Recompile All со ссылкой на скрипт: (текст сообщения, скрипт, строка)
    pub links: Vec<(String, (usize, usize), usize)> }

/// кнопка-крестик очистки фильтра справа от строки (как в окне диалогов)
fn clear_x(ui: &mut Ui, s: &mut String, field: egui::Rect) {
    let bw = ui.spacing().interact_size.y;
    let (rc, br) = ui.allocate_exact_size(Vec2::new(bw, bw), egui::Sense::click());
    let rc = egui::Rect::from_center_size(egui::pos2(rc.center().x, field.center().y), Vec2::splat(bw.min(field.height() + 4.0)));
    let on = !s.is_empty();
    let dark = ui.visuals().dark_mode;
    ui.painter().rect_filled(rc, 0.0, if dark { egui::Color32::from_gray(60) } else { egui::Color32::from_gray(225) });
    w::bevel(ui.painter(), rc, !(on && br.is_pointer_button_down_on()), dark);
    let (c, a) = (rc.center(), rc.width() * 0.2);
    let col = if on { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    ui.painter().line_segment([c + Vec2::new(-a, -a), c + Vec2::new(a, a)], egui::Stroke::new(1.6, col));
    ui.painter().line_segment([c + Vec2::new(-a, a), c + Vec2::new(a, -a)], egui::Stroke::new(1.6, col));
    if on && br.on_hover_text(tl("Clear filter")).clicked() { s.clear(); }
}

/// разметка блоков if/elseif/else/endif и while/endwhile по строкам: номер блока для строк с этими словами и признак «нет пары»
fn script_blocks(text: &str) -> Vec<(Option<usize>, bool, usize, usize)> {
    // (блок, без пары, начало слова в строке (байты), длина слова)
    let mut out = vec![];
    let mut stack: Vec<(usize, bool, usize)> = vec![]; // (блок, это while, индекс строки открытия)
    let mut next = 0usize;
    for line in text.split('\n') {
        let code = line.split(';').next().unwrap_or("");
        let start = code.len() - code.trim_start().len();
        let t = code.trim_start();
        let word: String = t.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_lowercase();
        let rest = &t[word.len()..];
        let sep = rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == '(');
        let mut mark = (None, false, start, word.len());
        if sep {
            match word.as_str() {
                "if" | "while" => { stack.push((next, word == "while", out.len())); mark.0 = Some(next); next += 1; }
                "elseif" | "else" => match stack.last() { Some(&(b, false, _)) => mark.0 = Some(b), _ => mark.1 = true },
                "endif" | "endwhile" => match stack.last() { Some(&(b, w, _)) if w == (word == "endwhile") => { mark.0 = Some(b); stack.pop(); } _ => mark.1 = true },
                _ => {}
            }
        }
        out.push(mark);
    }
    // незакрытые if и while тоже без пары
    for (b, _, li) in stack { if let Some(m) = out.get_mut(li) { if m.0 == Some(b) { m.0 = None; m.1 = true; } } }
    out
}

/// таблица со строками и выбором; возвращает true, если выбор поменялся
pub fn table(ui: &mut Ui, salt: &str, heads: &[(&str, f32)], rows: &[Row], filter: &str, sel: &mut Option<(usize, usize)>, height: f32) -> bool {
    table_h(ui, salt, heads, rows, filter, sel, height, false)
}

/// full = true: таблица всегда занимает всю высоту (как в оригинальном CS), даже если строк мало
pub fn table_h(ui: &mut Ui, salt: &str, heads: &[(&str, f32)], rows: &[Row], filter: &str, sel: &mut Option<(usize, usize)>, height: f32, full: bool) -> bool {
    table_x(ui, salt, heads, rows, filter, sel, height, full, &|_, _| None)
}

/// color: цвет текста первого столбца по (файл, запись), например для несохранённых новых и изменённых записей
pub fn table_x(ui: &mut Ui, salt: &str, heads: &[(&str, f32)], rows: &[Row], filter: &str, sel: &mut Option<(usize, usize)>, height: f32, full: bool, color: &dyn Fn(usize, usize) -> Option<egui::Color32>) -> bool {
    let flt = filter.to_lowercase();
    let view: Vec<usize> = (0..rows.len()).filter(|&i| flt.is_empty() || rows[i].2.iter().any(|c| c.to_lowercase().contains(&flt))).collect();
    let mut changed = false;
    // стрелки вверх/вниз, Home/End: перемещение выбора (если не идёт ввод текста)
    let mut scroll_to: Option<usize> = None;
    if !view.is_empty() && ui.ctx().memory(|m| m.focused().is_none()) {
        let (up, dn, hm, en) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Home), i.key_pressed(egui::Key::End)));
        if up || dn || hm || en {
            let cur = view.iter().position(|&i| *sel == Some((rows[i].0, rows[i].1)));
            let n = match (cur, up, dn, hm, en) { (_, _, _, true, _) => 0, (_, _, _, _, true) => view.len() - 1, (None, ..) => 0, (Some(c), true, ..) => c.saturating_sub(1), (Some(c), _, true, ..) => (c + 1).min(view.len() - 1), (Some(c), ..) => c };
            if cur != Some(n) { *sel = Some((rows[view[n]].0, rows[view[n]].1)); changed = true; scroll_to = Some(n); }
        }
    }
    // прокрутка к выбранной строке по запросу извне (например, скрипт открыт кнопкой «...» на форме); несколько кадров, пока таблица не узнает размер
    let gk = egui::Id::new((salt, "goto_sel"));
    let mut goto_top = false;
    if let Some(k) = ui.data_mut(|d| d.remove_temp::<u8>(gk)) {
        if let Some(p) = view.iter().position(|&i| *sel == Some((rows[i].0, rows[i].1))) { scroll_to = Some(p); goto_top = true; }
        if k > 1 { ui.data_mut(|d| d.insert_temp(gk, k - 1)); ui.ctx().request_repaint(); }
    }
    let mut tb = egui_extras::TableBuilder::new(ui).id_salt(salt).striped(true).resizable(true).sense(egui::Sense::click()).max_scroll_height(height).min_scrolled_height(if full { height } else { height.min(100.0) })
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
    if let Some(n) = scroll_to { tb = tb.scroll_to_row(n.saturating_sub(if goto_top { 3 } else { 0 }), if goto_top { Some(egui::Align::Min) } else { None }); }
    if full { tb = tb.auto_shrink([false, false]); }
    for (i, (_, wd)) in heads.iter().enumerate() {
        tb = if i + 1 == heads.len() { tb.column(egui_extras::Column::remainder().at_least(40.0).clip(true)) } else { tb.column(egui_extras::Column::initial(*wd).at_least(wd.min(64.0)).clip(true).resizable(true)) };
    }
    tb.header(20.0, |mut h| { for (ci, (n, _)) in heads.iter().enumerate() { h.col(|ui| { if ci > 0 { ui.add_space(5.0); } ui.label(RichText::new(*n).strong()); }); } })
        .body(|body| {
            body.rows(19.0, view.len(), |mut row| {
                let r = &rows[view[row.index()]];
                row.set_selected(*sel == Some((r.0, r.1)));
                let col0 = color(r.0, r.1);
                for (ci, c) in r.2.iter().enumerate() { row.col(|ui| { if ci > 0 { ui.add_space(5.0); } let t = match col0 { Some(k) if ci == 0 => RichText::new(c).color(k), _ => RichText::new(c) }; ui.add(egui::Label::new(t).selectable(false).truncate()); }); }
                if row.response().clicked() { *sel = Some((r.0, r.1)); changed = true; }
            });
        });
    changed
}

fn sound_columns(value: &Value, rec: &Rec) -> Vec<String> {
    vec![rec.id.clone(), w::gs(value, "/sound_path"), format!("{:.2}", w::gf(value, "/data/volume") / 255.0)]
}

pub fn skill_opts(app: &App, with_none: bool) -> Vec<(&'static str, String)> {
    let mut v: Vec<(&'static str, String)> = vec![];
    if with_none { v.push(("None", String::new())); }
    for s in SKILLS { v.push((s, app.names.skill(s))); }
    v
}
pub fn attr_opts(app: &App, with_none: bool) -> Vec<(&'static str, String)> {
    let mut v: Vec<(&'static str, String)> = vec![];
    if with_none { v.push(("None", String::new())); }
    for s in ATTRS { v.push((s, app.names.attr(s))); }
    v
}
pub fn spec_opts(app: &App) -> Vec<(&'static str, String)> { SPECS.iter().map(|s| (*s, app.names.spec(s))).collect() }
pub fn attr_names(app: &App) -> Vec<String> { ATTRS.iter().map(|a| app.names.attr(a)).collect() }
fn spec_names(app: &App) -> Vec<String> { SPECS.iter().map(|a| app.names.spec(a)).collect() }

pub fn f6(x: f64) -> String {
    let s = format!("{:.6}", x as f32);
    let t = s.trim_end_matches('0');
    if t.ends_with('.') { format!("{t}00") } else if t.split('.').nth(1).map(|d| d.len()).unwrap_or(0) < 2 { format!("{t}0") } else { t.to_string() }
}

thread_local! { static SCRIPT_ERR: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) }; }

impl App {
    // ---------- открытие окон ----------
    pub fn open_sel(&mut self, lk: LK) {
        let rows = self.sel_rows(lk);
        let title = lk.title().to_string();
        self.open_tool_kind(lk, Kind::Sel(SelWin { lk, rows, gen: self.gen, sel: None, value: Value::Null, orig: Value::Null, filter: String::new(), err: String::new(), is_new: false, sort: (usize::MAX, false), playable_only: false, reveal: false }), &title, lk.size());
    }
    pub(super) fn show_sound_record(&mut self, ctx: &egui::Context, target: (usize, usize)) {
        let (file, record) = target;
        let Ok(value) = self.files[file].record_json(record) else { return };
        let mut rows = self.sel_rows(LK::Sound);
        if !rows.iter().any(|row| (row.0, row.1) == target) {
            rows.push((file, record, sound_columns(&value, &self.files[file].recs[record])));
        }
        self.open_sel(LK::Sound);
        let Some(dialog) = self.dlgs.iter_mut().chain(self.pending.iter_mut()).find(|d| {
            d.open && matches!(&d.kind, Kind::Sel(s) if s.lk == LK::Sound)
        }) else { return };
        let Kind::Sel(sound) = &mut dialog.kind else { return };
        self.raise_req.push(dialog.uid);
        ctx.request_repaint();
        if sound.sel == Some(target) {
            sound.filter.clear();
            sound.reveal = true;
            return;
        }
        if sound.value != sound.orig {
            self.log(tl("Save or revert the current sound before opening another."));
            return;
        }
        super::selcs::apply_sort(&mut rows, LK::Sound, sound.sort);
        sound.rows = rows;
        sound.gen = self.gen;
        sound.sel = Some(target);
        sound.value = value.clone();
        sound.orig = value;
        sound.err.clear();
        sound.filter.clear();
        sound.reveal = true;
        sound.is_new = false;
    }

    fn open_tool_kind(&mut self, lk: LK, kind: Kind, title: &str, size: [f32; 2]) {
        if self.dlgs.iter().chain(self.pending.iter()).any(|d| matches!(&d.kind, Kind::Sel(s) if s.lk == lk)) { return; }
        self.open_dlg(title, size, kind);
    }
    pub fn open_globals(&mut self) {
        if self.dlgs.iter().chain(self.pending.iter()).any(|d| matches!(d.kind, Kind::Globals(_))) { return; }
        let rows = self.glob_rows();
        self.open_dlg("Globals", [1000.0, 760.0], Kind::Globals(GlobWin { ren: None, rows, gen: self.gen, sel: None, filter: String::new(), ty: "Short".into(), val: "0".into(), new_id: String::new(), err: String::new() }));
    }
    pub fn open_gmst(&mut self) {
        if self.dlgs.iter().chain(self.pending.iter()).any(|d| matches!(d.kind, Kind::Gmst(_))) { return; }
        let rows = self.gmst_rows();
        self.open_dlg("Game Settings", [1000.0, 800.0], Kind::Gmst(GmstWin { rows, gen: self.gen, sel: None, filter: String::new(), tab: 0, ty: "Float".into(), val: String::new(), err: String::new(), new_id: String::new() }));
    }
    pub fn open_starts(&mut self) {
        if self.dlgs.iter().chain(self.pending.iter()).any(|d| matches!(d.kind, Kind::Starts(_))) { return; }
        let rows = self.start_rows();
        self.open_dlg("Start Scripts", [485.0, 680.0], Kind::Starts(StartWin { rows, gen: self.gen, sel: None, pick: String::new(), err: String::new() }));
    }
    pub fn open_scripts(&mut self) {
        if self.dlgs.iter().chain(self.pending.iter()).any(|d| matches!(d.kind, Kind::Script(_))) { return; }
        let rows = self.script_rows();
        self.open_dlg("Script Edit", [1100.0, 760.0], Kind::Script(ScriptWin { rows, gen: self.gen, sel: None, filter: String::new(), only_mod: false, text: String::new(), orig: String::new(), msgs: vec![], new_id: String::new(), title: String::new(), new_open: false, focus_filter: false, focus_new: false, cur_line: 0, err_line: None, err_text: String::new(), goto: None, links: vec![] }));
    }

    // ---------- строки списков ----------
    fn tag_rows(&self, tag: &[u8; 4], f: impl Fn(&Value, &Rec) -> Vec<String>) -> Vec<Row> {
        let mut out = vec![];
        for &(fi, ri) in self.by_type.get(tag).map(|v| &v[..]).unwrap_or(&[]) {
            let rec = &self.files[fi].recs[ri];
            if rec.deleted() { continue; }
            let Ok(v) = self.files[fi].record_json(ri) else { continue };
            out.push((fi, ri, f(&v, rec)));
        }
        out
    }

    pub fn sel_rows(&self, lk: LK) -> Vec<Row> {
        let n = &self.names;
        match lk {
            LK::Race | LK::Birthsign | LK::Faction | LK::Region => self.tag_rows(&lk.tag(), |v, r| vec![r.id.clone(), w::gs(v, "/name")]),
            LK::Class => self.tag_rows(b"CLAS", |v, r| vec![r.id.clone(), w::gs(v, "/name"), format!("{} / {}", n.attr(&w::gs(v, "/data/attribute1")), n.attr(&w::gs(v, "/data/attribute2"))), n.spec(&w::gs(v, "/data/specialization"))]),
            LK::Skill => {
                let mut r = self.tag_rows(b"SKIL", |v, rec| vec![rec.id.parse::<i64>().map(|i| n.skill_i(i)).unwrap_or_default(), n.attr_i(w::gi(v, "/data/governing_attribute")), n.spec_i(w::gi(v, "/data/specialization")), rec.id.clone()]);
                r.sort_by_key(|x| x.2[3].parse::<i64>().unwrap_or(0));
                r
            }
            LK::Mgef => {
                let mut r = self.tag_rows(b"MGEF", |v, _| { let e = w::gs(v, "/effect_id"); vec![if e == "ExtraSpell" { "EXTRA SPELL".into() } else { n.effect(&e) }, n.school(&w::gs(v, "/data/school")), f6(w::gf(v, "/data/base_cost")), e] });
                // эффекты без записей в плагинах (как в оригинальном CS): создаются при первом сохранении
                for (idx, name) in MGEF_VIRTUAL {
                    if !r.iter().any(|x| x.2[3] == name) { r.push((usize::MAX, idx, vec![n.effect(name), n.school("Conjuration"), "0.00".into(), name.to_string()])); }
                }
                r.sort_by_key(|x| x.2[0].to_lowercase());
                r
            }
            LK::Sound => self.tag_rows(b"SOUN", sound_columns),
            LK::SoundGen => self.tag_rows(b"SNDG", |v, _| vec![{ let c = w::gs(v, "/creature"); if c.is_empty() { "*".to_string() } else { c } }, w::gs(v, "/sound_gen_type"), w::gs(v, "/sound")]),
        }
    }

    fn glob_rows(&self) -> Vec<Row> {
        self.tag_rows(b"GLOB", |v, r| vec![r.id.clone(), w::gs(v, "/value/type"), glob_val(v)])
    }
    fn gmst_rows(&self) -> Vec<Row> {
        self.tag_rows(b"GMST", |v, r| vec![gmst_val(v), r.id.clone(), w::gs(v, "/value/type")])
    }
    fn start_rows(&self) -> Vec<Row> {
        self.tag_rows(b"SSCR", |v, _r| vec![w::gs(v, "/script"), String::new()])
    }
    fn script_rows(&self) -> Vec<Row> {
        let mut out = vec![];
        for &(fi, ri) in self.by_type.get(b"SCPT").map(|v| &v[..]).unwrap_or(&[]) {
            let rec = &self.files[fi].recs[ri];
            if !rec.deleted() { out.push((fi, ri, vec![rec.id.clone()])); }
        }
        out
    }

    // ---------- Globals ----------
    pub fn globals_dialog(&mut self, ui: &mut Ui, g: &mut GlobWin) -> bool {
        if g.gen != self.gen { g.rows = self.glob_rows(); g.gen = self.gen; }
        let mut close = false;
        let h = ui.available_height() - 40.0;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2((ui.available_width() - 306.0).max(300.0), h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_min_height(h);
                ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; ui.label(tl("Filter:")); w::edit(ui, &mut g.filter, 240.0); ui.label(RichText::new((if super::i18n::is_ru() { format!("{} переменных", g.rows.len()) } else { format!("{} variables", g.rows.len()) })).weak()); });
                let val_head = if super::i18n::is_ru() { "Значение" } else { "Value" };
                // новые и изменённые (в том числе переименованные) переменные активного плагина подсвечены до сохранения, как в окне объектов
                let dark = ui.visuals().dark_mode;
                let files = &self.files;
                let act = self.active;
                let ch = table_x(ui, "globtab2", &[(tl("ID"), 300.0), (tl("Type"), 96.0), (val_head, 140.0)], &g.rows, &g.filter, &mut g.sel, h - 30.0, false, &|f, r| {
                    let st = files.get(f).and_then(|x| x.recs.get(r)).map(|x| x.state)?;
                    (Some(f) == act && matches!(st, State::New | State::Modified)).then(|| super::ui::state_color(State::Modified, false, dark))
                });
                if ch {
                    if let Some((f, r)) = g.sel { if let Ok(v) = self.files[f].record_json(r) { g.ty = w::gs(&v, "/value/type"); g.val = glob_val(&v); } }
                }
            });
            // правая колонка не вплотную к списку и его полосе прокрутки
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(270.0);
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 9.0);
                w::group(ui, tl("Variable Type"), |ui| { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 18.0; for t in ["Short", "Long", "Float"] { ui.radio_value(&mut g.ty, t.to_string(), t); } }); });
                ui.horizontal(|ui| { ui.add_sized([70.0, 30.0], egui::Label::new(if super::i18n::is_ru() { "Значение" } else { "Value" })); ui.add_sized([190.0, 30.0], TextEdit::singleline(&mut g.val).vertical_align(egui::Align::Center)); });
                let sel = g.sel;
                if w::button_sz(ui, Some([270.0, 30.0]), sel.is_some(), tl("Apply to selected")).on_hover_text(tl("Changes the type and value of the selected variable")).clicked() {
                    if let Some((f, r)) = sel {
                        match self.files[f].record_json(r) {
                            Ok(mut v) => match glob_make(&g.ty, &g.val) {
                                Ok(val) => { v["value"] = val; self.edit_commit(f, r, v); g.err.clear(); self.status = (if super::i18n::is_ru() { "Глобальная переменная изменена" } else { "Global variable changed" }).into(); }
                                Err(e) => g.err = e,
                            },
                            Err(e) => g.err = e,
                        }
                    }
                }
                ui.separator();
                ui.label(tl("New variable ID:"));
                ui.add_sized([270.0, 30.0], TextEdit::singleline(&mut g.new_id).vertical_align(egui::Align::Center));
                let n = g.new_id.chars().count();
                if n > 31 { ui.colored_label(w::RED, (if super::i18n::is_ru() { format!("ID длиннее 31 символа ({n}) — сохранить нельзя") } else { format!("ID is longer than 31 characters ({n}): cannot save") })); }
                let (mut b_new, mut b_ren, mut b_del) = (false, false, false);
                ui.horizontal(|ui| {
                    b_new = w::button_sz(ui, Some([130.0, 30.0]), n > 0 && n <= 31, tl("New")).on_hover_text(tl("Create with the selected type and value")).clicked();
                    b_ren = w::button_sz(ui, Some([130.0, 30.0]), sel.is_some(), tl("Rename")).on_hover_text(tl("Rename the selected variable")).clicked();
                });
                b_del = w::button_sz(ui, Some([130.0, 30.0]), sel.is_some(), tl("Delete")).clicked() || b_del;
                if b_new {
                    let key = ("GLOB".to_string(), g.new_id.to_lowercase());
                    if self.win.contains_key(&key) { g.err = (if super::i18n::is_ru() { format!("«{}» уже существует", g.new_id) } else { format!("«{}» already exists", g.new_id) }); }
                    else {
                        match (template(b"GLOB"), glob_make(&g.ty, &g.val)) {
                            (Some(mut v), Ok(val)) => {
                                v["id"] = Value::String(g.new_id.clone());
                                v["value"] = val;
                                match self.insert_value(*b"GLOB", v) { Ok(x) => { g.sel = Some(x); g.err.clear(); g.new_id.clear(); self.status = (if super::i18n::is_ru() { "Создана глобальная переменная" } else { "Global variable created" }).into(); } Err(e) => g.err = e }
                            }
                            (_, Err(e)) => g.err = e,
                            _ => g.err = (if super::i18n::is_ru() { "нет шаблона" } else { "no template" }).into(),
                        }
                    }
                }
                if b_ren {
                    if let Some((f, r)) = sel { g.ren = Some(self.files[f].recs[r].id.clone()); }
                }
                let del_key = sel.is_some() && !ui.ctx().wants_keyboard_input() && !ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("r3_hover")).unwrap_or(false)) && g.ren.is_none() && ui.input(|i| i.key_pressed(egui::Key::Delete));
                if (b_del || del_key) && sel.is_some() { if let Some(s) = sel { self.confirm_delete = Some(s); } }
                if !g.err.is_empty() { ui.colored_label(w::RED, &g.err); }
            });
        });
        ui.separator();
        if w::button_sz(ui, Some([130.0, 30.0]), true, tl("OK")).clicked() { close = true; }
        self.glob_rename_popup(ui, g);
        close
    }

    /// маленькое окно «Переименовать»: предупреждает, если ID длиннее 31 символа или уже занят
    fn glob_rename_popup(&mut self, ui: &mut Ui, g: &mut GlobWin) {
        let Some(mut nid) = g.ren.take() else { return };
        let Some((f, r)) = g.sel else { return };
        let old = self.files[f].recs[r].id.clone();
        let n = nid.chars().count();
        let taken = !nid.eq_ignore_ascii_case(&old) && self.win.contains_key(&("GLOB".to_string(), nid.to_lowercase()));
        let ok_id = n > 0 && n <= 31 && !taken && nid != old;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(tl("Rename variable")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
            ui.label(format!("{}: {old}", tl("Current ID")));
            let r1 = w::edit(ui, &mut nid, 260.0);
            if !r1.has_focus() && !ui.memory(|m| m.focused().is_some()) { r1.request_focus(); }
            if n > 31 { ui.colored_label(w::RED, format!("{} ({n}/31)", tl("ID is longer than 31 characters"))); }
            else if taken { ui.colored_label(w::RED, tl("This ID already exists")); }
            ui.horizontal(|ui| {
                if w::button_en(ui, ok_id, tl("OK")).clicked() || (ok_id && r1.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) { ok = true; }
                if w::button(ui, tl("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) { cancel = true; }
            });
        });
        if ok {
            let a = self.active_or_new();
            if a != Some(f) { g.err = tl("The record belongs to a master file: it cannot be renamed here").to_string(); }
            else if let Ok(mut v) = self.files[f].record_json(r) {
                v["id"] = Value::String(nid.clone());
                if self.edit_commit(f, r, v).is_some() { g.err.clear(); self.status = format!("{}: {old} -> {nid}", tl("Renamed")); }
            }
        } else if !cancel { g.ren = Some(nid); }
    }

    // ---------- Game Settings ----------
    pub fn gmst_dialog(&mut self, ui: &mut Ui, g: &mut GmstWin) -> bool {
        if g.gen != self.gen { g.rows = self.gmst_rows(); g.gen = self.gen; }
        let mut close = false;
        ui.horizontal(|ui| {
            for (i, t) in ["Gameplay", "Magic", "Stats", "Menus", "All"].iter().enumerate() { if ui.selectable_label(g.tab == i, if *t == "Gameplay" && super::i18n::is_ru() { "Игровые".to_string() } else { super::i18n::tld(t) }).clicked() { g.tab = i; } }
            ui.separator();
            ui.label(tl("Filter:")); w::edit(ui, &mut g.filter, 240.0);
        });
        let tab = g.tab;
        let rows: Vec<Row> = g.rows.iter().filter(|r| gmst_tab(&r.2[1]) == tab || tab == 4).cloned().collect();
        let h = ui.available_height() - 190.0;
        let ch = table(ui, &format!("gmsttab{tab}"), &[(if super::i18n::is_ru() { "Значение" } else { "Value" }, 340.0), (tl("ID"), 330.0), (tl("Type"), 70.0)], &rows, &g.filter, &mut g.sel, h);
        if ch { if let Some((f, r)) = g.sel { if let Ok(v) = self.files[f].record_json(r) { g.ty = w::gs(&v, "/value/type"); g.val = gmst_val(&v); } } }
        ui.separator();
        // нижняя панель: подписи, поля и кнопки одинаковых размеров, выровнены по сетке
        let (lw, bw, bh) = (74.0f32, 130.0f32, 30.0f32);
        let fw = (ui.available_width() - lw - bw - 40.0).max(160.0);
        let sel_id = g.sel.map(|(f, r)| self.files[f].recs[r].id.clone()).unwrap_or_default();
        let mut apply = false;
        let mut create = false;
        egui::Grid::new("gmst_bottom").num_columns(3).spacing([14.0, 9.0]).show(ui, |ui| {
            ui.add_sized([lw, bh], egui::Label::new(tl("ID:")));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                ui.add_sized([150.0, bh], egui::Label::new(RichText::new(&sel_id).strong()));
                for t in ["Float", "Integer", "String"] { ui.radio_value(&mut g.ty, t.to_string(), t); }
            });
            ui.label("");
            ui.end_row();
            ui.add_sized([lw, bh], egui::Label::new(tl("Value:")));
            ui.add_sized([fw, bh], TextEdit::singleline(&mut g.val).vertical_align(egui::Align::Center));
            if w::button_sz(ui, Some([bw, bh]), g.sel.is_some(), tl("Apply")).on_hover_text(tl("Changes the type and value of the selected setting")).clicked() { apply = true; }
            ui.end_row();
            ui.add_sized([lw, bh], egui::Label::new(tl("New ID:")));
            ui.add_sized([fw, bh], TextEdit::singleline(&mut g.new_id).vertical_align(egui::Align::Center));
            let n = g.new_id.chars().count();
            if w::button_sz(ui, Some([bw, bh]), n > 0 && n <= 31, tl("New")).clicked() { create = true; }
            ui.end_row();
            ui.label("");
            if g.new_id.chars().count() > 31 { ui.colored_label(w::RED, format!("{}/31", g.new_id.chars().count())); } else { ui.label(""); }
            if w::button_sz(ui, Some([bw, bh]), true, tl("OK")).clicked() { close = true; }
            ui.end_row();
        });
        if apply {
            if let Some((f, r)) = g.sel {
                match self.files[f].record_json(r) {
                    Ok(mut v) => match gmst_make(&g.ty, &g.val) {
                        Ok(val) => { v["value"] = val; self.edit_commit(f, r, v); g.err.clear(); self.status = (if super::i18n::is_ru() { "Игровая настройка изменена" } else { "Game setting changed" }).into(); self.names_dirty = true; }
                        Err(e) => g.err = e,
                    },
                    Err(e) => g.err = e,
                }
            }
        }
        if create {
            let key = ("GMST".to_string(), g.new_id.to_lowercase());
            if self.win.contains_key(&key) { g.err = (if super::i18n::is_ru() { format!("«{}» уже существует", g.new_id) } else { format!("«{}» already exists", g.new_id) }); }
            else if let (Some(mut v), Ok(val)) = (template(b"GMST"), gmst_make(&g.ty, &g.val)) {
                v["id"] = Value::String(g.new_id.clone());
                v["value"] = val;
                match self.insert_value(*b"GMST", v) { Ok(x) => { g.sel = Some(x); g.err.clear(); g.new_id.clear(); } Err(e) => g.err = e }
            }
        }
        if !g.err.is_empty() { ui.colored_label(w::RED, &g.err); }

        close
    }

    // ---------- Start Scripts ----------
    pub fn starts_dialog(&mut self, ui: &mut Ui, s: &mut StartWin) -> bool {
        use super::dialogs::Lay;
        use super::grid::{grid, GCell};
        if s.gen != self.gen { s.rows = self.start_rows(); s.gen = self.gen; }
        // как окно Start Scripts в TES CS: список с рамкой, внизу Add Script и Remove Script; наше: выбор скрипта из списка
        let l = Lay::begin(ui, [485.0, 640.0], 28.0);
        let rh = l.r(0.0, 0.0, 1.0, 1.0).height();
        let rc = l.r(20.0, 14.0, 445.0, 520.0);
        let heads: Vec<String> = vec![tl("Start Script Name").to_string(), String::new()];
        let act = self.active;
        let rows = &s.rows;
        let sel = s.sel;
        let out = ui.scope_builder(egui::UiBuilder::new().max_rect(rc), |ui| {
            ui.data_mut(|d| d.insert_temp(egui::Id::new("starttab").with("hlines"), true));
            grid(ui, egui::Id::new("starttab"), Vec2::new(rc.width(), rc.height()), &heads, &[360.0, 85.0], rows.len(), 22.0 * rh, 24.0 * rh, None,
                &|i| Some((rows[i].0, rows[i].1)) == sel,
                &mut |i, c| { let r = &rows[i]; GCell::new(if c == 0 { format!("{}{}", r.2[0], if Some(r.0) == act { " *" } else { "" }) } else { String::new() }) },
                &mut |_ui, _i| {})
        }).inner;
        l.bevel(ui, rc, false);
        if let Some(i) = out.click { s.sel = Some((s.rows[i].0, s.rows[i].1)); }
        // двойной щелчок по имени: открыть этот скрипт в Script Edit
        if let Some(i) = out.dbl {
            s.sel = Some((s.rows[i].0, s.rows[i].1));
            let id = s.rows[i].2[0].clone();
            self.open_script_id(&id);
        }
        let scripts = self.ids(&[b"SCPT"]);
        let invalid = !s.pick.trim().is_empty() && self.find_winner(b"SCPT", s.pick.trim()).is_none();
        l.at(ui, 20.0, 548.0, 445.0, 24.0, |ui, width| {
            if w::id_combo_input(ui, &mut s.pick, &scripts, width, "startpick", invalid.then(|| tl("Script not found"))) {
                s.err.clear();
                ui.ctx().request_repaint();
            }
        });
        let selected = self.find_winner(b"SCPT", s.pick.trim());
        if l.btn(ui, 40.0, 584.0, 172.0, 36.0, tl("Add Script"), selected.is_some()) {
            let Some((file, rec)) = selected else { return false };
            let id = self.files[file].recs[rec].id.clone();
            if s.rows.iter().any(|r| r.2[0].to_lowercase() == id.to_lowercase()) { s.err = tl("Already in the list").to_string(); }
            else if let Some(mut v) = template(b"SSCR") {
                // id = DATA (числовой ключ, как делает CS), script = имя скрипта
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
                let key = ((t ^ (t << 17)) % 9_000_000_000_000_000_000 + 1_000_000_000_000_000_000).to_string();
                v["id"] = Value::String(key);
                v["script"] = Value::String(id);
                match self.insert_value(*b"SSCR", v) { Ok(_) => { s.err.clear(); } Err(e) => s.err = e }
            }
        }
        // убрать из стартовых скриптов без вопросов: запись вырезается из плагина, а запись мастера помечается удалённой
        if l.btn(ui, 273.0, 584.0, 174.0, 36.0, tl("Remove Script"), s.sel.is_some()) {
            if let Some((f, r)) = s.sel.take() {
                if Some(f) == self.active { self.hard_delete_rec(f, r); } else { self.delete_rec(f, r); }
                s.err.clear();
            }
        }
        if !s.err.is_empty() { l.at(ui, 20.0, 538.0, 445.0, 20.0, |ui, _| { ui.colored_label(w::RED, &s.err); }); }
        false
    }

    // ---------- Script Edit ----------
    pub(super) fn compile_text(&self, text: &str) -> Result<mwscript::Compiled, mwscript::CompileError> {
        let env = mfrcs::scriptenv::ScriptEnv { files: &self.files, win: &self.win, svars: Default::default() };
        let encoding = self.active.map_or(encoding_rs::WINDOWS_1251, |a| self.files[a].enc);
        // «Проверить» и «Перекомпилировать всё» идут на главном потоке: сбой компилятора не должен закрывать редактор
        mfrcs::core::quiet_catch(|| mwscript::compile_with(text, &env, encoding))
            .unwrap_or_else(|| Err(mwscript::CompileError { line: 0, msg: "compiler failure, see MFRCS_crash.log".into() }))
    }

    /// компиляция для окна: сообщения (0 = ошибка, 1 = предупреждение, 2 = успех) и результат
    fn run_compile(&self, text: &str, id: &str) -> (Vec<(u8, String)>, Option<mwscript::Compiled>) {
        let mut msgs = vec![];
        match self.compile_text(text) {
            Err(e) => {
                SCRIPT_ERR.with(|c| c.set(Some(e.line)));
                let src = text.replace('\r', "").lines().nth(e.line.saturating_sub(1)).unwrap_or("").trim().to_string();
                msgs.push((0, (if super::i18n::is_ru() { format!("Строка {}: {}", e.line, e.msg) } else { format!("Line {}: {}", e.line, e.msg) })));
                if !src.is_empty() { msgs.push((3, format!("    {}", src))); }
                (msgs, None)
            }
            Ok(c) => {
                let first = text.lines().map(|l| l.trim()).find(|l| !l.is_empty() && !l.starts_with(';')).unwrap_or("");
                let nm: String = first.split_whitespace().nth(1).unwrap_or("").trim_matches('"').to_string();
                if !id.is_empty() && !nm.eq_ignore_ascii_case(id) { msgs.push((1, (if super::i18n::is_ru() { format!("Имя после Begin ({}) не совпадает с ID скрипта ({})", nm, id) } else { format!("Name after Begin ({}) does not match the script ID ({})", nm, id) }))); }
                for (l, m) in &c.warnings { msgs.push((1, (if super::i18n::is_ru() { format!("Строка {}: {}", l, m) } else { format!("Line {}: {}", l, m) }))); }
                msgs.push((2, (if super::i18n::is_ru() { format!("Компиляция успешна: байт-код {} байт, переменные: short {}, long {}, float {}", c.code.len(), c.shorts, c.longs, c.floats) } else { format!("Compiled successfully: bytecode {} bytes, variables: short {}, long {}, float {}", c.code.len(), c.shorts, c.longs, c.floats) })));
                (msgs, Some(c))
            }
        }
    }

    /// выбрать скрипт и загрузить его текст; при несохранённых правках не даёт уйти
    fn script_select(&self, s: &mut ScriptWin, to: (usize, usize)) {
        if s.text != s.orig && s.sel != Some(to) {
            s.msgs = vec![(0, (if super::i18n::is_ru() { "Есть несохранённые изменения: сохрани скрипт (Script, Save) или отмени правки, потом выбирай другой." } else { "There are unsaved changes: save the script (Script, Save) or revert, then pick another one." }).into())];
            return;
        }
        s.sel = Some(to);
        s.text = self.files[to.0].record_json(to.1).ok().map(|v| w::gs(&v, "/text").replace("\r\n", "\n").replace('\r', "\n")).unwrap_or_default();
        s.orig = s.text.clone();
        s.msgs.clear();
        s.err_line = None;
    }

    /// Recompile All: пересобирает скрипты активного плагина, записывает те, у которых байт-код изменился
    fn script_recompile_all(&mut self, s: &mut ScriptWin) {
        let Some(a) = self.active_or_new() else { s.msgs = vec![(0, (if super::i18n::is_ru() { "Нет активного файла" } else { "No active file" }).into())]; return };
        let list: Vec<(usize, usize)> = self.script_rows().into_iter().filter(|r| r.0 == a).map(|r| (r.0, r.1)).collect();
        let (mut ok, mut changed, mut bad) = (0, 0, 0);
        let mut msgs = vec![];
        s.links.clear();
        for (f, r) in list {
            let Ok(v) = self.files[f].record_json(r) else { continue };
            let id = self.files[f].recs[r].id.clone();
            let text = w::gs(&v, "/text").replace("\r\n", "\n");
            match self.compile_text(&text) {
                Ok(c) => {
                    ok += 1;
                    // ошибки самого скрипта, которые оригинальный CS компилирует молча: показываем предупреждением, переходом по 2хЛКМ
                    if let Some((l, m)) = c.warnings.first() {
                        if msgs.len() < 400 {
                            let more = c.warnings.len() - 1;
                            let tail = if more == 0 { String::new() } else if super::i18n::is_ru() { format!(" (и еще {more})") } else { format!(" (and {more} more)") };
                            let t = if super::i18n::is_ru() { format!("{}: строка {}: предупреждение: {}{}", id, l, m, tail) } else { format!("{}: line {}: warning: {}{}", id, l, m, tail) };
                            s.links.push((t.clone(), (f, r), *l));
                            msgs.push((1, t));
                        }
                    }
                    let nv = mfrcs::scriptenv::script_value(&c, &text, v.clone());
                    if nv["bytecode"] != v["bytecode"] || nv["variables"] != v["variables"] || nv["header"] != v["header"] {
                        if self.edit_commit(f, r, nv).is_some() { changed += 1; }
                    }
                }
                Err(e) => {
                    bad += 1;
                    if msgs.len() < 400 {
                        let m = if super::i18n::is_ru() { format!("{}: строка {}: {}", id, e.line, e.msg) } else { format!("{}: line {}: {}", id, e.line, e.msg) };
                        s.links.push((m.clone(), (f, r), e.line));
                        msgs.push((0, m));
                    }
                }
            }
        }
        msgs.push((if bad == 0 { 2 } else { 1 }, (if super::i18n::is_ru() { format!("Recompile All: скриптов активного плагина {}, скомпилировано {}, байт-код изменился у {}, с ошибками {}", ok + bad, ok, changed, bad) } else { format!("Recompile All: scripts in the active plugin {}, compiled {}, bytecode changed in {}, with errors {}", ok + bad, ok, changed, bad) })));
        s.msgs = msgs;
        s.orig = s.text.clone();
        if let Some(sel) = s.sel { s.sel = Some(sel); }
        self.status = (if super::i18n::is_ru() { format!("Recompile All: изменено {}, ошибок {}", changed, bad) } else { format!("Recompile All: changed {}, errors {}", changed, bad) });
    }

    pub fn script_dialog(&mut self, ui: &mut Ui, s: &mut ScriptWin) -> bool {
        if s.gen != self.gen {
            s.rows = self.script_rows(); s.gen = self.gen;
            if s.sel.map_or(false, |x| !s.rows.iter().any(|r| (r.0, r.1) == x)) { s.sel = None; s.text.clear(); s.orig.clear(); }
        }
        self.icons.ensure(ui.ctx());
        let dirty = s.text != s.orig;
        let id_now = s.sel.map(|(f, r)| self.files[f].recs[r].id.clone()).unwrap_or_default();
        s.title = if id_now.is_empty() { "Script Edit".into() } else { format!("Script Edit - [{}{}]", id_now, if dirty { " *" } else { "" }) };
        let mut close = false;
        // действия меню и панели инструментов
        #[derive(PartialEq, Clone, Copy)]
        enum Act { None, New, Open, Prev, Next, Save, Recomp, Delete, Exit, Check }
        let mut act = Act::None;
        let flt = s.filter.to_lowercase();
        // «Только изменённые»: скрипты активного плагина (новые и переопределённые)
        let act_file = self.active;
        let shown: Vec<Row> = s.rows.iter().filter(|r| !s.only_mod || Some(r.0) == act_file).cloned().collect();
        let view: Vec<(usize, usize)> = shown.iter().filter(|r| flt.is_empty() || r.2[0].to_lowercase().contains(&flt)).map(|r| (r.0, r.1)).collect();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(320.0, ui.available_height()), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                if s.new_open {
                    ui.label(tl("New script ID:"));
                    ui.add_space(2.0);
                    let r = w::edit(ui, &mut s.new_id, 300.0);
                    if s.focus_new { r.request_focus(); s.focus_new = false; }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(4.0);
                    let mut go = false;
                    ui.horizontal(|ui| {
                        go = w::button_en(ui, !s.new_id.trim().is_empty() && self.active.is_some() && !dirty, tl("Create")).clicked();
                        ui.add_space(6.0);
                        if w::button(ui, tl("Cancel")).clicked() { s.new_open = false; }
                    });
                    if (go || enter) && !s.new_id.trim().is_empty() && !dirty {
                        let id = s.new_id.trim().to_string();
                        if id.chars().count() > 31 { s.msgs = vec![(0, (if super::i18n::is_ru() { "ID длиннее 31 символа" } else { "ID is longer than 31 characters" }).into())]; }
                        else if self.win.contains_key(&("SCPT".to_string(), id.to_lowercase())) { s.msgs = vec![(0, (if super::i18n::is_ru() { "Скрипт с таким ID уже есть" } else { "A script with this ID already exists" }).into())]; }
                        else if let Some(m) = self.dup_other_type(&id, b"SCPT") { s.msgs = vec![(1, m)]; }
                        else {
                            let text = format!("Begin {}\r\nEnd", id);
                            let base = json!({ "type": "Script", "flags": "", "id": id });
                            let (_, c) = self.run_compile(&text, &id);
                            match c {
                                Some(c) => match self.insert_value(*b"SCPT", mfrcs::scriptenv::script_value(&c, &text, base)) {
                                    Ok(loc) => { s.sel = Some(loc); s.text = text.replace("\r\n", "\n"); s.orig = s.text.clone(); s.new_id.clear(); s.new_open = false; s.msgs = vec![(2, (if super::i18n::is_ru() { "Скрипт создан" } else { "Script created" }).into())]; self.status = (if super::i18n::is_ru() { format!("Создан скрипт {}", id) } else { format!("Script {} created", id) }); }
                                    Err(e) => s.msgs = vec![(0, e)],
                                },
                                None => s.msgs = vec![(0, (if super::i18n::is_ru() { "Не удалось создать скрипт" } else { "Failed to create the script" }).into())],
                            }
                        }
                    }
                    ui.add_space(6.0);
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    ui.label(tl("Filter:"));
                    let r = w::edit(ui, &mut s.filter, 220.0);
                    if s.focus_filter { r.request_focus(); s.focus_filter = false; }
                    clear_x(ui, &mut s.filter, r.rect);
                });
                ui.add_space(2.0);
                if ui.add_enabled(act_file.is_some(), egui::Button::new(tl("Show modified only")).selected(s.only_mod && act_file.is_some()))
                    .on_hover_text(tl("Only scripts that the active plugin adds or changes")).clicked() {
                    s.only_mod = !s.only_mod;
                }
                let h = ui.available_height() - 4.0;
                let prev = s.sel;
                if table(ui, "scrtab", &[(tl("Script"), 300.0)], &shown, &s.filter, &mut s.sel, h) {
                    if let Some(to) = s.sel { s.sel = prev; self.script_select(s, to); }
                }
            });
            ui.vertical(|ui| {
                // панель инструментов: значки из оригинального CS
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let mut ih = 0.0f32;
                    for (i, (a, tip)) in [(Act::New, "Open..."), (Act::Save, "Save"), (Act::None, ""), (Act::Prev, "Previous Script"), (Act::Next, "Next Script"), (Act::None, ""), (Act::Recomp, "Recompile All"), (Act::Delete, "Delete"), (Act::None, ""), (Act::Check, "Compile")].into_iter().enumerate() {
                        let _ = i;
                        if tip.is_empty() { ui.add_space(8.0); continue; }
                        let ic = match tip { "Open..." => 0, "Save" => 1, "Recompile All" => 2, "Delete" => 3, "Compile" => 4, "Previous Script" => 5, _ => 6 };
                        if let Some(t) = self.icons.sc.get(ic) {
                            let r = ui.add(egui::ImageButton::new(egui::load::SizedTexture::new(t.id(), super::icons::snap(ui.ctx(), egui::Pos2::ZERO).size())));
                            ih = ih.max(r.rect.height());
                            if r.on_hover_text(tl(if tip == "Open..." { "New Script" } else { tip })).clicked() { act = a; }
                        }
                    }
                    ui.add_space(12.0);
                    // текстовые кнопки той же высоты, что и кнопки со значками, и одной ширины между собой
                    let font = egui::TextStyle::Button.resolve(ui.style());
                    let tw = [tl("Copy text"), tl("Copy log")].iter().map(|t| ui.fonts(|f| f.layout_no_wrap(t.to_string(), font.clone(), egui::Color32::WHITE).size().x)).fold(0.0f32, f32::max) + 16.0;
                    let bsz = Some([tw, ih.max(20.0)]);
                    if w::button_sz(ui, bsz, true, tl("Copy text")).clicked() { ui.ctx().copy_text(s.text.clone()); }
                    if w::button_sz(ui, bsz, true, tl("Copy log")).on_hover_text(tl("Copies all messages below the editor (compile errors of Recompile All too)")).clicked() {
                        ui.ctx().copy_text(s.msgs.iter().map(|m| m.1.as_str()).collect::<Vec<_>>().join("\r\n"));
                    }
                });
                ui.separator();
                let info_h = 110.0;
                let eh = (ui.available_height() - info_h - 24.0).max(120.0);
                let (rc, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), eh), egui::Sense::hover());
                ui.painter().rect_filled(rc, 0.0, if ui.visuals().dark_mode { egui::Color32::from_gray(28) } else { egui::Color32::WHITE });
                w::bevel(ui.painter(), rc, false, ui.visuals().dark_mode);
                let mut line = 1usize;
                let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(rc.shrink(3.0)));
                // ошибка относится к тексту, на котором её нашли: после правки подсветка строки снимается
                if s.err_line.is_some() && s.err_text != s.text { s.err_line = None; }
                let (cur_line, err_line) = (s.cur_line, s.err_line);
                let dark = ui.visuals().dark_mode;
                let mut layouter = |ui: &Ui, text: &str, wrap: f32| {
                    let font = egui::TextStyle::Monospace.resolve(ui.style());
                    let col = ui.visuals().text_color();
                    let marks = script_blocks(text);
                    let cur_block = marks.get(cur_line.saturating_sub(1)).and_then(|m| m.0);
                    let pair_bg = if dark { egui::Color32::from_rgb(90, 80, 20) } else { egui::Color32::from_rgb(255, 225, 110) };
                    let bad_bg = if dark { egui::Color32::from_rgb(110, 30, 30) } else { egui::Color32::from_rgb(255, 200, 200) };
                    let err_bg = if dark { egui::Color32::from_rgb(80, 25, 25) } else { egui::Color32::from_rgb(255, 222, 222) };
                    let mut job = egui::text::LayoutJob::default();
                    let n = text.split('\n').count();
                    for (i, ln) in text.split('\n').enumerate() {
                        let fmt = |bg: egui::Color32, c: egui::Color32| egui::TextFormat { font_id: font.clone(), color: c, background: bg, ..Default::default() };
                        let base_bg = if err_line == Some(i + 1) { err_bg } else { egui::Color32::TRANSPARENT };
                        let (blk, bad, st, len) = marks.get(i).copied().unwrap_or((None, false, 0, 0));
                        let hl = if bad { Some((bad_bg, w::RED)) } else if blk.is_some() && blk == cur_block { Some((pair_bg, col)) } else { None };
                        match hl {
                            Some((bg, c)) if len > 0 && st + len <= ln.len() => {
                                job.append(&ln[..st], 0.0, fmt(base_bg, col));
                                job.append(&ln[st..st + len], 0.0, fmt(bg, c));
                                job.append(&ln[st + len..], 0.0, fmt(base_bg, col));
                            }
                            _ => job.append(ln, 0.0, fmt(base_bg, col)),
                        }
                        if i + 1 < n { job.append("\n", 0.0, fmt(egui::Color32::TRANSPARENT, col)); }
                    }
                    job.wrap.max_width = wrap;
                    ui.fonts(|f| f.layout_job(job))
                };
                let te_id = egui::Id::new("scr_text_edit");
                // переход к строке (ошибка после Save или двойной щелчок по логу): курсор в начало строки
                if let Some(gl) = s.goto {
                    let idx: usize = s.text.split('\n').take(gl.saturating_sub(1)).map(|l| l.chars().count() + 1).sum();
                    let mut st = egui::text_edit::TextEditState::load(ui.ctx(), te_id).unwrap_or_default();
                    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(idx))));
                    st.store(ui.ctx(), te_id);
                    ui.ctx().memory_mut(|m| m.request_focus(te_id));
                }
                egui::ScrollArea::both().id_salt("scr_edit").auto_shrink([false, false]).show(&mut cu, |ui| {
                    let out = TextEdit::multiline(&mut s.text).id(te_id).code_editor().frame(false).desired_width(f32::INFINITY).desired_rows(30).lock_focus(true).interactive(s.sel.is_some()).layouter(&mut layouter).show(ui);
                    if let Some(c) = out.cursor_range { line = c.primary.pcursor.paragraph + 1; }
                    if let Some(gl) = s.goto.take() {
                        let idx: usize = s.text.split('\n').take(gl.saturating_sub(1)).map(|l| l.chars().count() + 1).sum();
                        let r = out.galley.pos_from_ccursor(egui::text::CCursor::new(idx)).translate(out.galley_pos.to_vec2());
                        ui.scroll_to_rect(r.expand2(egui::vec2(0.0, 60.0)), Some(egui::Align::Center));
                        line = gl;
                    }
                });
                if line != s.cur_line { s.cur_line = line; ui.ctx().request_repaint(); }
                let total = s.text.split('\n').count().max(1);
                let (src, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::hover());
                w::bevel(ui.painter(), src, false, ui.visuals().dark_mode);
                ui.painter().text(egui::pos2(src.min.x + 5.0, src.center().y), egui::Align2::LEFT_CENTER, format!("Line {}\\{}", line, total), egui::FontId::proportional(13.0), ui.visuals().text_color());
                let mut open_link: Option<((usize, usize), usize)> = None;
                egui::ScrollArea::vertical().id_salt("scr_msgs").auto_shrink([false, false]).show(ui, |ui| {
                    for (k, m) in &s.msgs {
                        let link = s.links.iter().find(|l| l.0 == *m).map(|l| (l.1, l.2));
                        let rt = match k {
                            0 => RichText::new(m).color(w::RED),
                            1 => RichText::new(m).color(egui::Color32::from_rgb(190, 130, 0)),
                            2 => RichText::new(m).color(egui::Color32::from_rgb(30, 140, 50)),
                            _ => RichText::new(m).code(),
                        };
                        let r = ui.add(egui::Label::new(rt).selectable(false).sense(egui::Sense::click()));
                        if let Some(l) = link {
                            let r = r.on_hover_text(tl("Double-click to open this script at the error line"));
                            if r.double_clicked() { open_link = Some(l); }
                        }
                    }
                });
                if let Some((loc, ln)) = open_link {
                    let before = s.sel;
                    let (keep_msgs, keep_links) = (s.msgs.clone(), s.links.clone());
                    self.script_select(s, loc);
                    if s.sel == Some(loc) {
                        // лог остаётся на месте, чтобы идти по списку ошибок дальше
                        s.msgs = keep_msgs; s.links = keep_links;
                        // в списке слева остаётся открытый скрипт (фильтр по его ID, сбросить можно крестиком)
                        if before != Some(loc) { s.filter = self.files[loc.0].recs[loc.1].id.clone(); }
                        s.goto = Some(ln); s.err_line = Some(ln); s.err_text = s.text.clone();
                    }
                }
            });
        });
        // Esc: закрывает форму (но не отнимает несохранённые правки молча)
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new("dlg_is_top"))).unwrap_or(true) && !ui.memory(|m| m.any_popup_open()) {
            if s.new_open { s.new_open = false; }
            else if dirty { s.msgs = vec![(1, (if super::i18n::is_ru() { "Есть несохранённые правки: нажми Save или верни текст, затем Esc" } else { "There are unsaved changes: press Save or revert the text, then Esc" }).into())]; }
            else { close = true; }
        }
        let pos = s.sel.and_then(|x| view.iter().position(|&v| v == x));
        match act {
            Act::New => { s.new_open = true; s.focus_new = true; }
            Act::Open => { s.focus_filter = true; }
            Act::Prev | Act::Next => {
                let n = match (pos, act) { (Some(p), Act::Prev) => p.checked_sub(1), (Some(p), _) => (p + 1 < view.len()).then_some(p + 1), (None, _) => (!view.is_empty()).then_some(0) };
                if let Some(n) = n { self.script_select(s, view[n]); }
            }
            Act::Check => { if s.sel.is_some() { SCRIPT_ERR.with(|c| c.set(None)); s.msgs = self.run_compile(&s.text, &id_now).0; s.err_line = SCRIPT_ERR.with(|c| c.take()); if let Some(l) = s.err_line { s.err_text = s.text.clone(); s.goto = Some(l); } } }
            Act::Save => {
                if let Some((f, r)) = s.sel {
                    super::ui::crumb(&format!("Save: компиляция {id_now}"));
                    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        SCRIPT_ERR.with(|c| c.set(None));
                        let (msgs, c) = self.run_compile(&s.text, &id_now);
                        s.msgs = msgs;
                        // строка с ошибкой подсвечивается в тексте, курсор переходит на неё
                        s.err_line = SCRIPT_ERR.with(|c| c.take());
                        if let Some(l) = s.err_line { s.err_text = s.text.clone(); s.goto = Some(l); }
                        if let Some(c) = c {
                            if dirty {
                                super::ui::crumb(&format!("Save: запись {id_now} (файл {f}, запись {r})"));
                                match self.files[f].record_json(r) {
                                    Ok(v) => {
                                        let nv = mfrcs::scriptenv::script_value(&c, &s.text, v);
                                        super::ui::crumb("Save: edit_commit");
                                        if let Some(loc) = self.edit_commit(f, r, nv) { s.sel = Some(loc); s.orig = s.text.clone(); self.status = (if super::i18n::is_ru() { format!("Скрипт {} сохранён", id_now) } else { format!("Script {} saved", id_now) }); }
                                        else { s.msgs.push((0, (if super::i18n::is_ru() { "Не удалось записать (см. журнал)" } else { "Failed to write (see the log)" }).into())); }
                                    }
                                    Err(e) => s.msgs.push((0, e)),
                                }
                            }
                        } else { s.msgs.push((0, (if super::i18n::is_ru() { "Сохранение отменено: исправь ошибки" } else { "Saving cancelled: fix the errors" }).into())); }
                    }));
                    super::ui::crumb("Save: готово");
                    if res.is_err() { s.msgs.push((0, (if super::i18n::is_ru() { "Внутренняя ошибка при сохранении: подробности в MFRCS_crash.log. Скрипт не записан, сохрани плагин и перезапусти программу" } else { "Internal error while saving: details are in MFRCS_crash.log. The script was not written; save the plugin and restart the program" }).into())); }
                }
            }
            Act::Recomp => { if !dirty { self.script_recompile_all(s); } else { s.msgs = vec![(0, (if super::i18n::is_ru() { "Сначала сохрани текущий скрипт" } else { "Save the current script first" }).into())]; } }
            Act::Delete => { if let Some(x) = s.sel { if !dirty { self.confirm_delete = Some(x); s.sel = None; s.text.clear(); s.orig.clear(); } else { s.msgs = vec![(0, (if super::i18n::is_ru() { "Сначала сохрани или отмени правки" } else { "Save or revert the changes first" }).into())]; } } }
            Act::Exit => { close = true; }
            Act::None => {}
        }
        close
    }

    // ---------- Preferences ----------
    pub fn prefs_dialog(&mut self, ui: &mut Ui) -> bool {
        let ctx = ui.ctx().clone();
        let ar = ui.available_rect_before_wrap();
        let k = (ar.width() / 1320.0).min(ar.height() / 880.0).clamp(0.55, 2.5);
        w::scale_ui(ui, k);
        ui.spacing_mut().item_spacing = egui::Vec2::new(14.0, 9.0) * k;
        let body_height = (ar.height() - 44.0 * k).max(45.0);
        egui::ScrollArea::vertical().id_salt("prefs_content").max_height(body_height)
            .auto_shrink([false, true]).show(ui, |ui| {
        ui.columns(3, |cols| {
            let ui = &mut cols[0];
            w::group(ui, tl("Interface"), |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(tl("Language"));
                    ui.add_space(6.0);
                    if ui.radio(!self.st.ru, "English").clicked() { self.st.ru = false; super::i18n::set_ru(false); self.st.save(); }
                    if ui.radio(self.st.ru, "Русский").clicked() { self.st.ru = true; super::i18n::set_ru(true); self.st.save(); }
                });
                if ui.checkbox(&mut self.st.dark, tl("Dark theme")).changed() { self.apply_style(&ctx); self.st.save(); }
                ui.horizontal(|ui| {
                    ui.label(tl("Zoom"));
                    ui.add_space(6.0);
                    let old = self.st.zoom;
                    if w::button_sz(ui, Some([25.0 * k, 24.0 * k]), old > 0.6, "−").clicked() {
                        self.st.zoom = ((old * 100.0).round() - 5.0).max(60.0) / 100.0;
                    }
                    ui.add_sized([70.0 * k, 24.0 * k], egui::DragValue::new(&mut self.st.zoom).speed(0.01).fixed_decimals(2).range(0.6..=2.5)).on_hover_cursor(egui::CursorIcon::Text);
                    if w::button_sz(ui, Some([25.0 * k, 24.0 * k]), old < 2.5, "+").clicked() {
                        self.st.zoom = ((old * 100.0).round() + 5.0).min(250.0) / 100.0;
                    }
                    if w::button_sz(ui, Some([52.0 * k, 24.0 * k]), old != 1.0, "1.00").on_hover_text(tl("Reset zoom")).clicked() {
                        self.st.zoom = 1.0;
                    }
                    if self.st.zoom != old { ctx.set_zoom_factor(self.st.zoom); self.st.save(); }
                });
            });
            w::group(ui, tl("Plugin encoding (applied on next load)"), |ui| {
                ui.set_min_width(ui.available_width());
                for (l, n) in [("auto", "Auto"), ("windows-1251", "windows-1251 (Russian)"), ("windows-1252", "windows-1252 (Western)")] {
                    if ui.radio(self.st.enc == l, n).clicked() { self.st.enc = l.into(); self.st.save(); }
                }
            });
            w::group(ui, tl("Windows"), |ui| {
                ui.set_min_width(ui.available_width());
                if ui.checkbox(&mut self.st.remember_windows, tl("Remember window layout")).on_hover_text(tl("Off: the three windows start in the default layout. On: they start where you left them.")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.hover_preview, tl("Model preview on hover")).on_hover_text(tl("Shows the model of an object in the Object Window when the cursor rests on it. Default: on.")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.autoload, tl("Open the last plugins at startup")).on_hover_text(tl("On (default): the plugins you worked with last time load when the program starts. Off: the program starts empty, open files via Data Files.")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.sep_windows, tl("Separate windows (can be moved to another monitor)")).on_hover_text(tl("Off (default): all windows stay inside the main window. On: Object Window, Render Window, Cell View and forms are separate windows, as in TES CS, and can be moved to another monitor.")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.shift_orbit, tl("Center camera when rotating with Shift")).on_hover_text(tl("Rotate around the selected object or the point under the cursor. When off, Shift turns the camera in place.")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.center_forms, tl("Open new forms in the center")).on_hover_text(tl("Off: new forms open in a cascade. On: new forms open in the center of the editor.")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.pin_default, tl("Open form windows pinned")).on_hover_text(tl("Off (default): forms open unpinned. On: every new form starts with Pin on.")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.limit512, tl("Check 512-character reply limit in HyperLinks")).on_hover_text(tl("The TES CS editor limit; both game engines show longer replies. Off (default): links are added to any reply. On: a reply that links would push past 512 characters is left as is.")).changed() { super::hlink::CHECK_LIMIT.store(self.st.limit512, std::sync::atomic::Ordering::Relaxed); self.st.save(); }
                { let mut mc = self.st.move_cells; if ui.checkbox(&mut mc, tl("Allow moving objects between cells")).on_hover_text(tl("Off (default). Saves remember the object in its old cell, so after loading an old save it can appear twice.")).changed() { if mc { self.move_warn = true; } else { self.st.move_cells = false; self.st.save(); } } }
            });
            w::group(ui, tl("Render Window: exterior cells"), |ui| {
                ui.set_min_width(ui.available_width());
                for (v, n) in [(0, "Load only the selected cell"), (1, "Load the selected cell and all 8 neighbours"), (2, "Load 2 cells on every side (5 x 5)")] {
                    if ui.radio(self.st.ext_radius == v, tl(n)).clicked() && self.st.ext_radius != v { self.st.ext_radius = v; self.st.save(); self.r3.reload = true; }
                }
            });
            let ui = &mut cols[1];
            w::group(ui, tl("Fly Mode"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(tl("Fly shortcut"));
                    let mut number = self.st.fly_key;
                    egui::ComboBox::from_id_salt("fly_key").selected_text(format!("F{number}")).show_ui(ui, |ui| {
                        for &(key, _) in super::render::fly_keys() {
                            ui.selectable_value(&mut number, key, format!("F{key}"));
                        }
                    });
                    if number != self.st.fly_key { self.st.fly_key = number; self.st.save(); }
                });
            });
            w::group(ui, tl("Render Window: snapping"), |ui| {
                ui.set_min_width(ui.available_width());
                let grid_changed = ui.horizontal(|ui| {
                    ui.label(tl("Grid step (units):"));
                    snap_step_controls(ui, &mut self.st.snap_step, 1.0..=8192.0, 1.0, DEFAULT_SNAP_STEP, k)
                }).inner;
                let angle_changed = ui.horizontal(|ui| {
                    ui.label(tl("Angle step (°):"));
                    snap_step_controls(ui, &mut self.st.snap_deg, 1.0..=180.0, 0.5, DEFAULT_SNAP_ANGLE, k)
                }).inner;
                if grid_changed || angle_changed { self.st.save(); }
                ui.separator();
                ui.label(tl("Alt + drag: snap to surface"));
                if ui.checkbox(&mut self.st.snap_tilt, tl("Tilt the object to the surface (like TES CS)")).on_hover_text(tl("On: the object stands on the surface with its feet, whatever its rotation. Off: it is only lowered onto the surface and keeps its rotation.")).changed() { self.st.save(); }
                // шесть вариантов в одну строку не помещались и налезали на соседнюю колонку: подпись отдельно, кнопки в две строки по три
                let tip = tl("Which local axis of the mesh points away from the surface. Bottom (Z): feet on the floor. Back (Y) or Side (X): for objects that hang on walls.");
                ui.label(tl("Surface side of the object:")).on_hover_text(tip);
                for row in [[(0u8, "Bottom (+Z)"), (1, "Back (+Y)"), (2, "Side (+X)")], [(3, "Top (-Z)"), (4, "Front (-Y)"), (5, "Side (-X)")]] {
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        for (v, n) in row {
                            if ui.radio(self.st.snap_axis == v, tl(n)).on_hover_text(tip).clicked() { self.st.snap_axis = v; self.st.save(); }
                        }
                    });
                }
            });
            w::group(ui, tl("Render Window: selection"), |ui| {
                ui.set_min_width(ui.available_width());
                for (v, n) in [(0u8, "Default: outline for statics, box for creatures and NPCs"), (1, "Blue outline for all objects"), (2, "Bounding box with coloured edges for all objects (like TES CS)")] {
                    if ui.radio(self.st.sel_style == v, tl(n)).clicked() { self.st.sel_style = v; self.st.save(); }
                }
            });
            w::group(ui, tl("Render Window: particles"), |ui| {
                ui.set_min_width(ui.available_width());
                if ui.checkbox(&mut self.st.show_smoke, tl("Show smoke and mist")).on_hover_text(tl("Off (default): models with smoke or mist (like mist.nif) show only their frame. Fire and sparks are always shown.")).changed() { self.st.save(); }
            });
            w::group(ui, tl("Render Window: rotation"), |ui| {
                ui.set_min_width(ui.available_width());
                if ui.radio(self.st.rot_cursor, tl("Rotate towards the cursor (like TES CS)")).clicked() { self.st.rot_cursor = true; self.st.save(); }
                if ui.radio(!self.st.rot_cursor, tl("Rotate by mouse direction (left drag turns left, right drag turns right)")).clicked() { self.st.rot_cursor = false; self.st.save(); }
            });
            w::group(ui, tl("Game launch"), |ui| {
                ui.set_min_width(ui.available_width());
                for (open, lab) in [(false, "Morrowind.exe (empty: next to MFRCS.exe):"), (true, "openmw.exe (empty: OpenMW folder next to MFRCS.exe):")] {
                    ui.label(tl(lab));
                    ui.horizontal(|ui| {
                        let ew = (ui.available_width() - 130.0 * k - ui.spacing().item_spacing.x - 12.0).max(120.0 * k);
                        // пустое поле показывает найденный путь (в настройках он остаётся пустым, пока пользователь не введёт свой)
                        let found = super::ui::find_game("", open).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                        let cur = if open { &mut self.st.openmw_exe } else { &mut self.st.game_exe };
                        let mut shown = if cur.trim().is_empty() { found.clone() } else { cur.clone() };
                        let ch = w::edit(ui, &mut shown, ew).changed();
                        if ch { *cur = if shown == found { String::new() } else { shown }; self.st.save(); }
                        if w::button_sz(ui, Some([130.0 * k, 30.0 * k]), true, tl("Browse...")).clicked() {
                            if let Some(p) = rfd::FileDialog::new().add_filter("exe", &["exe"]).pick_file() { if open { self.st.openmw_exe = p.to_string_lossy().to_string(); } else { self.st.game_exe = p.to_string_lossy().to_string(); } self.st.save(); }
                        }
                    });
                }
            });
            let ui = &mut cols[2];
            w::group(ui, tl("Object Window"), |ui| {
                ui.set_min_width(ui.available_width());
                if ui.checkbox(&mut self.st.lvl_each, tl("Count every entry in a leveled list")).on_hover_text(tl("Count column. Off (default): a leveled list adds 1, however many times the object is in it. On: every entry adds 1.")).changed() { self.st.save(); self.recount_lists(); self.rows.clear(); }
                if ui.checkbox(&mut self.st.hl_mod, tl("Highlight modified records")).on_hover_text(tl("Object Window, Cell View and Dialogue, active plugin only. Green: the plugin changes a master's record. Blue: a new record. No colour: records of the masters that the plugin does not touch.")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.clear_flt_tab, tl("Clear the filter when switching tabs")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.hide_depr, tl("Hide deprecated")).on_hover_text(tl("Hides records with \"deprecated\" in the ID or the name.")).changed() { self.st.save(); self.rows.clear(); }
                ui.separator();
                ui.label(tl("Filter"));
                if ui.checkbox(&mut self.st.flt_case, tl("Case sensitive")).changed() { self.st.save(); }
                if ui.checkbox(&mut self.st.flt_regex, tl("Use regex")).on_hover_text(tl("The filter text is a regular expression. A red text means an error in it.")).changed() { self.st.save(); }
                ui.separator();
                ui.label(tl("Filter by"));
                let cols_n = 2;
                egui::Grid::new("flt_by_grid").num_columns(cols_n).show(ui, |ui| {
                    let mut changed = false;
                    for (b, n) in super::ui::FLT_FIELDS.iter().enumerate() {
                        let mut on = self.st.flt_by >> b & 1 != 0;
                        if ui.checkbox(&mut on, tl(n)).changed() { if on { self.st.flt_by |= 1 << b; } else { self.st.flt_by &= !(1 << b); } changed = true; }
                        if b % cols_n == cols_n - 1 { ui.end_row(); }
                    }
                    ui.end_row();
                    let mut on = self.st.flt_by & 1024 != 0;
                    if ui.checkbox(&mut on, tl("All table columns")).on_hover_text(tl("The visible columns of the current tab (level, race, value...).")).changed() { if on { self.st.flt_by |= 1024; } else { self.st.flt_by &= !1024; } changed = true; }
                    if changed { if self.st.flt_by == 0 { self.st.flt_by = 1; } self.st.save(); }
                });
            });
            w::group(ui, tl("Text Finder"), |ui| {
                ui.set_min_width(ui.available_width());
                if ui.checkbox(&mut self.st.re_find, tl("Search and replace with regular expressions")).on_hover_text(tl("In the replacement text $1, $2 insert the groups found. Off: the text is searched as typed.")).changed() { self.st.save(); }
            });
            egui::CollapsingHeader::new(tl("Group rotation")).show(ui, |ui| {
                if ui.radio(self.st.group_rotate, tl("Around a shared center (TES CS)")).clicked() { self.st.group_rotate = true; self.st.save(); }
                if ui.radio(!self.st.group_rotate, tl("Each object around its own center")).clicked() { self.st.group_rotate = false; self.st.save(); }
            });
            egui::CollapsingHeader::new(tl("Movement sensitivity")).show(ui, |ui| {
                let labels = ["Landscape brush", "Object rotation", "Object movement", "Camera rotation", "Camera zoom", "Camera pan", "Clipping distance"];
                egui::Grid::new("edit_sensitivities").show(ui, |ui| {
                    for (i, label) in labels.into_iter().enumerate() {
                        ui.label(tl(label));
                        let control = egui::DragValue::new(&mut self.st.speeds[i]).range(0.1..=5.).speed(0.02).fixed_decimals(2).suffix("×");
                        if ui.add(control).on_hover_cursor(egui::CursorIcon::Text).changed() { self.st.save(); }
                        ui.end_row();
                    }
                });
            });
        });
        ui.columns(2, |columns| {
            w::group(&mut columns[0], "NifSkope", |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(tl("NifSkope.exe path (used by \"Open in NifSkope\" for models):"));
                ui.horizontal(|ui| {
                    let ew = (ui.available_width() - 130.0 * k - ui.spacing().item_spacing.x - 12.0).max(120.0 * k);
                    let found = super::ui::find_nifskope(&self.st.nifskope).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                    let mut shown = if self.st.nifskope.trim().is_empty() { found.clone() } else { self.st.nifskope.clone() };
                    if w::edit(ui, &mut shown, ew).changed() { self.st.nifskope = if shown == found { String::new() } else { shown }; self.st.save(); }
                    if w::button_sz(ui, Some([130.0 * k, 30.0 * k]), true, tl("Browse...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title("NifSkope.exe").add_filter("NifSkope", &["exe"]).pick_file() { self.st.nifskope = p.to_string_lossy().to_string(); self.st.save(); }
                    }
                });
                match super::ui::find_nifskope(&self.st.nifskope) {
                    Some(p) => { ui.label(RichText::new(format!("{} {}", tl("NifSkope connected:"), p.display())).weak()); }
                    None => { ui.label(RichText::new(tl("NifSkope not found: models cannot be opened in it yet.")).color(w::RED)); }
                }
            });
            w::group(&mut columns[1], tl("Image editor"), |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(tl("Executable used to open inventory icons"));
                ui.horizontal(|ui| {
                    let ew = (ui.available_width() - 130.0 * k - ui.spacing().item_spacing.x - 12.0).max(120.0 * k);
                    if w::edit(ui, &mut self.st.image_editor, ew).changed() { self.st.save(); }
                    if w::button_sz(ui, Some([130.0 * k, 30.0 * k]), true, tl("Browse...")).clicked() {
                        if let Some(path) = rfd::FileDialog::new().set_title(tl("Image editor")).add_filter("EXE", &["exe"]).pick_file() {
                            self.st.image_editor = path.to_string_lossy().into_owned();
                            self.st.save();
                        }
                    }
                });
            });
        });
        });
        ui.horizontal(|ui| {
            let size = Some([(130.0 * k).max(125.0), 30.0 * k]);
            let close = w::button_sz(ui, size, true, tl("OK")).clicked();
            ui.add_space(8.);
            if w::button_sz(ui, size, true, tl("Data directories…")).clicked() { self.open_data_paths(); }
            close
        }).inner
    }

    // ---------- Go To Cell ----------
    pub fn goto_dialog(&mut self, ui: &mut Ui, t: &mut String) -> bool {
        // как небольшие окна CS: отступы, утопленное поле, кнопки OK / Cancel одного размера по центру
        let mut go = false;
        let (mut ok, mut cancel) = (false, false);
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.label(tl("Cell name or grid (x,y):"));
            ui.add_space(4.0);
            let r = w::sunken(ui, TextEdit::singleline(t).desired_width(ui.available_width() - 10.0).vertical_align(egui::Align::Center).min_size(egui::vec2(0.0, ui.spacing().interact_size.y + 4.0)));
            if w::first_open(ui, egui::Id::new("goto_focus")) { r.request_focus(); }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { go = true; }
            ui.add_space(12.0);
            let bw = 110.0;
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - bw * 2.0 - 12.0) / 2.0).max(0.0));
                ok = w::button_sz(ui, Some([bw, 30.0]), true, tl("OK")).clicked();
                ui.add_space(12.0);
                cancel = w::button_sz(ui, Some([bw, 30.0]), true, tl("Cancel")).clicked();
            });
        });
        if ok { go = true; }
        if go {
            let q = t.trim().to_lowercase().replace(' ', "");
            let found = self.cell_list().into_iter().find(|&(f, r)| { let rec = &self.files[f].recs[r]; rec.id.to_lowercase() == t.trim().to_lowercase() || (!rec.extra.is_empty() && rec.extra.replace(',', "") == q.replace(',', "") && rec.extra == q) });
            match found {
                Some(c) => { self.cv_sel = Some(c); self.open_cell_window(c.0, c.1); self.status = (if super::i18n::is_ru() { format!("Ячейка «{}»", self.files[c.0].recs[c.1].id) } else { format!("Cell «{}»", self.files[c.0].recs[c.1].id) }); return true; }
                None => self.status = (if super::i18n::is_ru() { format!("Ячейка «{t}» не найдена") } else { format!("Cell «{t}» not found") }),
            }
        }
        cancel
    }

    // ---------- окно выбора (Race / Class / ...) ----------
    pub fn sel_dialog(&mut self, ui: &mut Ui, s: &mut SelWin) -> bool {
        if s.gen != self.gen {
            s.rows = self.sel_rows(s.lk);
            if s.lk == LK::Class && s.playable_only {
                s.rows.retain(|&(f, r, _)| self.files[f].record_json(r).is_ok_and(|v| {
                    w::gs(&v, "/data/flags").split(|c: char| c == '|' || c.is_whitespace()).any(|flag| flag == "PLAYABLE")
                }));
                if s.value == s.orig && s.sel.is_some_and(|sel| !s.rows.iter().any(|r| (r.0, r.1) == sel)) {
                    s.sel = None;
                    s.value = Value::Null;
                    s.orig = Value::Null;
                }
            }
            s.gen = self.gen;
        }
        let lk = s.lk;
        if matches!(lk, LK::Mgef | LK::Sound | LK::SoundGen) { return self.sel_cs(ui, s); }
        if lk == LK::Race { return self.race_window(ui, s); }
        // первая запись выбирается сама, как в CS
        if s.value.is_null() && s.sel.is_none() && !s.is_new && s.filter.is_empty() {
            if let Some(&(f, r, _)) = s.rows.first() { if let Ok(v) = self.files[f].record_json(r) { s.value = v.clone(); s.orig = v; s.sel = Some((f, r)); } }
        }
        let heads: Vec<(&str, f32)> = match lk {
            LK::Race | LK::Birthsign | LK::Faction | LK::Region => vec![(tl("ID"), 170.0), (tl("Name"), 200.0)],
            LK::Class => vec![(tl("ID"), 120.0), (tl("Name"), 140.0), (tl("Attributes"), 150.0), (tl("Specialization"), 100.0)],
            LK::Skill => vec![(tl("Skill"), 150.0), (tl("Attribute"), 110.0), (tl("Specialization"), 100.0), ("#", 30.0)],
            LK::Mgef => vec![(tl("Effect"), 230.0), (tl("School"), 100.0), (tl("Base Cost"), 70.0), (tl("ID"), 80.0)],
            LK::Sound => vec![(tl("ID"), 160.0), (tl("Filename"), 220.0), (tl("Volume"), 60.0)],
            LK::SoundGen => vec![(tl("Creature"), 180.0), (tl("Type"), 90.0), (tl("SoundID"), 160.0)],
        };
        let left_w: f32 = match lk { LK::Class => 560.0, LK::Mgef => 520.0, LK::Skill => 420.0, LK::Sound => 470.0, LK::SoundGen => 450.0, _ => 400.0 };
        let mut close = false;
        let total_h = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left_w, total_h - 6.0), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_width(left_w);
                ui.horizontal(|ui| { ui.label(tl("Filter:")); w::edit(ui, &mut s.filter, left_w - 70.0); });
                let h = ui.available_height() - if lk == LK::Skill { 8.0 } else { 66.0 };
                let ch = table(ui, "seltab", &heads, &s.rows, &s.filter, &mut s.sel, h);
                if ch { if let Some((f, r)) = s.sel { if let Ok(v) = self.files[f].record_json(r) { s.value = v.clone(); s.orig = v; s.err.clear(); s.is_new = false; } } }
                if lk != LK::Skill { ui.add_space(10.0); }
                if lk != LK::Skill { ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if w::button_sz(ui, Some([130.0, 30.0]), true, tl("New")).clicked() {
                        if let Some(mut v) = template(&lk.tag()) {
                            if lk == LK::SoundGen { v["id"] = Value::String(String::new()); }
                            s.orig = v.clone(); s.value = v; s.sel = None; s.is_new = true; s.err.clear();
                        } else { s.err = (if super::i18n::is_ru() { "Для этого типа создание не поддерживается" } else { "Creating this type is not supported" }).into(); }
                    }
                    if w::button_sz(ui, Some([130.0, 30.0]), s.sel.is_some() && !matches!(lk, LK::Skill | LK::Mgef), tl("Delete")).clicked() { if let Some(x) = s.sel { self.confirm_delete = Some(x); } }
                    if lk == LK::Class && ui.checkbox(&mut s.playable_only, tl("Playable only")).changed() {
                        s.gen = u64::MAX;
                        ui.ctx().request_repaint();
                    }
                }); }
            });
            ui.separator();
            if matches!(lk, LK::Class | LK::Birthsign | LK::Faction | LK::Region) {
                let rect = ui.available_rect_before_wrap();
                if s.value.is_null() { ui.label(RichText::new((if super::i18n::is_ru() { "Выбери запись слева или нажми «Новый»" } else { "Select a record on the left or press New" })).weak()); return; }
                let mut v = std::mem::take(&mut s.value);
                let dirty = v != s.orig;
                let act = match lk { LK::Class => self.class_pane(ui, rect, &mut v, dirty, &s.err), LK::Birthsign => self.bsgn_pane(ui, rect, &mut v, dirty, &s.err), LK::Region => self.region_pane(ui, rect, &mut v, dirty, &s.err), _ => self.faction_pane(ui, rect, &mut v, dirty, &s.err) };
                s.value = v;
                if act.save { self.sel_save(s); }
                if act.revert { s.value = s.orig.clone(); s.err.clear(); }
                if act.ok { close = true; }
                return;
            }
            ui.vertical(|ui| {
                if s.value.is_null() { ui.label(RichText::new((if super::i18n::is_ru() { "Выбери запись слева или нажми «Новый»" } else { "Select a record on the left or press New" })).weak()); return; }
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(total_h - 70.0).show(ui, |ui| {
                    let mut v = std::mem::take(&mut s.value);
                    match lk {
                        LK::Region => self.region_form(ui, &mut v),
                        LK::Skill => self.skill_form(ui, &mut v),
                        _ => {}
                    }
                    s.value = v;
                });
                if !s.err.is_empty() { ui.colored_label(w::RED, &s.err); }
                ui.horizontal(|ui| {
                    let dirty = s.value != s.orig;
                    if w::button_sz(ui, Some([90.0, 24.0]), dirty || s.is_new, tl("Save")).clicked() { self.sel_save(s); }
                    if w::button_sz(ui, Some([90.0, 24.0]), dirty, tl("Revert")).clicked() { s.value = s.orig.clone(); s.err.clear(); }
                    if w::button_sz(ui, Some([90.0, 24.0]), true, tl("OK")).clicked() { close = true; }
                });
            });
        });
        close
    }

    pub fn sel_save(&mut self, s: &mut SelWin) {
        let lk = s.lk;
        if lk == LK::SoundGen {
            let cr = w::gs(&s.value, "/creature");
            let idx = SNDG_TYPES.iter().position(|t| *t == w::gs(&s.value, "/sound_gen_type")).unwrap_or(0);
            let base = if cr.is_empty() { "DEFAULT".to_string() } else { cr };
            w::set(&mut s.value, "/id", Value::String(format!("{base}{idx:04}")));
        }
        if lk == LK::Mgef && s.is_new {
            // эффект без записи в плагинах: ID у MGEF — номер эффекта, поэтому вставляем напрямую
            let mut v = s.value.clone();
            v["flags"] = Value::String(String::new());
            match self.insert_value(*b"MGEF", v) {
                Ok((f, r)) => {
                    self.refresh_lookups();
                    if let Ok(nv) = self.files[f].record_json(r) { s.orig = nv.clone(); s.value = nv; }
                    s.sel = Some((f, r)); s.is_new = false; s.err.clear(); s.gen = 0;
                }
                Err(x) => s.err = x,
            }
            return;
        }
        if matches!(lk, LK::Skill | LK::Mgef) && !s.is_new {
            if let Some((f, r)) = s.sel { if self.edit_commit(f, r, s.value.clone()).is_some() { s.orig = s.value.clone(); s.err.clear(); self.names_dirty = true; } }
        } else {
            let (file, rec) = s.sel.filter(|x| x.0 != usize::MAX).unwrap_or((self.active.unwrap_or(0), 0));
            let mut e = RecEd { file, rec, tag: lk.tag(), value: s.value.clone(), orig: s.orig.clone(), is_new: s.is_new, err: String::new(), sub: 0, rd: None };
            if self.save_rec(&mut e) { s.sel = Some((e.file, e.rec)); s.value = e.value.clone(); s.orig = e.orig; s.is_new = false; s.err.clear(); } else { s.err = e.err; }
        }
    }

    // ---------- формы ----------
    fn race_form(&mut self, ui: &mut Ui, v: &mut Value) {
        let sk = skill_opts(self, true);
        let an = attr_names(self);
        let spells = self.ids(&[b"SPEL"]);
        ui.horizontal(|ui| { ui.label(tl("ID")); w::text_lim(ui, v, "/id", 200.0, 31); ui.label(tl("Name")); w::text_lim(ui, v, "/name", 240.0, 31); });
        ui.horizontal_top(|ui| {
            w::group(ui, tl("Skill Bonus"), |ui| {
                let mut tot = 0;
                for i in 0..7 {
                    ui.horizontal(|ui| { w::choice(ui, v, &format!("/data/skill_bonuses/skill_{i}"), &sk, 150.0); w::num(ui, v, &format!("/data/skill_bonuses/bonus_{i}"), 40.0); });
                    tot += w::gi(v, &format!("/data/skill_bonuses/bonus_{i}"));
                }
                ui.label(format!("Total: {tot}"));
            });
            w::group(ui, tl("Base Attributes"), |ui| {
                egui::Grid::new("raceattr").show(ui, |ui| {
                    ui.label(""); ui.label(tl("Male")); ui.label(tl("Female")); ui.end_row();
                    for (i, k) in ["strength", "intelligence", "willpower", "agility", "speed", "endurance", "personality", "luck"].iter().enumerate() {
                        ui.label(&an[i]);
                        w::num(ui, v, &format!("/data/{k}/0"), 40.0);
                        w::num(ui, v, &format!("/data/{k}/1"), 40.0);
                        ui.end_row();
                    }
                });
            });
            w::group(ui, tl("Specials"), |ui| { ui.set_min_width(200.0); str_list(ui, v, "/spells", &spells, "racespells"); });
        });
        ui.horizontal(|ui| {
            ui.label(tl("Male: Height")); w::num(ui, v, "/data/height/0", 50.0); ui.label(tl("Weight")); w::num(ui, v, "/data/weight/0", 50.0);
            ui.label(tl("Female: Height")); w::num(ui, v, "/data/height/1", 50.0); ui.label(tl("Weight")); w::num(ui, v, "/data/weight/1", 50.0);
        });
        ui.horizontal(|ui| { w::flag(ui, v, "/data/flags", "PLAYABLE", tl("Playable")); w::flag(ui, v, "/data/flags", "BEAST_RACE", tl("Beast Race")); });
        ui.label(tl("Description:"));
        w::multiline(ui, v, "/description", ui.available_width() - 10.0, 6);
    }

    fn class_form(&mut self, ui: &mut Ui, v: &mut Value) {
        let sk = skill_opts(self, false);
        let at = attr_opts(self, false);
        let sp = spec_opts(self);
        ui.horizontal(|ui| { ui.label(tl("ID")); w::text_lim(ui, v, "/id", 180.0, 31); ui.label(tl("Name")); w::text_lim(ui, v, "/name", 220.0, 31); });
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(tl("Primary Attributes"));
                w::choice(ui, v, "/data/attribute1", &at, 160.0);
                w::choice(ui, v, "/data/attribute2", &at, 160.0);
                ui.label(tl("Specialization"));
                w::choice(ui, v, "/data/specialization", &sp, 160.0);
                w::flag(ui, v, "/data/flags", "PLAYABLE", tl("Playable"));
            });
            ui.vertical(|ui| { ui.label(tl("Major Skills")); for i in 1..=5 { w::choice(ui, v, &format!("/data/major{i}"), &sk, 160.0); } });
            ui.vertical(|ui| { ui.label(tl("Minor Skills")); for i in 1..=5 { w::choice(ui, v, &format!("/data/minor{i}"), &sk, 160.0); } });
        });
        ui.label(tl("Description:"));
        w::multiline(ui, v, "/description", ui.available_width() - 10.0, 5);
        ui.horizontal_top(|ui| {
            w::group(ui, tl("Auto-Calc Buys / Sells"), |ui| {
                egui::Grid::new("clsvc").show(ui, |ui| {
                    let items = [("BARTERS_WEAPONS", "Weapons"), ("BARTERS_LOCKPICKS", "Picks"), ("BARTERS_MISC_ITEMS", "Miscellaneous"), ("BARTERS_ARMOR", "Armor"), ("BARTERS_PROBES", "Probes"), ("OFFERS_SPELLS", "Spells"),
                        ("BARTERS_BOOKS", "Books"), ("BARTERS_LIGHTS", "Lights"), ("BARTERS_ENCHANTED_ITEMS", "Magic Items"), ("BARTERS_CLOTHING", "Clothing"), ("BARTERS_APPARATUS", "Apparatus"), ("BARTERS_ALCHEMY", "Potions"),
                        ("BARTERS_INGREDIENTS", "Ingredients"), ("BARTERS_REPAIR_ITEMS", "Repair Items"), ("", "")];
                    for (i, (k, l)) in items.iter().enumerate() { if !k.is_empty() { w::flag(ui, v, "/data/services", k, l); } else { ui.label(""); } if i % 3 == 2 { ui.end_row(); } }
                });
            });
            w::group(ui, tl("Auto-Calc Other"), |ui| {
                for (k, l) in [("OFFERS_TRAINING", "Training"), ("OFFERS_SPELLMAKING", "Spellmaking"), ("OFFERS_ENCHANTING", "Enchanting"), ("OFFERS_REPAIRS", "Repair")] { w::flag(ui, v, "/data/services", k, l); }
            });
        });
    }

    fn bsgn_form(&mut self, ui: &mut Ui, v: &mut Value) {
        let spells = self.ids(&[b"SPEL"]);
        ui.horizontal(|ui| { ui.label(tl("ID")); w::text_lim(ui, v, "/id", 200.0, 31); ui.label(tl("Full Name")); w::text_lim(ui, v, "/name", 260.0, 31); });
        ui.horizontal(|ui| { ui.label(tl("Texture")); w::text(ui, v, "/texture", 400.0); });
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| { ui.label(tl("Description:")); w::multiline(ui, v, "/description", 360.0, 10); });
            w::group(ui, tl("Spell Name"), |ui| { ui.set_min_width(260.0); str_list(ui, v, "/spells", &spells, "bsgnsp"); });
        });
    }

    fn faction_form(&mut self, ui: &mut Ui, v: &mut Value) {
        let sk = skill_opts(self, false);
        let at = attr_opts(self, false);
        let facs = self.ids(&[b"FACT"]);
        ui.horizontal(|ui| { ui.label(tl("ID")); w::text_lim(ui, v, "/id", 200.0, 31); ui.label(tl("Name")); w::text_lim(ui, v, "/name", 240.0, 31); w::flag(ui, v, "/data/flags", "HIDDEN_FROM_PC", tl("Hidden from PC")); });
        ui.horizontal(|ui| {
            ui.label(tl("Favored attributes"));
            w::choice(ui, v, "/data/favored_attributes/0", &at, 130.0);
            w::choice(ui, v, "/data/favored_attributes/1", &at, 130.0);
        });
        ui.horizontal_wrapped(|ui| { ui.label(tl("Favored skills")); for i in 0..6 { w::choice(ui, v, &format!("/data/favored_skills/{i}"), &sk, 130.0); } });
        w::group(ui, tl("Ranks"), |ui| {
            let n = v.pointer("/rank_names").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
            egui::Grid::new("facrank").striped(true).show(ui, |ui| {
                for h in ["#", "Rank name", "Attr 1", "Attr 2", "Primary skill", "Favored skill", "Reputation"] { ui.label(RichText::new(super::i18n::tld(h)).strong()); }
                ui.end_row();
                for i in 0..n.min(10) {
                    ui.label((i + 1).to_string());
                    w::text(ui, v, &format!("/rank_names/{i}"), 200.0);
                    w::num(ui, v, &format!("/data/requirements/{i}/attributes/0"), 40.0);
                    w::num(ui, v, &format!("/data/requirements/{i}/attributes/1"), 40.0);
                    w::num(ui, v, &format!("/data/requirements/{i}/primary_skill"), 50.0);
                    w::num(ui, v, &format!("/data/requirements/{i}/favored_skill"), 50.0);
                    w::num(ui, v, &format!("/data/requirements/{i}/reputation"), 60.0);
                    ui.end_row();
                }
            });
        });
        w::group(ui, tl("Reactions"), |ui| {
            let n = v.pointer("/reactions").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
            let mut del: Option<usize> = None;
            for i in 0..n {
                ui.horizontal(|ui| {
                    w::id_combo(ui, v, &format!("/reactions/{i}/faction"), &facs, 240.0);
                    w::num(ui, v, &format!("/reactions/{i}/reaction"), 50.0);
                    if ui.small_button("x").clicked() { del = Some(i); }
                });
            }
            if let Some(i) = del { if let Some(Value::Array(a)) = v.pointer_mut("/reactions") { a.remove(i); } }
            if ui.small_button(tl("+ add reaction")).clicked() { if let Some(Value::Array(a)) = v.pointer_mut("/reactions") { a.push(json!({"faction": "", "reaction": 0})); } }
        });
    }

    fn region_form(&mut self, ui: &mut Ui, v: &mut Value) {
        let sounds = self.ids(&[b"SOUN"]);
        let creatures = self.ids(&[b"LEVC"]);
        ui.horizontal(|ui| { ui.label(tl("Region ID")); w::text_lim(ui, v, "/id", 200.0, 31); ui.label(tl("Name")); w::text_lim(ui, v, "/name", 240.0, 31); });
        ui.horizontal(|ui| { ui.label(tl("Sleep Creature")); w::id_combo(ui, v, "/sleep_creature", &creatures, 240.0); });
        ui.horizontal_top(|ui| {
            w::group(ui, tl("Weather Chances"), |ui| {
                egui::Grid::new("wchance").show(ui, |ui| {
                    for (a, b) in [("clear", "thunder"), ("cloudy", "ash"), ("foggy", "blight"), ("overcast", "snow"), ("rain", "blizzard")] {
                        ui.label(a); w::num(ui, v, &format!("/weather_chances/{a}"), 40.0); ui.label(b); w::num(ui, v, &format!("/weather_chances/{b}"), 40.0); ui.end_row();
                    }
                });
            });
            w::group(ui, tl("Region Map Color"), |ui| {
                for (i, l) in ["R", "G", "B"].iter().enumerate() { ui.horizontal(|ui| { ui.label(*l); w::num(ui, v, &format!("/map_color/{i}"), 50.0); }); }
                let c = egui::Color32::from_rgb(w::gi(v, "/map_color/0") as u8, w::gi(v, "/map_color/1") as u8, w::gi(v, "/map_color/2") as u8);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(60.0, 24.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, c);
            });
        });
        w::group(ui, tl("Sounds (Chance / Priority / Sound ID)"), |ui| {
            let n = v.pointer("/sounds").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
            let mut del: Option<usize> = None;
            for i in 0..n {
                ui.horizontal(|ui| {
                    ui.label(format!("{:>2}.", i + 1));
                    w::id_combo(ui, v, &format!("/sounds/{i}/0"), &sounds, 260.0);
                    w::num(ui, v, &format!("/sounds/{i}/1"), 40.0);
                    if ui.small_button("x").clicked() { del = Some(i); }
                });
            }
            if let Some(i) = del { if let Some(Value::Array(a)) = v.pointer_mut("/sounds") { a.remove(i); } }
            if ui.small_button(tl("+ add sound")).clicked() { if let Some(Value::Array(a)) = v.pointer_mut("/sounds") { a.push(json!(["", 1])); } }
        });
    }

    fn skill_form(&mut self, ui: &mut Ui, v: &mut Value) {
        let en = w::gs(v, "/skill_id");
        ui.horizontal(|ui| { ui.label(tl("Skill")); ui.add_space(8.0); ui.label(RichText::new(self.names.skill(&en)).strong()); ui.add_space(4.0); ui.label(RichText::new(format!("({en})")).weak()); });
        ui.add_space(10.0);
        let an = attr_names(self);
        let sn = spec_names(self);
        egui::Grid::new("skill_combos").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label(tl("Governing Attribute")); w::choice_i(ui, v, "/data/governing_attribute", &an, 170.0); ui.end_row();
            ui.label(tl("Specialization")); w::choice_i(ui, v, "/data/specialization", &sn, 170.0); ui.end_row();
        });
        let labels = skill_actions(&en);
        ui.add_space(10.0);
        w::group(ui, tl("Actions / Use Value"), |ui| {
            for i in 0..4 {
                ui.horizontal(|ui| {
                    ui.add_sized([260.0, 20.0], egui::Label::new(labels.get(i).copied().unwrap_or("")));
                    if i < labels.len() { w::num(ui, v, &format!("/data/actions/{i}"), 70.0); }
                });
            }
        });
        ui.add_space(10.0);
        ui.label(tl("Description:"));
        ui.add_space(3.0);
        w::multiline(ui, v, "/description", ui.available_width() - 10.0, 8);
    }

    fn mgef_form(&mut self, ui: &mut Ui, v: &mut Value) {
        let sounds = self.ids(&[b"SOUN"]);
        let statics = self.ids(&[b"STAT"]);
        let en = w::gs(v, "/effect_id");
        let sc: Vec<(&str, String)> = SCHOOLS.iter().map(|s| (*s, self.names.school(s))).collect();
        ui.horizontal(|ui| { ui.label(tl("Effect")); ui.label(RichText::new(self.names.effect(&en)).strong()); ui.label(RichText::new(format!("({en})")).weak()); });
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| { ui.label(tl("School")); w::choice(ui, v, "/data/school", &sc, 150.0); });
                ui.horizontal(|ui| { ui.label(tl("Base Cost")); w::num(ui, v, "/data/base_cost", 80.0); });
                w::group(ui, tl("Creation Modes"), |ui| { w::flag(ui, v, "/data/flags", "ALLOW_SPELLMAKING", tl("Spellmaking")); w::flag(ui, v, "/data/flags", "ALLOW_ENCHANTING", tl("Enchanting")); });
                ui.horizontal(|ui| { ui.label(tl("Particle Texture")); w::text(ui, v, "/texture", 200.0); });
                ui.horizontal(|ui| { ui.label(tl("Effect Icon")); w::text(ui, v, "/icon", 220.0); });
            });
            ui.vertical(|ui| {
                for (t, sk, vk) in [(tl("Casting Effects"), "/cast_sound", "/cast_visual"), (tl("Bolt Effects"), "/bolt_sound", "/bolt_visual"), (tl("Hit Effects"), "/hit_sound", "/hit_visual"), (tl("Area Effects"), "/area_sound", "/area_visual")] {
                    w::group(ui, t, |ui| {
                        ui.horizontal(|ui| { ui.label(tl("Sound")); w::id_combo(ui, v, sk, &sounds, 200.0); });
                        ui.horizontal(|ui| { ui.label(tl("Visual")); w::id_combo(ui, v, vk, &statics, 200.0); });
                    });
                }
            });
        });
        ui.horizontal_top(|ui| {
            w::group(ui, tl("Scale"), |ui| {
                ui.horizontal(|ui| { ui.label(tl("Speed X")); w::num(ui, v, "/data/speed", 60.0); });
                ui.horizontal(|ui| { ui.label(tl("Size X")); w::num(ui, v, "/data/size", 60.0); });
                ui.horizontal(|ui| { ui.label(tl("Size Cap")); w::num(ui, v, "/data/size_cap", 60.0); });
            });
            w::group(ui, tl("Lighting Effect"), |ui| {
                for (i, l) in ["R", "G", "B"].iter().enumerate() { ui.horizontal(|ui| { ui.label(*l); w::num(ui, v, &format!("/data/color/{i}"), 50.0); }); }
            });
        });
        ui.label(tl("Description:"));
        w::multiline(ui, v, "/description", ui.available_width() - 10.0, 5);
    }

    fn sound_form(&mut self, ui: &mut Ui, v: &mut Value) {
        ui.horizontal(|ui| { ui.label(tl("ID")); w::text_lim(ui, v, "/id", 260.0, 31); });
        ui.horizontal(|ui| { ui.label(tl("Sound file")); w::text(ui, v, "/sound_path", 360.0); });
        let vol = w::gf(v, "/data/volume") / 255.0;
        let mut vf = vol as f32;
        ui.horizontal(|ui| {
            ui.label(tl("Volume"));
            if ui.add(egui::DragValue::new(&mut vf).speed(0.01).range(0.0..=1.0).fixed_decimals(2)).on_hover_cursor(egui::CursorIcon::Text).changed() { w::set(v, "/data/volume", json!((vf * 255.0).round() as i64)); }
        });
        ui.horizontal(|ui| { ui.label(tl("Min Range")); w::num(ui, v, "/data/range/0", 60.0); ui.label(tl("Max Range")); w::num(ui, v, "/data/range/1", 60.0); });
    }

    fn sndg_form(&mut self, ui: &mut Ui, v: &mut Value) {
        let crea = self.ids(&[b"CREA"]);
        let sounds = self.ids(&[b"SOUN"]);
        ui.horizontal(|ui| { ui.label(tl("Creature")); w::id_combo(ui, v, "/creature", &crea, 260.0); });
        ui.horizontal(|ui| { ui.label(tl("Type")); w::choice_s(ui, v, "/sound_gen_type", &SNDG_TYPES, 160.0); });
        ui.horizontal(|ui| { ui.label(tl("Sound")); w::id_combo(ui, v, "/sound", &sounds, 260.0); });
        ui.label(RichText::new((if super::i18n::is_ru() { format!("ID будет: {}{:04}", { let c = w::gs(v, "/creature"); if c.is_empty() { "DEFAULT".to_string() } else { c } }, SNDG_TYPES.iter().position(|t| *t == w::gs(v, "/sound_gen_type")).unwrap_or(0)) } else { format!("ID will be: {}{:04}", { let c = w::gs(v, "/creature"); if c.is_empty() { "DEFAULT".to_string() } else { c } }, SNDG_TYPES.iter().position(|t| *t == w::gs(v, "/sound_gen_type")).unwrap_or(0)) })).weak());
    }
}

pub const MGEF_VIRTUAL: [(usize, &str); 2] = [(141, "Summon04"), (142, "Summon05")];
pub const SNDG_TYPES: [&str; 8] = ["LeftFoot", "RightFoot", "SwimLeft", "SwimRight", "Moan", "Roar", "Scream", "Land"];

fn skill_actions(en: &str) -> Vec<&'static str> {
    match en {
        "Block" => vec!["Successful Block"],
        "Armorer" => vec!["Successful Repair"],
        "MediumArmor" | "HeavyArmor" | "LightArmor" | "Unarmored" => vec!["Hit By Opponent"],
        "BluntWeapon" | "LongBlade" | "Axe" | "Spear" | "ShortBlade" | "HandToHand" | "Marksman" => vec!["Successful Attack"],
        "Athletics" => vec!["Per Second Running", "Per Second Swimming"],
        "Enchant" => vec!["Recharge Item", "Use Magic Item", "Create Magic Item", "Cast When Strikes"],
        "Destruction" | "Alteration" | "Illusion" | "Conjuration" | "Mysticism" | "Restoration" => vec!["Successful Cast"],
        "Alchemy" => vec!["Potion Creation", "Ingredient Use"],
        "Security" => vec!["Defeat Trap", "Pick Lock"],
        "Sneak" => vec!["Avoid Notice", "Successful Pickpocket"],
        "Acrobatics" => vec!["Jump", "Fall"],
        "Mercantile" => vec!["Successful Bargain", "Successful Bribe"],
        "Speechcraft" => vec!["Successful Persuasion", "Failed Persuasion"],
        _ => vec![],
    }
}

fn gmst_tab(id: &str) -> usize {
    if id.starts_with("sEffect") { return 1; }
    if id.starts_with("sAttribute") || (id.starts_with("sSkill") && !id.starts_with("sSkillClass")) || matches!(id, "sHealth" | "sMagic" | "sFatigue" | "sRace" | "sLevel" | "sLevels" | "sBirthsign" | "sClassName") { return 2; }
    if id.starts_with('f') || id.starts_with('i') { return 0; }
    3
}

pub fn glob_val(v: &Value) -> String {
    let d = v.pointer("/value/data").cloned().unwrap_or(Value::Null);
    match w::gs(v, "/value/type").as_str() { "Float" => f6(d.as_f64().unwrap_or(0.0)), _ => d.as_f64().map(|x| (x as i64).to_string()).unwrap_or_default() }
}
fn glob_make(ty: &str, val: &str) -> Result<Value, String> {
    let t = val.trim().replace(',', ".");
    match ty {
        "Float" => t.parse::<f64>().map(|f| json!({"type": "Float", "data": f as f32 as f64})).map_err(|_| (if super::i18n::is_ru() { "Значение должно быть числом" } else { "The value must be a number" }).to_string()),
        "Short" => t.parse::<f64>().map_err(|_| (if super::i18n::is_ru() { "Значение должно быть числом" } else { "The value must be a number" }).to_string()).and_then(|f| { let i = f.round() as i64; if (-32768..=32767).contains(&i) { Ok(json!({"type": "Short", "data": i})) } else { Err((if super::i18n::is_ru() { "Short: от -32768 до 32767" } else { "Short: from -32768 to 32767" }).into()) } }),
        _ => t.parse::<f64>().map(|f| json!({"type": "Long", "data": f.round() as i64})).map_err(|_| (if super::i18n::is_ru() { "Значение должно быть числом" } else { "The value must be a number" }).to_string()),
    }
}
pub fn gmst_val(v: &Value) -> String {
    let d = v.pointer("/value/data").cloned().unwrap_or(Value::Null);
    match w::gs(v, "/value/type").as_str() { "String" => d.as_str().unwrap_or("").to_string(), "Float" => f6(d.as_f64().unwrap_or(0.0)), _ => d.as_f64().map(|x| (x as i64).to_string()).unwrap_or_default() }
}
fn gmst_make(ty: &str, val: &str) -> Result<Value, String> {
    let t = val.trim().replace(',', ".");
    match ty {
        "String" => Ok(json!({"type": "String", "data": val})),
        "Float" => t.parse::<f64>().map(|f| json!({"type": "Float", "data": f as f32 as f64})).map_err(|_| (if super::i18n::is_ru() { "Значение должно быть числом" } else { "The value must be a number" }).to_string()),
        _ => t.parse::<f64>().map(|f| json!({"type": "Integer", "data": f.round() as i64})).map_err(|_| (if super::i18n::is_ru() { "Значение должно быть числом" } else { "The value must be a number" }).to_string()),
    }
}

/// список строк (названия заклинаний и т.п.) с добавлением из справочника
pub fn str_list(ui: &mut Ui, v: &mut Value, p: &str, opts: &[String], salt: &str) {
    let n = v.pointer(p).and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
    let mut del: Option<usize> = None;
    for i in 0..n {
        ui.horizontal(|ui| {
            w::id_combo(ui, v, &format!("{p}/{i}"), opts, 220.0);
            if ui.small_button("x").clicked() { del = Some(i); }
        });
    }
    if let Some(i) = del { if let Some(Value::Array(a)) = v.pointer_mut(p) { a.remove(i); } }
    if ui.small_button(tl("+ add")).clicked() { if let Some(Value::Array(a)) = v.pointer_mut(p) { a.push(Value::String(String::new())); } }
    let _ = salt;
}


#[cfg(test)]
#[test]
fn snapping_step_buttons_apply_increments_limits_and_reset() {
    for (range, step, default) in [(1.0..=8192.0, 1.0, DEFAULT_SNAP_STEP), (1.0..=180.0, 0.5, DEFAULT_SNAP_ANGLE)] {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut frame = |value: &mut f32, events| {
            time += 0.1;
            ctx.run(egui::RawInput { time: Some(time), events, ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    snap_step_controls(ui, value, range.clone(), step, default, 1.0);
                });
            })
        };
        let reset = default.to_string();
        for (start, label, expected) in [
            (default, "+", default + step), (default, "−", default - step),
            (*range.start(), "−", *range.start()), (*range.end(), "+", *range.end()),
            (default + step, reset.as_str(), default),
        ] {
            let mut value = start;
            let out = frame(&mut value, vec![]);
            let pos = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.rect.center().to_vec2()),
                _ => None,
            }).unwrap_or_else(|| panic!("missing button {label}"));
            for pressed in [true, false] {
                frame(&mut value, vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE },
                ]);
            }
            assert_eq!(value, expected, "{label} with step {step}");
        }
    }
}
