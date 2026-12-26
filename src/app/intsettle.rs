//! Обстановка без висящих и наложенных предметов. После раскладки каждый предмет проверяется по геометрии
//! поставленных деталей и уже принятых предметов: он должен на чём-то стоять (пол, стол, полка, помост), а
//! статика и свет — хотя бы висеть на стене или потолке (гобелены, светильники). Крупные предметы без опоры
//! (сундуки, мебель) опускаются на пол, если пол под ними ровный; мелочь без опоры убирается. Ковры не ложатся
//! на ковры, предметы разных мест не врезаются друг в друга.

use super::interior::{cave_rock, crystal, pat_match, world_box, Geom, KitDef, Place, PlaceKind, Tri, TOP};
use super::r3math::{obj_matrix, xform_point, V3};
use std::collections::HashMap;

const CELL: f32 = 64.0;

/// треугольники мира по клеткам сетки (для быстрых запросов)
#[derive(Default)]
pub struct World { tris: Vec<Tri>, grid: HashMap<(i32, i32), Vec<u32>> }

impl World {
    pub fn add_placed(&mut self, g: &Geom, pos: V3, rot: V3, sc: f32) {
        let m = obj_matrix(pos, rot, sc);
        for t in g.tris.iter() { self.add_tri([xform_point(&m, t[0]), xform_point(&m, t[1]), xform_point(&m, t[2])]); }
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

    /// свод над точкой: самая низкая поверхность не ниже `lo`
    pub fn roof(&self, x: f32, y: f32, lo: f32, hi: f32) -> Option<f32> {
        self.near(x, x, y, y).into_iter().filter_map(|i| plane_z(&self.tris[i as usize], x, y)).filter(|z| *z > lo && *z < hi).min_by(f32::total_cmp)
    }

    /// самая высокая поверхность над точкой в полосе высот `lo..hi`
    fn top(&self, x: f32, y: f32, lo: f32, hi: f32) -> Option<f32> {
        self.near(x, x, y, y).into_iter().filter_map(|i| plane_z(&self.tris[i as usize], x, y)).filter(|z| *z > lo && *z < hi).max_by(f32::total_cmp)
    }

    /// касается ли какой-нибудь треугольник коробки
    pub fn touches(&self, lo: V3, hi: V3) -> bool {
        // самая частая проверка генератора: без выделения памяти, повтор треугольника в соседней клетке не мешает
        let c = |v: f32| (v / CELL).floor() as i32;
        (c(lo[0])..=c(hi[0])).any(|a| (c(lo[1])..=c(hi[1])).any(|b| self.grid.get(&(a, b)).is_some_and(|l| l.iter().any(|&i| tri_box(&self.tris[i as usize], lo, hi)))))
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
        // настенная полка: доска на упорах держится за стену
        b"STAT" if id.contains("shelf") && !id.contains("bookshelf") && g.is_some_and(|g| g.max[2] - g.min[2] < 48.0) => Hold::Hang,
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
    #[cfg(test)]
    pub fn removed(&self) -> usize { self.floating.len() + self.overlap.len() + self.rugs.len() + self.outside.len() + self.in_wall.len() }
}

/// деталь с потолком: над её полом почти везде есть свод. Высота потолка (самая большая из проб); None — свода нет
fn ceiling(g: &Geom) -> Option<f32> {
    let (cx, cy) = ((g.min[0] + g.max[0]) / 2.0, (g.min[1] + g.max[1]) / 2.0);
    let (ax, ay) = ((g.max[0] - g.min[0]) * 0.25, (g.max[1] - g.min[1]) * 0.25);
    let mut w = World::default();
    w.add_placed(g, [0.0; 3], [0.0; 3], 1.0);
    let pts = [(cx, cy), (cx - ax, cy - ay), (cx + ax, cy - ay), (cx - ax, cy + ay), (cx + ax, cy + ay)];
    // пол — в нижней половине: у плоского потолка самая высокая поверхность под точкой — он сам
    let mid = (g.min[2] + g.max[2]) * 0.5;
    let v: Vec<f32> = pts.iter().filter_map(|&(x, y)| w.floor(x, y, g.min[2] - 1.0, mid).and_then(|f| w.top(x, y, f + 48.0, g.max[2] + 1.0))).collect();
    (v.len() >= 3).then(|| v.iter().copied().fold(f32::MIN, f32::max))
}

/// верхние концы висящей модели (у лозы-дуги их два): вершины, выше которых рядом ничего нет, из верхней половины
pub fn tips(g: &Geom) -> Vec<V3> {
    let cell = |v: &V3| ((v[0] / 24.0).floor() as i32, (v[1] / 24.0).floor() as i32);
    let mut top: HashMap<(i32, i32), V3> = HashMap::new();
    for v in g.tris.iter().flatten() { let e = top.entry(cell(v)).or_insert(*v); if v[2] > e[2] { *e = *v; } }
    let half = (g.min[2] + g.max[2]) * 0.5;
    let mut out: Vec<V3> = top.iter().filter(|(c, v)| v[2] >= half && (-1..=1).all(|a| (-1..=1).all(|b| top.get(&(c.0 + a, c.1 + b)).is_none_or(|o| o[2] <= v[2])))).map(|(_, v)| *v).collect();
    out.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    out
}

/// самая низкая точка модели в мире (по вершинам: габарит повёрнутой модели ниже неё)
pub fn mesh_low(g: &Geom, pos: V3, rot: V3, sc: f32) -> f32 {
    let m = obj_matrix(pos, rot, sc);
    g.tris.iter().flatten().map(|v| xform_point(&m, *v)[2]).fold(f32::MAX, f32::min)
}

/// основание предмета: низшая точка модели и пять точек под её нижней частью (ножка гриба, а не шляпка)
pub fn footing(g: &Geom, pos: V3, rot: V3, sc: f32) -> (f32, [(f32, f32); 5]) {
    let m = obj_matrix(pos, rot, sc);
    let v: Vec<V3> = g.tris.iter().flatten().map(|v| xform_point(&m, *v)).collect();
    let (low, top) = v.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[2]), a.1.max(p[2])));
    let cut = low + ((top - low) * 0.12).max(2.0);
    let (mut a, mut b) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in v.iter().filter(|p| p[2] <= cut) { for k in 0..2 { a[k] = a[k].min(p[k]); b[k] = b[k].max(p[k]); } }
    let (cx, cy, rx, ry) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (b[0] - a[0]) * 0.4, (b[1] - a[1]) * 0.4);
    (low, [(cx, cy), (cx - rx, cy - ry), (cx + rx, cy - ry), (cx - rx, cy + ry), (cx + rx, cy + ry)])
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
    let cave = kit.is_some_and(|k| k.cave);
    let flat = kit.is_some_and(|k| !k.free && !k.cave);
    // при снятии снимка ID с номером: «12|id»
    let name = |id: &str| -> String { id.split_once('|').map_or(id, |s| s.1).to_string() };
    let deck = |id: &str| kit.is_some_and(|k| !k.deck.is_empty() && { let id = name(id); k.deck.iter().any(|x| pat_match(x, &id)) });
    let mushroom = |id: &str| id.contains("mushroom") || id.contains("shroom") || id.contains("podplant");
    let to_wall = |id: &str| kit.and_then(|k| k.to_wall.iter().find(|(ids, _, _)| ids.iter().any(|x| pat_match(x, id)))).map(|w| (w.1, w.2));
    let base = |g: u32| g & !TOP;
    let mut cache: HashMap<String, Option<Geom>> = HashMap::new();
    let mut get = |id: &str| -> Option<Geom> { cache.entry(id.to_string()).or_insert_with(|| model(id).filter(|g| !g.is_empty())).clone() };
    let mut world = World::default();
    // габариты деталей и есть ли у них потолок: предмет вне всех деталей или под открытым небом детали со сводом — снаружи
    let mut shells: Vec<(V3, V3, bool)> = vec![];
    let mut roof_of: HashMap<String, Option<f32>> = HashMap::new();
    for p in places.iter().filter(|p| p.kind != PlaceKind::Decor) {
        if let Some(g) = get(&p.id) {
            world.add_placed(&g, p.pos, p.rot, p.sc);
            let r = *roof_of.entry(p.id.clone()).or_insert_with(|| ceiling(&g));
            let (lo, mut hi) = world_box(&g, p.pos, p.rot, p.sc);
            // у помещений на сетке верх — потолок: на балках над ним вещи не стоят
            if let Some(c) = r.filter(|_| flat) { hi[2] = p.pos[2] + c * p.sc; }
            shells.push((lo, hi, r.is_some()));
        }
    }
    // предметы снизу вверх: опора принимается раньше того, что на ней стоит
    // существо без модели (список существ) — столб в рост человека: в алтарь или сундук не ставится
    let actor_box = |p: &Place| -> (V3, V3) { ([p.pos[0] - 24.0, p.pos[1] - 24.0, p.pos[2]], [p.pos[0] + 24.0, p.pos[1] + 24.0, p.pos[2] + 120.0]) };
    let mut order: Vec<(usize, Option<(V3, V3)>)> = places.iter().enumerate().filter(|(_, p)| p.kind == PlaceKind::Decor)
        .map(|(i, p)| (i, get(&p.id).map(|g| world_box(&g, p.pos, p.rot, p.sc)).or_else(|| (hold(&p.id) == Hold::Actor).then(|| actor_box(p))))).collect();
    // существа — после обстановки: при наложении уходит существо, а не алтарь
    // россыпь и наполнение — последними: место им уступают снимки игры, а не наоборот
    order.sort_by_cached_key(|a| {
        let z = a.1.map_or(f32::MIN, |x| x.0[2]).to_bits() as i32;
        let g = places[a.0].grp;
        (hold(&places[a.0].id) == Hold::Actor, cave && g & TOP == 0 && g >= super::intfree::LAST_GRP, z ^ ((((z >> 31) as u32) >> 1) as i32))
    });
    // опора из обстановки — только из своего снимка (стол со своей посудой); чужой светильник столу не опора
    let mut decor_all = World::default();
    let mut decor_g: HashMap<u32, World> = HashMap::new();
    // опущенные предметы: их груз того же снимка опускается следом
    let mut shifts: Vec<(u32, V3, V3, f32)> = vec![];
    let empty = World::default();
    let mut boxes: Vec<(V3, V3, u32, bool, bool, bool, bool)> = vec![];
    let mut drop = vec![false; places.len()];
    let racks: Vec<(usize, u32, V3, V3)> = order.iter().filter(|o| super::inthouse::is_rack(&name(&places[o.0].id))).filter_map(|&(i, b)| b.map(|b| (i, base(places[i].grp), b.0, b.1))).collect();
    let on_rack = |r: &(usize, u32, V3, V3), i: usize, grp: u32, lo: &V3, hi: &V3| r.0 != i && r.1 == grp && (0..3).all(|k| lo[k] < r.3[k] + 3.0 && hi[k] > r.2[k] - 3.0);
    let mut racked: Vec<(usize, u32, V3, V3)> = vec![];
    // крюки и верёвки, которые держатся за потолок или стену: на них висят фонари того же снимка
    let hooks: Vec<(u32, V3, V3)> = order.iter().filter(|(i, _)| { let id = &places[*i].id; id.contains("hook") || id.contains("_rope_") || id.contains("roped_pole") })
        .filter_map(|(i, b)| b.map(|(l, u)| (base(places[*i].grp), l, u))).filter(|(_, l, u)| world.touches(l.map(|v| v - 4.0), u.map(|v| v + 4.0))).collect();
    // настил — целиком или никак: части одного снимка, которые касаются друг друга, держатся вместе. Довольно, чтобы
    // хоть одна часть касалась камня; настил, задевающий другой настил, не ставится весь
    let mut decks = World::default();
    let mut deck_done = vec![false; places.len()];
    // хозяйке кладок нужно место: факелы, лозы и мелочь из снимков, попавшие в её габарит, уступают (в свободное от камней место
    // она поставлена заранее)
    let mut gone = vec![false; places.len()];
    let nest = super::intfree::NEST_GRP..super::intfree::HANG_GRP;
    // жилы и рельсы поставлены по стенам и полу заранее: проверка их не трогает, а мешающее им (кроме самого камня) уходит
    let fixed = super::intfree::VEIN_GRP..super::intfree::CLUSTER_GRP;
    let firm: Vec<(V3, V3)> = order.iter().filter(|(i, _)| fixed.contains(&places[*i].grp) && hold(&places[*i].id) != Hold::Light && hold(&places[*i].id) != Hold::Free).filter_map(|(_, b)| *b)
        .map(|(l, u)| { let m = |k: usize| (u[k] - l[k]) * 0.15; ([l[0] + m(0), l[1] + m(1), l[2] + m(2)], [u[0] - m(0), u[1] - m(1), u[2] - m(2)]) }).collect();
    for (i, b) in order.iter().filter(|_| !firm.is_empty()) {
        let Some((lo, hi)) = b else { continue };
        if places[*i].kind != PlaceKind::Decor || fixed.contains(&places[*i].grp) || hi[2] - lo[2] < 4.0 { continue; }
        // у камня габарит много больше самого камня
        let s = if cave_rock(&name(&places[*i].id)) { 0.25 } else { 0.0 };
        if firm.iter().any(|k| (0..3).all(|x| { let m = (hi[x] - lo[x]) * s; lo[x] + m < k.1[x] && hi[x] - m > k.0[x] })) { gone[*i] = true; }
    }
    let keepers: Vec<(V3, V3)> = order.iter().filter(|(i, _)| nest.contains(&places[*i].grp) && hold(&places[*i].id) == Hold::Actor).filter_map(|(_, b)| *b).collect();
    for (i, b) in order.iter().filter(|_| !keepers.is_empty()) {
        let Some((lo, hi)) = b else { continue };
        if places[*i].kind != PlaceKind::Decor || nest.contains(&places[*i].grp) || hi[2] - lo[2] < 16.0 { continue; }
        if keepers.iter().any(|k| (0..3).all(|x| lo[x] < k.1[x] && hi[x] > k.0[x])) { gone[*i] = true; }
    }
    let parts: Vec<(usize, V3, V3)> = order.iter().filter(|(i, _)| deck(&places[*i].id)).filter_map(|(i, b)| b.map(|(l, u)| (*i, l, u))).collect();
    let mut seen = vec![false; parts.len()];
    for s in 0..parts.len() {
        if seen[s] { continue; }
        seen[s] = true;
        let mut set = vec![s];
        let mut k = 0;
        while k < set.len() {
            let a = parts[set[k]];
            for (n, b) in parts.iter().enumerate() {
                if !seen[n] && base(places[a.0].grp) == base(places[b.0].grp) && (0..3).all(|x| a.1[x] <= b.2[x] + 4.0 && b.1[x] <= a.2[x] + 4.0) { seen[n] = true; set.push(n); }
            }
            k += 1;
        }
        let held = set.iter().any(|&n| { let (_, l, u) = parts[n]; world.touches([l[0] - 4.0, l[1] - 4.0, l[2] - 4.0], [u[0] + 4.0, u[1] + 4.0, u[2] + 4.0]) });
        let out = !shells.is_empty() && set.iter().any(|&n| { let (_, l, u) = parts[n]; let c = [(l[0] + u[0]) / 2.0, (l[1] + u[1]) / 2.0, (l[2] + u[2]) / 2.0]; !shells.iter().any(|s| (0..3).all(|k| c[k] >= s.0[k] - 16.0 && (c[k] <= s.1[k] + 16.0 || k == 2 && !s.2))) });
        let clash = set.iter().any(|&n| { let (_, l, u) = parts[n]; decks.touches(l, u) });
        for &n in &set {
            let i = parts[n].0;
            deck_done[i] = true;
            if held && !clash && !out { continue; }
            drop[i] = true;
            if clash { res.overlap.push(places[i].id.clone()); } else if out { res.outside.push(places[i].id.clone()); } else { res.floating.push(places[i].id.clone()); }
        }
        if held && !clash && !out {
            for &n in &set {
                let i = parts[n].0;
                let Some(g) = get(&places[i].id) else { continue };
                decks.add_placed(&g, places[i].pos, places[i].rot, places[i].sc);
                decor_all.add_placed(&g, places[i].pos, places[i].rot, places[i].sc);
                decor_g.entry(base(places[i].grp)).or_default().add_placed(&g, places[i].pos, places[i].rot, places[i].sc);
            }
        }
    }
    // снятые кострища: их решётка, котёл и дрова тоже не нужны
    let mut no_fire: Vec<(u32, V3)> = vec![];
    for (i, bx) in order {
        if deck_done[i] { continue; }
        let Some((mut lo, mut hi)) = bx else { continue };
        if gone[i] { drop[i] = true; continue; }
        if fixed.contains(&places[i].grp) { boxes.push((lo, hi, places[i].grp, false, false, false, true)); continue; }
        let id = places[i].id.clone();
        let h = hold(&id);
        let grp0 = base(places[i].grp);
        if let Some(s) = shifts.iter().find(|s| s.0 == grp0 && lo[2] >= s.2[2] - 12.0 && lo[0] < s.2[0] && hi[0] > s.1[0] && lo[1] < s.2[1] && hi[1] > s.1[1]) {
            places[i].pos[2] -= s.3;
            lo[2] -= s.3;
            hi[2] -= s.3;
        }
        let decor = decor_g.get(&grp0).unwrap_or(&empty);
        let grown_id = |id: &str| cave_rock(id) || crystal(id) || id.starts_with("rock_") || id.starts_with("egg_kwama") || id.contains("minercave_grill");
        let sup = |x: f32, y: f32, lo_z: f32, hi_z: f32, decor: &World| world.floor(x, y, lo_z, hi_z).into_iter().chain(decor.floor(x, y, lo_z, hi_z)).fold(None, |a: Option<f32>, z| Some(a.map_or(z, |a| a.max(z))));
        let pts = |lo: V3, hi: V3| -> [(f32, f32); 5] {
            let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
            let (ax, ay) = ((hi[0] - lo[0]) * 0.2, (hi[1] - lo[1]) * 0.2);
            [(cx, cy), (cx - ax, cy - ay), (cx + ax, cy - ay), (cx - ax, cy + ay), (cx + ax, cy + ay)]
        };
        let height = hi[2] - lo[2];
        let camp = (super::intfree::CAMP_GRP..super::intfree::CAMP_GRP + 64).contains(&grp0);
        // подвешено за верх к вещи своего же места (колокол на раме): под ним опоры нет, и опускать его нельзя
        let hung = camp && height >= 16.0 && decor.touches([lo[0], lo[1], hi[2] - 4.0], [hi[0], hi[1], hi[2] + 6.0]);
        // посадка по ножке, а не по габариту: гриб стоит на склоне ножкой, хотя шляпка задевает склон выше, и не
        // уходит в пол по самую шляпку; то же с факелом на шесте. Россыпь и наполнение — только на ровном месте
        if cave && !hung && h != Hold::HangTop && !id.contains('|') && height >= 8.0 {
            let added = places[i].grp & TOP == 0 && places[i].grp >= super::intfree::LAST_GRP;
            let stem = mushroom(&id) && h != Hold::HangTop || id.contains("tikitorch");
            if let Some(g) = get(&id).filter(|_| stem || added && !crystal(&id) || h == Hold::Drop && !grown_id(&id)) {
                let (low, foot) = footing(&g, places[i].pos, places[i].rot, places[i].sc);
                let (dn, up) = if stem || added { (160.0, height * 0.7) } else { (24.0, 6.0) };
                let fl: Vec<Option<f32>> = foot.iter().map(|&(x, y)| sup(x, y, low - dn, low + up, decor)).collect();
                let zs: Vec<f32> = fl.iter().flatten().copied().collect();
                let (mn, mx) = zs.iter().fold((f32::MAX, f32::MIN), |a, z| (a.0.min(*z), a.1.max(*z)));
                let wide = (foot[2].0 - foot[1].0).abs().max((foot[3].1 - foot[1].1).abs());
                let steep = mx - mn > if !stem { (height * 0.45).clamp(10.0, 32.0) } else if added { (wide * 1.1).clamp(4.0, 16.0) } else { (height * 0.25).max(12.0) };
                // яйцо кладки лежит и на неровном полу: чуть утоплено с высокой стороны
                let egg = (super::intfree::NEST_GRP..super::intfree::HANG_GRP).contains(&places[i].grp) || places[i].grp & super::interior::TOP == 0 && places[i].grp >= super::intfree::FILL_GRP && id.starts_with("egg_");
                if egg && fl[0].is_some() && zs.len() >= 3 && mx - mn < if h == Hold::Actor { 96.0 } else { 48.0 } {
                    let dz = low - (mn + (mx - mn) * 0.4) + 1.0;
                    places[i].pos[2] -= dz;
                    lo[2] -= dz;
                    hi[2] -= dz;
                    drop[i] = false;
                } else if (stem || added) && (fl[0].is_none() || added && (zs.len() < if stem { 5 } else { 4 } || steep)) { if std::env::var_os("MFRCS_SETTLE_DBG").is_some() { eprintln!("посадка {id}: {zs:?} шаг {}", mx - mn); } drop[i] = true; res.floating.push(id); continue; }
                let dz = if egg { 0.0 } else if stem {
                    if low > mn - 1.0 && !steep { low - mn + 2.0 } else if mx - low > height * 0.45 { low - (mx - height * 0.2) } else { 0.0 }
                } else if added { low - mn } else if fl[0].is_some() && zs.len() >= 3 && mx - mn <= 20.0 && low - mn > 5.0 { low - mn - 2.0 } else { 0.0 };
                if dz.abs() > 0.5 {
                    shifts.push((grp0, lo, hi, dz));
                    places[i].pos[2] -= dz;
                    lo[2] -= dz;
                    hi[2] -= dz;
                }
            }
        }
        let (zl, zh) = (lo[2] - 10.0, lo[2] + (height * 0.5).clamp(4.0, 40.0));
        let p5 = pts(lo, hi);
        let hits = p5.iter().map(|&(x, y)| sup(x, y, zl, zh, decor)).collect::<Vec<_>>();
        // снаружи помещения: не над деталью или над крышей / в пустоте у детали со сводом (над деталью без свода — можно)
        if !shells.is_empty() {
            let (cx, cy, cz) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0);
            let over: Vec<&(V3, V3, bool)> = shells.iter().filter(|s| cx >= s.0[0] && cx <= s.1[0] && cy >= s.0[1] && cy <= s.1[1] && cz >= s.0[2] - 16.0 && (cz <= s.1[2] + 16.0 || !s.2)).collect();
            // щели между деталями потолка не считаются дырой
            let covered = || pts(lo, hi).iter().any(|&(x, y)| world.above(x, y, cz, cz + 4096.0));
            let on_roof = flat && !over.is_empty() && over.iter().all(|s| s.2 && lo[2] > s.1[2] - 4.0);
            if over.is_empty() || on_roof || over.iter().any(|s| s.2) && !covered() { if std::env::var_os("MFRCS_SETTLE_DBG").is_some() { eprintln!("снаружи {id} at {:?}", places[i].pos); } drop[i] = true; res.outside.push(id); continue; }
        }
        // порода пещеры вросла в стену, пол или другой камень: довольно касания
        let grown = cave && (cave_rock(&name(&id)) || crystal(&name(&id)) || name(&id).starts_with("door_cavern")) && { let (a, b) = ([lo[0] - 4.0, lo[1] - 4.0, lo[2] - 4.0], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0]); world.touches(a, b) || decor.touches(a, b) };
        let mut ok = grown || h == Hold::Free || h != Hold::HangTop && (hits[0].is_some() || hits.iter().filter(|h| h.is_some()).count() >= 2);
        // статика, утопленная в пол (камни, валуны, балки): пол проходит сквозь её нижнюю часть
        // утоплена может быть только вросшая статика (камни, балки, растения), не мебель и не очаг: на склоне
        // середина очага в земле, а края в воздухе
        let rooted = !(id.starts_with("furn_") || id.starts_with("light_") || id.contains('|') && id.split_once('|').is_some_and(|s| s.1.starts_with("furn_") || s.1.starts_with("light_")));
        // утоплена — пол заметно выше низа (сундук, стоящий на полу, не утоплен)
        let sunk_v = rooted && height >= 16.0 && sup(p5[0].0, p5[0].1, lo[2] + (height * 0.1).max(4.0), lo[2] + height * 0.7, decor).is_some();
        let sunk = || sunk_v;
        // место, снятое с игры целиком, держится само за себя: колокол — за раму, чаша — за алтарь
        if !ok && camp { ok = decor.touches([lo[0] - 6.0, lo[1] - 6.0, lo[2] - 6.0], [hi[0] + 6.0, hi[1] + 6.0, hi[2] + 6.0]); }
        if !ok {
            match h {
                Hold::Actor => ok = sup(p5[0].0, p5[0].1, lo[2] - 96.0, lo[2] + 48.0, decor).is_some(),
                Hold::Light => {
                    // висит: верхней частью касается стены или свода детали, либо держится за обстановку своего снимка;
                    // чужой предмет рядом — не опора (бра у косяка, которого здесь нет, висело бы в воздухе)
                    let (a, b) = ([lo[0] - 4.0, lo[1] - 4.0, lo[2] + height * 0.4], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0]);
                    ok = world.touches(a, b) || decor.touches([lo[0] - 4.0, lo[1] - 4.0, lo[2] - 4.0], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0])
                        // крюк выше фонаря и до него ещё не дошла очередь
                        || hooks.iter().any(|(g, l, u)| *g == grp0 && (0..3).all(|k| l[k] < hi[k] + 4.0 && u[k] > lo[k] - 4.0));
                }
                Hold::Hang => ok = world.touches([lo[0] - 4.0, lo[1] - 4.0, lo[2] - 4.0], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0]) || sunk(),
                // лоза длиннее пещеры по высоте: в игре её верх уходит сквозь свод, а низ висит у самого пола
                Hold::HangTop if cave => ok = world.touches([lo[0] - 4.0, lo[1] - 4.0, lo[2] + height * 0.15], [hi[0] + 4.0, hi[1] + 4.0, hi[2] + 4.0]),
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
        // оружие лежит на крючьях стойки сбоку: опоры прямо под ним нет, держит сама стойка своего места
        if !ok && h == Hold::Stand && racks.iter().any(|r| on_rack(r, i, grp0, &lo, &hi)) { ok = true; racked.push((i, grp0, lo, hi)); }
        if !ok {
            if std::env::var_os("MFRCS_SETTLE_DBG").is_some() {
                let wide = sup(p5[0].0, p5[0].1, lo[2] - 64.0, hi[2], decor);
                eprintln!("висит {id} {h:?} at {:.0},{:.0} lo {:.0} h {:.0} размер {:.0}x{:.0}; опора рядом {:?}; касается {}", places[i].pos[0], places[i].pos[1], lo[2], height, hi[0] - lo[0], hi[1] - lo[1], wide.map(|z| (z - lo[2]).round()), world.touches(lo, hi) || decor.touches(lo, hi));
            }
            drop[i] = true; res.floating.push(id); continue;
        }
        if cave {
            let bare = name(&id);
            // кострище: вокруг должно быть свободно. Стены с двух противоположных сторон — это ход, а не место у огня
            if let Some((_, r)) = kit.and_then(|k| k.open.iter().find(|(ids, _)| ids.iter().any(|x| pat_match(x, &bare)))) {
                let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
                let shut: Vec<bool> = (0..16).map(|k| {
                    let (s, c) = (k as f32 * std::f32::consts::PI / 8.0).sin_cos();
                    let mut d = 48.0;
                    while d <= *r {
                        let (x, y) = (cx + c * d, cy + s * d);
                        if world.touches([x - 8.0, y - 8.0, lo[2] + 48.0], [x + 8.0, y + 8.0, lo[2] + 80.0]) || world.floor(x, y, lo[2] - 64.0, lo[2] + 48.0).is_none() { return true; }
                        d += 16.0;
                    }
                    false
                }).collect();
                if (0..8).filter(|&k| shut[k] && shut[k + 8]).count() > 1 {
                    no_fire.push((grp0, [cx, cy, lo[2]]));
                    drop[i] = true;
                    res.outside.push(id);
                    continue;
                }
            }
            if (super::interior::bare_fire(&bare) || bare.contains("cauldron") || bare.contains("grill") || bare.contains("spit")) && no_fire.iter().any(|(g, p)| *g == grp0 && (p[0] - places[i].pos[0]).hypot(p[1] - places[i].pos[1]) < 112.0) { drop[i] = true; res.outside.push(id); continue; }
            // вещь на краю помоста или уступа: под серединой и почти всей площадью должна быть опора, и ковёр не
            // висит между двумя помостами
            let (w, l) = (hi[0] - lo[0], hi[1] - lo[1]);
            let rug = height < 8.0 && w * l > 48.0 * 48.0;
            if !grown && (matches!(h, Hold::Stand | Hold::Drop) && w.max(l) >= 20.0 && !bare.starts_with("rock_") && !bare.starts_with("egg_kwama") || rug) && !sunk() {
                let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
                let held = |f: f32| [(0.0, 0.0), (-f, -f), (f, -f), (-f, f), (f, f)].iter().map(|(a, b)| sup(cx + a * w, cy + b * l, lo[2] - 28.0, zh, decor).is_some()).collect::<Vec<bool>>();
                let v = held(if rug { 0.25 } else { 0.3 });
                if !hung && (!v[0] || v.iter().filter(|x| !**x).count() > usize::from(!rug)) {
                    if std::env::var_os("MFRCS_SETTLE_DBG").is_some() { eprintln!("на краю {id} at {:.0},{:.0} lo {:.0}: {v:?}", places[i].pos[0], places[i].pos[1], lo[2]); }
                    drop[i] = true;
                    res.floating.push(id);
                    continue;
                }
            }
            // чужая вещь не торчит сквозь настил
            let (mx, my) = (w * 0.2, l * 0.2);
            if h != Hold::HangTop && h != Hold::Actor && !decor.touches([lo[0] + mx, lo[1] + my, lo[2] + 6.0], [hi[0] - mx, hi[1] - my, hi[2] - 2.0]) && height > 12.0 && decks.touches([lo[0] + mx, lo[1] + my, lo[2] + 6.0], [hi[0] - mx, hi[1] - my, hi[2] - 2.0]) { drop[i] = true; res.overlap.push(id); continue; }
        }
        // лежащее на полу (кости, сундуки) не парит: низ модели по вершинам опускается на пол, кости чуть
        // утапливаются в него
        // то же для мелочи на опоре (книги, свитки, ингредиенты на алтаре): модель в сборке бывает другой, чем
        // в игре, и снимок оставлял её на несколько единиц над поверхностью
        if ok && !hung && !grown && (h == Hold::Drop || h == Hold::Stand) && !sunk() && !id.contains("ashpit") && !id.contains("rock_") && !id.contains("minercave_grill") {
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
        // (вещи цельного места не двигаются: сдвинутая рама бросила бы свои колокола)
        if h == Hold::Drop && height >= 16.0 && !camp && !grown && !sunk() && !id.contains("rock_") && !id.contains("minercave_grill") && !(cave && id.contains("egg_kwama")) {
            let (sx, sy) = ((hi[0] - lo[0]) * 0.25, (hi[1] - lo[1]) * 0.25);
            let core = |d: [f32; 2]| ([lo[0] + sx + d[0], lo[1] + sy + d[1], lo[2] + height * 0.3], [hi[0] - sx + d[0], hi[1] - sy + d[1], hi[2] - height * 0.2]);
            let shell = |d: [f32; 2]| ([lo[0] + 2.0 + d[0], lo[1] + 2.0 + d[1], lo[2] + height * 0.3], [hi[0] - 2.0 + d[0], hi[1] - 2.0 + d[1], hi[2] - height * 0.2]);
            let (a, b) = core([0.0; 2]);
            let (c, e) = shell([0.0; 2]);
            // отодвигается только стоящее на полу детали (урна на алтаре у стены — как в игре)
            let on_floor = world.floor((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2] - 10.0, lo[2] + 10.0).is_some();
            if cave && mushroom(&id) {
                // гриб касается стены шляпкой — так и растёт; стоящий в самой стене убирается, если он не из снимка
                if world.touches(a, b) && places[i].grp >= super::intfree::LAST_GRP { drop[i] = true; res.in_wall.push(id); continue; }
            } else if world.touches(a, b) || on_floor && world.touches(c, e) {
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
                        // на новом месте пол пещеры бывает ниже
                        if let Some(g) = get(&id).filter(|_| cave) {
                            let (low, foot) = footing(&g, places[i].pos, places[i].rot, places[i].sc);
                            let mn = foot.iter().filter_map(|&(x, y)| world.floor(x, y, low - 20.0, low + 10.0)).fold(f32::MAX, f32::min);
                            let dz = low - mn;
                            if dz > 1.0 && dz <= 20.0 { places[i].pos[2] -= dz; lo[2] -= dz; hi[2] -= dz; }
                        }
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
        let rock = cave && cave_rock(&name(&id));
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
            // грибы не растут друг в друге: и из одного снимка тоже (там допуск больше — авторы сажали их тесно)
            if cave && mushroom(&id) && b.5 {
                let iz = hi[2].min(b.1[2]) - lo[2].max(b.0[2]);
                let a = ((hi[0] - lo[0]) * (hi[1] - lo[1])).min((b.1[0] - b.0[0]) * (b.1[1] - b.0[1]));
                if iz > 0.0 && ix * iy > if same { 0.25 } else { 0.05 } * a.max(1.0) { res.overlap.push(id.clone()); clash = true; break; }
            }
            if cave && rock && b.6 { continue; }
            // лоза свисает и вплотную к валуну: сравнивать её с его коробкой слишком строго
            if cave && h == Hold::HangTop && b.6 { continue; }
            // кристалл срастается с камнями, и грибы растут вплотную к нему
            if cave && crystal(&name(&id)) && (b.5 || b.6) { continue; }
            if same && (b.2 & TOP == 0 && grp & TOP == 0 || b.1[2] <= lo[2] + 8.0 || hi[2] <= b.0[2] + 8.0) || flat || b.3 { continue; }
            let iz = (hi[2].min(b.1[2]) - lo[2].max(b.0[2])).max(0.0);
            // существо не стоит в яме, алтаре, сундуке: его столб задевает высокий предмет
            if h == Hold::Actor && iz > 0.0 && b.1[2] - b.0[2] >= 16.0 && ix * iy > 0.1 * (hi[0] - lo[0]) * (hi[1] - lo[1]) { res.overlap.push(id.clone()); clash = true; break; }
            let va = (hi[0] - lo[0]) * (hi[1] - lo[1]) * (hi[2] - lo[2]);
            let vb = (b.1[0] - b.0[0]) * (b.1[1] - b.0[1]) * (b.1[2] - b.0[2]);
            // ящики и мебель разных снимков не входят друг в друга совсем (допуск — щель меша)
            let lim = if b.4 && h == Hold::Drop || same { 0.04 } else { 0.25 };
            if ix * iy * iz > lim * va.min(vb).max(1.0) { if std::env::var_os("MFRCS_SETTLE_DBG").is_some() { eprintln!("врезка {id} в коробку {:?} {:?}", b.0, b.1); } res.overlap.push(id.clone()); clash = true; break; }
        }
        if clash { drop[i] = true; continue; }
        // решётка над очагом шахтёров стоит ниже: в игре её ножки уходят в камень
        if id.contains("minercave_grill") && !id.contains('|') { places[i].pos[2] -= 8.0; }
        if let Some(g) = get(&id) {
            decor_all.add_placed(&g, places[i].pos, places[i].rot, places[i].sc);
            // трава и грибы — не опора: факел, «стоящий» на листьях, висел в воздухе
            if !(cave && name(&id).starts_with("flora_")) { decor_g.entry(base(grp)).or_default().add_placed(&g, places[i].pos, places[i].rot, places[i].sc); }
        }
        boxes.push((lo, hi, grp, flat, h == Hold::Drop, mushroom(&id), rock));
    }
    // стойку убрала проверка — убирается и оружие с неё
    for (i, g, lo, hi) in racked { if !drop[i] && !racks.iter().any(|r| !drop[r.0] && on_rack(r, i, g, &lo, &hi)) { drop[i] = true; res.floating.push(places[i].id.clone()); } }
    // поза «прислонён» (щит у стены или алтаря, опрокинутая скамейка у урны): опора ищется среди того, что осталось
    // после проверки — вещь, убранная ею, опорой не считается. Без опоры предмет ложится плашмя на тот же уровень.
    let kept: Vec<(usize, V3, V3)> = (0..places.len()).filter(|&j| !drop[j] && places[j].kind == PlaceKind::Decor)
        .filter_map(|j| get(&places[j].id).map(|g| { let (l, u) = world_box(&g, places[j].pos, places[j].rot, places[j].sc); (j, l, u) })).collect();
    // дощатая дверь пещеры без рамы (её кольев, балок или проёма рядом не осталось) стояла бы посреди зала сама по себе
    if cave {
        for &(i, lo, hi) in kept.iter().filter(|k| name(&places[k.0].id).starts_with("door_cavern")) {
            let framed = kept.iter().any(|(j, l, u)| *j != i && base(places[*j].grp) == base(places[i].grp)
                && ["pathspear", "cavern_beam", "doorway", "plank", "_wall"].iter().any(|f| places[*j].id.contains(f)) && (0..3).all(|k| l[k] < hi[k] + 12.0 && u[k] > lo[k] - 12.0));
            if !framed { drop[i] = true; res.floating.push(places[i].id.clone()); }
        }
    }
    let snap = |a: f32| (a / std::f32::consts::PI).round() * std::f32::consts::PI;
    for &(i, lo, hi) in &kept {
        let id = places[i].id.clone();
        if drop[i] || !matches!(hold(&id), Hold::Stand | Hold::Drop) || crystal(&name(&id)) { continue; }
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
    fn weapons_stay_on_their_rack() {
        let model = |id: &str| -> Option<Geom> { Some(match id {
            "floor" => bx([-256.0, -256.0, -8.0], [256.0, 256.0, 0.0]),
            "wall" => bx([-256.0, 100.0, 0.0], [256.0, 116.0, 256.0]),
            "furn_uni_weaponrack_01" => bx([-3.0, -5.0, -35.0], [3.0, 5.0, 35.0]),
            "dagger" => bx([-16.0, -1.0, -3.0], [16.0, 1.0, 3.0]),
            _ => return None,
        }) };
        let mut v = vec![pl("floor", [0.0; 3], PlaceKind::Piece, 0), pl("wall", [0.0; 3], PlaceKind::Piece, 0),
            pl("furn_uni_weaponrack_01", [0.0, 95.0, 100.0], PlaceKind::Decor, 1), pl("dagger", [6.0, 89.0, 80.0], PlaceKind::Decor, 1),
            // кинжал другого места, без стойки
            pl("dagger", [150.0, 89.0, 80.0], PlaceKind::Decor, 2)];
        let r = settle(&mut v, &model, &|id: &str| if id == "dagger" { Hold::Stand } else { Hold::Free });
        assert_eq!(r.floating, vec!["dagger".to_string()]);
        assert!(v.iter().any(|p| p.id == "dagger" && p.grp == 1));
    }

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

    /// комната с плоским потолком (стили на сетке): стоящее на крыше уходит вместе со своим грузом, стоящее внутри остаётся
    #[test]
    fn nothing_stands_on_the_roof() {
        let model = |id: &str| -> Option<Geom> { Some(match id {
            "room" => { let mut g = bx([-128.0, -128.0, -8.0], [128.0, 128.0, 0.0]); g.merge(&bx([-128.0, -128.0, 240.0], [128.0, 128.0, 248.0])); g.merge(&bx([-128.0, -8.0, 248.0], [128.0, 8.0, 330.0])); g }
            "table" => bx([-30.0, -30.0, 0.0], [30.0, 30.0, 50.0]),
            "plate" => bx([-8.0, -8.0, 0.0], [8.0, 8.0, 2.0]),
            _ => return None,
        }) };
        let kit = KitDef::default();
        let mut v = vec![pl("room", [0.0; 3], PlaceKind::Piece, 0), pl("table", [60.0, 60.0, 0.0], PlaceKind::Decor, 1), pl("plate", [60.0, 60.0, 50.0], PlaceKind::Decor, 1),
            pl("table", [60.0, 60.0, 248.0], PlaceKind::Decor, 2), pl("plate", [60.0, 60.0, 298.0], PlaceKind::Decor, 2)];
        let r = settle_kit(&mut v, &model, &|_| Hold::Stand, Some(&kit));
        assert_eq!(r.outside.len(), 2, "{r:?}");
        assert!(v.len() == 3 && v.iter().all(|p| p.pos[2] < 100.0));
    }

    /// пещера: кострище не в ходе, настил целиком или никак, вещи не свешиваются с края, грибы не друг в друге
    #[test]
    fn cave_rules_keep_passages_free_and_decks_whole() {
        let model = |id: &str| -> Option<Geom> { Some(match id {
            "floor" => bx([-600.0, -600.0, -8.0], [600.0, 600.0, 0.0]),
            "wall" => bx([-600.0, -8.0, 0.0], [600.0, 8.0, 256.0]),
            "pit" => bx([-30.0, -30.0, 0.0], [30.0, 30.0, 20.0]),
            "deck_a" | "deck_b" => bx([-64.0, -64.0, -4.0], [64.0, 64.0, 4.0]),
            "post" => bx([-8.0, -8.0, 0.0], [8.0, 8.0, 96.0]),
            "sack" => bx([-24.0, -24.0, 0.0], [24.0, 24.0, 40.0]),
            "x_mushroom" => bx([-16.0, -16.0, 0.0], [16.0, 16.0, 30.0]),
            _ => return None,
        }) };
        let hold = |id: &str| match id { "sack" => Hold::Drop, "x_mushroom" => Hold::Stand, "pit" => Hold::Light, _ => Hold::Hang };
        let kit = super::super::interior::parse_kits("[t]\npieces = floor\ncave = 1\ndeck = deck_*, post\nopen = pit | 176\n").remove(0);
        let run = |mut v: Vec<Place>| { settle_kit(&mut v, &model, &hold, Some(&kit)); v.into_iter().filter(|p| p.kind == PlaceKind::Decor).map(|p| p.id).collect::<Vec<_>>() };
        let base = || vec![pl("floor", [0.0; 3], PlaceKind::Piece, 0)];
        // ход: стены по обе стороны; у одной стены — место у огня
        let mut hall = base();
        hall.push(pl("wall", [0.0, 128.0, 0.0], PlaceKind::Piece, 0));
        hall.push(pl("pit", [0.0; 3], PlaceKind::Decor, 1));
        assert_eq!(run(hall.clone()), vec!["pit"]);
        hall.insert(1, pl("wall", [0.0, -128.0, 0.0], PlaceKind::Piece, 0));
        assert!(run(hall).is_empty());
        // настил держится столбом: обе части остаются, хотя вторая ни на чём не стоит; мешок над пустотой — нет
        let deck = |post: bool| { let mut v = base(); if post { v.push(pl("post", [0.0; 3], PlaceKind::Decor, 1)); }
            v.push(pl("deck_a", [0.0, 0.0, 96.0], PlaceKind::Decor, 1)); v.push(pl("deck_b", [128.0, 0.0, 96.0], PlaceKind::Decor, 1));
            v.push(pl("sack", [150.0, 0.0, 100.0], PlaceKind::Decor, 1)); v.push(pl("sack", [0.0, 60.0, 100.0], PlaceKind::Decor, 1)); v };
        let on = run(deck(true));
        assert_eq!(on.iter().filter(|i| i.starts_with("deck")).count(), 2);
        assert_eq!(on.iter().filter(|i| *i == "sack").count(), 1);
        assert!(!run(deck(false)).iter().any(|i| i.starts_with("deck")));
        // грибы одного снимка и россыпи
        let mut m = base();
        m.push(pl("x_mushroom", [0.0; 3], PlaceKind::Decor, 1));
        m.push(pl("x_mushroom", [6.0, 0.0, 0.0], PlaceKind::Decor, 1));
        m.push(pl("x_mushroom", [28.0, 0.0, 0.0], PlaceKind::Decor, super::super::intfree::LAST_GRP));
        m.push(pl("x_mushroom", [80.0, 0.0, 0.0], PlaceKind::Decor, super::super::intfree::LAST_GRP));
        assert_eq!(run(m).len(), 2);
    }

    /// гриб на склоне: ножка в полу со всех сторон, хотя шляпка касается склона выше; не утоплен по шляпку; факел не
    /// держится за траву; на крутом месте россыпь не растёт
    #[test]
    fn cave_mushrooms_stand_on_their_stems() {
        let slope = |k: f32| { let mut g = Geom::default(); let z = |x: f32| x * k; g.add_tri([[-300.0, -300.0, z(-300.0)], [300.0, -300.0, z(300.0)], [300.0, 300.0, z(300.0)]]); g.add_tri([[-300.0, -300.0, z(-300.0)], [300.0, 300.0, z(300.0)], [-300.0, 300.0, z(-300.0)]]); g };
        let mushroom = || { let mut g = bx([-5.0, -5.0, -30.0], [5.0, 5.0, 20.0]); let c = bx([-30.0, -30.0, 20.0], [30.0, 30.0, 40.0]); for t in c.tris.iter() { g.add_tri(*t); } g };
        let model = move |id: &str| -> Option<Geom> { Some(match id {
            "floor" => slope(0.4), "steep" => slope(1.6), "x_mushroom" => mushroom(),
            "flora_grass" => bx([-40.0, -40.0, 0.0], [40.0, 40.0, 40.0]),
            "light_tikitorch00" => bx([-2.0, -2.0, 0.0], [2.0, 2.0, 120.0]),
            _ => return None,
        }) };
        let hold = |id: &str| match id { "light_tikitorch00" => Hold::Light, _ => Hold::Drop };
        let kit = super::super::interior::parse_kits("[t]\npieces = floor\ncave = 1\n").remove(0);
        let run = |floor: &str, d: Vec<Place>| { let mut v = vec![pl(floor, [0.0; 3], PlaceKind::Piece, 0)]; v.extend(d); settle_kit(&mut v, &model, &hold, Some(&kit)); v.remove(0); v };
        let last = super::super::intfree::LAST_GRP;
        // висит (низ на 20 выше склона) и утоплен по шляпку
        for z in [50.0, -10.0] {
            let v = run("floor", vec![pl("x_mushroom", [0.0, 0.0, z], PlaceKind::Decor, last)]);
            assert_eq!(v.len(), 1);
            let low = v[0].pos[2] - 30.0;
            assert!(low <= -2.0 && low > -25.0, "{z}: {low}");
        }
        assert!(run("steep", vec![pl("x_mushroom", [0.0, 0.0, 30.0], PlaceKind::Decor, last)]).is_empty());
        let v = run("floor", vec![pl("flora_grass", [0.0; 3], PlaceKind::Decor, 1), pl("light_tikitorch00", [0.0, 0.0, 35.0], PlaceKind::Decor, 1)]);
        assert!(v.iter().find(|p| p.id.starts_with("light")).unwrap().pos[2] < 0.0);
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
