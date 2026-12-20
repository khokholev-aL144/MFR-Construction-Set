// Merge several plugins (esm/esp/json) into one JSON/plugin. Later inputs win conflicts (load order semantics).
use crate::{arg, set_progress, set_range};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64dec(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        if c == b'=' { break; }
        let v = B64.iter().position(|&x| x == c)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    Some(out)
}

fn b64enc(b: &[u8]) -> String {
    let mut s = String::with_capacity((b.len() + 2) / 3 * 4);
    for ch in b.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        s.push(B64[(n >> 18) as usize & 63] as char);
        s.push(B64[(n >> 12) as usize & 63] as char);
        s.push(if ch.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if ch.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    s
}

fn rank(t: &str) -> u32 {
    const R: &[&str] = &[
        "Header", "GameSetting", "GlobalVariable", "Class", "Faction", "Race", "Sound", "Skill", "MagicEffect", "Script",
        "StartScript", "Region", "Birthsign", "LandscapeTexture", "Static", "Door", "MiscItem", "Weapon", "Container", "Spell",
        "Creature", "Bodypart", "Light", "Enchanting", "Npc", "Armor", "Clothing", "RepairItem", "Activator", "Apparatus",
        "Lockpick", "Probe", "Ingredient", "Book", "Alchemy", "LeveledItem", "LeveledCreature", "Cell", "Landscape", "PathGrid",
        "SoundGen", "Dialogue",
    ];
    R.iter().position(|x| *x == t).map(|x| x as u32).unwrap_or(100)
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).and_then(|x| x.as_str()).unwrap_or("") }
fn deleted(v: &Value) -> bool { s(v, "flags").contains("DELETED") }
fn grid(v: &Value) -> (i64, i64) {
    let g = v.get("grid").or_else(|| v.get("data").and_then(|d| d.get("grid")));
    match g.and_then(|g| g.as_array()) {
        Some(a) if a.len() == 2 => (a[0].as_i64().unwrap_or(0), a[1].as_i64().unwrap_or(0)),
        _ => (0, 0),
    }
}
fn stem(n: &str) -> String {
    let n = n.rsplit(['/', '\\']).next().unwrap_or(n).to_lowercase();
    match n.rfind('.') { Some(i) => n[..i].to_string(), None => n }
}
fn compact(v: &Value) -> Vec<u8> { serde_json::to_vec(v).unwrap() }

fn for_each_record(path: &str, f: &mut dyn FnMut(Value)) {
    use serde::de::{SeqAccess, Visitor};
    struct V<'a>(&'a mut dyn FnMut(Value));
    impl<'de, 'a> Visitor<'de> for V<'a> {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "array") }
        fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<(), S::Error> {
            while let Some(v) = seq.next_element::<Value>()? { (self.0)(v); }
            Ok(())
        }
    }
    let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("не открывается {path}: {e}"));
    let total = file.metadata().map(|m| m.len()).unwrap_or(1).max(1);
    struct Counting<R>(R, u64, u64);
    impl<R: std::io::Read> std::io::Read for Counting<R> {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.read(b)?;
            self.1 += n as u64;
            set_progress((self.1 * 1000 / self.2) as u32);
            Ok(n)
        }
    }
    let rd = std::io::BufReader::with_capacity(1 << 20, Counting(file, 0, total));
    let mut de = serde_json::Deserializer::from_reader(rd);
    serde::Deserializer::deserialize_seq(&mut de, V(f)).expect("bad json");
    de.end().expect("trailing data after JSON records");
}

// Отметки удаления (dead, dead_infos) попадают в результат, только если у него остаются внешние мастера.
struct Topic { dial: Vec<u8>, infos: Vec<(String, Vec<u8>)>, dead_infos: Vec<(String, Vec<u8>)>, touched: bool, dead: bool }

#[derive(Default)]
struct Cell { hdr: Map<String, Value>, dead: bool }

// Number allocation order is independent of record processing and master dependencies.
fn reserved_ranges(maxima: &[u32], preferred: Option<usize>) -> Vec<u32> {
    let mut reserved = vec![0; maxima.len()];
    let mut max = preferred.map_or(0, |i| maxima[i]);
    for (i, &value) in maxima.iter().enumerate() {
        if Some(i) != preferred {
            reserved[i] = max;
            max = max.max(value);
        }
    }
    reserved
}

struct MergeFiles(std::path::PathBuf);

impl MergeFiles {
    fn create() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir();
        loop {
            let path = dir.join(format!("mfrjson-merge-{}-{}", std::process::id(), SERIAL.fetch_add(1, Ordering::Relaxed)));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create merge directory: {e}"),
            }
        }
    }
}

impl Drop for MergeFiles {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

pub fn merge(a: &[String]) {
    // a[1]=merge, then OUT and INPUTS (non-flag args)
    let mut pos: Vec<String> = vec![];
    let mut i = 2;
    while i < a.len() {
        if a[i].starts_with("--") { i += 2; } else { pos.push(a[i].clone()); i += 1; }
    }
    if pos.len() < 2 { panic!("merge OUT IN1 [IN2 IN3...]"); }
    let out = pos[0].clone();
    let inputs: Vec<String> = pos[1..].to_vec();
    let output_path = std::fs::canonicalize(&out).ok();
    if inputs.iter().any(|input| input.eq_ignore_ascii_case(&out)
        || output_path.as_ref().is_some_and(|output| std::fs::canonicalize(input).is_ok_and(|source| {
            source.to_string_lossy().eq_ignore_ascii_case(&output.to_string_lossy())
        })))
    {
        panic!("output would overwrite an input plugin");
    }
    let temporary = MergeFiles::create();
    let tmp_dir = &temporary.0;

    // convert plugins to json first
    let mut jsons: Vec<String> = vec![];
    for (n, p) in inputs.iter().enumerate() {
        if p.to_lowercase().ends_with(".json") { jsons.push(p.clone()); continue; }
        let t = tmp_dir.join(format!("mfrjson_merge_{}_{}.json", std::process::id(), n));
        crate::log!("конвертирую {} -> json", p);
        let mut args = vec![String::new(), "to-json".into(), p.clone(), t.to_string_lossy().to_string()];
        if let Some(e) = arg(a, "--encoding") { args.push("--encoding".into()); args.push(e); }
        crate::to_json(&args);
        jsons.push(t.to_string_lossy().to_string());
    }
    let stems: Vec<String> = inputs.iter().map(|p| stem(p)).collect();
    if stems.iter().collect::<HashSet<_>>().len() != stems.len() {
        panic!("two merge inputs have the same plugin name");
    }
    // optional originals of Tribunal / Bloodmoon: used to translate references of later plugins that point into those masters
    let mut orig_json: [Option<String>; 2] = [None, None];
    for (k, key) in ["--tribunal", "--bloodmoon"].iter().enumerate() {
        if let Some(p) = arg(a, key) {
            if p.is_empty() { continue; }
            if p.to_lowercase().ends_with(".json") { orig_json[k] = Some(p); continue; }
            let t = tmp_dir.join(format!("mfrjson_merge_{}_o{}.json", std::process::id(), k));
            crate::log!("конвертирую {} -> json", p);
            let mut args = vec![String::new(), "to-json".into(), p.clone(), t.to_string_lossy().to_string()];
            if let Some(e) = arg(a, "--encoding") { args.push("--encoding".into()); args.push(e); }
            crate::to_json(&args);
            orig_json[k] = Some(t.to_string_lossy().to_string());
        }
    }
    let orig_stems = ["tribunal", "bloodmoon"];
    let mut ref_map: [HashMap<u32, u32>; 2] = [HashMap::new(), HashMap::new()];
    let mut unmapped = 0usize;
    let np = inputs.len();

    let mut recs: HashMap<String, (u32, Vec<u8>)> = HashMap::new();
    let mut order: Vec<String> = vec![];
    let mut dead_keys: HashSet<String> = HashSet::new();
    let mut topics: HashMap<String, Topic> = HashMap::new();
    let mut topic_order: Vec<String> = vec![];
    let mut cells: HashMap<String, Cell> = HashMap::new();
    let mut cell_order: Vec<String> = vec![];
    let mut lands: HashMap<String, Vec<u8>> = HashMap::new();
    let mut land_order: Vec<String> = vec![];
    let mut dead_lands: HashSet<String> = HashSet::new();
    let mut ltex_idx: HashMap<String, u32> = HashMap::new(); // lower id -> unified index
    let mut ltex_rec: Vec<(String, Vec<u8>)> = vec![];
    let mut ltex_conflicts = 0usize;

    // object numbering
    let mut newidx: HashMap<(u32, u32), u32> = HashMap::new(); // (origin, old idx) -> new idx (origin merged)
    let mut used: HashSet<u32> = HashSet::new();
    // MWSE_MAX_REF_INDEX (CSSE FRMR fix): new numbers go strictly above every number ever used by any input
    const REF_LIMIT: u32 = 0x3FFFFF;
    const MAX_REF_ID: &str = "MWSE_MAX_REF_INDEX";
    let mut glob_max: u32 = 0;
    let mut native_max: u32 = 0;
    let priority = |flag| {
        arg(a, flag).map(|value| value.parse::<usize>().ok()
            .filter(|&n| (1..=np).contains(&n))
            .unwrap_or_else(|| panic!("{flag}: expected an input number from 1 to {np}")) - 1)
    };
    let ref_priority = priority("--ref-priority");
    let id_priority = priority("--id-priority");
    if let Some(i) = ref_priority { crate::log!("FRMR priority: {}", inputs[i]); }
    if let Some(i) = id_priority { crate::log!("ID priority: {}", inputs[i]); }
    let mut preferred_ids = HashSet::new();
    let mut preferred_refs = HashSet::new();
    let mut in_max: Vec<u32> = vec![]; // per input: max(global, own object numbers)
    for (pi, path) in jsons.iter().enumerate() {
        let (g0, n0) = (glob_max, native_max);
        glob_max = 0; native_max = 0;
        crate::log!("[{}/{}] ищу максимальный номер объекта в {}", pi + 1, np, inputs[pi]);
        for_each_record(path, &mut |v: Value| {
            match s(&v, "type") {
                "GlobalVariable" if s(&v, "id").eq_ignore_ascii_case(MAX_REF_ID) && !deleted(&v) => {
                    if let Some(n) = v.get("value").and_then(|x| x.get("data")).and_then(|x| x.as_f64()) { glob_max = glob_max.max(n as u32); }
                }
                "Cell" => {
                    if let Some(Value::Array(refs)) = v.get("references") {
                        for r in refs {
                            if r.get("mast_index").and_then(|x| x.as_u64()).unwrap_or(0) == 0 {
                                native_max = native_max.max(r.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0) as u32);
                            }
                        }
                    }
                }
                _ => {}
            }
        });
        in_max.push(glob_max.max(native_max));
        glob_max = glob_max.max(g0); native_max = native_max.max(n0);
    }
    let prev_max = reserved_ranges(&in_max, ref_priority);
    crate::log!("{}: {} в файлах, максимальный реальный номер объекта: {}", MAX_REF_ID, glob_max, native_max);
    if glob_max.max(native_max) > REF_LIMIT { panic!("номера объектов превышают предел {REF_LIMIT}"); }
    let mut next_free = glob_max.max(native_max) + 1;
    let mut fin: HashMap<(u32, u32), (String, Value)> = HashMap::new(); // (mast_out, idx_out) -> (cell key, ref)
    let mut ext_masters: Vec<(String, Value)> = vec![];
    let mut header: Option<Value> = None;
    let mut moved_refs = 0usize;
    let (mut renumbered, mut dangling, mut dropped_deleted, mut info_ins, mut info_rep, mut info_orphan) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut unresolved_tex = 0usize;
    let mut encs: Vec<String> = vec![];

    for (pi, path) in jsons.iter().enumerate() {
        crate::log!("[{}/{}] читаю {}", pi + 1, np, inputs[pi]);
        set_range(pi as u32 * 600 / np as u32, (pi as u32 + 1) * 600 / np as u32);
        if pi == 1 {
            for o in 0..2 {
                if let Some(oj) = &orig_json[o] {
                    crate::log!("строю таблицу номеров объектов для {}", ["Tribunal", "Bloodmoon"][o]);
                    ref_map[o] = build_ref_map(oj, &fin);
                }
            }
        }
        let mut masters: Vec<String> = vec![]; // lower stems, index = mast_index-1
        let mut local_ltex: HashMap<i64, String> = HashMap::new();
        let mut local_lands: Vec<Value> = vec![];
        let mut cur_topic: Option<String> = None;
        let mut count = 0usize;
        let mut mast_origin: Vec<(u32, bool)> = vec![]; // per master slot: (origin id, merged?)
        for_each_record(path, &mut |mut v: Value| {
            count += 1;
            let t = s(&v, "type").to_string();
            match t.as_str() {
                "Header" => {
                    if let Some(e) = v.get("_arena_encoding").and_then(|x| x.as_str()) { encs.push(e.to_string()); }
                    if let Some(ms) = v.get("masters").and_then(|m| m.as_array()) {
                        for m in ms {
                            let n = m.get(0).and_then(|x| x.as_str()).unwrap_or("").to_string();
                            let st = stem(&n);
                            masters.push(st.clone());
                            if let Some(k) = stems.iter().position(|x| *x == st) {
                                if k >= pi { panic!("{}: мастер {} стоит позже в порядке слияния", inputs[pi], n); }
                                mast_origin.push((k as u32, true));
                            } else if let Some(o) = orig_stems.iter().position(|x| *x == st).filter(|o| orig_json[*o].is_some()) {
                                mast_origin.push((2000 + o as u32, false)); // translated through ref_map, not kept as an external master
                            } else {
                                let k = match ext_masters.iter().position(|(x, _)| stem(x) == st) {
                                    Some(k) => k,
                                    None => { ext_masters.push((n.clone(), m.clone())); ext_masters.len() - 1 }
                                };
                                mast_origin.push((1000 + k as u32, false));
                            }
                        }
                    }
                    header = Some(v);
                }
                "Cell" => {
                    let dead = deleted(&v);
                    let interior = v.get("data").map(|d| s(d, "flags").contains("IS_INTERIOR")).unwrap_or(false);
                    let key = if interior { format!("i:{}", s(&v, "name").to_lowercase()) } else { let g = grid(&v); format!("g:{},{}", g.0, g.1) };
                    let obj = v.as_object_mut().unwrap();
                    obj.remove("_arena_binary");
                    let refs = obj.remove("references");
                    let c = cells.entry(key.clone()).or_insert_with(|| { cell_order.push(key.clone()); Cell::default() });
                    if dead {
                        c.hdr = std::mem::take(obj);
                        c.dead = true;
                        fin.retain(|_, (ck, _)| *ck != key);
                        return;
                    }
                    if c.dead { c.hdr.clear(); c.dead = false; }
                    for (k, val) in obj.iter() {
                        if k == "name" && !interior && val.as_str().map(|x| x.is_empty()).unwrap_or(false) && c.hdr.contains_key("name") { continue; }
                        c.hdr.insert(k.clone(), val.clone());
                    }
                    if let Some(Value::Array(refs)) = refs {
                        for mut r in refs {
                            let m = r.get("mast_index").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                            let idx = r.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                            let (origin, merged) = if m == 0 { (pi as u32, true) } else {
                                match mast_origin.get(m as usize - 1) { Some(x) => *x, None => panic!("{}: ссылка на мастер #{m}, которого нет в заголовке", inputs[pi]) }
                            };
                            let del = r.get("deleted").and_then(|x| x.as_bool()).unwrap_or(false);
                            let outkey: (u32, u32);
                            if origin >= 2000 {
                                match ref_map[(origin - 2000) as usize].get(&idx) {
                                    Some(n) => outkey = (0, *n),
                                    None => { unmapped += 1; continue; }
                                }
                            } else if merged {
                                let nk = if let Some(n) = newidx.get(&(origin, idx)) { *n } else {
                                    if m != 0 { dangling += 1; }
                                    let mut n = idx;
                                    let reserve_owner = if ref_priority.is_some() { origin as usize } else { pi };
                                    if n == 0 || used.contains(&n) || n <= prev_max[reserve_owner] {
                                        if n != 0 { renumbered += 1; }
                                        while next_free == 0 || used.contains(&next_free) { next_free += 1; }
                                        if next_free > REF_LIMIT { panic!("номера объектов закончились: предел {} (0x3FFFFF) исчерпан", REF_LIMIT); }
                                        n = next_free;
                                    }
                                    used.insert(n);
                                    newidx.insert((origin, idx), n);
                                    n
                                };
                                outkey = (0, nk);
                            } else {
                                let k = (origin - 1000) as u32 + 1;
                                outkey = (k, idx);
                            }
                            if ref_priority == Some(pi) {
                                preferred_refs.insert(outkey);
                            } else if preferred_refs.contains(&outkey) {
                                continue;
                            }
                            // A deletion against a remaining master must be carried by the output.
                            if del && outkey.0 == 0 { fin.remove(&outkey); dropped_deleted += 1; continue; }
                            let ro = r.as_object_mut().unwrap();
                            ro.insert("mast_index".into(), outkey.0.into());
                            ro.insert("refr_index".into(), outkey.1.into());
                            // a moved reference (MVRF) is placed straight into its destination cell: after the merge there is no master to move it from
                            let mut ck = key.clone();
                            if outkey.0 == 0 {
                                if let Some(Value::Array(mc)) = ro.remove("moved_cell").as_ref() {
                                if mc.len() == 2 { ck = format!("g:{},{}", mc[0].as_i64().unwrap_or(0), mc[1].as_i64().unwrap_or(0)); moved_refs += 1; }
                                }
                            }
                            fin.insert(outkey, (ck, r));
                        }
                    }
                }
                "Landscape" => local_lands.push(v),
                "LandscapeTexture" => {
                    if deleted(&v) { return; }
                    let id = s(&v, "id").to_string();
                    let li = v.get("index").and_then(|x| x.as_i64()).unwrap_or(-1);
                    local_ltex.insert(li, id.clone());
                    let lk = id.to_lowercase();
                    let priority_key = format!("LandscapeTexture|{lk}");
                    if id_priority == Some(pi) {
                        preferred_ids.insert(priority_key);
                    } else if preferred_ids.contains(&priority_key) {
                        return;
                    }
                    let u = match ltex_idx.get(&lk) {
                        Some(u) => { let old = ltex_rec[*u as usize].1.clone(); let ov: Value = serde_json::from_slice(&old).unwrap(); if s(&ov, "file_name").to_lowercase() != s(&v, "file_name").to_lowercase() { ltex_conflicts += 1; crate::log!("текстура ландшафта {id}: файл заменён {} -> {}", s(&ov, "file_name"), s(&v, "file_name")); } *u }
                        None => { let u = ltex_rec.len() as u32; ltex_idx.insert(lk, u); ltex_rec.push((id.clone(), vec![])); u }
                    };
                    v.as_object_mut().unwrap().insert("index".into(), u.into());
                    ltex_rec[u as usize].1 = compact(&v);
                }
                "Dialogue" => {
                    let key = format!("{}|{}", s(&v, "id"), s(&v, "dialogue_type")); // case-sensitive: files contain both "Биография" and "биография"
                    if deleted(&v) {
                        let dead = Topic { dial: compact(&v), infos: vec![], dead_infos: vec![], touched: true, dead: true };
                        if topics.insert(key.clone(), dead).is_none() { topic_order.push(key); }
                        cur_topic = None;
                        return;
                    }
                    cur_topic = Some(key.clone());
                    match topics.get_mut(&key) {
                        Some(tp) => { tp.dial = compact(&v); tp.dead = false; }
                        None => { topic_order.push(key.clone()); topics.insert(key, Topic { dial: compact(&v), infos: vec![], dead_infos: vec![], touched: false, dead: false }); }
                    }
                }
                "DialogueInfo" => {
                    let Some(tk) = cur_topic.clone() else { info_orphan += 1; return };
                    let Some(tp) = topics.get_mut(&tk) else { info_orphan += 1; return };
                    let id = s(&v, "id").to_string();
                    let prev = s(&v, "prev_id").to_string();
                    let first_plugin = pi == 0;
                    let pos = tp.infos.iter().position(|(x, _)| *x == id);
                    tp.dead_infos.retain(|(x, _)| *x != id);
                    if deleted(&v) {
                        if let Some(p) = pos { tp.infos.remove(p); tp.touched = true; }
                        tp.dead_infos.push((id, compact(&v)));
                        return;
                    }
                    if let Some(p) = pos { tp.infos[p].1 = compact(&v); info_rep += 1; if !first_plugin { tp.touched = true; } }
                    else {
                        let at = if prev.is_empty() { 0 } else { tp.infos.iter().position(|(x, _)| *x == prev).map(|p| p + 1).unwrap_or(tp.infos.len()) };
                        tp.infos.insert(at, (id, compact(&v)));
                        if !first_plugin { info_ins += 1; tp.touched = true; }
                    }
                }
                _ => {
                    let key = key_of(&t, &v);
                    if ["id", "effect_id", "skill_id"].iter().any(|field| v.get(field).is_some()) {
                        if id_priority == Some(pi) {
                            preferred_ids.insert(key.clone());
                        } else if preferred_ids.contains(&key) {
                            return;
                        }
                    }
                    // Удалённая запись могла прийти из внешнего мастера: тогда отметка удаления нужна в результате.
                    if deleted(&v) { dead_keys.insert(key.clone()); } else { dead_keys.remove(&key); }
                    if !recs.contains_key(&key) { order.push(key.clone()); }
                    recs.insert(key, (rank(&t), compact(&v)));
                }
            }
        });
        // lands of this plugin: remap texture indices through the plugin's own LTEX table
        for mut l in local_lands {
            let g = grid(&l);
            let key = format!("g:{},{}", g.0, g.1);
            if deleted(&l) { dead_lands.insert(key.clone()); } else { dead_lands.remove(&key); }
            if let Some(ti) = l.get_mut("texture_indices").and_then(|t| t.get_mut("data")) {
                if let Some(raw) = ti.as_str().and_then(b64dec) {
                    let mut o = raw.clone();
                    for k in 0..raw.len() / 2 {
                        let v = u16::from_le_bytes([raw[2 * k], raw[2 * k + 1]]);
                        if v == 0 { continue; }
                        let nv = match local_ltex.get(&(v as i64 - 1)).and_then(|id| ltex_idx.get(&id.to_lowercase())) {
                            Some(u) => (*u + 1) as u16,
                            None => { unresolved_tex += 1; v }
                        };
                        o[2 * k..2 * k + 2].copy_from_slice(&nv.to_le_bytes());
                    }
                    *ti = Value::String(b64enc(&o));
                }
            }
            if !lands.contains_key(&key) { land_order.push(key.clone()); }
            lands.insert(key, compact(&l));
        }
        crate::log!("  записей: {count}");
    }

    // ---- assemble ----
    let mut hdr = header.expect("нет заголовка");
    if ext_masters.len() > u8::MAX as usize { panic!("too many master dependencies"); }
    {
        let h = hdr.as_object_mut().unwrap();
        h.insert("masters".into(), Value::Array(ext_masters.iter().map(|(_, m)| m.clone()).collect()));
    }
    {
        let issued = used.iter().copied().max().unwrap_or(0);
        let fin_max = glob_max.max(native_max).max(issued);
        if fin_max > REF_LIMIT { panic!("номера объектов: {} больше предела {}", fin_max, REF_LIMIT); }
        let gkey = format!("GlobalVariable|{}", MAX_REF_ID.to_lowercase());
        let rec = serde_json::json!({"type": "GlobalVariable", "flags": "", "id": MAX_REF_ID, "value": {"type": "Long", "data": fin_max}});
        if !recs.contains_key(&gkey) { order.push(gkey.clone()); }
        dead_keys.remove(&gkey);
        recs.insert(gkey, (rank("GlobalVariable"), compact(&rec)));
        crate::log!("{} в итоговом файле: {}", MAX_REF_ID, fin_max);
    }
    // Без внешних мастеров удалённым записям не на что действовать.
    let keep_dead = !ext_masters.is_empty();
    let live = |k: &String| keep_dead || !dead_keys.contains(k);
    let land_live = |k: &String| keep_dead || !dead_lands.contains(k);
    let mut outrecs: Vec<(u32, usize, Vec<u8>)> = vec![]; // rank, seq, json
    let mut seq = 0usize;
    for k in &order { if k.starts_with("PathGrid|") || !live(k) { continue; } let (r, d) = &recs[k]; outrecs.push((*r, seq, d.clone())); seq += 1; }
    for (_, d) in &ltex_rec { outrecs.push((rank("LandscapeTexture"), seq, d.clone())); seq += 1; }
    let mut used_land: HashSet<String> = HashSet::new();
    let mut used_pg: HashSet<String> = HashSet::new();
    // cells: group references
    let mut by_cell: HashMap<&String, Vec<(&(u32, u32), &Value)>> = HashMap::new();
    for (ok, (ck, r)) in &fin { by_cell.entry(ck).or_default().push((ok, r)); }
    for ck in &cell_order {
        let c = &cells[ck];
        if c.dead {
            by_cell.remove(ck);
            if keep_dead {
                let mut o = c.hdr.clone();
                o.insert("references".into(), Value::Array(vec![]));
                outrecs.push((rank("Cell"), seq, compact(&Value::Object(o)))); seq += 1;
            }
            continue;
        }
        let mut o = c.hdr.clone();
        let mut rs = by_cell.remove(ck).unwrap_or_default();
        rs.sort_by_key(|(k, r)| (r.get("temporary").and_then(|x| x.as_bool()).unwrap_or(false), **k));
        o.insert("references".into(), Value::Array(rs.into_iter().map(|(_, r)| r.clone()).collect()));
        let interior = o.get("data").map(|d| s(d, "flags").contains("IS_INTERIOR")).unwrap_or(false);
        let cname = o.get("name").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
        outrecs.push((rank("Cell"), seq, compact(&Value::Object(o)))); seq += 1;
        // the engines and the CS attach LAND and PGRD to the CELL record right before them
        if !interior && lands.contains_key(ck) && land_live(ck) && used_land.insert(ck.clone()) {
            outrecs.push((rank("Cell"), seq, lands[ck].clone())); seq += 1;
        }
        let mut pk = vec![];
        if !interior { pk.push(format!("PathGrid|{}", ck)); }
        pk.push(format!("PathGrid|n:{}", cname));
        for k in pk { if recs.contains_key(&k) && live(&k) && used_pg.insert(k.clone()) { outrecs.push((rank("Cell"), seq, recs[&k].1.clone())); seq += 1; break; } }
    }
    for k in &land_order { if land_live(k) && used_land.insert(k.clone()) { outrecs.push((rank("Cell"), seq, lands[k].clone())); seq += 1; } }
    for k in &order { if k.starts_with("PathGrid|") && live(k) && used_pg.insert(k.clone()) { outrecs.push((rank("Cell"), seq, recs[k].1.clone())); seq += 1; } }
    let orphan_refs: usize = by_cell.values().map(|v| v.len()).sum();
    if orphan_refs > 0 {
        panic!("слияние отменено: {orphan_refs} ссылок ведут в ячейки, которых нет в результате");
    }
    drop(by_cell);
    // topics
    let mut tcount = 0usize;
    // journal topics go first: the Construction Set drops INFO conditions that point to a journal topic stored later in the file
    topic_order.sort_by_key(|k| !k.ends_with("|Journal"));
    for tk in &topic_order {
        let tp = &topics[tk];
        if tp.dead && !keep_dead { continue; }
        outrecs.push((rank("Dialogue"), seq, tp.dial.clone())); seq += 1;
        if tp.dead { continue; }
        let n = tp.infos.len();
        for (i, (id, d)) in tp.infos.iter().enumerate() {
            if tp.touched {
                let mut v: Value = serde_json::from_slice(d).unwrap();
                let prev = if i > 0 { tp.infos[i - 1].0.clone() } else { String::new() };
                let next = if i + 1 < n { tp.infos[i + 1].0.clone() } else { String::new() };
                let o = v.as_object_mut().unwrap();
                if s_of(o, "prev_id") != prev || s_of(o, "next_id") != next {
                    o.insert("prev_id".into(), Value::String(prev));
                    o.insert("next_id".into(), Value::String(next));
                    o.remove("_arena_binary");
                }
                outrecs.push((rank("Dialogue"), seq, compact(&v)));
            } else { outrecs.push((rank("Dialogue"), seq, d.clone())); }
            let _ = id;
            seq += 1;
        }
        if keep_dead { for (_, d) in &tp.dead_infos { outrecs.push((rank("Dialogue"), seq, d.clone())); seq += 1; } }
        tcount += 1;
    }
    let _ = tcount;
    outrecs.sort_by_key(|(r, s, _)| (*r, *s));
    // header num_objects
    hdr.as_object_mut().unwrap().insert("num_objects".into(), (outrecs.len() as u64).into());

    let output_refs = fin.len();
    // Large intermediate values are no longer needed when converting the result.
    drop((fin, recs, cells, lands, topics, newidx, used, ltex_rec));
    // ---- write json ----
    set_range(600, if out.to_lowercase().ends_with(".json") { 1000 } else { 800 });
    let json_out = if out.to_lowercase().ends_with(".json") { out.clone() } else { tmp_dir.join(format!("mfrjson_merge_{}_out.json", std::process::id())).to_string_lossy().to_string() };
    crate::fileio::atomic_write_with(std::path::Path::new(&json_out), None, |file| {
        let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
        let fmt = serde_json::ser::PrettyFormatter::with_indent(b"  ");
        let mut ser = serde_json::Serializer::with_formatter(&mut w, fmt);
        let mut sq = serde::Serializer::serialize_seq(&mut ser, Some(outrecs.len() + 1)).unwrap();
        serde::ser::SerializeSeq::serialize_element(&mut sq, &hdr).unwrap();
        for (i, (_, _, d)) in outrecs.iter().enumerate() {
            if i % 512 == 0 { set_progress((i * 1000 / outrecs.len().max(1)) as u32); }
            let v: Value = serde_json::from_slice(d).unwrap();
            serde::ser::SerializeSeq::serialize_element(&mut sq, &v).unwrap();
        }
        serde::ser::SerializeSeq::end(sq).unwrap();
        drop(ser);
        w.flush()
    }).expect("could not replace merged output");
    if json_out != out {
        let mut args = vec![String::new(), "to-plugin".into(), json_out.clone(), out.clone()];
        for f in ["--file-type", "--file-date", "--encoding"] { if let Some(x) = arg(a, f) { args.push(f.into()); args.push(x); } }
        set_range(800, 1000);
        crate::to_plugin(&args);
    }
    crate::PSCALE.store(1000 << 16, std::sync::atomic::Ordering::Relaxed);
    encs.sort(); encs.dedup();
    if encs.len() > 1 { crate::log!("ВНИМАНИЕ: у входных файлов разные кодировки: {:?}", encs); }
    if orig_json[0].is_some() || orig_json[1].is_some() { crate::log!("ссылок на объекты Tribunal/Bloodmoon без пары (пропущено): {}", unmapped); }
    crate::log!("готово: {} записей, объектов в ячейках {}, перенумеровано {}, мастера вне слияния: {}", outrecs.len() + 1, output_refs, renumbered, ext_masters.len());
    crate::log!("диалоги: вставлено INFO {info_ins}, заменено {info_rep}, без темы {info_orphan}");
    crate::log!("удалённых ссылок: {dropped_deleted}, перенесённых в другую ячейку: {moved_refs}");
    crate::log!("текстур без пары: {unresolved_tex}, замен файлов текстур: {ltex_conflicts}");
    crate::log!("ссылок на отсутствующие объекты: {dangling}, потерянных ссылок: {orphan_refs}");
}

fn s_of(o: &Map<String, Value>, k: &str) -> String { o.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string() }

/// Table "number in the original master -> number in the merged base" for one of Tribunal/Bloodmoon.
/// Objects are matched by cell, id and placement; leftovers by cell+id when that is unambiguous.
fn build_ref_map(orig: &str, fin: &HashMap<(u32, u32), (String, Value)>) -> HashMap<u32, u32> {
    fn pl(r: &Value) -> String {
        format!("{}|{}|{}", r.get("translation").map(|x| x.to_string()).unwrap_or_default(), r.get("rotation").map(|x| x.to_string()).unwrap_or_default(), r.get("scale").map(|x| x.to_string()).unwrap_or_default())
    }
    let mut full: HashMap<String, Vec<u32>> = HashMap::new();
    let mut coarse: HashMap<String, Vec<u32>> = HashMap::new();
    for ((m, n), (ck, r)) in fin.iter() {
        if *m != 0 { continue; }
        let id = s(r, "id").to_lowercase();
        full.entry(format!("{ck}|{id}|{}", pl(r))).or_default().push(*n);
        coarse.entry(format!("{ck}|{id}")).or_default().push(*n);
    }
    for v in full.values_mut() { v.sort_unstable(); }
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut used_final: HashSet<u32> = HashSet::new();
    let mut left: Vec<(String, u32)> = vec![]; // (coarse key, orig idx)
    let (mut matched, mut ambiguous) = (0usize, 0usize);
    let mut groups: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for_each_record(orig, &mut |v: Value| {
        if s(&v, "type") != "Cell" || deleted(&v) { return; }
        let interior = v.get("data").map(|d| s(d, "flags").contains("IS_INTERIOR")).unwrap_or(false);
        let key = if interior { format!("i:{}", s(&v, "name").to_lowercase()) } else { let g = grid(&v); format!("g:{},{}", g.0, g.1) };
        if let Some(Value::Array(refs)) = v.get("references") {
            for r in refs {
                if r.get("mast_index").and_then(|x| x.as_u64()).unwrap_or(0) != 0 { continue; }
                if r.get("deleted").and_then(|x| x.as_bool()).unwrap_or(false) { continue; }
                let idx = r.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                let mut ck = key.clone();
                if let Some(Value::Array(mc)) = r.get("moved_cell") { if mc.len() == 2 { ck = format!("g:{},{}", mc[0].as_i64().unwrap_or(0), mc[1].as_i64().unwrap_or(0)); } }
                let id = s(r, "id").to_lowercase();
                groups.entry(format!("{ck}|{id}|{}", pl(r))).or_default().push((idx, format!("{ck}|{id}")));
            }
        }
    });
    for (k, mut g) in groups {
        g.sort_unstable_by_key(|x| x.0);
        let fv = full.get(&k).cloned().unwrap_or_default();
        if g.len() > 1 { ambiguous += 1; }
        for (i, (idx, ck)) in g.iter().enumerate() {
            if let Some(n) = fv.get(i) { map.insert(*idx, *n); used_final.insert(*n); matched += 1; } else { left.push((ck.clone(), *idx)); }
        }
    }
    let mut rescued = 0usize;
    let mut by_coarse: HashMap<String, Vec<u32>> = HashMap::new();
    for (ck, idx) in &left { by_coarse.entry(ck.clone()).or_default().push(*idx); }
    for (ck, idxs) in by_coarse {
        let free: Vec<u32> = coarse.get(&ck).map(|v| v.iter().copied().filter(|n| !used_final.contains(n)).collect()).unwrap_or_default();
        if idxs.len() == 1 && free.len() == 1 { map.insert(idxs[0], free[0]); used_final.insert(free[0]); rescued += 1; }
    }
    crate::log!("  таблица: {} сопоставлено, {} по ячейке и id, {} без пары, {} групп с одинаковыми объектами", matched, rescued, left.len() - rescued, ambiguous);
    map
}

fn key_of(t: &str, v: &Value) -> String {
    for k in ["id", "effect_id", "skill_id"] {
        if let Some(x) = v.get(k) {
            let sx = match x { Value::String(z) => z.to_lowercase(), o => o.to_string() };
            return format!("{t}|{sx}");
        }
    }
    if t == "PathGrid" {
        let g = grid(v);
        if g != (0, 0) { return format!("PathGrid|g:{},{}", g.0, g.1); }
        return format!("PathGrid|n:{}", s(v, "cell").to_lowercase());
    }
    format!("{t}|{}", String::from_utf8_lossy(&compact(v)))
}
