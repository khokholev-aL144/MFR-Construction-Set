//! Проверка закрытости по настоящей геометрии NIF: лучи по треугольникам мира, просвет на стыках деталей свободной
//! сборки (стиль с `seal`: стыки со щелью не берутся)

use super::interior::*;
use super::intfree::*;
use super::r3math::V3;
use std::collections::HashMap;

const BIN: f32 = 128.0;

/// треугольники мира с корзинами по плоскости (для лучей)
pub struct World { pub tris: Vec<Tri>, owner: Vec<usize>, bins: HashMap<(i32, i32), Vec<u32>>, pub lo: V3, pub hi: V3, stamp: std::cell::RefCell<(u32, Vec<u32>)> }

impl World {
    pub fn new() -> World { World { tris: vec![], owner: vec![], bins: HashMap::new(), lo: [f32::MAX; 3], hi: [f32::MIN; 3], stamp: Default::default() } }
    pub fn add(&mut self, g: &Geom, pos: V3, rot: V3, sc: f32, who: usize) {
        let m = super::r3math::obj_matrix(pos, rot, sc);
        for t in g.tris.iter() {
            let w = [super::r3math::xform_point(&m, t[0]), super::r3math::xform_point(&m, t[1]), super::r3math::xform_point(&m, t[2])];
            let i = self.tris.len() as u32;
            let (mut a, mut b) = ([f32::MAX; 3], [f32::MIN; 3]);
            for p in &w { for k in 0..3 { a[k] = a[k].min(p[k]); b[k] = b[k].max(p[k]); } }
            for k in 0..3 { self.lo[k] = self.lo[k].min(a[k]); self.hi[k] = self.hi[k].max(b[k]); }
            for x in (a[0] / BIN).floor() as i32..=(b[0] / BIN).floor() as i32 {
                for y in (a[1] / BIN).floor() as i32..=(b[1] / BIN).floor() as i32 { self.bins.entry((x, y)).or_default().push(i); }
            }
            self.tris.push(w);
            self.owner.push(who);
        }
    }
    fn hit(t: &Tri, o: V3, d: V3) -> Option<f32> {
        let e1 = sub(t[1], t[0]);
        let e2 = sub(t[2], t[0]);
        let p = cross(d, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-7 { return None; }
        let inv = 1.0 / det;
        let s = sub(o, t[0]);
        let u = dot(s, p) * inv;
        if !(-1e-4..=1.0001).contains(&u) { return None; }
        let q = cross(s, e1);
        let v = dot(d, q) * inv;
        if v < -1e-4 || u + v > 1.0001 { return None; }
        let tt = dot(e2, q) * inv;
        if tt > 0.01 { Some(tt) } else { None }
    }
    /// ближайшее попадание луча (d — единичный) не дальше `max`; None — ушёл в пустоту
    pub fn ray(&self, o: V3, d: V3, max: f32) -> Option<(f32, usize)> {
        let mut st = self.stamp.borrow_mut();
        if st.1.len() < self.tris.len() { st.1.resize(self.tris.len(), 0); }
        st.0 = st.0.wrapping_add(1);
        let mark = st.0;
        let mut best: Option<(f32, usize)> = None;
        let mut t = 0.0;
        loop {
            let p = [o[0] + d[0] * t, o[1] + d[1] * t];
            let key = ((p[0] / BIN).floor() as i32, (p[1] / BIN).floor() as i32);
            for dx in -1..=1 { for dy in -1..=1 {
                let Some(v) = self.bins.get(&(key.0 + dx, key.1 + dy)) else { continue };
                for &i in v {
                    if st.1[i as usize] == mark { continue; }
                    st.1[i as usize] = mark;
                    if let Some(h) = Self::hit(&self.tris[i as usize], o, d) { if h <= max && best.is_none_or(|b| h < b.0) { best = Some((h, self.owner[i as usize])); } }
                }
            } }
            if let Some(b) = best { if b.0 <= t + BIN * 0.5 { return best; } }
            if d[0].abs() < 1e-6 && d[1].abs() < 1e-6 { return best; }
            t += BIN * 0.5;
            if t > max || p[0] < self.lo[0] - BIN || p[0] > self.hi[0] + BIN || p[1] < self.lo[1] - BIN || p[1] > self.hi[1] + BIN { return best; }
        }
    }
}

pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }

/// пробы пола детали: клетки пола в мире
pub fn floor_samples(pc: &FreePiece, pos: V3, q: usize) -> Vec<V3> {
    pc.floor.iter().filter(|f| (f.0 + f.1).rem_euclid(2) == 0).map(|f| { let c = rot_cw([(f.0 as f32 + 0.5) * FLOOR_CELL, (f.1 as f32 + 0.5) * FLOOR_CELL, f.2], q); [pos[0] + c[0], pos[1] + c[1], pos[2] + c[2]] }).collect()
}


/// просвет на стыке: деталь `a` в начале координат, сосед `b` по стыку (сдвиг, поворот), прочие проёмы обеих
/// закрыты щитами; лучи с пола `a` к проёму на трёх высотах до свода. Сколько лучей ушло в пустоту
#[allow(clippy::too_many_arguments)]
pub fn joint_leak(pieces: &[FreePiece], a: usize, sa: usize, b: usize, sb: usize, off: V3, dq: usize, ga: &Geom, gb: &Geom) -> usize {
    let dirs: Vec<V3> = (0..16).map(|k| { let t = k as f32 * std::f32::consts::TAU / 16.0; [t.cos(), t.sin(), 0.0] }).collect();
    let mut w = World::new();
    w.add(ga, [0.0; 3], [0.0; 3], 1.0, 0);
    w.add(gb, off, [0.0, 0.0, quarter_rad(dq)], 1.0, 1);
    let fa = FPlace { piece: a, q: 0, pos: [0.0; 3], level: 0, parent: None, entry: None, removed: false };
    let fb = FPlace { piece: b, q: dq, pos: off, level: 0, parent: None, entry: None, removed: false };
    let mut shield = Geom { tris: Default::default(), min: [f32::MAX; 3], max: [f32::MIN; 3] };
    for (fp, skip) in [(&fa, sa), (&fb, sb)] {
        for k in 0..pieces[fp.piece].sockets.len() {
            if k == skip { continue; }
            let ws = world_socket(pieces, fp, k);
            let (dx, dy) = (DIRS[ws.side].0 as f32, DIRS[ws.side].1 as f32);
            let (tx, ty) = (-dy, dx);
            let hw = ws.width / 2.0 + 200.0;
            let c = [ws.pos[0] + dx * 8.0, ws.pos[1] + dy * 8.0];
            let p0 = [c[0] - tx * hw, c[1] - ty * hw, ws.floor - 300.0];
            let p1 = [c[0] + tx * hw, c[1] + ty * hw, ws.floor - 300.0];
            let p2 = [c[0] + tx * hw, c[1] + ty * hw, ws.floor + 900.0];
            let p3 = [c[0] - tx * hw, c[1] - ty * hw, ws.floor + 900.0];
            shield.add_tri([p0, p1, p2]);
            shield.add_tri([p0, p2, p3]);
        }
    }
    w.add(&shield, [0.0; 3], [0.0; 3], 1.0, 2);
    let s0 = pieces[a].sockets[sa];
    let mut leaks = 0;
    for p in floor_samples(&pieces[a], [0.0; 3], 0) {
        let Some((dz, _)) = w.ray([p[0], p[1], p[2] + 48.0], [0.0, 0.0, -1.0], 120.0) else { continue };
        let z = p[2] + 48.0 - dz;
        let Some((roof, _)) = w.ray([p[0], p[1], z + 16.0], [0.0, 0.0, 1.0], 4000.0) else { continue };
        if dirs.iter().any(|d| w.ray([p[0], p[1], z + 64.0], *d, 40.0).is_some()) { continue; }
        let to = [s0.pos[0] - p[0], s0.pos[1] - p[1]];
        for h in [0.15, 0.45, 0.8].map(|k| 16.0 + roof * k) {
            for d in &dirs {
                if to[0] * d[0] + to[1] * d[1] < 0.5 * to[0].hypot(to[1]) { continue; }
                if w.ray([p[0], p[1], z + h], *d, 20000.0).is_none() { leaks += 1; }
            }
        }
    }
    leaks
}

/// просвет у заглушки: деталь `a` в начале координат, проём `sa` закрыт объектами `plug` (геометрия, точка, поворот
/// в мире), прочие проёмы — щитами. Сколько лучей с пола ушло в пустоту
pub fn plug_leak(pieces: &[FreePiece], a: usize, sa: usize, ga: &Geom, plug: &[(&Geom, V3, usize)]) -> usize {
    let dirs: Vec<V3> = (0..16).map(|k| { let t = k as f32 * std::f32::consts::TAU / 16.0; [t.cos(), t.sin(), 0.0] }).collect();
    let mut w = World::new();
    w.add(ga, [0.0; 3], [0.0; 3], 1.0, 0);
    for (n, (g, p, q)) in plug.iter().enumerate() { w.add(g, *p, [0.0, 0.0, quarter_rad(*q)], 1.0, n + 1); }
    let fa = FPlace { piece: a, q: 0, pos: [0.0; 3], level: 0, parent: None, entry: None, removed: false };
    let mut shield = Geom { tris: Default::default(), min: [f32::MAX; 3], max: [f32::MIN; 3] };
    for k in 0..pieces[a].sockets.len() {
        if k == sa { continue; }
        let ws = world_socket(pieces, &fa, k);
        let (dx, dy) = (DIRS[ws.side].0 as f32, DIRS[ws.side].1 as f32);
        let (tx, ty) = (-dy, dx);
        let hw = ws.width / 2.0 + 200.0;
        let c = [ws.pos[0] + dx * 8.0, ws.pos[1] + dy * 8.0];
        let p0 = [c[0] - tx * hw, c[1] - ty * hw, ws.floor - 300.0];
        let p1 = [c[0] + tx * hw, c[1] + ty * hw, ws.floor - 300.0];
        let p2 = [c[0] + tx * hw, c[1] + ty * hw, ws.floor + 900.0];
        let p3 = [c[0] - tx * hw, c[1] - ty * hw, ws.floor + 900.0];
        shield.add_tri([p0, p1, p2]);
        shield.add_tri([p0, p2, p3]);
    }
    w.add(&shield, [0.0; 3], [0.0; 3], 1.0, 99);
    let s0 = pieces[a].sockets[sa];
    let mut leaks = 0;
    for p in floor_samples(&pieces[a], [0.0; 3], 0) {
        let Some((dz, _)) = w.ray([p[0], p[1], p[2] + 48.0], [0.0, 0.0, -1.0], 120.0) else { continue };
        let z = p[2] + 48.0 - dz;
        let Some((roof, _)) = w.ray([p[0], p[1], z + 16.0], [0.0, 0.0, 1.0], 4000.0) else { continue };
        if dirs.iter().any(|d| w.ray([p[0], p[1], z + 64.0], *d, 40.0).is_some()) { continue; }
        let to = [s0.pos[0] - p[0], s0.pos[1] - p[1]];
        for h in [0.15, 0.45, 0.8].map(|k| 16.0 + roof * k) {
            for d in &dirs {
                if to[0] * d[0] + to[1] * d[1] < 0.5 * to[0].hypot(to[1]) { continue; }
                if w.ray([p[0], p[1], z + h], *d, 20000.0).is_none() { leaks += 1; }
            }
        }
    }
    leaks
}

/// `seal` стиля: для каждого проёма каждой детали — заглушка без щели: снятые с игры стены (любой ширины) или
/// `plug` стиля; из закрывающих без щели — по ширине проёма, иначе с наименьшей щелью
pub fn seal_plugs<'g>(kit: &KitDef, pieces: &[FreePiece], joints: &mut Joints, geom: &dyn Fn(&str) -> Option<&'g Geom>) {
    let mut walls: Vec<(i32, (String, V3, usize))> = joints.walls.iter().map(|(k, w)| (*k, w.clone())).collect();
    walls.sort_by_key(|w| w.0);
    // самый широкий проём, который рама с дверью закрывает без щели
    let mut gate_w = 0.0f32;
    let mut widths = vec![];
    for (a, pc) in pieces.iter().enumerate() {
        if !pc.parts.is_empty() || pc.part_only { continue; }
        let Some(ga) = geom(&pc.id) else { continue };
        let fa = FPlace { piece: a, q: 0, pos: [0.0; 3], level: 0, parent: None, entry: None, removed: false };
        for sa in 0..pc.sockets.len() {
            let ws = world_socket(pieces, &fa, sa);
            widths.push(((a, sa), ws.width));
            let base = [ws.pos[0], ws.pos[1], ws.floor + kit.gate_z];
            let at = |list: &[(String, V3, usize)]| -> Option<usize> {
                let mut gs = vec![];
                for (id, off, pq) in list {
                    let o = rot_cw(*off, ws.side);
                    gs.push((geom(id)?, [base[0] + o[0], base[1] + o[1], base[2] + o[2]], (ws.side + pq) % 4));
                }
                Some(plug_leak(pieces, a, sa, ga, &gs))
            };
            // варианты: (щель, далеко ли ширина, стена или None — plug)
            let mut best: Option<(usize, i32, Option<(String, V3, usize)>)> = None;
            for (k, w) in &walls {
                let Some(n) = at(std::slice::from_ref(w)) else { continue };
                let cand = (n.max(SEAL_RAYS - 1), (k - wall_key(ws.width)).abs(), Some(w.clone()));
                if best.as_ref().is_none_or(|b| (cand.0, cand.1) < (b.0, b.1)) { best = Some(cand); }
            }
            if !kit.plug.is_empty() {
                if let Some(n) = at(&kit.plug) {
                    if n < SEAL_RAYS { gate_w = gate_w.max(ws.width); }
                    let cand = (n.max(SEAL_RAYS - 1), 2, None);
                    if best.as_ref().is_none_or(|b| (cand.0, cand.1) < (b.0, b.1)) { best = Some(cand); }
                }
            }
            if let Some(b) = best {
                if b.0 >= SEAL_RAYS { joints.unsealed.insert((a, sa)); }
                joints.walls_at.insert((a, sa), b.2);
            }
        }
    }
    if gate_w > 0.0 { joints.gate_wide.extend(widths.into_iter().filter(|w| w.1 > gate_w + 16.0).map(|w| w.0)); }
}

/// все стыки набора (по одному на пару деталей и проёмов): (a, проём a, b, проём b, сдвиг, поворот, лучей в пустоту)
pub fn joint_leaks<'g>(pieces: &[FreePiece], joints: &Joints, geom: &dyn Fn(&str) -> Option<&'g Geom>) -> Vec<(usize, usize, usize, usize, V3, usize, usize)> {
    let mut keys: Vec<&(usize, usize)> = joints.m.keys().collect();
    keys.sort();
    let mut out = vec![];
    for &(a, sa) in keys {
        if !pieces[a].parts.is_empty() { continue; }
        let Some(ga) = geom(&pieces[a].id) else { continue };
        for &(b, sb, off, dq) in &joints.m[&(a, sa)] {
            if !pieces[b].parts.is_empty() { continue; }
            let Some(gb) = geom(&pieces[b].id) else { continue };
            out.push((a, sa, b, sb, off, dq, joint_leak(pieces, a, sa, b, sb, off, dq, ga, gb)));
        }
    }
    out
}

/// `seal` стиля: стыки со щелью (лучи с пола уходят в пустоту на стыке) не берутся — в обе стороны.
/// Возвращает, сколько убрано
pub fn seal_joints<'g>(pieces: &[FreePiece], joints: &mut Joints, geom: &dyn Fn(&str) -> Option<&'g Geom>) -> usize {
    let bad: Vec<_> = joint_leaks(pieces, joints, geom).into_iter().filter(|x| x.6 >= SEAL_RAYS).collect();
    for &(a, sa, b, sb, _, _, _) in &bad {
        if let Some(v) = joints.m.get_mut(&(a, sa)) { v.retain(|j| !(j.0 == b && j.1 == sb)); }
        if let Some(v) = joints.m.get_mut(&(b, sb)) { v.retain(|j| !(j.0 == a && j.1 == sa)); }
    }
    joints.m.retain(|_, v| !v.is_empty());
    bad.len()
}

/// с какого числа лучей в пустоту стык считается щелью (единичные лучи — волосяные стыки сеток, как в игре)
pub const SEAL_RAYS: usize = 4;
