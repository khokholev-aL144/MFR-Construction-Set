//! Правка высот ландшафта в окне рендера (форма «Landscape Edit Settings»): кисть с радиусом и спадом, выравнивание и сглаживание.
//! Правки копятся в рабочих копиях высот ячеек и сразу видны; в плагин (запись LAND: VHGT и VNML) пишутся при выключении режима.
use super::r3math::*;
use super::render::{LandSnap, R3};
use super::ui::{App, Kind};
use super::widgets as w;
use eframe::egui::{Pos2, Vec2};
use mfrcs::core::PluginFile;
use serde_json::Value;

pub struct Stroke { pub center: V3, pub anchor_h: f32, pub last: Pos2, pub last_pt: V3 }

pub struct LandIn { pub lp: bool, pub lr: bool, pub b_pri: bool, pub rp: bool, pub rr: bool, pub b_sec: bool, pub ptr: Pos2, pub pdelta: Vec2, pub ray_any: Option<(V3, V3)>, pub ctrl: bool }

const STEP: f32 = 128.0;

/// LTEX файла a: (значение VTEX = INTV + 1, ID)
fn act_ltex(files: &[PluginFile], a: usize) -> Vec<(u16, String)> {
    let Some(f) = files.get(a) else { return vec![] };
    let mut out = vec![];
    for (ri, r) in f.recs.iter().enumerate().skip(1) {
        if &r.tag != b"LTEX" || r.hidden || r.deleted() { continue; }
        if let Some(d) = super::tools::subs_of(f.raw(ri)).into_iter().find(|(t, _)| *t == b"INTV").map(|(_, d)| d) {
            if d.len() >= 4 { out.push(((u32::from_le_bytes([d[0], d[1], d[2], d[3]]) + 1) as u16, r.id.clone())); }
        }
    }
    out
}
/// сколько мировых единиц высоты даёт один пиксель движения мыши при подъёме и опускании
const PER_PX: f32 = 8.0;

/// нормаль вершины по высотам ячейки (в краевых вершинах - односторонняя разность)
pub fn normal_at(h: &[f32], x: usize, y: usize) -> V3 {
    let g = |x: usize, y: usize| h[y * 65 + x];
    let (x0, x1) = (x.saturating_sub(1), (x + 1).min(64));
    let (y0, y1) = (y.saturating_sub(1), (y + 1).min(64));
    let dx = (g(x1, y) - g(x0, y)) / ((x1 - x0) as f32 * STEP);
    let dy = (g(x, y1) - g(x, y0)) / ((y1 - y0) as f32 * STEP);
    norm([-dx, -dy, 1.0])
}

pub(super) fn decode_heights(raw: &[u8]) -> Option<Vec<f32>> {
    let d = super::tools::subs_of(raw).into_iter().find(|(t, _)| *t == b"VHGT").map(|(_, d)| d)?;
    if d.len() < 4 + 4225 { return None; }
    let hoff = f32::from_le_bytes([d[0], d[1], d[2], d[3]]);
    let mut h = vec![0f32; 65 * 65];
    let mut row = hoff;
    for y in 0..65 {
        row += d[4 + y * 65] as i8 as f32;
        h[y * 65] = row * 8.0;
        let mut c = row;
        for x in 1..65 { c += d[4 + y * 65 + x] as i8 as f32; h[y * 65 + x] = c * 8.0; }
    }
    Some(h)
}

/// высоты ячейки обратно в VHGT: смещение и знаковые байты разностей (ошибка округления переносится дальше, как в игре).
/// Третье значение — разность не поместилась в байт и рельеф записан с обрезкой.
fn encode_heights(h: &[f32], hoff: f32) -> (f32, Vec<u8>, bool) {
    let r = |i: usize| h[i] / 8.0;
    let mut out = vec![0u8; 4225];
    let mut clipped = false;
    let mut step = |v: f32| { let d = v.round(); clipped |= !(-128.0..=127.0).contains(&d); d.clamp(-128.0, 127.0) };
    let mut a_row = hoff;
    for y in 0..65 {
        let d = step(r(y * 65) - a_row);
        out[y * 65] = d as i8 as u8; a_row += d;
        let mut a = a_row;
        for x in 1..65 { let d = step(r(y * 65 + x) - a); out[y * 65 + x] = d as i8 as u8; a += d; }
    }
    (hoff, out, clipped)
}

fn encode_normals(h: &[f32]) -> Vec<u8> {
    let mut v = Vec::with_capacity(12675);
    for y in 0..65 { for x in 0..65 { let n = normal_at(h, x, y); for k in 0..3 { v.push((n[k] * 127.0).round().clamp(-127.0, 127.0) as i8 as u8); } } }
    v
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len() / 3 * 4 + 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char); s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

impl R3 {
    fn land_capture(&self) -> LandSnap { LandSnap { over: self.land_over.clone(), col: self.land_col.clone(), tex: self.land_tex.clone(), dh: self.land_dh.clone(), dirty: self.land_dirty.clone() } }

    /// вернуть состояние из снимка и перестроить все затронутые ячейки
    fn land_apply(&mut self, s: LandSnap) {
        let mut keys: Vec<(i32, i32)> = self.land_over.keys().chain(self.land_col.keys()).chain(self.land_tex.keys()).chain(s.over.keys()).chain(s.col.keys()).chain(s.tex.keys()).cloned().collect();
        keys.sort(); keys.dedup();
        self.land_over = s.over; self.land_col = s.col; self.land_tex = s.tex; self.land_dh = s.dh; self.land_dirty = s.dirty;
        self.queue_cells(&keys);
    }

    pub fn land_undo(&mut self) { if let Some(s) = self.land_hist.pop() { let cur = self.land_capture(); self.land_redo.push(cur); self.land_apply(s); } }
    pub fn land_redo_step(&mut self) { if let Some(s) = self.land_redo.pop() { let cur = self.land_capture(); self.land_hist.push(cur); self.land_apply(s); } }

    /// рабочая копия высот ячейки (создаётся из записи LAND); false, если у ячейки нет ландшафта
    fn land_cell(&mut self, files: &[PluginFile], g: (i32, i32)) -> bool {
        if self.land_over.contains_key(&g) { return true; }
        let Some(&(f, r)) = self.land_src.get(&g) else { return false };
        let Some(h) = decode_heights(files[f].raw(r)) else { return false };
        self.land_over.insert(g, h);
        true
    }

    /// ячейки, которым принадлежит вершина (на границе их две или четыре)
    fn vtx_owners(vx: i32, vy: i32) -> Vec<((i32, i32), usize, usize)> {
        let (cx, cy) = (vx.div_euclid(64), vy.div_euclid(64));
        let (x, y) = ((vx - cx * 64) as usize, (vy - cy * 64) as usize);
        let mut xs = vec![(cx, x)]; if x == 0 { xs.push((cx - 1, 64)); }
        let mut ys = vec![(cy, y)]; if y == 0 { ys.push((cy - 1, 64)); }
        let mut o = vec![];
        for &(gx, x) in &xs { for &(gy, y) in &ys { o.push(((gx, gy), x, y)); } }
        o
    }

    fn land_vtx(&self, vx: i32, vy: i32) -> Option<f32> {
        Self::vtx_owners(vx, vy).into_iter().find_map(|(g, x, y)| self.land_over.get(&g).map(|h| h[y * 65 + x]))
    }

    fn land_set_vtx(&mut self, vx: i32, vy: i32, v: f32) {
        for (g, x, y) in Self::vtx_owners(vx, vy) {
            if let Some(h) = self.land_over.get_mut(&g) {
                h[y * 65 + x] = v;
                if !self.land_dirty.contains(&g) { self.land_dirty.push(g); }
                if !self.land_dh.contains(&g) { self.land_dh.push(g); }
            }
        }
    }

    /// один шаг кисти вокруг точки c
    fn land_brush(&mut self, files: &[PluginFile], c: V3, mode: u8, dh: f32, anchor_h: f32) {
        let ls = self.ls.clone();
        let rad = ls.radius.max(0.5) * STEP;
        let inner = rad * (1.0 - (ls.falloff / 100.0).clamp(0.0, 1.0));
        let (x0, x1) = (((c[0] - rad) / STEP).floor() as i32 - 1, ((c[0] + rad) / STEP).ceil() as i32 + 1);
        let (y0, y1) = (((c[1] - rad) / STEP).floor() as i32 - 1, ((c[1] + rad) / STEP).ceil() as i32 + 1);
        for vy in y0..=y1 { for vx in x0..=x1 {
            for (g, _, _) in Self::vtx_owners(vx, vy) { self.land_cell(files, g); }
        } }
        let mut changes: Vec<(i32, i32, f32)> = vec![];
        for vy in y0..=y1 { for vx in x0..=x1 {
            let d = ((vx as f32 * STEP - c[0]).powi(2) + (vy as f32 * STEP - c[1]).powi(2)).sqrt();
            if d > rad { continue; }
            let w = if d <= inner { 1.0 } else { ((rad - d) / (rad - inner).max(1.0)).clamp(0.0, 1.0) };
            let Some(h) = self.land_vtx(vx, vy) else { continue };
            let nh = match mode {
                1 => h + (anchor_h - h) * w * (0.4 * self.land_sensitivity).min(1.),
                2 => {
                    let nb: Vec<f32> = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter_map(|(a, b)| self.land_vtx(vx + a, vy + b)).collect();
                    if nb.is_empty() { h } else { let avg = (nb.iter().sum::<f32>() + h) / (nb.len() as f32 + 1.0); h + (avg - h) * w * (0.6 * self.land_sensitivity).min(1.) }
                }
                _ => h + dh * w,
            };
            if (nh - h).abs() > 1e-4 { changes.push((vx, vy, nh)); }
        } }
        let mut touched: Vec<(i32, i32)> = vec![];
        for (vx, vy, v) in changes {
            self.land_set_vtx(vx, vy, v);
            for (g, _, _) in Self::vtx_owners(vx, vy) { if !touched.contains(&g) { touched.push(g); } }
        }
        if !touched.is_empty() { self.land_changed = true; }
        for g in touched { if self.land_over.contains_key(&g) && !self.land_q.contains(&g) { self.land_q.push_back(g); self.loading = true; } }
    }

    fn land_col_cell(&mut self, files: &[PluginFile], g: (i32, i32)) -> bool {
        if self.land_col.contains_key(&g) { return true; }
        let Some(&(f, r)) = self.land_src.get(&g) else { return false };
        let c = super::tools::subs_of(files[f].raw(r)).into_iter().find(|(t, _)| *t == b"VCLR").map(|(_, d)| d.to_vec()).filter(|d| d.len() >= 12675).map(|d| d[..12675].to_vec()).unwrap_or_else(|| vec![255u8; 12675]);
        self.land_col.insert(g, c);
        true
    }

    /// номер текстуры с этим ID в счёте активного плагина. Номер VTEX в игре ищется в LTEX того же плагина,
    /// где лежит LAND (так делают и Morrowind, и OpenMW), поэтому текстуре из другого файла даём свободный номер,
    /// а при записи ландшафта копируем её LTEX в активный плагин под этим номером (как TES CS)
    pub(super) fn land_act_val(&mut self, files: &[PluginFile], id: &str) -> u16 {
        let Some(a) = self.land_active.filter(|&a| a < files.len()) else { return 0 };
        if let Some(e) = self.land_act.iter().find(|e| e.1.eq_ignore_ascii_case(id)) { return e.0; }
        // таблица файла могла измениться (кнопка «Добавить текстуру»): перечитываем, не теряя ещё не записанные
        let mut t = act_ltex(files, a);
        for e in &self.land_act { if self.land_act_new.contains(&e.0) && !t.iter().any(|x| x.0 == e.0) { t.push(e.clone()); } }
        self.land_act = t;
        if let Some(e) = self.land_act.iter().find(|e| e.1.eq_ignore_ascii_case(id)) { return e.0; }
        let v = self.land_act.iter().map(|e| e.0).max().unwrap_or(0).saturating_add(1);
        self.land_act.push((v, id.to_string()));
        self.land_act_new.push(v);
        v
    }

    /// следующий свободный индекс LTEX активного плагина (с учётом ещё не записанных)
    pub(super) fn land_next_index(&self, files: &[PluginFile]) -> Option<u32> {
        let a = self.land_active.filter(|&a| a < files.len())?;
        let file_max = act_ltex(files, a).iter().map(|e| e.0).max().unwrap_or(0);
        let pend_max = self.land_act_new.iter().copied().max().unwrap_or(0);
        Some(file_max.max(pend_max) as u32)
    }

    fn land_tex_cell(&mut self, files: &[PluginFile], g: (i32, i32)) -> bool {
        if self.land_tex.contains_key(&g) { return true; }
        let Some(&(f, r)) = self.land_src.get(&g) else { return false };
        let mut t = [0u16; 256];
        if let Some(d) = super::tools::subs_of(files[f].raw(r)).into_iter().find(|(t, _)| *t == b"VTEX").map(|(_, d)| d) {
            if d.len() >= 512 {
                let v: Vec<u16> = (0..256).map(|i| u16::from_le_bytes([d[i * 2], d[i * 2 + 1]])).collect();
                let mut rp = 0;
                for y1 in 0..4 { for x1 in 0..4 { for y2 in 0..4 { for x2 in 0..4 { t[(y1 * 4 + y2) * 16 + (x1 * 4 + x2)] = v[rp]; rp += 1; } } } }
            }
        }
        // в правке номера живут в счёте активного плагина: ячейку из мастера переводим по ID текстур
        if self.land_active.is_some() && self.land_active != Some(f) {
            let mut memo: std::collections::HashMap<u16, u16> = Default::default();
            for x in t.iter_mut() {
                if *x == 0 { continue; }
                let nv = match memo.get(x) {
                    Some(&nv) => nv,
                    None => { let nv = match self.ltex_id(f, *x) { Some(id) => self.land_act_val(files, &id), None => 0 }; memo.insert(*x, nv); nv }
                };
                *x = nv;
            }
        }
        self.land_tex.insert(g, t);
        true
    }

    fn queue_cells(&mut self, cells: &[(i32, i32)]) {
        if !cells.is_empty() { self.land_changed = true; }
        for &g in cells { if self.land_src.contains_key(&g) && !self.land_q.contains(&g) { self.land_q.push_back(g); self.loading = true; } if !self.land_dirty.contains(&g) && self.land_src.contains_key(&g) { } }
    }

    /// кисть цвета вершин: режим смешивания и сила как в форме
    fn land_paint_color(&mut self, files: &[PluginFile], c: V3, col: [u8; 3]) {
        let ls = self.ls.clone();
        let rad = ls.radius.max(0.5) * STEP;
        let inner = rad * (1.0 - (ls.falloff / 100.0).clamp(0.0, 1.0));
        let (x0, x1) = (((c[0] - rad) / STEP).floor() as i32 - 1, ((c[0] + rad) / STEP).ceil() as i32 + 1);
        let (y0, y1) = (((c[1] - rad) / STEP).floor() as i32 - 1, ((c[1] + rad) / STEP).ceil() as i32 + 1);
        let mut touched: Vec<(i32, i32)> = vec![];
        for vy in y0..=y1 { for vx in x0..=x1 {
            let d = ((vx as f32 * STEP - c[0]).powi(2) + (vy as f32 * STEP - c[1]).powi(2)).sqrt();
            if d > rad { continue; }
            let w = if d <= inner { 1.0 } else { ((rad - d) / (rad - inner).max(1.0)).clamp(0.0, 1.0) };
            let a = (w * ls.strength / 100.0).clamp(0.0, 1.0);
            for (g, x, y) in Self::vtx_owners(vx, vy) {
                if !self.land_col_cell(files, g) { continue; }
                let buf = self.land_col.get_mut(&g).unwrap();
                let o = (y * 65 + x) * 3;
                for k in 0..3 {
                    let (old, b) = (buf[o + k] as f32, col[k] as f32);
                    let res = match ls.blend { 1 => old.min(b), 2 => old.max(b), 3 => old * b / 255.0, 4 => 255.0 - (255.0 - old) * (255.0 - b) / 255.0, 5 => (old + b).min(255.0), 6 => (old - b).max(0.0), _ => b };
                    buf[o + k] = (old + (res - old) * a).round().clamp(0.0, 255.0) as u8;
                }
                if !touched.contains(&g) { touched.push(g); }
            }
        } }
        for g in &touched { if !self.land_dirty.contains(g) { self.land_dirty.push(*g); } }
        self.queue_cells(&touched);
    }

    /// кисть текстуры: клетки VTEX (512 x 512), которым принадлежит хотя бы одна вершина в круге радиуса Edit Radius
    /// (по скриншоту TES CS площадь растёт с радиусом: при радиусе 1 одна клетка, при 7 около 4 x 4)
    pub(super) fn land_paint_tex(&mut self, files: &[PluginFile], c: V3, val: u16) {
        let rad = self.ls.radius.max(0.5) * STEP;
        let (x0, x1) = (((c[0] - rad) / STEP).floor() as i32, ((c[0] + rad) / STEP).ceil() as i32);
        let (y0, y1) = (((c[1] - rad) / STEP).floor() as i32, ((c[1] + rad) / STEP).ceil() as i32);
        let mut cells: Vec<(i32, i32)> = vec![];
        for vy in y0..=y1 { for vx in x0..=x1 {
            if ((vx as f32 * STEP - c[0]).powi(2) + (vy as f32 * STEP - c[1]).powi(2)).sqrt() > rad { continue; }
            let t = (vx.div_euclid(4), vy.div_euclid(4));
            if !cells.contains(&t) { cells.push(t); }
        } }
        if cells.is_empty() { cells.push(((c[0] / (STEP * 4.0)).floor() as i32, (c[1] / (STEP * 4.0)).floor() as i32)); }
        let mut touched: Vec<(i32, i32)> = vec![];
        for (tx, ty) in cells {
            let g = (tx.div_euclid(16), ty.div_euclid(16));
            if !self.land_tex_cell(files, g) { continue; }
            let (lx, ly) = (tx.rem_euclid(16) as usize, ty.rem_euclid(16) as usize);
            let t = self.land_tex.get_mut(&g).unwrap();
            if t[ly * 16 + lx] != val { t[ly * 16 + lx] = val; if !touched.contains(&g) { touched.push(g); } }
        }
        for g in &touched { if !self.land_dirty.contains(g) { self.land_dirty.push(*g); } }
        self.queue_cells(&touched);
    }

    /// пипетка: цвет ближайшей к точке вершины
    fn land_pick_color(&mut self, files: &[PluginFile], p: V3) -> Option<[u8; 3]> {
        let (vx, vy) = ((p[0] / STEP).round() as i32, (p[1] / STEP).round() as i32);
        let (g, x, y) = Self::vtx_owners(vx, vy).into_iter().next()?;
        if !self.land_col_cell(files, g) { return None; }
        let buf = self.land_col.get(&g)?;
        let o = (y * 65 + x) * 3;
        Some([buf[o], buf[o + 1], buf[o + 2]])
    }

    pub fn land_input(&mut self, files: &[PluginFile], i: &LandIn) {
        let hit = i.ray_any.and_then(|(o, d)| self.land_hit(o, d).map(|t| add(o, mul(d, t))));
        let colors = self.ls.edit_colors;
        // при включённой правке цвета галочки Flatten и Soften не действуют
        let mode = if colors { 0 } else if self.ls.flatten { 1 } else if self.ls.soften { 2 } else { 0 };
        // как в TES CS: при Edit Colors красят обе кнопки (ЛКМ первым цветом, ПКМ вторым), Ctrl + клик это пипетка;
        // без Edit Colors ЛКМ с движением мыши вверх и вниз поднимает и опускает землю, ПКМ красит выбранной текстурой
        let lifting = !colors && mode == 0 && self.land_stroke.is_some() && i.b_pri;
        // круг следует за курсором; во время подъёма земли он стоит там, где начался мазок
        if self.ls.show_radius { if let Some(p) = hit { self.land_ring = Some((if lifting { self.land_stroke.as_ref().map(|s| s.center).unwrap_or(p) } else { p }, self.ls.radius.max(0.5) * STEP)); } }
        if i.lp || i.rp {
            self.land_snap = Some(self.land_capture()); self.land_changed = false;
            self.land_stroke = None; self.paint_pt = [f32::MAX; 3]; self.land_pickhold = false;
            if colors && i.ctrl {
                if let Some(p) = hit { if let Some(c) = self.land_pick_color(files, p) { if i.lp { self.ls.c1 = c; } else { self.ls.c2 = c; } } }
                self.land_pickhold = true;
            } else if i.lp && !colors { if let Some(p) = hit { self.land_stroke = Some(Stroke { center: p, anchor_h: p[2], last: i.ptr, last_pt: [f32::MAX; 3] }); } }
        }
        if !i.b_pri && !i.b_sec {
            self.land_stroke = None; self.land_pickhold = false;
            if let Some(s) = self.land_snap.take() { if self.land_changed { self.land_hist.push(s); self.land_redo.clear(); if self.land_hist.len() > 60 { self.land_hist.remove(0); } } }
            self.land_changed = false;
        }
        if self.land_pickhold { return; }
        if i.b_pri && colors || i.b_sec && !i.b_pri {
            // краска по курсору, шаг не чаще, чем раз в 24 единицы пути
            let Some(p) = hit else { return };
            if ((p[0] - self.paint_pt[0]).powi(2) + (p[1] - self.paint_pt[1]).powi(2)).sqrt() < 24.0 { return; }
            self.paint_pt = p;
            if colors { let col = if i.b_pri { self.ls.c1 } else { self.ls.c2 }; self.land_paint_color(files, p, col); }
            else if self.ls.tex_val != 0 {
                let v = if self.land_active.is_some() && !self.ls.tex_id.is_empty() { let id = self.ls.tex_id.clone(); self.land_act_val(files, &id) } else { self.ls.tex_val };
                if v != 0 { self.land_paint_tex(files, p, v); }
            }
            return;
        }
        if !i.b_pri { return; }
        let Some(st) = self.land_stroke.as_mut() else { return };
        let dy = i.ptr.y - st.last.y;
        st.last = i.ptr;
        let (anchor, mut c) = (st.anchor_h, st.center);
        if mode != 0 { if let Some(p) = hit { c = p; } }
        let dh = -dy * PER_PX;
        if mode != 0 || dh != 0.0 { self.land_brush(files, c, mode, dh * self.land_sensitivity, anchor); }
    }
}

impl App {
    /// Переключить режим правки кнопкой панели или горячей клавишей.
    pub fn land_toggle(&mut self) {
        if self.r3.land_edit { self.land_stop(true); if self.r3.land_edit { return; } self.dlgs.retain(|d| !matches!(d.kind, Kind::Land)); self.pending.retain(|d| !matches!(d.kind, Kind::Land)); return; }
        self.land_start();
    }

    pub(super) fn land_start(&mut self) {
        if self.r3.land_edit { return; }
        if self.r3.cell.is_none() || !self.r3.ext { self.status = (if super::i18n::is_ru() { "Правка ландшафта работает в экстерьере: загрузи внешнюю ячейку в окно рендера" } else { "Landscape editing works in exteriors: load an exterior cell into the Render Window" }).to_string(); }
        if self.r3.pg_edit { self.status = (if super::i18n::is_ru() { "Сначала закончи правку путевой сетки" } else { "Finish the path grid editing first" }).to_string(); return; }
        self.r3.land_edit = true;
        self.r3.land_hist.clear(); self.r3.land_redo.clear(); self.r3.land_snap = None;
        self.r3.land_active = self.active;
        self.r3.land_act = self.active.map(|a| act_ltex(&self.files, a)).unwrap_or_default();
        self.r3.land_act_new.clear();
        self.open_tool(Kind::Land, "Landscape Edit Settings", [600.0, 700.0]);
    }

    /// выключить режим: save = записать изменённые ячейки в активный плагин, иначе вернуть данные из файлов
    pub fn land_stop(&mut self, save: bool) {
        self.r3.land_edit = false;
        self.r3.land_stroke = None;
        self.r3.land_hist.clear(); self.r3.land_redo.clear(); self.r3.land_snap = None;
        let dirty = std::mem::take(&mut self.r3.land_dirty);
        let dh = std::mem::take(&mut self.r3.land_dh);
        let mut n = 0;
        let mut written = Vec::new();
        let mut clipped_cells = Vec::new();
        // ячейка из мастера с текстурами переносится в активный плагин: её номера VTEX переводим в его счёт
        if save && self.r3.land_active.is_some() {
            for g in &dirty {
                let Some(&(f, r)) = self.r3.land_src.get(g) else { continue };
                if Some(f) == self.r3.land_active || self.r3.land_tex.contains_key(g) { continue; }
                if !super::tools::subs_of(self.files[f].raw(r)).iter().any(|(t, _)| *t == b"VTEX") { continue; }
                let files = &self.files;
                self.r3.land_tex_cell(files, *g);
            }
        }
        for g in &dirty {
            if !save { break; }
            let Some(&(f, r)) = self.r3.land_src.get(g) else { continue };
            let Ok(mut v) = self.files[f].record_json(r) else { continue };
            let mut flags = w::gs(&v, "/landscape_flags");
            let Some(o) = v.as_object_mut() else { continue };
            if let (true, Some(h)) = (dh.contains(g), self.r3.land_over.get(g)) {
                let hoff = o.get("vertex_heights").and_then(|x| x.get("offset")).and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or_else(|| (h[0] / 8.0).round());
                if let Ok(pth) = std::env::var("MFRCS_LANDDBG") {
                    let old = decode_heights(self.files[f].raw(r)).unwrap_or_default();
                    let (mut mn, mut mx) = (0f32, 0f32);
                    for (a, b) in h.iter().zip(old.iter()) { mn = mn.min(a - b); mx = mx.max(a - b); }
                    let _ = std::fs::write(pth, format!("cell {:?} diff min {mn} max {mx}\n", g));
                }
                let (hoff, hd, clipped) = encode_heights(h, hoff);
                if clipped { clipped_cells.push(format!("{:?}", g)); }
                o.insert("vertex_heights".into(), serde_json::json!({ "offset": hoff, "data": b64(&hd) }));
                o.insert("vertex_normals".into(), serde_json::json!({ "data": b64(&encode_normals(h)) }));
                flags = w::with_flag(&flags, "USES_VERTEX_HEIGHTS_AND_NORMALS", true);
            }
            if let Some(c) = self.r3.land_col.get(g) {
                o.insert("vertex_colors".into(), serde_json::json!({ "data": b64(c) }));
                flags = w::with_flag(&flags, "USES_VERTEX_COLORS", true);
            }
            if let Some(t) = self.r3.land_tex.get(g) {
                let mut out = Vec::with_capacity(512);
                for y1 in 0..4 { for x1 in 0..4 { for y2 in 0..4 { for x2 in 0..4 { out.extend_from_slice(&t[(y1 * 4 + y2) * 16 + (x1 * 4 + x2)].to_le_bytes()); } } } }
                o.insert("texture_indices".into(), serde_json::json!({ "data": b64(&out) }));
                flags = w::with_flag(&flags, "USES_TEXTURES", true);
            }
            o.insert("landscape_flags".into(), Value::String(flags));
            if self.edit_commit(f, r, v).is_some() { n += 1; written.push(*g); }
        }
        if save && written.len() != dirty.len() {
            self.r3.land_dirty = dirty.into_iter().filter(|g| !written.contains(g)).collect();
            self.r3.land_dh = dh.into_iter().filter(|g| self.r3.land_dirty.contains(g)).collect();
            self.r3.land_edit = true;
            self.r3.reload = false;
            self.log(if super::i18n::is_ru() { "Ландшафт не записан полностью; правки оставлены в памяти" } else { "Landscape not fully written; edits remain in memory" });
            if !self.dlgs.iter().chain(self.pending.iter()).any(|d| matches!(d.kind, Kind::Land)) {
                self.open_tool(Kind::Land, "Landscape Edit Settings", [600.0, 700.0]);
            }
            return;
        }
        // LTEX, которых не было в активном плагине: копия победившей записи под новым номером (как делает TES CS)
        let pend: Vec<(u16, String)> = if save { self.r3.land_act.iter().filter(|e| self.r3.land_act_new.contains(&e.0)).cloned().collect() } else { vec![] };
        for (val, id) in pend {
            let Some(&(f, r)) = self.win.get(&("LTEX".to_string(), id.to_lowercase())) else { continue };
            let Ok(mut v) = self.files[f].record_json(r) else { continue };
            v["index"] = serde_json::json!(val as u32 - 1);
            if let Err(e) = self.insert_value(*b"LTEX", v) { self.log(format!("LTEX {id}: {e}")); }
        }
        self.r3.land_act.clear(); self.r3.land_act_new.clear(); self.r3.land_active = None;
        self.r3.land_over.clear(); self.r3.land_col.clear(); self.r3.land_tex.clear();
        if !dirty.is_empty() { self.r3.reload = true; }
        if save && n > 0 { self.log(if super::i18n::is_ru() { format!("Ландшафт: записано ячеек {n}") } else { format!("Landscape: {n} cells written") }); }
        if save && !clipped_cells.is_empty() {
            let cells = clipped_cells.join(", ");
            self.log(if super::i18n::is_ru() { format!("Внимание: перепад высот больше 1016 единиц между соседними точками не помещается в формат и записан с обрезкой, ячейки: {cells}") } else { format!("Warning: a height step above 1016 units between neighbouring points does not fit the format and was clipped, cells: {cells}") });
        }
    }
}
