//! окно Dialogue: раскладка 1:1 с TES CS (вкладки тем, Info/Response, Speaker Condition, Result)
use super::dialogs::Lay;
use super::i18n::{tl, tld};
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Key, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, TextEdit, Ui, Vec2};
use mfrcs::core::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub const TABS: [&str; 5] = ["Topic", "Voice", "Greeting", "Persuasion", "Journal"];
const TYPES: [(&str, &str); 13] = [("", ""), ("Function", "Function"), ("Global", "Global"), ("Local", "Local"), ("Journal", "Journal"), ("Item", "Item"), ("Dead", "Dead"), ("NotId", "Not ID"), ("NotFaction", "Not Faction"), ("NotClass", "Not Class"), ("NotRace", "Not Race"), ("NotCell", "Not Cell"), ("NotLocal", "Not Local")];
const OPS: [(&str, &str); 6] = [("Equal", "="), ("NotEqual", "!="), ("Greater", ">"), ("GreaterEqual", ">="), ("Less", "<"), ("LessEqual", "<=")];
/// записи, которые можно держать в инвентаре (условие Item)
const ITEM_TAGS: [&[u8; 4]; 13] = [b"MISC", b"WEAP", b"ARMO", b"CLOT", b"BOOK", b"INGR", b"ALCH", b"APPA", b"LOCK", b"PROB", b"REPA", b"LIGH", b"LEVI"];
const FUNCS: [&str; 74] = [
    "ReactionLow", "ReactionHigh", "RankRequirement", "Reputation", "HealthPercent", "PcReputation", "PcLevel", "PcHealthPercent", "PcMagicka", "PcFatigue", "PcStrength", "PcBlock", "PcArmorer", "PcMediumArmor",
    "PcHeavyArmor", "PcBluntWeapon", "PcLongBlade", "PcAxe", "PcSpear", "PcAthletics", "PcEnchant", "PcDestruction", "PcAlteration", "PcIllusion", "PcConjuration", "PcMysticism", "PcRestoration", "PcAlchemy",
    "PcUnarmored", "PcSecurity", "PcSneak", "PcAcrobatics", "PcLightArmor", "PcShortBlade", "PcMarksman", "PcMercantile", "PcSpeechcraft", "PcHandToHand", "PcSex", "PcExpelled", "PcCommonDisease", "PcBlightDisease",
    "PcClothingModifier", "PcCrimeLevel", "SameSex", "SameRace", "SameFaction", "FactionRankDifference", "Detected", "Alarmed", "Choice", "PcIntelligence", "PcWillpower", "PcAgility", "PcSpeed", "PcEndurance",
    "PcPersonality", "PcLuck", "PcCorprus", "Weather", "PcVampire", "Level", "Attacked", "TalkedToPc", "PcHealth", "CreatureTarget", "FriendHit", "Fight", "Hello", "Alarm", "Flee", "ShouldAttack", "Werewolf", "WerewolfKills",
];

pub fn pretty_fn(s: &str) -> String {
    let (pc, rest) = match s.strip_prefix("Pc") { Some(r) if !r.is_empty() && r.chars().next().unwrap().is_uppercase() => (true, r), _ => (false, s) };
    let mut out = String::new();
    for (i, c) in rest.chars().enumerate() { if i > 0 && c.is_uppercase() { out.push(' '); } out.push(c); }
    if pc { format!("PC {out}") } else { out }
}

fn ty_of(t: &str) -> &'static str { TYPES.iter().find(|(k, _)| *k == t).map(|(_, l)| *l).unwrap_or("") }
fn op_of(t: &str) -> &'static str { OPS.iter().find(|(k, _)| *k == t).map(|(_, l)| *l).unwrap_or("=") }
fn fn_for(ty: &str) -> &'static str {
    match ty { "Journal" => "JournalType", "Item" => "ItemType", "Dead" => "DeadType", "NotId" => "NotIdType", "NotClass" => "NotClass", "NotRace" => "NotRace", "NotCell" => "NotCell", "NotFaction" => "NotFaction", _ => "VariableCompare" }
}

fn val_str(v: &Value) -> String {
    let d = &v["data"];
    if v["type"] == "Float" { let f = d.as_f64().unwrap_or(0.0); let s = format!("{:.4}", f); s.trim_end_matches('0').trim_end_matches('.').to_string() } else { d.as_i64().map(|x| x.to_string()).unwrap_or_else(|| d.to_string()) }
}

pub fn filter_text(f: &Value) -> String {
    let ty = w::gs(f, "/filter_type");
    let op = op_of(&w::gs(f, "/comparison"));
    let val = val_str(&f["value"]);
    match ty.as_str() {
        "Function" => format!("{} {op} {val}", pretty_fn(&w::gs(f, "/function"))),
        "NotId" | "NotFaction" | "NotClass" | "NotRace" | "NotCell" | "NotLocal" => format!("{} {} {op} {val}", ty_of(&ty), w::gs(f, "/id")),
        _ => format!("{} {op} {val}", w::gs(f, "/id")),
    }
}

/// длина конца условия « = 0»: число в таблице видно и тогда, когда имя в столбец не влезло
fn value_len(t: &str) -> usize { t.rmatch_indices(' ').nth(1).map_or(0, |(i, _)| t.len() - i) }

pub struct InfoRow { pub id: String, pub text: String, pub disp: i64, pub spk: String, pub faction: String, pub cell: String, pub fv: [String; 6], pub mine: bool, pub deleted: bool }

fn info_row(v: &Value, mine: bool, deleted: bool) -> InfoRow {
    let mut fl: Vec<&Value> = v.get("filters").and_then(|x| x.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    fl.sort_by_key(|f| f.get("index").and_then(|x| x.as_i64()).unwrap_or(0));
    let mut fv: [String; 6] = Default::default();
    for (i, f) in fl.iter().take(6).enumerate() { fv[i] = filter_text(f); }
    InfoRow { id: w::gs(v, "/id"), text: w::gs(v, "/text").replace(['\r', '\n'], " "), disp: w::gi(v, "/data/disposition"), spk: w::gs(v, "/speaker_id"), faction: w::gs(v, "/speaker_faction"), cell: w::gs(v, "/speaker_cell"), fv, mine, deleted }
}

pub struct Work { pub f: usize, pub r: usize, pub id: String, pub v: Value, pub dirty: bool }

pub struct InfoIdx { pub id: String, pub race: String, pub class: String, pub faction: String, pub cell: String, pub sex: i8, pub nots: Vec<(u8, String)> }

/// кто выбран в поле «Filter for»: по этим данным решается, может ли он сказать реплику
#[derive(Clone, Default)]
pub struct Who { pub id: String, pub race: String, pub class: String, pub faction: String, pub female: bool, pub cell: Option<String>, pub creature: bool, pub locals: HashSet<String> }

impl Who {
    /// условия говорящего у реплики подходят выбранному NPC (как фильтр Filter for в TES CS)
    pub fn fits(&self, ix: &InfoIdx) -> bool {
        if !(ix.id.is_empty() || ix.id == self.id) { return false; }
        if !ix.id.is_empty() { return self.nots_ok(ix); }
        if self.creature { return false; }
        (ix.race.is_empty() || ix.race == self.race) && (ix.class.is_empty() || ix.class == self.class) && (ix.faction.is_empty() || ix.faction == self.faction)
            && (ix.sex < 0 || (ix.sex == 1) == self.female)
            && (ix.cell.is_empty() || self.cell.as_ref().map(|c| c.starts_with(&ix.cell)).unwrap_or(true))
            && self.nots_ok(ix)
    }
    fn nots_ok(&self, ix: &InfoIdx) -> bool {
        !ix.nots.iter().any(|(t, v)| match t { b'7' => *v == self.id, b'8' => !self.faction.is_empty() && *v == self.faction, b'9' => *v == self.class, b'A' => *v == self.race, b'B' => self.cell.as_ref().map_or(false, |c| c.starts_with(v.as_str())),
            // Local: у говорящего в скрипте нет такой локальной переменной — реплику он не скажет (так фильтрует TES CS)
            b'3' => !self.locals.contains(v), _ => false })
    }
}

/// условия говорящего из сырой записи INFO
pub fn info_idx(f: &PluginFile, i: usize) -> InfoIdx {
    let mut ix = InfoIdx { id: String::new(), race: String::new(), class: String::new(), faction: String::new(), cell: String::new(), sex: -1, nots: vec![] };
    for (t, d) in raw_subs(f.raw(i)) {
        match t {
            b"ONAM" => ix.id = dec(f.enc, d).to_lowercase(), b"RNAM" => ix.race = dec(f.enc, d).to_lowercase(), b"CNAM" => ix.class = dec(f.enc, d).to_lowercase(),
            b"FNAM" => ix.faction = dec(f.enc, d).to_lowercase(), b"ANAM" => ix.cell = dec(f.enc, d).to_lowercase(),
            b"DATA" => { if d.len() >= 10 { ix.sex = d[9] as i8; } }
            b"SCVR" => { if d.len() > 5 && matches!(d[1], b'3' | b'7' | b'8' | b'9' | b'A' | b'B') { ix.nots.push((d[1], dec(f.enc, &d[5..]).to_lowercase())); } }
            _ => {}
        }
    }
    ix
}

/// состояние одного окна Dialogue: окон может быть несколько, у каждого свои вкладка, тема и выбранная реплика
#[derive(Default)]
pub struct DlView { pub dl: DlState, pub topic: Option<(usize, usize)>, pub topic_infos: Vec<(usize, usize)>, pub info_sel: Option<usize>, pub uid: u64 }

#[derive(Default)]
pub struct DlState {
    pub tab: usize,
    pub topics: Vec<(usize, usize)>,
    pub topics_key: (u64, usize),
    pub filter_for: String,
    pub cell_mode: usize,
    pub only_mod: bool,
    pub rows: Vec<InfoRow>,
    pub rows_key: (Option<(usize, usize)>, u64),
    pub work: Option<Work>,
    pub shared: Vec<String>,
    pub new_topic: Option<String>,
    pub idx: Option<(u64, HashMap<String, Vec<InfoIdx>>)>,
    pub vis: Option<((String, usize, u64), HashSet<String>)>,
    /// выбранный в «Filter for» говорящий (None — фильтра нет)
    pub who: Option<Who>,
    /// реплики, скрытые фильтром «Filter for» (номера в topic_infos)
    pub hide: Vec<bool>,
    /// перейти к этой реплике (ID) после загрузки темы
    pub goto_info: Option<String>,
    /// выделенные реплики (ID), если их больше одной; основная из них - info_sel
    pub multi: HashSet<String>,
    pub goto_n: u8,
    /// окно развернуто на всю рабочую область: прежние положение и размер
    pub maxed: bool,
    pub sound_win: bool,
    pub topic_filter: String,
    pub info_filter: String,
    /// куда идут стрелки вверх/вниз: true — по репликам (последний щелчок был по таблице реплик), false — по темам
    pub infos_focus: bool,
    pub topic_goto: bool,
    /// переименование темы прямо в списке: (файл, запись, текст, кадр первый — поставить фокус)
    pub rename: Option<(usize, usize, String, bool)>,
}

/// щелчок по строке k с Ctrl (добавить или снять) или Shift (от основной реплики до k); возвращает строку, которая станет основной
fn pick_infos(multi: &mut HashSet<String>, rows: &[InfoRow], vis: &[usize], cur: Option<usize>, k: usize, shift: bool) -> Option<usize> {
    let at = |i: usize| vis.iter().position(|&x| x == i);
    let Some((c, t)) = cur.and_then(at).zip(at(k)) else { multi.clear(); return Some(k) };
    if shift {
        *multi = vis[c.min(t)..=c.max(t)].iter().map(|&i| rows[i].id.clone()).collect();
        if multi.len() < 2 { multi.clear(); }
        return None;
    }
    if multi.is_empty() { multi.insert(rows[vis[c]].id.clone()); }
    if !multi.remove(&rows[k].id) { multi.insert(rows[k].id.clone()); return Some(k); }
    // снята основная реплика: её место занимает другая выделенная
    let rest = vis.iter().copied().find(|&i| multi.contains(&rows[i].id));
    if multi.len() < 2 { multi.clear(); return rest; }
    if c == t { rest } else { None }
}

/// убрать у реплики все условия говорящего: ID, раса, пол, класс, фракция, ранг, ячейка, фракция и ранг игрока, Disp, функции и переменные
fn blank_speaker(v: &mut Value) {
    for k in ["speaker_id", "speaker_race", "speaker_class", "speaker_faction", "speaker_cell", "player_faction"] { v[k] = "".into(); }
    v["filters"] = json!([]);
    if let Some(d) = v.get_mut("data").and_then(|d| d.as_object_mut()) {
        d.insert("disposition".into(), json!(0));
        d.insert("speaker_rank".into(), json!(-1));
        d.insert("player_rank".into(), json!(-1));
        d.insert("speaker_sex".into(), json!("Any"));
    }
}

pub(super) fn raw_subs<'a>(raw: &'a [u8]) -> Vec<(&'a [u8], &'a [u8])> {
    let mut out = vec![];
    let mut q = 16;
    while q + 8 <= raw.len() {
        let l = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
        let e = (q + 8 + l).min(raw.len());
        out.push((&raw[q..q + 4], &raw[q + 8..e]));
        q += 8 + l;
    }
    out
}

pub(super) fn dec(enc: &'static encoding_rs::Encoding, b: &[u8]) -> String {
    let b = match b.iter().position(|&c| c == 0) { Some(p) => &b[..p], None => b };
    enc.decode_without_bom_handling(b).0.to_string()
}

/// тип темы по сырой записи DIAL
pub(super) fn dial_type(raw: &[u8]) -> usize {
    for (t, d) in raw_subs(raw) { if t == b"DATA" { return d.first().map(|&x| x as usize).unwrap_or(0); } }
    0
}

/// функции условий в алфавитном порядке подписей (как их видит пользователь)
pub(super) fn funcs_sorted() -> Vec<&'static str> {
    let mut v = FUNCS.to_vec();
    v.sort_by_key(|f| pretty_fn(f).to_lowercase());
    v
}

/// источник света, который можно взять в инвентарь (флаг CAN_CARRY в LHDT)
pub(super) fn light_can_carry(raw: &[u8]) -> bool {
    raw_subs(raw).into_iter().any(|(t, d)| t == b"LHDT" && d.len() >= 24 && u32::from_le_bytes([d[20], d[21], d[22], d[23]]) & 0x2 != 0)
}

impl App {
    /// списки для условий реплик, которых нет среди простых списков по типу записи; кэшируются вместе с ids()
    fn ids_custom(&mut self, key: &str, build: impl FnOnce(&App) -> Vec<String>) -> std::rc::Rc<Vec<String>> {
        if let Some(v) = self.idcache.get(key) { return v.clone(); }
        let mut out = build(self);
        out.sort_by_key(|s| s.to_lowercase());
        out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let rc = std::rc::Rc::new(out);
        self.idcache.insert(key.to_string(), rc.clone());
        rc
    }

    /// темы журнала (DIAL с типом Journal) для условия Journal
    pub(super) fn ids_journal(&mut self) -> std::rc::Rc<Vec<String>> {
        self.ids_custom("DIAL:journal", |app| {
            app.by_type.get(b"DIAL").map(|v| &v[..]).unwrap_or(&[]).iter()
                .filter(|&&(f, r)| { let rec = &app.files[f].recs[r]; !rec.deleted() && !rec.id.is_empty() && dial_type(app.files[f].raw(r)) == 4 })
                .map(|&(f, r)| app.files[f].recs[r].id.clone()).collect()
        })
    }

    /// предметы для условия Item: всё, что можно положить в инвентарь (свет — только переносной)
    pub(super) fn ids_items(&mut self) -> std::rc::Rc<Vec<String>> {
        self.ids_custom("ITEMS:carry", |app| {
            let mut out = vec![];
            for tag in ITEM_TAGS {
                for &(f, r) in app.by_type.get(tag).map(|v| &v[..]).unwrap_or(&[]) {
                    let rec = &app.files[f].recs[r];
                    if rec.deleted() || rec.id.is_empty() { continue; }
                    if tag == b"LIGH" && !light_can_carry(app.files[f].raw(r)) { continue; }
                    out.push(rec.id.clone());
                }
            }
            out
        })
    }

    /// локальные переменные всех загруженных скриптов для условий Local и Not Local (как список в TES CS)
    pub(super) fn ids_locals(&mut self) -> std::rc::Rc<Vec<String>> {
        self.ids_custom("SCPT:locals", |app| {
            let mut out = vec![];
            for &(f, r) in app.by_type.get(b"SCPT").map(|v| &v[..]).unwrap_or(&[]) {
                let file = &app.files[f];
                if file.recs[r].deleted() { continue; }
                for (t, d) in raw_subs(file.raw(r)) {
                    if t == b"SCVR" { for n in d.split(|&b| b == 0) { if !n.is_empty() { out.push(dec(file.enc, n)); } } }
                }
            }
            out
        })
    }

    fn dl_topics(&mut self) {
        let key = (self.gen, self.dl.tab);
        if self.dl.topics_key == key && !self.dl.topics.is_empty() { return; }
        self.dl.topics_key = key;
        let t = self.dl.tab;
        let v: Vec<(usize, usize)> = self.by_type.get(b"DIAL").map(|l| l.iter().copied().filter(|&(f, r)| !self.files[f].recs[r].deleted() && dial_type(self.files[f].raw(r)) == t).collect()).unwrap_or_default();
        self.dl.topics = v;
    }

    /// индекс «кто говорит»: тема -> условия реплик (по сырым подзаписям INFO)
    fn dl_index(&mut self) {
        if matches!(&self.dl.idx, Some((g, _)) if *g == self.gen) { return; }
        let mut m: HashMap<String, Vec<InfoIdx>> = HashMap::new();
        for f in self.files.iter() {
            let mut cur = String::new();
            for i in f.order() {
                if i == 0 { continue; }
                let r = &f.recs[i];
                if &r.tag == b"DIAL" { cur = r.id.clone(); }
                else if &r.tag == b"INFO" && !cur.is_empty() && !r.hidden {
                    m.entry(cur.clone()).or_default().push(info_idx(f, i));
                }
            }
        }
        self.dl.idx = Some((self.gen, m));
    }

    /// первая ячейка, где стоит объект с таким ID
    fn first_ref_cell(&self, id: &str) -> Option<String> {
        let want = id.to_lowercase();
        for &(f, r) in self.by_type.get(b"CELL")? {
            let file = &self.files[f];
            let mut after = false;
            for (t, d) in raw_subs(file.raw(r)) {
                if t == b"FRMR" { after = true; }
                if after && t == b"NAME" && dec(file.enc, d).to_lowercase() == want { return Some(file.recs[r].id.to_lowercase()); }
            }
        }
        None
    }

    /// какие темы доступны выбранному NPC (поле «Filter for»)
    fn dl_visible(&mut self) {
        let key = (self.dl.filter_for.clone(), self.dl.cell_mode, self.gen);
        if matches!(&self.dl.vis, Some((k, _)) if *k == key) { return; }
        let who = self.dl.filter_for.trim().to_lowercase();
        self.dl.rows_key = (None, u64::MAX);
        if who.is_empty() { self.dl.vis = None; self.dl.who = None; return; }
        self.dl_index();
        let mut wh = Who { id: who.clone(), ..Default::default() };
        if let Some(&(f, r)) = self.win.get(&("NPC_".to_string(), who.clone())) {
            let file = &self.files[f];
            for (t, d) in raw_subs(file.raw(r)) { match t { b"RNAM" => wh.race = dec(file.enc, d).to_lowercase(), b"CNAM" => wh.class = dec(file.enc, d).to_lowercase(), b"ANAM" => wh.faction = dec(file.enc, d).to_lowercase(), b"FLAG" => wh.female = d.first().map_or(false, |b| b & 1 == 1), _ => {} } }
        } else if self.win.contains_key(&("CREA".to_string(), who.clone())) { wh.creature = true; }
        // локальные переменные скрипта говорящего (для условий Local)
        let scr = ["NPC_", "CREA"].iter().find_map(|t| self.win.get(&(t.to_string(), who.clone())).copied()).and_then(|(f, r)| {
            let file = &self.files[f];
            raw_subs(file.raw(r)).into_iter().find(|(t, _)| *t == b"SCRI").map(|(_, d)| dec(file.enc, d).trim_end_matches('\0').to_lowercase())
        });
        if let Some(sid) = scr.filter(|s| !s.is_empty()) {
            if let Some(&(f, r)) = self.win.get(&("SCPT".to_string(), sid)) {
                let file = &self.files[f];
                for (t, d) in raw_subs(file.raw(r)) { if t == b"SCVR" { for n in d.split(|&b| b == 0) { if !n.is_empty() { wh.locals.insert(dec(file.enc, n).to_lowercase()); } } } }
            }
        }
        wh.cell = if self.dl.cell_mode == 0 { self.first_ref_cell(&who) } else { None };
        let mut set = HashSet::new();
        if let Some((_, m)) = &self.dl.idx { for (t, v) in m { if v.iter().any(|ix| wh.fits(ix)) { set.insert(t.clone()); } } }
        self.dl.who = Some(wh);
        self.dl.vis = Some((key, set));
    }

    pub fn dl_flush(&mut self) -> bool {
        let Some(wk) = self.dl.work.take() else { return true };
        if !wk.dirty { return true; }
        // пустая реплика в игре не работает (CS об этом молчит); у дневника пустой текст допустим
        if w::gs(&wk.v, "/text").trim().is_empty() {
            let journal = self.topic.and_then(|(tf, tr)| self.files[tf].record_json(tr).ok()).map_or(false, |t| w::gs(&t, "/dialogue_type") == "Journal");
            if !journal { self.log((if super::i18n::is_ru() { "Предупреждение: у реплики пустой текст, в игре такая реплика не работает (нужен неразрывный пробел или текст)." } else { "Warning: the response text is empty; such a response does not work in the game (use a non-breaking space or text)." })); }
        }
        if self.edit_commit(wk.f, wk.r, wk.v.clone()).is_some() {
            if let Some((tf, tr)) = self.topic { self.load_topic(tf, tr); }
            self.info_sel = self.topic_infos.iter().position(|&(f, r)| self.files[f].recs[r].id == wk.id);
            self.dl.rows_key = (None, 0);
            true
        } else {
            self.dl.work = Some(wk);
            false
        }
    }

    fn dl_select(&mut self, i: usize) {
        let target = self.topic_infos.get(i).map(|&(f, r)| self.files[f].recs[r].id.clone());
        if !self.dl_flush() { return; }
        let Some(target) = target else { return };
        let Some(i) = self.topic_infos.iter().position(|&(f, r)| self.files[f].recs[r].id == target) else { return };
        self.info_sel = Some(i);
        self.load_work();
    }

    /// после массовой правки: заново прочитать реплики открытой темы и рабочую копию
    pub fn load_topic_again(&mut self) {
        let sel_id = self.info_sel.and_then(|i| self.topic_infos.get(i).map(|&(f, r)| self.files[f].recs[r].id.clone()));
        if let Some((tf, tr)) = self.topic { self.load_topic(tf, tr); }
        self.info_sel = sel_id.and_then(|id| self.topic_infos.iter().position(|&(f, r)| self.files[f].recs[r].id == id));
        self.dl.rows_key = (None, 0);
        self.load_work();
    }

    pub fn dl_reload_work(&mut self) { self.load_work(); }
    fn load_work(&mut self) {
        self.dl.work = None;
        self.dl.shared.clear();
        let Some(i) = self.info_sel else { return };
        let Some(&(f, r)) = self.topic_infos.get(i) else { return };
        if let Ok(v) = self.files[f].record_json(r) { self.dl.work = Some(Work { f, r, id: w::gs(&v, "/id"), v, dirty: false }); }
    }

    fn dl_rows(&mut self) {
        let key = (self.topic, self.gen);
        if self.dl.rows_key == key { return; }
        self.dl.rows_key = key;
        let a = self.active;
        self.dl.rows = self.topic_infos.iter().map(|&(f, r)| {
            let rec = &self.files[f].recs[r];
            match self.files[f].record_json(r) { Ok(v) => info_row(&v, Some(f) == a, rec.deleted()), Err(_) => InfoRow { id: rec.id.clone(), text: String::new(), disp: 0, spk: String::new(), faction: String::new(), cell: String::new(), fv: Default::default(), mine: false, deleted: false } }
        }).collect();
        // «Filter for»: в темах, приветствиях и убеждении видны только реплики, которые выбранный NPC может сказать (как в TES CS)
        let filt = matches!(self.dl.tab, 0 | 2 | 3);
        self.dl.hide = match (&self.dl.who, filt) {
            (Some(wh), true) => self.topic_infos.iter().map(|&(f, r)| !wh.fits(&info_idx(&self.files[f], r))).collect(),
            _ => vec![false; self.topic_infos.len()],
        };
    }

    pub fn load_topic(&mut self, file: usize, rec: usize) {
        let id = |x: &App, t: Option<(usize, usize)>| t.and_then(|(f, r)| x.files.get(f).and_then(|f| f.recs.get(r)).map(|r| r.id.clone()));
        if id(self, self.topic) != id(self, Some((file, rec))) { self.dl.multi.clear(); }
        self.topic = Some((file, rec));
        self.info_sel = None;
        self.dl.rows_key = (None, 0);
        self.topic_infos = self.topic_list(file, rec);
    }

    /// реплики темы из всех загруженных файлов (победители), в порядке цепочки prev_id / next_id
    pub fn topic_list(&self, file: usize, rec: usize) -> Vec<(usize, usize)> {
        let key = &self.files[file].recs[rec].id;
        let mut out: Vec<(usize, usize)> = vec![];
        let mut pos: HashMap<String, usize> = HashMap::new();
        for (fi, f) in self.files.iter().enumerate() {
            let mut cur = String::new();
            for i in f.order() {
                if i == 0 { continue; }
                let r = &f.recs[i];
                if &r.tag == b"DIAL" { cur = r.id.clone(); }
                else if &r.tag == b"INFO" && &cur == key && !r.hidden {
                    if let Some(&p) = pos.get(&r.id) { out[p] = (fi, i); } else { pos.insert(r.id.clone(), out.len()); out.push((fi, i)); }
                }
            }
        }
        self.chain_order(out)
    }

    /// реплика уходит из плагина совсем (новая или вырезанная): соседи по цепочке связываются друг с другом, как делает TES CS.
    /// Если в мастере есть реплика с тем же ID, она вернется на свое место, и цепочку трогать нельзя
    pub fn info_unlink(&mut self, f: usize, r: usize) {
        if &self.files[f].recs[r].tag != b"INFO" { return; }
        let id = self.files[f].recs[r].id.clone();
        if self.files.iter().enumerate().any(|(fi, fl)| fi != f && fl.recs.iter().any(|x| &x.tag == b"INFO" && x.id == id && !x.hidden)) { return; }
        let Ok(v) = self.files[f].record_json(r) else { return };
        let (pid, nid) = (w::gs(&v, "/prev_id"), w::gs(&v, "/next_id"));
        let ord = self.files[f].order();
        let Some(pos) = ord.iter().position(|&i| i == r) else { return };
        let Some(d) = ord[..pos].iter().rev().copied().find(|&i| &self.files[f].recs[i].tag == b"DIAL") else { return };
        let list = self.topic_list(f, d);
        for (nb, key, val) in [(&pid, "next_id", &nid), (&nid, "prev_id", &pid)] {
            if nb.is_empty() { continue; }
            let Some(&(nf, nr)) = list.iter().find(|&&(a, b)| self.files[a].recs[b].id == *nb) else { continue };
            let Ok(mut x) = self.files[nf].record_json(nr) else { continue };
            if w::gs(&x, &format!("/{key}")) == id { x[key] = val.clone().into(); self.edit_commit(nf, nr, x); }
        }
    }

    /// после удаления, отмены, очистки: все окна Dialogue заново читают свою тему (выбор строки сохраняется, если она осталась)
    pub fn dl_refresh_all(&mut self) { self.dl_each(|a| a.dl_refresh()); }
    fn dl_refresh(&mut self) {
        if let Some((tf, tr)) = self.topic {
            if let Some(rec) = self.files.get(tf).and_then(|f| f.recs.get(tr)).filter(|rec| rec.hidden) {
                self.topic = self.win.get(&mfrcs::core::key_of(rec)).copied().or(self.topic);
            }
        }
        let ok = self.topic.map_or(false, |(tf, tr)| tf < self.files.len() && tr < self.files[tf].recs.len() && !self.files[tf].recs[tr].hidden && &self.files[tf].recs[tr].tag == b"DIAL");
        if ok { self.load_topic_again(); } else { self.topic = None; self.topic_infos.clear(); self.info_sel = None; self.dl.work = None; self.dl.rows_key = (None, u64::MAX); }
        self.dl.topics_key = (u64::MAX, usize::MAX);
    }

    pub fn dl_swap(&mut self, v: &mut DlView) {
        std::mem::swap(&mut self.dl, &mut v.dl);
        std::mem::swap(&mut self.topic, &mut v.topic);
        std::mem::swap(&mut self.topic_infos, &mut v.topic_infos);
        std::mem::swap(&mut self.info_sel, &mut v.info_sel);
        std::mem::swap(&mut self.dl_uid, &mut v.uid);
    }
    /// выполнить для каждого окна Dialogue (и для того, что рисуется сейчас)
    pub fn dl_each(&mut self, mut f: impl FnMut(&mut App)) {
        f(self);
        let keys: Vec<u64> = self.dl_views.keys().copied().collect();
        for k in keys {
            let Some(mut v) = self.dl_views.remove(&k) else { continue };
            self.dl_swap(&mut v); f(self); self.dl_swap(&mut v);
            self.dl_views.insert(k, v);
        }
    }
    /// выполнить в состоянии окна Dialogue с этим uid
    pub fn with_dl<R>(&mut self, uid: u64, f: impl FnOnce(&mut App) -> R) -> R {
        let mut v = self.dl_views.remove(&uid).unwrap_or_else(|| DlView { uid, ..Default::default() });
        self.dl_swap(&mut v);
        let r = f(self);
        self.dl_swap(&mut v);
        self.dl_views.insert(uid, v);
        r
    }

    /// новое окно Dialogue; `who` — сразу с фильтром по NPC, `info` — открыть на этой реплике (INFO) или теме (DIAL)
    pub fn open_dialogue_win(&mut self, who: Option<&str>, at: Option<(usize, usize)>) -> u64 {
        let uid = self.next_uid;
        self.open_dlg("Dialogue", [1300.0, 897.0], Kind::Dialogue);
        let mut v = DlView { uid, ..Default::default() };
        if let Some(w) = who { v.dl.filter_for = w.to_string(); }
        self.dl_views.insert(uid, v);
        if let Some((f, r)) = at { self.with_dl(uid, |a| a.dl_goto(f, r)); }
        uid
    }

    /// перейти к реплике или теме: нужная вкладка, тема в списке и строка в таблице
    pub fn dl_goto(&mut self, f: usize, r: usize) {
        let tag = self.files[f].recs[r].tag;
        let (d, info) = if &tag == b"DIAL" { (r, None) } else {
            let ord = self.files[f].order();
            let Some(pos) = ord.iter().position(|&i| i == r) else { return };
            let Some(d) = ord[..pos].iter().rev().copied().find(|&i| &self.files[f].recs[i].tag == b"DIAL") else { return };
            (d, Some(self.files[f].recs[r].id.clone()))
        };
        // тема — победитель с таким ID (запись плагина, если он ее меняет)
        let did = self.files[f].recs[d].id.clone();
        let (df, dr) = self.find_winner(b"DIAL", &did).unwrap_or((f, d));
        if !self.dl_flush() { return; }
        self.dl.tab = dial_type(self.files[df].raw(dr)).min(4);
        self.dl.topics_key = (0, 99);
        self.dl.topic_filter.clear();
        self.dl.info_filter.clear();
        self.load_topic(df, dr);
        self.dl.topic_goto = true;
        if let Some(id) = info {
            if let Some(p) = self.topic_infos.iter().position(|&(a, b)| self.files[a].recs[b].id == id) {
                self.info_sel = Some(p);
                self.dl.infos_focus = true;
                self.dl.goto_info = Some(id);
                self.dl.goto_n = 4;
                self.load_work();
            }
        }
    }

    /// порядок реплик темы по цепочке prev_id / next_id (так их расставляет движок); если цепочка неполная, остаётся порядок файлов
    fn chain_order(&self, out: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
        let meta: Vec<(String, String, String)> = out.iter().map(|&(f, r)| match self.files[f].record_json(r) {
            Ok(v) => (w::gs(&v, "/id"), w::gs(&v, "/prev_id"), w::gs(&v, "/next_id")),
            Err(_) => (self.files[f].recs[r].id.clone(), String::new(), String::new()),
        }).collect();
        let idx: HashMap<&str, usize> = meta.iter().enumerate().map(|(i, m)| (m.0.as_str(), i)).collect();
        let mut seen = vec![false; out.len()];
        let mut res = Vec::with_capacity(out.len());
        for h in 0..out.len() {
            if seen[h] || (!meta[h].1.is_empty() && idx.contains_key(meta[h].1.as_str())) { continue; }
            let mut cur = h;
            loop {
                if seen[cur] { break; }
                seen[cur] = true; res.push(out[cur]);
                match idx.get(meta[cur].2.as_str()) { Some(&n) if !meta[cur].2.is_empty() => cur = n, _ => break }
            }
        }
        for i in 0..out.len() { if !seen[i] { res.push(out[i]); } }
        res
    }

    /// переставить выбранную реплику выше или ниже: меняются ссылки prev_id / next_id у соседних реплик (как в CS)
    pub fn dl_move_info(&mut self, up: bool) {
        if !self.dl_flush() { return; }
        let Some(i) = self.info_sel else { return };
        let n = self.topic_infos.len();
        let j = if up { match i.checked_sub(1) { Some(j) => j, None => return } } else { i + 1 };
        if j >= n { return; }
        let (lo, hi) = (i.min(j), i.max(j));
        let id_of = |this: &Self, k: usize| -> String { let (f, r) = this.topic_infos[k]; this.files[f].recs[r].id.clone() };
        let (xid, yid) = (id_of(self, lo), id_of(self, hi));
        let pid = if lo > 0 { id_of(self, lo - 1) } else { String::new() };
        let nid = if hi + 1 < n { id_of(self, hi + 1) } else { String::new() };
        let moved = id_of(self, i);
        // новая последовательность: P, Y, X, N
        let mut edits: Vec<(usize, &str, String, &str, String)> = vec![];
        edits.push((hi, "prev_id", pid.clone(), "next_id", xid.clone()));
        edits.push((lo, "prev_id", yid.clone(), "next_id", nid.clone()));
        let mut list: Vec<(usize, Option<String>, Option<String>)> = edits.iter().map(|e| (e.0, Some(e.2.clone()), Some(e.4.clone()))).collect();
        if lo > 0 { list.push((lo - 1, None, Some(yid.clone()))); }
        if hi + 1 < n { list.push((hi + 1, Some(xid.clone()), None)); }
        for (k, prev, next) in list {
            let (f, r) = self.topic_infos[k];
            let Ok(mut v) = self.files[f].record_json(r) else { continue };
            let (op, on) = (w::gs(&v, "/prev_id"), w::gs(&v, "/next_id"));
            if let Some(p) = &prev { v["prev_id"] = p.clone().into(); }
            if let Some(nx) = &next { v["next_id"] = nx.clone().into(); }
            if w::gs(&v, "/prev_id") != op || w::gs(&v, "/next_id") != on { self.edit_commit(f, r, v); }
        }
        if let Some((tf, tr)) = self.topic { self.load_topic(tf, tr); }
        self.info_sel = self.topic_infos.iter().position(|&(f, r)| self.files[f].recs[r].id == moved);
        self.load_work();
        self.dl.rows_key = (None, 0);
    }


    /// новая реплика: `before` — выше строки i, иначе ниже; `mode`: 0 — пустая (как New в TES CS), 1 — с условиями говорящего строки i, 2 — копия строки i целиком
    pub fn info_insert(&mut self, i: usize, before: bool, mode: u8) {
        // новая реплика и правка ссылок соседей отменяются одним Ctrl+Z
        let grp = self.new_undo_group();
        let prev = std::mem::replace(&mut self.undo_group, grp);
        self.info_insert_in(i, before, mode);
        self.undo_group = prev;
    }
    fn info_insert_in(&mut self, i: usize, before: bool, mode: u8) {
        let copy = mode == 2;
        let Some(a) = self.active_or_new() else { self.log((if super::i18n::is_ru() { "Нет загруженных файлов" } else { "No files loaded" })); return };
        let Some(&(f, r)) = self.topic_infos.get(i) else { return };
        let Ok(mut v) = self.files[f].record_json(r) else { return };
        let sel_id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let (k_this, k_other) = if before { ("prev_id", "next_id") } else { ("next_id", "prev_id") };
        let old_nb = v.get(k_this).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
        let mut nid = format!("{}", (t % 90_000_000_000_000_000_000u128) + 1_000_000_000_000_000_000u128);
        while self.files.iter().any(|fl| fl.recs.iter().any(|x| &x.tag == b"INFO" && x.id == nid)) { nid = (nid.parse::<u128>().unwrap_or(0) + 1).to_string(); }
        let mut nv = v.clone();
        nv["id"] = nid.clone().into();
        nv[k_other] = sel_id.clone().into();
        nv[k_this] = old_nb.clone().into();
        self.as_topic(&mut nv);
        if !copy {
            nv["text"] = "".into();
            nv["flags"] = "".into();
            nv["script_text"] = "".into();
            nv["sound_path"] = "".into();
            if let Some(o) = nv.as_object_mut() { o.remove("quest_state"); }
            if mode == 0 { blank_speaker(&mut nv); }
        }
        let at = if f == a { self.files[a].insert_new_front(r, nv) } else {
            // реплика из мастера: опора — ближайшая запись активного файла
            let anchor = self.info_anchor(a);
            self.files[a].insert_new(anchor, nv)
        };
        let Ok(n) = at else { self.log((if super::i18n::is_ru() { "Ошибка создания реплики" } else { "Failed to create the response" })); return };
        self.undo.push(Undo { grp: self.undo_group, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } });
        v[k_this] = nid.clone().into();
        self.edit_commit(f, r, v);
        if !old_nb.is_empty() {
            if let Some(&(nf, nr)) = self.topic_infos.iter().find(|&&(ff, rr)| self.files[ff].recs[rr].id == old_nb) {
                if let Ok(mut nx) = self.files[nf].record_json(nr) { nx[k_other] = nid.clone().into(); self.edit_commit(nf, nr, nx); }
            }
        }
        self.rebuild();
        if let Some((tf, tr)) = self.topic { self.load_topic(tf, tr); }
        if let Some(p) = self.topic_infos.iter().position(|&(ff, rr)| self.files[ff].recs[rr].id == nid) { self.info_sel = Some(p); self.load_work(); }
        self.dl.rows_key = (None, 0);
        let ru = super::i18n::is_ru();
        self.log(match mode { 2 => if ru { "Реплика скопирована" } else { "Response copied" }, 1 => if ru { "Добавлена реплика с условиями выбранной строки" } else { "Response with the row's conditions added" }, _ => if ru { "Добавлена пустая реплика" } else { "Empty response added" } });
    }

    /// тип реплики — как у открытой темы: образец мог быть из журнала
    fn as_topic(&self, v: &mut Value) {
        if let Some((f, r)) = self.topic { v["data"]["dialogue_type"] = TABS[dial_type(self.files[f].raw(r)).min(4)].into(); }
    }

    /// первая реплика в теме без реплик: шаблон — любая реплика из загруженных файлов
    pub fn new_info_in_empty_topic(&mut self) {
        let Some(a) = self.active_or_new() else { self.log((if super::i18n::is_ru() { "Нет загруженных файлов" } else { "No files loaded" })); return };
        let mut tpl: Option<Value> = None;
        'o: for fl in self.files.iter() { for (ri, x) in fl.recs.iter().enumerate() { if &x.tag == b"INFO" && !x.hidden { if let Ok(v) = fl.record_json(ri) { tpl = Some(v); break 'o; } } } }
        let Some(mut nv) = tpl else { self.log((if super::i18n::is_ru() { "Нет образца реплики" } else { "No response template" })); return };
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
        let mut nid = format!("{}", (t % 90_000_000_000_000_000_000u128) + 1_000_000_000_000_000_000u128);
        while self.files.iter().any(|fl| fl.recs.iter().any(|x| &x.tag == b"INFO" && x.id == nid)) { nid = (nid.parse::<u128>().unwrap_or(0) + 1).to_string(); }
        nv["id"] = nid.clone().into();
        for k in ["prev_id", "next_id", "text", "flags", "script_text", "sound_path"] { nv[k] = "".into(); }
        if let Some(o) = nv.as_object_mut() { o.remove("quest_state"); }
        blank_speaker(&mut nv);
        self.as_topic(&mut nv);
        let anchor = self.info_anchor(a);
        let Ok(n) = self.files[a].insert_new(anchor, nv) else { self.log((if super::i18n::is_ru() { "Ошибка создания реплики" } else { "Failed to create the response" })); return };
        self.undo.push(Undo { grp: self.undo_group, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } });
        self.rebuild();
        if let Some((tf, tr)) = self.topic { self.load_topic(tf, tr); }
        if let Some(p) = self.topic_infos.iter().position(|&(ff, rr)| self.files[ff].recs[rr].id == nid) { self.info_sel = Some(p); self.load_work(); }
        self.dl.rows_key = (None, 0);
        self.log((if super::i18n::is_ru() { "Добавлена пустая реплика" } else { "Empty response added" }));
    }

    fn dl_shared(&mut self) {
        let Some(wk) = &self.dl.work else { return };
        let v = wk.v.clone();
        let (sid, srace, sclass, sfac) = (w::gs(&v, "/speaker_id").to_lowercase(), w::gs(&v, "/speaker_race").to_lowercase(), w::gs(&v, "/speaker_class").to_lowercase(), w::gs(&v, "/speaker_faction").to_lowercase());
        let sex = w::gs(&v, "/data/speaker_sex");
        let nots: Vec<(String, String)> = v.get("filters").and_then(|x| x.as_array()).map(|a| a.iter().map(|f| (w::gs(f, "/filter_type"), w::gs(f, "/id").to_lowercase())).collect()).unwrap_or_default();
        let mut out = vec![];
        if !sid.is_empty() { out.push(w::gs(&v, "/speaker_id")); }
        else if let Some(l) = self.by_type.get(b"NPC_") {
            for &(f, r) in l {
                let file = &self.files[f];
                let (mut race, mut class, mut fac, mut fem) = (String::new(), String::new(), String::new(), false);
                for (t, d) in raw_subs(file.raw(r)) { match t { b"RNAM" => race = dec(file.enc, d).to_lowercase(), b"CNAM" => class = dec(file.enc, d).to_lowercase(), b"ANAM" => fac = dec(file.enc, d).to_lowercase(), b"FLAG" => fem = d.first().map(|b| b & 1 == 1).unwrap_or(false), _ => {} } }
                let id = file.recs[r].id.to_lowercase();
                if (!srace.is_empty() && srace != race) || (!sclass.is_empty() && sclass != class) || (!sfac.is_empty() && sfac != fac) { continue; }
                if (sex == "Male" && fem) || (sex == "Female" && !fem) { continue; }
                if nots.iter().any(|(t, i)| (t == "NotId" && *i == id) || (t == "NotRace" && *i == race) || (t == "NotClass" && *i == class) || (t == "NotFaction" && *i == fac)) { continue; }
                out.push(file.recs[r].id.clone());
                if out.len() >= 3000 { break; }
            }
        }
        self.dl.shared = out;
    }

    /// есть ли файл звука реплики и подсказка к кнопке; диск проверяется не чаще раза в две секунды
    fn dl_sound_state(&mut self, ctx: &egui::Context, sound: &str) -> (bool, String) {
        let id = egui::Id::new("dl_sound_state");
        let now = ctx.input(|i| i.time);
        if let Some((path, at, found, hint)) = ctx.data(|d| d.get_temp::<(String, f64, bool, String)>(id)) {
            if path == sound && now - at < 2.0 { return (found, hint); }
        }
        let found = super::pluginchecks::sound_exists(&mut self.assets, sound);
        let mut hint = format!("Sound\\{sound}");
        if !found {
            hint = format!("{hint}\n{}", tl("Missing sound file"));
            let alt = sound.rsplit_once('.').map(|(stem, _)| format!("{stem}.mp3")).filter(|alt| !alt.eq_ignore_ascii_case(sound));
            if let Some(alt) = alt { if super::pluginchecks::sound_exists(&mut self.assets, &alt) { hint = format!("{hint}\n{} {alt}", tl("OpenMW playback fallback:")); } }
        }
        ctx.data_mut(|d| d.insert_temp(id, (sound.to_string(), now, found, hint.clone())));
        (found, hint)
    }

    fn dl_errors(&mut self) {
        let Some(wk) = &self.dl.work else { return };
        let v = &wk.v;
        let mut lines = vec![];
        let text = w::gs(v, "/text");
        if text.chars().count() > 512 { lines.push((if super::i18n::is_ru() { format!("Текст длиннее 512 символов ({})", text.chars().count()) } else { format!("Text is longer than 512 characters ({})", text.chars().count()) })); }
        if text.matches('{').count() != text.matches('}').count() { lines.push((if super::i18n::is_ru() { "Несовпадающие скобки { } в тексте" } else { "Unbalanced braces { } in the text" }).into()); }
        if text.matches('@').count() != text.matches('#').count() { lines.push((if super::i18n::is_ru() { "Несовпадающие знаки ссылок @ # в тексте" } else { "Unbalanced link marks @ # in the text" }).into()); }
        let has = |tags: &[&[u8; 4]], id: &str| id.is_empty() || tags.iter().any(|t| self.win.contains_key(&(String::from_utf8_lossy(&t[..]).to_string(), id.to_lowercase())));
        for (p, tags, name) in [("/speaker_id", &[b"NPC_", b"CREA"][..], (if super::i18n::is_ru() { "NPC/существо" } else { "NPC/creature" })), ("/speaker_race", &[b"RACE"][..], (if super::i18n::is_ru() { "раса" } else { "race" })), ("/speaker_class", &[b"CLAS"][..], (if super::i18n::is_ru() { "класс" } else { "class" })), ("/speaker_faction", &[b"FACT"][..], (if super::i18n::is_ru() { "фракция" } else { "faction" })), ("/player_faction", &[b"FACT"][..], (if super::i18n::is_ru() { "фракция игрока" } else { "PC faction" }))] {
            let id = w::gs(v, p);
            if !has(tags, &id) { lines.push((if super::i18n::is_ru() { format!("Нет такого ({name}): {id}") } else { format!("No such object ({name}): {id}") })); }
        }
        if let Some(a) = v.get("filters").and_then(|x| x.as_array()) {
            for f in a {
                let ty = w::gs(f, "/filter_type");
                let id = w::gs(f, "/id");
                let ok = match ty.as_str() { "Global" => has(&[b"GLOB"], &id), "Journal" => has(&[b"DIAL"], &id), "Item" => has(&[b"MISC", b"WEAP", b"ARMO", b"CLOT", b"BOOK", b"INGR", b"ALCH", b"APPA", b"LOCK", b"PROB", b"REPA", b"LIGH", b"LEVI"], &id), "Dead" | "NotId" => has(&[b"NPC_", b"CREA"], &id), "NotFaction" => has(&[b"FACT"], &id), "NotClass" => has(&[b"CLAS"], &id), "NotRace" => has(&[b"RACE"], &id), _ => true };
                if !ok { lines.push((if super::i18n::is_ru() { format!("Условие «{}»: нет объекта {id}", filter_text(f)) } else { format!("Condition «{}»: object {id} does not exist", filter_text(f)) })); }
            }
        }
        // скрипт результата: компилируем (Choice пропускаем; локальные переменные говорящего неизвестны, поэтому «Unknown identifier» в set/if не считаем ошибкой)
        let st = w::gs(v, "/script_text");
        if !st.trim().is_empty() {
            let body: String = st.lines().filter(|l| !l.trim_start().to_lowercase().starts_with("choice")).collect::<Vec<_>>().join("\n");
            if let Err(e) = self.compile_text(&body) {
                let ln = body.lines().nth(e.line.saturating_sub(1)).unwrap_or("").trim().to_string();
                let low = ln.to_lowercase();
                let soft = e.msg.starts_with("Unknown identifier") && ["set ", "if ", "elseif ", "while "].iter().any(|k| low.starts_with(k));
                if !soft { lines.push(format!("{} {}: {}", tl("Result script, line"), e.line, e.msg)); if !ln.is_empty() { lines.push(format!("    {ln}")); } }
            }
        }
        if lines.is_empty() { lines.push(tl("No errors found").to_string()); }
        self.open_dlg("Error Check Results", [560.0, 300.0], Kind::Info(lines));
    }

    /// возвращает true, когда окно нужно закрыть
    pub fn dialogue_ui(&mut self, ui: &mut Ui) -> bool {
        const BW: f32 = 2000.0;
        const BH: f32 = 1380.0;
        let l = Lay::begin(ui, [BW, BH], 40.0);
        let sx = ui.available_rect_before_wrap().width() / BW;
        let _ = sx;
        self.dl_topics();
        self.dl_visible();
        self.dl_rows();
        // у каждого окна Dialogue свои ключи таблиц (окон может быть несколько)
        let gid = egui::Id::new(("dl_info_grid", self.dl_uid));
        let ids_npc = self.ids(&[b"NPC_", b"CREA"]);
        let ids_race = self.ids(&[b"RACE"]);
        let ids_class = self.ids(&[b"CLAS"]);
        let ids_fact = self.ids(&[b"FACT"]);
        let ids_cell = self.ids(&[b"CELL"]);
        let ids_glob = self.ids(&[b"GLOB"]);
        let ids_dial = self.ids_journal();
        let ids_item = self.ids_items();
        let ids_npc_only = self.ids(&[b"NPC_"]);
        let ids_local = self.ids_locals();
        let funcs = funcs_sorted();
        let mut close = false;
        let panel = ui.visuals().panel_fill;
        let lines = ui.visuals().widgets.noninteractive.bg_stroke.color;

        // --- вкладки типов тем ---
        // ширина вкладок по длине подписи: русские названия длиннее английских и не должны обрезаться
        let mut tab_fs = l.sz_font();
        let tab_tw: Vec<f32> = TABS.iter().map(|t| ui.painter().layout_no_wrap(tl(t).to_string(), FontId::proportional(tab_fs), Color32::WHITE).size().x / l.r(0.0, 0.0, 1.0, 1.0).width()).collect();
        let (tab_l, tab_r, gap, pad) = (18.0f32, 403.0f32, 2.0f32, 12.0f32);
        let avail = tab_r - tab_l;
        let need: f32 = tab_tw.iter().map(|w| w + pad).sum::<f32>() + gap * 4.0;
        // не помещаются в один ряд читаемым шрифтом (русские названия): вкладки встают в два ряда, как многострочные вкладки Windows
        let two_rows = need > avail && (avail - gap * 4.0 - pad * 5.0) / (need - gap * 4.0 - pad * 5.0) < 0.97;
        let rows: Vec<Vec<usize>> = if two_rows { vec![vec![0, 1, 2], vec![3, 4]] } else { vec![vec![0, 1, 2, 3, 4]] };
        if !two_rows && need > avail { tab_fs *= (avail - gap * 4.0 - pad * 5.0) / (need - gap * 4.0 - pad * 5.0); }
        let k_fs = tab_fs / l.sz_font();
        let row_h = 31.0f32;
        let dy = if two_rows { row_h + 2.0 } else { 0.0 };
        let mut new_tab: Option<usize> = None;
        for (ri, row) in rows.iter().enumerate() {
            let n = row.len() as f32;
            let extra = ((avail - gap * (n - 1.0)) - row.iter().map(|&i| tab_tw[i] * k_fs + pad).sum::<f32>()).max(0.0) / n;
            let mut cx = tab_l;
            for &i in row {
                let x1 = cx + tab_tw[i] * k_fs + pad + extra;
                let sel = self.dl.tab == i;
                let y0 = 22.0 + ri as f32 * (row_h + 2.0) - if two_rows { 5.0 } else { 0.0 };
                let rc = if two_rows { l.r(cx, y0, x1 - cx, row_h) } else { l.r(cx, if sel { 17.0 } else { 22.0 }, x1 - cx, if sel { 36.0 } else { 31.0 }) };
                let resp = ui.interact(rc, ui.id().with(("dltab", i)), Sense::click());
                ui.painter().rect_filled(rc, 1.0, if sel { panel } else { ui.visuals().faint_bg_color });
                ui.painter().rect_stroke(rc, 1.0, Stroke::new(if sel && two_rows { 1.5 } else { 1.0 }, if sel && two_rows { ui.visuals().selection.bg_fill } else { lines }), egui::StrokeKind::Inside);
                ui.painter().with_clip_rect(rc).text(rc.center(), Align2::CENTER_CENTER, tl(TABS[i]), FontId::proportional(tab_fs), ui.visuals().text_color());
                if resp.clicked() { new_tab = Some(i); }
                cx = x1 + gap;
            }
        }
        if let Some(t) = new_tab { if !self.dl_flush() { return false; } self.dl.tab = t; self.topic = None; self.topic_infos.clear(); self.dl.rows.clear(); self.dl.rows_key = (None, 0); self.dl.topics_key = (0, 99); }
        ui.painter().rect_stroke(l.r(15.0, 50.0 + dy, 390.0, 1177.0 - dy), 1.0, Stroke::new(1.0, lines), egui::StrokeKind::Inside);

        // --- список тем ---
        let vis = if matches!(self.dl.tab, 0 | 2 | 3) { self.dl.vis.as_ref().map(|(_, s)| s.clone()) } else { None };
        let tfq = self.dl.topic_filter.trim().to_lowercase();
        let topics: Vec<(usize, usize)> = self.dl.topics.iter().copied().filter(|&(f, r)| {
            let rec = &self.files[f].recs[r];
            (!self.dl.only_mod || Some(f) == self.active) && (tfq.is_empty() || rec.id.to_lowercase().contains(&tfq)) && vis.as_ref().map(|s| s.contains(&rec.id)).unwrap_or(true)
        }).collect();
        let mut inf = self.dl.info_filter.clone();
        l.at(ui, 580.0, 8.0, 330.0, 28.0, |ui, rw| { filter_field(ui, &mut inf, rw, tl("Filter by response text or INFO ID")); });
        let info_changed = self.dl.info_filter != inf;
        self.dl.info_filter = inf;
        let query = self.dl.info_filter.trim();
        if self.topic.is_none() && !query.is_empty() && (info_changed || new_tab.is_some()) {
            let mut found = None;
            for (file, plugin) in self.files.iter().enumerate().rev() {
                let mut topic = None;
                for rec in plugin.order() {
                    let entry = &plugin.recs[rec];
                    if &entry.tag == b"DIAL" {
                        topic = Some(entry);
                    } else if &entry.tag == b"INFO" && !entry.hidden && !entry.deleted() && entry.id.eq_ignore_ascii_case(query) {
                        if let Some(topic) = topic.and_then(|entry| self.win.get(&mfrcs::core::key_of(entry)).copied())
                            .filter(|loc| topics.contains(loc))
                        {
                            found = Some((topic, (file, rec)));
                            break;
                        }
                    }
                }
                if found.is_some() { break; }
            }
            if let Some(((f, r), info)) = found {
                self.load_topic(f, r);
                self.dl.topic_goto = true;
                if let Some(i) = self.topic_infos.iter().position(|&loc| loc == info) {
                    self.info_sel = Some(i);
                    self.load_work();
                }
            }
        }
        let mut pick: Option<(usize, usize)> = None;
        let mut ctx_act: Option<(char, usize, usize)> = None;
        let mut ctx_new = false;
        // строка поиска по названию темы над списком
        let mut tf = std::mem::take(&mut self.dl.topic_filter);
        l.at(ui, 16.0, 56.0 + dy, 389.0, 30.0, |ui, rw| { filter_field(ui, &mut tf, rw, tl("Filter by topic name")); });
        self.dl.topic_filter = tf;
        let tp_goto = std::mem::take(&mut self.dl.topic_goto);
        let topic_list_id = egui::Id::new(("dl_topic_list", self.dl_uid));
        // переименование в списке (как в CS): F2, щелчок по уже выбранной теме или пункт меню Rename
        let mut ren = self.dl.rename.take();
        let mut ren_done: Option<(usize, usize, String)> = None;
        let mut ren_start: Option<(usize, usize)> = None;
        let can_ren = self.dl.tab == 0 || self.dl.tab == 4;
        l.atv(ui, 20.0, 94.0 + dy, 383.0, 1130.0 - dy, |ui, _| {
            let rc = ui.max_rect();
            ui.painter().rect_filled(rc, 0.0, ui.visuals().extreme_bg_color);
            // высота строки зависит только от шрифта: при уменьшении окна видно меньше тем, а не мельче текст
            let rh = (l.sz_font() * 1.55).round();
            let off_id = egui::Id::new(("dl_topic_off", self.dl_uid));
            let mut sa = egui::ScrollArea::vertical().id_salt("dl_topics_sa").auto_shrink([false, false]);
            if super::grid::list_active(ui, topic_list_id, rc) && ren.is_none() && self.dl.new_topic.is_none() {
                {
                    let target = super::grid::prefix_target(ui, topic_list_id, topics.len(), |i| {
                        let (f, r) = topics[i];
                        self.files[f].recs[r].id.clone()
                    });
                    if let Some(i) = target { pick = Some(topics[i]); }
                }
            }
            if tp_goto || pick.is_some() {
                let target = pick.or(self.topic);
                if let Some(ix) = topics.iter().position(|&t| Some(t) == target) {
                    let off: f32 = ui.data(|d| d.get_temp(off_id)).unwrap_or(0.0);
                    let (top, bot) = (ix as f32 * rh, (ix as f32 + 1.0) * rh);
                    if top < off { sa = sa.vertical_scroll_offset(top); } else if bot > off + rc.height() { sa = sa.vertical_scroll_offset(bot - rc.height()); }
                }
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            let resp = sa.show_rows(ui, rh, topics.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    let (f, r) = topics[i];
                    let rec = &self.files[f].recs[r];
                    let star = if Some(f) == self.active { " *" } else { "" };
                    let sel = self.topic == Some((f, r));
                    let (rcl, rr) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rh), Sense::click());
                    if rr.clicked() || rr.secondary_clicked() { super::grid::activate_list(ui, topic_list_id); }
                    let hlc = Self::hl_color(self.hl_kind(f, r), ui.visuals().dark_mode);
                    if sel { ui.painter().rect_filled(rcl, 0.0, ui.visuals().selection.bg_fill); }
                    else if let Some(b) = hlc { ui.painter().rect_filled(rcl, 0.0, b); }
                    else if rr.hovered() { ui.painter().rect_filled(rcl, 0.0, ui.visuals().widgets.hovered.weak_bg_fill); }
                    let col = if sel { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
                    let editing = matches!(&ren, Some((ef, er, _, _)) if *ef == f && *er == r);
                    if editing {
                        let Some((_, _, txt, first)) = ren.as_mut() else { continue };
                        let te = TextEdit::singleline(txt).desired_width(rcl.width() - 10.0).font(FontId::proportional(l.sz_font())).margin(egui::Margin::symmetric(4, 0)).vertical_align(Align::Center);
                        let resp = ui.put(rcl.shrink2(Vec2::new(1.0, 0.0)), te);
                        if *first { resp.request_focus(); if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), resp.id) { let n = txt.chars().count(); st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n)))); st.store(ui.ctx(), resp.id); } *first = false; }
                        let esc = ui.input(|i| i.key_pressed(Key::Escape));
                        if esc { ren = None; } else if resp.lost_focus() { ren_done = Some((f, r, txt.clone())); ren = None; }
                        continue;
                    }
                    ui.painter().with_clip_rect(rcl).text(Pos2::new(rcl.min.x + 6.0, rcl.center().y), Align2::LEFT_CENTER, format!("{}{star}", rec.id), FontId::proportional(l.sz_font()), col);
                    if rr.clicked() { if sel && can_ren && !rr.double_clicked() && ui.input(|i| i.modifiers.is_none()) { ren_start = Some((f, r)); } pick = Some((f, r)); }
                    rr.context_menu(|ui| {
                        if ui.button(tl("New")).clicked() { ctx_new = true; ui.close_menu(); }
                        if ui.add_enabled(can_ren, egui::Button::new(tl("Rename"))).clicked() { ren_start = Some((f, r)); ui.close_menu(); }
                        if ui.button(tl("Edit")).clicked() { ctx_act = Some(('e', f, r)); ui.close_menu(); }
                        if self.inherited_record(f, r).is_some() && ui.button(tl("Revert to master")).clicked() {
                            ctx_act = Some(('r', f, r)); ui.close_menu();
                        }
                        if ui.button(tl("Delete")).clicked() { ctx_act = Some(('x', f, r)); ui.close_menu(); }
                    });
                }
            });
            ui.data_mut(|d| d.insert_temp(off_id, resp.state.offset.y));
        });
        if let Some((f, r)) = pick { if self.topic != Some((f, r)) { if !self.dl_flush() { return false; } self.load_topic(f, r); } self.dl.infos_focus = false; }
        // F2 — переименовать выбранную тему
        if can_ren && ren.is_none() && ren_start.is_none() && !self.dl.infos_focus && ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(Key::F2)) { ren_start = self.topic; }
        if let Some((f, r)) = ren_start { if !can_ren { self.log(tl("Only Topic and Journal entries can be renamed")); } else { ren = Some((f, r, self.files[f].recs[r].id.clone(), true)); } }
        self.dl.rename = ren;
        if let Some((f, r, t)) = ren_done { self.dl_rename_topic(f, r, &t); }
        if ctx_new { self.dl.new_topic = Some(String::new()); }
        if let Some((c, f, r)) = ctx_act {
            match c {
                'e' => self.open_editor(f, r),
                'r' => {
                    if !self.dl_flush() { return false; }
                    self.revert_override(f, r);
                    return false;
                }
                _ => self.confirm_delete = Some((f, r)),
            }
        }

        // --- фильтры под списком ---
        l.lab(ui, 16.0, 1245.0, tl("Filter for"));
        let mut ff = std::mem::take(&mut self.dl.filter_for);
        l.at(ui, 16.0, 1257.0, 389.0, 30.0, |ui, rw| { w::id_combo_s(ui, &mut ff, &ids_npc, rw, "dl_ff"); });
        self.dl.filter_for = ff;
        l.at(ui, 16.0, 1293.0, 389.0, 30.0, |ui, rw| {
            let opts = [tl("Filter with first reference's cell"), tl("Filter without cell")];
            super::widgets::combo_ui(ui, "dl_cm", rw, &opts[self.dl.cell_mode.min(1)], |ui| {
                for (i, o) in opts.iter().enumerate() { if ui.selectable_label(self.dl.cell_mode == i, *o).clicked() { self.dl.cell_mode = i; } }
            });
        });
        if l.btn(ui, 16.0, 1329.0, 389.0, 30.0, tl("Show modified only"), true) { self.dl.only_mod = !self.dl.only_mod; }

        // --- Info / Response ---
        l.lab(ui, 417.0, 27.0, tl("Info / Response"));
        let cols = [400.0f32, 150.0, 73.0, 153.0, 155.0, 155.0, 227.0, 227.0, 227.0, 227.0, 227.0, 227.0];
        let heads = ["Info", "Info ID", "Disp...", "ID", "Faction", "Cell", "Fun/Var 1", "Fun/Var 2", "Fun/Var 3", "Fun/Var 4", "Fun/Var 5", "Fun/Var 6"];
        let mut row_click: Option<usize> = None;
        let mut row_new: Option<usize> = None;
        let mut row_cond: Option<usize> = None;
        let mut row_copy: Option<usize> = None;
        let mut row_del: Option<usize> = None;
        let mut row_swap: Option<usize> = None;
        let mut row_revert = None;
        let mut new_end = false;
        if self.dl.only_mod
            && self.info_sel.is_some_and(|i| self.topic_infos.get(i).is_some_and(|&(f, _)| Some(f) != self.active))
            && self.dl_flush()
        {
            if self.info_sel.is_some_and(|i| self.topic_infos.get(i).is_some_and(|&(f, _)| Some(f) != self.active)) {
                self.info_sel = None;
            }
            self.load_work();
            self.dl_rows();
        }
        let n_infos = self.topic_infos.len();
        let has_topic = self.topic.is_some();
        ui.data_mut(|d| d.insert_temp(gid.with("blank_menu"), true));
        let rows = std::mem::take(&mut self.dl.rows);
        let dark_now = ui.visuals().dark_mode;
        let selr = self.info_sel;
        // фильтр по тексту реплики: таблица показывает только подходящие строки, номера строк остаются настоящими
        let fq = self.dl.info_filter.trim().to_lowercase();
        let exact_info_id = !fq.is_empty() && self.win.contains_key(&("INFO".into(), fq.clone()));
        let hide = std::mem::take(&mut self.dl.hide);
        let fvis: Vec<usize> = (0..rows.len()).filter(|&i| {
            (!self.dl.only_mod || self.topic_infos.get(i).is_some_and(|&(f, _)| Some(f) == self.active))
                && (fq.is_empty() || if exact_info_id {
                    self.topic_infos.get(i).is_some_and(|&(f, r)| self.files[f].recs[r].id.to_lowercase() == fq)
                } else {
                    rows[i].text.to_lowercase().contains(&fq)
                })
                && (!hide.get(i).copied().unwrap_or(false) || Some(i) == selr)
        }).collect();
        self.dl.hide = hide;
        // выделение нескольких реплик держится только на видимых строках
        let mut multi = std::mem::take(&mut self.dl.multi);
        if !multi.is_empty() {
            let shown: HashSet<&String> = fvis.iter().map(|&i| &rows[i].id).collect();
            multi.retain(|id| shown.contains(id));
            if multi.len() < 2 { multi.clear(); }
        }
        // переход к реплике (из поиска по тексту, Use Report): прокрутить таблицу к ней
        // прокрутка повторяется несколько кадров: у только что открытого окна таблица еще не знает своего размера
        if self.dl.goto_n > 0 { self.dl.goto_n -= 1; ui.ctx().request_repaint(); }
        let gi = if self.dl.goto_n > 0 { self.dl.goto_info.clone() } else { self.dl.goto_info.take() };
        if let Some(id) = gi {
            if let Some(gp) = self.info_sel.filter(|&i| self.topic_infos.get(i).map_or(false, |&(f, r)| self.files[f].recs[r].id == id)).and_then(|i| fvis.iter().position(|&k| k == i)) {
                ui.ctx().data_mut(|d| d.insert_temp(gid.with("goto"), gp));
            }
        }
        let live: Option<InfoRow> = match (&self.dl.work, selr) { (Some(wk), Some(_)) if wk.dirty => Some(info_row(&wk.v, true, false)), _ => None };
        l.atv(ui, 418.0, 41.0, 1564.0, 527.0, |ui, _| {
            let rc = ui.max_rect();
            ui.painter().rect_filled(rc, 0.0, ui.visuals().extreme_bg_color);
            let k = rc.width() / 1564.0;
            let hs: Vec<String> = heads.iter().map(|t| tl(t).to_string()).collect();
            let defs: Vec<f32> = cols.iter().map(|c| c * k).collect();
            let rowof = |i: usize| -> &InfoRow { if Some(i) == selr { live.as_ref().unwrap_or(&rows[i]) } else { &rows[i] } };
            let vis = &fvis;
            let o = super::grid::grid(ui, gid, rc.size(), &hs, &defs, vis.len(), (l.sz_font() * 1.6).round(), (l.sz_font() * 1.55).round(), None,
                &|i| if multi.is_empty() { Some(vis[i]) == selr } else { multi.contains(&rows[vis[i]].id) },
                &mut |i, c| {
                    let i = vis[i];
                    let rr = rowof(i);
                    let t = match c { 0 => format!("{}{}", if rr.mine { "* " } else { "" }, rr.text), 1 => rr.id.clone(), 2 => if rr.disp != 0 { rr.disp.to_string() } else { String::new() }, 3 => rr.spk.clone(), 4 => rr.faction.clone(), 5 => rr.cell.clone(), n => rr.fv[n - 6].clone() };
                    let mut g = super::grid::GCell::new(t); if c >= 6 { g.tail = value_len(&g.text); } g.strike = rr.deleted; if let Some(&(tf, tr)) = self.topic_infos.get(i) { g.bg = Self::hl_color(self.hl_kind(tf, tr), dark_now); } g
                },
                &mut |ui, i| {
                    let on_row = i < vis.len();
                    let i = if on_row { vis[i] } else { n_infos };
                    let many = on_row && multi.contains(&rows[i].id);
                    if on_row && !many { row_click = Some(i); }
                    if self.dl.tab != 4 && ui.add_enabled(on_row, egui::Button::new(super::rescleanup::tr("Заменить ID", "Replace ID"))).clicked() { row_swap = Some(i); ui.close_menu(); }
                    // остальные пункты работают с одной репликой
                    if many { return; }
                    // на пустом месте активна только New (новая реплика внизу), на строке все три
                    if ui.add_enabled(on_row || has_topic, egui::Button::new(tl("New"))).clicked() { if on_row { row_new = Some(i); } else { new_end = true; } ui.close_menu(); }
                    if ui.add_enabled(on_row, egui::Button::new(tl("New with this row's conditions"))).clicked() { row_cond = Some(i); ui.close_menu(); }
                    if ui.add_enabled(on_row, egui::Button::new(tl("Copy"))).clicked() { row_copy = Some(i); ui.close_menu(); }
                    if let Some(&(f, r)) = self.topic_infos.get(i) {
                        if self.inherited_record(f, r).is_some() && ui.button(tl("Revert to master")).clicked() {
                            row_revert = Some((f, r)); ui.close_menu();
                        }
                    }
                    if ui.add_enabled(on_row, egui::Button::new(tl("Delete"))).clicked() { row_del = Some(i); ui.close_menu(); }
                });
            if let Some(i) = o.click {
                let k = fvis[i];
                let (md, right) = ui.input(|i| (i.modifiers, i.pointer.button_clicked(egui::PointerButton::Secondary)));
                let plain = o.key || !(md.command || md.shift);
                if right { if !multi.contains(&rows[k].id) { multi.clear(); row_click = Some(k); } }
                else if plain { multi.clear(); row_click = Some(k); }
                else { row_click = pick_infos(&mut multi, &rows, &fvis, selr, k, md.shift); }
            }
        });
        if self.dl.infos_focus && ui.memory(|m| m.focused().is_none()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::A)) && fvis.len() > 1 {
            multi = fvis.iter().map(|&i| rows[i].id.clone()).collect();
            if !selr.is_some_and(|i| fvis.contains(&i)) { row_click = Some(fvis[0]); }
        }
        self.dl.multi = multi;
        self.dl.rows = rows;
        if let Some(i) = row_swap { self.open_info_swap(i); }
        if let Some((f, r)) = row_revert {
            if self.dl_flush() {
                if let Some(i) = self.topic_infos.iter().position(|&loc| loc == (f, r)) {
                    self.info_sel = Some(i);
                }
                self.revert_override(f, r);
            }
            return false;
        }
        if let Some(i) = row_click { self.dl.infos_focus = true; if Some(i) != self.info_sel { self.dl_select(i); } }
        // клавиши: вверх/вниз переключают реплику, влево/вправо двигают её выше/ниже в теме (как в CS)
        if ui.memory(|m| m.focused().is_none()) {
            let (up, dn, lf, rt) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight)));
            let n = self.topic_infos.len();
            if (up || dn) && self.dl.infos_focus && !fvis.is_empty() && n > 0 {
                let cur = self.info_sel;
                let ok = &fvis;
                let pos = ok.iter().position(|&i| Some(i) == cur);
                let t = match pos { Some(p) => { let q = if up { p.saturating_sub(1) } else { (p + 1).min(ok.len() - 1) }; ok[q] } None => if up { *ok.last().unwrap() } else { ok[0] } };
                self.dl.multi.clear();
                if Some(t) != cur { self.dl_select(t); ui.ctx().request_repaint(); let gp = ok.iter().position(|&i| i == t).unwrap_or(t); ui.ctx().data_mut(|d| d.insert_temp(gid.with("goto"), gp)); }
            } else if up || dn {
                // выбрана тема: стрелки переключают темы
                let cur = topics.iter().position(|&t| Some(t) == self.topic);
                let t = match cur { Some(c) => if up { c.checked_sub(1) } else if c + 1 < topics.len() { Some(c + 1) } else { None }, None => if topics.is_empty() { None } else { Some(0) } };
                if let Some(t) = t { let (f, r) = topics[t]; if !self.dl_flush() { return false; } self.load_topic(f, r); self.dl.topic_goto = true; ui.ctx().request_repaint(); }
            }
            if (lf || rt) && self.dl.multi.is_empty() && self.dl.tab != 4 && self.info_sel.is_some_and(|i| fvis.contains(&i)) { self.dl_move_info(lf); ui.ctx().request_repaint(); }
        }
        if let Some(i) = row_new { if !self.dl_flush() { return false; } self.info_insert(i, true, 0); }
        if let Some(i) = row_cond { if !self.dl_flush() { return false; } self.info_insert(i, true, 1); }
        if let Some(i) = row_copy { if !self.dl_flush() { return false; } self.info_insert(i, false, 2); }
        if new_end { if !self.dl_flush() { return false; } if n_infos == 0 { self.new_info_in_empty_topic(); } else { self.info_insert(n_infos - 1, false, 0); } }
        // Del на клавиатуре удаляет выбранную реплику (если не идёт ввод текста)
        if self.dl.infos_focus && self.info_sel.is_some_and(|i| fvis.contains(&i)) && ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(Key::Delete)) {
            if !self.dl.multi.is_empty() { self.log(super::rescleanup::tr("Выделено несколько реплик, удалять можно по одной", "Several responses are selected, they can be deleted one at a time")); }
            else if let Some(&(f, r)) = self.info_sel.and_then(|i| self.topic_infos.get(i)) { self.confirm_delete = Some((f, r)); }
        }
        if let Some(i) = row_del { if let Some(&(f, r)) = self.topic_infos.get(i) { self.confirm_delete = Some((f, r)); } }

        // --- текст ответа ---
        let have = self.dl.work.is_some();
        let mut changed = false;
        let journal = self.dl.tab == 4;
        let mut wk = self.dl.work.take();
        l.atv(ui, 418.0, 583.0, 1320.0, 207.0, |ui, rw| {
            let rc = ui.max_rect();
            ui.painter().rect_filled(rc, 0.0, ui.visuals().extreme_bg_color);
            ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, lines), egui::StrokeKind::Inside);
            ui.add_enabled_ui(have, |ui| {
                let hh = ui.available_height() - 2.0;
                egui::ScrollArea::vertical().id_salt("dl_text").auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(wk) = wk.as_mut() { if let Some(Value::String(s)) = wk.v.get_mut("text") { changed |= ui.add(TextEdit::multiline(s).frame(false).desired_width(rw - 14.0).desired_rows(1).min_size(Vec2::new(0.0, hh))).changed(); } }
                });
            });
        });
        if let Some(wk) = wk.as_mut() { if changed { wk.dirty = true; } }

        // --- Shared By и кнопки справа ---
        l.labr(ui, 1982.0, 592.0, tl("Shared By"));
        l.atv(ui, 1750.0, 607.0, 232.0, 392.0, |ui, _| {
            let rc = ui.max_rect();
            ui.painter().rect_filled(rc, 0.0, ui.visuals().extreme_bg_color);
            ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, lines), egui::StrokeKind::Inside);
            let sh = &self.dl.shared;
            egui::ScrollArea::vertical().id_salt("dl_sh").auto_shrink([false, false]).show_rows(ui, 18.0, sh.len(), |ui, range| { for i in range { ui.add(egui::Label::new(&sh[i]).selectable(false)); } });
        });
        self.dl.work = wk;
        let mut act = '-';
        if l.btn(ui, 1750.0, 1006.0, 232.0, 37.0, tl("Update Shared By"), have) { act = 's'; }
        if l.btn(ui, 1750.0, 1049.0, 232.0, 37.0, tl("Journal Preview"), have) { act = 'j'; }
        if l.btn(ui, 1750.0, 1092.0, 232.0, 37.0, tl("Update HyperLinks"), have && !journal) { act = 'h'; }
        if l.btn(ui, 1750.0, 1135.0, 232.0, 37.0, tl("HyperLinks: Topic"), self.topic.is_some() && !journal) { act = 'a'; }
        if l.btn(ui, 1750.0, 1178.0, 232.0, 37.0, tl("HyperLinks: Plugin"), self.active.is_some() && self.hl_job.is_none()) { act = 'g'; }
        if l.btn(ui, 1750.0, 1221.0, 232.0, 37.0, tl("Error Check Results"), have) { act = 'e'; }
        // как в TES CS: привязанный звук виден на самой кнопке, общая надпись только у реплики без звука
        let sound = self.dl.work.as_ref().filter(|_| have && !journal).map(|k| w::gs(&k.v, "/sound_path")).unwrap_or_default();
        if sound.trim().is_empty() {
            if l.btn(ui, 1750.0, 1264.0, 232.0, 37.0, tl("Sound Filename"), have && !journal) { act = 'f'; }
        } else {
            let (found, hint) = self.dl_sound_state(ui.ctx(), &sound);
            let color = (!found).then(|| ui.visuals().error_fg_color);
            if l.btn_path(ui, 1750.0, 1264.0, 232.0, 37.0, &sound, true, color, Some(&hint)) { act = 'f'; }
        }
        if l.btn(ui, 1750.0, 1325.0, 232.0, 35.0, tl("OK"), true) { act = 'o'; }

        // --- Speaker Condition ---
        l.group(ui, 417.0, 797.0, 1321.0, 348.0, tl("Speaker Condition"));
        let tlen = self.dl.work.as_ref().map(|k| w::gs(&k.v, "/text").chars().count()).unwrap_or(0);
        l.labr(ui, 1728.0, 821.0, &format!("{tlen}/512"));
        let mut wk = self.dl.work.take();
        let spk_off = journal || wk.is_none();
        let id_set = wk.as_ref().map(|k| !w::gs(&k.v, "/speaker_id").is_empty()).unwrap_or(false);
        let mut dirty = false;
        if let Some(k) = wk.as_mut() {
            let v = &mut k.v;
            let rows_y = [839.0, 875.0, 911.0, 947.0, 983.0, 1019.0, 1055.0, 1091.0, 1127.0];
            let labels = ["ID", "Race", "Sex", "Class", "Faction", "Rank", "Cell", "PC Faction", "PC Rank"];
            for (i, t) in labels.iter().enumerate() { l.labr_fit(ui, 540.0, rows_y[i], tl(t), 116.0); }
            let en = |i: usize| !spk_off && (i == 0 || i >= 6 || !id_set);
            let fac = w::gs(v, "/speaker_faction").to_lowercase();
            let pfac = w::gs(v, "/player_faction").to_lowercase();
            let rk1: Vec<String> = self.ranks.get(&fac).cloned().unwrap_or_default();
            let rk2: Vec<String> = self.ranks.get(&pfac).cloned().unwrap_or_default();
            let mut put = |ui: &mut Ui, i: usize, dirty: &mut bool, f: &mut dyn FnMut(&mut Ui, f32) -> bool| {
                l.at(ui, 545.0, rows_y[i] - 16.0, 273.0, 32.0, |ui, rw| { ui.add_enabled_ui(en(i), |ui| { if f(ui, rw) { *dirty = true; } }); });
            };
            put(ui, 0, &mut dirty, &mut |ui, rw| w::id_combo(ui, v, "/speaker_id", &ids_npc, rw));
            put(ui, 1, &mut dirty, &mut |ui, rw| w::id_combo(ui, v, "/speaker_race", &ids_race, rw));
            put(ui, 2, &mut dirty, &mut |ui, rw| {
                let cur = w::gs(v, "/data/speaker_sex");
                let mut ch = false;
                super::widgets::combo_ui(ui, "dl_sex", rw, &if cur == "Any" { String::new() } else { tld(&cur) }, |ui| {
                    for (k, lb) in [("Any", ""), ("Male", "Male"), ("Female", "Female")] { if ui.selectable_label(cur == k, if lb.is_empty() { " " } else { tl(lb) }).clicked() { w::set(v, "/data/speaker_sex", json!(k)); ch = true; } }
                });
                ch
            });
            put(ui, 3, &mut dirty, &mut |ui, rw| w::id_combo(ui, v, "/speaker_class", &ids_class, rw));
            put(ui, 4, &mut dirty, &mut |ui, rw| w::id_combo(ui, v, "/speaker_faction", &ids_fact, rw));
            put(ui, 5, &mut dirty, &mut |ui, rw| rank_combo(ui, v, "/data/speaker_rank", &rk1, rw, "dl_rk1"));
            put(ui, 6, &mut dirty, &mut |ui, rw| w::id_combo(ui, v, "/speaker_cell", &ids_cell, rw));
            put(ui, 7, &mut dirty, &mut |ui, rw| w::id_combo(ui, v, "/player_faction", &ids_fact, rw));
            put(ui, 8, &mut dirty, &mut |ui, rw| rank_combo(ui, v, "/data/player_rank", &rk2, rw, "dl_rk2"));

            // квесты (только журнал)
            let qs = w::gs(v, "/quest_state/type");
            for (i, (key, lb)) in [("Name", "Quest Name"), ("Finished", "Finished"), ("Restart", "Restart")].iter().enumerate() {
                let y = [833.0, 856.0, 880.0][i];
                l.at(ui, 838.0, y - 12.0, 200.0, 24.0, |ui, _| {
                    ui.add_enabled_ui(journal, |ui| {
                        let mut on = qs == *key;
                        if ui.checkbox(&mut on, tl(lb)).changed() {
                            if on { v["quest_state"] = json!({"type": key}); } else if let Some(o) = v.as_object_mut() { o.remove("quest_state"); }
                            dirty = true;
                        }
                    });
                });
            }
            // Disp
            l.lab(ui, 831.0, 916.0, tl("Function/Variable"));
            // в журнале это поле — номер стадии (Index), как в CS: оно хранится там же, где отношение у обычных реплик
            l.labr(ui, 1368.0, 910.0, if journal { tl("Index") } else { tl("Disp") });
            l.at(ui, 1373.0, 895.0, 74.0, 30.0, |ui, rw| { if w::num(ui, v, "/data/disposition", rw) { dirty = true; } });
            // 6 условий
            for s in 0..6usize {
                let y = rows_y[3 + s];
                let mut sl = slot_get(v, s as i64);
                let before = (sl.ty.clone(), sl.func.clone(), sl.id.clone(), sl.op.clone(), sl.val.clone());
                l.at(ui, 832.0, y - 16.0, 150.0, 32.0, |ui, rw| {
                    ui.add_enabled_ui(!journal, |ui| {
                        super::widgets::combo_ui(ui, ("dl_ty", s), rw, &tl(ty_of(&sl.ty)), |ui| {
                            for (k, lb) in TYPES { if ui.selectable_label(sl.ty == k, if lb.is_empty() { " " } else { tl(lb) }).clicked() && sl.ty != k {
                                sl.ty = k.to_string();
                                if k == "Function" { if !FUNCS.contains(&sl.func.as_str()) { sl.func = "ReactionLow".into(); } sl.id.clear(); } else if !k.is_empty() { sl.func = fn_for(k).into(); }
                            } }
                        });
                    });
                });
                let on = !journal && !sl.ty.is_empty();
                l.at(ui, 992.0, y - 16.0, 308.0, 32.0, |ui, rw| {
                    ui.add_enabled_ui(on, |ui| {
                        if sl.ty == "Function" {
                            super::widgets::combo_ui(ui, ("dl_fn", s), rw, &pretty_fn(&sl.func), |ui| {
                                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| { for &f in &funcs { if ui.selectable_label(sl.func == f, pretty_fn(f)).clicked() { sl.func = f.to_string(); } } });
                            });
                        } else {
                            let list: &[String] = match sl.ty.as_str() {
                                "Global" => &ids_glob[..], "Journal" => &ids_dial[..], "Item" => &ids_item[..], "Dead" => &ids_npc[..], "NotId" => &ids_npc_only[..], "Local" | "NotLocal" => &ids_local[..], "NotFaction" => &ids_fact[..], "NotClass" => &ids_class[..], "NotRace" => &ids_race[..], "NotCell" => &ids_cell[..], _ => &[],
                            };
                            w::id_combo_s(ui, &mut sl.id, list, rw, &format!("dl_var{s}"));
                        }
                    });
                });
                l.at(ui, 1307.0, y - 16.0, 58.0, 32.0, |ui, rw| {
                    ui.add_enabled_ui(on, |ui| {
                        super::widgets::combo_ui(ui, ("dl_op", s), rw, &op_of(&sl.op), |ui| { for (k, lb) in OPS { if ui.selectable_label(sl.op == k, lb).clicked() { sl.op = k.to_string(); } } });
                    });
                });
                l.at(ui, 1373.0, y - 15.0, 74.0, 30.0, |ui, rw| { ui.add_enabled_ui(on, |ui| { ui.add(TextEdit::singleline(&mut sl.val).desired_width(rw)); }); });
                if (sl.ty.clone(), sl.func.clone(), sl.id.clone(), sl.op.clone(), sl.val.clone()) != before { slot_set(v, s as i64, &sl); dirty = true; }
            }
        }
        if dirty { if let Some(k) = wk.as_mut() { k.dirty = true; } }
        self.dl.work = wk;

        // --- Result ---
        l.lab(ui, 417.0, 1162.0, tl("Result"));
        let mut wk = self.dl.work.take();
        let mut ch2 = false;
        l.atv(ui, 417.0, 1177.0, 1321.0, 183.0, |ui, rw| {
            let rc = ui.max_rect();
            ui.painter().rect_filled(rc, 0.0, ui.visuals().extreme_bg_color);
            ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, lines), egui::StrokeKind::Inside);
            ui.add_enabled_ui(have, |ui| {
                let hh = ui.available_height() - 2.0;
                egui::ScrollArea::vertical().id_salt("dl_res").auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(k) = wk.as_mut() { if let Some(Value::String(s)) = k.v.get_mut("script_text") { ch2 |= ui.add(TextEdit::multiline(s).font(egui::TextStyle::Monospace).frame(false).desired_width(rw - 14.0).desired_rows(1).min_size(Vec2::new(0.0, hh))).changed(); } }
                });
            });
        });
        if ch2 { if let Some(k) = wk.as_mut() { k.dirty = true; } }
        self.dl.work = wk;

        // --- кнопки ---
        match act {
            's' => self.dl_shared(),
            'j' => {
                let mut ls = vec![];
                if let Some((f, r)) = self.topic { ls.push(self.files[f].recs[r].id.clone()); ls.push(String::new()); }
                let mut items: Vec<(i64, String)> = self.dl.rows.iter().enumerate().map(|(i, r)| (if journal { r.disp } else { i as i64 }, r.text.replace(['{', '}', '@', '#'], ""))).collect();
                if journal { items.sort_by_key(|x| x.0); }
                for (i, t) in items { ls.push(format!("{i}: {t}")); }
                self.open_dlg("Journal Preview", [700.0, 500.0], Kind::Info(ls));
            }
            'h' | 'a' if self.topic.is_some_and(|(f, r)| dial_type(self.files[f].raw(r)) == 1) => {
                self.log(if super::i18n::is_ru() { "В субтитрах Voice гиперссылки не ставятся" } else { "Hyperlinks are not placed in Voice subtitles" });
            }
            'h' | 'a' | 'g' => {
                let ix = self.hl_index();
                let ru = super::i18n::is_ru();
                if act == 'g' {
                    if !self.dl_flush() { return false; }
                    let recs = self.hl_plugin_recs();
                    if recs.is_empty() { self.log(if ru { "В активном плагине нет реплик" } else { "The active plugin has no replies" }); }
                    else { self.hl_job = Some(super::hlink::HlJob { grp: self.new_undo_group(), recs, pos: 0, idx: ix, rows: vec![], changed: 0, mode: if ru { "весь плагин" } else { "whole plugin" } }); }
                } else if act == 'h' {
                    let topic = self.topic.map(|(f, r)| self.files[f].recs[r].id.clone()).unwrap_or_default();
                    let mut rows = vec![];
                    let mut scanned = 0;
                    if let Some(k) = self.dl.work.as_mut() {
                        let t = w::gs(&k.v, "/text");
                        scanned = 1;
                        let (nt, found) = ix.apply(&t);
                        if !found.is_empty() {
                            let snip: String = nt.split_whitespace().collect::<Vec<_>>().join(" ");
                            for (s, tg, kd) in found { rows.push(super::hlink::HlRow { topic: topic.clone(), reply: snip.clone(), surface: s, target: tg, kind: kd }); }
                            k.v["text"] = nt.into(); k.dirty = true;
                        }
                    }
                    if !rows.is_empty() { if !self.dl_flush() { return false; } self.load_work(); }
                    if rows.is_empty() { self.log(if !ix.skipped.borrow().is_empty() { if ru { "Ссылки не поставлены: реплика с ними стала бы длиннее 512 символов" } else { "Links not placed: the reply would be longer than 512 characters with them" } } else if ru { "Новых гиперссылок в реплике нет" } else { "No new hyperlinks in the reply" }); }
                    else { let n = rows.len(); self.hl_open_report(if ru { "реплика" } else { "reply" }, scanned, 1, &ix, rows); self.log(if ru { format!("Гиперссылок расставлено: {n}") } else { format!("Hyperlinks placed: {n}") }); }
                } else {
                    if !self.dl_flush() { return false; }
                    let topic = self.topic.map(|(f, r)| self.files[f].recs[r].id.clone()).unwrap_or_default();
                    let sel_id = self.info_sel.and_then(|i| self.topic_infos.get(i).map(|&(f, r)| self.files[f].recs[r].id.clone()));
                    let list = self.topic_infos.clone();
                    let (mut n, mut rows) = (0, vec![]);
                    self.undo_group = self.new_undo_group();
                    for &(f, r) in &list {
                        if let Ok(mut v) = self.files[f].record_json(r) {
                            let t = w::gs(&v, "/text");
                            let (nt, found) = ix.apply(&t);
                            if found.is_empty() { continue; }
                            let snip: String = nt.split_whitespace().collect::<Vec<_>>().join(" ");
                            v["text"] = nt.into();
                            if self.edit_commit(f, r, v).is_some() {
                                n += 1;
                                for (s, tg, kd) in found { rows.push(super::hlink::HlRow { topic: topic.clone(), reply: snip.clone(), surface: s, target: tg, kind: kd }); }
                            }
                        }
                    }
                    self.undo_group = 0;
                    if let Some((tf, tr)) = self.topic { self.load_topic(tf, tr); }
                    self.info_sel = sel_id.and_then(|id| self.topic_infos.iter().position(|&(f, r)| self.files[f].recs[r].id == id));
                    self.load_work();
                    self.log(if ru { format!("Гиперссылки обновлены в репликах: {n}") } else { format!("HyperLinks updated in replies: {n}") });
                    self.hl_open_report(if ru { "тема" } else { "topic" }, list.len(), n, &ix, rows);
                }
            }
            'e' => self.dl_errors(),
            'f' => {
                let base = self.assets.browse_dir("Sound");
                let mut dlg = rfd::FileDialog::new().set_title("Sound").add_filter("Sound", &["wav", "mp3"]);
                if let Some(base) = base { dlg = dlg.set_directory(base); }
                if let Some(p) = dlg.pick_file() {
                    if let Some(rel) = self.assets.relative_file("Sound", &p) {
                        if let Some(k) = self.dl.work.as_mut() { k.v["sound_path"] = rel.into(); k.dirty = true; }
                    } else {
                        self.log(tl("The file is outside the configured data directories."));
                    }
                }
            }
            'o' => { close = self.dl_flush(); }
            _ => {}
        }
        self.dl_new_topic_window(ui.ctx());
        ui.allocate_rect(l.r(0.0, 0.0, BW, BH), Sense::hover());
        let _ = (Pos2::ZERO, Rect::NOTHING, Align::Min, Layout::default());
        close
    }

    /// убрать запись активного файла при переносе (с отменой); новые записи, стоявшие после неё, переходят к её опоре
    fn dl_hide(&mut self, a: usize, r: usize) {
        self.push_undo(a, r);
        let file = &mut self.files[a];
        if file.recs[r].state == State::New {
            let (anc, front) = (file.recs[r].anchor, file.recs[r].front);
            for k in 0..file.recs.len() { if k != r && file.recs[k].state == State::New && file.recs[k].anchor == Some(r) { file.recs[k].anchor = anc; file.recs[k].front = front; } }
        }
        file.recs[r].hidden = true;
    }

    /// переименование темы, как в TES CS (окно диалогов, список тем; только Topic и Journal).
    /// Имя совпало 1 в 1 (с учетом регистра) с другой темой того же типа — все реплики встают в начало ее реплик.
    /// Тема только из активного файла переименовывается на месте; тема из мастера в мастере остается, а ее реплики
    /// копируются в новую тему активного файла (так же делает CS: мастер не меняется).
    pub fn dl_rename_topic(&mut self, f: usize, r: usize, new: &str) {
        let ru = super::i18n::is_ru();
        // пробелы в начале и в конце не обрезаем, как в TES CS (это отдельная тема)
        let new = if new.trim().is_empty() { String::new() } else { new.to_string() };
        let old = self.files[f].recs[r].id.clone();
        if new.is_empty() || new == old { return; }
        let ty = dial_type(self.files[f].raw(r));
        if ty != 0 && ty != 4 { self.log(if ru { "Переименовать можно только темы Topic и Journal (как в CS)" } else { "Only Topic and Journal entries can be renamed (as in CS)" }); return; }
        let Some(a) = self.active_or_new() else { self.log(if ru { "Нет активного файла" } else { "No active file" }); return };
        if !self.dl_flush() { return; }
        let tw = self.win.get(&("DIAL".to_string(), new.clone())).copied().filter(|&(tf, tr)| !self.files[tf].recs[tr].deleted());
        if let Some((tf, tr)) = tw {
            if dial_type(self.files[tf].raw(tr)) != ty { self.log(if ru { format!("Тема «{new}» уже есть, но другого типа ({})", tl(TABS[dial_type(self.files[tf].raw(tr)).min(4)])) } else { format!("Topic «{new}» already exists but has another type ({})", TABS[dial_type(self.files[tf].raw(tr)).min(4)]) }); return; }
        } else {
            if let Some(m) = self.dup_other_type(&new, b"DIAL") { self.log(m); return; }
        }
        let in_others = self.files.iter().enumerate().any(|(fi, fl)| fi != a && fl.recs.iter().any(|x| &x.tag == b"DIAL" && !x.hidden && x.id == old));
        let plugin_only = f == a && !in_others;
        self.load_topic(f, r);
        let src: Vec<(usize, usize)> = self.topic_infos.clone();
        let grp = self.new_undo_group();
        self.undo_group = grp;
        // 1) тема только из активного файла и такой темы нет — просто новое имя
        if tw.is_none() && plugin_only {
            if let Ok(mut v) = self.files[a].record_json(r) {
                v["id"] = new.clone().into();
                if let Some((nf, nr)) = self.edit_commit(a, r, v) {
                    self.undo_group = 0;
                    self.dl.topics_key = (0, 99);
                    self.load_topic(nf, nr); self.dl.topic_goto = true;
                    self.log(if ru { format!("Тема «{old}» переименована в «{new}»") } else { format!("Topic «{old}» renamed to «{new}»") });
                    return;
                }
            }
            self.undo_group = 0;
            return;
        }
        // 2) тема-получатель в активном файле: существующая (копия заголовка, если она из мастера) или новая.
        //    Перенесенные реплики встают в НАЧАЛО ее реплик (просьба Антона; дальше их можно двигать влево/вправо)
        let mut first_rec: Option<(usize, usize)> = None;
        let dial_at;
        match tw {
            Some((tf, tr)) => {
                self.load_topic(tf, tr);
                if let Some(&x) = self.topic_infos.first() { first_rec = Some(x); }
                // первая реплика под заголовком 1 в 1 в файле темы (load_topic сливает темы, отличающиеся регистром)
                {
                    let ord = self.files[tf].order();
                    if let Some(p) = ord.iter().position(|&i| i == tr) {
                        for &i in &ord[p + 1..] { let x = &self.files[tf].recs[i]; if &x.tag == b"DIAL" { break; } if &x.tag == b"INFO" && !x.hidden { first_rec = Some((tf, i)); break; } }
                    }
                }
                let ord = self.files[a].order();
                // заголовок ищется 1 в 1: в файлах бывают темы, которые отличаются только регистром
                let p = ord.iter().position(|&i| { let x = &self.files[a].recs[i]; &x.tag == b"DIAL" && !x.hidden && x.id == new });
                match p {
                    Some(p) => {
                        dial_at = ord[p];
                        // первая реплика под этим заголовком в активном файле
                        for &i in &ord[p + 1..] { let x = &self.files[a].recs[i]; if &x.tag == b"DIAL" { break; } if &x.tag == b"INFO" && !x.hidden { first_rec = Some((a, i)); break; } }
                    }
                    None => {
                        let Ok(v) = self.files[tf].record_json(tr) else { self.undo_group = 0; return };
                        let anc = self.anchor_for(a, b"DIAL");
                        match self.files[a].insert_new(anc, v) { Ok(n) => { self.undo.push(Undo { grp, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } }); dial_at = n; } Err(e) => { self.undo_group = 0; self.log(e); return; } }
                    }
                }
            }
            None => {
                let v = json!({"type": "Dialogue", "flags": "", "id": new, "dialogue_type": TABS[ty]});
                let anc = self.anchor_for(a, b"DIAL");
                match self.files[a].insert_new(anc, v) { Ok(n) => { self.undo.push(Undo { grp, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } }); dial_at = n; } Err(e) => { self.undo_group = 0; self.log(e); return; } }
            }
        }
        let first_id = first_rec.map(|(ff, fr)| self.files[ff].recs[fr].id.clone()).unwrap_or_default();
        // 3) реплики старой темы встают сразу под заголовком, перед первой репликой получателя; цепочка prev/next продолжается
        let ids: Vec<String> = src.iter().map(|&(sf, sr)| self.files[sf].recs[sr].id.clone()).collect();
        let mut moved = 0usize;
        let mut anchor = dial_at;
        for (k, &(sf, sr)) in src.iter().enumerate() {
            let Ok(mut v) = self.files[sf].record_json(sr) else { continue };
            v["prev_id"] = (if k == 0 { String::new() } else { ids[k - 1].clone() }).into();
            v["next_id"] = (if k + 1 < ids.len() { ids[k + 1].clone() } else { first_id.clone() }).into();
            if sf == a { self.dl_hide(a, sr); }
            let res = if k == 0 { self.files[a].insert_new_front(anchor, v) } else { self.files[a].insert_new(anchor, v) };
            match res {
                Ok(n) => { self.undo.push(Undo { grp, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } }); anchor = n; moved += 1; }
                Err(e) => { self.log(e); }
            }
        }
        // у бывшей первой реплики получателя prev — последняя перенесенная (реплика из мастера переопределяется в активном файле сразу за перенесенными)
        if let (Some((ff, fr)), Some(last)) = (first_rec, ids.last()) {
            if let Ok(mut v) = self.files[ff].record_json(fr) {
                v["prev_id"] = last.clone().into();
                if ff == a { self.push_undo(a, fr); let _ = self.files[a].commit(fr, v); self.files[a].settle(fr); }
                else if let Ok(n) = self.files[a].insert_new(anchor, v) { self.undo.push(Undo { grp, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } }); }
            }
        }
        // 4) заголовок старой темы, которой нет ни в одном другом файле, больше не нужен
        if plugin_only { self.dl_hide(a, r); }
        self.redo.clear();
        self.undo_group = 0;
        self.rebuild();
        self.dl.topics_key = (0, 99);
        if let Some(&(nf, nr)) = self.win.get(&("DIAL".to_string(), new.clone())) { self.load_topic(nf, nr); self.dl.topic_goto = true; }
        let msg = match (tw.is_some(), plugin_only) {
            (true, true) => if ru { format!("Реплики темы «{old}» ({moved}) перенесены в начало темы «{new}», тема «{old}» убрана") } else { format!("Responses of «{old}» ({moved}) moved to the start of «{new}», topic «{old}» removed") },
            (true, false) => if ru { format!("Реплики темы «{old}» ({moved}) добавлены в начало темы «{new}»; «{old}» есть в мастере и остается в нем (как в CS)") } else { format!("Responses of «{old}» ({moved}) added to the start of «{new}»; «{old}» exists in a master and stays there (as in CS)") },
            _ => if ru { format!("Создана тема «{new}» с репликами темы «{old}» ({moved}); «{old}» есть в мастере и остается в нем (как в CS)") } else { format!("Created topic «{new}» with the responses of «{old}» ({moved}); «{old}» exists in a master and stays there (as in CS)") },
        };
        self.log(msg);
    }

    fn dl_new_topic_window(&mut self, ctx: &egui::Context) {
        let Some(mut name) = self.dl.new_topic.take() else { return };
        let mut keep = true;
        let mut create = false;
        egui::Window::new(tl("New Topic")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            let r = ui.add(TextEdit::singleline(&mut name).desired_width(260.0));
            // печатать можно сразу; Enter и Esc работают как OK и Cancel
            let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
            ui.horizontal(|ui| {
                if w::mbtn(ui, tl("OK")).clicked() || (enter && r.lost_focus() && !name.trim().is_empty()) { create = true; keep = false; }
                if w::mbtn(ui, tl("Cancel")).clicked() || esc { keep = false; }
            });
        });
        if create && !name.trim().is_empty() {
            // как TES CS: пробелы в начале и в конце - часть имени, "Риминтиль " и "Риминтиль" - разные темы
            let tname = name.clone();
            if self.win.contains_key(&("DIAL".to_string(), tname.clone())) { self.log((if super::i18n::is_ru() { "Такая тема уже есть" } else { "This topic already exists" })); }
            else if let Some(m) = self.dup_other_type(&tname, b"DIAL") { self.log(m); keep = true; }
            else {
                let v = json!({"type": "Dialogue", "flags": "", "id": tname, "dialogue_type": TABS[self.dl.tab]});
                match self.insert_value(*b"DIAL", v) { Ok((f, r)) => { if !self.dl_flush() { return; } self.dl.topics_key = (0, 99); self.dl.topic_filter.clear(); self.load_topic(f, r); self.dl.infos_focus = false; self.dl.topic_goto = true; self.log((if super::i18n::is_ru() { "Создана тема" } else { "Topic created" })); } Err(e) => self.log(e) }
            }
        }
        if keep { self.dl.new_topic = Some(name); }
    }
}

/// строка фильтра с кнопкой очистки справа (крестик появляется, когда в строке что-то есть)
fn filter_field(ui: &mut Ui, s: &mut String, rw: f32, hint: &str) {
    let h = ui.spacing().interact_size.y;
    let bw = h;
    let resp = w::sunken(ui, TextEdit::singleline(s).desired_width((rw - 10.0 - bw - 4.0).max(40.0)).hint_text(hint).vertical_align(Align::Center).min_size(Vec2::new(0.0, h)));
    let (rc, br) = ui.allocate_exact_size(Vec2::new(bw, h), Sense::click());
    let rc = Rect::from_center_size(Pos2::new(rc.center().x, resp.rect.center().y), Vec2::splat(bw.min(resp.rect.height() + 4.0)));
    let on = !s.is_empty();
    let dark = ui.visuals().dark_mode;
    ui.painter().rect_filled(rc, 0.0, if dark { Color32::from_gray(60) } else { Color32::from_gray(225) });
    w::bevel(ui.painter(), rc, !(on && br.is_pointer_button_down_on()), dark);
    let c = rc.center();
    let a = rc.width() * 0.2;
    let col = if on { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    ui.painter().line_segment([c + Vec2::new(-a, -a), c + Vec2::new(a, a)], Stroke::new(1.6, col));
    ui.painter().line_segment([c + Vec2::new(-a, a), c + Vec2::new(a, -a)], Stroke::new(1.6, col));
    if on && br.on_hover_text(tl("Clear filter")).clicked() { s.clear(); }
}

fn rank_combo(ui: &mut Ui, v: &mut Value, p: &str, ranks: &[String], w: f32, salt: &str) -> bool {
    let cur = super::widgets::gi(v, p);
    let shown = if cur < 0 { String::new() } else { ranks.get(cur as usize).cloned().unwrap_or_else(|| cur.to_string()) };
    let mut ch = false;
    super::widgets::combo_ui(ui, salt, w, &shown, |ui| {
        if ui.selectable_label(cur < 0, " ").clicked() { super::widgets::set(v, p, json!(-1)); ch = true; }
        for (i, r) in ranks.iter().enumerate() { if ui.selectable_label(cur == i as i64, r).clicked() { super::widgets::set(v, p, json!(i as i64)); ch = true; } }
    });
    ch
}

#[derive(Clone, Default)]
struct Slot { ty: String, func: String, id: String, op: String, val: String, float: bool }

fn slot_get(v: &Value, idx: i64) -> Slot {
    let Some(f) = v.get("filters").and_then(|x| x.as_array()).and_then(|a| a.iter().find(|f| f.get("index").and_then(|x| x.as_i64()) == Some(idx))) else { return Slot { op: "Equal".into(), ..Default::default() } };
    Slot { ty: w::gs(f, "/filter_type"), func: w::gs(f, "/function"), id: w::gs(f, "/id"), op: w::gs(f, "/comparison"), val: val_str(&f["value"]), float: f["value"]["type"] == "Float" }
}

fn slot_set(v: &mut Value, idx: i64, s: &Slot) {
    let Some(o) = v.as_object_mut() else { return };
    let arr = o.entry("filters").or_insert_with(|| json!([]));
    let Some(a) = arr.as_array_mut() else { return };
    a.retain(|f| f.get("index").and_then(|x| x.as_i64()) != Some(idx));
    if !s.ty.is_empty() {
        let t = s.val.trim().replace(',', ".");
        let value = if s.float || t.contains('.') { json!({"type": "Float", "data": t.parse::<f64>().unwrap_or(0.0)}) } else { json!({"type": "Integer", "data": t.parse::<i64>().unwrap_or(0)}) };
        a.push(json!({"index": idx, "filter_type": s.ty, "function": s.func, "comparison": if s.op.is_empty() { "Equal" } else { &s.op }, "id": s.id, "value": value}));
    }
    a.sort_by_key(|f| f.get("index").and_then(|x| x.as_i64()).unwrap_or(0));
}

