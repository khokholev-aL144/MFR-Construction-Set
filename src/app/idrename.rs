//! Смена ID объекта: старый ID меняется на новый во всех записях, ячейках, репликах и скриптах.
//! Перед заменой окно показывает найденные места; вся замена - один шаг отмены, изменённые скрипты перекомпилируются
use super::dialogs::Lay;
use super::i18n::tl;
use super::r3edit::{rec_cell_key, CellKey, RefSrc};
use super::render::masters_of;
use super::rescleanup::tr;
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Ui};
use mfrcs::core::key_of;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// что на что меняется; `group` - вид ID: переименование NPC не трогает класс или фракцию с таким же именем
#[derive(Clone)]
pub struct Rename { group: Group, old: String, new: String }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Group { Object, Spell, Enchant, Sound, Script, Race, Class, Faction, Body, Region, Global, None }

fn group_of(tag: &[u8; 4]) -> Group {
    match tag {
        b"SPEL" => Group::Spell, b"ENCH" => Group::Enchant, b"SOUN" => Group::Sound, b"SCPT" => Group::Script,
        b"RACE" => Group::Race, b"CLAS" => Group::Class, b"FACT" => Group::Faction, b"BODY" => Group::Body,
        b"REGN" => Group::Region, b"GLOB" => Group::Global,
        b"ACTI" | b"ALCH" | b"APPA" | b"ARMO" | b"BOOK" | b"CLOT" | b"CONT" | b"CREA" | b"DOOR" | b"INGR" | b"LEVC" | b"LEVI" | b"LIGH"
        | b"LOCK" | b"MISC" | b"NPC_" | b"PROB" | b"REPA" | b"STAT" | b"WEAP" => Group::Object,
        _ => Group::None,
    }
}

/// где в записи нашёлся ID: название места и число замен
type Places = BTreeMap<&'static str, usize>;

fn add(p: &mut Places, name: &'static str, n: usize) { if n > 0 { *p.entry(name).or_insert(0) += n; } }

fn places_text(p: &Places) -> String {
    p.iter().map(|(k, n)| if *n > 1 { format!("{k} ({n})") } else { k.to_string() }).collect::<Vec<_>>().join(", ")
}

impl Rename {
    pub fn new(tag: &[u8; 4], old: &str, new: &str) -> Rename { Rename { group: group_of(tag), old: old.into(), new: new.into() } }

    fn is(&self, s: &str) -> bool { s.to_lowercase() == self.old.to_lowercase() }

    fn put(&self, v: Option<&mut Value>, group: Group) -> usize {
        match v {
            Some(v) if group == self.group && v.as_str().is_some_and(|s| self.is(s)) => { *v = Value::String(self.new.clone()); 1 }
            _ => 0,
        }
    }

    /// список вида [[число, ID], …] или [ID, …]; `at` - место ID внутри строки списка
    fn list(&self, v: &mut Value, key: &str, at: Option<usize>, group: Group) -> usize {
        let Some(list) = v.get_mut(key).and_then(Value::as_array_mut) else { return 0 };
        list.iter_mut().map(|x| match at { Some(i) => self.put(x.get_mut(i), group), None => self.put(Some(x), group) }).sum()
    }

    /// меняет ID в полях объекта, поставленного в ячейку; возвращает изменённые поля
    fn reference(&self, item: &mut Value, p: &mut Places) -> Option<Value> {
        let mut patch = json!({});
        for (key, group, name) in [
            ("id", Group::Object, tr("объекты", "objects")), ("owner", Group::Object, tr("владелец", "owner")),
            ("owner_global", Group::Global, tr("глобальная переменная владельца", "owner global")),
            ("owner_faction", Group::Faction, tr("фракция-владелец", "owner faction")), ("key", Group::Object, tr("ключ", "key")),
            ("trap", Group::Spell, tr("ловушка", "trap")), ("soul", Group::Object, tr("душа", "soul")),
        ] {
            if self.put(item.get_mut(key), group) > 0 { add(p, name, 1); patch[key] = Value::String(self.new.clone()); }
        }
        patch.as_object().is_some_and(|o| !o.is_empty()).then_some(patch)
    }

    /// меняет ID во всей записи
    pub fn record(&self, tag: &[u8; 4], v: &mut Value) -> Places {
        let mut p = Places::new();
        for (key, group, name) in [
            ("script", Group::Script, tr("скрипт", "script")), ("enchanting", Group::Enchant, tr("зачарование", "enchantment")),
            ("race", Group::Race, tr("раса", "race")), ("class", Group::Class, tr("класс", "class")), ("faction", Group::Faction, tr("фракция", "faction")),
            ("head", Group::Body, tr("голова", "head")), ("hair", Group::Body, tr("волосы", "hair")),
            ("open_sound", Group::Sound, tr("звук", "sound")), ("close_sound", Group::Sound, tr("звук", "sound")),
            ("bolt_sound", Group::Sound, tr("звук", "sound")), ("cast_sound", Group::Sound, tr("звук", "sound")),
            ("hit_sound", Group::Sound, tr("звук", "sound")), ("area_sound", Group::Sound, tr("звук", "sound")),
            ("cast_visual", Group::Object, tr("вид эффекта", "effect visual")), ("bolt_visual", Group::Object, tr("вид эффекта", "effect visual")),
            ("hit_visual", Group::Object, tr("вид эффекта", "effect visual")), ("area_visual", Group::Object, tr("вид эффекта", "effect visual")),
            ("creature", Group::Object, tr("существо", "creature")), ("sleep_creature", Group::Object, tr("существа при отдыхе", "sleep creatures")),
            ("region", Group::Region, tr("регион", "region")),
            ("speaker_id", Group::Object, tr("говорящий", "speaker")), ("speaker_race", Group::Race, tr("раса говорящего", "speaker race")),
            ("speaker_class", Group::Class, tr("класс говорящего", "speaker class")), ("speaker_faction", Group::Faction, tr("фракция говорящего", "speaker faction")),
            ("player_faction", Group::Faction, tr("фракция игрока", "player faction")),
        ] { add(&mut p, name, self.put(v.get_mut(key), group)); }
        // у существа в поле «sound» стоит другое существо, чьими звуками оно пользуется
        add(&mut p, tr("звук", "sound"), self.put(v.get_mut("sound"), if tag == b"CREA" { Group::Object } else { Group::Sound }));
        add(&mut p, tr("инвентарь", "inventory"), self.list(v, "inventory", Some(1), Group::Object));
        add(&mut p, tr("строки списка", "list entries"), self.list(v, "items", Some(0), Group::Object) + self.list(v, "creatures", Some(0), Group::Object));
        add(&mut p, tr("заклинания", "spells"), self.list(v, "spells", None, Group::Spell));
        if tag == b"REGN" { add(&mut p, tr("звук", "sound"), self.list(v, "sounds", Some(0), Group::Sound)); }
        for (list, keys, group, name) in [
            ("biped_objects", &["male_bodypart", "female_bodypart"][..], Group::Body, tr("части тела", "body parts")),
            ("ai_packages", &["target"][..], Group::Object, tr("AI-пакеты", "AI packages")),
            ("reactions", &["faction"][..], Group::Faction, tr("отношения фракций", "faction reactions")),
        ] {
            for x in v.get_mut(list).and_then(Value::as_array_mut).into_iter().flatten() {
                for k in keys { add(&mut p, name, self.put(x.get_mut(*k), group)); }
            }
        }
        for f in v.get_mut("filters").and_then(Value::as_array_mut).into_iter().flatten() {
            let group = match f.get("filter_type").and_then(Value::as_str).unwrap_or("") {
                "Item" | "Dead" | "NotId" => Group::Object, "Global" => Group::Global, "NotFaction" => Group::Faction,
                "NotClass" => Group::Class, "NotRace" => Group::Race, _ => continue,
            };
            add(&mut p, tr("условия реплики", "conditions"), self.put(f.get_mut("id"), group));
        }
        for x in v.get_mut("references").and_then(Value::as_array_mut).into_iter().flatten() {
            if x.get("deleted").and_then(Value::as_bool) != Some(true) { self.reference(x, &mut p); }
        }
        let text = match tag { b"SCPT" => "text", b"INFO" => "script_text", _ => return p };
        if let Some(t) = v.get(text).and_then(Value::as_str) {
            let (t, n) = self.script(t);
            if n > 0 { v[text] = Value::String(t); }
            add(&mut p, if tag == b"INFO" { tr("результат реплики", "result script") } else { tr("текст скрипта", "script text") }, n);
        }
        p
    }

    /// вид ID в аргументе функции скрипта
    fn arg_group(func: &str, i: usize) -> Group {
        match (func, i) {
            ("getfactionreaction" | "modfactionreaction" | "setfactionreaction" | "getpcfacrep" | "modpcfacrep" | "setpcfacrep" | "getpcrank" | "pcexpelled"
                | "pcclearexpelled" | "pcexpell" | "pcjoinfaction" | "pclowerrank" | "pcraiserank", _) => Group::Faction,
            ("getrace", _) => Group::Race,
            ("addspell" | "removespell" | "getspell" | "getspelleffects" | "removespelleffects" | "explodespell", _) | ("cast", 0) => Group::Spell,
            ("getsoundplaying" | "playloopsound3d" | "playloopsound3dvp" | "playsound" | "playsoundvp" | "playsound3d" | "playsound3dvp" | "stopsound", _) => Group::Sound,
            ("startscript" | "stopscript" | "scriptrunning", _) => Group::Script,
            ("changeweather" | "modregion", _) => Group::Region,
            ("getjournalindex" | "setjournalindex" | "journal" | "addtopic" | "coc" | "centeroncell" | "getpccell" | "showmap" | "playbink" | "streammusic" | "say"
                | "messagebox" | "choice" | "playgroup" | "loopgroup" | "betacomment" | "bc" | "getpos" | "setpos" | "getangle" | "setangle" | "getstartingpos"
                | "getstartingangle" | "move" | "moveworld" | "rotate" | "rotateworld" | "positioncell", _)
                | ("aiescortcell" | "aifollowcell" | "placeitemcell", 1) => Group::None,
            _ => Group::Object,
        }
    }

    /// меняет ID в тексте скрипта: только целые слова и строки в кавычках, стоящие на месте ID этого вида.
    /// Комментарии, тексты сообщений, локальные переменные и отступы остаются как были
    pub fn script(&self, text: &str) -> (String, usize) {
        let locals = if self.group == Group::Global { mfrcs::mwscript::declared_vars(text) } else { HashMap::new() };
        if locals.contains_key(&self.old.to_lowercase()) { return (text.to_string(), 0); }
        let plain = self.new.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && self.new.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !mfrcs::mwscript::is_function(&self.new);
        let quoted = format!("\"{}\"", self.new);
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
        let mut out = String::with_capacity(text.len());
        let mut hits = 0;
        for line in text.split_inclusive('\n') {
            let c: Vec<char> = line.chars().collect();
            let mut i = 0;
            // функция, чьи аргументы сейчас идут, и номер следующего аргумента
            let mut func: Option<(String, usize)> = None;
            while i < c.len() {
                let start = i;
                if c[i] == ';' { out.extend(&c[i..]); break; }
                let is_quote = c[i] == '"';
                if is_quote {
                    let Some(end) = (i + 1..c.len()).find(|&k| c[k] == '"') else { out.extend(&c[i..]); break };
                    i = end + 1;
                } else if word(c[i]) || (c[i] == '-' && func.is_some() && c.get(i + 1).is_some_and(|x| x.is_ascii_digit() || *x == '.')) {
                    i += 1;
                    // дефис внутри имени (nix-hound); у числовых выражений с переменными это минус
                    while i < c.len() && (word(c[i]) || (c[i] == '-' && self.group != Group::Global && c.get(i + 1).is_some_and(|x| word(*x)))) { i += 1; }
                } else {
                    if "()=<>!+*/-".contains(c[i]) { func = None; }
                    if c[i] == '-' && c.get(i + 1) == Some(&'>') { out.push('-'); i += 1; }
                    out.push(c[i]);
                    i += 1;
                    continue;
                }
                let token: String = c[start..i].iter().collect();
                let body = token.trim_matches('"').to_string();
                let mut next = i;
                while next < c.len() && (c[next] == ' ' || c[next] == '\t') { next += 1; }
                let arrow = c.get(next) == Some(&'-') && c.get(next + 1) == Some(&'>');
                let mut wrap = |s: &str| { hits += 1; if is_quote || !plain { out.push_str(&quoted); } else { out.push_str(s); } };
                if arrow {
                    // объект перед «->»
                    if self.group == Group::Object && self.is(&body) { wrap(&self.new); } else { out.push_str(&token); }
                    continue;
                }
                if is_quote && c.get(i) == Some(&'.') {
                    // "объект".переменная или "скрипт".переменная
                    if matches!(self.group, Group::Object | Group::Script) && self.is(&body) { wrap(&self.new); } else { out.push_str(&token); }
                    while i < c.len() && word(c[i]) { out.push(c[i]); i += 1; }
                    if let Some(f) = func.as_mut() { f.1 += 1; }
                    continue;
                }
                if !is_quote && matches!(self.group, Group::Object | Group::Script) {
                    if let Some((id, var)) = body.rsplit_once('.').filter(|(id, _)| self.is(id)) {
                        let _ = id;
                        wrap(&self.new);
                        out.push('.');
                        out.push_str(var);
                        if let Some(f) = func.as_mut() { f.1 += 1; }
                        continue;
                    }
                }
                if !is_quote && func.is_none() && mfrcs::mwscript::is_function(&body) {
                    out.push_str(&token);
                    func = Some((body.to_lowercase(), 0));
                    continue;
                }
                let hit = self.is(&body) && match (&func, self.group) {
                    // глобальная переменная: слово без кавычек там, где функция не ждёт имени
                    (Some((f, n)), Group::Global) => !is_quote && !mfrcs::mwscript::text_arg(f, *n),
                    (None, Group::Global) => !is_quote,
                    (Some((f, n)), g) => Self::arg_group(f, *n) == g && (is_quote || mfrcs::mwscript::text_arg(f, *n)),
                    // имя в кавычках без функции бывает только в строках с ошибкой: additem->"gold_001" 5
                    (None, g) => is_quote && g == Group::Object,
                };
                if hit && self.group == Group::Global { hits += 1; out.push_str(&self.new); } else if hit { wrap(&self.new); } else { out.push_str(&token); }
                if let Some(f) = func.as_mut() { f.1 += 1; }
            }
        }
        (out, hits)
    }
}

/// откуда пришла смена ID: форма записи, окно-список или окно глобальных переменных
#[derive(Clone, Copy, PartialEq)]
pub enum RenameFrom { Form, List, Globals }

/// подсказка в форме, пока открыто окно со списком мест
pub fn wait_text() -> &'static str { tr("Подтверди замену в окне «Смена ID»", "Confirm the change in the «Change ID» window") }

pub struct UseRow { pub tag: [u8; 4], pub id: String, pub place: String, pub master: bool }

pub struct RenameWin {
    pub tag: [u8; 4], pub old: String, pub new: String, pub file: usize, pub rec: usize, pub value: Value, pub from: RenameFrom,
    pub rows: Vec<UseRow>, pub notes: Vec<String>, pub masters: bool,
}

/// найденные места по всем файлам
#[derive(Default)]
struct Found {
    /// записи активного плагина и записи мастеров, которым нужна копия в активном плагине
    records: Vec<(usize, usize, Places)>,
    /// ячейки с объектами мастеров, которых активный плагин ещё не менял
    cells: Vec<CellUse>,
    /// файлы, загруженные после активного: их записи отсюда не изменить
    later: BTreeMap<String, usize>,
}

struct CellUse { key: CellKey, file: usize, rec: usize, region: bool, items: Vec<(RefSrc, Value)>, places: Places }

impl App {
    fn find_id(&self, a: usize, rn: &Rename, own: (usize, usize)) -> Found {
        let mut found = Found::default();
        if rn.group == Group::None { return found; }
        // быстрый отбор по байтам записи; кодировки однобайтовые, регистр букв сводится таблицей
        let mut tables: Vec<([u8; 256], Vec<u8>)> = vec![];
        for f in &self.files {
            let mut fold = [0u8; 256];
            for (b, x) in fold.iter_mut().enumerate() {
                let low = f.enc.decode_without_bom_handling(&[b as u8]).0.to_lowercase();
                let raw = f.enc.encode(&low).0;
                *x = if raw.len() == 1 { raw[0] } else { b as u8 };
            }
            let needle = f.enc.encode(&rn.old).0.iter().map(|b| fold[*b as usize]).collect();
            tables.push((fold, needle));
        }
        let has = |f: usize, r: usize| -> bool {
            let (fold, needle) = &tables[f];
            let raw = self.files[f].raw(r);
            !needle.is_empty() && raw.windows(needle.len()).any(|x| fold[x[0] as usize] == needle[0] && x.iter().zip(needle).all(|(b, n)| fold[*b as usize] == *n))
        };
        // последняя запись каждого ключа до активного файла включительно; ключи, которые перекрыты позже
        let mut last: HashMap<(String, String), (usize, usize)> = HashMap::new();
        let mut covered: HashSet<(String, String)> = HashSet::new();
        for (fi, f) in self.files.iter().enumerate() {
            for (ri, r) in f.recs.iter().enumerate().skip(1) {
                if r.hidden || matches!(&r.tag, b"CELL" | b"LAND" | b"PGRD") { continue; }
                if fi <= a { last.insert(key_of(r), (fi, ri)); } else {
                    if has(fi, ri) && self.uses_in(fi, ri, rn).is_some() { *found.later.entry(f.name()).or_insert(0) += 1; }
                    covered.insert(key_of(r));
                }
            }
        }
        let mut list: Vec<_> = last.into_iter().filter(|(k, (f, _))| *f == a || !covered.contains(k)).map(|(_, x)| x).collect();
        list.sort_by_key(|&(f, r)| (f != a, f, r));
        for (f, r) in list {
            if (f, r) == own || self.files[f].recs[r].deleted() || !has(f, r) { continue; }
            if let Some(p) = self.uses_in(f, r, rn) { found.records.push((f, r, p)); }
        }
        let mut groups: Vec<_> = self.cell_groups().into_iter().collect();
        groups.sort_by_key(|(_, recs)| recs[0]);
        for (key, recs) in groups {
            if !recs.iter().any(|&(f, r)| has(f, r)) { continue; }
            for &(f, r) in recs.iter().filter(|x| x.0 > a) {
                if has(f, r) && self.uses_in(f, r, rn).is_some() { *found.later.entry(self.files[f].name()).or_insert(0) += 1; }
            }
            // объекты ячейки из мастеров и активного плагина: действует последняя версия
            let mut refs: BTreeMap<(String, u64), (usize, usize, Value)> = BTreeMap::new();
            let (mut base, mut region, mut own_rec) = (None, false, None);
            for &(f, r) in recs.iter().filter(|x| x.0 <= a) {
                base = Some((f, r));
                let Ok(v) = self.files[f].record_json(r) else { continue };
                region = rn.group == Group::Region && v.get("region").and_then(Value::as_str).is_some_and(|s| rn.is(s));
                if f == a { own_rec = Some(r); }
                let (masters, own_name) = (masters_of(&self.files[f]), self.files[f].name().to_lowercase());
                let Some(Value::Array(items)) = v.get("references").cloned() else { continue };
                for it in items {
                    let m = it.get("mast_index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let Some(owner) = (if m == 0 { Some(own_name.clone()) } else { masters.get(m - 1).cloned() }) else { continue };
                    refs.insert((owner, it.get("refr_index").and_then(Value::as_u64).unwrap_or(0)), (f, r, it));
                }
            }
            if let Some(r) = own_rec { if let Some(p) = self.uses_in(a, r, rn) { found.records.push((a, r, p)); } }
            let Some((file, rec)) = base else { continue };
            let mut cell = CellUse { key, file, rec, region: region && own_rec.is_none(), items: vec![], places: Places::new() };
            if cell.region { add(&mut cell.places, tr("регион", "region"), 1); }
            for ((owner, num), (f, r, mut it)) in refs {
                if f == a || it.get("deleted").and_then(Value::as_bool) == Some(true) { continue; }
                if rn.reference(&mut it, &mut cell.places).is_some() { cell.items.push((RefSrc { owner, num: num as u32, file: f, rec: r }, it)); }
            }
            if cell.region || !cell.items.is_empty() { found.cells.push(cell); }
        }
        found
    }

    fn uses_in(&self, f: usize, r: usize, rn: &Rename) -> Option<Places> {
        let mut v = self.files[f].record_json(r).ok()?;
        let p = rn.record(&self.files[f].recs[r].tag, &mut v);
        (!p.is_empty()).then_some(p)
    }

    /// темы всех реплик файла: номер записи реплики -> номер записи темы
    pub(super) fn topics_of(&self, f: usize) -> HashMap<usize, usize> {
        let mut topic = None;
        let mut out = HashMap::new();
        for i in self.files[f].order() {
            let r = &self.files[f].recs[i];
            if &r.tag == b"DIAL" && !r.hidden { topic = Some(i); }
            if &r.tag == b"INFO" { if let Some(t) = topic { out.insert(i, t); } }
        }
        out
    }

    /// то же для файлов, где есть найденные реплики
    fn topics(&self, records: &[(usize, usize, Places)]) -> HashMap<usize, HashMap<usize, usize>> {
        let files: HashSet<usize> = records.iter().filter(|(f, r, _)| &self.files[*f].recs[*r].tag == b"INFO").map(|x| x.0).collect();
        files.into_iter().map(|f| (f, self.topics_of(f))).collect()
    }

    fn use_row(&self, topics: &HashMap<usize, HashMap<usize, usize>>, f: usize, r: usize, master: bool, places: &Places) -> UseRow {
        let rec = &self.files[f].recs[r];
        let id = match &rec.tag {
            b"INFO" => topics.get(&f).and_then(|t| t.get(&r)).map(|&t| self.files[f].recs[t].id.clone()).unwrap_or_else(|| rec.id.clone()),
            b"CELL" if !rec.extra.is_empty() => format!("{} ({})", rec.id, rec.extra).trim().to_string(),
            _ => rec.id.clone(),
        };
        UseRow { tag: rec.tag, id, place: places_text(places), master }
    }

    /// смена ID записи (file, rec): `value` - запись уже с новым ID. Если ID нигде не используется, меняет сразу,
    /// иначе открывает окно со списком мест. Ok(true) - сделано, Ok(false) - ждёт ответа в окне
    pub fn ask_rename(&mut self, tag: [u8; 4], file: usize, rec: usize, old: &str, value: Value, from: RenameFrom) -> Result<bool, String> {
        if self.repl_job.is_some() || self.hl_job.is_some() {
            return Err(tr("Сначала дождись окончания замены или расстановки ссылок", "Wait for the running replace or hyperlink job to finish").into());
        }
        let a = self.active_or_new().ok_or_else(|| tr("Нет активного файла", "No active file").to_string())?;
        // незаписанные правки открытых реплик должны попасть в поиск
        if !self.dl_flush_all() { return Err(self.status.clone()); }
        let new = w::gs(&value, "/id");
        let rn = Rename::new(&tag, old, &new);
        let found = self.find_id(a, &rn, (file, rec));
        let topics = self.topics(&found.records);
        let mut rows: Vec<UseRow> = found.records.iter().map(|(f, r, p)| self.use_row(&topics, *f, *r, *f != a, p)).collect();
        rows.extend(found.cells.iter().map(|c| self.use_row(&topics, c.file, c.rec, true, &c.places)));
        rows.sort_by_key(|r| r.master);
        let mut notes = vec![];
        if file != a {
            notes.push(tr("Запись из мастера: сам мастер не меняется, в активном плагине появится запись с новым ID.", "The record comes from a master: the master stays unchanged, the active plugin gets a record with the new ID.").to_string());
        } else if self.files[..a].iter().any(|f| f.recs.iter().any(|r| !r.hidden && r.tag == tag && r.id.eq_ignore_ascii_case(old))) {
            notes.push(tr("Старый ID есть и в мастере: там он останется, меняется только запись плагина.", "The old ID also exists in a master: it stays there, only the plugin record changes.").to_string());
        }
        for (f, n) in &found.later {
            notes.push(if super::i18n::is_ru() { format!("Записей в {f}: {n}. Файл загружен после активного, они не изменятся.") } else { format!("Records in {f}: {n}. The file loads after the active one, they will not change.") });
        }
        let win = RenameWin { tag, old: old.into(), new, file, rec, value, from, rows, notes, masters: true };
        if win.rows.is_empty() && found.later.is_empty() { return self.apply_rename(&win).map(|_| true); }
        self.open_dlg(tr("Смена ID", "Change ID"), [820.0, 560.0], Kind::IdRename(Box::new(win)));
        Ok(false)
    }

    pub fn rename_dialog(&mut self, ui: &mut Ui, p: &mut RenameWin) -> bool {
        let l = Lay::begin(ui, [820.0, 560.0], 28.0);
        let ru = super::i18n::is_ru();
        l.lab(ui, 20.0, 24.0, &format!("{}: «{}» -> «{}»", type_title(&p.tag), p.old, p.new));
        let mut y = 48.0;
        for t in &p.notes { l.lab(ui, 20.0, y, t); y += 22.0; }
        let from_masters = p.rows.iter().filter(|r| r.master).count();
        if from_masters > 0 {
            l.at(ui, 20.0, y - 11.0, 780.0, 26.0, |ui, _| {
                w::cbox(ui, &mut p.masters, &if ru { format!("Менять и в записях мастеров: {from_masters} (копии появятся в активном плагине)") } else { format!("Also change records of masters: {from_masters} (copies are added to the active plugin)") });
            });
            y += 26.0;
        }
        let total = p.rows.len() - if p.masters { 0 } else { from_masters };
        l.lab(ui, 20.0, y, &if ru { format!("ID изменится в записях: {total}. Скрипты перекомпилируются сами.") } else { format!("Records to change: {total}. Scripts are recompiled automatically.") });
        y += 18.0;
        let area = l.r(20.0, y, 780.0, 490.0 - y);
        let shown: Vec<&UseRow> = p.rows.iter().filter(|r| p.masters || !r.master).collect();
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).inner_margin(4).show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, 22.0, shown.len(), |ui, range| {
                    let full = ui.available_width() - 40.0;
                    for r in &shown[range] {
                        ui.horizontal(|ui| {
                            let from = if r.master { tr("мастер", "master") } else { "" };
                            for (part, text) in [(0.2, type_title(&r.tag)), (0.32, r.id.as_str()), (0.36, r.place.as_str()), (0.12, from)] {
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(full * part, 22.0), egui::Sense::hover());
                                let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
                                cell.add(egui::Label::new(text).truncate());
                                if !text.is_empty() { resp.on_hover_text(text); }
                            }
                        });
                    }
                });
            });
        });
        if l.btn(ui, 270.0, 508.0, 130.0, 36.0, tr("Сменить ID", "Change ID"), true) { self.rename_go = Some(true); }
        if l.btn(ui, 420.0, 508.0, 130.0, 36.0, tl("Cancel"), true) { return true; }
        // окно закрывается в rename_step: там уже доступны остальные открытые формы
        false
    }

    /// после кадра: выполняет подтверждённую смену ID и обновляет открытые окна
    pub fn rename_step(&mut self) {
        // повторное нажатие «Сохранить» не должно плодить окна: остаётся последнее
        let Some(i) = self.dlgs.iter().rposition(|d| d.open && matches!(d.kind, Kind::IdRename(_))) else {
            // окно закрыли без замены: подсказка в форме больше не нужна
            for d in self.dlgs.iter_mut() {
                let err = match &mut d.kind { Kind::Rec(e) => &mut e.err, Kind::Sel(s) => &mut s.err, _ => continue };
                if err == wait_text() { err.clear(); }
            }
            return;
        };
        for d in &mut self.dlgs[..i] { if matches!(d.kind, Kind::IdRename(_)) { d.open = false; } }
        if self.rename_go.take().is_none() { return; }
        let Kind::IdRename(mut win) = self.dlgs.remove(i).kind else { return };
        // пока окно было открыто, в форме могли поправить другие поля
        for d in &self.dlgs {
            let value = match &d.kind {
                Kind::Rec(e) if win.from == RenameFrom::Form && (e.file, e.rec) == (win.file, win.rec) => &e.value,
                Kind::Sel(s) if win.from == RenameFrom::List && s.sel == Some((win.file, win.rec)) => &s.value,
                _ => continue,
            };
            if w::gs(value, "/id") == win.new { win.value = value.clone(); }
        }
        if let Err(e) = self.apply_rename(&win) {
            self.show_report(tr("Смена ID", "Change ID"), vec![e]);
        }
    }

    /// меняет ID записи и все найденные места одним шагом отмены
    pub fn apply_rename(&mut self, win: &RenameWin) -> Result<(), String> {
        let a = self.active_or_new().ok_or_else(|| tr("Нет активного файла", "No active file").to_string())?;
        let ru = super::i18n::is_ru();
        let rn = Rename::new(&win.tag, &win.old, &win.new);
        if self.win.contains_key(&(String::from_utf8_lossy(&win.tag).to_string(), win.new.to_lowercase())) && win.new.to_lowercase() != win.old.to_lowercase() {
            return Err(if ru { format!("Объект «{}» уже существует.", win.new) } else { format!("Object «{}» already exists.", win.new) });
        }
        let found = self.find_id(a, &rn, (win.file, win.rec));
        let grp = self.new_undo_group();
        self.undo_group = grp;
        // запись может ссылаться сама на себя (цель AI-пакета, отношение фракции к себе)
        let mut value = win.value.clone();
        rn.record(&win.tag, &mut value);
        self.defer_rebuild = true;
        let made = if win.file == a { self.edit_commit(a, win.rec, value).ok_or_else(|| self.status.clone()) } else { self.insert_value(win.tag, value) };
        let (file, rec) = match made { Ok(x) => x, Err(e) => { self.undo_group = 0; self.defer_rebuild = false; return Err(e); } };
        let mut report: Vec<String> = vec![];
        let mut changed = 0;
        let topic = self.topic;
        let topics = self.topics(&found.records);
        let mut scripts = vec![];
        for (f, r, _) in found.records {
            if f != a && !win.masters { continue; }
            let tag = self.files[f].recs[r].tag;
            if &tag == b"SCPT" { scripts.push((f, r)); continue; }
            let Ok(mut v) = self.files[f].record_json(r) else { continue };
            rn.record(&tag, &mut v);
            // реплика из мастера ложится под заголовок своей темы
            if f != a && &tag == b"INFO" { if let Some(&t) = topics.get(&f).and_then(|t| t.get(&r)) { self.topic = Some((f, t)); } }
            let ok = self.edit_commit(f, r, v).is_some();
            self.topic = topic;
            if ok { changed += 1; } else { report.push(format!("{} {}: {}", type_title(&tag), self.files[f].recs[r].id, self.status)); }
        }
        if win.masters { changed += self.rename_cells(a, &rn, found.cells, &mut report); }
        self.defer_rebuild = false;
        self.rebuild_pending = false;
        if !scripts.is_empty() { self.rebuild(); }
        // компилятор берёт имена объектов и переменные их скриптов из уже изменённых записей
        self.defer_rebuild = true;
        let mut compiled = 0;
        for (f, r) in scripts {
            let Ok(v) = self.files[f].record_json(r) else { continue };
            let (text, _) = rn.script(&w::gs(&v, "/text").replace("\r\n", "\n").replace('\r', "\n"));
            let id = self.files[f].recs[r].id.clone();
            match self.compile_text(&text) {
                Ok(c) => if self.edit_commit(f, r, mfrcs::scriptenv::script_value(&c, &text, v)).is_some() { compiled += 1; } else { report.push(format!("{} {id}: {}", type_title(b"SCPT"), self.status)); }
                Err(e) => report.push(if ru { format!("Скрипт {id} не скомпилировался и оставлен со старым ID. Строка {}: {}", e.line, e.msg) } else { format!("Script {id} did not compile and keeps the old ID. Line {}: {}", e.line, e.msg) }),
            }
        }
        self.defer_rebuild = false;
        self.rebuild_pending = false;
        self.undo_group = 0;
        self.rebuild();
        self.recount_refs();
        self.rows.clear();
        self.cell = None;
        self.cell_e = None;
        self.names_dirty = true;
        self.r3.reload = true;
        self.refresh_lookups();
        self.sel = Some((file, rec));
        self.rename_windows(&rn, win, (file, rec));
        self.dl_refresh_all();
        for (f, n) in &found.later { report.push(if ru { format!("Не изменено записей в {f}: {n} (файл загружен после активного)") } else { format!("Records not changed in {f}: {n} (the file loads after the active one)") }); }
        self.log(if ru { format!("ID изменён: «{}» -> «{}», записей: {changed}, скриптов: {compiled}", win.old, win.new) } else { format!("ID changed: «{}» -> «{}», records: {changed}, scripts: {compiled}", win.old, win.new) });
        if !report.is_empty() {
            report.insert(0, self.status.clone());
            self.show_report(tr("Смена ID", "Change ID"), report);
        }
        Ok(())
    }

    /// правит объекты мастеров: в активном плагине появляются только изменённые объекты ячейки
    fn rename_cells(&mut self, a: usize, rn: &Rename, cells: Vec<CellUse>, report: &mut Vec<String>) -> usize {
        let srcs: Vec<(RefSrc, CellKey)> = cells.iter().flat_map(|c| c.items.iter().map(|(s, _)| (s.clone(), c.key.clone()))).collect();
        report.extend(self.connect_masters_for(&srcs));
        let mut skipped: BTreeMap<String, usize> = BTreeMap::new();
        let mut changed = 0;
        for c in cells {
            let own = (1..self.files[a].recs.len()).find(|&r| !self.files[a].recs[r].hidden && rec_cell_key(&self.files[a], r).as_ref() == Some(&c.key));
            let (f, r) = own.map_or((c.file, c.rec), |r| (a, r));
            let Ok(mut v) = self.files[f].record_json(r) else { continue };
            if f != a { v["references"] = json!([]); }
            if c.region { v["region"] = Value::String(rn.new.clone()); }
            let mut n = usize::from(c.region);
            for (src, mut item) in c.items {
                let Some(m) = self.mast_for(a, &src.owner) else { *skipped.entry(src.owner.clone()).or_insert(0) += 1; continue };
                item["mast_index"] = m.into();
                if let Some(list) = v["references"].as_array_mut() { list.push(item); n += 1; }
                self.cv_touched.insert((src.owner.to_lowercase(), src.num));
            }
            if n > 0 && self.edit_commit(f, r, v).is_some() { changed += 1; }
        }
        report.extend(App::sr_skip_notes(&skipped));
        changed
    }

    /// открытые формы и окна: старый ID в них тоже меняется, иначе сохранение формы вернуло бы его
    fn rename_windows(&mut self, rn: &Rename, win: &RenameWin, new: (usize, usize)) {
        let mut dlgs = std::mem::take(&mut self.dlgs);
        let fresh = self.files[new.0].record_json(new.1).ok();
        let old = (win.file, win.rec);
        let remap = |app: &App, (f, r): (usize, usize)| -> (usize, usize) {
            app.files.get(f).and_then(|x| x.recs.get(r)).and_then(|x| app.win.get(&key_of(x)).copied()).unwrap_or((f, r))
        };
        let mut commit = None;
        for d in dlgs.iter_mut() {
            match &mut d.kind {
                Kind::Rec(e) if win.from == RenameFrom::Form && (e.file, e.rec) == old && !e.is_new => {
                    commit = e.rd.take().map(|rd| (e.tag, rd));
                    d.open = false;
                }
                Kind::Rec(e) => {
                    rn.record(&e.tag, &mut e.value);
                    rn.record(&e.tag, &mut e.orig);
                    if !e.is_new { (e.file, e.rec) = remap(self, (e.file, e.rec)); }
                    if let Some(rd) = e.rd.as_mut() { for v in [&mut rd.item, &mut rd.rv, &mut rd.orig, &mut rd.shown] { rn.reference(v, &mut Places::new()); } }
                }
                Kind::Sel(s) if s.sel == Some(old) => {
                    s.sel = Some(new);
                    if let Some(v) = &fresh { s.value = v.clone(); s.orig = v.clone(); }
                    s.is_new = false;
                    s.err.clear();
                }
                Kind::Sel(s) => {
                    let tag = s.lk.tag();
                    rn.record(&tag, &mut s.value);
                    rn.record(&tag, &mut s.orig);
                    if let Some(x) = s.sel.filter(|x| x.0 != usize::MAX) { s.sel = Some(remap(self, x)); }
                }
                Kind::Globals(g) => { if g.sel == Some(old) { g.sel = Some(new); } g.err.clear(); }
                Kind::Script(s) => {
                    let Some(x) = s.sel else { continue };
                    let x = remap(self, x);
                    s.sel = Some(x);
                    let saved = self.files[x.0].record_json(x.1).ok().map(|v| w::gs(&v, "/text").replace("\r\n", "\n").replace('\r', "\n"));
                    let dirty = s.text != s.orig;
                    if let Some(t) = saved { if !dirty { s.text = t.clone(); } s.orig = t; }
                    if dirty { s.text = rn.script(&s.text).0; }
                }
                _ => {}
            }
        }
        dlgs.append(&mut self.dlgs);
        self.dlgs = dlgs;
        if let Some((tag, rd)) = commit { self.ref_commit(&tag, &rd); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_words_are_replaced_only_where_they_name_the_object() {
        let npc = Rename::new(b"NPC_", "Caius", "caius_new");
        let text = "Begin test\n\n; caius in a comment\nshort done\n\nif ( \"Caius\"->GetDisposition > 50 )\n\tcaius->AddItem \"gold_001\" 5\n\tMessageBox \"Caius\"\n\tAddTopic \"caius\"\n\tAiFollow \"caius\" 0 0 0 0\n\tif ( GetDeadCount, caius == 1 )\n\t\tset caius.done to 1\n\tendif\nendif\nPCJoinFaction \"caius\"\n\nEnd";
        let (out, n) = npc.script(text);
        assert_eq!(n, 5, "{out}");
        for keep in ["; caius in a comment", "MessageBox \"Caius\"", "AddTopic \"caius\"", "PCJoinFaction \"caius\""] { assert!(out.contains(keep), "{out}"); }
        for new in ["\"caius_new\"->GetDisposition", "\tcaius_new->AddItem", "AiFollow \"caius_new\" 0", "GetDeadCount, caius_new == 1", "set caius_new.done to 1"] { assert!(out.contains(new), "{out}"); }

        // новое имя с пробелом без кавычек сломало бы строку; дефис - часть имени
        let (out, n) = Rename::new(b"CREA", "nix-hound", "nix hound").script("nix-hound->Kill\nPlaceAtPC nix-hound 1 128 1\nPlaceAtPC nix-hound-2 1 128 1");
        assert_eq!(npc.script("additem->\"caius\" 5").1, 1);
        assert_eq!((out.as_str(), n), ("\"nix hound\"->Kill\nPlaceAtPC \"nix hound\" 1 128 1\nPlaceAtPC nix-hound-2 1 128 1", 2));

        let glob = Rename::new(b"GLOB", "Day", "MyDay");
        let (out, n) = glob.script("set day to ( Day-1 )\nMessageBox \"Day %g\", day\nday->Disable\nSetFight day");
        assert_eq!((out.as_str(), n), ("set MyDay to ( MyDay-1 )\nMessageBox \"Day %g\", MyDay\nday->Disable\nSetFight MyDay", 4));
        assert_eq!(glob.script("Begin x\nshort day\nset day to 1\nEnd").1, 0, "локальная переменная главнее глобальной");

        assert_eq!(Rename::new(b"SPEL", "ward", "ward2").script("player->Cast \"ward\" \"ward\"\r\n").0, "player->Cast \"ward2\" \"ward\"\r\n");
        assert_eq!(Rename::new(b"SOUN", "bell", "bell2").script("PlaySound3D bell\nbell->PlaySound \"bell\"").0, "PlaySound3D bell2\nbell->PlaySound \"bell2\"");
    }

    const TALK: &str = "Begin talk\r\n; caius\r\nif ( GetDeadCount \"caius\" == 0 )\r\n\t\"caius\"->Disable\r\nendif\r\nEnd";

    fn info(id: &str, script: &str) -> Value {
        json!({ "type": "DialogueInfo", "flags": "", "id": id, "prev_id": "", "next_id": "",
            "data": { "dialogue_type": "Topic", "disposition": 0, "speaker_rank": -1, "speaker_sex": "Any", "player_rank": -1 },
            "speaker_id": "caius", "speaker_race": "", "speaker_class": "caius", "speaker_faction": "", "speaker_cell": "", "player_faction": "",
            "sound_path": "", "text": "Caius", "quest_state": null, "script_text": script,
            "filters": [{ "index": 0, "filter_type": "Dead", "function": "DeadType", "comparison": "Equal", "id": "caius", "value": { "type": "Integer", "data": 0 } }] })
    }

    /// файл, где на NPC «caius» ссылаются записи всех видов; рядом класс с тем же именем
    fn fill(app: &mut App, own_npc: bool) {
        let named = |tag: &[u8; 4], id: &str| { let mut v = mfrcs::core::template(tag).unwrap(); v["id"] = json!(id); v };
        if own_npc {
            let mut npc = named(b"NPC_", "Caius");
            npc["class"] = json!("caius");
            app.insert_value(*b"NPC_", npc).unwrap();
        }
        app.insert_value(*b"CLAS", named(b"CLAS", "caius")).unwrap();
        let mut guard = named(b"NPC_", "guard");
        guard["ai_packages"] = json!([{ "type": "Follow", "location": [0.0, 0.0, 0.0], "duration": 0, "target": "caius", "reset": 0, "cell": "" }]);
        app.insert_value(*b"NPC_", guard).unwrap();
        let mut list = named(b"LEVC", "list");
        list["creatures"] = json!([["caius", 1]]);
        app.insert_value(*b"LEVC", list).unwrap();
        app.insert_value(*b"MISC", named(b"MISC", "cup")).unwrap();
        let c = app.compile_text(TALK).unwrap();
        app.insert_value(*b"SCPT", mfrcs::scriptenv::script_value(&c, TALK, json!({ "type": "Script", "flags": "", "id": "talk" }))).unwrap();
        let item = |n: u32, id: &str, owner: Value| json!({ "mast_index": 0, "refr_index": n, "id": id, "temporary": true, "translation": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0], "owner": owner });
        app.insert_value(*b"CELL", json!({ "type": "Cell", "flags": "", "name": "Room", "data": { "flags": "IS_INTERIOR", "grid": [0, 0] },
            "references": [item(1, "Caius", Value::Null), item(2, "cup", json!("caius")), item(3, "cup", Value::Null)] })).unwrap();
        let a = app.active.unwrap();
        let dial = app.files[a].insert_new(1, json!({ "type": "Dialogue", "flags": "", "id": "little advice", "dialogue_type": "Topic" })).unwrap();
        app.files[a].insert_new(dial, info("100", "caius->Enable\r\nChoice \"Caius\" 1")).unwrap();
    }

    fn loaded(name: &str, f: &mfrcs::core::PluginFile) -> mfrcs::core::PluginFile { mfrcs::core::PluginFile::from_bytes(name, f.to_bytes(), Some("windows-1251")).unwrap() }

    fn get(app: &App, tag: &str, id: &str) -> Value { let (f, r) = app.win[&(tag.to_string(), id.to_string())]; app.files[f].record_json(r).unwrap() }

    fn check_new(app: &App) {
        assert_eq!(get(app, "NPC_", "guard")["ai_packages"][0]["target"], "caius_new");
        assert_eq!(get(app, "LEVC", "list")["creatures"][0][0], "caius_new");
        let i = get(app, "INFO", "100");
        assert_eq!((&i["speaker_id"], &i["speaker_class"], &i["filters"][0]["id"], &i["text"]), (&json!("caius_new"), &json!("caius"), &json!("caius_new"), &json!("Caius")));
        assert_eq!(i["script_text"], "caius_new->Enable\r\nChoice \"Caius\" 1");
        let s = get(app, "SCPT", "talk");
        let text = s["text"].as_str().unwrap();
        assert!(text.contains("; caius\r\n") && text.contains("GetDeadCount \"caius_new\"") && text.contains("\"caius_new\"->Disable"), "{text}");
        // байт-код собран из нового текста
        let c = app.compile_text(text).unwrap();
        assert_eq!(s["bytecode"], mfrcs::scriptenv::script_value(&c, text, s.clone())["bytecode"]);
        assert!(c.code.windows(9).any(|w| w.eq_ignore_ascii_case(b"caius_new")));
    }

    fn rename(app: &mut App, old: (usize, usize)) {
        let mut v = app.files[old.0].record_json(old.1).unwrap();
        v["id"] = json!("caius_new");
        assert_eq!(app.ask_rename(*b"NPC_", old.0, old.1, "Caius", v, RenameFrom::Form), Ok(false));
        let d = app.pending.pop().unwrap();
        let Kind::IdRename(win) = d.kind else { panic!("нет окна со списком") };
        assert_eq!(win.rows.len(), 5, "{:?}", win.rows.iter().map(|r| (&r.id, &r.place)).collect::<Vec<_>>());
        app.apply_rename(&win).unwrap();
        assert!(app.pending.is_empty(), "лишний отчёт об ошибках");
    }

    #[test]
    fn renaming_an_npc_changes_its_id_everywhere_in_one_undo_step() {
        let mut app = super::super::audit_tests::app();
        fill(&mut app, true);
        app.files = vec![loaded("work.esp", &app.files[0])];
        app.active = Some(0);
        app.undo.clear();
        app.rebuild();
        let before = app.files[0].to_bytes();
        let old = app.win[&("NPC_".to_string(), "caius".to_string())];
        rename(&mut app, old);
        check_new(&app);
        assert!(!app.win.contains_key(&("NPC_".to_string(), "caius".to_string())));
        assert_eq!(get(&app, "NPC_", "caius_new")["class"], "caius");
        assert!(app.win.contains_key(&("CLAS".to_string(), "caius".to_string())));
        let (_, r) = *app.win.iter().find(|(k, _)| k.0 == "CELL").unwrap().1;
        let refs = app.files[0].record_json(r).unwrap()["references"].clone();
        assert_eq!((&refs[0]["id"], &refs[1]["owner"], &refs[2]["owner"]), (&json!("caius_new"), &json!("caius_new"), &Value::Null));
        app.do_undo();
        assert_eq!(app.files[0].to_bytes(), before);
        app.do_redo();
        check_new(&app);
    }

    #[test]
    fn renaming_a_master_npc_overrides_only_what_uses_it() {
        let mut app = super::super::audit_tests::app();
        fill(&mut app, true);
        let master = loaded("master.esm", &app.files[0]);
        app.files = vec![master, super::super::audit_tests::app().files.remove(0)];
        app.files[1].append_transfer_masters(&[("master.esm".into(), 1)]).unwrap();
        app.active = Some(1);
        app.undo.clear();
        app.rebuild();
        let (master, before) = (app.files[0].to_bytes(), app.files[1].to_bytes());
        let old = app.win[&("NPC_".to_string(), "caius".to_string())];
        rename(&mut app, old);
        check_new(&app);
        assert_eq!(app.files[0].to_bytes(), master);
        // в копии ячейки только два изменённых объекта, их хозяин - мастер
        let r = (1..app.files[1].recs.len()).find(|&r| &app.files[1].recs[r].tag == b"CELL").unwrap();
        let refs = app.files[1].record_json(r).unwrap()["references"].as_array().unwrap().clone();
        assert_eq!(refs.iter().map(|x| (x["mast_index"].as_u64().unwrap(), x["refr_index"].as_u64().unwrap())).collect::<Vec<_>>(), [(1, 1), (1, 2)]);
        // реплика легла под копию своей темы
        let file = loaded("work.esp", &app.files[1]);
        let at = file.recs.iter().position(|r| &r.tag == b"INFO").unwrap();
        assert_eq!((&file.recs[at - 1].tag, file.recs[at - 1].id.as_str()), (b"DIAL", "little advice"));
        app.do_undo();
        assert_eq!(app.files[1].to_bytes(), before);
    }

    #[test]
    fn open_windows_follow_the_new_id_and_the_list_waits_for_confirmation() {
        let mut app = super::super::audit_tests::app();
        fill(&mut app, true);
        let find = |app: &App, tag: &str, id: &str| app.win[&(tag.to_string(), id.to_string())];
        let (old, guard) = (find(&app, "NPC_", "caius"), find(&app, "NPC_", "guard"));
        let form = |app: &App, at: (usize, usize)| {
            let v = app.files[at.0].record_json(at.1).unwrap();
            RecEd { file: at.0, rec: at.1, tag: *b"NPC_", value: v.clone(), orig: v, is_new: false, err: String::new(), sub: 0, rd: None }
        };
        let (mut a, mut b) = (form(&app, old), form(&app, guard));
        a.value["id"] = json!("caius_new");
        a.err = wait_text().into();
        b.value["name"] = json!("Unsaved");
        assert_eq!(app.ask_rename(*b"NPC_", old.0, old.1, "Caius", a.value.clone(), RenameFrom::Form), Ok(false));
        app.open_dlg("a", [1., 1.], Kind::Rec(a));
        app.open_dlg("b", [1., 1.], Kind::Rec(b));
        app.dlgs = std::mem::take(&mut app.pending);
        let bytes = app.files[0].to_bytes();
        app.rename_step();
        assert_eq!(app.files[0].to_bytes(), bytes, "до подтверждения ничего не меняется");
        app.rename_go = Some(true);
        app.rename_step();
        check_new(&app);
        assert!(!app.dlgs[0].open);
        let Kind::Rec(b) = &app.dlgs[1].kind else { panic!() };
        assert_eq!((&b.value["name"], &b.value["ai_packages"][0]["target"]), (&json!("Unsaved"), &json!("caius_new")));
    }

    #[test]
    fn editing_a_master_cell_does_not_duplicate_its_objects() {
        let mut app = super::super::audit_tests::app();
        fill(&mut app, true);
        let mut region = mfrcs::core::template(b"REGN").unwrap();
        region["id"] = json!("Old Region");
        app.insert_value(*b"REGN", region).unwrap();
        let at = *app.win.iter().find(|(k, _)| k.0 == "CELL").unwrap().1;
        let mut v = app.files[0].record_json(at.1).unwrap();
        v["region"] = json!("Old Region");
        app.edit_commit(at.0, at.1, v).unwrap();
        app.files = vec![loaded("master.esm", &app.files[0]), super::super::audit_tests::app().files.remove(0)];
        app.active = Some(1);
        app.rebuild();
        // запись ячейки мастера как есть дала бы в плагине три «своих» объекта: их и не должно быть
        let (f, r) = *app.win.iter().find(|(k, _)| k.0 == "CELL").unwrap().1;
        let raw = app.files[f].record_json(r).unwrap();
        assert_eq!(raw["references"].as_array().unwrap_or_else(|| panic!("{raw}")).iter().filter(|x| x["mast_index"] == 0).count(), 3);
        let old = app.win[&("REGN".to_string(), "old region".to_string())];
        let mut v = app.files[0].record_json(old.1).unwrap();
        v["id"] = json!("New Region");
        assert_eq!(app.ask_rename(*b"REGN", old.0, old.1, "Old Region", v, RenameFrom::List), Ok(false));
        let Kind::IdRename(win) = app.pending.pop().unwrap().kind else { panic!() };
        app.apply_rename(&win).unwrap();
        let (f, r) = *app.win.iter().find(|(k, _)| k.0 == "CELL").unwrap().1;
        let cell = app.files[f].record_json(r).unwrap();
        assert_eq!((f, &cell["region"], cell["references"].as_array().unwrap().len()), (1, &json!("New Region"), 0));
    }

    #[test]
    #[ignore = "нужны MFRCS_AUDIT_DATA (папка Data Files), MFRCS_FILES (через |, активный последний) и MFRCS_IDS (ТИП:ID через |)"]
    fn rename_in_real_plugins() {
        let env = |k: &str| std::env::var(k).unwrap();
        let dir = std::path::PathBuf::from(env("MFRCS_AUDIT_DATA"));
        let mut app = super::super::audit_tests::app();
        app.files = env("MFRCS_FILES").split('|').map(|n| mfrcs::core::PluginFile::open(dir.join(n).to_str().unwrap(), Some("windows-1251")).unwrap()).collect();
        let a = app.files.len() - 1;
        app.active = Some(a);
        app.rebuild();
        app.undo.clear();
        let before = app.files[a].to_bytes();
        for item in env("MFRCS_IDS").split('|') {
            let (tag, id) = item.split_once(':').unwrap();
            let Some(&(f, r)) = app.win.get(&(tag.to_string(), id.to_lowercase())) else { println!("{item}: нет такой записи"); continue };
            let mut v = app.files[f].record_json(r).unwrap();
            v["id"] = json!("al_renamed_01");
            let t = std::time::Instant::now();
            let tag4: [u8; 4] = tag.as_bytes().try_into().unwrap();
            let done = app.ask_rename(tag4, f, r, id, v, RenameFrom::Form).unwrap();
            let search = t.elapsed();
            let Some(Kind::IdRename(win)) = app.pending.pop().map(|d| d.kind) else { println!("{item}: сразу, {done}"); app.do_undo(); continue };
            let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
            for x in &win.rows { *kinds.entry(format!("{}{}", String::from_utf8_lossy(&x.tag), if x.master { " мастер" } else { "" })).or_insert(0) += 1; }
            let t = std::time::Instant::now();
            app.apply_rename(&win).unwrap();
            println!("== {item}: файл {f}, поиск {search:.1?}, замена {:.1?}, мест {}, {kinds:?}\n   {:?}\n   {}", t.elapsed(), win.rows.len(), win.notes, app.status);
            for x in win.rows.iter().filter(|x| matches!(&x.tag, b"SCPT" | b"INFO")).take(4) { println!("   {} {}: {}", String::from_utf8_lossy(&x.tag), x.id, x.place); }
            if let Some(Kind::Msg(m)) = app.pending.pop().map(|d| d.kind) { for l in m.lines.iter().take(12) { println!("   ОТЧЁТ {l}"); } }
            // что осталось: действующие записи, где старый ID ещё стоит отдельным словом
            let rn = Rename::new(&tag4, id, "al_renamed_01");
            let left = app.find_id(a, &rn, (usize::MAX, 0));
            println!("   осталось записей {}, ячеек {}", left.records.len(), left.cells.len());
            let needle = id.to_lowercase();
            let mut texts = 0;
            for (&(tf, tr), key) in app.win.iter().map(|(k, x)| (x, &k.0)).filter(|(_, k)| matches!(k.as_str(), "SCPT" | "INFO")) {
                let v = app.files[tf].record_json(tr).unwrap();
                let text = w::gs(&v, if key == "SCPT" { "/text" } else { "/script_text" }).to_lowercase();
                for line in text.lines() {
                    let code = line.split(';').next().unwrap();
                    let whole = code.match_indices(&needle).any(|(i, m)| {
                        let edge = |c: Option<char>| c.is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == ' ' && needle.contains(' ')));
                        edge(code[..i].chars().last()) && edge(code[i + m.len()..].chars().next())
                    });
                    if whole { texts += 1; if texts <= 8 { println!("   В ТЕКСТЕ {key} {}: {}", app.files[tf].recs[tr].id, line.trim()); } }
                }
            }
            println!("   строк с этим словом осталось: {texts}");
            app.do_undo();
            assert!(app.files[a].to_bytes() == before, "{item}: отмена вернула не все байты");
        }
    }
}
