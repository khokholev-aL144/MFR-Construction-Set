//! «Generate Default Grid» путевой сетки: точки по шагу granularity там, где есть пол с запасом над головой, связи между соседями без препятствий.
//! Это приближение: TES CS строит сетку по своей коллизии, здесь используются меши объектов и ландшафт.
use super::r3math::*;
use super::render::R3;
use mfrcs::pgrid::PGrid;
use std::collections::HashMap;

impl R3 {
    pub(super) fn first_hit(&self, o: V3, d: V3) -> Option<f32> {
        let (obj, land) = self.pick(o, d);
        match (obj, land) { (Some((_, a)), Some(b)) => Some(a.min(b)), (Some((_, a)), None) => Some(a), (None, b) => b }
    }

    pub fn pg_generate(&mut self, gran: u16, keep_user: bool) -> Vec<(i32, i32)> {
        let step = gran.max(32) as f32;
        let ext = self.ext;
        let gk = if ext { self.grid } else { (0, 0) };
        let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
        if ext {
            mn = [gk.0 as f32 * 8192.0, gk.1 as f32 * 8192.0, -4000.0];
            mx = [(gk.0 + 1) as f32 * 8192.0, (gk.1 + 1) as f32 * 8192.0, 30000.0];
        } else {
            for s in &self.insts {
                if !self.visible_inst(s) { continue; }
                let (c, r) = self.world_center(s);
                for k in 0..3 { mn[k] = mn[k].min(c[k] - r); mx[k] = mx[k].max(c[k] + r); }
            }
        }
        if mn[0] > mx[0] { return vec![]; }
        let (x0, y0) = ((mn[0] / step).floor() * step, (mn[1] / step).floor() * step);
        let ztop = mx[2] + 20.0;
        let (nx, ny) = (((mx[0] - x0) / step).ceil() as i32 + 1, ((mx[1] - y0) / step).ceil() as i32 + 1);
        if (nx as i64) * (ny as i64) > 40000 { return vec![]; }
        let mut found: Vec<([f32; 3], (i32, i32, i32))> = vec![];
        for iy in 0..ny { for ix in 0..nx {
            let (x, y) = (x0 + ix as f32 * step, y0 + iy as f32 * step);
            if ext && (x >= mx[0] || y >= mx[1]) { continue; }
            let mut z = ztop;
            for lvl in 0..3 {
                let Some(t) = self.first_hit([x, y, z], [0.0, 0.0, -1.0]) else { break };
                let zf = z - t;
                // запас над головой; в интерьере над полом должен быть потолок (иначе это крыша снаружи)
                let head = self.first_hit([x, y, zf + 12.0], [0.0, 0.0, 1.0]);
                let ok = match head { Some(h) => h >= 108.0, None => ext };
                if ok { found.push(([x, y, zf], (ix, iy, lvl))); }
                z = zf - 8.0;
                if z < mn[2] { break; }
            }
        } }
        let k = match self.pg_find(gk) {
            Some(k) => k,
            None => { let name = if ext { self.pg_names.get(&gk).cloned().unwrap_or_default() } else { self.title.clone() }; self.pg.push(PGrid::new(ext, gk, &name)); self.pg.len() - 1 }
        };
        let old = self.pg[k].clone();
        let mut ng = PGrid::new(ext, gk, &old.name);
        ng.src = old.src; ng.flags = old.flags.clone(); ng.gran = gran;
        if keep_user {
            let mut remap: HashMap<u32, u32> = HashMap::new();
            for (i, p) in old.pts.iter().enumerate() {
                if old.auto.get(i).copied().unwrap_or(0) == 0 { remap.insert(i as u32, ng.pts.len() as u32); ng.pts.push(*p); ng.auto.push(0); }
            }
            for &(a, b) in &old.edges { if let (Some(&na), Some(&nb)) = (remap.get(&a), remap.get(&b)) { ng.edges.insert((na.min(nb), na.max(nb))); } }
        }
        let o = ng.origin();
        let mut ids: HashMap<(i32, i32, i32), u32> = HashMap::new();
        for (w, key) in &found {
            ids.insert(*key, ng.pts.len() as u32);
            ng.pts.push([(w[0] - o[0]).round() as i32, (w[1] - o[1]).round() as i32, (w[2] - o[2]).round() as i32]);
            ng.auto.push(1);
        }
        let keys: Vec<(i32, i32, i32)> = ids.keys().cloned().collect();
        for key in keys {
            let a = ids[&key];
            let wa = ng.world(a as usize);
            for (dx, dy) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
                for lvl in 0..3 {
                    let Some(&b) = ids.get(&(key.0 + dx, key.1 + dy, lvl)) else { continue };
                    let wb = ng.world(b as usize);
                    if (wa[2] - wb[2]).abs() > 72.0 { continue; }
                    let (pa, pb) = ([wa[0], wa[1], wa[2] + 48.0], [wb[0], wb[1], wb[2] + 48.0]);
                    let d = sub(pb, pa);
                    let l = dot(d, d).sqrt();
                    if l < 1.0 || self.first_hit(pa, mul(d, 1.0 / l)).map_or(true, |t| t >= l - 2.0) { ng.edges.insert((a.min(b), a.max(b))); }
                }
            }
        }
        self.pg[k] = ng;
        self.pg_sel.clear();
        vec![gk]
    }
}
