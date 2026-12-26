//! Конвертер ESM <-> ESP по образцу Mod Prepare 1.1 (Василий): меняет только заголовок TES3
//! (тип файла в HEDR, список мастеров MAST/DATA) и по желанию символы гиперссылок в INFO/NAME.
//! Остальные записи копируются байт в байт.

use std::path::Path;

pub const ESP: u32 = 0;
pub const ESM: u32 = 1;

pub struct Head {
    pub file_type: u32,
    pub masters: Vec<(String, u64)>,
    /// сколько ссылок (FRMR/MVRF) указывает на каждый мастер, по порядку списка
    pub refs_to: Vec<usize>,
    /// реплик с @ # (вид для игры) и с { } (вид для редактора)
    pub info_game: usize,
    pub info_edit: usize,
    pub records: u32,
}

/// подписи записи: (начало записи, длина данных)
fn records(b: &[u8]) -> Result<Vec<(usize, usize)>, String> {
    let mut out = vec![];
    let mut p = 0;
    while p < b.len() {
        if p + 16 > b.len() { return Err(format!("обрезанная запись в позиции {p}")); }
        let size = u32::from_le_bytes(b[p + 4..p + 8].try_into().unwrap()) as usize;
        if p + 16 + size > b.len() { return Err(format!("запись {} выходит за конец файла", String::from_utf8_lossy(&b[p..p + 4]))); }
        out.push((p, size));
        p += 16 + size;
    }
    Ok(out)
}

/// подзаписи внутри данных записи: (тег, начало данных, длина)
fn subs(d: &[u8]) -> Vec<([u8; 4], usize, usize)> {
    let mut out = vec![];
    let mut p = 0;
    while p + 8 <= d.len() {
        let t: [u8; 4] = d[p..p + 4].try_into().unwrap();
        let n = u32::from_le_bytes(d[p + 4..p + 8].try_into().unwrap()) as usize;
        if p + 8 + n > d.len() { break; }
        out.push((t, p + 8, n));
        p += 8 + n;
    }
    out
}

fn header(b: &[u8]) -> Result<((usize, usize), Vec<([u8; 4], usize, usize)>), String> {
    let recs = records(b)?;
    let Some(&(p, n)) = recs.first() else { return Err("пустой файл".into()) };
    if &b[p..p + 4] != b"TES3" { return Err("это не файл Morrowind (нет заголовка TES3)".into()); }
    Ok(((p, n), subs(&b[p + 16..p + 16 + n])))
}

pub fn read(path: &Path) -> Result<Head, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let ((p, _), hs) = header(&b)?;
    let d = &b[p + 16..];
    let mut h = Head { file_type: 0, masters: vec![], refs_to: vec![], info_game: 0, info_edit: 0, records: 0 };
    for (t, s, n) in &hs {
        match t {
            b"HEDR" if *n >= 300 => {
                h.file_type = u32::from_le_bytes(d[s + 4..s + 8].try_into().unwrap());
                h.records = u32::from_le_bytes(d[s + 296..s + 300].try_into().unwrap());
            }
            b"MAST" => { let raw = &d[*s..s + n]; let raw = raw.split(|&c| c == 0).next().unwrap_or(raw); h.masters.push((encoding_rs::WINDOWS_1251.decode(raw).0.to_string(), 0)); }
            b"DATA" if *n == 8 => { if let Some(m) = h.masters.last_mut() { m.1 = u64::from_le_bytes(d[*s..s + 8].try_into().unwrap()); } }
            _ => {}
        }
    }
    h.refs_to = vec![0; h.masters.len()];
    for (rp, rn) in records(&b)?.into_iter().skip(1) {
        let tag = &b[rp..rp + 4];
        let data = &b[rp + 16..rp + 16 + rn];
        if tag == b"CELL" {
            for (t, s, n) in subs(data) {
                if (&t == b"FRMR" || &t == b"MVRF") && n == 4 {
                    let m = (u32::from_le_bytes(data[s..s + 4].try_into().unwrap()) >> 24) as usize;
                    if m >= 1 && m <= h.refs_to.len() { h.refs_to[m - 1] += 1; }
                }
            }
        } else if tag == b"INFO" {
            for (t, s, n) in subs(data) {
                if &t == b"NAME" {
                    let txt = &data[s..s + n];
                    if txt.iter().any(|&c| c == b'@' || c == b'#') { h.info_game += 1; }
                    if txt.iter().any(|&c| c == b'{' || c == b'}') { h.info_edit += 1; }
                }
            }
        }
    }
    Ok(h)
}

/// Что делать с гиперссылками в репликах (как fix4edit / fix4game)
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Links { #[default] Keep, ToEdit, ToGame }

pub struct Report { pub info_fixed: usize, pub masters_removed: usize, pub out: String }

/// Пишет новый файл: заголовок с новым типом и оставленными мастерами, реплики по выбору, остальное без изменений.
/// Если dst совпадает с src, исходник сохраняется рядом как .bak (.bak1, ...).
#[cfg(test)]
pub fn process(src: &Path, dst: &Path, file_type: u32, keep: &[bool], links: Links, keep_date: bool) -> Result<Report, String> {
    process_with_progress(src, dst, file_type, keep, links, keep_date, |_| {})
}

pub fn process_with_progress(src: &Path, dst: &Path, file_type: u32, keep: &[bool], links: Links, keep_date: bool, progress: impl Fn(u32)) -> Result<Report, String> {
    progress(20);
    let b = std::fs::read(src).map_err(|e| e.to_string())?;
    let ((hp, hn), hs) = header(&b)?;
    let hd = &b[hp + 16..hp + 16 + hn];
    // новый заголовок: HEDR с другим типом, пары MAST/DATA только у оставленных мастеров
    let mut nh: Vec<u8> = vec![];
    let mut mi = 0usize;
    let mut skip_data = false;
    let mut removed = 0;
    for (t, s, n) in &hs {
        let raw = &hd[s - 8..s + n];
        match t {
            b"HEDR" if *n >= 8 => { let mut r = raw.to_vec(); r[12..16].copy_from_slice(&file_type.to_le_bytes()); nh.extend_from_slice(&r); }
            b"MAST" => {
                let on = keep.get(mi).copied().unwrap_or(true);
                mi += 1;
                skip_data = !on;
                if on { nh.extend_from_slice(raw); } else { removed += 1; }
            }
            b"DATA" => { if !skip_data { nh.extend_from_slice(raw); } skip_data = false; }
            _ => nh.extend_from_slice(raw),
        }
    }
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    out.extend_from_slice(&b[hp..hp + 4]);
    out.extend_from_slice(&(nh.len() as u32).to_le_bytes());
    out.extend_from_slice(&b[hp + 8..hp + 16]);
    out.extend_from_slice(&nh);
    let rest_start = hp + 16 + hn;
    let mut rest = b[rest_start..].to_vec();
    progress(250);
    let mut fixed = 0;
    if links != Links::Keep {
        let (from, to): ([u8; 2], [u8; 2]) = if links == Links::ToEdit { ([b'@', b'#'], [b'{', b'}']) } else { ([b'{', b'}'], [b'@', b'#']) };
        for (rp, rn) in records(&rest)? {
            progress(250 + (400 * rp as u64 / rest.len().max(1) as u64) as u32);
            if &rest[rp..rp + 4] != b"INFO" { continue; }
            let base = rp + 16;
            for (t, s, n) in subs(&rest[base..base + rn]) {
                if &t != b"NAME" { continue; }
                let mut ch = false;
                for c in rest[base + s..base + s + n].iter_mut() {
                    if *c == from[0] { *c = to[0]; ch = true; } else if *c == from[1] { *c = to[1]; ch = true; }
                }
                if ch { fixed += 1; }
            }
        }
    }
    out.extend_from_slice(&rest);
    progress(650);
    let mtime = std::fs::metadata(src).and_then(|m| m.modified()).ok();
    let same = dst.canonicalize().ok().zip(src.canonicalize().ok()).map_or(false, |(a, b)| a == b);
    if same {
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
        let bak = src.with_extension(format!("{ext}.bak"));
        mfrcs::fileio::backup(src, &bak).map_err(|e| format!("копия .bak: {e}"))?;
    }
    // сначала во временный файл рядом, потом переименование: при ошибке исходник цел
    mfrcs::fileio::atomic_write_with(dst, if keep_date { mtime } else { None }, |file| {
        use std::io::Write;
        let mut written = 0;
        for chunk in out.chunks(1 << 20) {
            file.write_all(chunk)?;
            written += chunk.len();
            progress(650 + (340 * written as u64 / out.len().max(1) as u64) as u32);
        }
        Ok(())
    }).map_err(|e| e.to_string())?;
    progress(1000);
    Ok(Report { info_fixed: fixed, masters_removed: removed, out: dst.to_string_lossy().to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sub(t: &[u8; 4], d: &[u8]) -> Vec<u8> { let mut v = t.to_vec(); v.extend((d.len() as u32).to_le_bytes()); v.extend(d); v }
    fn rec(t: &[u8; 4], d: &[u8]) -> Vec<u8> { let mut v = t.to_vec(); v.extend((d.len() as u32).to_le_bytes()); v.extend([0u8; 8]); v.extend(d); v }
    #[test]
    fn header_and_links() {
        let mut hedr = vec![0u8; 300];
        hedr[0..4].copy_from_slice(&1.3f32.to_le_bytes());
        hedr[4..8].copy_from_slice(&ESM.to_le_bytes());
        let mut h = sub(b"HEDR", &hedr);
        h.extend(sub(b"MAST", b"Morrowind.esm\0")); h.extend(sub(b"DATA", &5u64.to_le_bytes()));
        h.extend(sub(b"MAST", b"Tribunal.esm\0")); h.extend(sub(b"DATA", &7u64.to_le_bytes()));
        let mut f = rec(b"TES3", &h);
        let mut cell = sub(b"NAME", b"x\0");
        cell.extend(sub(b"FRMR", &((2u32 << 24) | 5).to_le_bytes()));
        f.extend(rec(b"CELL", &cell));
        let info = sub(b"NAME", b"go @Vivec# now");
        f.extend(rec(b"INFO", &info));
        let dir = std::env::temp_dir().join("mfrcs_modprep_test");
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("a.esm");
        std::fs::write(&src, &f).unwrap();
        let hd = read(&src).unwrap();
        assert_eq!(hd.file_type, ESM);
        assert_eq!(hd.masters.len(), 2);
        assert_eq!(hd.refs_to, vec![0, 1]);
        assert_eq!(hd.info_game, 1);
        let dst = dir.join("a.esp");
        let r = process(&src, &dst, ESP, &[true, false], Links::ToEdit, true).unwrap();
        assert_eq!((r.info_fixed, r.masters_removed), (1, 1));
        let h2 = read(&dst).unwrap();
        assert_eq!(h2.file_type, ESP);
        assert_eq!(h2.masters, vec![("Morrowind.esm".to_string(), 5)]);
        assert_eq!(h2.info_edit, 1);
        // без изменений: файл байт в байт
        let dst2 = dir.join("b.esm");
        process(&src, &dst2, ESM, &[true, true], Links::Keep, false).unwrap();
        assert_eq!(std::fs::read(&dst2).unwrap(), f);
    }
    #[test]
    fn real_file() {
        // MP_FILE=путь к esm: ESM -> ESP -> ESM должен вернуть тот же файл байт в байт
        let Ok(f) = std::env::var("MP_FILE") else { return };
        let src = Path::new(&f);
        let h = read(src).unwrap();
        let dir = std::env::temp_dir().join("mfrcs_modprep_real");
        let _ = std::fs::create_dir_all(&dir);
        let a = dir.join("x.esp");
        let b = dir.join("x.esm");
        let keep = vec![true; h.masters.len()];
        process(src, &a, ESP, &keep, Links::Keep, true).unwrap();
        assert_eq!(read(&a).unwrap().file_type, ESP);
        process(&a, &b, h.file_type, &keep, Links::Keep, true).unwrap();
        assert!(std::fs::read(&b).unwrap() == std::fs::read(src).unwrap());
        let r = process(src, &a, ESP, &keep, Links::ToEdit, true).unwrap();
        let r2 = process(&a, &b, h.file_type, &keep, Links::ToGame, true).unwrap();
        println!("masters {:?} refs {:?} info_game {} info_edit {} fixed {} back {}", h.masters, h.refs_to, h.info_game, h.info_edit, r.info_fixed, r2.info_fixed);
    }
}
