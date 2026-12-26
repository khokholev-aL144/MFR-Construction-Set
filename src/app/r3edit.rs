//! Правка объектов из окна рендера: запись изменений в записи CELL активного плагина.
//! Правило как в TES CS: в плагин попадают только измененные объекты; объекты из мастеров получают номер мастера активного плагина.
use super::r3math::V3;
use super::render::{masters_of, r3log};
use super::ui::*;
use mfrcs::core::*;
use serde_json::{json, Value};
use std::collections::HashMap;

/// объект сцены: чей он (файл-владелец и номер) и в какой записи ячейки определен
#[derive(Clone, Debug)]
pub struct RefSrc { pub owner: String, pub num: u32, pub file: usize, pub rec: usize }

pub enum EOp {
    /// новое положение, поворот и масштаб существующего объекта
    Set(RefSrc, V3, V3, f32),
    /// удалить объект
    Del(RefSrc),
    /// правка полей объекта из формы: исходный json объекта и набор полей для замены (null - убрать поле)
    Item(RefSrc, CellKey, Value, Value),
    /// копия (из вставки или Ctrl+D): шаблон объекта, ячейка назначения, положение, поворот, масштаб
    Add { template: Value, cell: CellKey, pos: V3, rot: V3, sc: f32 },
    /// новая точка назначения двери (перетащили стрелку DoorMarker): дверь, ее ячейка, положение, поворот
    Dest(RefSrc, CellKey, V3, V3),
    /// перенести объект в другую ячейку с тем же номером (рефом): до разбора превращается в Del + AddRef
    Move(RefSrc, CellKey),
    /// положить в ячейку объект как есть, с его номером: (json объекта, владелец, номер, ячейка)
    AddRef { item: Value, owner: String, num: u32, cell: CellKey },
    /// затопить ячейку: вода не ниже этой высоты
    Water { cell: CellKey, height: f32 },
}

/// ячейка: интерьер по имени, экстерьер по сетке
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CellKey { Int(String), Ext(String) }

pub fn rec_cell_key(f: &PluginFile, r: usize) -> Option<CellKey> {
    let rec = &f.recs[r];
    if &rec.tag != b"CELL" { return None; }
    Some(if rec.extra.is_empty() { CellKey::Int(rec.id.to_lowercase()) } else { CellKey::Ext(rec.extra.clone()) })
}

fn num_json(x: f32) -> Value { serde_json::Number::from_f64(x as f64).map(Value::Number).unwrap_or(Value::Null) }

fn set_transform(item: &mut Value, pos: V3, rot: V3, sc: f32) {
    let had_scale = item.get("scale").map_or(false, |x| !x.is_null());
    item["translation"] = json!([num_json(pos[0]), num_json(pos[1]), num_json(pos[2])]);
    item["rotation"] = json!([num_json(rot[0]), num_json(rot[1]), num_json(rot[2])]);
    if had_scale || (sc - 1.0).abs() > 1e-6 { item["scale"] = num_json(sc); }
}

impl App {
    /// номер мастера для объекта владельца `owner` в плагине a: 0 - свой, иначе позиция в списке мастеров плюс 1
    pub(super) fn mast_for(&self, a: usize, owner: &str) -> Option<u32> {
        if owner.eq_ignore_ascii_case(&self.files[a].name()) { return Some(0); }
        masters_of(&self.files[a]).iter().position(|m| m == &owner.to_lowercase()).map(|p| p as u32 + 1)
    }

    /// объект как json из записи, где он определен
    pub fn r3_item_json(&self, src: &RefSrc, cache: &mut HashMap<(usize, usize), Value>) -> Option<Value> {
        if src.file >= self.files.len() || src.rec >= self.files[src.file].recs.len() { return None; }
        if !cache.contains_key(&(src.file, src.rec)) { cache.insert((src.file, src.rec), self.files[src.file].record_json(src.rec).ok()?); }
        let v = cache.get(&(src.file, src.rec))?;
        let want = self.mast_for(src.file, &src.owner)?;
        v.get("references")?.as_array()?.iter().find(|it| it.get("mast_index").and_then(|x| x.as_u64()) == Some(want as u64) && it.get("refr_index").and_then(|x| x.as_u64()) == Some(src.num as u64)).cloned()
    }

    /// найти запись ячейки в загруженных файлах: последняя побеждает (как в rebuild)
    pub fn r3_cell_winner(&self, key: &CellKey) -> Option<(usize, usize)> {
        let mut best = None;
        for (fi, f) in self.files.iter().enumerate() {
            for (ri, r) in f.recs.iter().enumerate().skip(1) {
                if r.hidden || &r.tag != b"CELL" { continue; }
                if rec_cell_key(f, ri).as_ref() == Some(key) { best = Some((fi, ri)); }
            }
        }
        best
    }

    /// применить правки: одна запись ячейки - один шаг отмены. Возвращает ключи (владелец, номер) новых объектов
    pub fn r3_commit(&mut self, ops: Vec<EOp>) -> Vec<(String, u32)> {
        let mut made: Vec<(String, u32)> = vec![];
        if ops.is_empty() { return made; }
        let mut cache0: HashMap<(usize, usize), Value> = HashMap::new();
        let mut expanded: Vec<EOp> = vec![];
        for o in ops {
            match o {
                EOp::Move(src, cell) => {
                    if self.r3_cell_key_of(&src).as_ref() == Some(&cell) { continue; }
                    if let Some(item) = self.r3_item_json(&src, &mut cache0) { expanded.push(EOp::Del(src.clone())); expanded.push(EOp::AddRef { item, owner: src.owner.clone(), num: src.num, cell }); }
                }
                o => expanded.push(o),
            }
        }
        let ops = expanded;
        let ops: Vec<EOp> = ops.into_iter().filter_map(|o| match o {
            EOp::Dest(src, cell, p, r) => {
                let item = self.r3_item_json(&src, &mut cache0)?;
                let old = item.get("destination").cloned().unwrap_or(json!({}));
                let dest = json!({
                    "translation": [super::refform::nj(p[0] as f64), super::refform::nj(p[1] as f64), super::refform::nj(p[2] as f64)],
                    "rotation": [super::refform::nj(r[0] as f64), super::refform::nj(r[1] as f64), super::refform::nj(r[2] as f64)],
                    "cell": old.get("cell").cloned().unwrap_or(json!("")),
                });
                Some(EOp::Item(src, cell, item, json!({ "destination": dest })))
            }
            o => Some(o),
        }).collect();
        let Some(a) = self.active_or_new() else { self.log((if super::i18n::is_ru() { "Нет активного файла" } else { "No active file" })); return made };
        let a_name = self.files[a].name().to_lowercase();
        let mut cache: HashMap<(usize, usize), Value> = HashMap::new();
        let mut ops_count: Vec<(String, i32)> = vec![];
        // объекты, тронутые с последнего сохранения: Cell View подсвечивает их, как Object Window подсвечивает записи
        for op in &ops { if let EOp::Set(s, ..) | EOp::Item(s, ..) | EOp::Dest(s, ..) = op { self.cv_touched.insert((s.owner.to_lowercase(), s.num)); } }
        // группы по ячейкам
        let mut groups: Vec<(CellKey, Vec<usize>)> = vec![];
        for (i, op) in ops.iter().enumerate() {
            let key = match op {
                EOp::Set(s, ..) | EOp::Del(s) => rec_cell_key(&self.files[s.file], s.rec),
                EOp::Item(_, k, ..) => Some(k.clone()),
                EOp::Add { cell, .. } => Some(cell.clone()),
                EOp::Dest(_, k, ..) => Some(k.clone()),
                EOp::AddRef { cell, .. } | EOp::Water { cell, .. } => Some(cell.clone()),
                EOp::Move(..) => None,
            };
            let Some(key) = key else { continue };
            match groups.iter_mut().find(|g| g.0 == key) { Some(g) => g.1.push(i), None => groups.push((key, vec![i])) }
        }
        for (key, idxs) in groups {
            let Some((wf, wr)) = self.r3_cell_winner(&key) else { self.log((if super::i18n::is_ru() { "Ячейка не найдена" } else { "Cell not found" })); continue };
            let Ok(mut v) = self.files[wf].record_json(wr) else { continue };
            if wf != a { v["references"] = json!([]); }
            let mut refs: Vec<Value> = v.get("references").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let mut cell_delta = Vec::new();
            for i in idxs {
                match &ops[i] {
                    EOp::Set(src, pos, rot, sc) => {
                        let Some(want) = self.mast_for(a, &src.owner) else { self.log((if super::i18n::is_ru() { format!("Мастер «{}» не указан в активном плагине", src.owner) } else { format!("Master «{}» is not listed in the active plugin", src.owner) })); continue };
                        let at = refs.iter().position(|it| it.get("mast_index").and_then(|x| x.as_u64()) == Some(want as u64) && it.get("refr_index").and_then(|x| x.as_u64()) == Some(src.num as u64));
                        let at = match at {
                            Some(p) => p,
                            None => {
                                let Some(mut it) = self.r3_item_json(src, &mut cache) else { continue };
                                it["mast_index"] = want.into();
                                refs.push(it);
                                refs.len() - 1
                            }
                        };
                        set_transform(&mut refs[at], *pos, *rot, *sc);
                    }
                    EOp::Item(src, _, base, patch) => {
                        let Some(want) = self.mast_for(a, &src.owner) else { continue };
                        let at = refs.iter().position(|it| it.get("mast_index").and_then(|x| x.as_u64()) == Some(want as u64) && it.get("refr_index").and_then(|x| x.as_u64()) == Some(src.num as u64));
                        let at = match at { Some(p) => p, None => { let mut it = base.clone(); it["mast_index"] = want.into(); refs.push(it); refs.len() - 1 } };
                        if let Some(new_id) = patch.get("id").and_then(Value::as_str) {
                            if let Some(old_id) = refs[at].get("id").and_then(Value::as_str) {
                                cell_delta.push((old_id.to_lowercase(), -1));
                                cell_delta.push((new_id.to_lowercase(), 1));
                            }
                        }
                        if let Some(o) = patch.as_object() { for (k, v) in o { refs[at][k] = v.clone(); } }
                    }
                    EOp::Dest(..) | EOp::Move(..) => {}
                    EOp::Water { height, .. } => {
                        let flags = super::widgets::gs(&v, "/data/flags");
                        let old = v.get("water_height").and_then(Value::as_f64).unwrap_or(0.0);
                        if !flags.contains("HAS_WATER") || old < *height as f64 {
                            v["data"]["flags"] = json!(super::widgets::with_flag(&flags, "HAS_WATER", true));
                            v["water_height"] = super::refform::nj(*height as f64);
                        }
                    }
                    EOp::AddRef { item, owner, num, .. } => {
                        let Some(want) = self.mast_for(a, owner) else { self.log((if super::i18n::is_ru() { format!("Мастер «{owner}» не указан в активном плагине") } else { format!("Master «{owner}» is not listed in the active plugin") })); continue };
                        if refs.iter().any(|it| it.get("mast_index").and_then(|x| x.as_u64()) == Some(want as u64) && it.get("refr_index").and_then(|x| x.as_u64()) == Some(*num as u64)) { continue; }
                        let mut it = item.clone();
                        it["mast_index"] = want.into();
                        if let Some(o) = it.as_object_mut() { o.remove("deleted"); o.remove("moved_cell"); }
                        if let Some(id) = it.get("id").and_then(Value::as_str) { cell_delta.push((id.to_lowercase(), 1)); }
                        made.push((owner.clone(), *num));
                        refs.push(it);
                    }
                    EOp::Del(src) => {
                        let Some(want) = self.mast_for(a, &src.owner) else { continue };
                        let at = refs.iter().position(|it| it.get("mast_index").and_then(|x| x.as_u64()) == Some(want as u64) && it.get("refr_index").and_then(|x| x.as_u64()) == Some(src.num as u64));
                        if want == 0 || src.owner == a_name {
                            // свой объект: просто убираем из ячейки
                            if let Some(p) = at {
                                if let Some(id) = refs[p].get("id").and_then(Value::as_str) { cell_delta.push((id.to_lowercase(), -1)); }
                                refs.remove(p);
                            }
                        } else {
                            let p = match at {
                                Some(p) => p,
                                None => { let Some(mut it) = self.r3_item_json(src, &mut cache) else { continue }; it["mast_index"] = want.into(); refs.push(it); refs.len() - 1 }
                            };
                            if !refs[p].get("deleted").and_then(Value::as_bool).unwrap_or(false) {
                                if let Some(id) = refs[p].get("id").and_then(Value::as_str) { cell_delta.push((id.to_lowercase(), -1)); }
                            }
                            refs[p]["deleted"] = Value::Bool(true);
                        }
                    }
                    EOp::Add { template, pos, rot, sc, .. } => {
                        let Some(n) = self.next_ref() else { continue };
                        let mut it = template.clone();
                        it["mast_index"] = 0.into();
                        it["refr_index"] = n.into();
                        if let Some(o) = it.as_object_mut() { o.remove("deleted"); o.remove("moved_cell"); }
                        set_transform(&mut it, *pos, *rot, *sc);
                        if let Some(id) = it.get("id").and_then(Value::as_str) { cell_delta.push((id.to_lowercase(), 1)); }
                        made.push((a_name.clone(), n as u32));
                        refs.push(it);
                    }
                }
            }
            for it in refs.iter().take(8) { r3log(&format!("COMMIT {:?} {}", key, serde_json::to_string(it).unwrap_or_default())); }
            r3log(&format!("COMMIT cell winner file={} rec={} active={} items={}", wf, wr, a, refs.len()));
            v["references"] = Value::Array(refs);
            if self.edit_commit(wf, wr, v).is_some() { ops_count.extend(cell_delta); }
        }
        if !ops_count.is_empty() { self.recount_delta(&ops_count); self.rows.clear(); }
        self.cell = None; self.cell_e = None;
        for (o, n) in &made { self.cv_touched.insert((o.to_lowercase(), *n)); }
        made
    }
}

impl App {
    pub fn r3_cell_key_of(&self, src: &RefSrc) -> Option<CellKey> {
        if src.file >= self.files.len() || src.rec >= self.files[src.file].recs.len() { return None; }
        rec_cell_key(&self.files[src.file], src.rec)
    }

    /// применить правки и запомнить, какие объекты выделить после перечитывания
    pub fn r3_commit_keep(&mut self, ops: Vec<EOp>, sel_after: &mut Option<Vec<(String, u32)>>) {
        let keys: Vec<(String, u32)> = ops.iter().filter_map(|o| match o { EOp::Set(s, ..) | EOp::Del(s) | EOp::Item(s, ..) => Some((s.owner.clone(), s.num)), _ => None }).collect();
        self.r3_commit(ops);
        *sel_after = Some(keys);
    }
}

impl App {
    /// тип записи, если ID (в нижнем регистре) принадлежит объекту, который можно поставить в ячейку
    pub fn win_placeable(&self, lc: &str) -> Option<[u8; 4]> {
        if lc.is_empty() { return None; }
        super::render::PLACEABLE.iter().find(|t| self.win.contains_key(&(String::from_utf8_lossy(&t[..]).to_string(), lc.to_string()))).map(|t| **t)
    }

    /// новый объект из Object Window или меню «Add item»: ставится в загруженную ячейку в точку `at` (или перед камерой)
    pub fn r3_add_new(&mut self, id: &str, tag: [u8; 4], at: Option<V3>) -> Option<Vec<(String, u32)>> {
        let made = self.r3_add_many(&[(id.to_string(), tag)], at)?;
        self.log((if super::i18n::is_ru() { format!("Добавлен объект «{id}»") } else { format!("Object «{id}» added") }));
        Some(made)
    }

    /// несколько новых объектов одним шагом отмены: в линию поперек взгляда камеры, через 64 единицы, с центром в `at`
    pub fn r3_add_many(&mut self, items: &[(String, [u8; 4])], at: Option<V3>) -> Option<Vec<(String, u32)>> {
        if self.active_or_new().is_none() || items.is_empty() { return None; }
        let (cf, cr) = self.r3.cell?;
        let pos0 = at.unwrap_or_else(|| { let c = &self.r3.cam; [c.pos[0] + c.fwd()[0] * 400.0, c.pos[1] + c.fwd()[1] * 400.0, c.pos[2] + c.fwd()[2] * 400.0] });
        let rt = self.r3.cam.right();
        let n = items.len();
        let mut ops = vec![];
        let mut cell = CellKey::Int(String::new());
        for (k, (id, tag)) in items.iter().enumerate() {
            let off = (k as f32 - (n as f32 - 1.0) / 2.0) * 64.0;
            let pos = [pos0[0] + rt[0] * off, pos0[1] + rt[1] * off, pos0[2]];
            cell = if self.r3.ext { CellKey::Ext(format!("{},{}", (pos[0] / 8192.0).floor() as i32, (pos[1] / 8192.0).floor() as i32)) } else { CellKey::Int(self.files[cf].recs[cr].id.to_lowercase()) };
            let mut template = serde_json::to_value(tes3::esp::Reference::default()).ok()?;
            template["id"] = Value::String(id.to_string());
            // новые объекты, как в CS, временные; постоянными (до NAM0) остаются только НПС и существа
            template["temporary"] = Value::Bool(!matches!(tag, b"NPC_" | b"CREA"));
            ops.push(EOp::Add { template, cell: cell.clone(), pos, rot: [0.; 3], sc: 1.0 });
        }
        let made = self.r3_commit(ops);
        // списки Cell View (счетчик и объекты) показывают новый объект
        self.cv_gen = u64::MAX;
        self.cv_refcache.clear();
        if let (Some(w), Some(sel)) = (self.r3_cell_winner(&cell), self.cv_sel) {
            let same = rec_cell_key(&self.files[sel.0], sel.1).as_ref() == Some(&cell);
            if same { self.cv_sel = Some(w); self.load_cv_objects(w); }
        }
        if n > 1 { self.log((if super::i18n::is_ru() { format!("Добавлено объектов: {n}") } else { format!("Objects added: {n}") })); }
        Some(made)
    }
}
