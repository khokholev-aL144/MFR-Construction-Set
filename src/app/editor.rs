//! универсальный редактор записи: рисует любой json-узел и возвращает true, если что-то изменили
use eframe::egui::{self, Color32, DragValue, RichText, TextEdit, Ui};
use serde_json::{Number, Value};
use std::collections::HashMap;

pub type Vocab = HashMap<String, Vec<String>>;

pub fn pretty_key(k: &str) -> String { k.replace('_', " ") }

fn is_flags_key(k: &str) -> bool { k.ends_with("flags") || k == "services" || k == "spell_type" }

const LONG_TEXT: &[&str] = &["text", "script_text", "description", "texts"];

/// readonly-поля (бинарные части скриптов и т.п.)
fn readonly_key(rec_type: &str, k: &str) -> bool {
    k == "type" || rec_type == "Script" && matches!(k, "bytecode" | "variables" | "header" | "text")
}

pub fn value_ui(ui: &mut Ui, v: &mut Value, path: &str, rec_type: &str, vocab: &Vocab, depth: usize) -> bool {
    let mut ch = false;
    match v {
        Value::Object(map) => {
            let keys: Vec<String> = map.keys().cloned().collect();
            egui::Grid::new(format!("g_{path}")).num_columns(2).spacing([10.0, 4.0]).striped(true).show(ui, |ui| {
                for k in keys {
                    let p = format!("{path}.{k}");
                    let child = map.get_mut(&k).unwrap();
                    let simple = !matches!(child, Value::Object(_)) && !(matches!(child, Value::Array(a) if a.iter().any(|x| x.is_object() || x.is_array())));
                    if simple || depth > 0 {
                        ui.label(pretty_key(&k));
                        ui.vertical(|ui| { ch |= field_ui(ui, child, &p, &k, rec_type, vocab, depth); });
                        ui.end_row();
                    } else {
                        ui.label(RichText::new(pretty_key(&k)).strong());
                        ui.label("");
                        ui.end_row();
                        ui.label("");
                        ui.vertical(|ui| { ch |= field_ui(ui, child, &p, &k, rec_type, vocab, depth); });
                        ui.end_row();
                    }
                }
            });
        }
        _ => ch |= field_ui(ui, v, path, "", rec_type, vocab, depth),
    }
    ch
}

fn num_ui(ui: &mut Ui, n: &mut Number, id: &str) -> bool {
    if n.is_f64() {
        let mut f = n.as_f64().unwrap();
        let before = f;
        ui.add(DragValue::new(&mut f).speed(0.05).max_decimals(7)).on_hover_cursor(egui::CursorIcon::Text);
        if f != before { if let Some(x) = Number::from_f64(f) { *n = x; return true; } }
        false
    } else if let Some(i) = n.as_i64() {
        let mut x = i;
        ui.add(DragValue::new(&mut x).speed(1.0)).on_hover_cursor(egui::CursorIcon::Text);
        let _ = id;
        if x != i { *n = Number::from(x); return true; }
        false
    } else {
        ui.label(n.to_string());
        false
    }
}

fn field_ui(ui: &mut Ui, v: &mut Value, path: &str, key: &str, rec_type: &str, vocab: &Vocab, depth: usize) -> bool {
    let mut ch = false;
    let ro = readonly_key(rec_type, key);
    match v {
        Value::Bool(b) => { ch |= ui.add_enabled(!ro, egui::Checkbox::without_text(b)).changed(); }
        Value::Number(n) => { ui.add_enabled_ui(!ro, |ui| { ch |= num_ui(ui, n, path); }); }
        Value::Null => { ui.label("—"); }
        Value::String(s) => {
            if ro {
                let shown: String = s.chars().take(300).collect();
                ui.label(RichText::new(format!("{shown}{}", if s.chars().count() > 300 { "…" } else { "" })).monospace().weak());
            } else if LONG_TEXT.contains(&key) || s.contains('\n') || s.len() > 90 {
                ch |= ui.add(TextEdit::multiline(s).desired_width(f32::INFINITY).desired_rows(if LONG_TEXT.contains(&key) { 6 } else { 2 }).code_editor()).changed();
            } else if is_flags_key(key) && vocab.contains_key(&format!("{rec_type}{}", norm(path))) {
                ch |= flags_ui(ui, s, &vocab[&format!("{rec_type}{}", norm(path))]);
            } else {
                let vk = format!("{rec_type}{}", norm(path));
                ui.horizontal(|ui| {
                    ch |= ui.add(TextEdit::singleline(s).desired_width(260.0)).changed();
                    if let Some(opts) = vocab.get(&vk) {
                        ui.menu_button("…", |ui| {
                            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                                for o in opts { if ui.button(o).clicked() { *s = o.clone(); ch = true; ui.close_menu(); } }
                            });
                        });
                    }
                });
                if key == "id" && s.chars().count() > 31 { ui.colored_label(Color32::from_rgb(220, 80, 60), (if super::i18n::is_ru() { format!("длиннее 31 символа ({})", s.chars().count()) } else { format!("longer than 31 characters ({})", s.chars().count()) })); }
            }
        }
        Value::Array(a) => {
            let nums = a.iter().all(|x| x.is_number());
            if nums && a.len() <= 4 {
                ui.horizontal(|ui| { for (i, x) in a.iter_mut().enumerate() { if let Value::Number(n) = x { ui.add_enabled_ui(!ro, |ui| { ch |= num_ui(ui, n, &format!("{path}{i}")); }); } } });
            } else if a.iter().all(|x| matches!(x, Value::Array(t) if t.len() == 2 && t[0].is_number() && t[1].is_string())) {
                ch |= pairs_ui(ui, a, path, rec_type, vocab);
            } else if ro {
                ui.label(RichText::new((if super::i18n::is_ru() { format!("[{} элементов]", a.len()) } else { format!("[{} elements]", a.len()) })).weak());
            } else {
                ch |= list_ui(ui, a, path, rec_type, vocab, depth);
            }
        }
        Value::Object(_) => {
            egui::CollapsingHeader::new(RichText::new(pretty_key(if key.is_empty() { "…" } else { key })).strong()).id_salt(format!("c_{path}")).default_open(depth < 1).show(ui, |ui| {
                ch |= value_ui(ui, v, path, rec_type, vocab, depth + 1);
            });
        }
    }
    ch
}

fn flags_ui(ui: &mut Ui, s: &mut String, all: &[String]) -> bool {
    let mut cur: Vec<String> = s.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    let mut ch = false;
    ui.horizontal_wrapped(|ui| {
        let mut shown: Vec<String> = all.to_vec();
        for c in &cur { if !shown.contains(c) { shown.push(c.clone()); } }
        for f in shown {
            let mut on = cur.contains(&f);
            if ui.checkbox(&mut on, &f).changed() {
                ch = true;
                if on { cur.push(f.clone()); } else { cur.retain(|x| x != &f); }
            }
        }
    });
    if ch { *s = cur.join(" | "); }
    ch
}

fn pairs_ui(ui: &mut Ui, a: &mut Vec<Value>, path: &str, rec_type: &str, vocab: &Vocab) -> bool {
    let _ = (rec_type, vocab);
    let mut ch = false;
    let mut del: Option<usize> = None;
    egui::Grid::new(format!("p_{path}")).num_columns(3).striped(true).show(ui, |ui| {
        for (i, row) in a.iter_mut().enumerate() {
            if let Value::Array(t) = row {
                if let Value::Number(n) = &mut t[0] { ch |= num_ui(ui, n, &format!("{path}{i}")); }
                if let Value::String(s) = &mut t[1] { ch |= ui.add(TextEdit::singleline(s).desired_width(280.0)).changed(); }
                if ui.small_button("✖").on_hover_text((if super::i18n::is_ru() { "Удалить строку" } else { "Delete row" })).clicked() { del = Some(i); }
                ui.end_row();
            }
        }
    });
    if let Some(i) = del { a.remove(i); ch = true; }
    if ui.small_button((if super::i18n::is_ru() { "+ добавить" } else { "+ add" })).clicked() { a.push(serde_json::json!([1, ""])); ch = true; }
    ch
}

fn summary(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            for k in ["id", "type", "name", "cell"] { if let Some(Value::String(s)) = m.get(k) { return s.clone(); } }
            m.iter().take(2).map(|(k, v)| format!("{k}={}", short(v))).collect::<Vec<_>>().join(", ")
        }
        _ => short(v),
    }
}
fn short(v: &Value) -> String { let s = match v { Value::String(s) => s.clone(), o => o.to_string() }; s.chars().take(40).collect() }

fn list_ui(ui: &mut Ui, a: &mut Vec<Value>, path: &str, rec_type: &str, vocab: &Vocab, depth: usize) -> bool {
    let mut ch = false;
    let mut del: Option<usize> = None;
    let mut dup: Option<usize> = None;
    ui.label(RichText::new((if super::i18n::is_ru() { format!("{} элементов", a.len()) } else { format!("{} elements", a.len()) })).weak());
    let n = a.len();
    for (i, item) in a.iter_mut().enumerate() {
        if n > 400 && i >= 400 { ui.label((if super::i18n::is_ru() { format!("… ещё {} (покажи в таблице ячейки)", n - 400) } else { format!("… {} more (see them in the cell table)", n - 400) })); break; }
        let title = format!("{i}: {}", summary(item));
        egui::CollapsingHeader::new(title).id_salt(format!("l_{path}_{i}")).show(ui, |ui| {
            ch |= field_ui(ui, item, &format!("{path}[{i}]"), "", rec_type, vocab, depth + 1);
            ui.horizontal(|ui| {
                if ui.small_button((if super::i18n::is_ru() { "дублировать" } else { "duplicate" })).clicked() { dup = Some(i); }
                if ui.small_button((if super::i18n::is_ru() { "✖ удалить" } else { "✖ delete" })).clicked() { del = Some(i); }
            });
        });
    }
    if let Some(i) = dup { let c = a[i].clone(); a.insert(i + 1, c); ch = true; }
    if let Some(i) = del { a.remove(i); ch = true; }
    if let Some(first) = a.first().cloned() {
        if ui.small_button((if super::i18n::is_ru() { "+ добавить копию первого" } else { "+ add a copy of the first" })).clicked() { a.push(first); ch = true; }
    }
    ch
}

/// словарь допустимых значений по образцу записей типа
pub fn collect_vocab(values: &[Value], rec_type: &str, out: &mut Vocab) {
    fn walk(v: &Value, path: String, rec_type: &str, seen: &mut HashMap<String, std::collections::BTreeSet<String>>, cnt: &mut HashMap<String, usize>) {
        match v {
            Value::Object(m) => for (k, c) in m { walk(c, format!("{path}.{k}"), rec_type, seen, cnt); },
            Value::Array(a) => for (i, c) in a.iter().enumerate() { if i < 30 { walk(c, path.clone(), rec_type, seen, cnt); } },
            Value::String(s) => {
                let key = format!("{rec_type}{path}");
                *cnt.entry(key.clone()).or_default() += 1;
                let e = seen.entry(key.clone()).or_default();
                if path.ends_with("flags") || path.ends_with("services") {
                    for t in s.split('|') { let t = t.trim(); if !t.is_empty() { e.insert(t.to_string()); } }
                } else if e.len() <= 80 && s.len() < 60 && !s.is_empty() { e.insert(s.clone()); }
            }
            _ => {}
        }
    }
    let mut seen = HashMap::new();
    let mut cnt = HashMap::new();
    for v in values { walk(v, String::new(), rec_type, &mut seen, &mut cnt); }
    for (k, set) in seen {
        let n = cnt.get(&k).copied().unwrap_or(0);
        let flagsy = k.ends_with("flags") || k.ends_with("services");
        let name_like = k.ends_with(".script") || k.ends_with(".enchanting") || k.ends_with(".region") || k.ends_with(".cell") || k.ends_with(".sound") || k.ends_with(".owner") || k.ends_with(".id") || k.ends_with(".name") || k.ends_with(".mesh") || k.ends_with(".icon") || k.ends_with(".text");
        if name_like { continue; }
        if flagsy || (set.len() <= 60 && n >= 5 && set.len() * 3 <= n.max(3)) {
            out.insert(k, set.into_iter().collect());
        }
    }
}

pub fn norm(path: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for c in path.chars() {
        if c == '[' { skip = true; continue; }
        if c == ']' { skip = false; continue; }
        if !skip { out.push(c); }
    }
    out
}
