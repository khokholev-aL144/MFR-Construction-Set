//! Ядро MFR Construction Set: загрузка esm/esp, правка записей, сохранение без «улучшений» от CS.
//! Принцип: нетронутые записи пишутся байт в байт, изменённые идут через тот же путь,
//! что и json -> esp в mfrjson (каноническая запись tes3 + _arena_binary-поправки оригинала).

use bytes_io::{Reader, Writer};
use encoding_rs::Encoding;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::ops::Range;
use tes3::esp::TES3Object;

thread_local! {
    /// Перехваченная паника: обработчик пишет журнал сбоя, но окно ошибки не показывает.
    pub static QUIET_PANIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Выполняет `f`, превращая панику в None; журнал сбоя пишется, окна об ошибке нет.
pub fn quiet_catch<T>(f: impl FnOnce() -> T) -> Option<T> {
    let previous = QUIET_PANIC.with(|q| q.replace(true));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok();
    QUIET_PANIC.with(|q| q.set(previous));
    result
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State { Clean, Modified, New, Deleted }

#[derive(Clone)]
pub struct Rec {
    pub range: Range<usize>,
    pub tag: [u8; 4],
    pub id: String,
    pub extra: String,
    pub name: String,
    pub flags: u32,
    pub state: State,
    /// убрана из файла (отмена вставки)
    pub hidden: bool,
    /// для новых записей: после какой записи ставить при сохранении
    pub anchor: Option<usize>,
    /// ставить сразу после опорной записи (перед другими новыми после неё)
    pub front: bool,
    /// новые байты записи, если она правилась в редакторе
    pub new_bytes: Option<Vec<u8>>,
    /// поправки оригинала (формат _arena_binary), чтобы сохранить его особенности
    pub bin: Option<Map<String, Value>>,
}

impl Rec {
    pub fn tag_str(&self) -> String { String::from_utf8_lossy(&self.tag).to_string() }
    pub fn deleted(&self) -> bool { self.flags & 0x20 != 0 }
}

#[derive(Clone)]
pub struct RecSnap { pub new_bytes: Option<Vec<u8>>, pub bin: Option<Map<String, Value>>, pub state: State, pub id: String, pub extra: String, pub name: String, pub flags: u32, pub hidden: bool }

#[derive(Clone)]
pub struct PluginFile {
    pub path: String,
    // общий для копий: Check All берёт копию всех плагинов, и без Arc на время проверки удваивался весь объём файлов
    pub bytes: std::sync::Arc<Vec<u8>>,
    pub recs: Vec<Rec>,
    pub enc: &'static Encoding,
}

fn dec(enc: &'static Encoding, b: &[u8]) -> String {
    let b = match b.iter().position(|&c| c == 0) { Some(p) => &b[..p], None => b };
    enc.decode_without_bom_handling(b).0.to_string()
}

fn i32_at(b: &[u8], o: usize) -> i32 { b.get(o..o + 4).map(|x| i32::from_le_bytes(x.try_into().unwrap())).unwrap_or(0) }

/// быстрый ключ записи по сырым подзаписям (без разбора всей записи)
pub fn scan_key(tag: &[u8; 4], rec: &[u8], enc: &'static Encoding) -> (String, String, String) {
    let mut name = String::new();
    let mut disp = String::new();
    let mut extra = String::new();
    let mut q = 16;
    let mut got_name = false;
    while q + 8 <= rec.len() {
        let l = u32::from_le_bytes(rec[q + 4..q + 8].try_into().unwrap()) as usize;
        let t = &rec[q..q + 4];
        if &tag[..] == b"CELL" && t == b"FRMR" { break; }
        let d = &rec[q + 8..(q + 8 + l).min(rec.len())];
        match (&tag[..], t) {
            (b"INFO", b"INAM") => name = dec(enc, d),
            (b"SCPT", b"SCHD") => { if !got_name { name = dec(enc, &d[..d.len().min(32)]); got_name = true; } }
            (b"LAND", b"INTV") => { name = String::new(); extra = format!("{},{}", i32_at(d, 0), i32_at(d, 4)); }
            (b"CELL", b"NAME") => name = dec(enc, d),
            (b"CELL", b"DATA") => {
                if i32_at(d, 0) & 1 == 0 { extra = format!("{},{}", i32_at(d, 4), i32_at(d, 8)); }
            }
            (b"PGRD", b"DATA") => { if i32_at(d, 0) != 0 || i32_at(d, 4) != 0 { extra = format!("{},{}", i32_at(d, 0), i32_at(d, 4)); } }
            (b"PGRD", b"NAME") => name = dec(enc, d),
            (b"MGEF", b"INDX") | (b"SKIL", b"INDX") => name = i32_at(d, 0).to_string(),
            (b"INFO", b"NAME") => disp = dec(enc, d).chars().take(80).collect(),
            (b"TES3", _) => {}
            (_, b"FNAM") => { if disp.is_empty() { disp = dec(enc, d); } }
            (_, b"NAME") => { if !got_name { name = dec(enc, d); got_name = true; } }
            _ => {}
        }
        q += 8 + l;
    }
    (name, extra, disp)
}

pub fn read_state(r: &[u8]) -> u32 { u32::from_le_bytes(r[12..16].try_into().unwrap()) }

pub fn unique_copy_id(base: &str, mut exists: impl FnMut(&str) -> bool) -> String {
    for n in 1u64.. {
        let suffix = if n == 1 { "_copy".to_string() } else { format!("_copy{n}") };
        let stem: String = base.chars().take(31usize.saturating_sub(suffix.len())).collect();
        let candidate = format!("{stem}{suffix}");
        if !exists(&candidate) { return candidate; }
    }
    unreachable!("all possible copy IDs are occupied")
}

pub fn header_count_offset(bytes: &[u8]) -> Result<usize, String> {
    if bytes.len() < 16 || &bytes[..4] != b"TES3" { return Err("invalid TES3 header".into()); }
    let end = 16 + u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    if end > bytes.len() { return Err("truncated TES3 header".into()); }
    let (mut p, mut count) = (16, None);
    while p < end {
        if p + 8 > end { return Err("truncated TES3 subrecord".into()); }
        let len = u32::from_le_bytes(bytes[p + 4..p + 8].try_into().unwrap()) as usize;
        if p + 8 + len > end { return Err("truncated TES3 subrecord".into()); }
        if &bytes[p..p + 4] == b"HEDR" {
            if len != 300 || count.is_some() { return Err("invalid HEDR subrecord".into()); }
            count = Some(p + 8 + 296);
        }
        p += 8 + len;
    }
    count.ok_or_else(|| "missing HEDR subrecord".into())
}

fn validated_ranges(bytes: &[u8]) -> Result<Vec<std::ops::Range<usize>>, String> {
    if bytes.len() < 16 || &bytes[0..4] != b"TES3" { return Err((if crate::is_ru() { "это не esm/esp Morrowind (нет заголовка TES3)" } else { "not an esm/esp Morrowind file (no TES3 header)" }).into()); }
    header_count_offset(bytes)?;
    let rs = mfrjson::ranges(bytes);
    let covered = rs.last().map(|r| r.end).unwrap_or(0);
    if covered != bytes.len() { return Err((if crate::is_ru() { format!("файл оборван: разобрано {covered} из {} байт", bytes.len()) } else { format!("the file is truncated: parsed {covered} of {} bytes", bytes.len()) })); }
    for r in &rs {
        let mut p = r.start + 16;
        while p < r.end {
            if p + 8 > r.end { return Err(if crate::is_ru() { format!("оборван заголовок подзаписи по смещению {p}") } else { format!("truncated subrecord header at {p}") }); }
            let size = u32::from_le_bytes(bytes[p + 4..p + 8].try_into().unwrap()) as usize;
            if size > r.end - p - 8 { return Err(if crate::is_ru() { format!("оборвано тело подзаписи по смещению {p}") } else { format!("truncated subrecord body at {p}") }); }
            p += 8 + size;
        }
    }
    Ok(rs)
}

impl PluginFile {
    pub fn open(path: &str, enc_label: Option<&str>) -> Result<PluginFile, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        Self::from_bytes(path, bytes, enc_label)
    }

    pub fn from_bytes(path: &str, bytes: Vec<u8>, enc_label: Option<&str>) -> Result<PluginFile, String> {
        let rs = validated_ranges(&bytes)?;
        let enc = match enc_label {
            Some(l) if l != "auto" => Encoding::for_label(l.as_bytes()).ok_or((if crate::is_ru() { "неизвестная кодировка" } else { "unknown encoding" }))?,
            _ => detect_fast(&bytes, &rs),
        };
        let mut recs = Vec::with_capacity(rs.len());
        for r in rs {
            let rec = &bytes[r.clone()];
            let mut tag = [0u8; 4];
            tag.copy_from_slice(&rec[0..4]);
            let (id, extra, name) = scan_key(&tag, rec, enc);
            recs.push(Rec { flags: read_state(rec), range: r, tag, id, extra, name, state: State::Clean, hidden: false, anchor: None, front: false, new_bytes: None, bin: None });
        }
        Ok(PluginFile { path: path.to_string(), bytes: std::sync::Arc::new(bytes), recs, enc })
    }

    pub fn name(&self) -> String { std::path::Path::new(&self.path).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default() }

    pub fn raw(&self, i: usize) -> &[u8] {
        let r = &self.recs[i];
        match &r.new_bytes { Some(b) => b, None => &self.bytes[r.range.clone()] }
    }

    pub fn orig_or_none(&self, i: usize) -> &[u8] { if self.recs[i].state == State::New { &[] } else { self.orig(i) } }

    pub fn orig(&self, i: usize) -> &[u8] { &self.bytes[self.recs[i].range.clone()] }

    fn load_obj(&self, raw: &[u8]) -> Result<TES3Object, String> {
        let enc = self.enc;
        // запись читается на главном потоке: паника разбора одной записи закрыла бы редактор вместе с несохранёнными правками
        quiet_catch(|| {
            let mut rd = Reader::new(raw);
            rd.encoding = enc;
            rd.load::<TES3Object>().map_err(|e| e.to_string())
        }).unwrap_or_else(|| Err((if crate::is_ru() { "сбой разбора записи, подробности в MFRCS_crash.log" } else { "record parser failure, see MFRCS_crash.log" }).into()))
    }

    fn write_obj(&self, o: &TES3Object) -> Result<Vec<u8>, String> {
        let mut wr = Writer::new(vec![]);
        wr.encoding = self.enc;
        wr.save(o).map_err(|e| e.to_string())?;
        Ok(wr.cursor.into_inner())
    }

    /// запись как json (тот же формат, что у mfrjson, но без служебных _arena полей)
    pub fn record_json(&self, i: usize) -> Result<Value, String> {
        let o = self.load_obj(self.raw(i))?;
        let mut v = serde_json::to_value(&o).map_err(|e| e.to_string())?;
        mfrjson::widen(&mut v);
        Ok(v)
    }

    /// записать изменённую запись
    pub fn commit(&mut self, i: usize, mut v: Value) -> Result<(), String> {
        if let Some(o) = v.as_object_mut() {
            let keys: Vec<String> = o.keys().filter(|k| k.starts_with("_arena")).cloned().collect();
            for k in keys { o.remove(&k); }
        }
        // ячейка, где менялись только ссылки: правим ссылки прямо в байтах, остальное остаётся как в оригинале
        let mut surg: Option<Vec<u8>> = None;
        if &self.recs[i].tag == b"CELL" && self.recs[i].state != State::New { surg = self.cell_surgery(i, &v, false)?; }
        let obj: TES3Object = serde_json::from_value(v).map_err(|e| (if crate::is_ru() { format!("поле не подходит: {e}") } else { format!("the field does not fit: {e}") }))?;
        let mut canon = match surg.take() {
            Some(b) => { self.finish_commit(i, b); return Ok(()); }
            None => self.write_obj(&obj)?,
        };
        if self.recs[i].bin.is_none() && self.recs[i].state != State::New && &self.recs[i].tag != b"TES3" {
            // особенности оригинала: запоминаем один раз, как делает to_json
            let orig = self.orig(i).to_vec();
            let oo = self.load_obj(&orig)?;
            let ocanon = self.write_obj(&oo)?;
            let (ops, order) = mfrjson::delta(&orig, &ocanon);
            if !ops.is_empty() || order.is_some() {
                let mut bin = Map::new();
                bin.insert("v".into(), 1.into());
                bin.insert("record".into(), Value::String(self.recs[i].tag_str()));
                bin.insert("header".into(), Value::Array(vec![]));
                bin.insert("subs".into(), Value::Array(ops));
                if let Some(ot) = order { bin.insert("order".into(), Value::Array(ot.into_iter().map(Value::String).collect())); }
                self.recs[i].bin = Some(bin);
            }
        }
        if let Some(bin) = &self.recs[i].bin { canon = mfrjson::apply_delta(&canon, bin); }
        self.finish_commit(i, canon);
        Ok(())
    }

    fn finish_commit(&mut self, i: usize, canon: Vec<u8>) {
        let r = &mut self.recs[i];
        let tag = r.tag;
        let (id, extra, name) = scan_key(&tag, &canon, self.enc);
        r.flags = read_state(&canon);
        r.id = id;
        r.extra = extra;
        r.name = name;
        r.new_bytes = Some(canon);
        if r.state == State::Clean { r.state = State::Modified; }
    }

    /// Правка ссылок ячейки без пересборки всей записи. В оригинале ссылки идут в своем порядке, каноническая запись
    /// tes3 сортирует их иначе, а поправки оригинала привязаны к номеру подзаписи, поэтому после добавления или удаления
    /// объекта поправки сбивались и ссылки портились. Здесь нетронутые ссылки остаются теми же байтами, измененные
    /// пишутся заново на своем месте, новые встают в конец своей секции (постоянные до NAM0, временные после).
    /// None: правились не только ссылки (или повторяются номера), тогда работает обычный путь.
    fn cell_surgery(&self, i: usize, v: &Value, exact: bool) -> Result<Option<Vec<u8>>, String> {
        let cur = self.record_json(i)?;
        let strip = |x: &Value| { let mut y = x.clone(); if let Some(o) = y.as_object_mut() { o.remove("references"); o.retain(|k, _| !k.starts_with("_arena")); } y };
        if strip(&cur) != strip(v) { return Ok(None); }
        let key = |it: &Value| -> Option<(u64, u64)> { Some((it.get("mast_index")?.as_u64()?, it.get("refr_index")?.as_u64()?)) };
        let empty = vec![];
        let cur_refs = cur.get("references").and_then(|x| x.as_array()).unwrap_or(&empty);
        let new_refs = v.get("references").and_then(|x| x.as_array()).unwrap_or(&empty);
        let mut cm: HashMap<(u64, u64), &Value> = HashMap::new();
        for it in cur_refs { let Some(k) = key(it) else { return Ok(None) }; if cm.insert(k, it).is_some() { return Ok(None); } }
        let mut nm: HashMap<(u64, u64), &Value> = HashMap::new();
        for it in new_refs { let Some(k) = key(it) else { return Ok(None) }; if nm.insert(k, it).is_some() { return Ok(None); } }
        let raw = self.raw(i);
        // подзаписи с позициями
        let mut subs: Vec<([u8; 4], &[u8])> = vec![];
        let mut q = 16;
        while q + 8 <= raw.len() {
            let l = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
            if q + 8 + l > raw.len() { return Ok(None); }
            subs.push((raw[q..q + 4].try_into().unwrap(), &raw[q + 8..q + 8 + l]));
            q += 8 + l;
        }
        enum Part { Raw(Vec<u8>), Nam0(u32), Blk(bool) }
        let put = |out: &mut Vec<u8>, t: &[u8; 4], d: &[u8]| { out.extend_from_slice(t); out.extend_from_slice(&(d.len() as u32).to_le_bytes()); out.extend_from_slice(d); };
        let mut head: Vec<u8> = vec![];
        let mut parts: Vec<Part> = vec![];
        let mut seen_blocks = false;
        let mut p = 0;
        let n = subs.len();
        let mut seen_keys: std::collections::HashSet<(u64, u64)> = Default::default();
        let mut after_nam0 = false;
        let _ = &mut after_nam0;
        while p < n {
            let t = subs[p].0;
            if &t == b"NAM0" {
                if subs[p].1.len() != 4 { return Ok(None); }
                parts.push(Part::Nam0(u32::from_le_bytes(subs[p].1.try_into().unwrap()))); seen_blocks = true; p += 1; continue;
            }
            if &t == b"MVRF" || &t == b"FRMR" {
                seen_blocks = true;
                let start = p;
                let mut fp = p;
                if &t == b"MVRF" { fp = p + 2; if fp >= n || &subs[p + 1].0 != b"CNDT" || &subs[fp].0 != b"FRMR" { return Ok(None); } }
                if subs[fp].1.len() != 4 { return Ok(None); }
                let packed = u32::from_le_bytes(subs[fp].1.try_into().unwrap());
                let k = ((packed >> 24) as u64, (packed & 0xFF_FFFF) as u64);
                let mut end = fp + 1;
                while end < n && !matches!(&subs[end].0, b"MVRF" | b"FRMR" | b"NAM0") { end += 1; }
                seen_keys.insert(k);
                let mut blk = vec![];
                match nm.get(&k) {
                    None => { p = end; continue; }
                    Some(newit) if cm.get(&k).map_or(false, |c| *c == *newit) => { for s in &subs[start..end] { put(&mut blk, &s.0, s.1); } }
                    Some(newit) => blk = self.ref_block_bytes(newit, exact)?,
                }
                parts.push(Part::Raw(blk));
                parts.push(Part::Blk(false));
                p = end;
                continue;
            }
            if seen_blocks { return Ok(None); }
            put(&mut head, &t, subs[p].1);
            p += 1;
        }
        // убрать служебные метки блоков и посчитать, какие блоки стоят после NAM0
        let nam_at = parts.iter().position(|x| matches!(x, Part::Nam0(_)));
        // сколько ссылок было после NAM0 в оригинале (в CS число в NAM0 может не совпадать с этим количеством)
        let orig_after = if nam_at.is_some() { let mut c = 0usize; let mut seen = false; for s in &subs { if &s.0 == b"NAM0" { seen = true; } else if seen && &s.0 == b"FRMR" { c += 1; } } c } else { 0 };
        // новые ссылки
        let mut add_p: Vec<Vec<u8>> = vec![];
        let mut add_t: Vec<Vec<u8>> = vec![];
        for it in new_refs {
            let k = key(it).unwrap();
            if cm.contains_key(&k) { continue; }
            let temp = !(it.get("moved_cell").map_or(false, |x| !x.is_null()) || it.get("destination").map_or(false, |x| !x.is_null()) || !it.get("temporary").and_then(|x| x.as_bool()).unwrap_or(false));
            let b = self.ref_block_bytes(it, exact)?;
            if temp { add_t.push(b); } else { add_p.push(b); }
        }
        let mut final_parts: Vec<Part> = vec![];
        for (idx, pt) in parts.into_iter().enumerate() {
            if Some(idx) == nam_at { for b in add_p.drain(..) { final_parts.push(Part::Raw(b)); final_parts.push(Part::Blk(false)); } }
            final_parts.push(pt);
        }
        for b in add_p.drain(..) { final_parts.push(Part::Raw(b)); final_parts.push(Part::Blk(false)); }
        if !add_t.is_empty() && nam_at.is_none() { final_parts.push(Part::Nam0(0)); }
        for b in add_t { final_parts.push(Part::Raw(b)); final_parts.push(Part::Blk(true)); }
        // NAM0: число блоков после него
        let mut out = raw[0..16].to_vec();
        out.extend_from_slice(&head);
        let nam_idx = final_parts.iter().position(|x| matches!(x, Part::Nam0(_)));
        let nam_val = nam_idx.and_then(|ni| match &final_parts[ni] { Part::Nam0(v) => Some(*v as i64), _ => None }).unwrap_or(0);
        let blocks_after = match nam_idx { Some(ni) => final_parts[ni + 1..].iter().filter(|x| matches!(x, Part::Blk(_))).count(), None => 0 };
        for pt in &final_parts {
            match pt {
                Part::Raw(b) => out.extend_from_slice(b),
                Part::Nam0(_) => {
                    if blocks_after > 0 || orig_after == 0 {
                        let v = if blocks_after == 0 { nam_val as u32 } else { (nam_val + blocks_after as i64 - orig_after as i64).max(1) as u32 };
                        put(&mut out, b"NAM0", &v.to_le_bytes());
                    }
                }
                Part::Blk(_) => {}
            }
        }
        let len = (out.len() - 16) as u32;
        out[4..8].copy_from_slice(&len.to_le_bytes());
        Ok(Some(out))
    }

    /// Дописать зависимости в конец TES3, сохранив номера уже объявленных мастеров.
    pub fn append_transfer_masters(&mut self, masters: &[(String, u64)]) -> Result<(), String> {
        let mut raw = self.raw(0).to_vec();
        if raw.len() < 16 || &raw[..4] != b"TES3" { return Err("Invalid TES3 header".into()); }
        for (name, size) in masters {
            let (encoded, _, failed) = self.enc.encode(name);
            if failed || encoded.is_empty() || encoded.contains(&0) {
                return Err(format!("Invalid master name: {name}"));
            }
            raw.extend_from_slice(b"MAST");
            raw.extend_from_slice(&((encoded.len() + 1) as u32).to_le_bytes());
            raw.extend_from_slice(&encoded);
            raw.push(0);
            raw.extend_from_slice(b"DATA");
            raw.extend_from_slice(&8u32.to_le_bytes());
            raw.extend_from_slice(&size.to_le_bytes());
        }
        let len = (raw.len() - 16) as u32;
        raw[4..8].copy_from_slice(&len.to_le_bytes());
        self.finish_commit(0, raw);
        Ok(())
    }

    /// Применить проверенные ссылки без канонической перезаписи остальной ячейки.
    pub fn commit_transferred_refs(&mut self, i: usize, value: &Value) -> Result<(), String> {
        let bytes = self.cell_surgery(i, value, true)?.ok_or_else(|| {
            if crate::is_ru() { "Нельзя безопасно дописать ссылки в ячейку" }
            else { "Could not safely append references to the cell" }.to_owned()
        })?;
        self.finish_commit(i, bytes);
        Ok(())
    }

    /// Подзаписи одной ссылки (MVRF/CNDT, FRMR и поля ссылки).
    pub fn validate_transferred_ref(&self, it: &Value) -> Result<(), String> {
        self.ref_block_bytes(it, true).map(|_| ())
    }

    fn ref_block_bytes(&self, it: &Value, exact: bool) -> Result<Vec<u8>, String> {
        let m = it.get("mast_index").and_then(|x| x.as_u64()).ok_or((if crate::is_ru() { "нет mast_index" } else { "no mast_index" }))? as u32;
        let ix = it.get("refr_index").and_then(|x| x.as_u64()).ok_or((if crate::is_ru() { "нет refr_index" } else { "no refr_index" }))? as u32;
        let packed = (m << 24) | (ix & 0xFF_FFFF);
        let r: tes3::esp::Reference = serde_json::from_value(it.clone()).map_err(|e| (if crate::is_ru() { format!("ссылка не подходит: {e}") } else { format!("the reference does not fit: {e}") }))?;
        let mut out: Vec<u8> = vec![];
        if let Some((a, b)) = r.moved_cell {
            out.extend_from_slice(b"MVRF"); out.extend_from_slice(&4u32.to_le_bytes()); out.extend_from_slice(&packed.to_le_bytes());
            out.extend_from_slice(b"CNDT"); out.extend_from_slice(&8u32.to_le_bytes()); out.extend_from_slice(&a.to_le_bytes()); out.extend_from_slice(&b.to_le_bytes());
        }
        out.extend_from_slice(b"FRMR"); out.extend_from_slice(&4u32.to_le_bytes()); out.extend_from_slice(&packed.to_le_bytes());
        let mut wr = Writer::new(vec![]);
        wr.encoding = self.enc;
        wr.save(&r).map_err(|e| e.to_string())?;
        let bytes = wr.cursor.into_inner();
        if !exact {
            out.extend_from_slice(&bytes);
            return Ok(out);
        }
        // Канонический писатель может округлить масштаб или пропустить присутствующее поле со значением по умолчанию.
        let put = |out: &mut Vec<u8>, tag: &[u8; 4], data: [u8; 4]| {
            out.extend_from_slice(tag);
            out.extend_from_slice(&4u32.to_le_bytes());
            out.extend_from_slice(&data);
        };
        let mut pos = 0;
        let mut count = r.object_count;
        let mut scale = r.scale;
        while pos + 8 <= bytes.len() {
            let tag = &bytes[pos..pos + 4];
            let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let end = pos + 8 + len;
            if end > bytes.len() { return Err("Invalid serialized reference".into()); }
            if matches!(tag, b"DATA" | b"DELE") {
                if let Some(value) = scale.take() { put(&mut out, b"XSCL", value.to_le_bytes()); }
                if let Some(value) = count.take() { put(&mut out, b"NAM9", value.to_le_bytes()); }
            }
            if tag != b"XSCL" && tag != b"NAM9" { out.extend_from_slice(&bytes[pos..end]); }
            pos = end;
        }
        Ok(out)
    }

    /// если новые байты совпали с оригиналом, запись снова «чистая»
    pub fn settle(&mut self, i: usize) {
        let same = match &self.recs[i].new_bytes { Some(b) => b[..] == self.bytes[self.recs[i].range.clone()], None => false };
        if same && self.recs[i].state == State::Modified {
            self.recs[i].new_bytes = None;
            self.recs[i].state = State::Clean;
        }
    }

    /// перенять особенности записи из мастера (отсутствующие нули в конце строк, порядок подзаписей и т.п.),
    /// чтобы переопределение в плагине выглядело так же, как у CS (он копирует запись как есть)
    pub fn adopt_bin(&mut self, i: usize, orig: &[u8]) {
        let Ok(oo) = self.load_obj(orig) else { return };
        let Ok(ocanon) = self.write_obj(&oo) else { return };
        let (ops, order) = mfrjson::delta(orig, &ocanon);
        if ops.is_empty() && order.is_none() { return; }
        let mut bin = Map::new();
        bin.insert("v".into(), 1.into());
        bin.insert("record".into(), Value::String(self.recs[i].tag_str()));
        bin.insert("header".into(), Value::Array(vec![]));
        bin.insert("subs".into(), Value::Array(ops));
        if let Some(ot) = order { bin.insert("order".into(), Value::Array(ot.into_iter().map(Value::String).collect())); }
        if let Some(nb) = self.recs[i].new_bytes.take() {
            let b2 = mfrjson::apply_delta(&nb, &bin);
            let tag = self.recs[i].tag;
            let (id, extra, name) = scan_key(&tag, &b2, self.enc);
            // особенности применимы, только если ключ записи не изменился
            if id == self.recs[i].id && extra == self.recs[i].extra { self.recs[i].new_bytes = Some(b2); self.recs[i].name = name; self.recs[i].bin = Some(bin); }
            else { self.recs[i].new_bytes = Some(nb); }
        }
    }

    /// добавить новую запись (json); при сохранении встанет после записи `after`
    pub fn insert_new(&mut self, after: usize, v: Value) -> Result<usize, String> {
        if after >= self.recs.len() { return Err("invalid insertion anchor".into()); }
        v.get("type").and_then(|x| x.as_str()).ok_or((if crate::is_ru() { "нет поля type" } else { "no type field" }))?;
        let obj: TES3Object = serde_json::from_value(v).map_err(|e| e.to_string())?;
        let canon = self.write_obj(&obj)?;
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&canon[0..4]);
        let (id, extra, name) = scan_key(&tag, &canon, self.enc);
        self.recs.push(Rec { range: 0..0, tag, id, extra, name, flags: read_state(&canon), state: State::New, hidden: false, anchor: Some(after), front: false, new_bytes: Some(canon), bin: None });
        Ok(self.recs.len() - 1)
    }

    /// Import a complete standalone record, preserving its original subrecords in the same encoding.
    pub fn insert_transferred(&mut self, after: usize, raw: Vec<u8>, encoding: &'static Encoding) -> Result<usize, String> {
        if after >= self.recs.len() || raw.len() < 16
            || u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize != raw.len() - 16
        {
            return Err("Invalid record size or insertion anchor".into());
        }
        let tag: [u8; 4] = raw[..4].try_into().unwrap();
        let source = Self { path: String::new(), bytes: Default::default(), recs: Vec::new(), enc: encoding };
        let original = source.load_obj(&raw)?;
        let bytes = if self.enc == encoding { raw } else {
            let encoded = self.write_obj(&original)?;
            let decoded = self.load_obj(&encoded)?;
            if serde_json::to_value(&original).map_err(|e| e.to_string())?
                != serde_json::to_value(&decoded).map_err(|e| e.to_string())?
            {
                return Err("The destination encoding cannot preserve this record".into());
            }
            encoded
        };
        let (id, extra, name) = scan_key(&tag, &bytes, self.enc);
        self.recs.push(Rec {
            range: 0..0, tag, id, extra, name, flags: read_state(&bytes),
            state: State::New, hidden: false, anchor: Some(after), front: false,
            new_bytes: Some(bytes), bin: None,
        });
        Ok(self.recs.len() - 1)
    }

    pub fn insert_new_front(&mut self, after: usize, v: Value) -> Result<usize, String> {
        let n = self.insert_new(after, v)?;
        self.recs[n].front = true;
        Ok(n)
    }

    /// порядок записей при сохранении: исходный, новые сразу после своей опорной записи
    pub fn order(&self) -> Vec<usize> {
        let mut kids: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, r) in self.recs.iter().enumerate() {
            if r.state == State::New { kids.entry(r.anchor.unwrap_or(0)).or_default().push(i); }
        }
        // новые записи после одной опорной идут в стандартном порядке типов (как в мастерах и в CS: GLOB, FACT … NPC_, ARMO … CELL, DIAL);
        // внутри типа — в порядке создания. Реплики с темами и ячейки с ландшафтом считаются одной группой, их порядок не трогается
        for v in kids.values_mut() { v.sort_by_key(|&c| type_rank(&self.recs[c].tag)); }
        let mut out = Vec::with_capacity(self.recs.len());
        let mut visited = vec![false; self.recs.len()];
        for i in 0..self.recs.len() {
            if self.recs[i].state == State::New { continue; }
            let mut stack = vec![i];
            while let Some(c) = stack.pop() {
                if visited[c] { continue; }
                visited[c] = true;
                if !self.recs[c].hidden { out.push(c); }
                if let Some(k) = kids.get(&c) {
                    stack.extend(k.iter().rev().copied().filter(|&n| !self.recs[n].front));
                    stack.extend(k.iter().copied().filter(|&n| self.recs[n].front));
                }
            }
        }
        out
    }

    pub fn modified_count(&self) -> usize { self.recs.iter().filter(|r| if r.hidden { r.state != State::New } else { r.state != State::Clean }).count() }

    pub fn to_bytes(&self) -> Vec<u8> {
        let ord = self.order();
        let mut out = Vec::with_capacity(self.bytes.len() + 1024);
        for &i in &ord { out.extend_from_slice(self.raw(i)); }
        let real = ord.len().saturating_sub(1);
        if let Ok(at) = header_count_offset(&out) {
            out[at..at + 4].copy_from_slice(&(real as u32).to_le_bytes());
        }
        out
    }

    pub fn snap(&self, i: usize) -> RecSnap {
        let r = &self.recs[i];
        RecSnap { new_bytes: r.new_bytes.clone(), bin: r.bin.clone(), state: r.state, id: r.id.clone(), extra: r.extra.clone(), name: r.name.clone(), flags: r.flags, hidden: r.hidden }
    }
    pub fn restore(&mut self, i: usize, s: RecSnap) {
        let r = &mut self.recs[i];
        r.new_bytes = s.new_bytes; r.bin = s.bin; r.state = s.state; r.id = s.id; r.extra = s.extra; r.name = s.name; r.flags = s.flags; r.hidden = s.hidden;
    }

    pub fn save(&self, path: &str) -> Result<(), String> {
        let out = self.to_bytes();
        validated_ranges(&out)?;
        crate::fileio::atomic_write(std::path::Path::new(path), &out, None).map_err(|e| format!("{path}: {e}"))
    }
}

/// определение кодировки по выборке записей (быстрее, чем по всему файлу)
pub fn detect_fast(bytes: &[u8], rs: &[Range<usize>]) -> &'static Encoding {
    let step = (rs.len() / 3000).max(1);
    let pick: Vec<Range<usize>> = rs.iter().step_by(step).cloned().collect();
    let mut sample: Vec<u8> = Vec::new();
    for r in &pick {
        let rec = &bytes[r.clone()];
        let mut q = 16;
        while q + 8 <= rec.len() {
            let l = u32::from_le_bytes(rec[q + 4..q + 8].try_into().unwrap()) as usize;
            let d = &rec[q + 8..(q + 8 + l).min(rec.len())];
            let t = &rec[q..q + 4];
            if matches!(t, b"FNAM" | b"NAME" | b"TEXT" | b"DESC" | b"SCTX" | b"ANAM" | b"BNAM") && d.iter().any(|&c| c >= 0x80) {
                sample.extend_from_slice(d);
                sample.push(b'\n');
            }
            q += 8 + l;
        }
        if sample.len() > 2_000_000 { break; }
    }
    if sample.is_empty() { return encoding_rs::WINDOWS_1251; }
    let mut det = chardetng::EncodingDetector::new();
    det.feed(&sample, true);
    let g = det.guess(None, true);
    // русский текст в 1251: почти все буквы в старшей половине (0xC0..0xFF); в западных языках таких букв мало.
    // Если детектор ошибся (было у людей с не русской Windows), берем 1251
    if g != encoding_rs::WINDOWS_1251 && g != encoding_rs::UTF_8 {
        let hi = sample.iter().filter(|&&c| c >= 0xC0).count();
        let lat = sample.iter().filter(|c| c.is_ascii_alphabetic()).count();
        if hi * 10 > (hi + lat) * 3 { return encoding_rs::WINDOWS_1251; }
    }
    g
}

/// сводка по типам для списков
pub fn type_name(tag: &[u8; 4]) -> &'static str {
    match &tag[..] {
        b"TES3" => (if crate::is_ru() { "Заголовок" } else { "Header" }), b"GMST" => (if crate::is_ru() { "Игровые настройки" } else { "Game settings" }), b"GLOB" => (if crate::is_ru() { "Глобальные переменные" } else { "Global variables" }), b"CLAS" => (if crate::is_ru() { "Классы" } else { "Classes" }),
        b"FACT" => (if crate::is_ru() { "Фракции" } else { "Factions" }), b"RACE" => (if crate::is_ru() { "Расы" } else { "Races" }), b"SOUN" => (if crate::is_ru() { "Звуки" } else { "Sounds" }), b"SNDG" => (if crate::is_ru() { "Звуки существ" } else { "Creature sounds" }), b"SKIL" => (if crate::is_ru() { "Навыки" } else { "Skills" }),
        b"MGEF" => (if crate::is_ru() { "Магические эффекты" } else { "Magic effects" }), b"SCPT" => (if crate::is_ru() { "Скрипты" } else { "Scripts" }), b"REGN" => (if crate::is_ru() { "Регионы" } else { "Regions" }), b"BSGN" => (if crate::is_ru() { "Знаки рождения" } else { "Birthsigns" }),
        b"LTEX" => (if crate::is_ru() { "Текстуры ландшафта" } else { "Landscape textures" }), b"STAT" => (if crate::is_ru() { "Статика" } else { "Statics" }), b"DOOR" => (if crate::is_ru() { "Двери" } else { "Doors" }), b"MISC" => (if crate::is_ru() { "Разное" } else { "Miscellaneous" }), b"WEAP" => (if crate::is_ru() { "Оружие" } else { "Weapons" }),
        b"CONT" => (if crate::is_ru() { "Контейнеры" } else { "Containers" }), b"SPEL" => (if crate::is_ru() { "Заклинания" } else { "Spells" }), b"CREA" => (if crate::is_ru() { "Существа" } else { "Creatures" }), b"BODY" => (if crate::is_ru() { "Части тела" } else { "Body parts" }), b"LIGH" => (if crate::is_ru() { "Свет" } else { "Lights" }),
        b"ENCH" => (if crate::is_ru() { "Зачарования" } else { "Enchantments" }), b"NPC_" => "NPC", b"ARMO" => (if crate::is_ru() { "Броня" } else { "Armor" }), b"CLOT" => (if crate::is_ru() { "Одежда" } else { "Clothing" }), b"REPA" => (if crate::is_ru() { "Ремонт" } else { "Repair items" }),
        b"ACTI" => (if crate::is_ru() { "Активаторы" } else { "Activators" }), b"APPA" => (if crate::is_ru() { "Инструменты" } else { "Apparatus" }), b"LOCK" => (if crate::is_ru() { "Отмычки" } else { "Lockpicks" }), b"PROB" => (if crate::is_ru() { "Щупы" } else { "Probes" }), b"INGR" => (if crate::is_ru() { "Ингредиенты" } else { "Ingredients" }),
        b"BOOK" => (if crate::is_ru() { "Книги" } else { "Books" }), b"ALCH" => (if crate::is_ru() { "Алхимия" } else { "Alchemy" }), b"LEVI" => (if crate::is_ru() { "Листы предметов" } else { "Item lists" }), b"LEVC" => (if crate::is_ru() { "Листы существ" } else { "Creature lists" }), b"CELL" => (if crate::is_ru() { "Ячейки" } else { "Cells" }),
        b"LAND" => (if crate::is_ru() { "Ландшафт" } else { "Landscape" }), b"PGRD" => (if crate::is_ru() { "Путевая сетка" } else { "Path grids" }), b"DIAL" => (if crate::is_ru() { "Темы диалогов" } else { "Dialogue topics" }), b"INFO" => (if crate::is_ru() { "Реплики" } else { "Responses" }), b"SSCR" => (if crate::is_ru() { "Стартовые скрипты" } else { "Start scripts" }),
        _ => (if crate::is_ru() { "Прочее" } else { "Other" }),
    }
}

/// Сессия: несколько плагинов в порядке загрузки, победитель = последний.
pub struct Session {
    pub files: Vec<PluginFile>,
    pub active: Option<usize>,
}

pub fn key_of(r: &Rec) -> (String, String) {
    let mut t = r.tag_str();
    let k = match &r.tag[..] {
        b"CELL" if !r.extra.is_empty() => format!("{},{}", r.extra, ""),
        b"LAND" | b"PGRD" if !r.extra.is_empty() => r.extra.clone(),
        b"DIAL" => r.id.clone(),
        _ => r.id.to_lowercase(),
    };
    if &r.tag == b"CELL" && r.extra.is_empty() { t = "CELL".into(); }
    (t, k)
}

impl Session {
    pub fn new() -> Self { Session { files: vec![], active: None } }

    /// индекс победителей: (тип, ключ) -> (файл, запись)
    pub fn winners(&self) -> HashMap<(String, String), (usize, usize)> {
        let mut m = HashMap::new();
        for (fi, f) in self.files.iter().enumerate() {
            for (ri, r) in f.recs.iter().enumerate().skip(1) {
                m.insert(key_of(r), (fi, ri));
            }
        }
        m
    }
}

/// порядок типов, как в Morrowind.esm
pub const TYPE_ORDER: [&[u8; 4]; 42] = [b"GMST", b"GLOB", b"CLAS", b"FACT", b"RACE", b"SOUN", b"SNDG", b"SKIL", b"MGEF", b"SCPT", b"REGN", b"BSGN", b"LTEX", b"STAT", b"DOOR", b"MISC", b"WEAP", b"CONT", b"SPEL", b"CREA", b"BODY", b"LIGH", b"ENCH", b"NPC_", b"ARMO", b"CLOT", b"REPA", b"ACTI", b"APPA", b"LOCK", b"PROB", b"INGR", b"BOOK", b"ALCH", b"LEVI", b"LEVC", b"CELL", b"LAND", b"PGRD", b"SSCR", b"DIAL", b"INFO"];

/// пустая запись нужного типа для кнопки New (значения по умолчанию, поля как у настоящей записи)
pub fn template(tag: &[u8; 4]) -> Option<Value> {
    use tes3::esp::*;
    let o = match &tag[..] {
        b"ACTI" => TES3Object::Activator(Activator::default()),
        b"APPA" => TES3Object::Apparatus(Apparatus::default()),
        b"ARMO" => TES3Object::Armor(Armor::default()),
        b"BODY" => TES3Object::Bodypart(Bodypart::default()),
        b"BOOK" => TES3Object::Book(Book::default()),
        b"CLOT" => TES3Object::Clothing(Clothing::default()),
        b"CONT" => TES3Object::Container(Container::default()),
        b"DOOR" => TES3Object::Door(Door::default()),
        b"INGR" => TES3Object::Ingredient(Ingredient::default()),
        b"LIGH" => TES3Object::Light(Light::default()),
        b"LOCK" => TES3Object::Lockpick(Lockpick::default()),
        b"MISC" => TES3Object::MiscItem(MiscItem::default()),
        b"PROB" => TES3Object::Probe(Probe::default()),
        b"REPA" => TES3Object::RepairItem(RepairItem::default()),
        b"STAT" => TES3Object::Static(Static::default()),
        b"WEAP" => TES3Object::Weapon(Weapon::default()),
        b"NPC_" => TES3Object::Npc(Npc::default()),
        b"CREA" => TES3Object::Creature(Creature::default()),
        b"LEVC" => TES3Object::LeveledCreature(LeveledCreature::default()),
        b"LEVI" => TES3Object::LeveledItem(LeveledItem::default()),
        b"SPEL" => TES3Object::Spell(Spell::default()),
        b"ENCH" => TES3Object::Enchanting(Enchanting::default()),
        b"ALCH" => TES3Object::Alchemy(Alchemy::default()),
        b"RACE" => TES3Object::Race(Race::default()),
        b"CLAS" => TES3Object::Class(Class::default()),
        b"BSGN" => TES3Object::Birthsign(Birthsign::default()),
        b"FACT" => TES3Object::Faction(Faction::default()),
        b"REGN" => TES3Object::Region(Region::default()),
        b"SOUN" => TES3Object::Sound(Sound::default()),
        b"MGEF" => TES3Object::MagicEffect(MagicEffect::default()),
        b"SNDG" => TES3Object::SoundGen(SoundGen::default()),
        b"GMST" => TES3Object::GameSetting(GameSetting::default()),
        b"GLOB" => TES3Object::GlobalVariable(GlobalVariable::default()),
        b"SSCR" => TES3Object::StartScript(StartScript::default()),
        b"LTEX" => TES3Object::LandscapeTexture(LandscapeTexture::default()),
        _ => return None,
    };
    let mut v = serde_json::to_value(&o).ok()?;
    mfrjson::widen(&mut v);
    let set = |v: &mut Value, p: &str, x: Value| { if let Some(t) = v.pointer_mut(p) { *t = x; } };
    match &tag[..] {
        b"CONT" => set(&mut v, "/container_flags", "IS_BASE".into()),
        b"NPC_" => { set(&mut v, "/npc_flags", "IS_BASE | AUTO_CALCULATE".into()); set(&mut v, "/data/level", 1.into()); set(&mut v, "/data/disposition", 50.into()); }
        b"CREA" => { set(&mut v, "/creature_flags", "IS_BASE | WALKS".into()); set(&mut v, "/data/level", 1.into()); }
        b"LIGH" => { set(&mut v, "/data/time", (-1).into()); }
        b"BODY" => {}
        _ => {}
    }
    Some(v)
}

/// место типа записи в стандартном порядке файла (как в Morrowind.esm)
pub fn type_rank(tag: &[u8; 4]) -> usize {
    const ORD: [&[u8; 4]; 42] = [b"TES3", b"GMST", b"GLOB", b"CLAS", b"FACT", b"RACE", b"SOUN", b"SNDG", b"SKIL", b"MGEF", b"SCPT", b"REGN", b"BSGN", b"LTEX", b"STAT", b"DOOR", b"MISC", b"WEAP", b"CONT", b"SPEL", b"CREA", b"BODY", b"LIGH", b"ENCH", b"NPC_", b"ARMO", b"CLOT", b"REPA", b"ACTI", b"APPA", b"LOCK", b"PROB", b"INGR", b"BOOK", b"ALCH", b"LEVI", b"LEVC", b"CELL", b"LAND", b"PGRD", b"SSCR", b"DIAL"];
    match tag { b"LAND" | b"PGRD" => 37, b"INFO" => 41, _ => ORD.iter().position(|t| *t == tag).unwrap_or(40) }
}
