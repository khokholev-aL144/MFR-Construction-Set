pub mod fileio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

pub static PROGRESS: AtomicU32 = AtomicU32::new(0); // permille
pub static PSCALE: AtomicU32 = AtomicU32::new(1000 << 16); // (lo<<16... see set_range)
pub static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn set_range(lo: u32, hi: u32) { PSCALE.store((lo << 16) | hi, Ordering::Relaxed); }
pub fn set_progress(p: u32) {
    let s = PSCALE.load(Ordering::Relaxed);
    let (lo, hi) = if s == 1000 << 16 { (0, 1000) } else { (s >> 16, s & 0xFFFF) };
    PROGRESS.store(lo + (hi - lo) * p.min(1000) / 1000, Ordering::Relaxed);
}

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => {{
        let s = format!($($t)*);
        eprintln!("{}", s);
        if let Ok(mut l) = $crate::LOG.lock() { l.push(s); }
    }};
}

pub mod merge;
mod markers_data;
use bytes_io::{Reader, Writer};

use encoding_rs::Encoding;
use serde_json::Value;
use std::io::Write;
use tes3::esp::*;

fn plugin_ranges(bytes: &[u8]) -> Result<(Vec<std::ops::Range<usize>>, usize), String> {
    let records = ranges(bytes);
    let header = records.first().filter(|r| bytes.get(r.start..r.start + 4) == Some(b"TES3"))
        .ok_or("missing TES3 header")?;
    if records.last().unwrap().end != bytes.len() { return Err("incomplete plugin record".into()); }
    let mut offset = 16;
    let mut hedr = None;
    while offset < header.end {
        let body = bytes.get(offset..offset + 8).filter(|_| offset + 8 <= header.end)
            .ok_or("incomplete TES3 subrecord")?;
        let len = u32::from_le_bytes(body[4..8].try_into().unwrap()) as usize;
        if len > header.end - offset - 8 { return Err("incomplete TES3 subrecord".into()); }
        if &body[..4] == b"HEDR" {
            if len < 300 || hedr.is_some() { return Err("invalid TES3 HEDR".into()); }
            hedr = Some(offset + 8);
        }
        offset += 8 + len;
    }
    Ok((records, hedr.ok_or("missing TES3 HEDR")?))
}

pub fn ranges(bytes: &[u8]) -> Vec<std::ops::Range<usize>> {
    let mut out = vec![];
    let mut p = 0usize;
    while p + 16 <= bytes.len() {
        let len = u32::from_le_bytes(bytes[p + 4..p + 8].try_into().unwrap()) as usize;
        let end = p + 16 + len;
        if end > bytes.len() { break; }
        out.push(p..end);
        p = end;
    }
    out
}

fn load_all(bytes: &[u8], rs: &[std::ops::Range<usize>], enc: &'static Encoding) -> Vec<TES3Object> {
    rs.iter()
        .map(|r| {
            let mut rd = Reader::new(&bytes[r.clone()]);
            rd.encoding = enc;
            rd.load::<TES3Object>().unwrap_or_else(|e| {
                panic!("record at offset {} ({:?}): {e}", r.start, String::from_utf8_lossy(&bytes[r.start..r.start + 4]))
            })
        })
        .collect()
}

fn collect_strings(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::String(s) => {
            let (b, _, bad) = encoding_rs::WINDOWS_1252.encode(s);
            if !bad && b.iter().any(|&c| c >= 0x80) {
                out.extend_from_slice(&b);
                out.push(b'\n');
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| collect_strings(x, out)),
        _ => {}
    }
}

fn load_one(bytes: &[u8], r: &std::ops::Range<usize>, enc: &'static Encoding) -> TES3Object {
    let mut rd = Reader::new(&bytes[r.clone()]);
    rd.encoding = enc;
    rd.load::<TES3Object>().unwrap_or_else(|e| {
        panic!("record at offset {} ({:?}): {e}", r.start, String::from_utf8_lossy(&bytes[r.start..r.start + 4]))
    })
}

fn detect(bytes: &[u8], rs: &[std::ops::Range<usize>]) -> &'static Encoding {
    bytes_io::QUIET.store(true, std::sync::atomic::Ordering::Relaxed);
    let enc = detect_inner(bytes, rs);
    bytes_io::QUIET.store(false, std::sync::atomic::Ordering::Relaxed);
    enc
}

fn detect_inner(bytes: &[u8], rs: &[std::ops::Range<usize>]) -> &'static Encoding {
    let mut sample = Vec::new();
    for r in rs {
        let o = load_one(bytes, r, encoding_rs::WINDOWS_1252);
        let v = serde_json::to_value(&o).unwrap();
        collect_strings(&v, &mut sample);
        if sample.len() > 4_000_000 { break; }
    }
    if sample.is_empty() { return encoding_rs::WINDOWS_1252; }
    let mut det = chardetng::EncodingDetector::new();
    det.feed(&sample, true);
    det.guess(None, true)
}

pub fn widen(v: &mut Value) {
    match v {
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().unwrap();
            *v = serde_json::Number::from_f64(f).map(Value::Number).unwrap();
        }
        Value::Array(a) => a.iter_mut().for_each(widen),
        Value::Object(o) => o.values_mut().for_each(widen),
        _ => {}
    }
}

pub fn subs(rec: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![];
    let mut q = 16;
    while q + 8 <= rec.len() {
        let l = u32::from_le_bytes(rec[q + 4..q + 8].try_into().unwrap()) as usize;
        out.push((String::from_utf8_lossy(&rec[q..q + 4]).to_string(), rec[q + 8..(q + 8 + l).min(rec.len())].to_vec()));
        q += 8 + l;
    }
    out
}

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

pub fn dump(a: &[String]) {
    let bytes = std::fs::read(&a[2]).unwrap();
    let rs = ranges(&bytes);
    let enc = Encoding::for_label(a[4].as_bytes()).unwrap();
    let objs = load_all(&bytes, &rs, enc);
    let mut w = std::io::BufWriter::new(std::fs::File::create(&a[3]).unwrap());
    for (r, o) in rs.iter().zip(objs.iter()) {
        let orig = &bytes[r.clone()];
        let mut wr = Writer::new(vec![]);
        wr.encoding = enc;
        wr.save(o).unwrap();
        let canon = wr.cursor.into_inner();
        let j = serde_json::json!({
            "tag": String::from_utf8_lossy(&orig[0..4]),
            "ohdr": hex(&orig[8..16]), "chdr": hex(&canon[8..16]),
            "orig": subs(orig).iter().map(|(t, b)| (t.clone(), hex(b))).collect::<Vec<_>>(),
            "canon": subs(&canon).iter().map(|(t, b)| (t.clone(), hex(b))).collect::<Vec<_>>(),
        });
        writeln!(w, "{}", j).unwrap();
    }
}

fn fnv(b: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &x in b { h = (h ^ x as u64).wrapping_mul(0x100000001b3); }
    format!("{h:016x}")
}

type Sub = (String, Vec<u8>);

fn is_default_nam9(t: &str, b: &[u8]) -> bool { t == "NAM9" && b == [1, 0, 0, 0] }

fn occs(l: &[Sub]) -> Vec<((String, usize), usize, &Vec<u8>)> {
    let mut cnt: std::collections::HashMap<&str, usize> = Default::default();
    let mut out = vec![];
    for (i, (t, b)) in l.iter().enumerate() {
        if is_default_nam9(t, b) { continue; }
        let c = cnt.entry(t.as_str()).or_insert(0);
        let occ = *c;
        *c += 1;
        out.push(((t.clone(), occ), i, b));
    }
    out
}

pub fn delta(orig: &[u8], canon: &[u8]) -> (Vec<Value>, Option<Vec<String>>) {
    use serde_json::json;
    let o = subs(orig);
    let c = subs(canon);
    let oo = occs(&o);
    let cc = occs(&c);
    let mut ops: Vec<((String, usize), Value)> = vec![];
    for (key, _, cb) in &cc {
        match oo.iter().find(|x| &x.0 == key) {
            Some((_, _, ob)) => {
                if ob == cb { continue; }
                let v = if cb.last() == Some(&0) && ob[..] == cb[..cb.len() - 1] {
                    json!({"op":"strip_nul","tag":key.0,"occ":key.1,"from_len":cb.len(),"from_hash":fnv(cb)})
                } else if ob.len() == cb.len() {
                    let ch: Vec<Value> = (0..cb.len()).filter(|&i| cb[i] != ob[i]).map(|i| json!([i, cb[i], ob[i]])).collect();
                    json!({"op":"bytes","tag":key.0,"occ":key.1,"changes":ch})
                } else {
                    json!({"op":"replace","tag":key.0,"occ":key.1,"from":hex(cb),"to":hex(ob)})
                };
                ops.push((key.clone(), v));
            }
            None => ops.push((key.clone(), json!({"op":"remove","tag":key.0,"occ":key.1,"payload":hex(cb)}))),
        }
    }
    for (key, idx, ob) in &oo {
        if !cc.iter().any(|x| &x.0 == key) {
            ops.push((key.clone(), json!({"op":"insert","tag":key.0,"occ":key.1,"index":idx,"payload":hex(ob)})));
        }
    }
    ops.sort_by(|a, b| a.0.cmp(&b.0));
    let ot: Vec<String> = o.iter().map(|x| x.0.clone()).collect();
    let ct: Vec<String> = c.iter().map(|x| x.0.clone()).collect();
    (ops.into_iter().map(|x| x.1).collect(), if ot != ct { Some(ot) } else { None })
}

fn rfc3339(ms_total: i128) -> String {
    // seconds + 100ns ticks, fraction trimmed (as .NET "O" style without trailing zeros)
    let secs = ms_total.div_euclid(10_000_000);
    let ticks = ms_total.rem_euclid(10_000_000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // civil from days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let mut s = format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60);
    if ticks != 0 {
        s += &format!(".{ticks:07}").trim_end_matches('0').to_string();
    }
    s + "Z"
}

fn parse_rfc3339(s: &str) -> Option<i128> {
    // YYYY-MM-DDTHH:MM:SS[.fffffff]Z
    let b = s.as_bytes();
    if b.len() < 20 { return None; }
    let n = |a: usize, l: usize| s.get(a..a + l)?.parse::<i128>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 2)?, n(8, 2)?, n(11, 2)?, n(14, 2)?, n(17, 2)?);
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = if mo > 2 { mo - 3 } else { mo + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let mut ticks = 0i128;
    if s.len() > 20 && b[19] == b'.' {
        let frac = &s[20..s.len() - 1];
        ticks = format!("{:0<7}", frac)[..7].parse().ok()?;
    }
    Some((days * 86400 + h * 3600 + mi * 60 + se) * 10_000_000 + ticks)
}

pub fn arg(a: &[String], name: &str) -> Option<String> {
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1).cloned())
}


fn parse_hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

pub fn apply_delta(canon: &[u8], bin: &serde_json::Map<String, Value>) -> Vec<u8> {
    let mut w: Vec<Option<Sub>> = subs(canon).into_iter().map(Some).collect();
    // non-default NAM9 (object count) belongs to the FRMR that precedes it in the canonical record
    let mut nam_by_frmr: Vec<(Vec<u8>, Sub)> = vec![];
    {
        let mut last: Vec<u8> = vec![];
        for x in w.iter().flatten() {
            if x.0 == "FRMR" { last = x.1.clone(); } else if x.0 == "NAM9" { nam_by_frmr.push((last.clone(), x.clone())); }
        }
    }
    let ops: Vec<Value> = bin.get("subs").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    // locate (tag, occ) in canonical list
    let find = |w: &Vec<Option<Sub>>, tag: &str, occ: usize| -> Option<usize> {
        let mut n = 0;
        for (i, x) in w.iter().enumerate() {
            if let Some((t, _)) = x { if t == tag { if n == occ { return Some(i); } n += 1; } }
        }
        None
    };
    let mut inserts: Vec<(usize, Sub)> = vec![];
    // occurrences are numbered on the canonical list, so resolve all positions before mutating
    let mut pos: Vec<Option<usize>> = vec![];
    for op in &ops {
        let tag = op["tag"].as_str().unwrap();
        let occ = op["occ"].as_u64().unwrap() as usize;
        pos.push(if op["op"] == "insert" { None } else { find(&w, tag, occ) });
    }
    for (op, p) in ops.iter().zip(pos.iter()) {
        let tag = op["tag"].as_str().unwrap().to_string();
        match op["op"].as_str().unwrap() {
            "strip_nul" => {
                if let Some(p) = p {
                    let b = &mut w[*p].as_mut().unwrap().1;
                    if Some(fnv(b).as_str()) == op["from_hash"].as_str() && b.last() == Some(&0) { b.pop(); }
                }
            }
            "bytes" => {
                if let Some(p) = p {
                    let b = &mut w[*p].as_mut().unwrap().1;
                    for ch in op["changes"].as_array().unwrap() {
                        if let Some(byte) = b.get_mut(ch[0].as_u64().unwrap() as usize) {
                            if *byte == ch[1].as_u64().unwrap() as u8 { *byte = ch[2].as_u64().unwrap() as u8; }
                        }
                    }
                }
            }
            "replace" => { if let Some(p) = p { if w[*p].as_ref().unwrap().1 == parse_hex(op["from"].as_str().unwrap()) { w[*p].as_mut().unwrap().1 = parse_hex(op["to"].as_str().unwrap()); } } }
            "remove" => { if let Some(p) = p { if w[*p].as_ref().unwrap().1 == parse_hex(op["payload"].as_str().unwrap()) { w[*p] = None; } } }
            "insert" => inserts.push((op["index"].as_u64().unwrap() as usize, (tag, parse_hex(op["payload"].as_str().unwrap())))),
            o => panic!("unknown op {o}"),
        }
    }
    let rest: Vec<Sub> = w.into_iter().flatten().collect();
    let order: Option<Vec<String>> = bin.get("order").and_then(|x| x.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect());
    // An edit may add/remove subrecords. Replaying the old order would silently
    // discard new fields or reconnect payloads to a different repeated group.
    let order = order.filter(|order| {
        let mut actual: Vec<&str> = rest.iter().map(|s| s.0.as_str()).chain(inserts.iter().map(|s| s.1.0.as_str())).filter(|t| *t != "NAM9").collect();
        let mut expected: Vec<&str> = order.iter().map(String::as_str).filter(|t| *t != "NAM9").collect();
        actual.sort_unstable(); expected.sort_unstable(); actual == expected
    });
    let final_subs: Vec<Sub> = match order {
        None => {
            let mut v = rest;
            inserts.sort_by_key(|x| x.0);
            for (i, s) in inserts { v.insert(i.min(v.len()), s); }
            v
        }
        Some(order) => {
            let mut out: Vec<Option<Sub>> = vec![None; order.len()];
            for (i, s) in inserts { out[i] = Some(s); }
            // anchor non-default NAM9 by the number of non-NAM9 subrecords before it
            let nonnam_k = |l: &[Sub]| -> Vec<(usize, usize)> { // (index in l, k) for every NAM9
                let mut k = 0;
                let mut v = vec![];
                for (i, x) in l.iter().enumerate() { if x.0 == "NAM9" { v.push((i, k)); } else if x.0 == "FRMR" { k += 1; } }
                v
            };
            let rest_tags: Vec<&str> = rest.iter().filter(|x| x.0 != "NAM9").map(|x| x.0.as_str()).collect();
            let ord_free: Vec<&str> = order.iter().enumerate().filter(|(i, t)| *t != "NAM9" && out[*i].is_none()).map(|(_, t)| t.as_str()).collect();
            let mut a1 = rest_tags.clone();
            let mut a2 = ord_free.clone();
            a1.sort();
            a2.sort();
            let anchored = a1 == a2;
            let _ = nonnam_k;
            // original position of each counted reference: the k-th FRMR in the patched list
            let frmr_pos: Vec<&Vec<u8>> = rest.iter().filter(|x| x.0 == "FRMR").map(|x| &x.1).collect();
            let nam_map: Vec<(usize, Sub)> = nam_by_frmr.iter().filter_map(|(f, n)| frmr_pos.iter().position(|x| *x == f).map(|i| (i + 1, n.clone()))).collect();
            let mut queues: std::collections::HashMap<&str, std::collections::VecDeque<&Sub>> = Default::default();
            for x in rest.iter().filter(|x| x.0 != "NAM9") { queues.entry(x.0.as_str()).or_default().push_back(x); }
            let mut plain_nam: std::collections::VecDeque<&Sub> = rest.iter().filter(|x| x.0 == "NAM9").collect();
            let mut k = 0usize;
            for (i, t) in order.iter().enumerate() {
                if out[i].is_some() { if t == "FRMR" { k += 1; } continue; }
                if t == "NAM9" {
                    if anchored {
                        if let Some((_, n)) = nam_map.iter().find(|x| x.0 == k) { out[i] = Some(n.clone()); continue; }
                        out[i] = Some(("NAM9".into(), vec![1, 0, 0, 0]));
                    } else {
                        out[i] = Some(plain_nam.pop_front().cloned().unwrap_or(("NAM9".into(), vec![1, 0, 0, 0])));
                    }
                } else {
                    out[i] = queues.get_mut(t.as_str()).and_then(|q| q.pop_front()).cloned();
                    if t == "FRMR" { k += 1; }
                }
            }
            out.into_iter().flatten().collect()
        }
    };
    let mut rec = canon[0..16].to_vec();
    for (t, b) in &final_subs {
        rec.extend_from_slice(t.as_bytes());
        rec.extend_from_slice(&(b.len() as u32).to_le_bytes());
        rec.extend_from_slice(b);
    }
    let len = (rec.len() - 16) as u32;
    rec[4..8].copy_from_slice(&len.to_le_bytes());
    rec
}

pub fn to_plugin(a: &[String]) {
    use serde::de::{SeqAccess, Visitor};
    struct V<'a> { enc: &'static Encoding, out: &'a mut Vec<u8>, count: usize, force_enc: bool, mtime: &'a mut Option<i128> }
    impl<'de, 'a> Visitor<'de> for V<'a> {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "array of objects") }
        fn visit_seq<S: SeqAccess<'de>>(mut self, mut seq: S) -> Result<(), S::Error> {
            while let Some(mut v) = seq.next_element::<Value>()? {
                let obj = v.as_object_mut().unwrap();
                if obj.get("type").and_then(|x| x.as_str()) == Some("Header") && !self.force_enc {
                    if let Some(Value::String(e)) = obj.get("_arena_encoding") {
                        if let Some(en) = Encoding::for_label(e.as_bytes()) { self.enc = en; }
                    }
                }
                if let Some(Value::String(m)) = obj.get("_arena_file_mtime_utc") { *self.mtime = parse_rfc3339(m); }
                let bin = obj.remove("_arena_binary");
                let keys: Vec<String> = obj.keys().filter(|k| k.starts_with("_arena")).cloned().collect();
                for k in keys { obj.remove(&k); }
                let o: TES3Object = serde_json::from_value(v).map_err(serde::de::Error::custom)?;
                let mut wr = Writer::new(vec![]);
                wr.encoding = self.enc;
                wr.save(&o).map_err(serde::de::Error::custom)?;
                let mut rec = wr.cursor.into_inner();
                if let Some(Value::Object(b)) = bin { rec = apply_delta(&rec, &b); }
                self.out.extend_from_slice(&rec);
                self.count += 1;
            }
            Ok(())
        }
    }
    let f = std::fs::File::open(&a[2]).unwrap();
    let total = f.metadata().map(|m| m.len()).unwrap_or(1).max(1);
    struct Counting<R>(R, u64, u64);
    impl<R: std::io::Read> std::io::Read for Counting<R> {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.read(b)?;
            self.1 += n as u64;
            set_progress((self.1 * 1000 / self.2) as u32);
            Ok(n)
        }
    }
    let rd = std::io::BufReader::with_capacity(1 << 20, Counting(f, 0, total));
    let mut de = serde_json::Deserializer::from_reader(rd);
    let mut out: Vec<u8> = Vec::new();
    let forced = arg(a, "--encoding").filter(|x| x != "auto").map(|l| Encoding::for_label(l.as_bytes()).expect("unknown encoding"));
    let mut hdr_mtime: Option<i128> = None;
    let v = V { enc: forced.unwrap_or(encoding_rs::WINDOWS_1252), out: &mut out, count: 0, force_enc: forced.is_some(), mtime: &mut hdr_mtime };
    serde::Deserializer::deserialize_seq(&mut de, v).expect("bad json");
    de.end().expect("trailing data after JSON records");
    let (records, hedr) = plugin_ranges(&out).expect("invalid output plugin");
    let real = records.len() - 1;
    if records.iter().skip(1).any(|r| &out[r.start..r.start + 4] == b"TES3") {
        panic!("more than one TES3 header");
    }
    out[hedr + 296..hedr + 300].copy_from_slice(&(real as u32).to_le_bytes());
    match arg(a, "--file-type").as_deref() {
        Some("esp") => out[hedr + 4..hedr + 8].copy_from_slice(&0u32.to_le_bytes()),
        Some("esm") => out[hedr + 4..hedr + 8].copy_from_slice(&1u32.to_le_bytes()),
        _ => {}
    }
    let want = match arg(a, "--file-date").as_deref() {
        Some("now") => None,
        Some("original") | None => hdr_mtime,
        Some(s) => Some(parse_rfc3339(s).expect("bad --file-date")),
    };
    let modified = want.map(|t| {
        let secs = t.div_euclid(10_000_000);
        let nanos = (t.rem_euclid(10_000_000) * 100) as u32;
        if secs >= 0 { std::time::UNIX_EPOCH + std::time::Duration::new(secs as u64, nanos) }
        else { std::time::UNIX_EPOCH }
    });
    fileio::atomic_write_with(std::path::Path::new(&a[3]), modified, |file| {
        use std::io::Write;
        file.write_all(&out)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileTimesExt;
            file.set_times(std::fs::FileTimes::new().set_created(std::time::SystemTime::now()))?;
        }
        Ok(())
    }).expect("could not replace output plugin");
    log!("written {} records", real + 1);
}

pub fn to_json(a: &[String]) {
    let bytes = std::fs::read(&a[2]).unwrap();
    let (rs, _) = plugin_ranges(&bytes).expect("invalid input plugin");
    let enc_label = arg(&a, "--encoding").unwrap_or("auto".into());
    let enc = if enc_label == "auto" { detect(&bytes, &rs) } else { Encoding::for_label(enc_label.as_bytes()).expect("unknown encoding") };
    log!("encoding: {}", enc.name());
    let mtime_ticks: i128 = match arg(&a, "--mtime") {
        Some(s) => parse_rfc3339(&s).expect("bad --mtime"),
        None => {
            let m = std::fs::metadata(&a[2]).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap();
            (m.as_secs() as i128) * 10_000_000 + (m.subsec_nanos() as i128) / 100
        }
    };
    let compact = a.iter().any(|x| x == "--compact");
    fileio::atomic_write_with(std::path::Path::new(&a[3]), None, |file| {
    let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"  ");
    let mut pser = serde_json::Serializer::with_formatter(&mut w, fmt);
    let mut seq = serde::Serializer::serialize_seq(&mut pser, Some(rs.len())).unwrap();
    let mut hdr_diff = 0usize;
    for (idx, r) in rs.iter().enumerate() {
        if idx % 256 == 0 { set_progress((idx * 1000 / rs.len().max(1)) as u32); }
        let o = load_one(&bytes, r, enc);
        let mut v = serde_json::to_value(&o).unwrap();
        widen(&mut v);
        let orig = &bytes[r.clone()];
        let obj = v.as_object_mut().unwrap();
        if &orig[0..4] == b"TES3" {
            obj.insert("_arena_file_mtime_utc".into(), Value::String(rfc3339(mtime_ticks)));
            obj.insert("_arena_encoding".into(), Value::String(enc.name().to_lowercase()));
        } else {
            let mut wr = Writer::new(vec![]);
            wr.encoding = enc;
            wr.save(&o).unwrap();
            let canon = wr.cursor.into_inner();
            if orig[8..16] != canon[8..16] { hdr_diff += 1; if hdr_diff <= 5 { log!("warning: record #{idx} header bytes differ: {} vs {}", hex(&orig[8..16]), hex(&canon[8..16])); } }
            if &orig[0..4] == b"SCPT" {
                if let Some(Value::String(t)) = obj.get("text") {
                    let h = fnv(t.as_bytes());
                    obj.insert("_arena_source_hash".into(), Value::String(h));
                }
            }
            let (ops, order) = delta(orig, &canon);
            if !ops.is_empty() || order.is_some() {
                let mut bin = serde_json::Map::new();
                bin.insert("v".into(), 1.into());
                bin.insert("record".into(), Value::String(String::from_utf8_lossy(&orig[0..4]).to_string()));
                bin.insert("header".into(), Value::Array(vec![]));
                bin.insert("subs".into(), Value::Array(ops));
                if let Some(ot) = order { bin.insert("order".into(), Value::Array(ot.into_iter().map(Value::String).collect())); }
                obj.insert("_arena_binary".into(), Value::Object(bin));
            }
        }
        serde::ser::SerializeSeq::serialize_element(&mut seq, &v).unwrap();
    }
    if hdr_diff > 0 { log!("warning: {hdr_diff} records have record-header bytes that differ from canonical"); }
    serde::ser::SerializeSeq::end(seq).unwrap();
    let _ = compact;
    drop(pser);
    w.flush()
    }).expect("could not replace output JSON");
}

fn fmt_size(n: u64) -> String {
    if n >= 1 << 20 { format!("{:.2} МиБ ({} байт)", n as f64 / 1048576.0, n) } else { format!("{:.1} КиБ ({} байт)", n as f64 / 1024.0, n) }
}

#[cfg(windows)]
fn local_time(ticks: i128) -> String {
    // 100ns ticks since 1970 -> FILETIME -> local SYSTEMTIME
    #[repr(C)] #[derive(Default, Clone, Copy)] struct FileTime { lo: u32, hi: u32 }
    #[repr(C)] #[derive(Default, Clone, Copy)] struct SystemTime { y: u16, m: u16, dow: u16, d: u16, h: u16, mi: u16, s: u16, ms: u16 }
    extern "system" {
        fn FileTimeToSystemTime(f: *const FileTime, s: *mut SystemTime) -> i32;
        fn SystemTimeToTzSpecificLocalTime(tz: *const u8, u: *const SystemTime, l: *mut SystemTime) -> i32;
    }
    let ft = ticks + 116_444_736_000_000_000i128;
    let f = FileTime { lo: (ft & 0xffff_ffff) as u32, hi: (ft >> 32) as u32 };
    let (mut u, mut l) = (SystemTime::default(), SystemTime::default());
    unsafe {
        if FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &u, &mut l) == 0 { return rfc3339(ticks); }
    }
    format!("{:02}.{:02}.{:04} {:02}:{:02}:{:02} (местное время Windows)", l.d, l.m, l.y, l.h, l.mi, l.s)
}

#[cfg(not(windows))]
fn local_time(ticks: i128) -> String { format!("{} (UTC)", rfc3339(ticks)) }

/// Re-adds the six CS-internal marker records (DoorMarker, TravelMarker, NorthMarker, TempleMarker, DivineMarker,
/// PrisonMarker) to an esm/esp that lost them. Writes the file in place, the previous version goes to `<file>.bak`.
pub fn markers_needed(path: &str) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false; };
    let rs = ranges(&bytes);
    if rs.is_empty() || &bytes[..4] != b"TES3" || rs.last().map(|r| r.end) != Some(bytes.len()) { return false; }
    let mut have = std::collections::HashSet::new();
    let (mut stat, mut door) = (false, false);
    for r in rs {
        let tag = &bytes[r.start..r.start + 4];
        if tag != b"STAT" && tag != b"DOOR" { continue; }
        stat |= tag == b"STAT";
        door |= tag == b"DOOR";
        for (t, b) in subs(&bytes[r]) {
            if t == "NAME" { have.insert(String::from_utf8_lossy(&b).trim_end_matches('\0').to_lowercase()); break; }
        }
    }
    stat && door && markers_data::MARKERS.iter().any(|(_, id, _)| !have.contains(*id))
}

pub fn fix_markers(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("не удалось прочитать файл: {e}"))?;
    let (rs, hedr) = plugin_ranges(&bytes)?;
    if rs.is_empty() || &bytes[0..4] != b"TES3" { return Err("это не файл TES3 (esm/esp)".into()); }
    let rec_id = |r: &std::ops::Range<usize>| -> String {
        let body = &bytes[r.start + 16..r.end];
        if body.len() >= 8 && &body[0..4] == b"NAME" {
            let l = u32::from_le_bytes(body[4..8].try_into().unwrap()) as usize;
            if body.len() >= 8 + l { return String::from_utf8_lossy(&body[8..8 + l]).trim_end_matches('\0').to_lowercase(); }
        }
        String::new()
    };
    let mut have = std::collections::HashSet::new();
    let (mut last_stat, mut last_door) = (None, None);
    for (i, r) in rs.iter().enumerate() {
        let t = &bytes[r.start..r.start + 4];
        if t == b"STAT" { last_stat = Some(i); have.insert(rec_id(r)); }
        if t == b"DOOR" { last_door = Some(i); have.insert(rec_id(r)); }
    }
    let (Some(ls), Some(ld)) = (last_stat, last_door) else { return Err("в файле нет записей STAT/DOOR".into()) };
    let missing: Vec<_> = markers_data::MARKERS.iter().filter(|(_, id, _)| !have.contains(*id)).collect();
    if missing.is_empty() { return Ok("все 6 маркеров уже на месте, файл не менялся".into()); }
    let mut out = Vec::with_capacity(bytes.len() + 512);
    for (i, r) in rs.iter().enumerate() {
        out.extend_from_slice(&bytes[r.clone()]);
        if i == ls { for (t, _, d) in &missing { if *t == b"STAT" { out.extend_from_slice(d); } } }
        if i == ld { for (t, _, d) in &missing { if *t == b"DOOR" { out.extend_from_slice(d); } } }
    }
    if out.len() < bytes.len() { return Err("внутренняя ошибка".into()); }
    out.extend_from_slice(&bytes[rs.last().unwrap().end..]);
    let n = missing.len() as u32;
    let cnt = hedr + 296;
    out[cnt..cnt + 4].copy_from_slice(&((rs.len() as u32 - 1) + n).to_le_bytes());
    let dst = std::path::Path::new(path);
    let bak = fileio::backup(dst, std::path::Path::new(&format!("{path}.bak")))
        .map_err(|e| format!("не удалось сделать копию: {e}"))?;
    let modified = std::fs::metadata(dst).and_then(|m| m.modified()).ok();
    fileio::atomic_write(dst, &out, modified).map_err(|e| format!("не удалось записать файл: {e}"))?;
    let bak = bak.display();
    let names: Vec<&str> = missing.iter().map(|(_, id, _)| *id).collect();
    Ok(format!("добавлено {} маркеров ({}); прежняя версия: {}", n, names.join(", "), bak))
}

/// MWSE_MAX_REF_INDEX stored in a plugin (binary GLOB record or json GlobalVariable), if present.
pub fn max_ref_index(path: &str) -> Option<u64> {
    use std::io::Read;
    static CACHE: std::sync::Mutex<Vec<(String, Option<u64>)>> = std::sync::Mutex::new(Vec::new());
    let stamp = std::fs::metadata(path).ok().map(|m| format!("{path}|{}|{:?}", m.len(), m.modified().ok())).unwrap_or_else(|| path.to_string());
    if let Some((_, r)) = CACHE.lock().ok()?.iter().find(|(p, _)| *p == stamp) { return *r; }
    let r = (|| {
        let is_json = path.to_lowercase().ends_with(".json");
        let key: &[u8] = b"MWSE_MAX_REF_INDEX";
        let mut f = std::fs::File::open(path).ok()?;
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = vec![0u8; 8 << 20];
        let mut eof = false;
        while !eof {
            let n = f.read(&mut chunk).ok()?;
            if n == 0 { eof = true; } else { buf.extend_from_slice(&chunk[..n]); }
            let mut from = 0;
            let mut keep_from = buf.len().saturating_sub(1024);
            while let Some(p) = buf[from..].windows(key.len()).position(|w| w == key) {
                let i = from + p;
                if !eof && buf.len() < i + 400 { keep_from = keep_from.min(i); break; }
                let tail = &buf[i..buf.len().min(i + 400)];
                if is_json {
                    let t = String::from_utf8_lossy(tail);
                    if let Some(d) = t.find("\"data\":") {
                        let num: String = t[d + 7..].trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                        if let Ok(v) = num.parse::<f64>() { return Some(v as u64); }
                    }
                } else if i >= 8 && &buf[i - 8..i - 4] == b"NAME" {
                    if let Some(k) = tail.windows(4).position(|w| w == b"FLTV") {
                        if tail.len() >= k + 12 { return Some(f32::from_le_bytes(tail[k + 8..k + 12].try_into().unwrap()) as u64); }
                    }
                }
                from = i + key.len();
            }
            buf.drain(..keep_from);
        }
        None
    })();
    if let Ok(mut c) = CACHE.lock() { c.push((stamp, r)); }
    r
}

fn ref_note(path: &str) -> String {
    match max_ref_index(path) { Some(n) => format!("MWSE_MAX_REF_INDEX: {n}"), None => "MWSE_MAX_REF_INDEX: нет".into() }
}

/// Lines shown in the window after a file is chosen (date, file info).
pub fn inspect(path: &str) -> Result<Vec<String>, String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).map_err(|e| format!("не удалось открыть файл: {e}"))?;
    let size = meta.len();
    let is_json = path.to_lowercase().ends_with(".json");
    if is_json {
        let mut head = vec![0u8; 16384];
        let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).map_err(|e| e.to_string())?;
        let t = String::from_utf8_lossy(&head[..n]).to_string();
        let grab = |key: &str| -> Option<String> {
            let i = t.find(&format!("\"{key}\":"))? + key.len() + 3;
            let rest = t[i..].trim_start();
            let end = rest.find(|c| c == ',' || c == '\n').unwrap_or(rest.len());
            Some(rest[..end].trim().trim_matches('"').to_string())
        };
        if !t.trim_start().starts_with('[') { return Err("это не json от ArenaTES3JSON/mfrjson (нет массива объектов)".into()); }
        let date = grab("_arena_file_mtime_utc").and_then(|s| parse_rfc3339(&s)).map(local_time).unwrap_or("—".into());
        let kind = grab("file_type").unwrap_or("?".into()).to_uppercase();
        let count = grab("num_objects").map(|c| format!("{} объектов", c.parse::<u64>().map(|x| x + 1).unwrap_or(0))).unwrap_or("число объектов неизвестно".into());
        let enc = grab("_arena_encoding").unwrap_or("не указана (будет windows-1252)".into());
        return Ok(vec![
            format!("Дата исходного файла: {date}"),
            "Направление: JSON → ESM/ESP".into(),
            format!("Файл: JSON ({kind}) • {} • {count} • кодировка: {enc} • {}", fmt_size(size), ref_note(path)),
        ]);
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let rs = ranges(&bytes);
    if rs.is_empty() || &bytes[0..4] != b"TES3" { return Err("это не файл TES3 (esm/esp): нет заголовка TES3".into()); }
    let ft = u32::from_le_bytes(bytes[28..32].try_into().unwrap());
    let kind = if ft == 1 { "ESM" } else { "ESP" };
    bytes_io::QUIET.store(true, Ordering::Relaxed);
    let enc = std::panic::catch_unwind(|| detect(&bytes, &rs).name().to_string());
    bytes_io::QUIET.store(false, Ordering::Relaxed);
    let enc = enc.map_err(|_| "не удалось определить кодировку (файл повреждён?)".to_string())?;
    let m = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|m| (m.as_secs() as i128) * 10_000_000 + (m.subsec_nanos() as i128) / 100);
    Ok(vec![
        format!("Дата исходного файла: {}", m.map(local_time).unwrap_or("—".into())),
        "Направление: ESM/ESP → JSON".into(),
        format!("Файл: {kind} • {} • {} объектов • кодировка: {enc} • {}", fmt_size(size), rs.len(), ref_note(path)),
    ])
}
