
use super::assets::Assets;
use super::i18n::tl;
use super::render::{le_u32, masters_of, text, PLACEABLE};
use super::tools::{subs_of, Issue};
#[cfg(test)]
use super::ui::App;
use mfrcs::core::PluginFile;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

fn placeable(tag: &[u8; 4]) -> bool { tag == b"LEVI" || PLACEABLE.contains(&tag) }

pub(super) fn dialogue_conflicts(files: &[PluginFile], active: Option<usize>) -> Vec<Issue> {
    let mut winners = HashMap::new();
    for (f, file) in files.iter().enumerate() {
        for (r, rec) in file.recs.iter().enumerate().skip(1) {
            if rec.hidden || !(*b"DIAL" == rec.tag || placeable(&rec.tag)) { continue; }
            let id = if rec.tag == *b"DIAL" { rec.id.clone() } else { rec.id.to_lowercase() };
            winners.insert((rec.tag, id), (f, r));
        }
    }
    let mut objects: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    for ((tag, id), &(f, r)) in &winners {
        if *tag != *b"DIAL" && !files[f].recs[r].deleted() {
            objects.entry(id.clone()).or_default().push((f, r));
        }
    }
    let mut out = Vec::new();
    for ((tag, id), &(f, r)) in &winners {
        if *tag != *b"DIAL" || files[f].recs[r].deleted() { continue; }
        if let Some(matches) = objects.get(&id.to_lowercase()) {
            for &(of, or) in matches {
                if active.is_some_and(|a| a != f && a != of) { continue; }
                let object = &files[of].recs[or];
                let kind = tl("Topic ID matches an object");
                out.push(Issue {
                    file: f, rec: r, kind,
                    text: format!("{id} [{}] ↔ {} {} [{}]", files[f].name(), object.tag_str(), object.id, files[of].name()),
                });
            }
        }
    }
    out.sort_by(|a, b| a.text.cmp(&b.text));
    out
}

use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    mpsc::{self, Receiver},
    Arc,
};

#[derive(Default)]
struct CheckProgress {
    current: AtomicUsize,
    cancelled: AtomicBool,
}

pub(super) struct CheckJob {
    progress: Arc<CheckProgress>,
    total: usize,
    pub result: Receiver<Vec<Issue>>,
    pub started: std::time::Instant,
}

impl Drop for CheckJob {
    fn drop(&mut self) { self.progress.cancelled.store(true, Relaxed); }
}

impl CheckJob {
    pub fn start(files: Vec<PluginFile>, source: &Assets, active: Option<usize>) -> std::io::Result<Self> {
        let game = source.game.clone();
        let paths = source.paths.clone();
        let work = |file: &PluginFile| file.recs.len().saturating_sub(1);
        let all: usize = files.iter().map(work).sum();
        let scoped = active.map_or(all, |i| work(&files[i]));
        let total = 2 * (all + scoped);
        let progress = Arc::new(CheckProgress::default());
        let update = Arc::clone(&progress);
        let (sender, result) = mpsc::channel();
        let started = std::time::Instant::now();
        std::thread::Builder::new().name("check-all".into()).spawn(move || {
            let mut assets = Assets::with_paths(game, paths);
            if let Some(issues) = check_all(&files, &mut assets, active, || {
                if update.cancelled.load(Relaxed) { return false; }
                update.current.fetch_add(1, Relaxed);
                true
            }) {
                let _ = sender.send(issues);
            }
        })?;
        Ok(Self { progress, total, result, started })
    }

    pub fn percent(&self) -> usize {
        self.progress.current.load(Relaxed).saturating_mul(100)
            .checked_div(self.total).unwrap_or(0).min(99)
    }
}

fn id(value: &Value) -> &str { value.as_str().unwrap_or_default() }

pub(super) fn sound_exists(assets: &mut Assets, path: &str) -> bool {
    if path.trim().is_empty() { return false; }
    assets.resolve("Sound", path).is_ok()
}

#[cfg(test)]
pub(super) fn plugin_checks(app: &mut App, active: Option<usize>) -> Vec<Issue> {
    check_all(&app.files, &mut app.assets, active, || true).unwrap()
}

fn check_all(files: &[PluginFile], assets: &mut Assets, active: Option<usize>, mut step: impl FnMut() -> bool) -> Option<Vec<Issue>> {
    let mut out = super::tools::run_checks_with_progress(files, active, &mut step)?;
    let mut winners: HashMap<([u8; 4], String), (usize, usize)> = HashMap::new();
    let mut cells = HashMap::new();
    for (f, file) in files.iter().enumerate() {
        for (r, rec) in file.recs.iter().enumerate().skip(1) {
            if !step() { return None; }
            if rec.hidden { continue; }
            if rec.tag == *b"CELL" && rec.extra.is_empty() { cells.insert(rec.id.to_lowercase(), (f, r)); }
            winners.insert((rec.tag, rec.id.to_lowercase()), (f, r));
        }
    }
    let present = |tag, name: &str| winners.get(&(tag, name.to_lowercase())).is_some_and(|&(f, r)| !files[f].recs[r].deleted());
    let objects: HashSet<_> = winners.iter().filter(|((tag, _), (f, r))| placeable(tag) && !files[*f].recs[*r].deleted()).map(|((_, name), _)| name.clone()).collect();
    let objects_owned: HashSet<_> = winners.iter().filter(|((tag, _), (f, r))| super::refform::extra_caps(tag).0 && !files[*f].recs[*r].deleted()).map(|((_, name), _)| name.clone()).collect();
    let mut paths = HashMap::new();
    for (f, file) in files.iter().enumerate() {
        if active.is_some_and(|a| a != f) { continue; }
        let masters = masters_of(file);
        let mut numbers = HashMap::new();
        // реплика другого типа, чем её тема: в игре такая не показывается
        let mut topic: Option<(usize, usize)> = None;
        for r in file.order() {
            let rec = &file.recs[r];
            if rec.hidden || rec.deleted() { continue; }
            if rec.tag == *b"DIAL" { topic = Some((r, super::dialogue::dial_type(file.raw(r)))); }
            else if let (b"INFO", Some((t, kind))) = (&rec.tag, topic) {
                let own = super::dialogue::dial_type(file.raw(r));
                if own != kind {
                    let name = |i: usize| tl(super::dialogue::TABS.get(i).copied().unwrap_or("?"));
                    out.push(Issue { file: f, rec: r, kind: tl("Response type differs from its topic"), text: format!("INFO «{}» {}: {} ≠ {}", file.recs[t].id, rec.id, name(own), name(kind)) });
                }
            }
        }
        for (r, rec) in file.recs.iter().enumerate().skip(1) {
            if !step() { return None; }
            if rec.hidden || rec.deleted() { continue; }
            let mut issue = |kind, detail: String| out.push(Issue { file: f, rec: r, kind, text: format!("{} «{}» {} · {detail}", rec.tag_str(), rec.id, rec.extra) });
            let has_object = |name: &str| objects.contains(&name.to_lowercase());
            let check_path = |assets: &mut Assets, paths: &mut HashMap<(String, String), bool>, kind: &str, path: &str| {
                *paths.entry((kind.to_string(), path.replace('/', "\\").to_lowercase())).or_insert_with(|| {
                    if kind == "Sound" { sound_exists(assets, path) }
                    else { !path.trim().is_empty() && assets.resolve(kind, path).is_ok() }
                })
            };
            let raw = subs_of(file.raw(r));
            if rec.tag == *b"SOUN" {
                let name = raw.iter().find(|(t, _)| *t == b"FNAM").map(|(_, d)| text(file.enc, d)).unwrap_or_default();
                if name.trim().is_empty() {
                    issue(tl("Missing sound file"), tl("Sound filename is empty").into());
                } else if !check_path(assets, &mut paths, "Sound", &name) {
                    let alternative = name.rsplit_once('.').map(|(stem, _)| format!("{stem}.mp3"));
                    let detail = alternative.filter(|alt| !alt.eq_ignore_ascii_case(&name) && check_path(assets, &mut paths, "Sound", alt))
                        .map_or_else(|| name.clone(), |alt| format!("{name} · {} {alt}", tl("OpenMW playback fallback:")));
                    issue(tl("Missing sound file"), detail);
                }
                if let Some((_, data)) = raw.iter().find(|(t, d)| *t == b"DATA" && d.len() >= 3) {
                    if data[1] > data[2] { issue(tl("Invalid sound range"), format!("{} {} · {} {}", tl("Min Range"), data[1], tl("Max Range"), data[2])); }
                }
            }

            if rec.tag == *b"CELL" {
                let mut moved = None;
                for (i, (tag, data)) in raw.iter().enumerate() {
                    if *tag == b"MVRF" { moved = Some(le_u32(data, 0)); }
                    if *tag != b"FRMR" || data.len() != 4 { continue; }
                    let packed = le_u32(data, 0);
                    if moved.take() == Some(packed) { continue; }
                    if packed & 0x00ff_ffff == 0 || raw[i + 1..].iter()
                        .take_while(|(tag, _)| !matches!(*tag, b"FRMR" | b"MVRF"))
                        .any(|(tag, _)| *tag == b"DELE")
                    { continue; }
                    if let Some(previous) = numbers.insert(packed, r) {
                        let other = &file.recs[previous];
                        issue(tl("Duplicate RefNum"), format!("#{packed:08X} ↔ {} {}", other.id, other.extra));
                    }
                }
                let Ok(value) = file.record_json(r) else { continue };
                for reference in value["references"].as_array().into_iter().flatten() {
                    if reference["deleted"].as_bool() == Some(true) { continue; }
                    let number = reference["refr_index"].as_u64().unwrap_or_default();
                    let master = reference["mast_index"].as_u64().unwrap_or_default();
                    let ref_id = id(&reference["id"]);
                    let prefix = format!("{ref_id} [#{master:02X}:{number:06X}]");
                    if master as usize > masters.len() {
                        issue(tl("Invalid placed reference"), format!("{prefix} · {}", tl("Invalid master index")));
                    }
                    if ref_id.is_empty() || !has_object(ref_id) && !present(*b"BODY", ref_id) {
                        issue(tl("Missing base object:"), prefix.clone());
                    }
                    for (field, tag, label) in [
                        ("owner", *b"NPC_", "Missing owner"),
                        ("owner_faction", *b"FACT", "Missing faction"),
                        ("owner_global", *b"GLOB", "Missing global"),
                        ("soul", *b"CREA", "Missing creature soul"),
                        ("key", *b"MISC", "Missing key"),
                        ("trap", *b"SPEL", "Missing trap spell"),
                    ] {
                        let name = id(&reference[field]);
                        if !name.is_empty() && !present(tag, name) && !(field == "owner" && present(*b"CREA", name)) {
                            issue(tl("Invalid placed reference"), format!("{prefix} · {} «{name}»", tl(label)));
                        }
                    }
                    // владелец бывает только у того, что можно взять или использовать; у НПЦ, существа или статика
                    // это след массового назначения или перепутанного ID
                    let owned = [id(&reference["owner"]), id(&reference["owner_faction"]), id(&reference["owner_global"])].into_iter().find(|s| !s.is_empty());
                    if let Some(by) = owned {
                        let key = ref_id.to_lowercase();
                        let tag = [*b"NPC_", *b"CREA", *b"LEVC", *b"STAT", *b"BODY"].into_iter().find(|t| present(*t, &key)).filter(|_| !objects_owned.contains(&key));
                        if let Some(tag) = tag { issue(tl("Owner on an object that cannot be owned"), format!("{prefix} · {} · {} «{by}»", tl(super::ui::type_title(&tag)), tl("Owner"))); }
                    }
                    let target = id(&reference["destination"]["cell"]);
                    if !target.is_empty() && !cells.get(&target.to_lowercase()).is_some_and(|&(f, r)| !files[f].recs[r].deleted()) {
                        issue(tl("Missing destination cell"), format!("{prefix} → {target}"));
                    }
                    if reference["scale"].as_f64().is_some_and(|v| v < 0.)
                        || reference["object_count"].as_u64() == Some(0)
                        || reference["health_left"].as_i64().is_some_and(|v| v < -1)
                        || reference["owner_faction_rank"].as_u64().is_some_and(|rank| rank != u32::MAX as u64 && (rank > 9 || id(&reference["owner_faction"]).is_empty()))
                        || reference["charge_left"].as_u64().is_some_and(|v| v != u32::MAX as u64 && v > i32::MAX as u64) {
                        issue(tl("Invalid placed reference"), format!("{prefix} · {}", tl("Check scale, count, charge and faction rank")));
                    }
                }
                continue;
            }

            for (record_field, kind) in [(b"MODL", "Meshes"), (b"ITEX", "Icons")] {
                if let Some((_, data)) = raw.iter().find(|(t, _)| *t == record_field) {
                    let path = text(file.enc, data);
                    if !path.is_empty() && !check_path(assets, &mut paths, kind, &path) {
                        issue(tl("Missing resource file"), format!("{kind}\\{path}"));
                    }
                }
            }
            if !matches!(&rec.tag, b"LEVI" | b"LEVC" | b"NPC_" | b"CREA" | b"CONT" | b"WEAP" | b"ARMO" | b"CLOT" | b"BOOK" | b"MISC" | b"LOCK" | b"REPA" | b"PROB" | b"APPA" | b"INGR" | b"ALCH" | b"SSCR" | b"SPEL" | b"ENCH" | b"BSGN" | b"RACE" | b"CLAS" | b"FACT" | b"REGN" | b"SNDG" | b"DOOR" | b"LIGH" | b"ACTI") {
                continue;
            }
            let Ok(value) = file.record_json(r) else { continue };
            let script = id(&value["script"]);
            if !script.is_empty() && !present(*b"SCPT", script) { issue(tl("Missing script"), script.into()); }
            let enchantment = id(&value["enchanting"]);
            if !enchantment.is_empty() && !present(*b"ENCH", enchantment) { issue(tl("Missing enchantment"), enchantment.into()); }
            if matches!(&rec.tag, b"LEVI" | b"LEVC") {
                if value["chance_none"].as_u64().is_some_and(|n| n > 100) {
                    issue(tl("Invalid leveled list"), format!("Chance None = {}", value["chance_none"]));
                }
                for entry in value[if rec.tag == *b"LEVI" { "items" } else { "creatures" }].as_array().into_iter().flatten() {
                    let name = id(&entry[0]);
                    let valid = if rec.tag == *b"LEVC" {
                        present(*b"CREA", name) || present(*b"NPC_", name) || present(*b"LEVC", name)
                    } else {
                        super::render::PLACEABLE.iter().copied()
                            .filter(|tag| matches!(*tag, b"ALCH" | b"APPA" | b"ARMO" | b"BOOK" | b"CLOT" | b"INGR" | b"LIGH" | b"LOCK" | b"MISC" | b"PROB" | b"REPA" | b"WEAP"))
                            .any(|tag| present(*tag, name)) || present(*b"LEVI", name)
                    };
                    if !valid { issue(tl("Missing leveled list entry"), name.into()); }
                    if entry[1].as_u64() == Some(0) { issue(tl("Invalid leveled list"), format!("{name} · {} 0", tl("Level"))); }
                }
            }
            for field in ["weight", "value", "quality", "uses", "enchant", "cost", "health", "mana", "fatigue", "gold", "scale"] {
                if let Some(n) = value["data"][field].as_f64().or_else(|| value[field].as_f64()) {
                    if n < 0. || n == 0. && matches!(field, "quality" | "uses" | "scale") {
                        issue(tl("Invalid record value"), format!("{field} = {n}"));
                    }
                }
            }
            for (field, tag) in [("race", *b"RACE"), ("class", *b"CLAS"), ("faction", *b"FACT"), ("open_sound", *b"SOUN"), ("close_sound", *b"SOUN"), ("sound", if rec.tag == *b"CREA" { *b"CREA" } else { *b"SOUN" })] {
                let name = id(&value[field]);
                if !name.is_empty() && !present(tag, name) { issue(tl("Missing record dependency"), format!("{field} → {} «{name}»", String::from_utf8_lossy(&tag))); }
            }
            if rec.tag == *b"SSCR" && !present(*b"SCPT", &rec.id) {
                issue(tl("Missing script"), rec.id.clone());
            }
            for spell in value["spells"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                if !present(*b"SPEL", spell) { issue(tl("Missing record dependency"), format!("SPEL · {spell}")); }
            }
        }
    }
    Some(out)
}


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn owner_of_an_npc_is_reported_and_never_assigned() {
        let mut app = crate::app::audit_tests::app();
        for (tag, id) in [(b"NPC_", "healer"), (b"NPC_", "butcher"), (b"STAT", "rock"), (b"MISC", "cup")] {
            let mut v = mfrcs::core::template(tag).unwrap();
            v["id"] = json!(id);
            app.insert_value(*tag, v).unwrap();
        }
        let r = |id: &str, n: u32, owner: Option<&str>| { let mut v = json!({"id": id, "mast_index": 0, "refr_index": n, "temporary": true, "translation": [0., 0., 0.], "rotation": [0., 0., 0.]}); if let Some(o) = owner { v["owner"] = json!(o); } v };
        let (f, _) = app.insert_value(*b"CELL", json!({"type": "Cell", "flags": "", "name": "Shack", "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
            "references": [r("healer", 1, Some("butcher")), r("rock", 2, Some("butcher")), r("cup", 3, Some("healer")), r("butcher", 4, None)]})).unwrap();
        app.rebuild();
        let hit: Vec<String> = plugin_checks(&mut app, None).into_iter().filter(|i| i.kind == tl("Owner on an object that cannot be owned")).map(|i| i.text).collect();
        assert_eq!(hit.len(), 2, "{hit:?}");
        assert!(hit.iter().any(|t| t.contains("healer [#00:000001]") && t.contains("«butcher»")) && hit.iter().any(|t| t.contains("rock")));

        // массовое назначение: владельца получает только кружка, выделение остаётся целым
        let (_, rec) = app.find_winner(b"CELL", "Shack").unwrap();
        app.r3_load_cell(f, rec);
        app.r3.sel = (0..app.r3.insts.len()).filter(|&i| app.r3.editable(i)).collect();
        let picked = app.r3.sel_refs().len();
        assert_eq!(picked, 4);
        let s = app.r3.insts.iter().find(|s| s.num == 3).unwrap();
        let src = crate::app::r3edit::RefSrc { owner: s.owner.clone(), num: 3, file: s.file, rec: s.rec };
        app.open_ref_form(src, "cup");
        let mut rd = app.pending.iter_mut().chain(app.dlgs.iter_mut()).find_map(|d| match &mut d.kind { crate::app::ui::Kind::Rec(e) => e.rd.take(), _ => None }).unwrap();
        rd.rv["owner"] = json!("butcher");
        app.ref_apply_owner(&rd);
        assert_eq!(app.r3.sel_after.as_ref().map(|s| s.len()), Some(4));
        let cell = app.files[f].record_json(rec).unwrap();
        let of = |n: u64| cell["references"].as_array().unwrap().iter().find(|x| x["refr_index"].as_u64() == Some(n)).unwrap()["owner"].as_str().map(str::to_string);
        assert_eq!((of(1), of(2), of(3), of(4)), (Some("butcher".into()), Some("butcher".into()), Some("butcher".into()), None));

        // форма НПЦ владельца не трогает вовсе: ни назначить, ни снять
        let item = cell["references"][0].clone();
        let orig = crate::app::refform::rv_from_item(&item);
        let mut rv = orig.clone();
        assert!(crate::app::refform::patch_from_rv(b"NPC_", &item, &rv, &orig).get("owner").is_none());
        rv["extra"] = json!(false);
        assert!(crate::app::refform::patch_from_rv(b"NPC_", &item, &rv, &orig).get("owner").is_none());
    }

    /// выявленные владельцы в настоящем плагине (MFRCS_GAME, MFRCS_PLUGIN)
    #[test]
    #[ignore]
    fn list_wrong_owners_in_real_plugins() {
        let game = std::path::PathBuf::from(std::env::var("MFRCS_GAME").unwrap());
        let mut app = crate::app::audit_tests::app();
        app.files = std::env::var("MFRCS_PLUGIN").unwrap().split(',').map(|p| PluginFile::open(game.join("Data Files").join(p).to_str().unwrap(), Some("windows-1251")).unwrap()).collect();
        app.rebuild();
        for i in plugin_checks(&mut app, None).into_iter().filter(|i| i.kind == tl("Owner on an object that cannot be owned")) { println!("ВЛАДЕЛЕЦ {} {}", app.files[i.file].name(), i.text); }
    }

    #[test]
    fn scoped_checks_keep_loaded_dependencies_and_report_missing_sound_paths() {
        let mut app = crate::app::audit_tests::app();
        let seed = app.files[0].to_bytes();
        let mut master = PluginFile::from_bytes("Base.esm", seed.clone(), Some("windows-1252")).unwrap();
        let mut active = PluginFile::from_bytes("Active.esp", seed, Some("windows-1252")).unwrap();
        for (in_master, id, path) in [
            (true, "master_missing", "ambient/no-file.wav"),
            (false, "active_missing", "ambient/fallback.wav"),
            (false, "active_present", "ambient/present.wav"),
        ] {
            let file = if in_master { &mut master } else { &mut active };
            let mut record = mfrcs::core::template(b"SOUN").unwrap();
            record["id"] = json!(id);
            record["sound_path"] = json!(path);
            file.insert_new(0, record).unwrap();
        }
        let mut object = mfrcs::core::template(b"STAT").unwrap();
        object["id"] = json!("shared topic");
        master.insert_new(0, object).unwrap();
        active.insert_new(0, json!({"type":"Dialogue", "flags":"", "id":"Shared Topic", "dialogue_type":"Topic"})).unwrap();
        app.files = vec![master, active];
        app.active = Some(1);

        let now = std::env::temp_dir().join(format!("mfrcs-plugin-checks-{}", std::process::id()));
        let path = now.join("Sound/ambient");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("fallback.mp3"), b"test").unwrap();
        fs::write(path.join("present.wav"), b"test").unwrap();
        app.assets = Assets::with_paths(now.clone(), super::super::assets::DataPaths {
            roots: vec![now.clone()], ..Default::default()
        });

        let filter = |report: &[Issue]| report.iter().filter(|row| row.kind == tl("Missing sound file")).count();
        let all = plugin_checks(&mut app, None);
        assert_eq!(filter(&all), 2);
        let only_active = plugin_checks(&mut app, Some(1));
        assert_eq!(filter(&only_active), 1);
        assert!(only_active.iter().any(|row| row.file == 1 && row.text.contains("active_missing")
            && row.text.contains("ambient/fallback.wav") && row.text.contains("ambient/fallback.mp3")));
        let conflicts = dialogue_conflicts(&app.files, Some(1));
        assert_eq!(conflicts.len(), 1);
        assert!(conflicts[0].text.contains("Shared Topic [Active.esp]"));
        assert!(conflicts[0].text.contains("STAT shared topic [Base.esm]"));

        for name in ["fallback.mp3", "present.wav"] { fs::remove_file(path.join(name)).unwrap(); }
        fs::remove_dir(path).unwrap();
        fs::remove_dir(now.join("Sound")).unwrap();
        fs::remove_dir(now).unwrap();
    }
}

#[cfg(test)]
#[test]
fn creature_sound_sources_and_npc_members_of_creature_lists_are_resolved() {
    use serde_json::json;
    let mut app = crate::app::audit_tests::app();
    let mut rat = mfrcs::core::template(b"CREA").unwrap();
    rat["id"] = json!("Rat");
    app.insert_value(*b"CREA", rat.clone()).unwrap();
    rat["id"] = json!("Plague rat");
    rat["sound"] = json!("RaT");
    app.insert_value(*b"CREA", rat).unwrap();
    let mut npc = mfrcs::core::template(b"NPC_").unwrap();
    npc["id"] = json!("cattle_arg_f01");
    app.insert_value(*b"NPC_", npc).unwrap();
    let mut list = mfrcs::core::template(b"LEVC").unwrap();
    list["id"] = json!("l_vamp_cattle");
    list["creatures"] = json!([["cattle_arg_f01",1],["missing_npc",1]]);
    app.insert_value(*b"LEVC", list).unwrap();
    let results = plugin_checks(&mut app, Some(0));
    assert!(!results.iter().any(|issue| issue.text.contains("sound → SOUN")));
    assert!(!results.iter().any(|issue| issue.text.contains("sound → CREA")));
    let entries: Vec<_> = results.iter().filter(|row| row.kind == tl("Missing leveled list entry")).collect();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].text.contains("missing_npc"));
}

#[cfg(test)]
#[test]
fn check_job_reports_record_work_and_preserves_unsaved_changes() {
    let mut app = crate::app::audit_tests::app();
    let mut sound = mfrcs::core::template(b"SOUN").unwrap();
    sound["id"] = serde_json::json!("unsaved sound");
    let (file, record) = app.insert_value(*b"SOUN", sound).unwrap();
    let job = CheckJob::start(app.files.clone(), &app.assets, Some(file)).unwrap();
    let rows = job.result.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    assert_eq!(job.progress.current.load(Relaxed), job.total);
    assert!(rows.iter().any(|issue| issue.file == file && issue.rec == record
        && issue.text.contains("unsaved sound")));
}
