//! Путевая сетка (PGRD): точки и рёбра, разбор из json записи и сборка обратно.
//! Связи в файле хранятся списком у каждой точки (ребро записано у обоих концов), в json они лежат base64 из u32.
use serde_json::{json, Value};
use std::collections::BTreeSet;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_enc(b: &[u8]) -> String {
    let mut o = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(B64[(n >> 18) as usize & 63] as char);
        o.push(B64[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    o
}

fn b64_dec(s: &str) -> Vec<u8> {
    let mut o = vec![];
    let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes() {
        let Some(v) = B64.iter().position(|&x| x == ch) else { continue };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; o.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    o
}

#[derive(Clone, Debug, Default)]
pub struct PGrid {
    /// сетка экстерьера; у интерьера (0, 0) и ext = false
    pub ext: bool,
    pub grid: (i32, i32),
    /// имя ячейки (NAME записи)
    pub name: String,
    /// запись-источник (файл, запись), если сетка уже есть в загруженных файлах
    pub src: Option<(usize, usize)>,
    pub gran: u16,
    pub pts: Vec<[i32; 3]>,
    pub auto: Vec<u8>,
    pub edges: BTreeSet<(u32, u32)>,
    pub flags: Value,
}

impl PGrid {
    pub fn validate(&self) -> Result<(), String> {
        if self.pts.len() > u16::MAX as usize { return Err("PGRD: more than 65535 points".into()); }
        let mut counts = vec![0usize; self.pts.len()];
        for &(a, b) in &self.edges {
            if a == b || a as usize >= counts.len() || b as usize >= counts.len() { return Err("PGRD: invalid edge".into()); }
            counts[a as usize] += 1; counts[b as usize] += 1;
        }
        if counts.iter().any(|&n| n > u8::MAX as usize) { return Err("PGRD: more than 255 connections at a point".into()); }
        Ok(())
    }

    pub fn connected_points(&self) -> Vec<bool> {
        let mut connected = vec![false; self.pts.len()];
        for &(a, b) in &self.edges {
            let (a, b) = (a as usize, b as usize);
            if a != b && a < connected.len() && b < connected.len() {
                connected[a] = true;
                connected[b] = true;
            }
        }
        connected
    }

    /// число несвязанных между собой сетей (связных кусков) в сетке
    pub fn components(&self) -> usize {
        let n = self.pts.len();
        let mut p: Vec<usize> = (0..n).collect();
        fn find(p: &mut Vec<usize>, mut x: usize) -> usize { while p[x] != x { p[x] = p[p[x]]; x = p[x]; } x }
        for &(a, b) in &self.edges {
            let (a, b) = (a as usize, b as usize);
            if a < n && b < n { let (ra, rb) = (find(&mut p, a), find(&mut p, b)); if ra != rb { p[ra] = rb; } }
        }
        (0..n).filter(|&i| find(&mut p, i) == i).count()
    }

    pub fn new(ext: bool, grid: (i32, i32), name: &str) -> PGrid {
        PGrid { ext, grid, name: name.to_string(), src: None, gran: 1024, pts: vec![], auto: vec![], edges: BTreeSet::new(), flags: Value::String(String::new()) }
    }

    pub fn from_json(v: &Value, ext: bool, src: Option<(usize, usize)>) -> Option<PGrid> {
        let name = v.get("cell")?.as_str()?.to_string();
        let g = v.get("data")?.get("grid")?.as_array()?;
        let grid = (g.first()?.as_i64()? as i32, g.get(1)?.as_i64()? as i32);
        let gran = v.get("data")?.get("granularity").and_then(|x| x.as_u64()).unwrap_or(1024) as u16;
        let mut pts = vec![];
        let mut auto = vec![];
        let mut counts = vec![];
        for p in v.get("points").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
            let l = p.get("location")?.as_array()?;
            pts.push([l.first()?.as_i64()? as i32, l.get(1)?.as_i64()? as i32, l.get(2)?.as_i64()? as i32]);
            auto.push(p.get("auto_generated").and_then(|x| x.as_u64()).unwrap_or(0) as u8);
            counts.push(p.get("connection_count").and_then(|x| x.as_u64()).unwrap_or(0) as usize);
        }
        let conn: Vec<u32> = match v.get("connections") {
            Some(Value::String(s)) => b64_dec(s).get(4..).unwrap_or(&[]).chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
            Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect(),
            _ => vec![],
        };
        let mut edges = BTreeSet::new();
        let mut at = 0;
        for (i, c) in counts.iter().enumerate() {
            for k in 0..*c {
                let Some(&j) = conn.get(at + k) else { break };
                if (j as usize) < pts.len() && j as usize != i { edges.insert((i.min(j as usize) as u32, i.max(j as usize) as u32)); }
            }
            at += c;
        }
        Some(PGrid { ext, grid, name, src, gran, pts, auto, edges, flags: v.get("flags").cloned().unwrap_or(Value::String(String::new())) })
    }

    /// json записи PathGrid; base - прежний json записи (его лишние поля сохраняются)
    pub fn to_json(&self, base: Option<&Value>) -> Value {
        let n = self.pts.len();
        let mut nb: Vec<Vec<u32>> = vec![vec![]; n];
        for &(a, b) in &self.edges { if (a as usize) < n && (b as usize) < n { nb[a as usize].push(b); nb[b as usize].push(a); } }
        for l in nb.iter_mut() { l.sort_unstable(); }
        let points: Vec<Value> = (0..n).map(|i| json!({"location": self.pts[i], "auto_generated": self.auto.get(i).copied().unwrap_or(0), "connection_count": nb[i].len()})).collect();
        let cnt: u32 = nb.iter().map(|l| l.len() as u32).sum();
        let bytes: Vec<u8> = cnt.to_le_bytes().into_iter().chain(nb.iter().flatten().flat_map(|x| x.to_le_bytes())).collect();
        let mut v = base.cloned().unwrap_or_else(|| json!({"type": "PathGrid", "flags": self.flags}));
        v["cell"] = Value::String(self.name.clone());
        v["data"] = json!({"grid": [self.grid.0, self.grid.1], "granularity": self.gran, "point_count": n});
        v["points"] = Value::Array(points);
        v["connections"] = Value::String(b64_enc(&bytes));
        v
    }

    /// начало координат точек: у экстерьера точки заданы от угла ячейки
    pub fn origin(&self) -> [f32; 3] { if self.ext { [self.grid.0 as f32 * 8192.0, self.grid.1 as f32 * 8192.0, 0.0] } else { [0.0; 3] } }

    pub fn world(&self, i: usize) -> [f32; 3] {
        let o = self.origin();
        let p = self.pts[i];
        [o[0] + p[0] as f32, o[1] + p[1] as f32, o[2] + p[2] as f32]
    }

    pub fn toggle_edge(&mut self, a: u32, b: u32) -> bool {
        if a == b { return false; }
        let k = (a.min(b), a.max(b));
        if !self.edges.remove(&k) { self.edges.insert(k); true } else { false }
    }

    /// удалить точку: рёбра пересчитываются, номера старших точек сдвигаются
    pub fn remove_point(&mut self, i: usize) {
        if i >= self.pts.len() { return; }
        self.pts.remove(i);
        if i < self.auto.len() { self.auto.remove(i); }
        let i = i as u32;
        self.edges = self.edges.iter().filter(|&&(a, b)| a != i && b != i).map(|&(a, b)| (if a > i { a - 1 } else { a }, if b > i { b - 1 } else { b })).collect();
    }

    pub fn add_point(&mut self, world: [f32; 3]) -> usize {
        let o = self.origin();
        self.pts.push([(world[0] - o[0]).round() as i32, (world[1] - o[1]).round() as i32, (world[2] - o[2]).round() as i32]);
        self.auto.push(0);
        self.pts.len() - 1
    }

    pub fn set_world(&mut self, i: usize, w: [f32; 3]) {
        let o = self.origin();
        if let Some(p) = self.pts.get_mut(i) { *p = [(w[0] - o[0]).round() as i32, (w[1] - o[1]).round() as i32, (w[2] - o[2]).round() as i32]; }
        if let Some(a) = self.auto.get_mut(i) { *a = 0; }
    }
}
