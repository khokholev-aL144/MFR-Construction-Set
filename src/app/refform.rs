//! Форма объекта из окна рендера (двойной щелчок): форма записи из Object Window плюс блок Reference Data
//! с положением, поворотом, масштабом, Extra Data, телепортом и замком. У НПС и существ блок есть тоже (в оригинальном CS его нет).
use super::r3edit::{rec_cell_key, CellKey, EOp, RefSrc};
use super::render::Focus;
use super::ui::*;
use super::widgets as w;
use serde_json::{json, Number, Value};
use std::collections::HashMap;
use std::rc::Rc;

/// ширина и высота блока Reference Data в координатах форм
/// размер и место блока Reference Data: снизу формы (side = false) или справа от нее
#[derive(Clone, Copy)]
pub struct Blk { pub side: bool, pub wide: bool, pub w: f32, pub h: f32 }

/// какие группы блока нужны типу записи: у статиков только положение, поворот и масштаб, у NPC и существ блок уходит вправо
pub fn ref_blk(tag: &[u8; 4], marker: bool) -> Blk {
    let (extra, _, _, tele, lock) = extra_caps(tag);
    if marker { return Blk { side: false, wide: false, w: 372.0, h: 340.0 }; }
    if matches!(&tag[..], b"NPC_" | b"CREA") { return Blk { side: true, wide: false, w: 196.0, h: 396.0 }; }
    if !extra && !tele && !lock { return Blk { side: false, wide: false, w: 548.0, h: 172.0 }; }
    if !tele && !lock {
        // положение, поворот и Extra Data в один ряд: форма без пустого места справа
        let (_, health, soul, _, _) = extra_caps(tag);
        let rows = if health { 24.0 } else { 0.0 } + if soul { 40.0 } else { 0.0 };
        return Blk { side: false, wide: true, w: 608.0, h: 246.0 + rows };
    }
    Blk { side: false, wide: false, w: 600.0, h: 340.0 }
}

/// откуда взята стрелка DoorMarker: дверь, чья точка назначения здесь
pub struct MarkerInfo { pub door: RefSrc, pub door_cell: CellKey, pub door_item: Value }

pub struct RefEd {
    pub src: RefSrc,
    pub cell: CellKey,
    pub item: Value,
    pub rv: Value,
    pub orig: Value,
    pub owners: Rc<Vec<String>>,
    pub apply: bool,
    pub marker: Option<Box<MarkerInfo>>,
    /// положение, показанное сейчас в окне рендера (предпросмотр до сохранения)
    pub shown: Value,
    /// у стрелки: ее текущее положение в сцене
    pub mpos: [f32; 3],
    pub ask_close: bool,
    /// 1: нажата Select Marker / Select Door; 2: Save координат; 3: Revert
    pub act: u8,
    /// откуда прыгнули кнопкой Select Door / Select Marker: повторное нажатие возвращает назад
    pub back: Option<(CellKey, Focus)>,
}

/// значения формы без шагов стрелок-счетчиков
pub fn rv_same(a: &Value, b: &Value) -> bool {
    let (Some(x), Some(y)) = (a.as_object(), b.as_object()) else { return a == b };
    x.iter().filter(|(k, _)| !k.starts_with('m')).all(|(k, v)| y.get(k) == Some(v))
}
impl RefEd { pub fn dirty(&self) -> bool { !rv_same(&self.rv, &self.orig) } }

pub(super) fn nj(x: f64) -> Value { Number::from_f64(x as f32 as f64).map(Value::Number).unwrap_or(Value::Null) }
fn nd(x: f64) -> Value { Number::from_f64(x).map(Value::Number).unwrap_or(Value::Null) }
fn f3(it: &Value, k: &str) -> [f64; 3] { let a = it.get(k).and_then(|x| x.as_array()); let g = |i: usize| a.and_then(|a| a.get(i)).and_then(|x| x.as_f64()).unwrap_or(0.0); [g(0), g(1), g(2)] }

/// что можно править в Extra Data у типа записи: (поле здоровья или зарядов, подпись, душа)
pub fn extra_caps(tag: &[u8; 4]) -> (bool, bool, bool, bool, bool) {
    // (extra вообще, health/uses, soul, teleport, lock)
    let extra = matches!(&tag[..], b"ACTI" | b"CONT" | b"DOOR" | b"ALCH" | b"APPA" | b"ARMO" | b"BOOK" | b"CLOT" | b"INGR" | b"LIGH" | b"LOCK" | b"MISC" | b"PROB" | b"REPA" | b"WEAP");
    let health = matches!(&tag[..], b"WEAP" | b"ARMO" | b"LOCK" | b"PROB" | b"REPA" | b"APPA");
    (extra, health, tag == b"MISC", tag == b"DOOR", matches!(&tag[..], b"DOOR" | b"CONT"))
}

pub fn rv_from_item(it: &Value) -> Value {
    let (t, r) = (f3(it, "translation"), f3(it, "rotation"));
    let s = |k: &str| it.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let has = |k: &str| it.get(k).map_or(false, |x| !x.is_null());
    let owner = if has("owner") { s("owner") } else if has("owner_faction") { format!("Faction {}", s("owner_faction")) } else { String::new() };
    let dest = it.get("destination").filter(|x| !x.is_null());
    let extra = has("owner") || has("owner_faction") || has("owner_global") || has("health_left") || has("soul");
    json!({
        "px": nd(t[0]), "py": nd(t[1]), "pz": nd(t[2]),
        "rx": nd(r[0].to_degrees()), "ry": nd(r[1].to_degrees()), "rz": nd(r[2].to_degrees()),
        "mpx": 1.0, "mpy": 1.0, "mpz": 1.0, "mrx": 1.0, "mry": 1.0, "mrz": 1.0,
        "sc": nd(it.get("scale").and_then(|x| x.as_f64()).unwrap_or(1.0)),
        "extra": extra,
        "health": it.get("health_left").and_then(|x| x.as_i64()).unwrap_or(0),
        "soul": s("soul"),
        "owner": owner,
        "rank": it.get("owner_faction_rank").and_then(|x| x.as_i64()).unwrap_or(0),
        "global": s("owner_global"),
        "tele": dest.is_some(),
        "tcell": dest.and_then(|d| d.get("cell")).and_then(|x| x.as_str()).unwrap_or("").to_string(),
        "tdisp": "",
        "lock": has("lock_level"),
        "level": it.get("lock_level").and_then(|x| x.as_i64()).unwrap_or(0),
        "key": s("key"),
        "trap": s("trap"),
        "blocked": it.get("blocked").and_then(|x| x.as_u64()).unwrap_or(0) != 0,
    })
}

/// поля владельца из формы (общая часть для Save и Apply to Selection)
pub fn owner_patch(rv: &Value, patch: &mut serde_json::Map<String, Value>) {
    let sel = w::gs(rv, "/owner");
    let (mut o, mut og, mut of, mut ofr) = (Value::Null, Value::Null, Value::Null, Value::Null);
    if let Some(f) = sel.strip_prefix("Faction ") { of = json!(f); ofr = json!(w::gi(rv, "/rank").max(0)); }
    else if !sel.is_empty() { o = json!(sel); let g = w::gs(rv, "/global"); if !g.is_empty() { og = json!(g); } }
    patch.insert("owner".into(), o); patch.insert("owner_global".into(), og);
    patch.insert("owner_faction".into(), of); patch.insert("owner_faction_rank".into(), ofr);
}

pub fn patch_from_rv(tag: &[u8; 4], item: &Value, rv: &Value, orig: &Value) -> Value {
    let mut p = serde_json::Map::new();
    let (extra_ok, health_ok, soul_ok, tele_ok, lock_ok) = extra_caps(tag);
    p.insert("translation".into(), json!([nj(w::gf(rv, "/px")), nj(w::gf(rv, "/py")), nj(w::gf(rv, "/pz"))]));
    let rot_same = ["/rx", "/ry", "/rz"].iter().all(|k| w::gf(rv, k) == w::gf(orig, k));
    if !rot_same { p.insert("rotation".into(), json!([nj(w::gf(rv, "/rx").to_radians()), nj(w::gf(rv, "/ry").to_radians()), nj(w::gf(rv, "/rz").to_radians())])); }
    if w::gf(rv, "/sc") != w::gf(orig, "/sc") {
        let sc = w::gf(rv, "/sc").clamp(0.5, 2.0);
        p.insert("scale".into(), if (sc - 1.0).abs() < 1e-6 { Value::Null } else { nj(sc) });
    }
    if extra_ok {
        if w::gb(rv, "/extra") {
            owner_patch(rv, &mut p);
            if health_ok { p.insert("health_left".into(), json!(w::gi(rv, "/health"))); }
            if soul_ok { let s = w::gs(rv, "/soul"); p.insert("soul".into(), if s.is_empty() { Value::Null } else { json!(s) }); }
        } else {
            for k in ["owner", "owner_global", "owner_faction", "owner_faction_rank"] { p.insert(k.into(), Value::Null); }
            if health_ok { p.insert("health_left".into(), Value::Null); }
            if soul_ok { p.insert("soul".into(), Value::Null); }
        }
    }
    if tele_ok {
        if w::gb(rv, "/tele") {
            let old = item.get("destination").filter(|x| !x.is_null());
            let (t, r) = match old { Some(d) => (d.get("translation").cloned().unwrap_or(json!([0.0, 0.0, 0.0])), d.get("rotation").cloned().unwrap_or(json!([0.0, 0.0, 0.0]))), None => (json!([0.0, 0.0, 0.0]), json!([0.0, 0.0, 0.0])) };
            let (tc, td) = (w::gs(rv, "/tcell"), w::gs(rv, "/tdisp"));
            p.insert("destination".into(), json!({"translation": t, "rotation": r, "cell": if !td.is_empty() && tc == td { String::new() } else { tc }}));
        } else { p.insert("destination".into(), Value::Null); }
    }
    if lock_ok {
        if w::gb(rv, "/lock") {
            p.insert("lock_level".into(), json!(w::gi(rv, "/level")));
            let (k, t) = (w::gs(rv, "/key"), w::gs(rv, "/trap"));
            p.insert("key".into(), if k.is_empty() { Value::Null } else { json!(k) });
            p.insert("trap".into(), if t.is_empty() { Value::Null } else { json!(t) });
        } else { for k in ["lock_level", "key", "trap"] { p.insert(k.into(), Value::Null); } }
    }
    p.insert("blocked".into(), if w::gb(rv, "/blocked") { json!(1) } else { Value::Null });
    Value::Object(p)
}

impl App {
    /// открыть форму объекта из окна рендера
    pub fn open_ref_form(&mut self, src: RefSrc, id: &str) {
        let Some(cell) = self.r3_cell_key_of(&src) else { return };
        for d in self.dlgs.iter_mut().chain(self.pending.iter_mut()) {
            if let Kind::Rec(e) = &d.kind { if let Some(rd) = &e.rd { if rd.src.owner == src.owner && rd.src.num == src.num { d.open = true; return; } } }
        }
        const TAGS: [&[u8; 4]; 20] = [b"STAT", b"DOOR", b"ACTI", b"CONT", b"CREA", b"LEVC", b"NPC_", b"LIGH", b"MISC", b"WEAP", b"ARMO", b"CLOT", b"BOOK", b"INGR", b"ALCH", b"APPA", b"LOCK", b"PROB", b"REPA", b"LEVI"];
        let lc = id.to_lowercase();
        let mut found = None;
        for t in TAGS.iter() {
            if let Some(&(f, r)) = self.win.get(&(String::from_utf8_lossy(&t[..]).to_string(), lc.clone())) { found = Some((f, r, **t)); break; }
        }
        let Some((file, rec, tag)) = found else { self.log((if super::i18n::is_ru() { format!("Запись «{id}» не найдена: форма не открыта") } else { format!("Record «{id}» not found: the form is not opened") })); return };
        let mut cache: HashMap<(usize, usize), Value> = HashMap::new();
        let Some(item) = self.r3_item_json(&src, &mut cache) else { self.log((if super::i18n::is_ru() { "Объект не найден в ячейке" } else { "Object not found in the cell" })); return };
        let Ok(v) = self.files[file].record_json(rec) else { self.log((if super::i18n::is_ru() { "Не удалось прочитать запись" } else { "Failed to read the record" })); return };
        let typ = v.get("type").and_then(|x| x.as_str()).unwrap_or("").to_string();
        self.ensure_vocab(&typ, tag);
        let owners = { let mut o: Vec<String> = (*self.ids(&[b"NPC_"])).clone(); for f in self.ids(&[b"FACT"]).iter() { o.push(format!("Faction {f}")); } Rc::new(o) };
        let mut rv = rv_from_item(&item);
        // назначение двери в экстерьер: пустое имя ячейки, показываем «регион (x, y)» как TES CS
        if w::gb(&rv, "/tele") && w::gs(&rv, "/tcell").is_empty() {
            if let Some(t) = item.get("destination").and_then(|d| d.get("translation")).and_then(|t| t.as_array()) {
                let g = |i: usize| t.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0);
                let lab = self.cell_display(&CellKey::Ext(format!("{},{}", (g(0) / 8192.0).floor() as i32, (g(1) / 8192.0).floor() as i32)));
                w::set(&mut rv, "/tcell", json!(lab.clone()));
                w::set(&mut rv, "/tdisp", json!(lab));
            }
        }
        let rd = RefEd { src, cell, item, orig: rv.clone(), shown: rv.clone(), rv, owners, apply: false, marker: None, mpos: [0.0; 3], ask_close: false, act: 0, back: None };
        let title = format!("{} — {}", type_title(&tag), super::tools::label(&self.files[file].recs[rec]));
        let size = super::dialogs::dialog_size_rd(&tag, false);
        self.open_dlg(title, size, Kind::Rec(RecEd { file, rec, tag, orig: v.clone(), value: v, is_new: false, err: String::new(), sub: 0, rd: Some(Box::new(rd)) }));
    }

    /// Save формы объекта: правки Reference Data уходят в запись ячейки активного плагина
    pub fn ref_commit(&mut self, tag: &[u8; 4], rd: &RefEd) {
        if rv_same(&rd.rv, &rd.orig) { return; }
        if let Some(mk) = &rd.marker { self.marker_commit(mk, &rd.rv); return; }
        let mut patch = patch_from_rv(tag, &rd.item, &rd.rv, &rd.orig);
        // новое назначение двери: стрелку ставим у двери, ведущей обратно, а не в начало координат ячейки
        let new_cell = patch.get("destination").and_then(|d| d.get("cell")).and_then(|c| c.as_str()).map(|s| s.to_lowercase()).unwrap_or_default();
        let old_cell = rd.item.get("destination").filter(|d| !d.is_null()).map(|d| d.get("cell").and_then(|c| c.as_str()).unwrap_or("").to_lowercase());
        if !new_cell.is_empty() && old_cell.as_deref() != Some(new_cell.as_str()) {
            let tr = rd.item.get("translation").and_then(|t| t.as_array());
            let g = |i: usize| tr.and_then(|t| t.get(i)).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
            if let Some((t, r, back)) = self.door_dest_guess(&CellKey::Int(new_cell), &rd.cell, [g(0), g(1), g(2)]) {
                patch["destination"]["translation"] = json!([nj(t[0] as f64), nj(t[1] as f64), nj(t[2] as f64)]);
                patch["destination"]["rotation"] = json!([0.0, 0.0, nj(r as f64)]);
                self.status = match (back, super::i18n::is_ru()) {
                    (true, true) => "Стрелка DoorMarker поставлена у двери, ведущей обратно".to_string(),
                    (true, false) => "DoorMarker placed by the door that leads back".to_string(),
                    (false, true) => "Стрелка DoorMarker поставлена у объектов в середине ячейки".to_string(),
                    (false, false) => "DoorMarker placed by the objects in the middle of the cell".to_string(),
                };
            }
        }
        let mut sa = None;
        self.r3_commit_keep(vec![EOp::Item(rd.src.clone(), rd.cell.clone(), rd.item.clone(), patch)], &mut sa);
        self.r3.sel_after = sa;
        self.r3.reload = true;
    }

    /// Куда поставить стрелку DoorMarker новой двери-перехода в ячейку target. Если там есть дверь, ведущая
    /// обратно (её назначение в ячейке from, ближе всех к нашей двери), стрелка встаёт в 96 ед. от неё в сторону
    /// середины ячейки и смотрит туда же. Иначе берётся объект, ближайший к середине всех объектов ячейки.
    /// Возвращает (положение, поворот вокруг Z, нашлась ли дверь обратно).
    pub fn door_dest_guess(&self, target: &CellKey, from: &CellKey, door_pos: [f32; 3]) -> Option<([f32; 3], f32, bool)> {
        let f3 = |v: Option<&Value>| -> Option<[f32; 3]> {
            let a = v?.as_array()?;
            Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
        };
        // объекты ячейки из всех файлов (последний файл побеждает по ключу владелец + номер)
        let mut refs: HashMap<(String, u64), ([f32; 3], Option<(String, [f32; 3])>)> = HashMap::new();
        for f in &self.files {
            for (ri, rec) in f.recs.iter().enumerate().skip(1) {
                if &rec.tag != b"CELL" || rec.hidden || rec_cell_key(f, ri).as_ref() != Some(target) { continue; }
                let Ok(v) = f.record_json(ri) else { continue };
                for r in v.get("references").and_then(|x| x.as_array()).into_iter().flatten() {
                    let key = (r.get("mast_index").map(|x| x.to_string()).unwrap_or_default(), r.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0));
                    if r.get("deleted").and_then(|x| x.as_bool()).unwrap_or(false) { refs.remove(&key); continue; }
                    let id = r.get("id").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
                    let Some(p) = f3(r.get("translation")) else { continue };
                    if id.contains("marker") { continue; }
                    let dest = r.get("destination").filter(|d| d.is_object()).and_then(|d| Some((d.get("cell").and_then(|c| c.as_str()).unwrap_or("").to_lowercase(), f3(d.get("translation"))?)));
                    refs.insert(key, (p, dest));
                }
            }
        }
        if refs.is_empty() { return None; }
        let n = refs.len() as f32;
        let c = refs.values().fold([0.0f32; 3], |a, (p, _)| [a[0] + p[0] / n, a[1] + p[1] / n, a[2] + p[2] / n]);
        let d2 = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2);
        let leads_back = |cell: &str, p: [f32; 3]| match from {
            CellKey::Int(name) => cell == name.as_str(),
            CellKey::Ext(g) => cell.is_empty() && format!("{},{}", (p[0] / 8192.0).floor() as i32, (p[1] / 8192.0).floor() as i32) == *g,
        };
        let back = refs.values().filter_map(|(p, d)| d.as_ref().filter(|(cell, dp)| leads_back(cell, *dp)).map(|(_, dp)| (*p, d2(*dp, door_pos))))
            .min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
        if let Some(b) = back {
            let (dx, dy) = (c[0] - b[0], c[1] - b[1]);
            let len = (dx * dx + dy * dy).sqrt();
            let (ux, uy) = if len > 1.0 { (dx / len, dy / len) } else { (0.0, 1.0) };
            // в Morrowind поворот вокруг Z по часовой стрелке от +Y: взгляд (sin z, cos z)
            return Some(([b[0] + ux * 96.0, b[1] + uy * 96.0, b[2]], ux.atan2(uy), true));
        }
        let near = refs.values().map(|(p, _)| *p).min_by(|a, b| d2(*a, c).total_cmp(&d2(*b, c)))?;
        Some((near, 0.0, false))
    }

    /// Apply to Selection: владелец и ранг/глобальная переменная для всех выбранных в окне рендера объектов
    pub fn ref_apply_owner(&mut self, rd: &RefEd) {
        let mut patch = serde_json::Map::new();
        owner_patch(&rd.rv, &mut patch);
        let patch = Value::Object(patch);
        let mut cache: HashMap<(usize, usize), Value> = HashMap::new();
        let mut ops = vec![];
        // владелец бывает только у предметов, дверей, контейнеров и активаторов: у НПЦ, существ и статиков ему не место
        let mut skipped = 0;
        let picked: Vec<(String, u32)> = self.r3.sel_refs().into_iter().map(|j| (self.r3.insts[j].owner.clone(), self.r3.insts[j].num)).collect();
        for j in self.r3.sel_refs() {
            let s = &self.r3.insts[j];
            if !extra_caps(&s.tag).0 { skipped += 1; continue; }
            let src = RefSrc { owner: s.owner.clone(), num: s.num, file: s.file, rec: s.rec };
            let (Some(cell), Some(it)) = (self.r3_cell_key_of(&src), self.r3_item_json(&src, &mut cache)) else { continue };
            ops.push(EOp::Item(src, cell, it, patch.clone()));
        }
        let ru = super::i18n::is_ru();
        let rest = if skipped == 0 { String::new() } else if ru { format!("; пропущено (НПЦ, существа, статики): {skipped}") } else { format!("; skipped (NPCs, creatures, statics): {skipped}") };
        let n = ops.len();
        if n > 0 {
            self.r3_commit(ops);
            // пропущенные тоже остаются выбранными
            self.r3.sel_after = Some(picked);
            self.r3.reload = true;
        } else if skipped == 0 { return; }
        self.status = if ru { format!("Владелец применён к выбранным объектам: {n}{rest}") } else { format!("Owner applied to the selected objects: {n}{rest}") };
    }

    /// подпись ячейки как в TES CS: интерьер по имени, экстерьер «регион (x, y)» или имя
    pub fn cell_display(&self, key: &CellKey) -> String {
        match key {
            CellKey::Int(n) => self.r3_cell_winner(key).map(|(f, r)| self.files[f].recs[r].id.clone()).unwrap_or_else(|| n.clone()),
            CellKey::Ext(g) => {
                let gs = g.replace(',', ", ");
                match self.r3_cell_winner(key) {
                    Some((f, r)) => {
                        let rec = &self.files[f].recs[r];
                        let name = if rec.id.is_empty() { self.cell_title(f, r) } else { rec.id.clone() };
                        if name.is_empty() { format!("({gs})") } else { format!("{name} ({gs})") }
                    }
                    None => format!("({gs})"),
                }
            }
        }
    }

    /// положение объекта из формы сразу показываем в окне рендера, не записывая в плагин
    pub fn ref_preview(&mut self, rd: &mut RefEd) -> bool {
        let keys = ["/px", "/py", "/pz", "/rx", "/ry", "/rz", "/sc"];
        if !keys.iter().any(|k| w::gf(&rd.rv, k) != w::gf(&rd.shown, k)) { return false; }
        rd.shown = rd.rv.clone();
        self.ref_apply_view(rd, false);
        true
    }

    /// выставить в сцене положение из формы (orig = true: исходное)
    pub fn ref_apply_view(&mut self, rd: &mut RefEd, orig: bool) {
        let v = if orig { &rd.orig } else { &rd.rv };
        let g = |k: &str| w::gf(v, k) as f32;
        let pos = [g("/px"), g("/py"), g("/pz")];
        let rot = [g("/rx").to_radians(), g("/ry").to_radians(), g("/rz").to_radians()];
        let sc = g("/sc");
        let sc = if w::gf(v, "/sc") != w::gf(&rd.orig, "/sc") {
            sc.clamp(0.5, 2.0)
        } else if sc > 0.0 && sc.is_finite() {
            sc
        } else {
            1.0
        };
        let r3 = &mut self.r3;
        if rd.marker.is_some() {
            for j in 0..r3.insts.len() {
                let s = &r3.insts[j];
                if s.file == usize::MAX && (s.pos[0] - rd.mpos[0]).abs() < 0.5 && (s.pos[1] - rd.mpos[1]).abs() < 0.5 && (s.pos[2] - rd.mpos[2]).abs() < 0.5 { r3.set_inst(j, pos, rot, 1.0); }
            }
            rd.mpos = pos;
        } else {
            for j in 0..r3.insts.len() {
                let s = &r3.insts[j];
                if s.owner == rd.src.owner && s.num == rd.src.num && s.file != usize::MAX {
                    let light_proxy = s.light.is_some() && s.marker
                        && r3.models.get(s.model).is_some_and(|m| m.path.eq_ignore_ascii_case("Meshes\\marker_light.nif"));
                    let (rot, sc) = if light_proxy { ([0.0; 3], 1.0) } else { (rot, sc) };
                    r3.set_inst(j, pos, rot, sc);
                }
            }
        }
        if orig { rd.shown = rd.orig.clone(); }
    }

    /// Save в блоке: записать координаты и остальные поля блока в плагин
    pub fn ref_save_block(&mut self, tag: &[u8; 4], rd: &mut RefEd) {
        if w::gf(&rd.rv, "/sc") != w::gf(&rd.orig, "/sc") {
            rd.rv["sc"] = nd(w::gf(&rd.rv, "/sc").clamp(0.5, 2.0));
        }
        self.ref_commit(tag, rd);
        rd.orig = rd.rv.clone();
        rd.shown = rd.rv.clone();
    }

    /// Revert: вернуть значения блока и положение в окне рендера
    pub fn ref_revert(&mut self, rd: &mut RefEd) {
        let steps: Vec<(String, Value)> = rd.rv.as_object().map(|o| o.iter().filter(|(k, _)| k.starts_with('m')).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        rd.rv = rd.orig.clone();
        for (k, v) in steps { rd.rv[k.as_str()] = v; }
        self.ref_apply_view(rd, true);
    }

    /// записать новую точку назначения в дверь, к которой привязана стрелка
    pub fn marker_commit(&mut self, mk: &MarkerInfo, rv: &Value) {
        let old = mk.door_item.get("destination").cloned().unwrap_or(json!({}));
        let dest = json!({
            "translation": [nj(w::gf(rv, "/px")), nj(w::gf(rv, "/py")), nj(w::gf(rv, "/pz"))],
            "rotation": [nj(w::gf(rv, "/rx").to_radians()), nj(w::gf(rv, "/ry").to_radians()), nj(w::gf(rv, "/rz").to_radians())],
            "cell": old.get("cell").cloned().unwrap_or(json!("")),
        });
        let mut sa = None;
        self.r3_commit_keep(vec![EOp::Item(mk.door.clone(), mk.door_cell.clone(), mk.door_item.clone(), json!({ "destination": dest }))], &mut sa);
        self.r3.sel_after = None;
        self.r3.reload = true;
    }

    /// форма стрелки DoorMarker (двойной щелчок по ней в окне рендера)
    pub fn open_marker_form(&mut self, pos: [f32; 3]) {
        self.ensure_door_idx();
        let Some(d) = self.r3.door_markers_all().into_iter().find(|d| (d.pos[0] - pos[0]).abs() < 0.5 && (d.pos[1] - pos[1]).abs() < 0.5 && (d.pos[2] - pos[2]).abs() < 0.5) else { return };
        for dl in self.dlgs.iter_mut().chain(self.pending.iter_mut()) {
            if let Kind::Rec(e) = &dl.kind { if let Some(rd) = &e.rd { if let Some(mk) = &rd.marker { if mk.door.owner == d.owner && mk.door.num == d.num { dl.open = true; return; } } } }
        }
        let door = RefSrc { owner: d.owner.clone(), num: d.num, file: d.file, rec: d.rec };
        let mut cache: HashMap<(usize, usize), Value> = HashMap::new();
        let Some(door_item) = self.r3_item_json(&door, &mut cache) else { self.log((if super::i18n::is_ru() { "Дверь стрелки не найдена" } else { "Door of the arrow not found" })); return };
        let mut rv = rv_from_item(&json!({ "translation": [nj(d.pos[0] as f64), nj(d.pos[1] as f64), nj(d.pos[2] as f64)], "rotation": [nj(d.rot[0] as f64), nj(d.rot[1] as f64), nj(d.rot[2] as f64)] }));
        w::set(&mut rv, "/tcell", json!(self.cell_display(&d.cell)));
        let (file, rec, value) = match self.win.get(&("STAT".to_string(), "doormarker".to_string())) {
            Some(&(f, r)) => (f, r, self.files[f].record_json(r).unwrap_or(Value::Null)),
            None => (0, 0, Value::Null),
        };
        let value = if value.is_null() { json!({ "type": "Static", "flags": "", "id": "DoorMarker", "mesh": "Marker_Arrow.nif" }) } else { value };
        let rd = RefEd { src: RefSrc { owner: String::new(), num: 0, file: usize::MAX, rec: 0 }, cell: d.cell.clone(), item: Value::Null, orig: rv.clone(), shown: rv.clone(), rv, owners: Rc::new(vec![]), apply: false,
            marker: Some(Box::new(MarkerInfo { door, door_cell: d.cell.clone(), door_item })), mpos: d.pos, ask_close: false, act: 0, back: None };
        let size = super::dialogs::dialog_size_rd(b"STAT", true);
        self.open_dlg("Static — DoorMarker", size, Kind::Rec(RecEd { file, rec, tag: *b"STAT", orig: value.clone(), value, is_new: false, err: String::new(), sub: 0, rd: Some(Box::new(rd)) }));
    }

    /// Select Marker у двери и Select Door у стрелки: загрузить ту ячейку и выделить там объект
    pub fn ref_jump(&mut self, rd: &mut RefEd) {
        if let Some((cell, focus)) = rd.back.take() { self.goto_object(&cell, focus); return; }
        let here = self.r3.cell.and_then(|(f, r)| rec_cell_key(&self.files[f], r));
        if let Some(c) = here { rd.back = Some((c, if rd.marker.is_some() { Focus::Marker(rd.mpos) } else { Focus::Obj(rd.src.owner.clone(), rd.src.num) })); }
        if let Some(mk) = &rd.marker {
            self.goto_object(&mk.door_cell, Focus::Obj(mk.door.owner.clone(), mk.door.num));
            return;
        }
        let Some(t) = rd.item.get("destination").and_then(|d| d.get("translation")).and_then(|t| t.as_array()) else { return };
        let g = |i: usize| t.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
        let (tc, td) = (w::gs(&rd.rv, "/tcell"), w::gs(&rd.rv, "/tdisp"));
        let key = if tc.is_empty() || (!td.is_empty() && tc == td) { CellKey::Ext(format!("{},{}", (g(0) / 8192.0).floor() as i32, (g(1) / 8192.0).floor() as i32)) } else { CellKey::Int(tc.to_lowercase()) };
        self.goto_object(&key, Focus::Marker([g(0), g(1), g(2)]));
    }

    /// показать объект в окне рендера: загрузить ячейку (если еще не загружена), выделить объект и подлететь к нему
    pub fn goto_object(&mut self, cell: &CellKey, focus: Focus) {
        let Some((f, r)) = self.r3_cell_winner(cell) else { self.log((if super::i18n::is_ru() { "Ячейка не найдена" } else { "Cell not found" })); return };
        let loaded = self.r3.cell == Some((f, r)) || match (cell, self.r3.ext) {
            (CellKey::Ext(g), true) => { let mut it = g.split(','); let (x, y): (i32, i32) = (it.next().and_then(|v| v.parse().ok()).unwrap_or(i32::MAX), it.next().and_then(|v| v.parse().ok()).unwrap_or(i32::MAX)); (x - self.r3.grid.0).abs() <= self.r3.radius && (y - self.r3.grid.1).abs() <= self.r3.radius }
            _ => false,
        };
        if !loaded { self.r3_load_cell(f, r); }
        self.st.render_win = true;
        // как в TES CS: ячейка выделяется в Cell View, справа выводятся её объекты, нужный объект выбран
        if self.cv_sel != Some((f, r)) { self.cv_sel = Some((f, r)); self.load_cv_objects((f, r)); }
        if let Focus::Obj(ow, n) = &focus {
            if let Some(i) = self.cv_objs.iter().position(|o| matches!(&o.key, CvKey::Ref(a, b) if a.eq_ignore_ascii_case(ow) && b == n)) { self.cv_osel = Some(i); }
        }
        self.cv_goto = true;
        self.r3.focus = Some(focus);
    }

    /// меню Q → «Выделить в Cell View»: ячейка выбранного в рендере объекта открывается в Cell View, его строка выделяется, список прокручивается к ней (камера не двигается)
    pub fn select_in_cell_view(&mut self) -> bool {
        let r3 = &self.r3;
        let Some(i) = r3.sel_last.filter(|i| r3.sel.contains(i)).or_else(|| r3.sel.iter().max().copied()) else { return false };
        let Some(s) = r3.insts.get(i) else { return false };
        let (owner, num, marker, pos) = (s.owner.clone(), s.num, s.marker, s.pos);
        let Some(cell) = rec_cell_key(&self.files[s.file], s.rec) else { return false };
        let Some((f, r)) = self.r3_cell_winner(&cell) else { return false };
        if self.cv_sel != Some((f, r)) || self.cv_for != Some((f, r)) { self.cv_sel = Some((f, r)); self.load_cv_objects((f, r)); }
        let found = self.cv_objs.iter().position(|o| match &o.key {
            CvKey::Ref(a, b) => !marker && a.eq_ignore_ascii_case(&owner) && *b == num,
            CvKey::Marker(p) => marker && (0..3).all(|k| (p[k] - pos[k]).abs() < 1.0),
        });
        self.cv_osel = found;
        self.cv_goto = true;
        if found.is_none() { self.log(if super::i18n::is_ru() { "Объекта нет в списке Cell View (проверь «Только изменённые»)" } else { "The object is not in the Cell View list (check Show modified only)" }); }
        found.is_some()
    }

    /// двойной щелчок по строке правого списка Cell View
    pub fn cv_show_object(&mut self, i: usize) {
        let Some((f, r)) = self.cv_for else { return };
        let Some(ck) = rec_cell_key(&self.files[f], r) else { return };
        let Some(o) = self.cv_objs.get(i) else { return };
        let fc = match &o.key { CvKey::Ref(ow, n) => Focus::Obj(ow.clone(), *n), CvKey::Marker(p) => Focus::Marker(*p) };
        self.goto_object(&ck, fc);
    }
}
