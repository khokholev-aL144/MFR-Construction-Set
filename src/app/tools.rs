//! проверки, поиск, сравнение
use mfrcs::core::*;
use serde_json::Value;
use std::collections::HashMap;

pub struct Issue { pub file: usize, pub rec: usize, pub kind: &'static str, pub text: String }

pub fn subs_of<'a>(rec: &'a [u8]) -> Vec<(&'a [u8], &'a [u8])> {
    let mut out = vec![];
    let mut q = 16;
    while q + 8 <= rec.len() {
        let l = u32::from_le_bytes(rec[q + 4..q + 8].try_into().unwrap()) as usize;
        let e = (q + 8 + l).min(rec.len());
        out.push((&rec[q..q + 4], &rec[q + 8..e]));
        q += 8 + l;
    }
    out
}

fn cstr(enc: &'static encoding_rs::Encoding, b: &[u8]) -> String {
    let b = match b.iter().position(|&c| c == 0) { Some(p) => &b[..p], None => b };
    enc.decode_without_bom_handling(b).0.to_string()
}

/// проверки записей в выбранных файлах: длина ID, дубли ID между типами, «ё», битые ссылки в ячейках
#[cfg(test)]
pub fn run_checks(files: &[PluginFile], active_only: Option<usize>) -> Vec<Issue> {
    run_checks_with_progress(files, active_only, &mut || true).unwrap()
}

pub(super) fn run_checks_with_progress(files: &[PluginFile], active_only: Option<usize>, step: &mut impl FnMut() -> bool) -> Option<Vec<Issue>> {
    let mut out = vec![];
    // все известные ID объектов из всех файлов (для проверки ссылок)
    let mut known: std::collections::HashSet<String> = Default::default();
    let mut owner_type: HashMap<String, (String, usize)> = HashMap::new();
    let objectish: [&[u8; 4]; 26] = [b"STAT", b"DOOR", b"MISC", b"WEAP", b"CONT", b"CREA", b"LIGH", b"NPC_", b"ARMO", b"CLOT", b"REPA", b"ACTI", b"APPA", b"LOCK", b"PROB", b"INGR", b"BOOK", b"ALCH", b"LEVI", b"LEVC", b"SPEL", b"ENCH", b"SCPT", b"GLOB", b"BODY", b"SOUN"];
    for fl in files.iter() {
        for r in fl.recs.iter().skip(1) {
            if !step() { return None; }
            if r.hidden { continue; }
            if objectish.iter().any(|t| **t == r.tag) { known.insert(r.id.to_lowercase()); }
        }
    }
    let item_types: [&[u8; 4]; 19] = [b"STAT", b"DOOR", b"MISC", b"WEAP", b"CONT", b"CREA", b"LIGH", b"NPC_", b"ARMO", b"CLOT", b"REPA", b"ACTI", b"APPA", b"LOCK", b"PROB", b"INGR", b"BOOK", b"ALCH", b"SCPT"];
    for (file, f) in files.iter().enumerate() {
        if active_only.is_some_and(|active| active != file) { continue; }
        for (ri, r) in f.recs.iter().enumerate().skip(1) {
            if !step() { return None; }
            if r.hidden || r.deleted() { continue; }
            let st = r.tag_str();
            let l = r.id.chars().count();
            if l > 31 && !r.id.is_empty() && !matches!(&r.tag, b"INFO" | b"DIAL" | b"CELL" | b"PGRD" | b"LAND" | b"GMST" | b"MGEF" | b"SKIL" | b"SSCR") {
                out.push(Issue { file, rec: ri, kind: (if super::i18n::is_ru() { "Длина ID" } else { "ID length" }), text: (if super::i18n::is_ru() { format!("{st} «{}»: {l} символов (предел 31)", r.id) } else { format!("{st} «{}»: {l} characters (limit 31)", r.id) }) });
            }
            if r.name.chars().count() > 31 && !matches!(&r.tag, b"INFO" | b"BOOK" | b"CELL") && !r.name.is_empty() {
                out.push(Issue { file, rec: ri, kind: (if super::i18n::is_ru() { "Длина имени" } else { "Name length" }), text: (if super::i18n::is_ru() { format!("{st} «{}»: имя «{}» — {} символов (предел 31)", r.id, r.name, r.name.chars().count()) } else { format!("{st} «{}»: name «{}» is {} characters (limit 31)", r.id, r.name, r.name.chars().count()) }) });
            }
            if item_types.iter().any(|t| **t == r.tag) {
                let key = r.id.to_lowercase();
                if let Some((t0, _)) = owner_type.get(&key) {
                    if *t0 != st { out.push(Issue { file, rec: ri, kind: (if super::i18n::is_ru() { "Одинаковый ID" } else { "Duplicate ID" }), text: (if super::i18n::is_ru() { format!("«{}» есть и у {t0}, и у {st}", r.id) } else { format!("«{}» exists for both {t0} and {st}", r.id) }) }); }
                } else { owner_type.insert(key, (st.clone(), ri)); }
            }
            let raw = f.raw(ri);
            // «ё» в читаемых текстах
            for (t, d) in subs_of(raw) {
                if matches!(t, b"FNAM" | b"TEXT" | b"DESC") || (&r.tag == b"INFO" && t == b"NAME") {
                    let s = cstr(f.enc, d);
                    if s.contains('ё') || s.contains('Ё') {
                        out.push(Issue { file, rec: ri, kind: (if super::i18n::is_ru() { "Буква «ё»" } else { "Letter «ё»" }), text: (if super::i18n::is_ru() { format!("{st} «{}»: в тексте есть «ё» (игра её не покажет)", r.id) } else { format!("{st} «{}»: the text contains «ё» (the game cannot show it)", r.id) }) });
                        break;
                    }
                }
            }
            // ссылки ячейки на несуществующие объекты
            if &r.tag == b"CELL" {
                let mut bad: Vec<String> = vec![];
                let mut in_refs = false;
                for (t, d) in subs_of(raw) {
                    if t == b"FRMR" { in_refs = true; continue; }
                    if in_refs && t == b"NAME" {
                        let id = cstr(f.enc, d).to_lowercase();
                        if !known.contains(&id) && !bad.contains(&id) { bad.push(id); }
                    }
                }
                for b in bad.iter().take(20) {
                    out.push(Issue { file, rec: ri, kind: (if super::i18n::is_ru() { "Битая ссылка" } else { "Broken reference" }), text: (if super::i18n::is_ru() { format!("ячейка «{}{}»: объект «{b}» нигде не найден", r.id, if r.extra.is_empty() { String::new() } else { format!(" {}", r.extra) }) } else { format!("cell «{}{}»: object «{b}» is not found anywhere", r.id, if r.extra.is_empty() { String::new() } else { format!(" {}", r.extra) }) }) });
                }
            }
        }
    }
    Some(out)
}

pub struct Hit { pub file: usize, pub rec: usize, pub text: String }

/// шаблон поиска: обычный текст экранируется, поэтому всё идёт через один движок (регистр по Unicode, в том числе кириллица)
pub fn mk_re(needle: &str, case: bool, regex: bool) -> Result<regex::Regex, String> {
    let p = if regex { needle.to_string() } else { regex::escape(needle) };
    regex::RegexBuilder::new(&p).case_insensitive(!case).build().map_err(|e| e.to_string())
}

/// поиск по всем текстовым подзаписям (id, имена, тексты, скрипты)
pub fn search(files: &[PluginFile], re: &regex::Regex, scope_active: Option<usize>) -> Vec<Hit> {
    let mut out = vec![];
    for (fi, f) in files.iter().enumerate() {
        if let Some(a) = scope_active { if a != fi { continue; } }
        for (ri, r) in f.recs.iter().enumerate().skip(1) {
            if r.hidden { continue; }
            if let Some(text) = first_match(f, ri, re) { out.push(Hit { file: fi, rec: ri, text: format!("{} {} {text}", r.tag_str(), r.id) }); }
            if out.len() > 5000 { return out; }
        }
    }
    out
}

/// все записи файла с совпадением, без предела списка поиска: замена должна дойти до каждой
pub fn matching_recs(f: &PluginFile, re: &regex::Regex) -> Vec<usize> {
    f.recs.iter().enumerate().skip(1).filter(|(ri, r)| !r.hidden && first_match(f, *ri, re).is_some()).map(|(ri, _)| ri).collect()
}

fn first_match(f: &PluginFile, ri: usize, re: &regex::Regex) -> Option<String> {
    for (t, d) in subs_of(f.raw(ri)) {
        if matches!(t, b"FRMR" | b"DATA" | b"INTV" | b"NAM9" | b"XSCL" | b"HEDR" | b"AIDT" | b"NPDT" | b"CTDT" | b"SCHD" | b"SCDT" | b"SCVR" | b"VNAM" | b"WNAM") && t != b"SCHD" { continue; }
        if d.len() < 2 { continue; }
        let s = cstr(f.enc, d);
        if let Some(m) = re.find(&s) {
            let start = s[..m.start()].chars().count().saturating_sub(20);
            let snip: String = s.chars().skip(start).take(80 + s[m.start()..m.end()].chars().count()).collect::<String>().replace(['\r', '\n'], " ");
            return Some(format!("[{}]: …{snip}", String::from_utf8_lossy(t)));
        }
    }
    None
}

/// замена по шаблону: literal = текст замены берётся как есть, иначе работают $1, $name
pub fn replace_in(v: &mut Value, re: &regex::Regex, to: &str, literal: bool, keys_only: &[&str]) -> usize {
    fn rep(s: &str, re: &regex::Regex, to: &str, literal: bool) -> Option<String> {
        if !re.is_match(s) { return None; }
        let r = if literal { re.replace_all(s, regex::NoExpand(to)) } else { re.replace_all(s, to) };
        if r == s { None } else { Some(r.into_owned()) }
    }
    let mut n = 0;
    match v {
        Value::Object(m) => {
            for (k, c) in m.iter_mut() {
                if k == "type" { continue; }
                if let Value::String(s) = c {
                    if keys_only.is_empty() || keys_only.contains(&k.as_str()) { if let Some(x) = rep(s, re, to, literal) { *s = x; n += 1; } }
                } else { n += replace_in(c, re, to, literal, keys_only); }
            }
        }
        Value::Array(a) => for c in a.iter_mut() { if let Value::String(s) = c { if keys_only.is_empty() { if let Some(x) = rep(s, re, to, literal) { *s = x; n += 1; } } } else { n += replace_in(c, re, to, literal, keys_only); } },
        _ => {}
    }
    n
}

pub struct DiffRec { pub kind: &'static str, pub tag: String, pub id: String, pub a: Option<usize>, pub b: Option<usize> }

/// сравнение двух файлов по записям
pub fn compare(a: &PluginFile, b: &PluginFile) -> Vec<DiffRec> {
    let (ka, kb) = (keys_with_topic(a), keys_with_topic(b));
    let mut ma: HashMap<(String, String), usize> = HashMap::new();
    for (i, r) in a.recs.iter().enumerate().skip(1) { if !r.hidden { ma.insert(ka[i].clone(), i); } }
    let mut seen: std::collections::HashSet<(String, String)> = Default::default();
    let mut out = vec![];
    for (i, r) in b.recs.iter().enumerate().skip(1) {
        if r.hidden { continue; }
        let k = kb[i].clone();
        match ma.get(&k) {
            None => out.push(DiffRec { kind: (if super::i18n::is_ru() { "добавлена" } else { "added" }), tag: r.tag_str(), id: label(r), a: None, b: Some(i) }),
            Some(&ia) => { if a.raw(ia) != b.raw(i) { out.push(DiffRec { kind: (if super::i18n::is_ru() { "изменена" } else { "changed" }), tag: r.tag_str(), id: label(r), a: Some(ia), b: Some(i) }); } }
        }
        seen.insert(k);
    }
    for (k, &ia) in &ma { if !seen.contains(k) { out.push(DiffRec { kind: (if super::i18n::is_ru() { "удалена" } else { "deleted" }), tag: a.recs[ia].tag_str(), id: label(&a.recs[ia]), a: Some(ia), b: None }); } }
    out.sort_by(|x, y| (x.kind, &x.tag, &x.id).cmp(&(y.kind, &y.tag, &y.id)));
    out
}

/// ключи записей по номеру; ID реплики уникален только внутри темы, поэтому у INFO в ключ входит тема
fn keys_with_topic(f: &PluginFile) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = f.recs.iter().map(key_of).collect();
    let mut topic = String::new();
    for i in f.order() {
        let r = &f.recs[i];
        if &r.tag == b"DIAL" { topic = r.id.clone(); } else if &r.tag == b"INFO" { out[i].1 = format!("{topic}\u{0}{}", out[i].1); }
    }
    out
}

pub fn label(r: &Rec) -> String { if r.extra.is_empty() { r.id.clone() } else if r.id.is_empty() { r.extra.clone() } else { format!("{} ({})", r.id, r.extra) } }

pub fn json_diff(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    if out.len() > 300 { return; }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x { match y.get(k) { Some(w) => json_diff(v, w, &format!("{path}.{k}"), out), None => out.push((if super::i18n::is_ru() { format!("{path}.{k}: удалено") } else { format!("{path}.{k}: removed") })) } }
            for (k, w) in y { if !x.contains_key(k) { out.push((if super::i18n::is_ru() { format!("{path}.{k}: добавлено {}", sh(w)) } else { format!("{path}.{k}: added {}", sh(w)) })); } }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() { out.push((if super::i18n::is_ru() { format!("{path}: элементов {} -> {}", x.len(), y.len()) } else { format!("{path}: elements {} -> {}", x.len(), y.len()) })); }
            for (i, (v, w)) in x.iter().zip(y.iter()).enumerate() { json_diff(v, w, &format!("{path}[{i}]"), out); }
        }
        _ => if a != b { out.push(format!("{path}: {} -> {}", sh(a), sh(b))); },
    }
}
fn sh(v: &Value) -> String { let s = match v { Value::String(s) => format!("«{s}»"), o => o.to_string() }; s.chars().take(80).collect() }


/// мусор в плагине после пересохранения в TES CS
pub struct CleanItem { pub rec: usize, pub cat: usize, pub text: String }
pub struct CleanWin { pub items: Vec<CleanItem>, pub on: [bool; 6], pub scanned: bool, pub msg: String }
impl CleanWin { pub fn new() -> CleanWin { CleanWin { items: vec![], on: [true, true, true, true, true, false], scanned: false, msg: String::new() } } }
pub const CLEAN_CATS: [&str; 6] = ["Record identical to the master's", "GMST equal to the master's value", "Deleted record that has no master", "Constant spell (ability, curse, disease, blight) with Duration or Spell Cost not 0", "Line break without CR in text (dialogue result, response, book, script)", "Reference to a master object that is no longer in the master (gets a new plugin number)"];

/// поля текста, где TES CS разделяет строки CRLF
pub fn crlf_keys(tag: &[u8; 4]) -> &'static [&'static str] { match tag { b"INFO" => &["script_text", "text"], b"BOOK" | b"SCPT" => &["text"], _ => &[] } }

/// есть ли перевод строки без CR (голый LF)
pub fn has_bare_lf(b: &[u8]) -> bool { b.iter().enumerate().any(|(i, &c)| c == b'\n' && (i == 0 || b[i - 1] != b'\r')) }

/// голые LF в тексте записи → CRLF (игра склеивает такие строки результата реплики в одну)
pub fn crlf_fix(tag: &[u8; 4], v: &Value) -> Option<Value> {
    let mut n = v.clone();
    let mut ch = false;
    for k in crlf_keys(tag) {
        if let Some(Value::String(t)) = n.get_mut(*k) {
            if has_bare_lf(t.as_bytes()) { *t = t.replace("\r\n", "\n").replace('\n', "\r\n"); ch = true; }
        }
    }
    ch.then_some(n)
}

/// заклинание с постоянным эффектом (характеристика, проклятие, болезнь, мор): Duration и Spell Cost должны быть 0
pub fn spell_const_fix(v: &Value) -> Option<Value> {
    if !matches!(v.pointer("/data/spell_type").and_then(|x| x.as_str()), Some("Ability" | "Curse" | "Disease" | "Blight")) { return None; }
    let mut n = v.clone();
    let mut ch = false;
    if n.pointer("/data/cost").and_then(|x| x.as_i64()).unwrap_or(0) != 0 { n["data"]["cost"] = serde_json::json!(0); ch = true; }
    if let Some(a) = n.get_mut("effects").and_then(|x| x.as_array_mut()) { for e in a.iter_mut() { if e.get("duration").and_then(|x| x.as_i64()).unwrap_or(0) != 0 { e["duration"] = serde_json::json!(0); ch = true; } } }
    if ch { Some(n) } else { None }
}

pub fn find_junk(files: &[PluginFile], active: usize) -> Vec<CleanItem> {
    // версия записи в мастерах: побеждает последний загруженный файл
    let mut master: HashMap<(String, String), (usize, usize)> = HashMap::new();
    for (fi, f) in files.iter().enumerate() {
        if fi == active { continue; }
        let keys = keys_with_topic(f);
        for (ri, r) in f.recs.iter().enumerate().skip(1) { if !r.hidden { master.insert(keys[ri].clone(), (fi, ri)); } }
    }
    let a = &files[active];
    let a_keys = keys_with_topic(a);
    let mut out = vec![];
    let dangling = dangling_refs(files, active);
    for (ri, r) in a.recs.iter().enumerate().skip(1) {
        if r.hidden { continue; }
        // ячейки сравнивать нельзя: индексы мастеров в ссылках у плагина другие
        if &r.tag == b"CELL" { if let Some(l) = dangling.get(&ri) { out.push(CleanItem { rec: ri, cat: 5, text: format!("CELL {}: {}", label(r), l.iter().map(|(m, n)| format!("{}:{}", m, n)).collect::<Vec<_>>().join(", ")) }); } continue; }
        if !crlf_keys(&r.tag).is_empty() && !r.deleted() && has_bare_lf(a.raw(ri)) { if let Ok(v) = a.record_json(ri) { if crlf_fix(&r.tag, &v).is_some() { out.push(CleanItem { rec: ri, cat: 4, text: format!("{} {}", r.tag_str(), label(r)) }); continue; } } }
        if &r.tag == b"SPEL" && !r.deleted() { if let Ok(v) = a.record_json(ri) { if spell_const_fix(&v).is_some() { out.push(CleanItem { rec: ri, cat: 3, text: format!("{} {}", r.tag_str(), label(r)) }); continue; } } }
        match master.get(&a_keys[ri]) {
            None => { if r.deleted() { out.push(CleanItem { rec: ri, cat: 2, text: format!("{} {}", r.tag_str(), label(r)) }); } }
            Some(&(mf, mr)) => {
                let m = &files[mf];
                let same = if a.raw(ri) == m.raw(mr) { true } else {
                    match (a.record_json(ri), m.record_json(mr)) { (Ok(x), Ok(y)) => x == y, _ => false }
                };
                if same { out.push(CleanItem { rec: ri, cat: if &r.tag == b"GMST" { 1 } else { 0 }, text: format!("{} {}", r.tag_str(), label(r)) }); }
            }
        }
    }
    // заголовок темы, равный мастеру, нужен репликам под ним: без него они попали бы в соседнюю тему
    let junk: std::collections::HashSet<usize> = out.iter().filter(|i| i.cat == 0 || i.cat == 2).map(|i| i.rec).collect();
    let mut busy = std::collections::HashSet::new();
    let mut topic = None;
    for i in a.order() {
        match &a.recs[i].tag { b"DIAL" => topic = Some(i), b"INFO" => if !junk.contains(&i) { busy.extend(topic); }, _ => {} }
    }
    out.retain(|i| !busy.contains(&i.rec));
    out
}


/// мастера плагина по заголовку (MAST), в порядке номеров 1, 2, ...
pub fn plugin_masters(f: &PluginFile) -> Vec<String> {
    subs_of(f.raw(0)).into_iter().filter(|(t, _)| *t == b"MAST").map(|(_, d)| cstr(f.enc, d)).collect()
}

/// ссылки плагина на объекты мастера, которых в мастере уже нет (как «Moved reference not found in master file» в TES CS):
/// запись CELL активного файла -> список (номер мастера, номер объекта в мастере). Ссылки с MVRF (перенесенные) не трогаются
pub fn dangling_refs(files: &[PluginFile], active: usize) -> HashMap<usize, Vec<(u32, u32)>> {
    let a = &files[active];
    let masters = plugin_masters(a);
    let fidx: Vec<Option<usize>> = masters.iter().map(|m| files.iter().position(|f| f.name().to_lowercase() == m.to_lowercase())).collect();
    // номера собственных объектов мастера по ячейкам
    let mut have: HashMap<usize, HashMap<(String, String), std::collections::HashSet<u32>>> = HashMap::new();
    let mut out: HashMap<usize, Vec<(u32, u32)>> = HashMap::new();
    for (ri, r) in a.recs.iter().enumerate().skip(1) {
        if r.hidden || &r.tag != b"CELL" { continue; }
        let mut mv = false;
        let mut bad = vec![];
        for (t, d) in subs_of(a.raw(ri)) {
            if t == b"MVRF" { mv = true; continue; }
            if t != b"FRMR" || d.len() != 4 { continue; }
            let v = u32::from_le_bytes(d.try_into().unwrap());
            let skip = std::mem::take(&mut mv);
            let m = v >> 24;
            if m == 0 || skip { continue; }
            // мастер не загружен: проверить нельзя
            let Some(Some(mf)) = fidx.get(m as usize - 1).copied() else { continue };
            let cells = have.entry(mf).or_insert_with(|| {
                let f = &files[mf];
                let mut h: HashMap<(String, String), std::collections::HashSet<u32>> = HashMap::new();
                for (ci, c) in f.recs.iter().enumerate().skip(1) {
                    if c.hidden || &c.tag != b"CELL" { continue; }
                    let set = h.entry(key_of(c)).or_default();
                    for (t2, d2) in subs_of(f.raw(ci)) { if t2 == b"FRMR" && d2.len() == 4 { let x = u32::from_le_bytes(d2.try_into().unwrap()); if x >> 24 == 0 { set.insert(x); } } }
                }
                h
            });
            let low = v & 0xFFFFFF;
            // осторожно: считаем пропавшим, только если в мастере есть эта ячейка, а объекта с таким номером в ней нет
            // (мастер-заглушка без ячеек или ячейка, которой в мастере нет, ничего не дают)
            if cells.get(&key_of(r)).map_or(false, |s| !s.contains(&low)) { bad.push((m, low)); }
        }
        if !bad.is_empty() { out.insert(ri, bad); }
    }
    out
}
