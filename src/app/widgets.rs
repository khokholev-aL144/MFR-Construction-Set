//! мелкие виджеты в стиле диалогов TES CS, работающие прямо с json-значением записи
use super::i18n::tl;
use eframe::egui::{self, Color32, Key, PopupCloseBehavior, RichText, TextEdit, Ui};
use serde_json::{Number, Value};

pub(super) fn report_panel(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let background = if ui.visuals().dark_mode { Color32::from_gray(28) } else { Color32::WHITE };
    egui::Frame::new().fill(background).inner_margin(4)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .show(ui, contents);
}

pub fn gv<'a>(v: &'a Value, p: &str) -> &'a Value {
    static NULL: Value = Value::Null;
    v.pointer(p).unwrap_or(&NULL)
}
pub fn gs(v: &Value, p: &str) -> String { gv(v, p).as_str().unwrap_or("").to_string() }
pub fn gf(v: &Value, p: &str) -> f64 { gv(v, p).as_f64().unwrap_or(0.0) }
pub fn gi(v: &Value, p: &str) -> i64 { let x = gv(v, p); x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)).unwrap_or(0) }
pub fn gb(v: &Value, p: &str) -> bool { gv(v, p).as_bool().unwrap_or(false) }
pub fn set(v: &mut Value, p: &str, val: Value) { if let Some(x) = v.pointer_mut(p) { *x = val; } }

/// флаги вида "A | B" в строке
pub fn has_flag(s: &str, f: &str) -> bool { s.split('|').any(|x| x.trim() == f) }
pub fn with_flag(s: &str, f: &str, on: bool) -> String {
    let mut cur: Vec<String> = s.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty() && x != f).collect();
    if on { cur.push(f.to_string()); }
    cur.join(" | ")
}

pub const RED: Color32 = Color32::from_rgb(200, 40, 30);

pub fn lbl(ui: &mut Ui, t: &str) { ui.label(t); }

/// кнопка с выпуклой 2-пиксельной фаской как в оригинальных окнах
pub fn button(ui: &mut Ui, label: &str) -> egui::Response { button_sz(ui, None, true, label) }
pub fn button_en(ui: &mut Ui, enabled: bool, label: &str) -> egui::Response { button_sz(ui, None, enabled, label) }
pub fn button_sz(ui: &mut Ui, size: Option<[f32; 2]>, enabled: bool, label: &str) -> egui::Response {
    let mut b = egui::Button::new(label);
    if let Some(sz) = size { b = b.min_size(egui::vec2(sz[0], sz[1])); }
    let r = ui.add_enabled(enabled, b);
    bevel(ui.painter(), r.rect, !(enabled && r.is_pointer_button_down_on()), ui.visuals().dark_mode);
    r
}

/// поле ввода CS: утопленная фаска вместо рамки egui (без двойной рамки), текст не заходит под фаску
pub fn sunken(ui: &mut Ui, te: TextEdit) -> egui::Response {
    let r = ui.scope(|ui| {
        let vs = ui.visuals_mut();
        for wv in [&mut vs.widgets.noninteractive, &mut vs.widgets.inactive, &mut vs.widgets.hovered, &mut vs.widgets.active, &mut vs.widgets.open] {
            wv.bg_stroke = egui::Stroke::NONE;
            wv.expansion = 0.0;
        }
        vs.selection.stroke = egui::Stroke::NONE;
        ui.add(te.margin(egui::Margin::symmetric(5, 2)))
    }).inner;
    // TextEdit отдаёт rect без полей: фаска идёт по внешней рамке, текст остаётся внутри неё
    bevel(ui.painter(), r.rect.expand2(egui::vec2(5.0, 2.0)), false, ui.visuals().dark_mode);
    r
}

/// однострочное поле с утопленной фаской, текст по центру по вертикали
pub fn edit(ui: &mut Ui, s: &mut String, width: f32) -> egui::Response {
    sunken(ui, TextEdit::singleline(s).desired_width(width).vertical_align(egui::Align::Center).min_size(egui::vec2(0.0, ui.spacing().interact_size.y)))
}

/// текстовое поле: строка по пути p
pub fn text(ui: &mut Ui, v: &mut Value, p: &str, w: f32) -> bool {
    let Some(Value::String(s)) = v.pointer_mut(p) else { return false };
    sunken(ui, TextEdit::singleline(s).desired_width(w).vertical_align(egui::Align::Center).min_size(egui::vec2(0.0, ui.spacing().interact_size.y))).changed()
}

/// текстовое поле с ограничением длины (ID и имена Morrowind <= 31 символ): при превышении красная подсказка
pub fn text_lim(ui: &mut Ui, v: &mut Value, p: &str, w: f32, lim: usize) -> bool {
    let Some(Value::String(s)) = v.pointer_mut(p) else { return false };
    let n = s.chars().count();
    let mut te = TextEdit::singleline(s).desired_width(w).vertical_align(egui::Align::Center).min_size(egui::vec2(0.0, ui.spacing().interact_size.y));
    if n > lim { te = te.text_color(RED); }
    let r = sunken(ui, te);
    // в формах на сетке CS счётчик рисует сама форма слева от подписи; в обычных окнах он стоит сразу за полем
    if n > lim { ui.label(RichText::new(format!("{n}/{lim}")).color(RED).small()); }
    r.changed()
}

/// длина строки по пути p в символах
pub fn len_at(v: &Value, p: &str) -> usize { gs(v, p).chars().count() }

pub fn multiline(ui: &mut Ui, v: &mut Value, p: &str, w: f32, rows: usize) -> bool {
    let Some(Value::String(s)) = v.pointer_mut(p) else { return false };
    ui.add(TextEdit::multiline(s).desired_width(w).desired_rows(rows)).changed()
}

fn fmt_num(n: &Number) -> String {
    if n.is_f64() {
        let f = n.as_f64().unwrap() as f32;
        // как в CS: два знака после запятой, если число не длиннее
        let s = format!("{f:.2}");
        if s.parse::<f32>().map(|x| x == f).unwrap_or(false) { s } else { format!("{f}") }
    } else { n.to_string() }
}

/// число: целое остаётся целым, дробное — дробным
pub fn num(ui: &mut Ui, v: &mut Value, p: &str, w: f32) -> bool {
    let Some(Value::Number(n)) = v.pointer_mut(p) else { return false };
    let id = ui.id().with(("num", p));
    let focused = ui.memory(|m| m.focused()).is_some_and(|f| f == id);
    let mut buf: String = if focused { ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| fmt_num(n)) } else { fmt_num(n) };
    let r = sunken(ui, TextEdit::singleline(&mut buf).id(id).desired_width(w).vertical_align(egui::Align::Center).min_size(egui::vec2(0.0, ui.spacing().interact_size.y)));
    let mut ch = false;
    if r.changed() {
        let t = buf.trim().replace(',', ".");
        if n.is_f64() {
            if let Ok(f) = t.parse::<f64>() { if let Some(x) = Number::from_f64(f as f32 as f64) { *n = x; ch = true; } }
        } else if let Ok(i) = t.parse::<i64>() { *n = Number::from(i); ch = true; }
        else if let Ok(f) = t.parse::<f64>() { *n = Number::from(f as i64); ch = true; }
    }
    if r.has_focus() { ui.data_mut(|d| d.insert_temp(id, buf)); }
    ch
}

/// дробное число с заданным числом знаков (координаты и углы в форме объекта)
pub fn numd(ui: &mut Ui, v: &mut Value, p: &str, w: f32, dec: usize) -> bool {
    let Some(Value::Number(n)) = v.pointer_mut(p) else { return false };
    let id = ui.id().with(("numd", p));
    let focused = ui.memory(|m| m.focused()).is_some_and(|f| f == id);
    let cur = n.as_f64().unwrap_or(0.0);
    let mut buf: String = if focused { ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| format!("{cur:.dec$}")) } else { format!("{cur:.dec$}") };
    let r = sunken(ui, TextEdit::singleline(&mut buf).id(id).desired_width(w).horizontal_align(egui::Align::RIGHT).vertical_align(egui::Align::Center).min_size(egui::vec2(0.0, ui.spacing().interact_size.y)));
    let mut ch = false;
    if r.changed() {
        if let Ok(f) = buf.trim().replace(',', ".").parse::<f64>() { if let Some(x) = Number::from_f64(f) { *n = x; ch = true; } }
    }
    if r.has_focus() { ui.data_mut(|d| d.insert_temp(id, buf)); }
    ch
}

pub fn check(ui: &mut Ui, v: &mut Value, p: &str, label: &str) -> bool {
    let Some(Value::Bool(b)) = v.pointer_mut(p) else { return false };
    cbox(ui, b, label).changed()
}

/// флажок с утопленной 2-пиксельной рамкой ячейки, как в оригинале
pub fn cbox(ui: &mut Ui, b: &mut bool, label: &str) -> egui::Response {
    let r = ui.checkbox(b, label);
    let (_, bx) = ui.spacing().icon_rectangles(r.rect);
    bevel(ui.painter(), bx, false, ui.visuals().dark_mode);
    r
}

/// флажок внутри строки флагов "A | B" по пути p
pub fn flag(ui: &mut Ui, v: &mut Value, p: &str, name: &str, label: &str) -> bool {
    let cur = gs(v, p);
    let mut on = has_flag(&cur, name);
    let r = cbox(ui, &mut on, label);
    if r.changed() { set(v, p, Value::String(with_flag(&cur, name, on))); return true; }
    false
}

/// то же, но с инвертированной логикой (например, Playable = не NOT_PLAYABLE)
pub fn flag_inv(ui: &mut Ui, v: &mut Value, p: &str, name: &str, label: &str) -> bool {
    let cur = gs(v, p);
    let mut on = !has_flag(&cur, name);
    let r = cbox(ui, &mut on, label);
    if r.changed() { set(v, p, Value::String(with_flag(&cur, name, !on))); return true; }
    false
}

/// true только в первом кадре после открытия списка (чтобы прокрутить к выбранному элементу)
pub fn first_open(ui: &mut Ui, key: egui::Id) -> bool {
    let k = key.with("opened");
    let seen = ui.data(|d| d.get_temp::<bool>(k)).unwrap_or(false);
    if !seen { ui.data_mut(|d| d.insert_temp(k, true)); }
    !seen
}


/// 2-пиксельная фаска как в оригинальных диалогах Windows: утопленная (поля ввода) или выпуклая (кнопки)
pub fn bevel(p: &egui::Painter, rc: egui::Rect, raised: bool, dark: bool) {
    let g = |v: u8| egui::Color32::from_gray(v);
    let (o_hi, i_hi, o_lo, i_lo) = if dark { (g(110), g(80), g(10), g(30)) } else { (egui::Color32::WHITE, g(227), g(105), g(160)) };
    let (o_tl, i_tl, o_br, i_br) = if raised { (o_hi, i_hi, o_lo, i_lo) } else { (o_lo, i_lo, o_hi, i_hi) };
    let ring = |r: egui::Rect, tl: egui::Color32, br: egui::Color32| {
        let r = r.shrink(0.5);
        p.line_segment([r.left_bottom(), r.left_top()], egui::Stroke::new(1.0, tl));
        p.line_segment([r.left_top(), r.right_top()], egui::Stroke::new(1.0, tl));
        p.line_segment([r.right_top(), r.right_bottom()], egui::Stroke::new(1.0, br));
        p.line_segment([r.right_bottom(), r.left_bottom()], egui::Stroke::new(1.0, br));
    };
    ring(rc, o_tl, o_br);
    ring(rc.shrink(1.0), i_tl, i_br);
}

/// «лицо» выпадающего списка как в оригинале: утопленное поле с текстом и отдельная выпуклая кнопка со стрелкой
pub fn combo_face(ui: &mut Ui, w: f32, text: &str) -> egui::Response {
    let h = ui.spacing().interact_size.y;
    let aw = (h * 0.85).clamp(14.0, 22.0);
    let (rc, resp) = ui.allocate_exact_size(egui::vec2(w.max(aw + 10.0), h), egui::Sense::click());
    let enabled = ui.is_enabled();
    let dark = ui.visuals().dark_mode;
    let fld = egui::Rect::from_min_max(rc.min, egui::pos2(rc.max.x - aw - 1.0, rc.max.y));
    let btn = egui::Rect::from_min_max(egui::pos2(rc.max.x - aw, rc.min.y), rc.max);
    let vis = ui.style().interact(&resp).clone();
    let p = ui.painter();
    p.rect_filled(fld, 0.0, if enabled { ui.visuals().extreme_bg_color } else { ui.visuals().faint_bg_color });
    bevel(p, fld, false, dark);
    let col = if enabled { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    let mut font = egui::TextStyle::Body.resolve(ui.style());
    let width = p.layout_no_wrap(text.to_owned(), font.clone(), col).size().x;
    let text_width = (fld.width() - 10.0).max(1.0);
    if width > text_width { font.size *= (text_width / width).max(0.75); }
    p.with_clip_rect(fld.shrink2(egui::vec2(3.0, 0.0))).text(
        egui::pos2(fld.min.x + 5.0, fld.center().y), egui::Align2::LEFT_CENTER, text, font, col);
    let resp = if width > text_width && enabled { resp.on_hover_text(text) } else { resp };
    p.rect_filled(btn, 0.0, if dark { vis.weak_bg_fill } else { egui::Color32::from_gray(225) });
    bevel(p, btn, enabled && !(resp.is_pointer_button_down_on()), dark);
    let c = btn.center() + if enabled && resp.is_pointer_button_down_on() { egui::vec2(1.0, 1.0) } else { egui::Vec2::ZERO };
    let ac = if enabled { if dark { egui::Color32::WHITE } else { egui::Color32::BLACK } } else { egui::Color32::from_gray(160) };
    p.add(egui::Shape::convex_polygon(vec![c + egui::vec2(-4.0, -1.5), c + egui::vec2(4.0, -1.5), c + egui::vec2(0.0, 2.5)], ac, egui::Stroke::NONE));
    resp
}

/// выпадающий список с произвольным содержимым в оригинальном «лице» (поле + кнопка со стрелкой)
pub fn combo_ui(ui: &mut Ui, salt: impl std::hash::Hash, w: f32, text: &str, add: impl FnOnce(&mut Ui)) {
    let key = ui.id().with(("cu", salt));
    let resp = combo_face(ui, w, text);
    if resp.clicked() { ui.memory_mut(|m| m.toggle_popup(key)); }
    egui::popup_below_widget(ui, key, &resp, PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(w);
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| add(ui));
    });
}

/// выпадающий список фиксированных значений: (значение в json, подпись)
pub fn choice(ui: &mut Ui, v: &mut Value, p: &str, opts: &[(&str, String)], w: f32) -> bool {
    let cur = gs(v, p);
    let shown = opts.iter().find(|(k, _)| *k == cur).map(|(_, l)| l.clone()).unwrap_or(cur.clone());
    let mut ch = false;
    let key = ui.id().with(("ch", p));
    let resp = combo_face(ui, w, &shown);
    let opened = resp.clicked() && ui.memory_mut(|m| {
        m.toggle_popup(key);
        m.is_popup_open(key)
    });
    egui::popup_below_widget(ui, key, &resp, PopupCloseBehavior::CloseOnClick, |ui| {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let longest = opts.iter().map(|(_, label)| {
            ui.painter().layout_no_wrap(label.clone(), font.clone(), ui.visuals().text_color()).size().x
        }).fold(0.0, f32::max);
        ui.set_width(w.max((longest + 30.0).min(360.0)));
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        let height = 320.0;
        let row_height = ui.text_style_height(&egui::TextStyle::Button).max(ui.spacing().interact_size.y);
        let stride = row_height + ui.spacing().item_spacing.y;
        let mut list = egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]);
        if opened {
            // Apply the offset before laying out rows. This works even when the popup
            // changes screen position on its second frame to fit near the window edge.
            let selected = opts.iter().position(|(k, _)| *k == cur).unwrap_or_default();
            let max_offset = (opts.len() as f32 * stride - height).max(0.0);
            let offset = (selected as f32 * stride - height / 2.0 + row_height / 2.0).clamp(0.0, max_offset);
            list = list.vertical_scroll_offset(offset);
        }
        egui::Frame::NONE.fill(ui.visuals().extreme_bg_color).show(ui, |ui| {
            list.show_rows(ui, row_height, opts.len(), |ui, rows| {
                for i in rows {
                    let (k, label) = &opts[i];
                    let r = ui.add_sized([ui.available_width(), row_height], egui::SelectableLabel::new(cur == *k, label));
                    let r = if label.is_empty() { r } else { r.on_hover_text(label) };
                    if r.clicked() && cur != *k { set(v, p, Value::String(k.to_string())); ch = true; }
                }
            });
        });
    });
    ch
}

pub fn choice_s(ui: &mut Ui, v: &mut Value, p: &str, opts: &[&str], w: f32) -> bool {
    let o: Vec<(&str, String)> = opts.iter().map(|s| (*s, s.to_string())).collect();
    choice(ui, v, p, &o, w)
}

/// числовое поле с выпадающим списком (индекс -> подпись), для навыков/атрибутов, заданных числами
pub fn choice_i(ui: &mut Ui, v: &mut Value, p: &str, opts: &[String], w: f32) -> bool {
    let cur = gi(v, p);
    let shown = opts.get(cur as usize).cloned().unwrap_or_else(|| cur.to_string());
    let mut ch = false;
    let key = ui.id().with(("chi", p));
    let resp = combo_face(ui, w, &shown);
    if resp.clicked() { ui.data_mut(|d| d.remove::<bool>(key.with("opened"))); ui.memory_mut(|m| m.toggle_popup(key)); }
    let mut ran = false;
    egui::popup_below_widget(ui, key, &resp, PopupCloseBehavior::CloseOnClick, |ui| {
        ran = true;
        ui.set_min_width(w);
        let first = first_open(ui, key);
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (i, l) in opts.iter().enumerate() {
                let r = ui.selectable_label(cur == i as i64, l);
                if first && cur == i as i64 { r.scroll_to_me(Some(egui::Align::Center)); }
                if r.clicked() && cur != i as i64 { set(v, p, Value::from(i as i64)); ch = true; }
            }
        });
    });
    if !ran { ui.data_mut(|d| d.remove::<bool>(key.with("opened"))); }
    ch
}

/// поле ID объекта: значение выбирается только из списка записей (с фильтром внутри списка), вписать своё нельзя
pub fn id_combo(ui: &mut Ui, v: &mut Value, p: &str, opts: &[String], w: f32) -> bool {
    let Some(Value::String(s)) = v.pointer_mut(p) else { return false };
    id_select_s(ui, s, opts, w, p, true)
}

/// то же, но пустое значение не предлагается (раса, класс)
pub fn id_combo_req(ui: &mut Ui, v: &mut Value, p: &str, opts: &[String], w: f32) -> bool {
    let Some(Value::String(s)) = v.pointer_mut(p) else { return false };
    id_select_s(ui, s, opts, w, p, false)
}

/// поле выбора записи без ручного ввода: показывает текущее значение, по нажатию открывает список с фильтром
pub fn id_select_s(ui: &mut Ui, s: &mut String, opts: &[String], w: f32, salt: &str, allow_empty: bool) -> bool {
    let pid = ui.id().with(("ids", salt));
    let resp = combo_face(ui, w, s.as_str());
    if resp.clicked() { ui.data_mut(|d| d.remove::<bool>(pid.with("opened"))); ui.memory_mut(|m| m.toggle_popup(pid)); }
    id_popup(ui, pid, &resp, s, opts, w, allow_empty)
}

/// поле ввода с выпадающим списком: текст можно печатать (для фильтров); для значений записей используйте id_combo
pub fn id_combo_s(ui: &mut Ui, s: &mut String, opts: &[String], w: f32, salt: &str) -> bool {
    id_combo_input(ui, s, opts, w, salt, None)
}

pub fn id_combo_input(ui: &mut Ui, s: &mut String, opts: &[String], w: f32, salt: &str, invalid: Option<&str>) -> bool {
    let mut ch = false;
    let pid = ui.id().with(("idc", salt));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        let mut input = TextEdit::singleline(s).desired_width((w - 27.0).max(30.0)).vertical_align(egui::Align::Center).min_size(egui::vec2(0.0, ui.spacing().interact_size.y));
        if invalid.is_some() { input = input.text_color(RED); }
        let response = sunken(ui, input);
        if let Some(message) = invalid { response.clone().on_hover_text(message); }
        ch |= response.changed();
        let (brc, btn) = ui.allocate_exact_size(egui::vec2(16.0, ui.spacing().interact_size.y), egui::Sense::click());
        let vis = ui.style().interact(&btn).clone();
        ui.painter().rect_filled(brc, 0.0, if ui.visuals().dark_mode { vis.weak_bg_fill } else { egui::Color32::from_gray(225) });
        bevel(ui.painter(), brc, !btn.is_pointer_button_down_on(), ui.visuals().dark_mode);
        let c = brc.center();
        ui.painter().add(egui::Shape::convex_polygon(vec![c + egui::vec2(-3.5, -1.5), c + egui::vec2(3.5, -1.5), c + egui::vec2(0.0, 2.5)], vis.fg_stroke.color, egui::Stroke::NONE));
        if btn.clicked() { ui.data_mut(|d| d.remove::<bool>(pid.with("opened"))); ui.memory_mut(|m| m.toggle_popup(pid)); }
        // список раскрывается под всем полем и шириной с него, как список функций в условиях реплик
        ch |= id_popup(ui, pid, &response.union(btn.clone()), s, opts, w, true);
    });
    ch
}

/// выпадающий список записей с фильтром, открывается под виджетом anchor
pub fn id_popup(ui: &mut Ui, pid: egui::Id, anchor: &egui::Response, s: &mut String, opts: &[String], w: f32, allow_empty: bool) -> bool {
    let mut ch = false;
        egui::popup_below_widget(ui, pid, anchor, PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_min_width(w.max(240.0));
            let fid = pid.with("f");
            let mut flt: String = ui.data(|d| d.get_temp(fid)).unwrap_or_default();
            let r = ui.add(TextEdit::singleline(&mut flt).hint_text((if super::i18n::is_ru() { "фильтр" } else { "filter" })).desired_width(f32::INFINITY));
            if !r.has_focus() && flt.is_empty() { r.request_focus(); }
            let l = flt.to_lowercase();
            let shown: Vec<&String> = opts.iter().filter(|o| l.is_empty() || o.to_lowercase().contains(&l)).collect();
            ui.data_mut(|d| d.insert_temp(fid, flt));
            let mut pick: Option<String> = None;
            let first = first_open(ui, pid);
            let mut sa = egui::ScrollArea::vertical().max_height(300.0);
            if first && !s.is_empty() {
                if let Some(ix) = shown.iter().position(|o| **o == *s) { sa = sa.vertical_scroll_offset(((ix + allow_empty as usize) as f32 * 18.0 - 120.0).max(0.0)); }
            }
            let off = allow_empty as usize;
            sa.show_rows(ui, 18.0, shown.len() + off, |ui, range| {
                for i in range {
                    if allow_empty && i == 0 { if ui.selectable_label(s.is_empty(), RichText::new(tl("(empty)")).weak()).clicked() { pick = Some(String::new()); } }
                    else if let Some(o) = shown.get(i - off) { if ui.selectable_label(**o == *s, o.as_str()).clicked() { pick = Some((*o).clone()); } }
                }
            });
            if let Some(pk) = pick { *s = pk; ch = true; ui.memory_mut(|m| m.close_popup()); ui.data_mut(|d| d.remove::<String>(fid)); }
            if ui.input(|i| i.key_pressed(Key::Escape)) { ui.memory_mut(|m| m.close_popup()); }
        });
    ch
}

/// кнопка (как в оригинальном CS), по нажатию открывающая список записей; выбранное значение показывается в подсказке
pub fn id_button(ui: &mut Ui, v: &mut Value, p: &str, opts: &[String], label: &str, w: f32, h: f32) -> bool {
    let Some(Value::String(s)) = v.pointer_mut(p) else { return false };
    let pid = ui.id().with(("idb", p));
    let r = ui.add(egui::Button::new(label).min_size(egui::vec2(w, h)));
    let r = if s.is_empty() { r } else { r.on_hover_text(s.as_str()) };
    if r.clicked() { ui.data_mut(|d| d.remove::<bool>(pid.with("opened"))); ui.memory_mut(|m| m.toggle_popup(pid)); }
    id_popup(ui, pid, &r, s, opts, w, true)
}

pub fn group<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let r = ui.group(|ui| {
        if !title.is_empty() { ui.label(RichText::new(title).strong()); }
        add(ui)
    });
    r.inner
}

/// пара кнопок Save / Cancel внизу диалога: (save, cancel)
pub fn save_cancel(ui: &mut Ui, save_label: &str) -> (bool, bool) {
    let mut s = false;
    let mut c = false;
    ui.horizontal(|ui| {
        if ui.add_sized([80.0, 24.0], egui::Button::new(save_label)).clicked() { s = true; }
        if ui.add_sized([80.0, 24.0], egui::Button::new(tl("Cancel"))).clicked() { c = true; }
    });
    (s, c)
}

/// масштабирует шрифты и отступы формы целиком (форма без привязки к сетке CS уменьшается и растёт вместе с окном)
pub fn scale_ui(ui: &mut Ui, k: f32) {
    let st = ui.style_mut();
    for (_, f) in st.text_styles.iter_mut() { f.size = (f.size * k).max(6.0); }
    st.spacing.item_spacing *= k;
    st.spacing.interact_size *= k;
    st.spacing.button_padding *= k;
    st.spacing.icon_width *= k;
    st.spacing.icon_spacing *= k;
    st.spacing.indent *= k;
}

/// кнопка мини-формы: объёмная, как на формах CS (минимальная высота как у кнопок форм)
pub fn mbtn(ui: &mut Ui, label: &str) -> egui::Response { button_sz(ui, Some([90.0, 28.0]), true, label) }
pub fn mbtn_en(ui: &mut Ui, enabled: bool, label: &str) -> egui::Response { button_sz(ui, Some([90.0, 28.0]), enabled, label) }


#[cfg(test)]
mod choice_tests {
    use super::*;

    #[test]
    fn reopening_a_lower_dropdown_centres_its_selected_row() {
        let ctx = egui::Context::default();
        let opts: Vec<_> = (0..143).map(|i| (format!("ID{i}"), format!("Effect {i}"))).collect();
        let opts: Vec<_> = opts.iter().map(|(id, label)| (id.as_str(), label.clone())).collect();
        let size = egui::vec2(850.0, 670.0);
        let mut data = serde_json::json!({"first":"ID22", "last":"ID131"});
        let mut draw = |events| ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events, ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_space(60.0);
                choice(ui, &mut data, "/first", &opts, 144.0);
                ui.add_space(444.0);
                choice(ui, &mut data, "/last", &opts, 144.0);
            });
        });
        let click = |x, y| {
            let pos = egui::pos2(x, y);
            let button = |pressed| egui::Event::PointerButton {
                pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
            };
            vec![egui::Event::PointerMoved(pos), button(true), button(false)]
        };
        let _ = draw(vec![]);
        for y in [76.0, 541.0, 76.0, 541.0] {
            let _ = draw(click(140.0, y));
            let out = draw(vec![]);
            let expect = if y < 100.0 { "Effect 22" } else { "Effect 131" };
            let visible = out.shapes.iter().filter(|s| match &s.shape {
                egui::Shape::Text(t) => t.galley.text() == expect && s.clip_rect.contains(t.pos),
                _ => false,
            }).count();
            assert!(visible >= 2, "{expect} should appear in both the field and the open list, got {visible}");
            let _ = draw(click(830.0, 640.0));
        }
    }
}

/// два быстрых щелчка в разных местах строки — не двойной щелчок (правка vendor/egui: иначе выделялось слово
/// и курсор не вставал между буквами)
#[cfg(test)]
#[test]
fn quick_clicks_in_different_places_are_not_a_double_click() {
    use eframe::egui::{self, Event, PointerButton, Pos2, RawInput};
    let ctx = egui::Context::default();
    let mut doubles = vec![];
    let mut t = 0.0;
    for x in [100.0, 160.0, 161.0] {
        for pressed in [true, false] {
            t += 0.05;
            let pos = Pos2::new(x, 50.0);
            let input = RawInput { time: Some(t), events: vec![Event::PointerMoved(pos), Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }], ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                if !pressed { doubles.push(ctx.input(|i| i.pointer.button_double_clicked(PointerButton::Primary))); }
            });
        }
    }
    assert_eq!(doubles, [false, false, true]);
}
