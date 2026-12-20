//! Номера объектов (FRMR/MVRF) в плагинах: оригинальные Tribunal/Bloodmoon <-> слитый Morrowind.esm (МТБ+MFR).
//! В слитом мастере номера Morrowind сохранены, а объекты Tribunal и Bloodmoon получили новые.
//! Таблица соответствия (refmap.bin) построена сверкой ячейка + ID + позиция с замороженной сборкой.
use std::collections::HashMap;
use std::sync::OnceLock;

static BIN: &[u8] = include_bytes!("refmap.bin");
pub const MW_ORIG_SIZE: u64 = 79764287;
const TB_ORIG_SIZES: [u64; 2] = [6616539, 11799703];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dir { ToMerged, ToOriginal }

#[derive(Default, Debug, Clone)]
pub struct Report {
    pub remapped: u32,
    pub removed: u32,
    pub untouched_other: u32,
    pub land: u32,
    pub note: String,
}

struct Tabs { fwd: [HashMap<u32, u32>; 2], inv: HashMap<u32, (usize, u32)> }

fn tabs() -> &'static Tabs {
    static T: OnceLock<Tabs> = OnceLock::new();
    T.get_or_init(|| {
        let rd = |p: usize| u32::from_le_bytes([BIN[p], BIN[p + 1], BIN[p + 2], BIN[p + 3]]);
        let mut p = 0;
        let mut fwd = [HashMap::new(), HashMap::new()];
        let mut inv = HashMap::new();
        for m in 0..2 {
            let n = rd(p); p += 4;
            for _ in 0..n {
                let (s, c, o) = (rd(p), rd(p + 4), rd(p + 8) as i32); p += 12;
                for k in s..s + c { let v = (k as i64 + o as i64) as u32; fwd[m].insert(k, v); inv.insert(v, (m, k)); }
            }
        }
        Tabs { fwd, inv }
    })
}

fn u32at(d: &[u8], p: usize) -> u32 { u32::from_le_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) }

struct Sub<'a> { tag: [u8; 4], body: &'a [u8] }

fn subs(body: &[u8]) -> Option<Vec<Sub<'_>>> {
    let mut v = Vec::new();
    let mut q = 0;
    while q < body.len() {
        if q + 8 > body.len() { return None; }
        let s = u32at(body, q + 4) as usize;
        if q + 8 + s > body.len() { return None; }
        v.push(Sub { tag: [body[q], body[q + 1], body[q + 2], body[q + 3]], body: &body[q + 8..q + 8 + s] });
        q += 8 + s;
    }
    Some(v)
}

fn put(out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) { out.extend_from_slice(tag); out.extend_from_slice(&(body.len() as u32).to_le_bytes()); out.extend_from_slice(body); }

fn idx_of(masters: &[String], name: &str) -> u32 { masters.iter().position(|m| m.eq_ignore_ascii_case(name)).map_or(0, |i| i as u32 + 1) }

/// `mw_size` — размер слитого Morrowind.esm на диске (для заголовка плагина); `other_sizes` — размеры Tribunal/Bloodmoon в целевой слитой сборке
pub fn convert(data: &[u8], dir: Dir, mw_size: u64, tb_sizes: [u64; 2]) -> Result<Option<(Vec<u8>, Report)>, String> {
    if data.len() < 16 || &data[0..4] != b"TES3" { return Err("не плагин Morrowind (нет заголовка TES3)".into()); }
    let mut rep = Report::default();
    let t = tabs();
    // ---- заголовок: мастера ----
    let hs = u32at(data, 4) as usize;
    if 16 + hs > data.len() { return Err("повреждён заголовок TES3".into()); }
    let hsubs = subs(&data[16..16 + hs]).ok_or("повреждены подзаписи заголовка")?;
    let mut masters: Vec<String> = Vec::new();
    let mut msizes: Vec<u64> = Vec::new();
    let mut i = 0;
    while i < hsubs.len() {
        if &hsubs[i].tag == b"MAST" {
            masters.push(String::from_utf8_lossy(hsubs[i].body.split(|&b| b == 0).next().unwrap_or(&[])).to_string());
            let sz = if i + 1 < hsubs.len() && &hsubs[i + 1].tag == b"DATA" && hsubs[i + 1].body.len() == 8 { u64::from_le_bytes(hsubs[i + 1].body.try_into().unwrap()) } else { 0 };
            msizes.push(sz);
        }
        i += 1;
    }
    let mw = idx_of(&masters, "Morrowind.esm");
    if mw == 0 { rep.note = "в мастерах нет Morrowind.esm — пропущен".into(); return Ok(None); }
    let mut tr = idx_of(&masters, "Tribunal.esm");
    let mut bm = idx_of(&masters, "Bloodmoon.esm");
    let mut added: Vec<(&str, u64)> = Vec::new();
    // ---- какие мастера понадобятся при обратном переводе: заранее смотрим, есть ли что переводить ----
    let mut need = [false, false];
    let mut p = 16 + hs;
    let mut recs: Vec<(Vec<u8>, bool)> = Vec::new(); // (запись целиком, изменена)
    let mut next_master = masters.len() as u32 + 1;
    // при обратном переводе новые мастера дописываются в конец списка: номера считаем сразу
    if dir == Dir::ToOriginal {
        // предварительный проход: нужны ли Tribunal/Bloodmoon
        let mut q = p;
        while q + 16 <= data.len() {
            let sz = u32at(data, q + 4) as usize;
            if q + 16 + sz > data.len() { return Err("обрыв файла".into()); }
            if &data[q..q + 4] == b"CELL" {
                if let Some(ss) = subs(&data[q + 16..q + 16 + sz]) {
                    for s in ss { if (&s.tag == b"FRMR" || &s.tag == b"MVRF") && s.body.len() >= 4 { let v = u32at(s.body, 0); if v >> 24 == mw { if let Some(&(m, _)) = t.inv.get(&(v & 0xFFFFFF)) { need[m] = true; } } } }
                }
            }
            q += 16 + sz;
        }
        if need[0] && tr == 0 { tr = next_master; next_master += 1; added.push(("Tribunal.esm", TB_ORIG_SIZES[0])); }
        if need[1] && bm == 0 { bm = next_master; added.push(("Bloodmoon.esm", TB_ORIG_SIZES[1])); }
    }
    while p + 16 <= data.len() {
        let sz = u32at(data, p + 4) as usize;
        if p + 16 + sz > data.len() { return Err("обрыв файла".into()); }
        let tag = &data[p..p + 4];
        let rec = &data[p..p + 16 + sz];
        if tag == b"LAND" { rep.land += 1; }
        if tag != b"CELL" { recs.push((rec.to_vec(), false)); p += 16 + sz; continue; }
        let ss = subs(&rec[16..]).ok_or("повреждена запись CELL")?;
        // блоки: шапка ячейки, затем блоки MVRF.../FRMR...
        let mut nb = Vec::new();
        let mut changed = false;
        let mut cur_drop = false;
        let mut dropped_frmr = 0u32;
        let mut seen_ref = false;
        let mut nam0: Option<usize> = None;
        for s in ss.iter() {
            if &s.tag == b"FRMR" || &s.tag == b"MVRF" {
                seen_ref = true;
                cur_drop = false;
                let v = if s.body.len() >= 4 { u32at(s.body, 0) } else { 0 };
                let hi = v >> 24; let n = v & 0xFFFFFF;
                let mut nv = v;
                match dir {
                    Dir::ToMerged => {
                        let m = if hi != 0 && hi == tr { Some(0) } else if hi != 0 && hi == bm { Some(1) } else { None };
                        if let Some(m) = m {
                            match t.fwd[m].get(&n) { Some(&x) => { nv = (mw << 24) | x; if &s.tag == b"FRMR" { rep.remapped += 1; } } None => { cur_drop = true; if &s.tag == b"FRMR" { rep.removed += 1; dropped_frmr += 1; } } }
                        } else if hi != 0 && hi != mw { rep.untouched_other += (&s.tag == b"FRMR") as u32; }
                    }
                    Dir::ToOriginal => {
                        if hi == mw { if let Some(&(m, x)) = t.inv.get(&n) { nv = ((if m == 0 { tr } else { bm }) << 24) | x; if &s.tag == b"FRMR" { rep.remapped += 1; } } }
                        else if hi != 0 { rep.untouched_other += (&s.tag == b"FRMR") as u32; }
                    }
                }
                if nv != v { changed = true; }
                if cur_drop { changed = true; continue; }
                put(&mut nb, &s.tag, &nv.to_le_bytes());
                continue;
            }
            // NAM0 принадлежит ячейке, а не отброшенной ссылке перед ней: без неё временные ссылки стали бы постоянными
            if &s.tag == b"NAM0" { cur_drop = false; }
            if seen_ref && cur_drop { continue; }
            if &s.tag == b"NAM0" && !seen_ref && s.body.len() == 4 { nam0 = Some(nb.len() + 8); }
            put(&mut nb, &s.tag, s.body);
        }
        if let (Some(at), true) = (nam0, dropped_frmr > 0) { let c = u32at(&nb, at).saturating_sub(dropped_frmr); nb[at..at + 4].copy_from_slice(&c.to_le_bytes()); }
        if changed {
            let mut r = Vec::with_capacity(16 + nb.len());
            r.extend_from_slice(&rec[0..4]); r.extend_from_slice(&(nb.len() as u32).to_le_bytes()); r.extend_from_slice(&rec[8..16]); r.extend_from_slice(&nb);
            recs.push((r, true));
        } else { recs.push((rec.to_vec(), false)); }
        p += 16 + sz;
    }
    // ---- заголовок TES3 ----
    let new_mw_size = if dir == Dir::ToMerged { mw_size } else { MW_ORIG_SIZE };
    let mut hb = Vec::new();
    let mut mi = 0usize;
    let mut last_master_end = None;
    let mut k = 0;
    while k < hsubs.len() {
        let s = &hsubs[k];
        if &s.tag == b"MAST" {
            put(&mut hb, &s.tag, s.body);
            if k + 1 < hsubs.len() && &hsubs[k + 1].tag == b"DATA" && hsubs[k + 1].body.len() == 8 {
                let slot = mi as u32 + 1;
                let tb = if slot == tr { Some(0) } else if slot == bm { Some(1) } else { None };
                let target = if slot == mw { new_mw_size } else if let Some(index) = tb {
                    if dir == Dir::ToOriginal { TB_ORIG_SIZES[index] } else { tb_sizes[index] }
                } else { 0 };
                let sz = if target != 0 { target } else { msizes[mi] };
                put(&mut hb, b"DATA", &sz.to_le_bytes()); k += 1;
            }
            mi += 1; last_master_end = Some(hb.len());
        } else { put(&mut hb, &s.tag, s.body); }
        k += 1;
    }
    if !added.is_empty() {
        let mut add = Vec::new();
        for (n, sz) in &added { let mut nm = n.as_bytes().to_vec(); nm.push(0); put(&mut add, b"MAST", &nm); put(&mut add, b"DATA", &sz.to_le_bytes()); }
        let at = last_master_end.unwrap_or(hb.len());
        hb.splice(at..at, add);
    }
    let any = recs.iter().any(|r| r.1);
    let hdr_changed = hb != data[16..16 + hs];
    if !any && !hdr_changed { return Ok(None); }
    if !any && rep.remapped == 0 && rep.removed == 0 { return Ok(None); }
    let mut o = Vec::with_capacity(data.len() + 64);
    o.extend_from_slice(&data[0..4]); o.extend_from_slice(&(hb.len() as u32).to_le_bytes()); o.extend_from_slice(&data[8..16]); o.extend_from_slice(&hb);
    for (r, _) in recs { o.extend_from_slice(&r); }
    Ok(Some((o, rep)))
}

/// Файл на месте: резервная копия .bak, дата изменения сохраняется (порядок загрузки по дате не сбивается). Ok(None) — менять нечего.
pub fn convert_file(path: &std::path::Path, dir: Dir, mw_size: u64, tb_sizes: [u64; 2]) -> Result<Option<Report>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let Some((out, rep)) = convert(&data, dir, mw_size, tb_sizes)? else { return Ok(None) };
    let bak = path.with_extension(format!("{}.bak", path.extension().and_then(|e| e.to_str()).unwrap_or("")));
    mfrcs::fileio::backup(path, &bak).map_err(|e| format!("копия .bak: {e}"))?;
    mfrcs::fileio::atomic_write(path, &out, mtime).map_err(|e| e.to_string())?;
    Ok(Some(rep))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sub(tag: &[u8; 4], b: &[u8]) -> Vec<u8> { let mut o = Vec::new(); put(&mut o, tag, b); o }
    fn rec(tag: &[u8; 4], body: &[u8]) -> Vec<u8> { let mut o = tag.to_vec(); o.extend((body.len() as u32).to_le_bytes()); o.extend([0u8; 8]); o.extend(body); o }
    fn plugin(masters: &[&str], cell: &[u8]) -> Vec<u8> {
        let mut h = sub(b"HEDR", &[0u8; 300]);
        for m in masters { let mut n = m.as_bytes().to_vec(); n.push(0); h.extend(sub(b"MAST", &n)); h.extend(sub(b"DATA", &1234u64.to_le_bytes())); }
        let mut d = rec(b"TES3", &h); d.extend(rec(b"CELL", cell)); d
    }
    #[test]
    fn roundtrip() {
        let t = tabs();
        let (&a, &b) = t.fwd[0].iter().next().unwrap();
        let mut cell = sub(b"NAME", b"x\0"); cell.extend(sub(b"NAM0", &2u32.to_le_bytes()));
        cell.extend(sub(b"FRMR", &((2u32 << 24) | a).to_le_bytes())); cell.extend(sub(b"NAME", b"id\0"));
        cell.extend(sub(b"FRMR", &((2u32 << 24) | 0xFFFFF0).to_le_bytes())); cell.extend(sub(b"NAME", b"gone\0"));
        let d = plugin(&["Morrowind.esm", "Tribunal.esm"], &cell);
        let (o, r) = convert(&d, Dir::ToMerged, 999, [0, 0]).unwrap().unwrap();
        assert_eq!((r.remapped, r.removed), (1, 1));
        let ss = subs(&o[16 + u32at(&o, 4) as usize + 16..]).unwrap();
        assert_eq!(u32at(ss[2].body, 0), (1 << 24) | b);
        assert_eq!(u32at(ss[1].body, 0), 1);
        let (o2, r2) = convert(&o, Dir::ToOriginal, 0, [5, 6]).unwrap().unwrap();
        assert_eq!(r2.remapped, 1);
        let ss = subs(&o2[16 + u32at(&o2, 4) as usize + 16..]).unwrap();
        assert_eq!(u32at(ss[2].body, 0), (2 << 24) | a);
        let header = subs(&o2[16..16 + u32at(&o2, 4) as usize]).unwrap();
        assert_eq!(u64::from_le_bytes(header[4].body.try_into().unwrap()), TB_ORIG_SIZES[0]);
        assert!(convert(&o, Dir::ToMerged, 999, [0, 0]).unwrap().is_none());
    }

    #[test]
    #[ignore = "requires installed merged and original masters"]
    fn audit_current_mtb_roundtrip() {
        use std::{fs, path::PathBuf};
        fn ids(data: &[u8]) -> HashMap<u32, Vec<u8>> {
            let mut refs = HashMap::new();
            let mut p = 0;
            while p + 16 <= data.len() {
                let end = p + 16 + u32at(data, p + 4) as usize;
                if &data[p..p+4] == b"CELL" {
                    let mut key = None;
                    for s in subs(&data[p+16..end]).unwrap() {
                        if &s.tag == b"FRMR" {
                            let n = u32at(s.body, 0);
                            key = (n >> 24 == 0).then_some(n);
                        } else if &s.tag == b"NAME" {
                            if let Some(n) = key.take() {
                                refs.insert(n, s.body.to_ascii_lowercase());
                            }
                        }
                    }
                }
                p = end;
            }
            refs
        }

        let workspace = PathBuf::from(std::env::var_os("MFRCS_TEST_GAME").unwrap());
        let originals = workspace.join("Manual/docs/original_tes3_mtb/Data Files");
        let data_files = workspace.join("Data Files");
        let merged_master = data_files.join("Morrowind.esm");
        let merged = ids(&fs::read(&merged_master).unwrap());
        let edit = fs::read(data_files.join("EDIT_Morrowind.esp")).unwrap();
        let mw = fs::metadata(&merged_master).unwrap().len();
        let installed_tb = ["Tribunal.esm", "Bloodmoon.esm"].map(|n| fs::metadata(data_files.join(n)).unwrap().len());
        assert_eq!(fs::metadata(originals.join("Morrowind.esm")).unwrap().len(), MW_ORIG_SIZE);
        for dir in [Dir::ToMerged, Dir::ToOriginal] {
            assert!(convert(&edit, dir, mw, installed_tb).unwrap().is_none());
        }
        eprintln!("EDIT_Morrowind.esp: no masters, both directions leave it untouched");
        let mut cell = sub(b"NAME", b"test\0");
        for (ix, name) in ["Tribunal.esm", "Bloodmoon.esm"].into_iter().enumerate() {
            let path = originals.join(name);
            assert_eq!(fs::metadata(&path).unwrap().len(), TB_ORIG_SIZES[ix]);
            let original = ids(&fs::read(&path).unwrap());
            let mut matches: Vec<_> = tabs().fwd[ix].iter().filter(|(a,b)| {
                match (original.get(a), merged.get(b)) {
                    (Some(a), Some(b)) => a == b,
                    _ => false,
                }
            }).collect();
            matches.sort_unstable();
            eprintln!("{name}: matching object IDs {}/{}; installed stub {} bytes",
                matches.len(), tabs().fwd[ix].len(), installed_tb[ix]);
            assert!(matches.len() > tabs().fwd[ix].len() * 95 / 100);
            for (index, _) in matches.into_iter().step_by(500) {
                cell.extend(sub(b"FRMR", &(((ix as u32 + 2) << 24) | index).to_le_bytes()));
                cell.extend(sub(b"NAME", &original[index]));
            }
        }
        let probe = plugin(&["Morrowind.esm", "Tribunal.esm", "Bloodmoon.esm"], &cell);
        let (out, fwd) = convert(&probe, Dir::ToMerged, mw, installed_tb).unwrap().unwrap();
        let (restored, rev) = convert(&out, Dir::ToOriginal, mw, installed_tb).unwrap().unwrap();
        assert_eq!(fwd.remapped, rev.remapped);
        assert_eq!(fwd.removed, 0);
        let body = |bytes: &[u8]| 16 + u32at(bytes, 4) as usize;
        assert_eq!(&restored[body(&restored)..], &probe[body(&probe)..]);
        let header = subs(&restored[16..body(&restored)]).unwrap();
        for (i, n) in [MW_ORIG_SIZE, TB_ORIG_SIZES[0], TB_ORIG_SIZES[1]].into_iter().enumerate() {
            assert_eq!(u64::from_le_bytes(header[2 + i*2].body.try_into().unwrap()), n);
        }
        eprintln!("Round trip: {} references restored with correct original master sizes", rev.remapped);
    }
}
