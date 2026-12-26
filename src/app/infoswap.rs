//! Замена значения в условиях говорящего (ID, раса, класс, фракция, ячейка, фракция игрока) сразу у многих реплик:
//! у выделенных, во всей теме или во всех темах. Реплики мастеров копируются в активный плагин, вся замена - один шаг отмены
use super::dialogs::Lay;
use super::dialogue::{dec, raw_subs};
use super::i18n::tl;
use super::rescleanup::tr;
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Ui};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// поле реплики: метка в файле, имя в записи, подпись
const FIELDS: [(&[u8; 4], &str, &str); 6] = [
    (b"ONAM", "speaker_id", "ID"), (b"RNAM", "speaker_race", "Race"), (b"CNAM", "speaker_class", "Class"),
    (b"FNAM", "speaker_faction", "Faction"), (b"ANAM", "speaker_cell", "Cell"), (b"DNAM", "player_faction", "PC Faction"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope { Selected, Topic, All }

pub struct InfoSwap {
    pub topic: String,
    /// выделенные реплики (ID) и реплика, по которой щёлкнули
    pub sel: Vec<String>, pub at: String,
    pub scope: Scope, pub field: usize, pub masters: bool,
    pub from: String, pub to: String,
    pub err: String,
    seen: Option<(u64, Scope, usize)>,
    rows: Vec<(usize, usize, String)>,
    values: Vec<String>,
}

/// строка списка «что менять»: подходит любое значение, в том числе пустое
fn any() -> &'static str { tr("(любое значение)", "(any value)") }

#[derive(Default, PartialEq, Debug)]
struct Count { own: usize, master: usize, later: usize }

impl InfoSwap {
    pub fn new(topic: String, sel: Vec<String>, at: String) -> InfoSwap {
        InfoSwap { topic, sel, at, scope: Scope::Selected, field: 0, masters: true, from: String::new(), to: String::new(), err: String::new(), seen: None, rows: vec![], values: vec![] }
    }

    fn hits(&self, val: &str) -> bool {
        if val.to_lowercase() == self.to.to_lowercase() { return false; }
        if self.scope == Scope::Selected && self.from == any() { return true; }
        !self.from.is_empty() && val.to_lowercase() == self.from.to_lowercase()
    }

    fn count(&self, a: Option<usize>) -> Count {
        let mut c = Count::default();
        for (f, _, val) in &self.rows {
            if !self.hits(val) { continue; }
            match a { Some(a) if *f > a => c.later += 1, Some(a) if *f == a => c.own += 1, _ => c.master += 1 }
        }
        c
    }
}

impl App {
    /// незаписанные правки во всех окнах Dialogue попадают в записи; false - какую-то записать не удалось
    pub(super) fn dl_flush_all(&mut self) -> bool {
        let mut ok = true;
        self.dl_each(|x| if x.dl.work.as_ref().is_some_and(|k| k.dirty) { if x.dl_flush() { x.dl_reload_work(); } else { ok = false; } });
        ok
    }

    pub(super) fn open_info_swap(&mut self, clicked: usize) {
        let Some(topic) = self.topic.map(|(f, r)| self.files[f].recs[r].id.clone()) else { return };
        let Some(at) = self.topic_infos.get(clicked).map(|&(f, r)| self.files[f].recs[r].id.clone()) else { return };
        if !self.dl_flush_all() { return; }
        let sel = if self.dl.multi.contains(&at) { self.dl.multi.iter().cloned().collect() } else { vec![at.clone()] };
        self.open_dlg(tr("Замена в репликах", "Replace in responses"), [620.0, 330.0], Kind::InfoSwap(Box::new(InfoSwap::new(topic, sel, at))));
    }

    /// реплики области замены со значением выбранного поля
    fn swap_scan(&self, p: &InfoSwap) -> Vec<(usize, usize, String)> {
        let list: Vec<(usize, usize)> = if p.scope == Scope::All {
            self.by_type.get(b"INFO").cloned().unwrap_or_default()
        } else {
            let Some(&(f, r)) = self.by_type.get(b"DIAL").and_then(|l| l.iter().find(|&&(f, r)| self.files[f].recs[r].id == p.topic)) else { return vec![] };
            let sel: HashSet<&String> = p.sel.iter().collect();
            self.topic_list(f, r).into_iter().filter(|&(f, r)| p.scope == Scope::Topic || sel.contains(&self.files[f].recs[r].id)).collect()
        };
        list.into_iter().filter(|&(f, r)| !self.files[f].recs[r].deleted()).map(|(f, r)| {
            let file = &self.files[f];
            let val = raw_subs(file.raw(r)).into_iter().find(|(t, _)| t == FIELDS[p.field].0).map(|(_, d)| dec(file.enc, d)).unwrap_or_default();
            (f, r, val)
        }).collect()
    }

    /// перечитать реплики, если сменились область, поле или сами записи; подобрать «что менять»
    fn swap_refresh(&mut self, p: &mut InfoSwap) {
        let key = (self.gen, p.scope, p.field);
        if p.seen == Some(key) { return; }
        let same_field = p.seen.is_some_and(|s| s.2 == p.field);
        p.seen = Some(key);
        p.rows = self.swap_scan(p);
        let mut uniq: BTreeMap<String, String> = BTreeMap::new();
        for (_, _, v) in &p.rows { if !v.is_empty() { uniq.entry(v.to_lowercase()).or_insert_with(|| v.clone()); } }
        p.values = uniq.into_values().collect();
        if !same_field { p.to.clear(); p.from.clear(); }
        let distinct: HashSet<String> = p.rows.iter().map(|x| x.2.to_lowercase()).collect();
        if p.scope == Scope::Selected { p.values.insert(0, any().to_string()); }
        if p.values.contains(&p.from) { return; }
        let at = p.rows.iter().find(|&&(f, r, _)| self.files[f].recs[r].id == p.at).map(|x| x.2.clone()).unwrap_or_default();
        p.from = if p.scope == Scope::Selected && (distinct.len() > 1 || at.is_empty()) { any().to_string() } else { p.values.iter().find(|v| v.to_lowercase() == at.to_lowercase()).cloned().unwrap_or_default() };
    }

    pub(super) fn swap_dialog(&mut self, ui: &mut Ui, p: &mut InfoSwap) -> bool {
        let ru = super::i18n::is_ru();
        let l = Lay::begin(ui, [620.0, 330.0], 28.0);
        self.swap_refresh(p);
        for (i, (scope, text)) in [
            (Scope::Selected, if ru { format!("В выделенных репликах: {}", p.sel.len()) } else { format!("In the selected responses: {}", p.sel.len()) }),
            (Scope::Topic, if ru { format!("Во всей теме «{}»", p.topic) } else { format!("In the whole topic «{}»", p.topic) }),
            (Scope::All, tr("Во всех темах", "In all topics").to_string()),
        ].into_iter().enumerate() {
            l.at(ui, 20.0, 12.0 + 26.0 * i as f32, 580.0, 26.0, |ui, _| { if ui.radio(p.scope == scope, text).clicked() { p.scope = scope; p.err.clear(); } });
        }
        l.lab(ui, 20.0, 112.0, tr("Поле", "Field"));
        l.at(ui, 150.0, 98.0, 200.0, 28.0, |ui, rw| w::combo_ui(ui, "swap_field", rw, tl(FIELDS[p.field].2), |ui| {
            for (i, f) in FIELDS.iter().enumerate() { if ui.selectable_label(p.field == i, tl(f.2)).clicked() { p.field = i; p.err.clear(); } }
        }));
        self.swap_refresh(p);
        l.lab(ui, 20.0, 148.0, tr("Что менять", "Replace"));
        l.at(ui, 150.0, 134.0, 450.0, 28.0, |ui, rw| { w::id_select_s(ui, &mut p.from, &p.values, rw, "swap_from", false); });
        l.lab(ui, 20.0, 184.0, tr("Заменить на", "Replace with"));
        let tags: &[&[u8; 4]] = match p.field { 0 => &[b"NPC_", b"CREA"], 1 => &[b"RACE"], 2 => &[b"CLAS"], 4 => &[b"CELL"], _ => &[b"FACT"] };
        let ids = self.ids(tags);
        l.at(ui, 150.0, 170.0, 450.0, 28.0, |ui, rw| { w::id_select_s(ui, &mut p.to, &ids, rw, "swap_to", false); });
        let c = p.count(self.active);
        if c.master > 0 {
            l.at(ui, 20.0, 206.0, 580.0, 26.0, |ui, _| {
                w::cbox(ui, &mut p.masters, &if ru { format!("Менять и реплики мастеров: {} (копии появятся в активном плагине)", c.master) } else { format!("Also change responses of masters: {} (copies are added to the active plugin)", c.master) });
            });
        }
        let n = if p.to.is_empty() { 0 } else { c.own + if p.masters { c.master } else { 0 } };
        let mut note = if !p.err.is_empty() { p.err.clone() } else if p.to.is_empty() { tr("Выбери, на что заменить.", "Choose the new value.").to_string() } else if ru { format!("Изменится реплик: {n}") } else { format!("Responses to change: {n}") };
        if p.err.is_empty() && c.later > 0 { note += &if ru { format!(". Не изменятся, файл загружен после активного: {}", c.later) } else { format!(". Not changed, the file loads after the active one: {}", c.later) }; }
        l.lab(ui, 20.0, 252.0, &note);
        if l.btn(ui, 170.0, 278.0, 130.0, 36.0, tr("Заменить", "Replace"), n > 0) {
            match self.swap_apply(p) { Ok(_) => return true, Err(e) => p.err = e }
        }
        l.btn(ui, 320.0, 278.0, 130.0, 36.0, tl("Cancel"), true)
    }

    /// выполняет замену одним шагом отмены; возвращает число изменённых реплик
    fn swap_apply(&mut self, p: &mut InfoSwap) -> Result<usize, String> {
        if self.repl_job.is_some() || self.hl_job.is_some() {
            return Err(tr("Сначала дождись окончания замены или расстановки ссылок", "Wait for the running replace or hyperlink job to finish").into());
        }
        let a = self.active_or_new().ok_or_else(|| tr("Нет активного файла", "No active file").to_string())?;
        if !self.dl_flush_all() { return Err(self.status.clone()); }
        self.swap_refresh(p);
        let ru = super::i18n::is_ru();
        let (field, title) = (FIELDS[p.field].1, tl(FIELDS[p.field].2));
        // звание в новой фракции: их может быть меньше, чем в прежней
        let rank_key = match field { "speaker_faction" => Some("speaker_rank"), "player_faction" => Some("player_rank"), _ => None };
        let ranks = self.ranks.get(&p.to.to_lowercase()).map_or(0, |r| r.iter().rposition(|x| !x.is_empty()).map_or(0, |i| i + 1)) as i64;
        let todo: Vec<(usize, usize)> = p.rows.iter().filter(|(f, _, v)| p.hits(v) && (*f == a || *f < a && p.masters)).map(|x| (x.0, x.1)).collect();
        let topics: HashMap<usize, HashMap<usize, usize>> = todo.iter().map(|x| x.0).filter(|&f| f != a).collect::<HashSet<_>>().into_iter().map(|f| (f, self.topics_of(f))).collect();
        let (mut done, mut report, mut bad_rank) = (0, vec![], vec![]);
        let topic = self.topic;
        self.undo_group = self.new_undo_group();
        self.defer_rebuild = true;
        for (f, r) in todo {
            let id = self.files[f].recs[r].id.clone();
            let Ok(mut v) = self.files[f].record_json(r) else { report.push(format!("{id}: {}", tl("Could not read the master record"))); continue };
            v[field] = Value::String(p.to.clone());
            if rank_key.is_some_and(|k| v["data"][k].as_i64().unwrap_or(-1) >= ranks.max(1)) { bad_rank.push(id.clone()); }
            // реплика из мастера ложится под заголовок своей темы
            if let Some(&t) = topics.get(&f).and_then(|t| t.get(&r)) { self.topic = Some((f, t)); }
            let ok = self.edit_commit(f, r, v).is_some();
            self.topic = topic;
            if ok { done += 1; } else { report.push(format!("{id}: {}", self.status)); }
        }
        self.defer_rebuild = false;
        self.rebuild_pending = false;
        self.undo_group = 0;
        self.rebuild();
        self.dl_refresh_all();
        self.log(if ru { format!("Замена в репликах, {title}: «{}» -> «{}», реплик: {done}", p.from, p.to) } else { format!("Replace in responses, {title}: «{}» -> «{}», responses: {done}", p.from, p.to) });
        if !bad_rank.is_empty() { report.push(if ru { format!("Во фракции «{}» нет звания, указанного в репликах: {}", p.to, bad_rank.join(", ")) } else { format!("Faction «{}» has no such rank as set in responses: {}", p.to, bad_rank.join(", ")) }); }
        if !report.is_empty() { report.insert(0, self.status.clone()); self.show_report(tr("Замена в репликах", "Replace in responses"), report); }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mfrcs::core::{PluginFile, State};
    use serde_json::json;

    fn info(id: &str, prev: &str, next: &str, who: &str) -> Value {
        json!({ "type": "DialogueInfo", "flags": "", "id": id, "prev_id": prev, "next_id": next,
            "data": { "dialogue_type": "Topic", "disposition": 0, "speaker_rank": -1, "speaker_sex": "Any", "player_rank": -1 },
            "speaker_id": who, "speaker_race": "", "speaker_class": "", "speaker_faction": "", "speaker_cell": "", "player_faction": "",
            "sound_path": "", "text": format!("Text {id}"), "quest_state": null, "script_text": "", "filters": [] })
    }

    /// две темы: в «alpha» реплики 1-3 (bob, Bob, ann), в «beta» реплика 4 (bob)
    fn file(name: &str) -> PluginFile {
        let mut f = PluginFile::from_bytes(name, super::super::audit_tests::app().files[0].to_bytes(), Some("windows-1251")).unwrap();
        let mut at = 1;
        for (topic, list) in [("alpha", vec![info("1", "", "2", "bob"), info("2", "1", "3", "Bob"), info("3", "2", "", "ann")]), ("beta", vec![info("4", "", "", "bob")])] {
            at = f.insert_new(at, json!({ "type": "Dialogue", "flags": "", "id": topic, "dialogue_type": "Topic" })).unwrap();
            for i in list { at = f.insert_new(at, i).unwrap(); }
        }
        PluginFile::from_bytes(name, f.to_bytes(), Some("windows-1251")).unwrap()
    }

    fn start(files: Vec<PluginFile>, active: usize) -> App {
        let mut app = super::super::audit_tests::app();
        app.files = files;
        app.active = Some(active);
        app.undo.clear();
        app.rebuild();
        let d = topic(&app, "alpha");
        app.load_topic(d.0, d.1);
        app
    }

    fn topic(app: &App, id: &str) -> (usize, usize) { app.win[&("DIAL".to_string(), id.to_string())] }

    fn who(app: &App, topic_id: &str) -> Vec<(String, String)> {
        let (f, r) = topic(app, topic_id);
        app.topic_list(f, r).into_iter().map(|(f, r)| { let v = app.files[f].record_json(r).unwrap(); (w::gs(&v, "/id"), w::gs(&v, "/speaker_id")) }).collect()
    }

    fn names(list: &[(&str, &str)]) -> Vec<(String, String)> { list.iter().map(|x| (x.0.to_string(), x.1.to_string())).collect() }

    fn swap(app: &mut App, scope: Scope, sel: &[&str], to: &str) -> usize {
        let mut p = InfoSwap::new("alpha".into(), sel.iter().map(|x| x.to_string()).collect(), sel[0].into());
        p.scope = scope;
        app.swap_refresh(&mut p);
        p.to = to.into();
        app.swap_apply(&mut p).unwrap()
    }

    #[test]
    fn speaker_is_replaced_in_the_chosen_scope_with_one_undo() {
        let mut app = start(vec![file("work.esp")], 0);
        let before = app.files[0].to_bytes();
        assert_eq!(swap(&mut app, Scope::Topic, &["1"], "carl"), 2);
        assert_eq!(who(&app, "alpha"), names(&[("1", "carl"), ("2", "carl"), ("3", "ann")]));
        assert_eq!(who(&app, "beta"), names(&[("4", "bob")]));
        app.do_undo();
        assert_eq!(app.files[0].to_bytes(), before);
        assert_eq!(swap(&mut app, Scope::All, &["1"], "carl"), 3);
        assert_eq!(who(&app, "beta"), names(&[("4", "carl")]));
        app.do_undo();
        // в выделенных репликах с разными говорящими меняется любое значение
        assert_eq!(swap(&mut app, Scope::Selected, &["2", "3"], "carl"), 2);
        assert_eq!(who(&app, "alpha"), names(&[("1", "bob"), ("2", "carl"), ("3", "carl")]));
        app.do_undo();
        assert_eq!(app.files[0].to_bytes(), before);
    }

    #[test]
    fn master_responses_are_copied_under_their_topics() {
        let empty = PluginFile::from_bytes("work.esp", super::super::audit_tests::app().files[0].to_bytes(), Some("windows-1251")).unwrap();
        let mut app = start(vec![file("base.esm"), empty], 1);
        let master = app.files[0].to_bytes();
        assert_eq!(swap(&mut app, Scope::All, &["1"], "carl"), 3);
        assert_eq!(app.files[0].to_bytes(), master);
        let f = PluginFile::from_bytes("work.esp", app.files[1].to_bytes(), Some("windows-1251")).unwrap();
        let got: Vec<String> = f.recs.iter().filter(|r| matches!(&r.tag, b"DIAL" | b"INFO")).map(|r| r.id.clone()).collect();
        let pos = |x: &str| got.iter().position(|g| g == x).unwrap();
        assert_eq!(got.len(), 5, "{got:?}");
        let (al, be) = (pos("alpha"), pos("beta"));
        let of = |i: usize| if (i > al) && (be < al || i < be) { "alpha" } else { "beta" };
        assert_eq!((of(pos("1")), of(pos("2")), of(pos("4"))), ("alpha", "alpha", "beta"), "{got:?}");
        assert_eq!(who(&app, "alpha"), names(&[("1", "carl"), ("2", "carl"), ("3", "ann")]));
        app.do_undo();
        assert!(!app.files[1].recs.iter().any(|r| !r.hidden && matches!(&r.tag, b"DIAL" | b"INFO")));
    }

    #[test]
    fn deleting_a_new_topic_takes_its_responses_along() {
        let mut app = start(vec![file("work.esp")], 0);
        let after = *app.files[0].order().last().unwrap();
        let d = app.files[0].insert_new(after, json!({ "type": "Dialogue", "flags": "", "id": "gamma", "dialogue_type": "Topic" })).unwrap();
        app.files[0].insert_new(d, info("5", "", "", "bob")).unwrap();
        app.rebuild();
        assert_eq!(app.files[0].recs[d].state, State::New);
        app.delete_rec(0, d);
        assert_eq!(who(&app, "beta"), names(&[("4", "bob")]));
        assert!(!app.win.contains_key(&("INFO".to_string(), "5".to_string())));
        app.do_undo();
        assert_eq!(who(&app, "gamma"), names(&[("5", "bob")]));
    }

    #[test]
    fn deleting_a_copied_topic_header_marks_it_and_keeps_its_responses() {
        let empty = PluginFile::from_bytes("work.esp", super::super::audit_tests::app().files[0].to_bytes(), Some("windows-1251")).unwrap();
        let mut app = start(vec![file("base.esm"), empty], 1);
        swap(&mut app, Scope::All, &["1"], "carl");
        let (f, r) = topic(&app, "beta");
        assert_eq!((f, app.files[f].recs[r].state), (1, State::New));
        app.delete_rec(f, r);
        assert!(app.files[f].recs[r].deleted() && !app.files[f].recs[r].hidden);
        assert_eq!(app.dial_children(f, r).len(), 1);
    }

    #[test]
    fn cleaning_keeps_the_header_of_a_topic_with_own_responses() {
        let empty = PluginFile::from_bytes("work.esp", super::super::audit_tests::app().files[0].to_bytes(), Some("windows-1251")).unwrap();
        let mut app = start(vec![file("base.esm"), empty], 1);
        swap(&mut app, Scope::Topic, &["1"], "carl");
        let junk = super::super::tools::find_junk(&app.files, 1);
        assert!(!junk.iter().any(|i| &app.files[1].recs[i.rec].tag == b"DIAL"), "{:?}", junk.iter().map(|i| &i.text).collect::<Vec<_>>());
    }
}
