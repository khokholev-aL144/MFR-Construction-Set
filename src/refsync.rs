//! Перенос номеров объектов (реф-индексов, FRMR) из старой версии плагина в новую.
//! Сейв помнит объекты плагина по номеру. Если автор пересохранил новую версию в старом CS и номера сбились,
//! сейв со старой версии ломается. Здесь объекты новой версии сверяются со старой (ячейка + ID + позиция),
//! совпавшие получают старые номера, новый контент - номера выше всех старых (старые номера не переиспользуются).
//! Меняются только 4 байта номеров (FRMR / MVRF своих объектов) и значение MWSE_MAX_REF_INDEX: размер и порядок записей те же.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// максимальный сдвиг объекта (единиц игры), при котором он считается тем же объектом
pub const MOVE_TOL: f32 = 256.0;
/// доля совпавших объектов, ниже которой файлы считаются разными плагинами
pub const SAME_MIN: f64 = 0.3;
pub const REF_LIMIT: u32 = 0x3F_FFFF;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum CellKey { Int(Vec<u8>), Ext(i32, i32) }

struct Ref { cell: CellKey, id: Vec<u8>, pos: Option<[f32; 3]>, num: u32, at: usize, end: usize }

struct Scan {
    refs: Vec<Ref>,
    cells: Vec<std::ops::Range<usize>>,
    masters: Vec<Vec<u8>>,
    master_refs: u32,
    mvrf: Vec<(usize, u32)>,
    glob: Option<(usize, f32)>,
    author: String,
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Stats {
    pub old_refs: usize,
    pub new_refs: usize,
    pub old_max: u32,
    pub old_glob: Option<u32>,
    /// совпали на месте (ячейка, ID, позиция)
    pub exact: usize,
    /// совпали со сдвигом (та же ячейка и ID, сдвинут не дальше MOVE_TOL)
    pub moved: usize,
    pub manual: usize,
    pub numbering_only: bool,
    /// из совпавших номер уже был правильный
    pub same: usize,
    /// новому контенту присвоены номера first..=last
    pub added: usize,
    /// из нового контента номер уже был подходящий (выше всех старых) и не менялся
    pub added_kept: usize,
    pub first: u32,
    pub last: u32,
    /// есть в старой версии, нет в новой
    pub gone: usize,
    pub master_refs: u32,
    pub mvrf: usize,
    /// MWSE_MAX_REF_INDEX новой версии: было -> стало (None - глобала нет в новой версии)
    pub glob: Option<(f32, u32)>,
    pub old_author: String,
    pub new_author: String,
}
impl Stats {
    /// сколько номеров меняется
    pub fn changed(&self) -> usize { self.exact + self.moved - self.same + self.added - self.added_kept }
}

pub struct Plan { pub out: Vec<u8>, pub st: Stats, pub changed: bool }

fn u32at(d: &[u8], p: usize) -> u32 { u32::from_le_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) }
fn f32at(d: &[u8], p: usize) -> f32 { f32::from_le_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) }
fn zstr(b: &[u8]) -> &[u8] { b.split(|&c| c == 0).next().unwrap_or(&[]) }

/// подзаписи тела записи: (тег, смещение тела в файле, длина)
fn subs(data: &[u8], from: usize, to: usize) -> Result<Vec<([u8; 4], usize, usize)>, String> {
    let mut v = Vec::new();
    let mut q = from;
    while q < to {
        if q + 8 > to { return Err(format!("повреждена подзапись по смещению {q}")); }
        let s = u32at(data, q + 4) as usize;
        if q + 8 + s > to { return Err(format!("повреждена подзапись по смещению {q}")); }
        v.push(([data[q], data[q + 1], data[q + 2], data[q + 3]], q + 8, s));
        q += 8 + s;
    }
    Ok(v)
}

fn scan(data: &[u8]) -> Result<Scan, String> {
    if data.len() < 16 || &data[0..4] != b"TES3" { return Err("не плагин Morrowind (нет заголовка TES3)".into()); }
    let mut sc = Scan { refs: vec![], cells: vec![], masters: vec![], master_refs: 0, mvrf: vec![], glob: None, author: String::new() };
    let hs = u32at(data, 4) as usize;
    if 16 + hs > data.len() { return Err("повреждён заголовок TES3".into()); }
    for (tag, at, len) in subs(data, 16, 16 + hs)? {
        if &tag == b"HEDR" && len >= 300 { sc.author = String::from_utf8_lossy(zstr(&data[at + 8..at + 40])).trim().to_string(); }
        if &tag == b"MAST" { sc.masters.push(zstr(&data[at..at + len]).to_ascii_lowercase()); }
    }
    if !subs(data, 16, 16 + hs)?.iter().any(|(t, _, l)| t == b"HEDR" && *l == 300) { return Err("повреждён HEDR".into()); }
    let mut p = 16 + hs;
    while p + 16 <= data.len() {
        let sz = u32at(data, p + 4) as usize;
        if p + 16 + sz > data.len() { return Err("обрыв файла".into()); }
        let tag = &data[p..p + 4];
        if tag == b"GLOB" {
            let ss = subs(data, p + 16, p + 16 + sz)?;
            let is_mx = ss.iter().any(|(t, a, l)| t == b"NAME" && zstr(&data[*a..*a + *l]).eq_ignore_ascii_case(b"MWSE_MAX_REF_INDEX"));
            if is_mx {
                if sc.glob.is_some() { return Err("повторный MWSE_MAX_REF_INDEX".into()); }
                if !ss.iter().any(|(t, a, l)| t == b"FNAM" && *l == 1 && data[*a] == b'l') { return Err("MWSE_MAX_REF_INDEX должен иметь тип Long".into()); }
                let (_, a, _) = ss.iter().find(|(t, _, l)| t == b"FLTV" && *l == 4).ok_or("нет значения MWSE_MAX_REF_INDEX")?;
                let v = f32at(data, *a);
                if !v.is_finite() || v < 0.0 || v > REF_LIMIT as f32 || v.fract() != 0.0 { return Err("недопустимое значение MWSE_MAX_REF_INDEX".into()); }
                sc.glob = Some((*a, v));
            }
        } else if tag == b"CELL" {
            sc.cells.push(p..p + 16 + sz);
            let ss = subs(data, p + 16, p + 16 + sz)?;
            let mut name: &[u8] = &[];
            let mut grid = None;
            let mut interior = false;
            let mut i = 0;
            // шапка ячейки: до первого FRMR / MVRF
            while i < ss.len() && &ss[i].0 != b"FRMR" && &ss[i].0 != b"MVRF" {
                let (t, a, l) = ss[i];
                if &t == b"NAME" { name = zstr(&data[a..a + l]); }
                if &t == b"DATA" && l >= 12 { interior = u32at(data, a) & 1 != 0; grid = Some((u32at(data, a + 4) as i32, u32at(data, a + 8) as i32)); }
                i += 1;
            }
            let cell = match (interior, grid) { (false, Some((x, y))) => CellKey::Ext(x, y), _ => CellKey::Int(name.to_ascii_lowercase()) };
            let mut cur: Option<Ref> = None;
            let flush = |r: Option<Ref>, end, sc: &mut Scan| {
                if let Some(mut r) = r { r.end = end; sc.refs.push(r); }
            };
            while i < ss.len() {
                let (t, a, l) = ss[i];
                if &t == b"NAM0" {
                    flush(cur.take(), a - 8, &mut sc);
                } else if &t == b"MVRF" || &t == b"FRMR" {
                    flush(cur.take(), a - 8, &mut sc);
                    if l != 4 { return Err("повреждён FRMR/MVRF".into()); }
                    let v = u32at(data, a);
                    if v >> 24 == 0 && v > REF_LIMIT { return Err(format!("номер объекта {v} выше предела {REF_LIMIT}")); }
                    if &t == b"MVRF" { if v >> 24 == 0 { sc.mvrf.push((a, v)); } }
                    else if v >> 24 == 0 { cur = Some(Ref { cell: cell.clone(), id: vec![], pos: None, num: v, at: a, end: 0 }); }
                    else { sc.master_refs += 1; }
                } else if let Some(r) = cur.as_mut() {
                    if &t == b"NAME" && r.id.is_empty() { r.id = zstr(&data[a..a + l]).to_ascii_lowercase(); }
                    if &t == b"DATA" && l >= 12 { r.pos = Some([f32at(data, a), f32at(data, a + 4), f32at(data, a + 8)]); }
                }
                i += 1;
            }
            flush(cur.take(), p + 16 + sz, &mut sc);
        }
        p += 16 + sz;
    }
    if p != data.len() { return Err("обрыв заголовка записи".into()); }
    let mut nums = std::collections::HashSet::new();
    for r in &sc.refs {
        if !nums.insert(r.num) { return Err(format!("повторный номер своего объекта {}", r.num)); }
        if r.pos.is_some_and(|pos| pos.iter().any(|p| !p.is_finite())) { return Err("неконечная позиция объекта".into()); }
    }
    Ok(sc)
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 { (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2) }

fn bin(pos: [f32; 3]) -> [i64; 3] {
    pos.map(|axis| (axis / MOVE_TOL).floor() as i64)
}

/// Compare CELL records in file order, skipping only their own FRMR/MVRF values.
/// Check MVRF separately so its old and new numbers must follow the same mapping.
fn numbering_only(old: &[u8], so: &Scan, new: &[u8], sn: &Scan) -> bool {
    if so.masters != sn.masters || so.cells.len() != sn.cells.len() || so.refs.len() != sn.refs.len()
        || so.mvrf.len() != sn.mvrf.len()
    {
        return false;
    }
    let numbers: HashMap<_, _> = sn.refs.iter().zip(&so.refs).map(|(n, o)| (n.num, o.num)).collect();
    if !so.mvrf.iter().zip(&sn.mvrf).all(|(&(_, old_num), &(_, new_num))| {
        numbers.get(&new_num).copied().unwrap_or(new_num) == old_num
    }) {
        return false;
    }
    let fields = |scan: &Scan| {
        let mut positions: Vec<_> = scan.refs.iter().map(|r| r.at)
            .chain(scan.mvrf.iter().map(|&(at, _)| at)).collect();
        positions.sort_unstable();
        positions
    };
    let (old_fields, new_fields) = (fields(so), fields(sn));
    let (mut a, mut b) = (old_fields.into_iter().peekable(), new_fields.into_iter().peekable());
    for (oc, nc) in so.cells.iter().zip(&sn.cells) {
        if oc.len() != nc.len() { return false; }
        let (mut from_old, mut from_new) = (oc.start, nc.start);
        loop {
            let oa = a.next_if(|at| *at < oc.end);
            let na = b.next_if(|at| *at < nc.end);
            match (oa, na) {
                (Some(x), Some(y)) if old[from_old..x] == new[from_new..y] => {
                    (from_old, from_new) = (x + 4, y + 4);
                }
                (None, None) if old[from_old..oc.end] == new[from_new..nc.end] => break,
                _ => return false,
            }
        }
    }
    true
}

fn numbering_matches(old: &[u8], so: &Scan, sn: &Scan) -> Vec<Option<usize>> {
    // If all old numbers still identify the same raw records, their order among
    // indistinguishable instances need not be restored.
    if so.mvrf.iter().zip(&sn.mvrf).all(|(a, b)| a.1 == b.1) {
        let old_numbers: HashMap<_, _> = so.refs.iter().enumerate().map(|(i, r)| (r.num, i)).collect();
        let unchanged: Option<Vec<_>> = so.refs.iter().zip(&sn.refs).map(|(ordered, new)| {
            let &i = old_numbers.get(&new.num)?;
            let same = &so.refs[i];
            (ordered.cell == same.cell && old[ordered.at + 4..ordered.end] == old[same.at + 4..same.end])
                .then_some(Some(i))
        }).collect();
        if let Some(matches) = unchanged { return matches; }
    }
    (0..sn.refs.len()).map(Some).collect()
}

/// New FRMR -> selected old FRMR, or None for a confirmed new object.
pub type Decisions = HashMap<u32, Option<u32>>;

#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceInfo {
    pub number: u32,
    pub id: String,
    pub cell: String,
    pub pos: Option<[f32; 3]>,
}

impl From<&Ref> for ReferenceInfo {
    fn from(reference: &Ref) -> Self {
        let decode = |bytes: &[u8]| encoding_rs::WINDOWS_1251.decode(bytes).0.into_owned();
        Self {
            number: reference.num,
            id: decode(&reference.id),
            cell: match &reference.cell {
                CellKey::Int(name) => decode(name),
                CellKey::Ext(x, y) => format!("({x}, {y})"),
            },
            pos: reference.pos,
        }
    }
}

pub struct Conflict {
    pub reference: ReferenceInfo,
    pub candidates: Arc<[Arc<ReferenceInfo>]>,
}

pub enum Review {
    Ready(Plan),
    Conflicts(Vec<Conflict>),
}

enum Pairing {
    Matched(Vec<Option<usize>>),
    Conflicts(Vec<Conflict>),
}

fn parse_mapping(text: &str) -> Result<Decisions, String> {
    let mut decisions = HashMap::new();
    let mut old_numbers = HashSet::new();
    for (line_no, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        let error = || {
            let line = line_no + 1;
            if crate::is_ru() { format!("Строка {line}: укажи один раз «новый_номер = старый_номер» или «новый_номер = new».") }
            else { format!("Line {line}: use each number once as 'new_number = old_number' or 'new_number = new'.") }
        };
        let number = |s: &str| s.trim().parse::<u32>().ok().filter(|&n| n <= REF_LIMIT);
        let (new, old) = line.split_once('=').ok_or_else(error)?;
        let new = number(new).ok_or_else(error)?;
        let old = if old.trim().eq_ignore_ascii_case("new") { None } else { Some(number(old).ok_or_else(error)?) };
        if decisions.insert(new, old).is_some() || old.is_some_and(|n| !old_numbers.insert(n)) {
            return Err(error());
        }
    }
    Ok(decisions)
}

/// Accept only isolated pairs in the graph of plausible moves. A distance
/// advantage or a reused FRMR is not evidence that the other candidate disappeared.
fn unique_pairs(old: &[Ref], new: &[Ref], old_bytes: &[u8], new_bytes: &[u8], decisions: &Decisions) -> Result<Pairing, String> {
    let old_numbers: HashMap<_, _> = old.iter().enumerate().map(|(i, r)| (r.num, i)).collect();
    let mut matches = vec![None; new.len()];
    let mut claimed = vec![false; old.len()];
    if !decisions.is_empty() {
        let mut found = 0;
        for (j, r) in new.iter().enumerate() {
            let Some(decision) = decisions.get(&r.num) else { continue; };
            found += 1;
            if let Some(number) = decision {
                let Some(&i) = old_numbers.get(number) else {
                    return Err(if crate::is_ru() { format!("В старом файле нет собственного FRMR {number}.") } else { format!("The old file has no own FRMR {number}.") });
                };
                if std::mem::replace(&mut claimed[i], true) {
                    return Err(format!("FRMR {number} is assigned more than once."));
                }
                matches[j] = Some(i);
            }
        }
        if found != decisions.len() {
            return Err(if crate::is_ru() { "В таблице есть номера, отсутствующие среди собственных FRMR новой версии.".into() }
                else { "The mapping contains numbers that are not own FRMRs in the new file.".into() });
        }
    }
    let mut groups: BTreeMap<_, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (i, r) in old.iter().enumerate() {
        if !claimed[i] { groups.entry((&r.cell, r.id.as_slice())).or_default().0.push(i); }
    }
    for (j, r) in new.iter().enumerate() {
        if !decisions.contains_key(&r.num) { groups.entry((&r.cell, r.id.as_slice())).or_default().1.push(j); }
    }
    let mut conflicts = Vec::new();
    let mut missing_old: HashMap<&[u8], Vec<usize>> = HashMap::new();
    let mut missing_new: HashMap<&[u8], Vec<usize>> = HashMap::new();
    let mut labels = vec![None; old.len()];
    let mut choices = |indices: &[usize]| -> Arc<[Arc<ReferenceInfo>]> {
        indices.iter().map(|&i| {
            Arc::clone(labels[i].get_or_insert_with(|| Arc::new(ReferenceInfo::from(&old[i]))))
        }).collect()
    };
    for ((_, id), (old_group, new_group)) in groups {
        // Preserve already stable numbers for an entire unchanged group.
        if old_group.len() == new_group.len() && new_group.iter().all(|&j| {
            let r = &new[j];
            old_numbers.get(&r.num).is_some_and(|&i| {
                let o = &old[i];
                !claimed[i] && o.cell == r.cell && o.id == r.id && o.pos == r.pos
            })
        }) {
            for &j in &new_group {
                let i = old_numbers[&new[j].num];
                matches[j] = Some(i);
                claimed[i] = true;
            }
            continue;
        }

        // A complete one-to-one match of raw reference contents is stronger
        // evidence than the distance to neighboring objects of the same type.
        if old_group.len() == new_group.len() && old_group.len() > 1 {
            let by_data: HashMap<_, _> = old_group.iter().map(|&i| {
                (&old_bytes[old[i].at + 4..old[i].end], i)
            }).collect();
            if by_data.len() == old_group.len() {
                let mut remaining = by_data;
                let exact: Option<Vec<_>> = new_group.iter().map(|&j| {
                    remaining.remove(&new_bytes[new[j].at + 4..new[j].end]).map(|i| (j, i))
                }).collect();
                if let Some(exact) = exact {
                    for (j, i) in exact {
                        matches[j] = Some(i);
                        claimed[i] = true;
                    }
                    continue;
                }
            }
        }

        let mut disputed = HashSet::new();
        if !old_group.is_empty() && !new_group.is_empty() {
            if let Some(edges) = nearby_pairs(old, new, &old_group, &new_group) {
                let mut degree = HashMap::new();
                for edges in &edges {
                    for &i in edges { *degree.entry(i).or_insert(0usize) += 1; }
                }
                for (&j, edges) in new_group.iter().zip(edges) {
                    match edges.as_slice() {
                        [i] if degree[i] == 1 => {
                            matches[j] = Some(*i);
                            claimed[*i] = true;
                        }
                        [] => {}
                        _ => {
                            disputed.insert(j);
                            conflicts.push(Conflict { reference: (&new[j]).into(), candidates: choices(&edges) });
                        }
                    }
                }
            } else {
                let candidates = choices(&old_group);
                for &j in &new_group {
                    disputed.insert(j);
                    conflicts.push(Conflict { reference: (&new[j]).into(), candidates: Arc::clone(&candidates) });
                }
            }
        }
        for i in old_group {
            if !claimed[i] { missing_old.entry(id).or_default().push(i); }
        }
        for j in new_group {
            if matches[j].is_none() && !disputed.contains(&j) {
                missing_new.entry(id).or_default().push(j);
            }
        }
    }
    for (id, refs) in missing_new {
        if let Some(candidates) = missing_old.get(id) {
            let candidates = choices(candidates);
            for j in refs {
                conflicts.push(Conflict { reference: (&new[j]).into(), candidates: Arc::clone(&candidates) });
            }
        } else {
            for j in refs {
                if new[j].id.is_empty() || new[j].pos.is_none() {
                    conflicts.push(Conflict { reference: (&new[j]).into(), candidates: Arc::from([]) });
                }
            }
        }
    }
    if conflicts.is_empty() {
        Ok(Pairing::Matched(matches))
    } else {
        conflicts.sort_unstable_by(|a, b| {
            (&a.reference.cell, &a.reference.id, a.reference.number)
                .cmp(&(&b.reference.cell, &b.reference.id, b.reference.number))
        });
        Ok(Pairing::Conflicts(conflicts))
    }
}

fn nearby_pairs(old: &[Ref], new: &[Ref], old_group: &[usize], new_group: &[usize]) -> Option<Vec<Vec<usize>>> {
    if old[old_group[0]].id.is_empty() || old_group.iter().any(|&i| old[i].pos.is_none())
        || new_group.iter().any(|&j| new[j].pos.is_none())
    {
        return None;
    }
    if old_group.len() == 1 && new_group.len() == 1 {
        let (i, j) = (old_group[0], new_group[0]);
        let edge = (dist2(old[i].pos.unwrap(), new[j].pos.unwrap()) <= MOVE_TOL * MOVE_TOL)
            .then_some(i).into_iter().collect();
        return Some(vec![edge]);
    }
    let mut bins: HashMap<_, Vec<usize>> = HashMap::new();
    for &i in old_group { bins.entry(bin(old[i].pos.unwrap())).or_default().push(i); }
    let mut comparisons = 0;
    let mut result = Vec::with_capacity(new_group.len());
    for &j in new_group {
        let pos = new[j].pos.unwrap();
        let [x, y, z] = bin(pos);
        let mut edges = Vec::new();
        for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
            let key = [x.saturating_add(dx), y.saturating_add(dy), z.saturating_add(dz)];
            for &i in bins.get(&key).into_iter().flatten() {
                comparisons += 1;
                if comparisons > 4_000_000 { return None; }
                if dist2(old[i].pos.unwrap(), pos) <= MOVE_TOL * MOVE_TOL { edges.push(i); }
            }
        } } }
        edges.sort_unstable_by_key(|&i| old[i].num);
        edges.dedup();
        result.push(edges);
    }
    Some(result)
}

/// сверка двух версий; out - новая версия с исправленными номерами
pub fn plan(old: &[u8], new: &[u8]) -> Result<Plan, String> {
    plan_with_mapping(old, new, "")
}

pub fn plan_with_mapping(old: &[u8], new: &[u8], mapping: &str) -> Result<Plan, String> {
    let decisions = parse_mapping(mapping)?;
    match review(old, new, &decisions)? {
        Review::Ready(plan) => Ok(plan),
        Review::Conflicts(conflicts) => {
            let examples = conflicts.iter().take(5).map(|c| {
                format!("{} / {} (FRMR {})", c.reference.cell, c.reference.id, c.reference.number)
            }).collect::<Vec<_>>().join(", ");
            Err(if crate::is_ru() {
                format!("Неоднозначное сопоставление FRMR. Спорных объектов: {}. Примеры: {examples}.", conflicts.len())
            } else {
                format!("Ambiguous FRMR matching. Disputed references: {}. Examples: {examples}.", conflicts.len())
            })
        }
    }
}

pub fn review(old: &[u8], new: &[u8], decisions: &Decisions) -> Result<Review, String> {
    let so = scan(old).map_err(|e| format!("старая версия: {e}"))?;
    let sn = scan(new).map_err(|e| format!("новая версия: {e}"))?;
    let mut st = Stats { old_refs: so.refs.len(), new_refs: sn.refs.len(), master_refs: sn.master_refs, old_author: so.author.clone(), new_author: sn.author.clone(), ..Default::default() };
    if so.refs.is_empty() { return Err("в старой версии нет своих объектов в ячейках: переносить нечего".into()); }
    if sn.refs.is_empty() { return Err("в новой версии нет своих объектов в ячейках: переносить нечего".into()); }
    st.old_max = so.refs.iter().map(|r| r.num).max().unwrap_or(0).max(so.mvrf.iter().map(|m| m.1).max().unwrap_or(0));
    st.old_glob = so.glob.map(|g| g.1.max(0.0) as u32);
    st.manual = decisions.len();
    st.numbering_only = decisions.is_empty() && numbering_only(old, &so, new, &sn);
    let new_to_old = if st.numbering_only {
        numbering_matches(old, &so, &sn)
    } else {
        match unique_pairs(&so.refs, &sn.refs, old, new, decisions)? {
            Pairing::Matched(matches) => matches,
            Pairing::Conflicts(conflicts) => return Ok(Review::Conflicts(conflicts)),
        }
    };
    let mut old_used = vec![false; so.refs.len()];
    for (j, &candidate) in new_to_old.iter().enumerate() {
        if let Some(i) = candidate {
            old_used[i] = true;
            if so.refs[i].cell == sn.refs[j].cell && so.refs[i].pos == sn.refs[j].pos {
                st.exact += 1;
            } else { st.moved += 1; }
        }
    }
    let base = st.old_refs.min(st.new_refs) as f64;
    if ((st.exact + st.moved) as f64) < base * SAME_MIN {
        return Err(format!("похоже, это разные плагины: совпало только {} объектов из {} ({:.0}%, нужно не меньше {:.0}%). Номера не меняю.", st.exact + st.moved, st.old_refs.min(st.new_refs), (st.exact + st.moved) as f64 * 100.0 / base, SAME_MIN * 100.0));
    }
    st.gone = old_used.iter().filter(|u| !**u).count();
    // 4. номера: совпавшие - старый номер; новый контент - выше всех старых номеров и старого MWSE_MAX_REF_INDEX
    // (старые номера не переиспользуются: у удалённых объектов они могут остаться в сейве).
    // Если у нового объекта номер уже выше старых и ни с кем не совпадает, он остаётся как есть.
    let floor = st.old_max.max(st.old_glob.unwrap_or(0));
    let mut taken: HashSet<u32> = new_to_old.iter().flatten().map(|&i| so.refs[i].num).collect();
    let own_numbers: HashSet<_> = sn.refs.iter().map(|r| r.num).collect();
    for &(_, number) in &sn.mvrf {
        if !own_numbers.contains(&number) && !taken.insert(number) {
            return Err(if crate::is_ru() {
                format!("Самостоятельный MVRF использует номер {number}, который нужен другой записи.")
            } else {
                format!("A standalone MVRF uses number {number}, which another record needs.")
            });
        }
    }
    let mut keep = vec![false; sn.refs.len()];
    for (j, r) in sn.refs.iter().enumerate() { if new_to_old[j].is_none() && r.num > floor && taken.insert(r.num) { keep[j] = true; } }
    let reserved = floor.max(sn.glob.map(|g| g.1 as u32).unwrap_or(0))
        .max(sn.mvrf.iter().map(|m| m.1).max().unwrap_or(0));
    let mut next = reserved + 1;
    let mut out = new.to_vec();
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut new_max = 0u32;
    let (mut lo, mut hi) = (u32::MAX, 0u32);
    for (j, r) in sn.refs.iter().enumerate() {
        let nv = match new_to_old[j] {
            Some(i) => { let v = so.refs[i].num; if v == r.num { st.same += 1; } v }
            None if keep[j] => { st.added += 1; st.added_kept += 1; lo = lo.min(r.num); hi = hi.max(r.num); r.num }
            None => { while taken.contains(&next) { next += 1; } let v = next; taken.insert(v); next += 1; st.added += 1; lo = lo.min(v); hi = hi.max(v); v }
        };
        if nv > REF_LIMIT { return Err(format!("номера объектов вышли за предел {REF_LIMIT}")); }
        map.entry(r.num).or_insert(nv);
        new_max = new_max.max(nv);
        out[r.at..r.at + 4].copy_from_slice(&nv.to_le_bytes());
    }
    if st.added > 0 { st.first = lo; st.last = hi; }
    for &(at, v) in &sn.mvrf {
        if let Some(&nv) = map.get(&v) { if nv != v { out[at..at + 4].copy_from_slice(&nv.to_le_bytes()); st.mvrf += 1; } }
    }
    if let Some((at, val)) = sn.glob {
        let nv = new_max.max(reserved);
        st.glob = Some((val, nv));
        out[at..at + 4].copy_from_slice(&(nv as f32).to_le_bytes());
    }
    let changed = out != new;
    Ok(Review::Ready(Plan { out, st, changed }))
}

/// записать новую версию на место: рядом копия .bak (.bak1, ...), дата изменения файла сохраняется (порядок загрузки по дате не сбивается)
pub fn write(path: &std::path::Path, expected: &[u8], out: &[u8]) -> Result<std::path::PathBuf, String> {
    let stale = || if crate::is_ru() { "Новая версия изменилась. Проверь файлы заново." } else { "The new version changed. Check the files again." };
    if std::fs::read(path).map_err(|e| e.to_string())? != expected { return Err(stale().into()); }
    let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
    let bak = crate::fileio::backup(path, &path.with_extension(format!("{ext}.bak"))).map_err(|e| format!("копия .bak: {e}"))?;
    if std::fs::read(&bak).map_err(|e| e.to_string())? != expected
        || std::fs::read(path).map_err(|e| e.to_string())? != expected
    {
        return Err(stale().into());
    }
    crate::fileio::atomic_write(path, out, mtime).map_err(|e| e.to_string())?;
    Ok(bak)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sub(tag: &[u8; 4], b: &[u8]) -> Vec<u8> { let mut o = tag.to_vec(); o.extend((b.len() as u32).to_le_bytes()); o.extend(b); o }
    fn rec(tag: &[u8; 4], body: &[u8]) -> Vec<u8> { let mut o = tag.to_vec(); o.extend((body.len() as u32).to_le_bytes()); o.extend([0u8; 8]); o.extend(body); o }
    fn pos(x: f32, y: f32) -> Vec<u8> { let mut d = Vec::new(); for v in [x, y, 0.0, 0.0, 0.0, 0.0f32] { d.extend(v.to_le_bytes()); } d }
    fn r(num: u32, id: &str, x: f32, y: f32) -> Vec<u8> { let mut o = sub(b"FRMR", &num.to_le_bytes()); o.extend(sub(b"NAME", format!("{id}\0").as_bytes())); o.extend(sub(b"DATA", &pos(x, y))); o }
    fn cell(name: &str, refs: &[Vec<u8>]) -> Vec<u8> {
        let mut c = sub(b"NAME", format!("{name}\0").as_bytes());
        let mut d = 1u32.to_le_bytes().to_vec(); d.extend([0u8; 8]); c.extend(sub(b"DATA", &d));
        for x in refs { c.extend(x); }
        rec(b"CELL", &c)
    }
    fn plugin(cells: &[Vec<u8>], glob: Option<f32>) -> Vec<u8> {
        let mut h = Vec::new(); let mut hd = vec![0u8; 300]; hd[8..10].copy_from_slice(b"aL"); h.extend(sub(b"HEDR", &hd));
        let mut d = rec(b"TES3", &h);
        if let Some(g) = glob { let mut b = sub(b"NAME", b"MWSE_MAX_REF_INDEX\0"); b.extend(sub(b"FNAM", b"l")); b.extend(sub(b"FLTV", &g.to_le_bytes())); d.extend(rec(b"GLOB", &b)); }
        for c in cells { d.extend(c); }
        d
    }
    fn nums(d: &[u8]) -> Vec<u32> { scan(d).unwrap().refs.iter().map(|r| r.num).collect() }

    #[test]
    fn keeps_old_numbers() {
        // старая: 1..4; новая пересохранена в CS: номера сдвинулись, один объект сдвинут, один удалён, один добавлен
        let old = plugin(&[cell("A", &[r(1, "crate", 0.0, 0.0), r(2, "barrel", 10.0, 0.0), r(3, "chair", 20.0, 0.0), r(4, "gone", 30.0, 0.0)])], Some(4.0));
        let new = plugin(&[cell("A", &[r(5, "barrel", 10.0, 0.0), r(6, "crate", 0.0, 0.0), r(7, "chair", 60.0, 0.0), r(8, "lamp", 5.0, 5.0)])], Some(8.0));
        let p = plan(&old, &new).unwrap();
        assert_eq!(nums(&p.out), vec![2, 1, 3, 8]);
        assert_eq!((p.st.exact, p.st.moved, p.st.added, p.st.gone, p.st.same), (2, 1, 1, 1, 0));
        assert_eq!(p.st.glob, Some((8.0, 8)));
        assert_eq!((p.st.added_kept, p.st.changed()), (0 + 1, 3));
        assert_eq!(p.out.len(), new.len());
        // повтор на исправленной версии ничего не меняет
        let p2 = plan(&old, &p.out).unwrap();
        assert!(!p2.changed);
    }

    #[test]
    fn rejects_other_plugin() {
        let old = plugin(&[cell("A", &[r(1, "crate", 0.0, 0.0), r(2, "barrel", 10.0, 0.0)])], None);
        let new = plugin(&[cell("B", &[r(1, "rock", 0.0, 0.0), r(2, "tree", 10.0, 0.0)])], None);
        assert!(plan(&old, &new).is_err());
    }

    #[test]
    fn new_numbers_above_old_global() {
        // старый MWSE_MAX_REF_INDEX выше максимума: новые номера идут после него (у удалённых объектов могли быть номера в сейве)
        let old = plugin(&[cell("A", &[r(1, "crate", 0.0, 0.0), r(2, "barrel", 10.0, 0.0)])], Some(50.0));
        let new = plugin(&[cell("A", &[r(1, "crate", 0.0, 0.0), r(2, "barrel", 10.0, 0.0), r(3, "lamp", 0.0, 9.0)])], None);
        let p = plan(&old, &new).unwrap();
        assert_eq!(nums(&p.out), vec![1, 2, 51]);
        assert_eq!((p.st.same, p.st.added, p.st.first), (2, 1, 51));
    }

    #[test]
    fn master_refs_untouched() {
        let old = plugin(&[cell("A", &[r(1, "crate", 0.0, 0.0), r((1 << 24) | 77, "mw", 1.0, 1.0)])], None);
        let new = plugin(&[cell("A", &[r(9, "crate", 0.0, 0.0), r((1 << 24) | 77, "mw", 1.0, 1.0)])], None);
        let p = plan(&old, &new).unwrap();
        assert_eq!(nums(&p.out), vec![1]);
        assert_eq!(p.st.master_refs, 1);
        assert!(p.out.windows(4).any(|w| w == ((1u32 << 24) | 77).to_le_bytes()));
    }

    #[test]
    fn reused_numbers_do_not_resolve_close_moves() {
        // номера уже сохранены (CSSE с фиксом), два одинаковых кубка поменяли местами чуть сдвинув: номера не должны меняться местами
        let old = plugin(&[cell("A", &[r(10, "goblet", 0.0, 0.0), r(11, "goblet", 100.0, 0.0)])], Some(11.0));
        let new = plugin(&[cell("A", &[r(10, "goblet", 90.0, 5.0), r(11, "goblet", 5.0, 5.0)])], Some(11.0));
        assert!(plan(&old, &new).is_err());
    }

    #[test]
    fn shifted_numbers_at_same_place() {
        // старый CS после удаления объекта выше сдвинул номера на 1: одинаковые камни рядом не должны получить номер соседа
        let old = plugin(&[cell("A", &[r(1, "x", 500.0, 500.0), r(2, "rock", 0.0, 0.0), r(3, "rock", 300.0, 0.0), r(4, "rock", 600.0, 0.0)])], None);
        let new = plugin(&[cell("A", &[r(1, "rock", 0.0, 0.0), r(2, "rock", 300.0, 0.0), r(3, "rock", 600.0, 0.0)])], None);
        let p = plan(&old, &new).unwrap();
        assert_eq!(nums(&p.out), vec![2, 3, 4]);
        assert_eq!(p.st.gone, 1);
    }

    #[test]
    fn same_position_does_not_hide_a_competing_reference() {
        let old = plugin(&[cell("A", &[r(10, "rock", 0.0, 0.0), r(11, "rock", 40.0, 0.0)])], None);
        let new = plugin(&[cell("A", &[r(20, "rock", 40.0, 0.0)])], None);
        let error = plan(&old, &new).err().unwrap();
        assert!(error.contains("FRMR") && error.contains("rock"));
    }

    #[test]
    fn review_only_exposes_disputed_objects_and_can_finish_with_choices() {
        let old = plugin(&[cell("A", &[
            r(10, "rock", 0.0, 0.0), r(11, "rock", 40.0, 0.0),
            r(12, "rock", 800.0, 0.0), r(13, "crate", 100.0, 0.0),
        ])], Some(50.0));
        let new = plugin(&[cell("A", &[
            r(20, "rock", 40.0, 0.0), r(21, "rock", 41.0, 0.0),
            r(22, "rock", 820.0, 0.0), r(23, "crate", 100.0, 0.0),
        ])], Some(60.0));
        let Review::Conflicts(rows) = review(&old, &new, &Decisions::new()).unwrap() else {
            panic!("expected nearby conflicts");
        };
        assert_eq!(rows.iter().map(|row| row.reference.number).collect::<Vec<_>>(), vec![20, 21]);
        assert_eq!(rows[0].reference.pos, Some([40.0, 0.0, 0.0]));
        assert_eq!(rows[0].candidates.iter().map(|r| r.number).collect::<Vec<_>>(), vec![10, 11]);
        assert!(review(&old, &new, &Decisions::from([(20, Some(10)), (21, Some(10))])).is_err());
        let Review::Ready(plan) = review(&old, &new, &Decisions::from([(20, Some(10)), (21, None)])).unwrap() else {
            panic!("chosen matches must resolve the review");
        };
        assert_eq!(nums(&plan.out), vec![10, 61, 12, 13]);
    }

    #[test]
    fn entire_unchanged_group_does_not_conflict_when_cell_contents_change() {
        let old = plugin(&[cell("A", &[
            r(10, "rock", 0.0, 0.0), r(11, "rock", 40.0, 0.0),
            r(12, "crate", 100.0, 0.0),
        ])], None);
        let new = plugin(&[cell("A", &[
            r(21, "rock", 40.0, 0.0), r(20, "rock", 0.0, 0.0),
            r(22, "crate", 130.0, 0.0),
        ])], None);
        let plan = plan(&old, &new).unwrap();
        assert!(!plan.st.numbering_only);
        assert_eq!(nums(&plan.out), vec![11, 10, 12]);
    }

    #[test]
    fn pure_renumbering_restores_nearby_and_overlapping_instances() {
        let old = plugin(&[cell("A", &[r(10, "rock", 0.0, 0.0), r(11, "rock", 0.0, 0.0), r(12, "rock", 40.0, 0.0)])], Some(12.0));
        let mut new = plugin(&[cell("A", &[r(20, "rock", 0.0, 0.0), r(21, "rock", 0.0, 0.0), r(22, "rock", 40.0, 0.0)])], Some(12.0));
        new.extend(rec(b"STAT", &sub(b"NAME", b"other_record\0")));
        let p = plan(&old, &new).unwrap();
        assert!(p.st.numbering_only);
        assert_eq!(nums(&p.out), vec![10, 11, 12]);
        assert_eq!(&p.out[old.len()..], &new[old.len()..]);
        assert!(!plan(&old, &p.out).unwrap().changed);
    }

    #[test]
    fn explicit_mapping_resolves_a_deleted_neighbor_and_keeps_new_numbers_above_reserve() {
        let old = plugin(&[cell("A", &[r(10, "rock", 0.0, 0.0), r(11, "rock", 40.0, 0.0)])], Some(50.0));
        let new = plugin(&[cell("A", &[r(20, "rock", 40.0, 0.0), r(21, "rock", 41.0, 0.0)])], Some(60.0));
        assert!(plan(&old, &new).is_err());
        let p = plan_with_mapping(&old, &new, "\u{feff}20 = 10 # shifted\r\n21 = new\r\n").unwrap();
        assert_eq!(nums(&p.out), vec![10, 61]);
        assert_eq!((p.st.manual, p.st.moved, p.st.added, p.st.gone), (2, 1, 1, 1));
        assert_eq!(p.st.glob, Some((60.0, 61)));
        assert!(plan_with_mapping(&old, &new, "20 = 10\n21 = 10").is_err());
        assert!(plan_with_mapping(&old, &new, "20 = 99").is_err());
        assert!(plan_with_mapping(&old, &new, "99 = 10").is_err());
    }

    #[test]
    fn unchanged_number_layout_with_overlapping_objects_is_a_noop() {
        let refs = [r(10, "rock", 0.0, 0.0), r(11, "rock", 0.0, 0.0)];
        let old = plugin(&[cell("A", &refs)], None);
        let new = plugin(&[cell("A", &[refs[1].clone(), refs[0].clone()])], None);
        assert!(!plan(&old, &new).unwrap().changed);
    }

    #[test]
    fn possible_cross_cell_move_is_not_counted_as_new_content() {
        let old = plugin(&[cell("A", &[r(10, "rock", 0.0, 0.0)])], None);
        let new = plugin(&[cell("B", &[r(20, "rock", 0.0, 0.0)])], None);
        let error = plan(&old, &new).err().unwrap();
        assert!(error.contains("FRMR") && error.contains("rock"));
    }

    #[test]
    fn the_same_old_reference_cannot_be_claimed_twice() {
        let old = plugin(&[cell("A", &[r(10, "rock", -257.0, 0.0)])], None);
        let new = plugin(&[cell("A", &[r(20, "rock", -1.0, 0.0), r(21, "rock", -513.0, 0.0)])], None);
        assert!(plan(&old, &new).is_err());
    }

    #[test]
    fn stale_plan_never_replaces_the_newer_file() {
        let path = std::env::temp_dir().join(format!(
            "mfrcs-refsync-{}-{}.esp", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::write(&path, b"newer input").unwrap();
        assert!(write(&path, b"previewed input", b"replacement").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"newer input");
        assert!(!path.with_extension("esp.bak").exists());
        let before = std::fs::metadata(&path).unwrap().modified().unwrap();
        let backup = write(&path, b"newer input", b"replacement").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"replacement");
        assert_eq!(std::fs::read(&backup).unwrap(), b"newer input");
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), before);
        std::fs::remove_file(backup).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn mvrf_follows() {
        let mut c = sub(b"NAME", b"\0"); let mut d = 0u32.to_le_bytes().to_vec(); d.extend(3i32.to_le_bytes()); d.extend(4i32.to_le_bytes()); c.extend(sub(b"DATA", &d));
        let mut c2 = c.clone();
        c.extend(sub(b"MVRF", &1u32.to_le_bytes())); c.extend(sub(b"CNDT", &[0u8; 8])); c.extend(r(1, "crate", 0.0, 0.0)); c.extend(r(2, "pot", 9.0, 0.0));
        c2.extend(sub(b"MVRF", &7u32.to_le_bytes())); c2.extend(sub(b"CNDT", &[0u8; 8])); c2.extend(r(7, "crate", 0.0, 0.0)); c2.extend(r(8, "pot", 9.0, 0.0));
        let old = plugin(&[rec(b"CELL", &c)], None);
        let new = plugin(&[rec(b"CELL", &c2)], None);
        let p = plan(&old, &new).unwrap();
        assert_eq!(nums(&p.out), vec![1, 2]);
        assert_eq!(p.st.mvrf, 1);
        assert_eq!(p.out, old);
    }
}



