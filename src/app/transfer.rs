//! Explicit cross-process transfer of placed references.
use eframe::egui::{self, Ui};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

use super::i18n::tl;
use super::r3edit::{rec_cell_key, CellKey, RefSrc};
use super::ui::{App, Kind, Undo, REF_LIMIT};

const PREFIX: &str = "MFRCS-REFS/1\n";
const LIMIT: usize = 32 << 20;
const MAX_ITEMS: usize = 1024;
const MAX_EXTRAS: usize = 16384;
/// типы записей, которые переносятся вместе с объектами как новые зависимости
const EXTRA_TAGS: &[[u8; 4]] = &[
    *b"ACTI", *b"ALCH", *b"APPA", *b"ARMO", *b"BOOK", *b"CLOT", *b"CONT", *b"CREA", *b"DOOR", *b"INGR",
    *b"LEVC", *b"LEVI", *b"LIGH", *b"LOCK", *b"MISC", *b"NPC_", *b"PROB", *b"REPA", *b"STAT", *b"WEAP",
    *b"SCPT", *b"ENCH", *b"SPEL", *b"SOUN", *b"BODY", *b"GLOB", *b"FACT", *b"CLAS", *b"RACE",
];
const ITEM_RECORDS: &[[u8; 4]] = &[
    *b"MISC", *b"WEAP", *b"ARMO", *b"CLOT", *b"BOOK", *b"INGR", *b"ALCH", *b"APPA", *b"LOCK",
    *b"PROB", *b"REPA", *b"LIGH", *b"LEVI",
];

#[derive(Serialize, Deserialize)]
struct Packet {
    source: String,
    objects: Vec<Object>,
    skipped: Vec<String>,
    /// новые записи исходного плагина, от которых зависят объекты (цепочкой)
    #[serde(default)]
    extras: Vec<Extra>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Extra {
    tag: [u8; 4],
    value: Value,
}

/// слова и строки в кавычках из текста скрипта: кандидаты в ID
fn script_tokens(value: &Value) -> Vec<String> {
    let text = string(value, "/text");
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("");
        let mut rest = line;
        while let Some(start) = rest.find('"') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('"') else { break };
            out.push(after[..end].to_owned());
            rest = &after[end + 1..];
        }
        for word in line.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-' || c == '.' || c == '\'')) {
            if !word.is_empty() {
                out.push(word.to_owned());
            }
        }
    }
    out
}

/// ID записей, нужных значению: (подходящие типы, ID)
fn record_wants(tag: Option<[u8; 4]>, value: &Value, base: bool) -> Vec<(Vec<[u8; 4]>, String)> {
    let mut out: Vec<(Vec<[u8; 4]>, String)> = dependencies(value, base)
        .into_iter()
        .filter_map(|(path, dep)| match dep {
            Dependency::Record(tags) => Some((tags, string(value, &path).to_owned())),
            _ => None,
        })
        .filter(|(_, id)| !id.is_empty())
        .collect();
    if tag == Some(*b"SCPT") {
        out.extend(script_tokens(value).into_iter().map(|t| (EXTRA_TAGS.to_vec(), t)));
    }
    out
}

#[derive(Serialize, Deserialize)]
struct Object {
    tag: [u8; 4],
    reference: Value,
    base: Value,
}

fn string<'a>(value: &'a Value, path: &str) -> &'a str {
    value.pointer(path).and_then(Value::as_str).unwrap_or("")
}

fn reference_fields_ok(file: &mfrcs::core::PluginFile, rec: usize, item: &Value) -> bool {
    let Some(master) = item.get("mast_index").and_then(Value::as_u64) else {
        return false;
    };
    let Some(number) = item.get("refr_index").and_then(Value::as_u64) else {
        return false;
    };
    let expected = ((master as u32) << 24) | number as u32;
    let mut found = false;
    for (tag, data) in super::tools::subs_of(file.raw(rec)) {
        if tag == b"FRMR" {
            if found {
                break;
            }
            found = data == expected.to_le_bytes();
        } else if found {
            if matches!(tag, b"NAM0" | b"MVRF") {
                break;
            }
            if !matches!(
                tag,
                b"NAME"
                    | b"UNAM"
                    | b"XSCL"
                    | b"ANAM"
                    | b"BNAM"
                    | b"CNAM"
                    | b"INDX"
                    | b"XSOL"
                    | b"XCHG"
                    | b"INTV"
                    | b"NAM9"
                    | b"DODT"
                    | b"DNAM"
                    | b"FLTV"
                    | b"KNAM"
                    | b"TNAM"
                    | b"DATA"
                    | b"DELE"
            ) {
                return false;
            }
        }
    }
    found
}

fn read_packet(text: &str) -> Result<Packet, String> {
    let data = text
        .strip_prefix(PREFIX)
        .ok_or_else(|| tl("Clipboard does not contain MFRCS transfer data").to_owned())?;
    if data.len() > LIMIT {
        return Err(tl("Transfer is too large").into());
    }
    let packet: Packet = serde_json::from_str(data).map_err(|e| e.to_string())?;
    if packet.objects.is_empty()
        || packet.objects.len() > MAX_ITEMS
        || packet.skipped.len() > MAX_ITEMS
        || packet.extras.len() > MAX_EXTRAS
        || packet.extras.iter().any(|e| !EXTRA_TAGS.contains(&e.tag) || string(&e.value, "/id").is_empty())
    {
        return Err(tl("Invalid transfer data").into());
    }
    for obj in &packet.objects {
        if !super::render::PLACEABLE.contains(&&obj.tag)
            || !string(&obj.reference, "/id").eq_ignore_ascii_case(string(&obj.base, "/id"))
            || string(&obj.base, "/id").is_empty()
            || serde_json::from_value::<tes3::esp::Reference>(obj.reference.clone()).is_err()
        {
            return Err(tl("Invalid transfer data").into());
        }
    }
    Ok(packet)
}

#[derive(Default)]
struct Choice {
    skip: bool,
    import: bool,
    use_destination: bool,
    add_masters: bool,
    base_id: String,
    replacements: BTreeMap<String, String>,
}

enum Dependency {
    Record(Vec<[u8; 4]>),
    Resource(&'static str),
    Cell,
}

struct Issue {
    path: String,
    label: String,
    value: String,
}

struct Ready {
    reference: Value,
    import: Option<([u8; 4], Value)>,
    masters: Vec<usize>,
}

pub(super) struct Transfer {
    packet: Packet,
    choices: Vec<Choice>,
    target: CellKey,
    file: usize,
    active_name: String,
    issues: Vec<Vec<Issue>>,
    align_exterior: bool,
    error: String,
    /// режим «Копировать и новые записи»; иначе вставляются только объекты, у которых всё есть в целевых файлах
    all: bool,
    extra_choice: Choice,
    extra_imports: Vec<([u8; 4], Value)>,
    extra_masters: HashSet<usize>,
    extra_issues: Vec<Issue>,
    ready_count: usize,
}

impl Transfer {
    fn new(packet: Packet, target: CellKey, file: usize, active_name: String) -> Self {
        Transfer {
            choices: packet.objects.iter().map(|_| Choice::default()).collect(),
            packet,
            target,
            file,
            active_name,
            issues: vec![],
            align_exterior: false,
            error: String::new(),
            all: false,
            extra_choice: Choice::default(),
            extra_imports: vec![],
            extra_masters: HashSet::new(),
            extra_issues: vec![],
            ready_count: 0,
        }
    }
}

fn dependencies(value: &Value, base: bool) -> Vec<(String, Dependency)> {
    use Dependency::{Cell, Record, Resource};
    let mut out = Vec::new();
    let mut record = |path: &str, tag: [u8; 4]| {
        if !string(value, path).is_empty() {
            out.push((path.to_owned(), Record(vec![tag])));
        }
    };
    if base {
        for (path, tag) in [
            ("/script", *b"SCPT"),
            ("/enchanting", *b"ENCH"),
            ("/sound", *b"SOUN"),
            ("/open_sound", *b"SOUN"),
            ("/close_sound", *b"SOUN"),
            ("/race", *b"RACE"),
            ("/class", *b"CLAS"),
            ("/faction", *b"FACT"),
            ("/head", *b"BODY"),
            ("/hair", *b"BODY"),
            ("/sound_generator", *b"CREA"),
        ] {
            record(path, tag);
        }
        for (path, dir) in [
            ("/mesh", "Meshes"),
            ("/icon", "Icons"),
            ("/animation", "Meshes"),
        ] {
            if !string(value, path).is_empty() {
                out.push((path.into(), Resource(dir)));
            }
        }
        for (name, column, tags) in [
            ("inventory", 1, ITEM_RECORDS),
            ("items", 0, ITEM_RECORDS),
            ("creatures", 0, &[*b"CREA", *b"LEVC"]),
            ("spells", usize::MAX, &[*b"SPEL"]),
        ] {
            if let Some(entries) = value.get(name).and_then(Value::as_array) {
                for i in 0..entries.len() {
                    let path = if column == usize::MAX {
                        format!("/{name}/{i}")
                    } else {
                        format!("/{name}/{i}/{column}")
                    };
                    if !string(value, &path).is_empty() {
                        out.push((path, Record(tags.to_vec())));
                    }
                }
            }
        }
    } else {
        for (path, tag) in [
            ("/owner", *b"NPC_"),
            ("/owner_global", *b"GLOB"),
            ("/owner_faction", *b"FACT"),
            ("/key", *b"MISC"),
            ("/trap", *b"SPEL"),
            ("/soul", *b"CREA"),
        ] {
            record(path, tag);
        }
        if !string(value, "/destination/cell").is_empty() {
            out.push(("/destination/cell".into(), Cell));
        } else if value.get("destination").is_some_and(|v| !v.is_null()) {
            out.push(("/destination/translation".into(), Cell));
        }
    }
    out
}

impl App {
    /// есть ли в загруженных файлах запись одного из этих типов с таким ID
    fn has_record(&self, tags: &[[u8; 4]], id: &str) -> Option<usize> {
        let id = id.to_lowercase();
        tags.iter().find_map(|tag| {
            let key = (String::from_utf8_lossy(tag).to_string(), id.clone());
            self.win.get(&key).map(|&(f, _)| f)
        })
    }

    /// новые записи активного плагина (их нет в более ранних файлах), нужные объектам цепочкой:
    /// скрипты, зачарования, предметы инвентаря, заклинания, уровневые списки, владельцы, ключи, ID из текста скриптов
    fn collect_extras(&self, objects: &[Object]) -> Vec<Extra> {
        let Some(a) = self.active else { return vec![] };
        let f = &self.files[a];
        let mut earlier: HashSet<(String, String)> = HashSet::new();
        for file in self.files.iter().take(a) {
            for rec in file.recs.iter().skip(1) {
                if !rec.hidden && EXTRA_TAGS.contains(&rec.tag) {
                    earlier.insert((rec.tag_str(), rec.id.to_lowercase()));
                }
            }
        }
        let mut new_recs: HashMap<String, Vec<([u8; 4], usize)>> = HashMap::new();
        for (r, rec) in f.recs.iter().enumerate().skip(1) {
            if rec.hidden || rec.deleted() || rec.id.is_empty() || !EXTRA_TAGS.contains(&rec.tag) {
                continue;
            }
            let key = (rec.tag_str(), rec.id.to_lowercase());
            if earlier.contains(&key) || self.win.get(&key) != Some(&(a, r)) {
                continue;
            }
            new_recs.entry(key.1).or_default().push((rec.tag, r));
        }
        let mut seen: HashSet<([u8; 4], String)> = objects
            .iter()
            .map(|o| (o.tag, string(&o.base, "/id").to_lowercase()))
            .collect();
        let mut queue: Vec<(Option<[u8; 4]>, Value, bool)> = Vec::new();
        for o in objects {
            queue.push((None, o.reference.clone(), false));
            queue.push((Some(o.tag), o.base.clone(), true));
        }
        let mut out: BTreeMap<([u8; 4], String), Value> = BTreeMap::new();
        while let Some((tag, value, base)) = queue.pop() {
            for (tags, id) in record_wants(tag, &value, base) {
                let Some(list) = new_recs.get(&id.to_lowercase()) else { continue };
                for &(t, r) in list {
                    if !tags.contains(&t) {
                        continue;
                    }
                    let key = (t, id.to_lowercase());
                    if out.len() < MAX_EXTRAS && seen.insert(key.clone()) {
                        if let Ok(json) = f.record_json(r) {
                            out.insert(key, json.clone());
                            queue.push((Some(t), json, true));
                        }
                    }
                }
            }
        }
        out.into_iter().map(|((tag, _), value)| Extra { tag, value }).collect()
    }

    pub(super) fn copy_for_plugin(&mut self) {
        let selected = self.r3.sel_refs();
        if selected.len() > MAX_ITEMS {
            self.log(tl("Transfer is too large"));
            return;
        }
        let mut cache = HashMap::new();
        let mut packet = Packet {
            source: self
                .active
                .map(|a| self.files[a].name())
                .unwrap_or_default()
                .to_string(),
            objects: Vec::new(),
            skipped: Vec::new(),
            extras: Vec::new(),
        };
        for i in selected {
            let inst = &self.r3.insts[i];
            let (id, tag) = (inst.id.clone(), inst.tag);
            let src = RefSrc {
                owner: inst.owner.clone(),
                num: inst.num,
                file: inst.file,
                rec: inst.rec,
            };
            let object = self
                .r3_item_json(&src, &mut cache)
                .filter(|item| reference_fields_ok(&self.files[src.file], src.rec, item))
                .and_then(|reference| {
                    let (f, r) = self.find_winner(&tag, &id)?;
                    let base = self.files[f].record_json(r).ok()?;
                    Some(Object {
                        tag,
                        reference,
                        base,
                    })
                });
            if let Some(object) = object {
                packet.objects.push(object);
            } else {
                packet.skipped.push(format!("{id} ({})", src.num));
            }
        }
        if packet.objects.is_empty() {
            self.log(tl("No supported references to transfer"));
            return;
        }
        packet.extras = self.collect_extras(&packet.objects);
        let result = (|| -> Result<(), String> {
            let data = serde_json::to_string(&packet).map_err(|e| e.to_string())?;
            if data.len() > LIMIT {
                return Err(tl("Transfer is too large").into());
            }
            arboard::Clipboard::new()
                .and_then(|mut c| c.set_text(format!("{PREFIX}{data}")))
                .map_err(|e| e.to_string())
        })();
        if let Err(err) = result {
            self.log(err);
            return;
        }
        self.log(format!(
            "{} {}",
            tl("References copied for transfer:"),
            packet.objects.len()
        ));
        if !packet.extras.is_empty() {
            self.log(if super::i18n::is_ru() {
                format!("Новых записей, от которых они зависят: {}", packet.extras.len())
            } else {
                format!("New records they depend on: {}", packet.extras.len())
            });
        }
        for name in packet.skipped {
            self.log(format!("{} {name}", tl("Unsupported reference skipped:")));
        }
    }

    pub(super) fn open_plugin_paste(&mut self) {
        let (Some(file), Some((f, r))) = (self.active, self.r3.cell) else {
            return;
        };
        let Some(target) = rec_cell_key(&self.files[f], r) else {
            return;
        };
        let result = arboard::Clipboard::new()
            .and_then(|mut c| c.get_text())
            .map_err(|e| e.to_string())
            .and_then(|text| read_packet(&text));
        match result {
            Ok(packet) => {
                let mut win = Transfer::new(packet, target, file, self.files[file].name());
                self.check_transfer(&mut win);
                self.open_tool(
                    Kind::Transfer(Box::new(win)),
                    "Paste from another plugin",
                    [720., 525.],
                );
            }
            Err(err) => {
                self.log(err.clone());
                self.show_report("Paste from another plugin", vec![err]);
            }
        }
    }

    pub(super) fn transfer_master(
        &self,
        file: usize,
        active: usize,
        declared: &HashSet<String>,
        visiting: &mut HashSet<usize>,
        out: &mut HashSet<usize>,
    ) -> bool {
        let name = self.files[file].name().to_lowercase();
        if file == active {
            return true;
        }
        if declared.contains(&name) || out.contains(&file) {
            return true;
        }
        if file >= active || !name.ends_with(".esm") || !visiting.insert(file) {
            return false;
        }
        for master in super::render::masters_of(&self.files[file]) {
            if declared.contains(&master) {
                continue;
            }
            let Some(provider) = self
                .files
                .iter()
                .position(|f| f.name().eq_ignore_ascii_case(&master))
            else {
                return false;
            };
            if !self.transfer_master(provider, active, declared, visiting, out) {
                return false;
            }
        }
        visiting.remove(&file);
        out.insert(file);
        true
    }

    fn transfer_provider(
        &self,
        file: usize,
        active: usize,
        declared: &HashSet<String>,
        choice: &Choice,
        masters: &mut HashSet<usize>,
        issues: &mut Vec<Issue>,
    ) {
        if file == active || declared.contains(&self.files[file].name().to_lowercase()) {
            return;
        }
        let mut found = HashSet::new();
        let can_add = self.transfer_master(file, active, declared, &mut HashSet::new(), &mut found);
        if choice.add_masters && can_add {
            masters.extend(found);
        } else {
            let mut names: Vec<_> = found.into_iter().collect();
            names.sort_unstable();
            let names = if names.is_empty() {
                self.files[file].name()
            } else {
                names
                    .into_iter()
                    .map(|index| self.files[index].name())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if !issues.iter().any(|issue| {
                issue.value == names
                    && matches!(issue.path.as_str(), "add_master" | "external_plugin")
            }) {
                issues.push(Issue {
                    path: if can_add {
                        "add_master"
                    } else {
                        "external_plugin"
                    }
                    .into(),
                    label: tl(if can_add {
                        "Master is not declared"
                    } else {
                        "Dependency is outside the destination master list"
                    })
                    .into(),
                    value: names,
                });
            }
        }
    }

    fn check_transfer(&mut self, win: &mut Transfer) -> Vec<Ready> {
        let declared: HashSet<_> = self
            .files
            .get(win.file)
            .map(super::render::masters_of)
            .unwrap_or_default()
            .into_iter()
            .collect();
        let pending: HashSet<_> = win
            .packet
            .objects
            .iter()
            .zip(&win.choices)
            .filter_map(|(object, choice)| {
                let id = string(&object.base, "/id");
                (!choice.skip
                    && (choice.import || win.all)
                    && (choice.base_id.trim().is_empty() || choice.base_id.trim() == id)
                    && self.find_winner(&object.tag, id).is_none()
                    && !super::render::PLACEABLE
                        .iter()
                        .any(|tag| *tag != &object.tag && self.find_winner(tag, id).is_some()))
                .then_some((object.tag, id.to_lowercase()))
            })
            .collect();
        let mut pending = pending;
        // новые записи из буфера, которых нет в целевых файлах: в режиме «Копировать и новые записи» они будут добавлены
        let mut extra_map: HashMap<([u8; 4], String), &Value> = HashMap::new();
        if win.all {
            for e in &win.packet.extras {
                let id = string(&e.value, "/id");
                if self.has_record(&[e.tag], id).is_none() {
                    extra_map.insert((e.tag, id.to_lowercase()), &e.value);
                    pending.insert((e.tag, id.to_lowercase()));
                }
            }
        }
        let mut ready = Vec::new();
        win.issues = Vec::with_capacity(win.packet.objects.len());
        for (obj, choice) in win.packet.objects.iter().zip(&win.choices) {
            let mut issues = Vec::new();
            let mut masters = HashSet::new();
            let source_id = string(&obj.base, "/id");
            let id = if choice.base_id.trim().is_empty() {
                source_id
            } else {
                choice.base_id.trim()
            };
            let mut reference = obj.reference.clone();
            reference["id"] = id.into();
            let mut new_base = None;
            let target_base = self
                .find_winner(&obj.tag, id)
                .and_then(|(f, r)| self.files[f].record_json(r).ok().map(|base| (f, base)));
            let base = if let Some((file, base)) = target_base {
                self.transfer_provider(
                    file,
                    win.file,
                    &declared,
                    choice,
                    &mut masters,
                    &mut issues,
                );
                if base != obj.base && !choice.use_destination {
                    issues.push(Issue {
                        path: "conflict".into(),
                        label: tl("Destination record differs").into(),
                        value: id.into(),
                    });
                }
                base
            } else {
                let conflict = super::render::PLACEABLE
                    .iter()
                    .any(|tag| *tag != &obj.tag && self.find_winner(tag, id).is_some());
                if (choice.import || win.all) && !conflict && id == source_id {
                    new_base = Some(obj.base.clone());
                } else {
                    issues.push(Issue {
                        path: if conflict {
                            "other_type"
                        } else {
                            "missing_base"
                        }
                        .into(),
                        label: tl(if conflict {
                            "ID belongs to another record type"
                        } else {
                            "Base record missing"
                        })
                        .into(),
                        value: id.into(),
                    });
                }
                obj.base.clone()
            };
            for (from_base, value) in [(false, &reference.clone()), (true, &base)] {
                let deps = dependencies(value, from_base);
                for (path, dependency) in deps {
                    let key = format!("{}{}", if from_base { "base" } else { "ref" }, path);
                    let original = string(value, &path);
                    let replacement = choice
                        .replacements
                        .get(&key)
                        .map(|v| v.trim())
                        .filter(|v| !v.is_empty());
                    let can_replace =
                        path != "/destination/translation" && (!from_base || new_base.is_some());
                    let wanted = replacement.filter(|_| can_replace).unwrap_or(original);
                    let mut provider = None;
                    let valid = if path == "/destination/translation" {
                        let data = value.pointer(&path).and_then(Value::as_array);
                        data.and_then(|a| {
                            Some(exterior_at(a.first()?.as_f64()?, a.get(1)?.as_f64()?))
                        })
                        .and_then(|cell| self.r3_cell_winner(&cell))
                        .is_some_and(|(file, _)| {
                            provider = Some(file);
                            true
                        })
                    } else {
                        match &dependency {
                            Dependency::Record(tags) => {
                                provider = tags
                                    .iter()
                                    .find_map(|tag| self.find_winner(tag, wanted))
                                    .map(|(f, _)| f);
                                provider.is_some()
                                    || tags
                                        .iter()
                                        .any(|tag| pending.contains(&(*tag, wanted.to_lowercase())))
                            }
                            Dependency::Resource(kind) => self.assets.resolve(kind, wanted).is_ok(),
                            Dependency::Cell => {
                                provider = self
                                    .r3_cell_winner(&CellKey::Int(wanted.to_lowercase()))
                                    .map(|(f, _)| f);
                                provider.is_some()
                            }
                        }
                    };
                    if let Some(file) = provider {
                        let previous = issues.len();
                        self.transfer_provider(
                            file,
                            win.file,
                            &declared,
                            choice,
                            &mut masters,
                            &mut issues,
                        );
                        if can_replace && issues.len() > previous {
                            issues.push(Issue {
                                path: key.clone(),
                                label: tl("Select a replacement to avoid adding a dependency")
                                    .into(),
                                value: wanted.to_owned(),
                            });
                        }
                    }
                    if !valid {
                        let label = match &dependency {
                            Dependency::Resource(kind) => {
                                format!("{} · {kind}", tl("Missing resource"))
                            }
                            Dependency::Record(_) => tl("Missing record").into(),
                            Dependency::Cell => tl("Destination cell missing").into(),
                        };
                        issues.push(Issue {
                            path: if can_replace { key } else { String::new() },
                            label,
                            value: if wanted.is_empty() {
                                path
                            } else {
                                wanted.to_owned()
                            },
                        });
                    } else if let Some(replacement) = replacement.filter(|_| can_replace) {
                        let dest = if from_base {
                            new_base.as_mut().unwrap()
                        } else {
                            &mut reference
                        };
                        if let Some(field) = dest.pointer_mut(&path) {
                            let normalized = match dependency {
                                Dependency::Resource(kind) => {
                                    self.assets.resolve(kind, replacement).ok()
                                }
                                _ => None,
                            };
                            *field = normalized.unwrap_or_else(|| replacement.to_owned()).into();
                        }
                    }
                }
            }
            if !choice.skip && issues.is_empty() {
                ready.push(Ready {
                    reference,
                    import: new_base.map(|base| (obj.tag, base)),
                    masters: masters.into_iter().collect(),
                });
            }
            win.issues.push(issues);
        }
        // какие новые записи нужны вставляемым объектам (цепочкой) и есть ли всё нужное им самим
        let mut extra_imports = Vec::new();
        let mut extra_masters = HashSet::new();
        let mut extra_issues = Vec::new();
        if win.all {
            let mut need: BTreeMap<([u8; 4], String), Value> = BTreeMap::new();
            let mut queue: Vec<(Option<[u8; 4]>, Value, bool)> = Vec::new();
            for r in &ready {
                queue.push((None, r.reference.clone(), false));
                if let Some((tag, base)) = &r.import {
                    queue.push((Some(*tag), base.clone(), true));
                }
            }
            while let Some((tag, value, base)) = queue.pop() {
                for (tags, id) in record_wants(tag, &value, base) {
                    for t in tags {
                        let key = (t, id.to_lowercase());
                        if let Some(v) = extra_map.get(&key) {
                            if !need.contains_key(&key) {
                                need.insert(key, (*v).clone());
                                queue.push((Some(t), (*v).clone(), true));
                            }
                            break;
                        }
                    }
                }
            }
            for ((tag, _), value) in &need {
                let who = string(value, "/id");
                for (path, dependency) in dependencies(value, true) {
                    let wanted = string(value, &path);
                    match dependency {
                        Dependency::Record(tags) => {
                            if let Some(file) = self.has_record(&tags, wanted) {
                                self.transfer_provider(file, win.file, &declared, &win.extra_choice, &mut extra_masters, &mut extra_issues);
                            } else if !tags.iter().any(|t| pending.contains(&(*t, wanted.to_lowercase()))) {
                                extra_issues.push(Issue { path: String::new(), label: tl("Missing record").into(), value: format!("{wanted} ← {who}") });
                            }
                        }
                        Dependency::Resource(kind) => {
                            if self.assets.resolve(kind, wanted).is_err() {
                                extra_issues.push(Issue { path: String::new(), label: format!("{} · {kind}", tl("Missing resource")), value: format!("{wanted} ← {who}") });
                            }
                        }
                        Dependency::Cell => {}
                    }
                }
                extra_imports.push((*tag, value.clone()));
            }
        }
        win.extra_imports = extra_imports;
        win.extra_masters = extra_masters;
        win.extra_issues = extra_issues;
        win.ready_count = ready.len();
        ready
    }

    pub(super) fn transfer_ui(&mut self, ui: &mut Ui, win: &mut Transfer) -> bool {
        let cell = match &win.target {
            CellKey::Int(name) | CellKey::Ext(name) => name,
        };
        ui.label(format!(
            "{} → {} · {cell}",
            win.packet.source, win.active_name
        ));
        if matches!(win.target, CellKey::Ext(_)) {
            ui.checkbox(
                &mut win.align_exterior,
                tl("Align group to target exterior cell"),
            );
        }
        let ru = super::i18n::is_ru();
        let was = win.all;
        ui.radio_value(&mut win.all, false, if ru {
            "Только то, что уже есть: объекты, все записи которых есть в мастерах активного плагина или в нём самом (остальные пропускаются)"
        } else {
            "Only what already exists: objects whose records are all in the active plugin's masters or in the plugin itself (others are skipped)"
        });
        let extras = win.packet.extras.len();
        ui.radio_value(&mut win.all, true, if ru {
            format!("Копировать и новые записи: недостающие объекты, скрипты, зачарования, предметы и т. д. (новых записей в буфере: {extras})")
        } else {
            format!("Copy new records too: missing objects, scripts, enchantments, items and so on (new records in the clipboard: {extras})")
        });
        if was != win.all {
            self.check_transfer(win);
            win.error.clear();
        }
        let selected = win.choices.iter().filter(|choice| !choice.skip).count();
        ui.label(if ru {
            format!("Будет вставлено объектов: {} из {selected}", win.ready_count)
        } else {
            format!("References to paste: {} of {selected}", win.ready_count)
        });
        if win.all && !win.extra_imports.is_empty() {
            ui.label(if ru {
                format!("Будет добавлено новых записей: {}", win.extra_imports.len())
            } else {
                format!("New records to add: {}", win.extra_imports.len())
            });
        }
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - 78.).max(90.))
            .show(ui, |ui| {
                if win.all {
                    for issue in &win.extra_issues {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            format!("{} · {}", issue.label, issue.value),
                        );
                        if issue.path == "add_master" {
                            ui.checkbox(&mut win.extra_choice.add_masters, tl("Add listed masters"));
                        }
                    }
                    if !win.extra_imports.is_empty() {
                        egui::CollapsingHeader::new(if ru { "Новые записи" } else { "New records" })
                            .id_salt("transfer_extras")
                            .show(ui, |ui| {
                                for (tag, value) in &win.extra_imports {
                                    ui.label(format!("{} · {}", String::from_utf8_lossy(tag), string(value, "/id")));
                                }
                            });
                    }
                }
                for name in &win.packet.skipped {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("{} {name}", tl("Unsupported reference skipped:")),
                    );
                }
                for ((obj, choice), issues) in win
                    .packet
                    .objects
                    .iter()
                    .zip(&mut win.choices)
                    .zip(&win.issues)
                {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut choice.skip, tl("Skip reference"));
                        ui.strong(string(&obj.reference, "/id"));
                    });
                    if choice.skip {
                        continue;
                    }
                    for issue in issues {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            format!("{} · {}", issue.label, issue.value),
                        );
                        if issue.path == "add_master" {
                            ui.checkbox(&mut choice.add_masters, tl("Add listed masters"));
                        }
                        if issue.path == "conflict" {
                            ui.checkbox(&mut choice.use_destination, tl("Use destination record"));
                        }
                        if matches!(
                            issue.path.as_str(),
                            "missing_base" | "other_type" | "conflict"
                        ) {
                            ui.add(
                                egui::TextEdit::singleline(&mut choice.base_id)
                                    .hint_text(tl("Replacement ID")),
                            );
                        } else if issue.path.starts_with("ref/") || issue.path.starts_with("base/")
                        {
                            let edit = choice.replacements.entry(issue.path.clone()).or_default();
                            ui.add(
                                egui::TextEdit::singleline(edit)
                                    .hint_text(tl("Replacement ID or path")),
                            );
                        }
                    }
                }
            });
        if !win.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &win.error);
        }
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(tl("Check transfer")).clicked() {
                self.check_transfer(win);
                win.error.clear();
            }
            if ui.button(tl("Paste verified references")).clicked() {
                let ready = self.check_transfer(win);
                let selected = win.choices.iter().filter(|choice| !choice.skip).count();
                let blocked = if win.all {
                    selected != ready.len() || !win.extra_issues.is_empty()
                } else {
                    false
                };
                if ready.is_empty() || blocked {
                    win.error = tl("Resolve the listed problems or skip those references").into();
                    for (issues, choice) in win.issues.iter().zip(&win.choices) {
                        if choice.skip {
                            continue;
                        }
                        for issue in issues {
                            self.log(format!("{} · {}", issue.label, issue.value));
                        }
                    }
                } else {
                    match self.commit_transfer(win, ready) {
                        Ok(count) => {
                            for ((object, choice), issues) in win.packet.objects.iter().zip(&win.choices).zip(&win.issues) {
                                if choice.skip || !issues.is_empty() {
                                    let why = issues.iter().map(|i| format!("{} · {}", i.label, i.value)).collect::<Vec<_>>().join("; ");
                                    self.log(format!(
                                        "{} · {}{}",
                                        tl("Skip reference"),
                                        string(&object.reference, "/id"),
                                        if why.is_empty() || choice.skip { String::new() } else { format!(" ({why})") }
                                    ));
                                }
                            }
                            if !win.extra_imports.is_empty() {
                                self.log(if super::i18n::is_ru() {
                                    format!("Добавлено новых записей: {}", win.extra_imports.len())
                                } else {
                                    format!("New records added: {}", win.extra_imports.len())
                                });
                            }
                            self.log(format!("{} {count}", tl("References transferred:")));
                            close = true;
                        }
                        Err(err) => {
                            self.log(err.clone());
                            win.error = err;
                        }
                    }
                }
            }
            close |= ui.button(tl("Cancel")).clicked();
        });
        close
    }

    fn commit_transfer(&mut self, win: &Transfer, ready: Vec<Ready>) -> Result<usize, String> {
        let active = win.file;
        if self.active != Some(active)
            || self.files[active].name() != win.active_name
            || self
                .r3
                .cell
                .and_then(|(f, r)| rec_cell_key(&self.files[f], r))
                .as_ref()
                != Some(&win.target)
        {
            return Err(tl("Transfer target changed").into());
        }

        // Test this before allocating any FRMRs or mutating the destination file.
        let count = ready.len();
        let last = self
            .max_ref
            .checked_add(count as u64)
            .filter(|&n| n <= REF_LIMIT)
            .ok_or_else(|| tl("Not enough reference numbers").to_owned())?;
        let (source_file, source_record) = self
            .r3_cell_winner(&win.target)
            .ok_or_else(|| tl("Cell not found").to_owned())?;
        let mut cell = self.files[source_file].record_json(source_record)?;
        if source_file != active {
            cell["references"] = Value::Array(Vec::new());
        }
        if cell.get("references").is_none() {
            cell["references"] = Value::Array(Vec::new());
        }
        let references = cell["references"]
            .as_array_mut()
            .ok_or_else(|| tl("Invalid transfer data").to_owned())?;

        let masters: std::collections::BTreeSet<_> = ready
            .iter()
            .flat_map(|r| r.masters.iter().copied())
            .chain(win.extra_masters.iter().copied())
            .collect();
        let master_count = super::render::masters_of(&self.files[active]).len();
        if master_count + masters.len() > 255 {
            return Err(tl("Too many masters for transfer").into());
        }
        let masters: Vec<_> = masters
            .into_iter()
            .map(|file| {
                let f = &self.files[file];
                let size = std::fs::metadata(&f.path)
                    .map_err(|err| format!("{}: {err}", f.name()))?
                    .len();
                Ok((f.name(), size))
            })
            .collect::<Result<_, String>>()?;
        let mut imports = BTreeMap::new();
        for (tag, value) in &win.extra_imports {
            imports.insert((*tag, string(value, "/id").to_lowercase()), value.clone());
        }
        let mut selection = Vec::new();
        let translation_offset = if win.align_exterior {
            if let CellKey::Ext(grid) = &win.target {
                let (tx, ty) = grid
                    .split_once(',')
                    .ok_or_else(|| tl("Invalid transfer data").to_owned())?;
                let tx: i32 = tx
                    .parse()
                    .map_err(|_| tl("Invalid transfer data").to_owned())?;
                let ty: i32 = ty
                    .parse()
                    .map_err(|_| tl("Invalid transfer data").to_owned())?;
                let first = &ready
                    .first()
                    .ok_or_else(|| tl("Invalid transfer data").to_owned())?
                    .reference["translation"];
                let x = first[0]
                    .as_f64()
                    .ok_or_else(|| tl("Invalid transfer data").to_owned())?;
                let y = first[1]
                    .as_f64()
                    .ok_or_else(|| tl("Invalid transfer data").to_owned())?;
                [
                    (f64::from(tx) - (x / 8192.).floor()) * 8192.,
                    (f64::from(ty) - (y / 8192.).floor()) * 8192.,
                ]
            } else {
                [0., 0.]
            }
        } else {
            [0., 0.]
        };
        for (offset, object) in ready.into_iter().enumerate() {
            let mut item = object.reference;
            let number = self.max_ref + offset as u64 + 1;
            let fields = item
                .as_object_mut()
                .ok_or_else(|| tl("Invalid transfer data").to_owned())?;
            fields.remove("moved_cell");
            fields.remove("deleted");
            fields.insert("mast_index".into(), 0.into());
            fields.insert("refr_index".into(), number.into());
            if let CellKey::Ext(_) = &win.target {
                let pos = item["translation"]
                    .as_array()
                    .ok_or_else(|| tl("Invalid transfer data").to_owned())?;
                let (Some(x), Some(y)) = (
                    pos.first().and_then(Value::as_f64),
                    pos.get(1).and_then(Value::as_f64),
                ) else {
                    return Err(tl("Invalid transfer data").into());
                };
                let (x, y) = (x + translation_offset[0], y + translation_offset[1]);
                if exterior_at(x, y) != win.target {
                    return Err(tl("Exterior coordinates fall outside the target cell").into());
                }
                if translation_offset != [0., 0.] {
                    item["translation"][0] = x.into();
                    item["translation"][1] = y.into();
                }
            }
            if let Some((tag, base)) = object.import {
                let key = (tag, string(&base, "/id").to_lowercase());
                if imports.get(&key).is_some_and(|old| *old != base) {
                    return Err(tl("Conflicting imported definitions").into());
                }
                imports.insert(key, base);
            }
            self.files[active].validate_transferred_ref(&item)?;
            selection.push((win.active_name.to_lowercase(), number as u32));
            references.push(item);
        }

        let start = self.files[active].recs.len();
        let header = if masters.is_empty() {
            None
        } else {
            let snap = self.files[active].snap(0);
            self.files[active].append_transfer_masters(&masters)?;
            Some(snap)
        };
        let result = (|| -> Result<(usize, Option<mfrcs::core::RecSnap>), String> {
            for ((tag, id), base) in imports {
                let anchor = self.anchor_for(active, &tag);
                let index = self.files[active].insert_new(anchor, base)?;
                let rec = &self.files[active].recs[index];
                if rec.tag != tag || rec.id.to_lowercase() != id || rec.deleted() {
                    return Err(tl("Invalid transfer data").into());
                }
            }
            if source_file == active {
                let snapshot = self.files[active].snap(source_record);
                self.files[active].commit_transferred_refs(source_record, &cell)?;
                Ok((source_record, Some(snapshot)))
            } else {
                let anchor = self.anchor_for(active, b"CELL");
                let mut header = cell.clone();
                header["references"] = Value::Array(Vec::new());
                let record = self.files[active].insert_new(anchor, header)?;
                self.files[active].commit_transferred_refs(record, &cell)?;
                Ok((record, None))
            }
        })();
        let (record, original) = match result {
            Ok(result) => result,
            Err(err) => {
                self.files[active].recs.truncate(start);
                if let Some(snap) = header {
                    self.files[active].restore(0, snap);
                }
                return Err(err);
            }
        };

        let group = self.new_undo_group();
        if let Some(snap) = header {
            self.undo.push(Undo {
                grp: group,
                file: active,
                rec: 0,
                snap,
            });
        }
        for rec in start..self.files[active].recs.len() {
            let mut snap = self.files[active].snap(rec);
            snap.hidden = true;
            self.undo.push(Undo {
                grp: group,
                file: active,
                rec,
                snap,
            });
        }
        if let Some(snap) = original {
            self.undo.push(Undo {
                grp: group,
                file: active,
                rec: record,
                snap,
            });
        }
        self.redo.clear();
        self.max_ref = last;
        self.new_refs = self.new_refs.saturating_add(count as u32);
        self.rebuild();
        self.recount_refs();
        self.load_cv_objects((active, record));
        self.cv_sel = Some((active, record));
        self.r3.cell = Some((active, record));
        self.r3.sel_after = Some(selection);
        self.r3.reload = true;
        Ok(count)
    }
}

fn exterior_at(x: f64, y: f64) -> CellKey {
    CellKey::Ext(format!(
        "{},{}",
        (x / 8192.).floor() as i32,
        (y / 8192.).floor() as i32
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn copies_reference_fields_and_imports_with_one_undo() {
        let mut app = super::super::audit_tests::app();
        let record = app.files[0]
            .insert_new(
                0,
                json!({
                    "type": "Cell", "flags": "", "name": "Transfer room",
                    "data": { "flags": "IS_INTERIOR", "grid": [0, 0] },
                    "references": []
                }),
            )
            .unwrap();
        let base = json!({"type": "Static", "flags": "", "id": "copy_wall", "mesh": ""});
        let reference = json!({
            "id": "copy_wall", "mast_index": 1, "refr_index": 414, "temporary": false,
            "translation": [10.5, 20.0, 30.0], "rotation": [0.1, 0.2, 0.3],
            "scale": 2.75, "object_count": 1, "health_left": 13, "charge_left": 20
        });
        let packet = Packet {
            source: "Source.esp".into(),
            objects: vec![Object {
                tag: *b"STAT",
                reference: reference.clone(),
                base,
            }],
            skipped: vec![],
            extras: vec![],
        };
        let packet = read_packet(&format!(
            "{PREFIX}{}",
            serde_json::to_string(&packet).unwrap()
        ))
        .unwrap();
        let mut win = Transfer::new(packet, CellKey::Int("transfer room".into()), 0, app.files[0].name());
        app.r3.cell = Some((0, record));
        app.max_ref = 100;
        app.rebuild();
        assert!(app.check_transfer(&mut win).is_empty());
        assert_eq!(
            app.files[0].record_json(record).unwrap()["references"],
            json!([])
        );
        win.choices[0].import = true;
        let ready = app.check_transfer(&mut win);
        assert_eq!(ready.len(), 1);
        assert_eq!(app.commit_transfer(&win, ready).unwrap(), 1);
        assert!(app.find_winner(b"STAT", "copy_wall").is_some());

        let saved = &app.files[0].record_json(record).unwrap()["references"][0];
        for field in [
            "id",
            "scale",
            "object_count",
            "health_left",
            "charge_left",
            "temporary",
        ] {
            assert_eq!(saved[field], reference[field], "{field}");
        }
        assert_eq!(saved["translation"], reference["translation"]);
        assert!((saved["rotation"][2].as_f64().unwrap() - 0.3).abs() < 1e-6);
        assert_eq!(saved["refr_index"], 101);
        assert_eq!(saved["mast_index"], 0);
        app.do_undo();
        assert!(app.find_winner(b"STAT", "copy_wall").is_none());
        assert_eq!(
            app.files[0].record_json(record).unwrap()["references"],
            json!([])
        );
    }

    #[test]
    fn appending_masters_keeps_declared_indices() {
        let mut app = super::super::audit_tests::app();
        let f = &mut app.files[0];
        f.append_transfer_masters(&[("First.esm".into(), 40)])
            .unwrap();
        let first = f.raw(0).to_vec();
        f.append_transfer_masters(&[("Another.esm".into(), 80)])
            .unwrap();
        assert_eq!(
            super::super::render::masters_of(f),
            ["first.esm", "another.esm"]
        );
        assert_eq!(&f.raw(0)[8..first.len()], &first[8..]);
        assert!(mfrcs::core::PluginFile::from_bytes(
            "saved.esp",
            f.to_bytes(),
            Some("windows-1251")
        )
        .is_ok());
    }

    #[test]
    fn invalid_dependency_keeps_the_destination_untouched() {
        let mut app = super::super::audit_tests::app();
        let base = json!({"type": "Static", "flags": "", "id": "missing_model", "mesh": "nothing\\absent.nif"});
        let reference = json!({
            "id": "missing_model", "mast_index": 0, "refr_index": 1, "temporary": false,
            "translation": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0], "owner": "missing_npc"
        });
        let mut win = Transfer {
            packet: Packet {
                source: "Source.esp".into(),
                objects: vec![Object {
                    tag: *b"STAT",
                    reference,
                    base,
                }],
                skipped: vec![],
                extras: vec![],
            },
            ..Transfer::new(Packet { source: String::new(), objects: vec![], skipped: vec![], extras: vec![] }, CellKey::Int("test".into()), 0, app.files[0].name())
        };
        win.choices = vec![Choice { import: true, ..Choice::default() }];
        let before = app.files[0].to_bytes();
        assert!(app.check_transfer(&mut win).is_empty());
        assert!(win.issues[0].iter().any(|issue| issue.path == "ref/owner"));
        assert!(win.issues[0].iter().any(|issue| issue.path == "base/mesh"));
        assert_eq!(app.files[0].to_bytes(), before);
    }

    #[test]
    fn copies_new_dependencies_by_chain_and_pastes_them_only_in_copy_all_mode() {
        use mfrcs::core::{template, PluginFile};
        // источник: мастер с m_item, активный плагин с новыми записями
        let mut src = super::super::audit_tests::app();
        let mut m = template(b"MISC").unwrap();
        m["id"] = json!("m_item");
        src.insert_value(*b"MISC", m.clone()).unwrap();
        let master = PluginFile::from_bytes("master.esm", src.files[0].to_bytes(), Some("windows-1251")).unwrap();
        src.files = vec![master, super::super::audit_tests::app().files.remove(0)];
        src.active = Some(1);
        src.rebuild();
        let mut g = template(b"GLOB").unwrap();
        g["id"] = json!("new_glob");
        src.insert_value(*b"GLOB", g).unwrap();
        let mut item = template(b"MISC").unwrap();
        item["id"] = json!("new_item");
        src.insert_value(*b"MISC", item).unwrap();
        let mut unused = template(b"MISC").unwrap();
        unused["id"] = json!("new_unused");
        src.insert_value(*b"MISC", unused).unwrap();
        src.rebuild();
        let text = "Begin new_script\r\nset new_glob to 1\r\nplayer->additem \"new_item\" 1 ; new_unused in a comment\r\nEnd";
        let compiled = src.compile_text(text).expect("test script compiles");
        src.insert_value(*b"SCPT", mfrcs::scriptenv::script_value(&compiled, text, json!({"type": "Script", "flags": "", "id": "new_script"}))).unwrap();
        let mut chest = template(b"CONT").unwrap();
        chest["id"] = json!("new_chest");
        chest["script"] = json!("new_script");
        chest["inventory"] = json!([[1, "new_item"], [2, "m_item"]]);
        src.insert_value(*b"CONT", chest).unwrap();
        src.rebuild();
        let r = |id: &str, n: u32| json!({"id": id, "mast_index": 0, "refr_index": n, "temporary": true, "translation": [1.0, 2.0, 3.0], "rotation": [0.0, 0.0, 0.0]});
        let base = |app: &App, tag: &[u8; 4], id: &str| { let (f, r) = app.find_winner(tag, id).unwrap(); app.files[f].record_json(r).unwrap() };
        let objects = vec![
            Object { tag: *b"CONT", reference: r("new_chest", 1), base: base(&src, b"CONT", "new_chest") },
            Object { tag: *b"MISC", reference: r("m_item", 2), base: base(&src, b"MISC", "m_item") },
        ];
        let extras = src.collect_extras(&objects);
        let ids: Vec<String> = extras.iter().map(|e| format!("{}:{}", String::from_utf8_lossy(&e.tag), string(&e.value, "/id"))).collect();
        assert_eq!(ids, ["GLOB:new_glob", "MISC:new_item", "SCPT:new_script"], "scripts, inventory and globals by chain, nothing from masters or comments");
        let packet = Packet { source: "Source.esp".into(), objects, skipped: vec![], extras };
        let text = format!("{PREFIX}{}", serde_json::to_string(&packet).unwrap());

        // приёмник: m_item уже есть, новых записей нет
        let mut dst = super::super::audit_tests::app();
        dst.insert_value(*b"MISC", m).unwrap();
        let cell = dst.insert_value(*b"CELL", json!({
            "type": "Cell", "flags": "", "name": "Transfer room",
            "data": { "flags": "IS_INTERIOR", "grid": [0, 0] }, "references": []
        })).unwrap();
        dst.rebuild();
        let (_, cell) = cell;
        dst.r3.cell = Some((0, cell));
        dst.max_ref = 100;
        let mut win = Transfer::new(read_packet(&text).unwrap(), CellKey::Int("transfer room".into()), 0, dst.files[0].name());
        let ready = dst.check_transfer(&mut win);
        assert_eq!(ready.len(), 1, "only the object whose records exist is pasted");
        assert!(win.extra_imports.is_empty());
        assert!(!win.issues[0].is_empty() && win.issues[1].is_empty());
        assert_eq!(dst.commit_transfer(&win, ready).unwrap(), 1);
        assert!(dst.find_winner(b"CONT", "new_chest").is_none() && dst.find_winner(b"SCPT", "new_script").is_none());
        dst.do_undo();
        assert_eq!(dst.files[0].record_json(cell).unwrap()["references"], json!([]));

        win.all = true;
        let ready = dst.check_transfer(&mut win);
        assert_eq!(ready.len(), 2);
        assert_eq!(win.extra_imports.len(), 3);
        assert!(win.extra_issues.is_empty(), "{:?}", win.extra_issues.iter().map(|i| i.value.clone()).collect::<Vec<_>>());
        assert_eq!(dst.commit_transfer(&win, ready).unwrap(), 2);
        for (tag, id) in [(b"CONT", "new_chest"), (b"SCPT", "new_script"), (b"GLOB", "new_glob"), (b"MISC", "new_item")] {
            assert!(dst.find_winner(tag, id).is_some(), "{id} is added");
        }
        assert!(dst.find_winner(b"MISC", "new_unused").is_none());
        assert_eq!(dst.files[0].record_json(cell).unwrap()["references"].as_array().unwrap().len(), 2);
        dst.do_undo();
        for (tag, id) in [(b"CONT", "new_chest"), (b"SCPT", "new_script"), (b"GLOB", "new_glob"), (b"MISC", "new_item")] {
            assert!(dst.find_winner(tag, id).is_none(), "one undo removes {id}");
        }
    }

    #[test]
    fn copy_all_mode_reports_what_a_new_record_needs_and_the_destination_lacks() {
        let mut dst = super::super::audit_tests::app();
        let base = json!({"type": "Container", "flags": "", "id": "lone_chest", "name": "", "mesh": "", "script": "lone_script",
            "encumbrance": 0.0, "container_flags": 8, "inventory": []});
        let script = json!({"type": "Script", "flags": "", "id": "lone_script", "header": {"num_shorts": 0, "num_longs": 0, "num_floats": 0, "bytecode_length": 0, "variables_length": 0}, "variables": [], "bytecode": [], "text": "Begin lone_script\r\nEnd"});
        let mut ench = json!({"type": "Misc", "flags": "", "id": "lone_item", "name": "", "mesh": "", "icon": "", "script": "absent_script", "data": {"weight": 0.0, "value": 0, "flags": 0}});
        ench["enchanting"] = json!(null);
        let packet = Packet {
            source: "Source.esp".into(),
            objects: vec![Object { tag: *b"CONT", reference: json!({"id": "lone_chest", "mast_index": 0, "refr_index": 1, "temporary": true, "translation": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0]}), base }],
            skipped: vec![],
            extras: vec![Extra { tag: *b"SCPT", value: script }, Extra { tag: *b"MISC", value: ench }],
        };
        let mut win = Transfer::new(packet, CellKey::Int("test".into()), 0, dst.files[0].name());
        win.all = true;
        let before = dst.files[0].to_bytes();
        let ready = dst.check_transfer(&mut win);
        assert_eq!(ready.len(), 1);
        assert_eq!(win.extra_imports.len(), 1, "only the records the objects need are imported");
        assert!(win.extra_issues.is_empty());
        win.packet.extras[0].value["text"] = json!("Begin lone_script\r\nplayer->additem lone_item 1\r\nEnd");
        dst.check_transfer(&mut win);
        assert_eq!(win.extra_imports.len(), 2, "IDs named in a new script come along");
        assert!(win.extra_issues.iter().any(|i| i.value.starts_with("absent_script")), "a missing dependency of a new record is reported");
        assert_eq!(dst.files[0].to_bytes(), before);
        // окно вставки рисуется в обоих режимах и показывает выбор
        let ctx = eframe::egui::Context::default();
        let mut texts = Vec::new();
        for all in [true, false] {
            win.all = all;
            dst.check_transfer(&mut win);
            let out = ctx.run(eframe::egui::RawInput::default(), |ctx| {
                eframe::egui::CentralPanel::default().show(ctx, |ui| { dst.transfer_ui(ui, &mut win); });
            });
            for shape in &out.shapes {
                if let eframe::egui::Shape::Text(t) = &shape.shape { texts.push(t.galley.text().to_owned()); }
            }
        }
        assert!(texts.iter().any(|t| t.starts_with("Copy new records too")), "{texts:?}");
        assert!(texts.iter().any(|t| t.starts_with("References to paste: 0 of 1")), "{texts:?}");
    }
}
