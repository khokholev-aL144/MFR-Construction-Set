//! Обстановка без висящих и наложенных предметов. После раскладки каждый предмет проверяется по геометрии
//! поставленных деталей и уже принятых предметов: он должен на чём-то стоять (пол, стол, полка, помост), а
//! статика и свет — хотя бы висеть на стене или потолке (гобелены, светильники). Крупные предметы без опоры
//! (сундуки, мебель) опускаются на пол, если пол под ними ровный; мелочь без опоры убирается. Ковры не ложатся
//! на ковры, предметы разных мест не врезаются друг в друга.

use super::interior::{pat_match, world_box, Geom, KitDef, Place, PlaceKind, Tri, TOP};
use super::r3math::{obj_matrix, xform_point, V3};
use std::collections::HashMap;

const CELL: f32 = 64.0;

/// треугольники мира по клеткам сетки (для быстрых запросов)
#[derive(Default)]
pub struct World { tris: Vec<Tri>, grid: HashMap<(i32, i32), Vec<u32>> }

impl World {
    pub fn add_placed(&mut self, g: &Geom, pos: V3, rot: V3, sc: f32) {
        let m = obj_matrix(pos, rot, sc);
        for t in &g.tris { self.add_tri([xform_point(&m, t[0]), xform_point(&m, t[1]), xform_point(&m, t[2])]); }
    }

    fn add_tri(&mut self, t: Tri) {
        let i = self.tris.len() as u32;
        let (x0, x1) = (t[0][0].min(t[1][0]).min(t[2][0]), t[0][0].max(t[1][0]).max(t[2][0]));
        let (y0, y1) = (t[0][1].min(t[1][1]).min(t[2][1]), t[0][1].max(t[1][1]).max(t[2][1]));
        let (i0, i1, j0, j1) = ((x0 / CELL).floor() as i32, (x1 / CELL).floor() as i32, (y0 / CELL).floor() as i32, (y1 / CELL).floor() as i32);
        if (i1 - i0 + 1) * (j1 - j0 + 1) > 4096 { return; }
        self.tris.push(t);
        for a in i0..=i1 { for b in j0..=j1 { self.grid.entry((a, b)).or_default().push(i); } }
    }

    fn near(&self, x0: f32, x1: f32, y0: f32, y1: f32) -> Vec<u32> {
        let mut v = vec![];
        for a in (x0 / CELL).floor() as i32..=(x1 / CELL).floor() as i32 {
            for b in (y0 / CELL).floor() as i32..=(y1 / CELL).floor() as i32 {
                if let Some(l) = self.grid.get(&(a, b)) { v.extend_from_slice(l); }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    /// самая высокая обращённая вверх поверхность под точкой в полосе высот `lo..hi`
    pub fn floor(&self, x: f32, y: f32, lo: f32, hi: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        for i in self.near(x, x, y, y) {
            let t = &self.tris[i as usize];
            let Some(z) = up_z(t, x, y) else { continue };
            if z >= lo && z <= hi && best.is_none_or(|b| z > b) { best = Some(z); }
        }
        best
    }

    /// есть ли над точкой хоть какая-то поверхность (потолок, свод) в полосе высот `lo..hi`
    pub fn above(&self, x: f32, y: f32, lo: f32, hi: f32) -> bool {
        self.near(x, x, y, y).into_iter().any(|i| plane_z(&self.tris[i as usize], x, y).is_some_and(|z| z > lo && z < hi))
    }

    /// касается ли какой-нибудь треугольник коробки
    pub fn touches(&self, lo: V3, hi: V3) -> bool {
        self.near(lo[0], hi[0], lo[1], hi[1]).into_iter().any(|i| tri_box(&self.tris[i as usize], lo, hi))
    }
}

/// высота треугольника над точкой при любом наклоне (кроме отвесного)
fn plane_z(t: &Tri, x: f32, y: f32) -> Option<f32> {
    let (a, b, c) = (t[0], t[1], t[2]);
    if x < a[0].min(b[0]).min(c[0]) || x > a[0].max(b[0]).max(c[0]) || y < a[1].min(b[1]).min(c[1]) || y > a[1].max(b[1]).max(c[1]) { return None; }
    let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if d.abs() < 1e-6 { return None; }
    let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d;
    let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d;
    let l3 = 1.0 - l1 - l2;
    if l1 < -1e-4 || l2 < -1e-4 || l3 < -1e-4 { return None; }
    Some(l1 * a[2] + l2 * b[2] + l3 * c[2])
}

/// высота поверхности треугольника над точкой, если он обращён вверх (наклон до ~60°)
fn up_z(t: &Tri, x: f32, y: f32) -> Option<f32> {
    let (a, b, c) = (t[0], t[1], t[2]);
    if x < a[0].min(b[0]).min(c[0]) || x > a[0].max(b[0]).max(c[0]) || y < a[1].min(b[1]).min(c[1]) || y > a[1].max(b[1]).max(c[1]) { return None; }
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len < 1e-6 || n[2].abs() / len < 0.5 { return None; }
    let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if d.abs() < 1e-6 { return None; }
    let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d;
    let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d;
    let l3 = 1.0 - l1 - l2;
    if l1 < -1e-4 || l2 < -1e-4 || l3 < -1e-4 { return None; }
    Some(l1 * a[2] + l2 * b[2] + l3 * c[2])
}

/// пересекает ли треугольник коробку (габариты пересекаются и плоскость треугольника проходит через коробку)
fn tri_box(t: &Tri, lo: V3, hi: V3) -> bool {
    for k in 0..3 {
        if t[0][k].max(t[1][k]).max(t[2][k]) < lo[k] || t[0][k].min(t[1][k]).min(t[2][k]) > hi[k] { return false; }
    }
    let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
    let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let d = n[0] * t[0][0] + n[1] * t[0][1] + n[2] * t[0][2];
    let (mut neg, mut pos) = (false, false);
    for k in 0..8 {
        let c = [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }];
        let s = n[0] * c[0] + n[1] * c[1] + n[2] * c[2] - d;
        if s <= 0.0 { neg = true; }
        if s >= 0.0 { pos = true; }
    }
    neg && pos
}

/// что известно о предмете для проверки
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hold {
    /// должен стоять (мелочь, добыча)
    Stand,
    /// может висеть на стене или потолке (статика, активаторы)
    Hang,
    /// свет: висит, стоит или касается чего угодно
    Light,
    /// крупный предмет: без опоры опускается на ровный пол (сундуки, мебель)
    Drop,
    /// существо или НПС: нужен пол под ногами недалеко
    Actor,
    /// держится сам (огоньки)
    Free,
    /// свисает: верх касается стены или свода (лианы)
    HangTop,
}

/// как держится предмет по типу записи и размеру модели
pub fn hold_of(id: &str, tag: &[u8; 4], g: Option<&Geom>) -> Hold {
    // лианы и плющ свисают: держатся верхом за стену или свод
    if id.contains("vine") || id.contains("ivy") { return Hold::HangTop; }
    match tag {
        // рудные жилы — контейнеры, вросшие в стену пещеры
        b"CONT" if id.starts_with("rock_") => Hold::Hang,
        // крошечный свет (огонёк, свечение без светильника) в игре висит в воздухе нарочно
        b"LIGH" if g.is_some_and(|g| (0..3).all(|k| g.max[k] - g.min[k] <= 14.0)) => Hold::Free,
        b"LIGH" => Hold::Light,
        b"CREA" | b"NPC_" | b"LEVC" => Hold::Actor,
        b"CONT" => Hold::Drop,
        // кости и черепа лежат, кучи пепла (плоский диск) — на полу: в воздухе опускаются
        // скамейки для молитвы тоже стоят на полу, а не висят на стене
        b"STAT" if id.contains("bone") || id.contains("ashpit") || id.contains("stool") => Hold::Drop,
        b"STAT" | b"ACTI" => {
            let big = g.is_some_and(|g| g.max[0] - g.min[0] >= 40.0 && g.max[1] - g.min[1] >= 40.0 && g.max[2] - g.min[2] >= 24.0);
            if big { Hold::Drop } else { Hold::Hang }
        }
        _ => Hold::Stand,
    }
}

/// итог проверки обстановки
#[derive(Default, Debug)]
pub struct Settled { pub floating: Vec<String>, pub overlap: Vec<String>, pub rugs: Vec<String>, pub dropped: Vec<String>, pub outside: Vec<String>, pub in_wall: Vec<String>, pub laid: Vec<String> }

impl Settled {
    pub fn removed(&self) -> usize { self.floating.len() + self.overlap.len() + self.rugs.len() + self.outside.len() + self.in_wall.len() }
}

/// деталь с потолком: над её полом почти везде есть свод
fn roofed(g: &Geom) -> bool {
    let (cx, cy) = ((g.min[0] + g.max[0]) / 2.0, (g.min[1] + g.max[1]) / 2.0);
    let (ax, ay) = ((g.max[0] - g.min[0]) * 0.25, (g.max[1] - g.min[1]) * 0.25);
    let mut w = World::default();
    w.add_placed(g, [0.0; 3], [0.0; 3], 1.0);
    let pts = [(cx, cy), (cx - ax, cy - ay), (cx + ax, cy - ay), (cx - ax, cy + ay), (cx + ax, cy + ay)];
    pts.iter().filter(|&&(x, y)| match w.floor(x, y, g.min[2] - 1.0, g.max[2]) { Some(f) => w.above(x, y, f + 48.0, g.max[2] + 1.0), None => false }).count() >= 3
}

/// самая низкая точка модели в мире (по вершинам: габарит повёрнутой модели ниже неё)
pub fn mesh_low(g: &Geom, pos: V3, rot: V3, sc: f32) -> f32 {
    let m = obj_matrix(pos, rot, sc);
    g.tris.iter().flatten().map(|v| xform_point(&m, *v)[2]).fold(f32::MAX, f32::min)
}

/// проверить обстановку (`PlaceKind::Decor`) по геометрии остального: убирает висящие и наложенные предметы,
/// крупные опускает на пол. `model` — геометрия по ID (без неё предмет не проверяется), `hold` — как держится
pub fn settle(places: &mut Vec<Place>, model: &dyn Fn(&str) -> Option<Geom>, hold: &dyn Fn(&str) -> Hold) -> Settled {
    settle_kit(places, model, hold, None)
}

/// то же с правилами стиля: `near` (только у своих деталей) и `to_wall` (придвинуть к стене)
pub fn settle_kit(places: &mut Vec<Place>, model: &dyn Fn(&str) -> Option<Geom>, hold: &dyn Fn(&str) -> Hold, kit: Option<&KitDef>) -> Settled {
    let mut res = Settled::default();
    // `near`: предмет без своей детали рядом (бра без косяка) висел бы в воздухе — не ставится
    if let Some(kit) = kit.filter(|k| !k.near.is_empty()) {
        let hosts: Vec<(&str, V3)> = places.iter().filter(|p| p.kind != PlaceKind::Decor).map(|p| (p.id.as_str(), p.pos)).collect();
        let bad: Vec<bool> = places.iter().map(|p| p.kind == PlaceKind::Decor && kit.near.iter().find(|(ids, _, _)| ids.iter().any(|x| pat_match(x, &p.id))).is_some_and(|(_, pcs, r)|
            !hosts.iter().any(|(h, at)| pcs.iter().any(|x| pat_match(x, h)) && (at[0] - p.pos[0]).hypot(at[1] - p.pos[1]) <= *r && (at[2] - p.pos[2]).abs() < 256.0))).collect();
        let mut k = 0;
        places.retain(|p| { let keep = !bad[k]; k += 1; if !keep { res.floating.push(p.id.clone()); } keep });
    }
    let to_wall = |id: &str| kit.and_then(|k| k.to_wall.iter().find(|(ids, _, _)| ids.iter().any(|x| pat_match(x, id)))).map(|w| (w.1, w.2));
    let base = |g: u32| g & !TOP;
    let mut cache: HashMap<String, Option<Geom>> = HashMap::new();
    let mut get = |id: &str| -> Option<Geom> { cache.entry(id.to_string()).or_insert_with(|| model(id).filter(|g| !g.is_empty())).clone() };
    let mut world = World::default();
    // габариты деталей и есть ли у них потолок: предмет вне всех деталей или под открытым небом детали со сводом — снаружи
    let mut shells: Vec<(V3, V3, bool)> = vec![];
    let mut roof_of: HashMap<String, bool> = HashMap::new();
    for p in places.iter().filter(|p| p.kind != PlaceKind::Decor) {
        if let Some(g) = get(&p.id) {
            world.add_placed(&g, p.pos, p.rot, p.sc);
            let r = *roof_of.entry(p.id.clone()).or_insert_with(|| roofed(&g));
            let (lo, hi) = world_box(&g, p.pos, p.rot, p.sc);
            shells.push((lo, hi, r));
        }
    }
    // предметы снизу вверх: опора принимается раньше того, что на ней стоит
    // существо без модели (список существ) — столб в рост человека: в алтарь или сундук не ставится
    let actor_box = |p: &Place| -> (V3, V3) { ([p.pos[0] - 24.0, p.pos[1] - 24.0, p.pos[2]], [p.pos[0] + 24.0, p.pos[1] + 24.0, p.pos[2] + 120.0]) };
    let mut order: Vec<(usize, Option<(V3, V3)>)> = places.iter().enumerate().filter(|(_, p)| p.kind == PlaceKind::Decor)
        .map(|(i, p)| (i, get(&p.id).map(|g| world_box(&g, p.pos, p.rot, p.sc)).or_else(|| (hold(&p.id) == Hold::Actor).then(|| actor_box(p))))).collect();
    // существа — после обстановки: при наложении уходит существо, а не алтарь
    order.sort_by_cached_key(|a| {
        let z = a.1.map_or(f32::MIN, |x| x.0[2]).to_bits() as i32;
        (hold(&places[a.0].id) == Hold::Actor, z ^ ((((z >> 31) as u32) >> 1) as i32))
    });
    // опора из обстановки — только из своего снимка (стол со своей посудой); чужой светильник столу не опора
    let mut decor_all = World::default();
    let mut decor_g: HashMap<u32, World> = HashMap::new();
    // опущенные предметы: их груз того же снимка опускается следом
    let mut shifts: Vec<(u32, V3, V3, f32)> = vec![];
    let empty = World::default();
    let mut boxes: Vec<(V3, V3, u32, bool, bool)> = vec![];
    let mut drop = vec![false; places.len()];
    for (i, bx) in order {
        let Some((mut lo, mut hi)) = bx else { continue };
        let id = places[i].id.clone();
        let h = hold(&id);
        let grp0 = base(places[i].grp);
        if let Some(s) = shifts.iter().find(|s| s.0 == grp0 && lo[2] >= s.2[2] - 12.0 && lo[0] < s.2[0] && hi[0] > s.1[0] && lo[1] < s.2[1] && hi[1] > s.1[1]) {
            places[i].pos[2] -= s.3;
            lo[2] -= s.3;
            hi[2] -= s.3;
        }
        let decor = decor_g.get(&grp0).unwrap_or(&empty);
        let sup = |x: f32, y: f32, lo_z: f32, hi_z: f32, decor: &World| world.floor(x, y, lo_z, hi_z).into_iter().chain(decor.floor(x, y, lo_z, hi_z)).fold(None, |a: Option<f32>, z| Some(a.map_or(z, |a| a.max(z))));
        let pts = |lo: V3, hi: V3| -> [(f32, f32); 5] {
            let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
            let (ax, ay) = ((hi[0] - lo[0]) * 0.2, (hi[1] - lo[1]) * 0.2);
            [(cx, cy), (cx - ax, cy - ay), (cx + ax, cy - ay), (cx - ax, cy + ay), (cx + ax, cy + ay)]
        };
        let height = hi[2] - lo[2];
        let (zl, zh) = (lo[2] - 10.0, lo[2] + (height * 0.5).clamp(4.0, 40.0));
        let p5 = pts(lo, hi);
        let hits = p5.iter().map(|&(x, y)| sup(x, y, zl, zh, decor)).collect::<Vec<_>>();
        // снаружи помещения: не над деталью или над крышей / в пустоте у детали со сводом (над деталью без свода — можно)
        if !shells.is_empty() {
            let (cx, cy, cz) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0);
            let over: Vec<&(V3, V3, bool)> = shells.iter().filter(|s| cx >= s.0[0] && cx <= s.1[0] && cy >= s.0[1] && cy <= s.1[1] && cz >= s.0[2] - 16.0 && (cz <= s.1[2] + 16.0 || !s.2)).collect();
            let covered = || world.above(cx, cy, cz, cz + 4096.0);
            if over.is_empty() || over.iter().any(|s| s.2) && !covered() { drop[i] = true; res.outside.push(id); continue; }
        }
        let mut ok = h == Hold::Free || h != Hold::HangTop && (hits[0].is_some() || hits.iter().filter(|h| h.is_some()).count() >= 2);
        // статика, утопленная в пол (камни, валуны, балки): пол проходит сквозь её нижнюю часть
        // утоплена может быть только вросшая статика (камни, балки, растения), не мебель и не очаг: на склоне
        // середина очага в земле, а края в воздухе
        let rooted = !(id.starts_with("furn_") || id.starts_with("light_") || id.contains('|') && id.split_once('|').is_some_and(|s| s.1.starts_with("furn_") || s.1.starts_with("light_")));
        // утоплена — пол заметно выше низа (сундук, стоящий на полу, не утоплен)
        let sunk_v = rooted && height >= 16.0 && sup(p5[0].0, p5[0].1, lo[2] + (height * 0.1).max(4.0), lo[2] + height * 0.7, decor).is_some();
        let sunk = || sunk_v;
        if !ok {
            match h {
                Hold::Actor => ok = sup(p5[0].0, p5[0].1, lo[2] - 96.0, lo[2] + 48.0, decor).is_some(),
                Hold::Light => {
                    // висит: верхней частью касается стены или свода детали, либо держится за обстановку своего снимка;
                    // чужой предмет рядом — не опора (бра у косяка, которого здесь нет, висело бы в воздухе)
                    let (a, b) = ([lo[0] - 4.0, lo[1] - 4.0, lo[2] + height * 0.4], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0]);
                    ok = world.touches(a, b) || decor.touches([lo[0] - 4.0, lo[1] - 4.0, lo[2] - 4.0], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0]);
                }
                Hold::Hang => ok = world.touches([lo[0] - 4.0, lo[1] - 4.0, lo[2] - 4.0], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0]) || sunk(),
                Hold::HangTop => ok = world.touches([lo[0] - 4.0, lo[1] - 4.0, hi[2] - (height * 0.25).max(8.0)], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0]),
                Hold::Drop if sunk() => ok = true,
                Hold::Drop => {
                    // пол ниже: под всеми точками, ровный (разброс до 12)
                    let below: Vec<Option<f32>> = p5.iter().map(|&(x, y)| sup(x, y, lo[2] - 160.0, lo[2], decor)).collect();
                    if below.iter().all(|b| b.is_some()) {
                        let zs: Vec<f32> = below.iter().flatten().copied().collect();
                        let (mn, mx) = zs.iter().fold((f32::MAX, f32::MIN), |a, z| (a.0.min(*z), a.1.max(*z)));
                        if mx - mn <= 12.0 {
                            let dz = lo[2] - mx;
                            shifts.push((grp0, lo, hi, dz));
                            places[i].pos[2] -= dz;
                            lo[2] -= dz;
                            hi[2] -= dz;
                            res.dropped.push(id.clone());
                            ok = true;
                        }
                    }
                }
                Hold::Stand | Hold::Free => {}
            }
        }
        if !ok {
            if std::env::var_os("MFRCS_SETTLE_DBG").is_some() {
                let wide = sup(p5[0].0, p5[0].1, lo[2] - 64.0, hi[2], decor);
                eprintln!("висит {id} {h:?} at {:.0},{:.0} lo {:.0} h {:.0} размер {:.0}x{:.0}; опора рядом {:?}; касается {}", places[i].pos[0], places[i].pos[1], lo[2], height, hi[0] - lo[0], hi[1] - lo[1], wide.map(|z| (z - lo[2]).round()), world.touches(lo, hi) || decor.touches(lo, hi));
            }
            drop[i] = true; res.floating.push(id); continue;
        }
        // лежащее на полу (кости, сундуки) не парит: низ модели по вершинам опускается на пол, кости чуть
        // утапливаются в него
        // то же для мелочи на опоре (книги, свитки, ингредиенты на алтаре): модель в сборке бывает другой, чем
        // в игре, и снимок оставлял её на несколько единиц над поверхностью
        if ok && (h == Hold::Drop || h == Hold::Stand) && !sunk() && !id.contains("ashpit") && !id.contains("rock_") && !id.contains("minercave_grill") {
            if let Some(g) = get(&id) {
                let low = mesh_low(&g, places[i].pos, places[i].rot, places[i].sc);
                let fl = p5.iter().filter_map(|&(x, y)| sup(x, y, lo[2] - 10.0, low + 1.0, decor)).fold(None, |a: Option<f32>, z| Some(a.map_or(z, |a| a.max(z))));
                if let Some(f) = fl {
                    let sink = if id.contains("bone") { (height * 0.15).min(4.0) } else { 0.0 };
                    let dz = low - f + sink;
                    if dz > 0.5 && dz <= 14.0 {
                        shifts.push((grp0, lo, hi, dz));
                        places[i].pos[2] -= dz;
                        lo[2] -= dz;
                        hi[2] -= dz;
                    }
                }
            }
        }
        // сундук или мебель в стене: середина предмета (без низа у пола) задевает стену детали — отодвинуть от неё
        // до 48 ед. (пол под ним должен остаться), иначе убрать (решётка шахтёров нарочно уходит ножками в камень)
        if h == Hold::Drop && height >= 16.0 && !sunk() && !id.contains("rock_") && !id.contains("minercave_grill") {
            let (sx, sy) = ((hi[0] - lo[0]) * 0.25, (hi[1] - lo[1]) * 0.25);
            let core = |d: [f32; 2]| ([lo[0] + sx + d[0], lo[1] + sy + d[1], lo[2] + height * 0.3], [hi[0] - sx + d[0], hi[1] - sy + d[1], hi[2] - height * 0.2]);
            let shell = |d: [f32; 2]| ([lo[0] + 2.0 + d[0], lo[1] + 2.0 + d[1], lo[2] + height * 0.3], [hi[0] - 2.0 + d[0], hi[1] - 2.0 + d[1], hi[2] - height * 0.2]);
            let (a, b) = core([0.0; 2]);
            let (c, e) = shell([0.0; 2]);
            // отодвигается только стоящее на полу детали (урна на алтаре у стены — как в игре)
            let on_floor = world.floor((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2] - 10.0, lo[2] + 10.0).is_some();
            if world.touches(a, b) || on_floor && world.touches(c, e) {
                let mut best = None;
                'out: for step in 1..=12 {
                    for k in 0..8 {
                        let ang = k as f32 * std::f32::consts::FRAC_PI_4;
                        let d = [ang.cos() * step as f32 * 4.0, ang.sin() * step as f32 * 4.0];
                        let (c, e) = shell(d);
                        let (cx, cy) = ((lo[0] + hi[0]) / 2.0 + d[0], (lo[1] + hi[1]) / 2.0 + d[1]);
                        if !world.touches(c, e) && on_floor && world.floor(cx, cy, lo[2] - 10.0, lo[2] + 10.0).is_some() { best = Some(d); break 'out; }
                    }
                }
                match best {
                    Some(d) => {
                        places[i].pos[0] += d[0];
                        places[i].pos[1] += d[1];
                        lo[0] += d[0]; hi[0] += d[0]; lo[1] += d[1]; hi[1] += d[1];
                        res.dropped.push(id.clone());
                    }
                    None => { drop[i] = true; res.in_wall.push(id); continue; }
                }
            }
        }
        // `to_wall`: светильник (жаровня) у стены, а не в шаге от неё — придвигается, пока не коснётся стены
        if let Some((maxd, part)) = to_wall(&id) {
            let z0 = lo[2] + (height * part).max(4.0);
            let band = |d: [f32; 2]| ([lo[0] + d[0], lo[1] + d[1], z0], [hi[0] + d[0], hi[1] + d[1], hi[2]]);
            // с долей высоты — по точкам самой модели выше неё: габарит повёрнутого скелета касается стены углом,
            // когда спина ещё далеко
            let pts: Vec<V3> = if part > 0.0 {
                get(&id).map(|g| {
                    let m = obj_matrix(places[i].pos, places[i].rot, places[i].sc);
                    let v: Vec<V3> = g.tris.iter().flatten().map(|p| xform_point(&m, *p)).filter(|p| p[2] >= z0).collect();
                    let stride = (v.len() / 64).max(1);
                    v.into_iter().step_by(stride).collect()
                }).unwrap_or_default()
            } else { vec![] };
            let hit = |d: [f32; 2]| if pts.is_empty() { let (a, b) = band(d); world.touches(a, b) } else {
                pts.iter().any(|p| world.touches([p[0] + d[0] - 3.0, p[1] + d[1] - 3.0, p[2] - 3.0], [p[0] + d[0] + 3.0, p[1] + d[1] + 3.0, p[2] + 3.0]))
            };
            if !hit([0.0; 2]) {
                let mut best: Option<(usize, [f32; 2])> = None;
                for k in 0..8 {
                    let ang = k as f32 * std::f32::consts::FRAC_PI_4;
                    for step in 1..=(maxd / 4.0) as usize {
                        let d = [ang.cos() * step as f32 * 4.0, ang.sin() * step as f32 * 4.0];
                        if hit(d) { if best.is_none_or(|x| step < x.0) { best = Some((step, d)); } break; }
                    }
                }
                if std::env::var_os("MFRCS_SETTLE_DBG").is_some() { eprintln!("к стене {id} at {:.0},{:.0}: {best:?}", places[i].pos[0], places[i].pos[1]); }
                if let Some((step, d)) = best.filter(|b| b.0 >= 2) {
                    let f = (step - 1) as f32 / step as f32;
                    let d = [d[0] * f, d[1] * f];
                    let (a, b) = band(d);
                    let (cx, cy) = ((lo[0] + hi[0]) / 2.0 + d[0], (lo[1] + hi[1]) / 2.0 + d[1]);
                    if !decor_all.touches(a, b) && sup(cx, cy, lo[2] - 16.0, lo[2] + 16.0, decor).is_some() {
                        places[i].pos[0] += d[0];
                        places[i].pos[1] += d[1];
                        lo[0] += d[0]; hi[0] += d[0]; lo[1] += d[1]; hi[1] += d[1];
                    } else if std::env::var_os("MFRCS_SETTLE_DBG").is_some() { eprintln!("к стене {id}: мешает обстановка или нет пола"); }
                }
            }
        }
        // напольная лампа стоит у стены или рядом с мебелью, а не посреди пустого зала
        if h == Hold::Light && height >= 48.0 && id.contains("_lamp_") && hits.iter().filter(|h| h.is_some()).count() >= 2 {
            let (a, b) = ([lo[0] - 64.0, lo[1] - 64.0, lo[2] + height * 0.3], [hi[0] + 64.0, hi[1] + 64.0, hi[2]]);
            if !world.touches(a, b) && !decor_all.touches(a, b) { drop[i] = true; res.floating.push(id); continue; }
        }
        // ковры: плоские и большие не ложатся друг на друга
        let flat = hi[2] - lo[2] < 8.0 && (hi[0] - lo[0]) * (hi[1] - lo[1]) > 48.0 * 48.0;
        let grp = places[i].grp;
        let mut clash = false;
        for b in &boxes {
            let ix = (hi[0].min(b.1[0]) - lo[0].max(b.0[0])).max(0.0);
            let iy = (hi[1].min(b.1[1]) - lo[1].max(b.0[1])).max(0.0);
            if flat && b.3 {
                let a_min = ((hi[0] - lo[0]) * (hi[1] - lo[1])).min((b.1[0] - b.0[0]) * (b.1[1] - b.0[1]));
                if ix * iy > 0.1 * a_min && b.2 != grp { res.rugs.push(id.clone()); clash = true; break; }
                continue;
            }
            // свои снимка друг другу не мешают; вещь, добавленная на алтарь (TOP), не входит и в его урны и сундучки
            // (сам алтарь под ней — опора)
            let same = base(b.2) == base(grp);
            if same && (b.2 & TOP == 0 && grp & TOP == 0 || b.1[2] <= lo[2] + 8.0 || hi[2] <= b.0[2] + 8.0) || flat || b.3 { continue; }
            let iz = (hi[2].min(b.1[2]) - lo[2].max(b.0[2])).max(0.0);
            // существо не стоит в яме, алтаре, сундуке: его столб задевает высокий предмет
            if h == Hold::Actor && iz > 0.0 && b.1[2] - b.0[2] >= 16.0 && ix * iy > 0.1 * (hi[0] - lo[0]) * (hi[1] - lo[1]) { res.overlap.push(id.clone()); clash = true; break; }
            let va = (hi[0] - lo[0]) * (hi[1] - lo[1]) * (hi[2] - lo[2]);
            let vb = (b.1[0] - b.0[0]) * (b.1[1] - b.0[1]) * (b.1[2] - b.0[2]);
            // ящики и мебель разных снимков не входят друг в друга совсем (допуск — щель меша)
            let lim = if b.4 && h == Hold::Drop || same { 0.04 } else { 0.25 };
            if ix * iy * iz > lim * va.min(vb).max(1.0) { res.overlap.push(id.clone()); clash = true; break; }
        }
        if clash { drop[i] = true; continue; }
        // решётка над очагом шахтёров стоит ниже: в игре её ножки уходят в камень
        if id.contains("minercave_grill") && !id.contains('|') { places[i].pos[2] -= 8.0; }
        if let Some(g) = get(&id) {
            decor_all.add_placed(&g, places[i].pos, places[i].rot, places[i].sc);
            decor_g.entry(base(grp)).or_default().add_placed(&g, places[i].pos, places[i].rot, places[i].sc);
        }
        boxes.push((lo, hi, grp, flat, h == Hold::Drop));
    }
    // поза «прислонён» (щит у стены или алтаря, опрокинутая скамейка у урны): опора ищется среди того, что осталось
    // после проверки — вещь, убранная ею, опорой не считается. Без опоры предмет ложится плашмя на тот же уровень.
    let kept: Vec<(usize, V3, V3)> = (0..places.len()).filter(|&j| !drop[j] && places[j].kind == PlaceKind::Decor)
        .filter_map(|j| get(&places[j].id).map(|g| { let (l, u) = world_box(&g, places[j].pos, places[j].rot, places[j].sc); (j, l, u) })).collect();
    let snap = |a: f32| (a / std::f32::consts::PI).round() * std::f32::consts::PI;
    for &(i, lo, hi) in &kept {
        let id = places[i].id.clone();
        if !matches!(hold(&id), Hold::Stand | Hold::Drop) { continue; }
        let r = places[i].rot;
        let flat_rot = [snap(r[0]), snap(r[1]), r[2]];
        if (flat_rot[0] - r[0]).abs() < 0.05 && (flat_rot[1] - r[1]).abs() < 0.05 { continue; }
        let Some(g) = get(&id) else { continue };
        let (fl, fh) = world_box(&g, places[i].pos, flat_rot, places[i].sc);
        // лежащая бутылка ниже стоящей — это не опора-поза; прислонённый щит заметно выше лежащего
        if hi[2] - lo[2] < fh[2] - fl[2] + 6.0 { continue; }
        let (a, b) = ([lo[0] - 4.0, lo[1] - 4.0, lo[2] + (hi[2] - lo[2]) * 0.5], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0]);
        let leans = world.touches(a, b) || kept.iter().any(|(j, l, u)| *j != i && u[2] - l[2] >= 16.0 && l[0] < b[0] && u[0] > a[0] && l[1] < b[1] && u[1] > a[1] && l[2] < b[2] && u[2] > a[2]);
        if std::env::var_os("MFRCS_SETTLE_DBG").is_some() { eprintln!("наклон {id} at {:.0},{:.0}: опора {leans}", places[i].pos[0], places[i].pos[1]); }
        if leans { continue; }
        places[i].rot = flat_rot;
        places[i].pos[2] -= fl[2] - lo[2];
        res.laid.push(id);
    }
    let mut k = 0;
    places.retain(|_| { let keep = !drop[k]; k += 1; keep });
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(lo: V3, hi: V3) -> Geom {
        let mut g = Geom::default();
        let c = |k: usize| [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }];
        for f in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] {
            g.add_tri([c(f[0]), c(f[1]), c(f[2])]);
            g.add_tri([c(f[0]), c(f[2]), c(f[3])]);
        }
        g
    }

    fn pl(id: &str, pos: V3, kind: PlaceKind, grp: u32) -> Place { Place { id: id.into(), pos, rot: [0.0; 3], sc: 1.0, kind, dest: None, grp } }

    #[test]
    fn floating_items_are_removed_and_supported_ones_kept() {
        let model = |id: &str| -> Option<Geom> { Some(match id {
            "floor" => bx([-256.0, -256.0, -8.0], [256.0, 256.0, 0.0]),
            "table" => bx([-40.0, -40.0, 0.0], [40.0, 40.0, 60.0]),
            "plate" => bx([-8.0, -8.0, 0.0], [8.0, 8.0, 2.0]),
            "chest" => bx([-30.0, -20.0, 0.0], [30.0, 20.0, 40.0]),
            "rug" => bx([-80.0, -60.0, 0.0], [80.0, 60.0, 1.0]),
            _ => return None,
        }) };
        let hold = |id: &str| if id == "chest" { Hold::Drop } else { Hold::Stand };
        let mut v = vec![pl("floor", [0.0; 3], PlaceKind::Piece, 0),
            pl("table", [0.0, 0.0, 0.0], PlaceKind::Decor, 1), pl("plate", [0.0, 0.0, 60.0], PlaceKind::Decor, 1),
            // тарелка без стола — в воздухе
            pl("plate", [150.0, 150.0, 60.0], PlaceKind::Decor, 2),
            // сундук над полом — опускается
            pl("chest", [-150.0, 0.0, 30.0], PlaceKind::Decor, 2),
            // ковёр на ковре из другого места
            pl("rug", [100.0, -150.0, 0.0], PlaceKind::Decor, 3), pl("rug", [140.0, -150.0, 0.0], PlaceKind::Decor, 4)];
        let r = settle(&mut v, &model, &hold);
        assert_eq!(r.floating, vec!["plate".to_string()]);
        assert_eq!(r.dropped, vec!["chest".to_string()]);
        assert_eq!(r.rugs.len(), 1);
        assert_eq!(v.len(), 5);
        assert!(v.iter().any(|p| p.id == "chest" && p.pos[2].abs() < 0.01));
    }

    #[test]
    fn leaning_shield_without_support_is_laid_flat() {
        let model = |id: &str| -> Option<Geom> { Some(match id {
            "floor" => bx([-256.0, -256.0, -8.0], [256.0, 256.0, 0.0]),
            "wall" => bx([40.0, -256.0, 0.0], [56.0, 256.0, 256.0]),
            "shield" => bx([-20.0, -20.0, -2.0], [20.0, 20.0, 2.0]),
            _ => return None,
        }) };
        let hold = |_: &str| Hold::Stand;
        let lean = |pos: V3, grp: u32| { let mut p = pl("shield", pos, PlaceKind::Decor, grp); p.rot = [0.0, 1.3, 0.0]; p };
        let (a, b) = (lean([34.0, 0.0, 20.0], 1), lean([-150.0, 0.0, 20.0], 2));
        let mut v = vec![pl("floor", [0.0; 3], PlaceKind::Piece, 0), pl("wall", [0.0; 3], PlaceKind::Piece, 0), a, b];
        let r = settle(&mut v, &model, &hold);
        // у стены остаётся прислонённым, посреди пола — ложится плашмя на пол
        assert_eq!(r.laid, vec!["shield".to_string()]);
        let by_x = |x: f32| v.iter().find(|p| p.id == "shield" && (p.pos[0] - x).abs() < 1.0).unwrap().clone();
        assert!(by_x(34.0).rot[1] > 1.0);
        let flat = by_x(-150.0);
        assert_eq!(flat.rot, [0.0; 3]);
        assert!((flat.pos[2] - 2.0).abs() < 0.5, "{:?}", flat.pos);
    }
}
