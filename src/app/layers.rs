//! Окно Layers (слои), как в CSSE: объекты Render Window раскладываются по слоям, слой можно скрыть или подсветить цветом.
//! Слой 0 «Hidden» служит пункту меню Q «Hide Selection». Настройка хранится в csse_layers.toml рядом с программой,
//! в том же виде, что пишет CSSE: [имя слоя] layer_id, hidden, overlay, layer_rgb и cellRefs = { "ячейка" = ["ID(x,y,z)(rx,ry,rz)"] }
use super::i18n::{is_ru, tl};
use super::render::SInst;
use super::ui::*;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::{HashMap, HashSet};

pub const HIDDEN_ID: usize = 0;
pub const MAX_LAYERS: usize = 32;
pub const FILE_NAME: &str = "csse_layers.toml";
/// цвет слоя по умолчанию (как у CSSE: синий)
const DEF_COL: [f32; 3] = [0.0, 0.4, 1.0];

#[derive(Clone, Debug, PartialEq)]
pub struct Layer { pub id: usize, pub name: String, pub col: [f32; 3], pub hidden: bool, pub overlay: bool }

/// что спросить в окне перед необратимым действием
#[derive(Clone, PartialEq)]
pub enum Ask { Overwrite, Delete(usize), Clear(usize), Note(String) }

#[derive(Default)]
pub struct Layers {
    /// порядок строк окна (номер строки + 1 = номер для горячих клавиш)
    pub list: Vec<Layer>,
    /// объект (владелец, номер) -> id слоя; один объект в одном слое
    pub of: HashMap<String, HashMap<u32, usize>>,
    /// последнее известное место объекта: ID ячейки как в CSSE и ключ объекта (ID + положение + поворот)
    pub info: HashMap<(String, u32), (String, String)>,
    /// записи из файла, ещё не сопоставленные с объектами (их ячейка не загружалась): ячейка -> ключ -> id слоя
    pub pending: HashMap<String, HashMap<String, usize>>,
    pub row: Option<usize>,
    pub rename: Option<(usize, String, bool)>,
    pub ask: Option<Ask>,
    /// набор номера горячей клавишей: число, режим подсветки, время последней цифры, откуда (0 Ctrl/Shift, 1 меню Q)
    pub acc: u32, pub acc_overlay: bool, pub acc_t: f64, pub acc_menu: bool,
    pub loaded: bool,
}

pub fn p3(v: [f32; 3]) -> String { format!("({:.2},{:.2},{:.2})", v[0], v[1], v[2]) }

/// ключ объекта как Reference::getUniqueID в CSSE: ID объекта + положение + поворот, два знака после запятой
pub fn inst_uid(s: &SInst) -> String { format!("{}{}{}", s.id, p3(s.pos), p3(s.rot)) }

impl Layers {
    pub fn ensure_hidden(&mut self) {
        if !self.list.iter().any(|l| l.id == HIDDEN_ID) {
            self.list.insert(0, Layer { id: HIDDEN_ID, name: "Hidden".into(), col: DEF_COL, hidden: true, overlay: false });
        }
    }
    pub fn reset(&mut self) { *self = Layers::default(); self.ensure_hidden(); }
    pub fn by_id(&self, id: usize) -> Option<&Layer> { self.list.iter().find(|l| l.id == id) }
    pub fn by_id_mut(&mut self, id: usize) -> Option<&mut Layer> { self.list.iter_mut().find(|l| l.id == id) }
    pub fn layer_of(&self, owner: &str, num: u32) -> Option<&Layer> {
        if num == 0 || self.of.is_empty() { return None; }
        let id = *self.of.get(owner)?.get(&num)?;
        self.by_id(id)
    }
    /// объект в скрытом слое: не выбирается; без подсветки ещё и не рисуется
    pub fn hidden(&self, s: &SInst) -> bool { self.layer_of(&s.owner, s.num).map_or(false, |l| l.hidden) }
    pub fn culled(&self, s: &SInst) -> bool { self.layer_of(&s.owner, s.num).map_or(false, |l| l.hidden && !l.overlay) }
    /// подсветка: цвет и «полупрозрачно» (слой скрыт, но подсветка включена)
    pub fn tint(&self, s: &SInst) -> Option<([f32; 3], bool)> { self.layer_of(&s.owner, s.num).filter(|l| l.overlay).map(|l| (l.col, l.hidden)) }
    pub fn count(&self, id: usize) -> usize { self.of.values().map(|m| m.values().filter(|&&x| x == id).count()).sum() }
    pub fn next_id(&self) -> Option<usize> { (0..MAX_LAYERS).find(|i| !self.list.iter().any(|l| l.id == *i)) }
    pub fn set(&mut self, key: (String, u32), id: usize, cell: String, uid: String) {
        self.of.entry(key.0.clone()).or_default().insert(key.1, id);
        self.info.insert(key, (cell, uid));
    }
    pub fn clear(&mut self, id: usize) {
        for m in self.of.values_mut() { m.retain(|_, v| *v != id); }
        self.of.retain(|_, m| !m.is_empty());
        let of = &self.of;
        self.info.retain(|k, _| of.get(&k.0).map_or(false, |m| m.contains_key(&k.1)));
        for m in self.pending.values_mut() { m.retain(|_, v| *v != id); }
        self.pending.retain(|_, m| !m.is_empty());
    }
    pub fn delete(&mut self, id: usize) {
        if id == HIDDEN_ID { return; }
        self.clear(id);
        self.list.retain(|l| l.id != id);
        self.row = None;
    }

    /// разбор csse_layers.toml; строки в файле в кодировке плагинов (как пишет CS), UTF-8 тоже понимается
    pub fn load_bytes(&mut self, b: &[u8], enc: &'static encoding_rs::Encoding) -> Result<usize, String> {
        let root = toml_parse(b)?;
        let dec = |v: &[u8]| -> String { match std::str::from_utf8(v) { Ok(s) => s.to_string(), Err(_) => enc.decode(v).0.to_string() } };
        let TV::T(tabs) = root else { return Err("bad root".into()) };
        let mut list: Vec<Layer> = vec![];
        let mut pend: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for (name, v) in &tabs {
            let TV::T(_) = v else { continue };
            let used: HashSet<usize> = list.iter().map(|l| l.id).collect();
            let mut id = match tget(v, b"layer_id") { Some(TV::N(n)) if *n >= 0.0 && (*n as usize) < MAX_LAYERS => *n as usize, _ => (0..MAX_LAYERS).find(|i| !used.contains(i)).unwrap_or(MAX_LAYERS) };
            if used.contains(&id) { match (0..MAX_LAYERS).find(|i| !used.contains(i)) { Some(n) => id = n, None => continue } }
            if id >= MAX_LAYERS { continue; }
            let hidden = matches!(tget(v, b"hidden"), Some(TV::B(true)));
            let overlay = matches!(tget(v, b"overlay"), Some(TV::B(true)));
            // CSSE хранит цвет в порядке NI::Color: красный, синий, зелёный
            let col = match tget(v, b"layer_rgb") { Some(TV::A(a)) if a.len() >= 3 => {
                let f = |i: usize| match &a[i] { TV::N(n) => (*n as f32).clamp(0.0, 1.0), _ => 0.0 };
                [f(0), f(2), f(1)]
            } _ => DEF_COL };
            if let Some(TV::T(cells)) = tget(v, b"cellRefs") {
                for (c, ids) in cells {
                    let TV::A(ids) = ids else { continue };
                    let e = pend.entry(dec(c)).or_default();
                    for x in ids { if let TV::S(s) = x { e.insert(dec(s), id); } }
                }
            }
            list.push(Layer { id, name: dec(name), col, hidden, overlay });
        }
        list.sort_by_key(|l| l.id);
        let n = list.len();
        self.list = list;
        self.of.clear(); self.info.clear();
        self.pending = pend;
        self.ensure_hidden();
        Ok(n)
    }

    /// запись в формате CSSE; `live` = ключи объектов, которые сейчас загружены (для них место берётся свежее)
    pub fn to_bytes(&self, enc: &'static encoding_rs::Encoding, live: &HashMap<(String, u32), (String, String)>, loaded_cells: &HashSet<String>) -> Vec<u8> {
        let mut out: Vec<u8> = vec![];
        let es = |s: &str| -> Vec<u8> { let b = enc.encode(s).0.into_owned(); esc(&b) };
        let mut first = true;
        for l in &self.list {
            // ячейка -> ключи
            let mut cells: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
            for (owner, m) in &self.of {
                for (&num, &id) in m {
                    if id != l.id { continue; }
                    let k = (owner.clone(), num);
                    let ci = match live.get(&k) { Some(x) => Some(x), None => self.info.get(&k).filter(|(c, _)| !loaded_cells.contains(c)) };
                    if let Some((c, u)) = ci { cells.entry(c.clone()).or_default().push(u.clone()); }
                }
            }
            for (c, m) in &self.pending { for (u, &id) in m { if id == l.id { cells.entry(c.clone()).or_default().push(u.clone()); } } }
            if !first { out.push(b'\n'); }
            first = false;
            out.extend_from_slice(b"[\""); out.extend(es(&l.name)); out.extend_from_slice(b"\"]\n");
            out.extend_from_slice(format!("hidden = {}\nlayer_id = {}\n", l.hidden, l.id).as_bytes());
            out.extend_from_slice(format!("layer_rgb = [{:?}, {:?}, {:?}]\n", l.col[0], l.col[2], l.col[1]).as_bytes());
            out.extend_from_slice(format!("overlay = {}\n", l.overlay).as_bytes());
            if cells.is_empty() { out.extend_from_slice(b"cellRefs = {}\n"); continue; }
            out.extend_from_slice(b"\n[\""); out.extend(es(&l.name)); out.extend_from_slice(b"\".cellRefs]\n");
            for (c, mut ids) in cells {
                ids.sort(); ids.dedup();
                out.push(b'"'); out.extend(es(&c)); out.extend_from_slice(b"\" = [");
                for (i, u) in ids.iter().enumerate() { if i > 0 { out.extend_from_slice(b", "); } out.push(b'"'); out.extend(es(u)); out.push(b'"'); }
                out.extend_from_slice(b"]\n");
            }
        }
        out
    }
}

fn esc(b: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(b.len());
    for &c in b {
        match c { b'"' => o.extend_from_slice(b"\\\""), b'\\' => o.extend_from_slice(b"\\\\"), b'\n' => o.extend_from_slice(b"\\n"), b'\t' => o.extend_from_slice(b"\\t"), b'\r' => o.extend_from_slice(b"\\r"),
            c if c < 0x20 || c == 0x7f => o.extend_from_slice(format!("\\u{:04X}", c).as_bytes()), c => o.push(c) }
    }
    o
}

// ---------------------------------------------------------------- маленький разбор TOML (байты, без проверки UTF-8)

#[derive(Clone, Debug, PartialEq)]
pub enum TV { S(Vec<u8>), N(f64), B(bool), A(Vec<TV>), T(Vec<(Vec<u8>, TV)>) }

pub fn tget<'a>(t: &'a TV, k: &[u8]) -> Option<&'a TV> { if let TV::T(v) = t { v.iter().find(|(n, _)| n == k).map(|(_, x)| x) } else { None } }

struct P<'a> { b: &'a [u8], i: usize }

impl<'a> P<'a> {
    fn peek(&self) -> Option<u8> { self.b.get(self.i).copied() }
    fn ws(&mut self) { while matches!(self.peek(), Some(b' ' | b'\t')) { self.i += 1; } }
    fn comment(&mut self) { if self.peek() == Some(b'#') { while !matches!(self.peek(), None | Some(b'\n')) { self.i += 1; } } }
    fn ws_nl(&mut self) { loop { self.ws(); self.comment(); match self.peek() { Some(b'\n' | b'\r') => self.i += 1, _ => break } } }
    fn err(&self, m: &str) -> String { let line = self.b[..self.i.min(self.b.len())].iter().filter(|&&c| c == b'\n').count() + 1; format!("csse_layers.toml, строка {line}: {m}") }
    fn string(&mut self) -> Result<Vec<u8>, String> {
        let q = self.peek().ok_or_else(|| self.err("ожидалась строка"))?;
        let multi = self.b[self.i..].starts_with(if q == b'"' { b"\"\"\"" } else { b"'''" });
        self.i += if multi { 3 } else { 1 };
        if multi && self.peek() == Some(b'\n') { self.i += 1; } else if multi && self.b[self.i..].starts_with(b"\r\n") { self.i += 2; }
        let mut o = vec![];
        loop {
            let c = self.peek().ok_or_else(|| self.err("строка не закрыта"))?;
            if multi { if self.b[self.i..].starts_with(if q == b'"' { b"\"\"\"" } else { b"'''" }) { self.i += 3; return Ok(o); } }
            else if c == q { self.i += 1; return Ok(o); }
            if !multi && c == b'\n' { return Err(self.err("перевод строки внутри строки")); }
            self.i += 1;
            if q == b'"' && c == b'\\' {
                let e = self.peek().ok_or_else(|| self.err("строка не закрыта"))?;
                self.i += 1;
                match e {
                    b'n' => o.push(b'\n'), b't' => o.push(b'\t'), b'r' => o.push(b'\r'), b'b' => o.push(8), b'f' => o.push(12), b'"' => o.push(b'"'), b'\\' => o.push(b'\\'),
                    b'u' | b'U' => {
                        let n = if e == b'u' { 4 } else { 8 };
                        let h = std::str::from_utf8(self.b.get(self.i..self.i + n).ok_or_else(|| self.err("плохой \\u"))?).map_err(|_| self.err("плохой \\u"))?;
                        let v = u32::from_str_radix(h, 16).map_err(|_| self.err("плохой \\u"))?;
                        self.i += n;
                        // управляющие символы до 0x100 возвращаем байтом, остальное в UTF-8
                        if v < 0x80 { o.push(v as u8); } else if let Some(ch) = char::from_u32(v) { let mut buf = [0u8; 4]; o.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes()); }
                    }
                    b'\n' | b'\r' if multi => { while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) { self.i += 1; } }
                    _ => return Err(self.err("неизвестная последовательность \\")),
                }
            } else { o.push(c); }
        }
    }
    fn key_part(&mut self) -> Result<Vec<u8>, String> {
        self.ws();
        match self.peek() {
            Some(b'"' | b'\'') => self.string(),
            _ => {
                let s = self.i;
                while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == b'_' || c == b'-') { self.i += 1; }
                if s == self.i { return Err(self.err("ожидался ключ")); }
                Ok(self.b[s..self.i].to_vec())
            }
        }
    }
    fn key(&mut self) -> Result<Vec<Vec<u8>>, String> {
        let mut v = vec![self.key_part()?];
        loop { self.ws(); if self.peek() == Some(b'.') { self.i += 1; v.push(self.key_part()?); } else { return Ok(v); } }
    }
    fn value(&mut self) -> Result<TV, String> {
        self.ws();
        match self.peek() {
            Some(b'"' | b'\'') => Ok(TV::S(self.string()?)),
            Some(b'[') => {
                self.i += 1;
                let mut a = vec![];
                loop {
                    self.ws_nl();
                    if self.peek() == Some(b']') { self.i += 1; return Ok(TV::A(a)); }
                    a.push(self.value()?);
                    self.ws_nl();
                    match self.peek() { Some(b',') => self.i += 1, Some(b']') => { self.i += 1; return Ok(TV::A(a)); } _ => return Err(self.err("ожидалась , или ]")) }
                }
            }
            Some(b'{') => {
                self.i += 1;
                let mut t = TV::T(vec![]);
                loop {
                    self.ws();
                    if self.peek() == Some(b'}') { self.i += 1; return Ok(t); }
                    let k = self.key()?;
                    self.ws();
                    if self.peek() != Some(b'=') { return Err(self.err("ожидался =")); }
                    self.i += 1;
                    let v = self.value()?;
                    put(&mut t, &k, v);
                    self.ws();
                    match self.peek() { Some(b',') => self.i += 1, Some(b'}') => { self.i += 1; return Ok(t); } _ => return Err(self.err("ожидалась , или }")) }
                }
            }
            _ => {
                let s = self.i;
                while matches!(self.peek(), Some(c) if !matches!(c, b',' | b']' | b'}' | b'\n' | b'\r' | b' ' | b'\t' | b'#')) { self.i += 1; }
                let w = std::str::from_utf8(&self.b[s..self.i]).map_err(|_| self.err("плохое значение"))?;
                match w {
                    "true" => Ok(TV::B(true)), "false" => Ok(TV::B(false)),
                    _ => w.replace('_', "").parse::<f64>().map(TV::N).map_err(|_| self.err(&format!("плохое значение «{w}»"))),
                }
            }
        }
    }
}

fn tab_mut<'a>(t: &'a mut TV, path: &[Vec<u8>]) -> &'a mut TV {
    if path.is_empty() { return t; }
    if !matches!(t, TV::T(_)) { *t = TV::T(vec![]); }
    let TV::T(v) = t else { unreachable!() };
    let pos = match v.iter().position(|(n, _)| *n == path[0]) { Some(p) => p, None => { v.push((path[0].clone(), TV::T(vec![]))); v.len() - 1 } };
    tab_mut(&mut v[pos].1, &path[1..])
}

fn put(t: &mut TV, k: &[Vec<u8>], v: TV) {
    let (last, head) = k.split_last().unwrap();
    let tt = tab_mut(t, head);
    if let TV::T(x) = tt { match x.iter_mut().find(|(n, _)| n == last) { Some(e) => e.1 = v, None => x.push((last.clone(), v)) } }
}

pub fn toml_parse(b: &[u8]) -> Result<TV, String> {
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
    let mut p = P { b, i: 0 };
    let mut root = TV::T(vec![]);
    let mut cur: Vec<Vec<u8>> = vec![];
    loop {
        p.ws_nl();
        let Some(c) = p.peek() else { break };
        if c == b'[' {
            if p.b[p.i..].starts_with(b"[[") { return Err(p.err("массивы таблиц [[...]] не поддерживаются")); }
            p.i += 1;
            cur = p.key()?;
            p.ws();
            if p.peek() != Some(b']') { return Err(p.err("ожидалась ]")); }
            p.i += 1;
            tab_mut(&mut root, &cur);
        } else {
            let k = p.key()?;
            p.ws();
            if p.peek() != Some(b'=') { return Err(p.err("ожидался =")); }
            p.i += 1;
            let v = p.value()?;
            let mut full = cur.clone(); full.extend(k);
            put(&mut root, &full, v);
        }
        p.ws(); p.comment();
        match p.peek() { None | Some(b'\n' | b'\r') => {} _ => return Err(p.err("лишние символы в конце строки")) }
    }
    Ok(root)
}

// ---------------------------------------------------------------- приложение

/// значки панели окна: дискета, слой с плюсом, слой с минусом
fn icon(p: &egui::Painter, rc: Rect, kind: u8, en: bool, dark: bool) {
    let c = rc.center();
    let fg = if !en { Color32::from_gray(150) } else if dark { Color32::from_gray(225) } else { Color32::from_gray(25) };
    match kind {
        0 => {
            let r = Rect::from_center_size(c, Vec2::splat(13.0));
            p.rect_stroke(r, 1.0, Stroke::new(1.5, fg), egui::StrokeKind::Inside);
            p.rect_filled(Rect::from_min_max(r.min + Vec2::new(3.0, 1.5), Pos2::new(r.max.x - 3.0, r.min.y + 5.5)), 0.0, fg);
            p.rect_filled(Rect::from_min_max(Pos2::new(r.min.x + 3.5, r.max.y - 5.0), Pos2::new(r.max.x - 3.5, r.max.y - 1.5)), 0.0, fg);
        }
        _ => {
            // стопка слоёв
            for (k, dy) in [(0, 3.0f32), (1, -1.0)] {
                let pts = vec![c + Vec2::new(-7.0, dy), c + Vec2::new(0.0, dy - 4.0), c + Vec2::new(7.0, dy), c + Vec2::new(0.0, dy + 4.0)];
                let fill = if !en { Color32::from_gray(190) } else if k == 0 { Color32::from_rgb(120, 120, 40) } else { Color32::from_rgb(40, 140, 150) };
                p.add(egui::Shape::convex_polygon(pts, fill, Stroke::new(1.0, fg)));
            }
            let a = c + Vec2::new(4.0, -5.0);
            let col = if en { if kind == 1 { Color32::from_rgb(230, 200, 20) } else { Color32::from_rgb(220, 60, 40) } } else { Color32::from_gray(150) };
            p.line_segment([a - Vec2::new(4.0, 0.0), a + Vec2::new(4.0, 0.0)], Stroke::new(2.5, col));
            if kind == 1 { p.line_segment([a - Vec2::new(0.0, 4.0), a + Vec2::new(0.0, 4.0)], Stroke::new(2.5, col)); }
        }
    }
}

impl App {
    pub fn layers_path() -> std::path::PathBuf { exe_dir().join(FILE_NAME) }

    fn layers_enc(&self) -> &'static encoding_rs::Encoding { self.files.first().map(|f| f.enc).unwrap_or(encoding_rs::WINDOWS_1251) }

    /// при загрузке плагинов: перечитать csse_layers.toml (если его нет, остаётся один слой Hidden)
    pub fn layers_load(&mut self) {
        let path = Self::layers_path();
        self.r3.layers.reset();
        self.r3.layers.loaded = true;
        let Ok(b) = std::fs::read(&path) else { return };
        let enc = self.layers_enc();
        match self.r3.layers.load_bytes(&b, enc) {
            Ok(n) => self.log(if is_ru() { format!("Слои: прочитано {n} из {}", path.display()) } else { format!("Layers: {n} read from {}", path.display()) }),
            Err(e) => { self.r3.layers.reset(); self.r3.layers.loaded = true; self.log(if is_ru() { format!("Слои не прочитаны: {e}") } else { format!("Layers not read: {e}") }); }
        }
        self.layers_resolve();
    }

    /// ID ячейки как Cell::getEditorId в CSSE: имя (у безымянной внешней — регион) и для внешней « (x, y)»
    pub fn cell_editor_id(&self, f: usize, r: usize) -> String {
        let Some(rec) = self.files.get(f).and_then(|x| x.recs.get(r)) else { return String::new() };
        if rec.extra.is_empty() { return rec.id.clone(); }
        let mut it = rec.extra.split(',');
        let (x, y) = (it.next().unwrap_or("0").trim().to_string(), it.next().unwrap_or("0").trim().to_string());
        let name = if rec.id.is_empty() { self.cell_title(f, r) } else { rec.id.clone() };
        format!("{name} ({x}, {y})")
    }

    /// место загруженных объектов: (владелец, номер) -> (ячейка, ключ) и множество загруженных ячеек
    fn layers_live(&self) -> (HashMap<(String, u32), (String, String)>, HashSet<String>) {
        let mut cells: HashMap<(usize, usize), String> = HashMap::new();
        let mut live = HashMap::new();
        for s in &self.r3.insts {
            if s.file == usize::MAX || s.num == 0 || s.marker && s.light.is_some() && live.contains_key(&(s.owner.clone(), s.num)) { continue; }
            let c = cells.entry((s.file, s.rec)).or_insert_with(|| self.cell_editor_id(s.file, s.rec)).clone();
            live.insert((s.owner.clone(), s.num), (c, inst_uid(s)));
        }
        (live, cells.into_values().collect())
    }

    /// после загрузки ячеек: сопоставить записи файла с объектами и обновить место уже разложенных
    pub fn layers_resolve(&mut self) {
        if self.r3.insts.is_empty() { return; }
        let (live, _) = self.layers_live();
        let l = &mut self.r3.layers;
        for (k, (c, u)) in live {
            if let Some(m) = l.pending.get_mut(&c) {
                if let Some(id) = m.remove(&u) {
                    if m.is_empty() { l.pending.remove(&c); }
                    l.set(k, id, c, u);
                    continue;
                }
            }
            if l.of.get(&k.0).map_or(false, |m| m.contains_key(&k.1)) { l.info.insert(k, (c, u)); }
        }
    }

    pub fn layers_save(&mut self) {
        let (live, cells) = self.layers_live();
        let b = self.r3.layers.to_bytes(self.layers_enc(), &live, &cells);
        let path = Self::layers_path();
        let res = mfrcs::fileio::atomic_write(&path, &b, None);
        match res {
            Ok(()) => self.log(if is_ru() { format!("Слои сохранены: {}", path.display()) } else { format!("Layers saved: {}", path.display()) }),
            Err(e) => { self.log(if is_ru() { format!("Слои не сохранены: {e}") } else { format!("Layers not saved: {e}") }); }
        }
    }

    /// поместить выбранные в Render Window объекты в слой (из прежнего слоя они уходят)
    pub fn layers_assign_sel(&mut self, id: usize) -> usize {
        if self.r3.layers.by_id(id).is_none() { return 0; }
        let targets = self.r3.sel_refs();
        let mut cells: HashMap<(usize, usize), String> = HashMap::new();
        let mut items = vec![];
        for &i in &targets {
            let s = &self.r3.insts[i];
            let c = cells.entry((s.file, s.rec)).or_insert_with(|| self.cell_editor_id(s.file, s.rec)).clone();
            items.push(((s.owner.clone(), s.num), c, inst_uid(s)));
        }
        let n = items.len();
        for (k, c, u) in items { self.r3.layers.set(k, id, c, u); }
        // в скрытом слое объекты нельзя выбрать: выделение с них снимается
        if self.r3.layers.by_id(id).map_or(false, |l| l.hidden) {
            let r3 = &mut self.r3;
            let keep: std::collections::BTreeSet<usize> = r3.sel.iter().copied().filter(|&i| r3.insts.get(i).map_or(false, |s| !r3.layers.hidden(s))).collect();
            r3.sel = keep;
        }
        n
    }

    /// выбрать в Render Window все загруженные объекты слоя (у скрытого слоя ничего не выбирается, как в CSSE)
    pub fn layers_select(&mut self, id: usize) {
        let r3 = &mut self.r3;
        if r3.layers.by_id(id).map_or(true, |l| l.hidden) { return; }
        let sel: std::collections::BTreeSet<usize> = (0..r3.insts.len()).filter(|&i| { let s = &r3.insts[i]; s.file != usize::MAX && r3.layers.layer_of(&s.owner, s.num).map_or(false, |l| l.id == id) }).collect();
        r3.sel_last = sel.iter().next_back().copied();
        r3.sel = sel;
    }

    /// Ctrl+N — скрыть/показать слой N, Shift+N — подсветка; две цифры подряд (до 0,4 с) — слои после 9-го
    pub fn layers_hotkeys(&mut self, ctx: &egui::Context, evs: &[egui::Event]) {
        let now = ctx.input(|i| i.time);
        for e in evs {
            // модификаторы берём из самого события: при быстром нажатии Ctrl уже отпущен к началу кадра
            let egui::Event::Key { key, physical_key, pressed: true, repeat: false, modifiers: mods, .. } = e else { continue };
            let Some(d) = digit(physical_key.unwrap_or(*key)) else { continue };
            if !(mods.ctrl || mods.shift) || mods.alt { continue; }
            let l = &mut self.r3.layers;
            if l.acc == 0 || l.acc_menu { l.acc_overlay = mods.shift; l.acc_menu = false; l.acc = 0; }
            l.acc = (l.acc * 10 + d).min(999);
            l.acc_t = now;
        }
        self.layers_tick(ctx, None);
    }

    /// завершение набора номера по таймеру; для меню Q возвращает выбранный слой
    pub fn layers_tick(&mut self, ctx: &egui::Context, menu: Option<&mut Option<usize>>) {
        let l = &mut self.r3.layers;
        if l.acc == 0 { return; }
        let now = ctx.input(|i| i.time);
        if now - l.acc_t < 0.4 { ctx.request_repaint_after(std::time::Duration::from_millis(60)); return; }
        let n = std::mem::take(&mut l.acc) as usize;
        if n == 0 || n > l.list.len() { return; }
        if l.acc_menu {
            l.acc_menu = false;
            if let Some(m) = menu { *m = Some(l.list[n - 1].id); }
            return;
        }
        let ov = l.acc_overlay;
        let ly = &mut l.list[n - 1];
        if ov { ly.overlay = !ly.overlay; } else { ly.hidden = !ly.hidden; }
        let hid = ly.hidden;
        if hid { let r3 = &mut self.r3; let keep = r3.sel.iter().copied().filter(|&i| r3.insts.get(i).map_or(false, |s| !r3.layers.hidden(s))).collect(); r3.sel = keep; }
        ctx.request_repaint();
    }

    pub fn layers_dialog(&mut self, ui: &mut egui::Ui) -> bool {
        let ru = is_ru();
        if !self.r3.layers.loaded { self.layers_load(); }
        let dark = ui.visuals().dark_mode;
        let full = ui.available_rect_before_wrap();
        let (pad, bh, rh) = (4.0f32, 24.0f32, 22.0f32);
        let mut act_save = false; let mut act_add = false; let mut act_del = false; let mut act_help = false;
        // панель кнопок
        let mut x = full.min.x + pad;
        let y = full.min.y + pad;
        for (k, tip) in [(0u8, tl("Save current layer configuration")), (1, tl("Create a new layer")), (2, tl("Delete selected layer"))] {
            let rc = Rect::from_min_size(Pos2::new(x, y), Vec2::new(bh, bh));
            let en = k != 2 || self.r3.layers.row.and_then(|r| self.r3.layers.list.get(r)).map_or(false, |l| l.id != HIDDEN_ID);
            let r = ui.allocate_rect(rc, if en { Sense::click() } else { Sense::hover() }).on_hover_text(tip);
            if r.hovered() && en { ui.painter().rect_filled(rc, 2.0, ui.visuals().widgets.hovered.weak_bg_fill); }
            icon(ui.painter(), rc, k, en, dark);
            if r.clicked() { match k { 0 => act_save = true, 1 => act_add = true, _ => act_del = true } }
            x += bh + 2.0;
        }
        let hrc = Rect::from_min_size(Pos2::new(full.max.x - pad - bh, y), Vec2::new(bh, bh));
        let r = ui.allocate_rect(hrc, Sense::click()).on_hover_text(tl("Open Help and Documentation"));
        if r.hovered() { ui.painter().rect_filled(hrc, 2.0, ui.visuals().widgets.hovered.weak_bg_fill); }
        ui.painter().text(hrc.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(17.0), Color32::from_rgb(30, 90, 220));
        if r.clicked() { act_help = true; }
        // таблица
        let top = y + bh + pad;
        let ask_h = if self.r3.layers.ask.is_some() { 58.0 } else { 0.0 };
        let list_rc = Rect::from_min_max(Pos2::new(full.min.x, top), Pos2::new(full.max.x, full.max.y - bh - ask_h));
        let (wc, wv, wo) = if ru { (44.0f32, 52.0f32, 76.0f32) } else { (44.0f32, 50.0f32, 56.0f32) };
        let wn = (list_rc.width() - wc - wv - wo).max(50.0);
        let cols = [wn, wc, wv, wo];
        let p = ui.painter().clone();
        p.rect_filled(list_rc, 0.0, ui.visuals().extreme_bg_color);
        let grid = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let txt = ui.visuals().text_color();
        let heads = [tl("Name"), tl("Color"), tl("Visible"), tl("Overlay")];
        let mut cx = list_rc.min.x;
        for (i, h) in heads.iter().enumerate() {
            let hr = Rect::from_min_size(Pos2::new(cx, list_rc.min.y), Vec2::new(cols[i], rh));
            p.rect_filled(hr, 0.0, ui.visuals().widgets.inactive.bg_fill);
            p.rect_stroke(hr, 0.0, Stroke::new(1.0, grid), egui::StrokeKind::Inside);
            p.text(Pos2::new(hr.min.x + 5.0, hr.center().y), egui::Align2::LEFT_CENTER, *h, egui::FontId::proportional(13.0), txt);
            cx += cols[i];
        }
        let mut open_ctx: Option<usize> = None;
        let mut dbl: Option<usize> = None;
        let n = self.r3.layers.list.len();
        let mut changed_vis = false;
        let rows_rc = Rect::from_min_max(Pos2::new(list_rc.min.x, list_rc.min.y + rh), list_rc.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(rows_rc), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for i in 0..n {
                    let (rc, resp) = ui.allocate_exact_size(Vec2::new(rows_rc.width(), rh), Sense::click());
                    let sel = self.r3.layers.row == Some(i);
                    let p = ui.painter().clone();
                    if sel { p.rect_filled(rc, 0.0, ui.visuals().selection.bg_fill); }
                    let mut cx = rc.min.x;
                    let cell = |k: usize, cx: f32| Rect::from_min_size(Pos2::new(cx, rc.min.y), Vec2::new(cols[k], rh));
                    let r_name = cell(0, cx); cx += cols[0];
                    let r_col = cell(1, cx); cx += cols[1];
                    let r_vis = cell(2, cx); cx += cols[2];
                    let r_ov = cell(3, cx);
                    for r in [r_name, r_col, r_vis, r_ov] { p.rect_stroke(r, 0.0, Stroke::new(1.0, grid), egui::StrokeKind::Inside); }
                    let ly = self.r3.layers.list[i].clone();
                    let tc = if sel { ui.visuals().selection.stroke.color } else { txt };
                    let renaming = self.r3.layers.rename.as_ref().map_or(false, |x| x.0 == i);
                    if renaming {
                        let mut done = false;
                        let mut cancel = false;
                        ui.scope_builder(egui::UiBuilder::new().max_rect(r_name.shrink(1.0)), |ui| {
                            let (_, txt_r, focus) = self.r3.layers.rename.as_mut().unwrap();
                            let te = ui.add(egui::TextEdit::singleline(txt_r).desired_width(r_name.width() - 4.0));
                            if *focus { te.request_focus(); *focus = false; }
                            if te.lost_focus() { if ui.input(|i| i.key_pressed(egui::Key::Escape)) { cancel = true; } else { done = true; } }
                        });
                        if done || cancel {
                            let (_, t, _) = self.r3.layers.rename.take().unwrap();
                            let t = t.trim().to_string();
                            if done && !t.is_empty() && !self.r3.layers.list.iter().enumerate().any(|(j, l)| j != i && l.name == t) { self.r3.layers.list[i].name = t; }
                        }
                    } else {
                        p.text(Pos2::new(r_name.min.x + 5.0, rc.center().y), egui::Align2::LEFT_CENTER, format!("{}: {}", i + 1, ly.name), egui::FontId::proportional(13.0), tc);
                    }
                    // цвет: щелчок открывает выбор цвета
                    let sw = r_col.shrink2(Vec2::new(6.0, 5.0));
                    let mut c = ly.col;
                    ui.scope_builder(egui::UiBuilder::new().max_rect(sw), |ui| {
                        ui.spacing_mut().interact_size = sw.size();
                        if ui.color_edit_button_rgb(&mut c).changed() { self.r3.layers.list[i].col = c; }
                    });
                    // флажки
                    for (k, r, on) in [(0, r_vis, !ly.hidden), (1, r_ov, ly.overlay)] {
                        let b = Rect::from_center_size(r.center(), Vec2::splat(13.0));
                        let cr = ui.interact(r, ui.id().with(("ly_cb", i, k)), Sense::click());
                        p.rect_filled(b, 2.0, ui.visuals().widgets.inactive.bg_fill);
                        p.rect_stroke(b, 2.0, Stroke::new(1.0, if cr.hovered() { txt } else { grid }), egui::StrokeKind::Inside);
                        if on { p.line_segment([b.min + Vec2::new(3.0, 6.5), b.min + Vec2::new(5.5, 9.5)], Stroke::new(1.7, txt)); p.line_segment([b.min + Vec2::new(5.5, 9.5), b.min + Vec2::new(10.5, 3.0)], Stroke::new(1.7, txt)); }
                        if cr.clicked() {
                            let l = &mut self.r3.layers.list[i];
                            if k == 0 { l.hidden = !l.hidden; } else { l.overlay = !l.overlay; }
                            self.r3.layers.row = Some(i);
                            changed_vis = true;
                        }
                    }
                    if resp.clicked() { self.r3.layers.row = Some(i); }
                    if resp.double_clicked() { dbl = Some(i); }
                    if resp.secondary_clicked() { self.r3.layers.row = Some(i); open_ctx = Some(i); }
                    if open_ctx == Some(i) || ui.memory(|m| m.is_popup_open(ui.id().with(("ly_ctx", i)))) {}
                    let pid = ui.id().with(("ly_ctx", i));
                    if open_ctx == Some(i) { ui.memory_mut(|m| m.open_popup(pid)); }
                    egui::popup::popup_below_widget(ui, pid, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                        ui.set_min_width(190.0);
                        if ui.button(tl("Rename")).clicked() { self.r3.layers.rename = Some((i, ly.name.clone(), true)); }
                        if ui.add_enabled(ly.id != HIDDEN_ID, egui::Button::new(tl("Delete"))).clicked() { self.r3.layers.ask = Some(Ask::Delete(ly.id)); }
                        ui.separator();
                        if ui.add_enabled(!ly.hidden, egui::Button::new(tl("Select objects"))).clicked() { self.layers_select(ly.id); }
                        if ui.add_enabled(!self.r3.sel.is_empty(), egui::Button::new(tl("Assign selected objects"))).clicked() { self.layers_assign_sel(ly.id); }
                        if ui.button(tl("Clear layer")).clicked() { self.r3.layers.ask = Some(Ask::Clear(ly.id)); }
                    });
                }
            });
        });
        let _ = changed_vis;
        p.rect_stroke(list_rc, 0.0, Stroke::new(1.0, grid), egui::StrokeKind::Inside);
        if let Some(i) = dbl { if self.r3.layers.rename.is_none() { if let Some(id) = self.r3.layers.list.get(i).map(|l| l.id) { self.layers_select(id); } } }
        // Delete: удалить выбранный слой (когда окно под мышью и не идёт ввод)
        if ui.rect_contains_pointer(full) && !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Delete)) { act_del = true; }
        if act_del {
            match self.r3.layers.row.and_then(|r| self.r3.layers.list.get(r)).map(|l| l.id) {
                Some(HIDDEN_ID) => self.r3.layers.ask = Some(Ask::Note(tl("Cannot delete Hidden layer.").to_string())),
                Some(id) => self.r3.layers.ask = Some(Ask::Delete(id)),
                None => {}
            }
        }
        if act_add {
            match self.r3.layers.next_id() {
                Some(id) if self.r3.layers.list.len() < MAX_LAYERS => {
                    let mut seed = (ui.input(|i| i.time) * 1e6) as u64 ^ 0x9E37_79B9_7F4A_7C15;
                    let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 40) as f32 / (1u64 << 24) as f32 };
                    let col = [rnd(), rnd(), rnd()];
                    let mut name = format!("Layer {id}");
                    let mut k = 2;
                    while self.r3.layers.list.iter().any(|l| l.name == name) { name = format!("Layer {id} ({k})"); k += 1; }
                    self.r3.layers.list.push(Layer { id, name, col, hidden: false, overlay: false });
                    self.r3.layers.row = Some(self.r3.layers.list.len() - 1);
                }
                _ => self.r3.layers.ask = Some(Ask::Note(tl("Maximum of 32 layers reached.").to_string())),
            }
        }
        if act_save {
            if Self::layers_path().exists() { self.r3.layers.ask = Some(Ask::Overwrite); } else { self.layers_save(); }
        }
        if act_help { self.open_dlg("Layer Manager Help", [560.0, 600.0], Kind::Info(layers_help())); }
        // вопрос
        if let Some(a) = self.r3.layers.ask.clone() {
            let arc = Rect::from_min_max(Pos2::new(full.min.x + pad, full.max.y - bh - ask_h + 4.0), Pos2::new(full.max.x - pad, full.max.y - bh - 2.0));
            ui.painter().rect_filled(arc, 3.0, ui.visuals().faint_bg_color);
            let name = |id: usize| self.r3.layers.by_id(id).map(|l| l.name.clone()).unwrap_or_default();
            let q = match &a {
                Ask::Overwrite => tl("Overwrite existing layers configuration?").to_string(),
                Ask::Delete(id) => if ru { format!("Удалить слой «{}»? Отменить нельзя", name(*id)) } else { format!("Delete layer '{}'? This cannot be undone", name(*id)) },
                Ask::Clear(id) => if ru { format!("Убрать все объекты из слоя «{}»? Отменить нельзя", name(*id)) } else { format!("Remove all objects from layer '{}'? This cannot be undone", name(*id)) },
                Ask::Note(s) => s.clone(),
            };
            let mut yes = false; let mut no = false;
            ui.scope_builder(egui::UiBuilder::new().max_rect(arc.shrink(4.0)), |ui| {
                ui.add(egui::Label::new(q).wrap());
                ui.horizontal(|ui| {
                    if matches!(a, Ask::Note(_)) { if ui.button("OK").clicked() { no = true; } }
                    else { if ui.button(tl("Yes")).clicked() { yes = true; } if ui.button(tl("No")).clicked() { no = true; } }
                });
            });
            if yes {
                match a { Ask::Overwrite => self.layers_save(), Ask::Delete(id) => self.r3.layers.delete(id), Ask::Clear(id) => self.r3.layers.clear(id), Ask::Note(_) => {} }
                self.r3.layers.ask = None;
            }
            if no { self.r3.layers.ask = None; }
        }
        // строка состояния
        let st = match self.r3.layers.row.and_then(|r| self.r3.layers.list.get(r)) { Some(l) => format!("{} {}", tl("Objects:"), self.r3.layers.count(l.id)), None => format!("{} -", tl("Objects:")) };
        ui.painter().text(Pos2::new(full.min.x + pad, full.max.y - bh / 2.0), egui::Align2::LEFT_CENTER, st, egui::FontId::proportional(13.0), txt);
        ui.allocate_rect(full, Sense::hover());
        false
    }
}

fn digit(k: egui::Key) -> Option<u32> {
    use egui::Key::*;
    Some(match k { Num0 => 0, Num1 => 1, Num2 => 2, Num3 => 3, Num4 => 4, Num5 => 5, Num6 => 6, Num7 => 7, Num8 => 8, Num9 => 9, _ => return None })
}
pub fn digit_key(k: egui::Key) -> Option<u32> { digit(k) }

fn layers_help() -> Vec<String> {
    let t = if is_ru() {
        "Слои (Layers)\n\nВ окне:\n- Кнопки сверху: сохранить слои, добавить слой, удалить выбранный слой.\n- Щелчок по цвету меняет цвет подсветки слоя.\n- Флажки: Visible (виден) и Overlay (подсветка цветом).\n- Щелчок по слою выбирает его, внизу видно число объектов.\n- Delete удаляет выбранный слой (слой 1: Hidden удалить нельзя).\n- Двойной щелчок выбирает в Render Window все загруженные объекты слоя.\n\nПКМ по слою:\n- Rename / Delete: переименовать / удалить слой.\n- Select objects: выбрать объекты слоя.\n- Assign selected objects: поместить выбранные объекты в этот слой.\n- Clear layer: убрать все объекты из слоя.\n\nКлавиши в Render Window:\n- Ctrl + [0-9]: скрыть/показать слой N.\n- Shift + [0-9]: включить/выключить подсветку слоя N.\n- Q > L > [0-9]: поместить выбранные объекты в слой N через меню Q.\n(Две цифры подряд — слои после 9-го.)\n\nСкрытый слой с подсветкой виден полупрозрачным, но его объекты нельзя выбрать.\nСлои хранятся в csse_layers.toml рядом с MFRCS.exe, в том же виде, что у CSSE. Записываются только кнопкой сохранения.\nДокументация CSSE: https://mwse.github.io/MWSE/references/general/csse/"
    } else {
        "Layer Manager Help\n\nUI Actions:\n- Use the buttons to save, add or delete layers, respectively.\n- Click color swatch to change layer overlay color.\n- Toggle visibility and overlay via checkboxes.\n- Left-click a layer name to select it and view object count in status bar.\n- Press 'DELETE' key to delete selected layer.\n- Double-click a layer name to select all objects from this layer that are currently being rendered.\n\nRight-Click Menu (on a layer entry):\n- Rename/Delete: Manage the layer entry.\n- Select objects: Selects all objects assigned to this layer.\n- Assign selected objects: Assigns currently selected objects to this layer.\n- Clear layer: Removes all objects from this layer.\n\nHotkeys (Render Window):\n- Ctrl + [0-9]: Toggle visibility of layer N.\n- Shift + [0-9]: Toggle color overlay of layer N.\n- Q > L > [0-9]: Move selected objects to layer N via the Quick Menu.\n(Note: Press two numbers quickly to access layers beyond 9)\n\nA hidden layer with overlay is drawn semi-transparent; its objects cannot be selected.\nLayers are stored in csse_layers.toml next to MFRCS.exe, in the same format as CSSE. They are written only by the Save button.\nCSSE documentation: https://mwse.github.io/MWSE/references/general/csse/"
    };
    t.lines().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toml_roundtrip() {
        let src = b"[Hidden]\nlayer_id = 0\nhidden = true\noverlay = false\nlayer_rgb = [ 0.0, 1.0, 0.4 ]\n[Hidden.cellRefs]\n\"Seyda Neen (-2, -10)\" = [\"ex_common_lighthouse(-11264.00,-73216.00,1040.00)(0.00,0.00,1.57)\"]\n\n[\"Layer 1\"]\nlayer_id = 1\nhidden = false\noverlay = true\nlayer_rgb = [0.5, 0.25, 0.75]\ncellRefs = { \"\xc1\xe0\xeb\xec\xee\xf0\xe0\" = [ \"a(1.00,2.00,3.00)(0.00,0.00,0.00)\", ] }\n";
        let mut l = Layers::default();
        assert_eq!(l.load_bytes(src, encoding_rs::WINDOWS_1251).unwrap(), 2);
        assert_eq!(l.list[0].col, [0.0, 0.4, 1.0]);
        assert!(l.list[1].overlay);
        assert_eq!(l.pending.get("Балмора").map(|m| m.len()), Some(1));
        assert_eq!(l.pending["Seyda Neen (-2, -10)"].values().next(), Some(&0));
        let out = l.to_bytes(encoding_rs::WINDOWS_1251, &HashMap::new(), &HashSet::new());
        let mut l2 = Layers::default();
        l2.load_bytes(&out, encoding_rs::WINDOWS_1251).unwrap();
        assert_eq!(l.list, l2.list);
        assert_eq!(l.pending, l2.pending);
        let needle: &[u8] = b"\"\xc1\xe0\xeb\xec\xee\xf0\xe0\" = [";
        assert!(out.windows(needle.len()).any(|w| w == needle));
    }
    #[test]
    fn uid_fmt() { assert_eq!(p3([-0.001, 1.005, 12345.678]), "(-0.00,1.00,12345.68)"); }
}
