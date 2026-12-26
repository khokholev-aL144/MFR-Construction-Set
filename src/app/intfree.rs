//! Свободная сборка интерьера: детали не на сетке (двемерские коридоры, пещеры, гробницы Велоти) стыкуются
//! проёмами на краях габарита (`sockets`): новая деталь ставится так, чтобы её проём совпал с открытым
//! проёмом уже поставленной, и не должна врезаться в соседей. Лестницы и спуски (проёмы на разной высоте)
//! переводят сборку на следующий уровень.

use super::interior::*;
use super::r3math::{obj_matrix, xform_point, V3};
use std::collections::HashMap;

/// шаг сетки столбцов для проверки пересечений
const COL: f32 = 16.0;
/// шаг сетки схемы пола
pub const FLOOR_CELL: f32 = 32.0;
/// перепад пола между проёмами, с которого деталь считается лестницей
pub const STAIR_DROP: f32 = 96.0;

/// деталь свободной сборки
#[derive(Clone, Debug)]
pub struct FreePiece {
    pub id: String,
    pub sockets: Vec<Socket>,
    pub min: V3,
    pub max: V3,
    /// занятые столбцы (сетка 16 в системе детали) для каждого поворота: клетка и высоты от и до
    cols: [Vec<(i32, i32, f32, f32)>; 4],
    /// пол для схемы: клетки 32 в системе детали и высота
    pub floor: Vec<(i32, i32, f32)>,
    pub with: Vec<String>,
    /// как часто деталь берётся (по ячейкам-образцам стиля), 1 — как все
    pub weight: f32,
    /// составной зал из плиток: плитки (ID, сдвиг, поворот) вместо самой детали, и размер в плитках
    pub parts: Vec<(String, V3, usize)>,
    pub size: (usize, usize),
    /// плитка зала: сама в сборку не идёт
    pub part_only: bool,
}

impl FreePiece {
    pub fn is_stair(&self) -> bool {
        let (lo, hi) = self.sockets.iter().fold((f32::MAX, f32::MIN), |a, s| (a.0.min(s.floor), a.1.max(s.floor)));
        self.sockets.len() >= 2 && hi - lo >= STAIR_DROP
    }
    /// камера, снятая с игры (`add_chambers`)
    pub fn chamber(&self) -> bool { self.size == (0, 0) && !self.parts.is_empty() }
}

/// столбцы, которые занимает геометрия после поворота на q четвертей
fn columns(g: &Geom, q: usize) -> Vec<(i32, i32, f32, f32)> {
    let mut m: HashMap<(i32, i32), (f32, f32)> = HashMap::new();
    // габарит после поворота: геометрия у самого края (стены по краю, срезы проёмов) не в счёт — соседние
    // детали могут стоять вплотную
    let (c0, c1) = (rot_cw(g.min, q), rot_cw(g.max, q));
    let (bx0, bx1, by0, by1) = (c0[0].min(c1[0]) + 6.0, c0[0].max(c1[0]) - 6.0, c0[1].min(c1[1]) + 6.0, c0[1].max(c1[1]) - 6.0);
    let mark = |m: &mut HashMap<(i32, i32), (f32, f32)>, x: f32, y: f32, z0: f32, z1: f32| {
        if x < bx0 || x > bx1 || y < by0 || y > by1 { return; }
        let k = ((x / COL).floor() as i32, (y / COL).floor() as i32);
        let e = m.entry(k).or_insert((z0, z1));
        e.0 = e.0.min(z0);
        e.1 = e.1.max(z1);
    };
    for t in g.tris.iter() {
        let p = [rot_cw(t[0], q), rot_cw(t[1], q), rot_cw(t[2], q)];
        let z0 = p[0][2].min(p[1][2]).min(p[2][2]);
        let z1 = p[0][2].max(p[1][2]).max(p[2][2]);
        // рёбра — всегда (вертикальные стены в плане — отрезки)
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let n = (len / 8.0).ceil() as usize + 1;
            for i in 0..=n {
                let s = i as f32 / n as f32;
                mark(&mut m, a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s, z0, z1);
            }
        }
        // внутренность: центры клеток внутри треугольника
        let d = (p[1][1] - p[2][1]) * (p[0][0] - p[2][0]) + (p[2][0] - p[1][0]) * (p[0][1] - p[2][1]);
        if d.abs() < 1.0 { continue; }
        let (x0, x1) = (p[0][0].min(p[1][0]).min(p[2][0]), p[0][0].max(p[1][0]).max(p[2][0]));
        let (y0, y1) = (p[0][1].min(p[1][1]).min(p[2][1]), p[0][1].max(p[1][1]).max(p[2][1]));
        let (i0, i1, j0, j1) = ((x0 / COL).floor() as i32, (x1 / COL).floor() as i32, (y0 / COL).floor() as i32, (y1 / COL).floor() as i32);
        if (i1 - i0 + 1) * (j1 - j0 + 1) > 20000 { continue; }
        for i in i0..=i1 {
            for j in j0..=j1 {
                let (x, y) = ((i as f32 + 0.5) * COL, (j as f32 + 0.5) * COL);
                let l1 = ((p[1][1] - p[2][1]) * (x - p[2][0]) + (p[2][0] - p[1][0]) * (y - p[2][1])) / d;
                let l2 = ((p[2][1] - p[0][1]) * (x - p[2][0]) + (p[0][0] - p[2][0]) * (y - p[2][1])) / d;
                if l1 < 0.0 || l2 < 0.0 || l1 + l2 > 1.0 { continue; }
                // высота плоскости в этой точке, а не весь размах треугольника
                let z = l1 * p[0][2] + l2 * p[1][2] + (1.0 - l1 - l2) * p[2][2];
                mark(&mut m, x, y, z, z);
            }
        }
    }
    let mut v: Vec<(i32, i32, f32, f32)> = m.into_iter().map(|(k, z)| (k.0, k.1, z.0, z.1)).collect();
    v.sort_by_key(|c| (c.0, c.1));
    v
}

/// детали свободной сборки из геометрии подходящих ID (ID строчными), по порядку ID
pub fn make_free_pieces(kit: &KitDef, geoms: &[(String, Geom)]) -> Vec<FreePiece> {
    let mut v: Vec<FreePiece> = geoms.iter().filter(|(id, _)| kit.wants(id)).filter_map(|(id, g)| {
        let sockets = sockets_in(g, kit.socket_inset);
        if sockets.is_empty() { return None; }
        let (lo, hi) = sockets.iter().fold((f32::MAX, f32::MIN), |a, s| (a.0.min(s.floor), a.1.max(s.floor)));
        // пол для схемы: только на высотах проёмов (полки и уступы скал не в счёт)
        let mut floor = vec![];
        let (i0, i1) = ((g.min[0] / FLOOR_CELL).floor() as i32, (g.max[0] / FLOOR_CELL).ceil() as i32);
        let (j0, j1) = ((g.min[1] / FLOOR_CELL).floor() as i32, (g.max[1] / FLOOR_CELL).ceil() as i32);
        for i in i0..j1.max(i1) {
            if i >= i1 { break; }
            for j in j0..j1 {
                let (x, y) = ((i as f32 + 0.5) * FLOOR_CELL, (j as f32 + 0.5) * FLOOR_CELL);
                if let Some(z) = walk_floor(g, x, y) { if z >= lo - 96.0 && z <= hi + 96.0 { floor.push((i, j, z)); } }
            }
        }
        Some(FreePiece { id: id.clone(), sockets, min: g.min, max: g.max, cols: [columns(g, 0), columns(g, 1), columns(g, 2), columns(g, 3)], floor, with: kit.with_of(id), weight: 1.0, parts: vec![], size: (0, 0), part_only: false })
    }).collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

/// поставленная деталь
#[derive(Clone, Debug)]
pub struct FPlace {
    pub piece: usize,
    pub q: usize,
    pub pos: V3,
    pub level: usize,
    /// к какому проёму какой детали пристыкована и каким своим проёмом
    pub parent: Option<(usize, usize)>,
    pub entry: Option<usize>,
    pub removed: bool,
}

/// открытый проём поставленной детали
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Open { pub at: usize, pub sock: usize, pub level: usize }

/// план свободной сборки
#[derive(Clone, Debug, Default)]
pub struct FreePlan {
    pub placed: Vec<FPlace>,
    /// выход наружу (дверь): деталь и проём
    pub exit: Option<(usize, usize)>,
    /// проёмы, закрытые заглушкой
    pub plugs: Vec<(usize, usize)>,
    /// заглушки-стены, снятые с игры (для проёмов из `plugs` подходящей ширины)
    pub plug_walls: HashMap<(usize, usize), (String, V3, usize)>,
    /// переходы между уровнями дверями: (деталь, проём) уровня k → (деталь, проём) уровня k+1
    pub links: Vec<((usize, usize), (usize, usize))>,
    pub levels: usize,
}

impl FreePlan {
    pub fn alive(&self) -> impl Iterator<Item = (usize, &FPlace)> + '_ { self.placed.iter().enumerate().filter(|(_, p)| !p.removed) }
}

/// проём поставленной детали в мире: сторона, точка, ширина, высота пола
pub fn world_socket(pieces: &[FreePiece], p: &FPlace, s: usize) -> Socket {
    let r = rot_socket(&pieces[p.piece].sockets[s], p.q);
    Socket { side: r.side, pos: [p.pos[0] + r.pos[0], p.pos[1] + r.pos[1]], width: r.width, floor: p.pos[2] + r.floor }
}

/// занятость мира столбцами: клетка → (высоты от и до, номер детали)
#[derive(Default)]
struct Occ { m: HashMap<(i32, i32), Vec<(f32, f32, usize)>> }

impl Occ {
    fn cells(pc: &FreePiece, q: usize, pos: V3) -> impl Iterator<Item = (i32, i32, f32, f32)> + '_ {
        let (ox, oy) = ((pos[0] / COL).round() as i32, (pos[1] / COL).round() as i32);
        pc.cols[q % 4].iter().map(move |c| (c.0 + ox, c.1 + oy, c.2 + pos[2], c.3 + pos[2]))
    }
    fn add(&mut self, pc: &FreePiece, q: usize, pos: V3, who: usize) {
        for (x, y, a, b) in Self::cells(pc, q, pos) { self.m.entry((x, y)).or_default().push((a, b, who)); }
    }
    fn remove(&mut self, pc: &FreePiece, q: usize, pos: V3, who: usize) {
        for (x, y, _, _) in Self::cells(pc, q, pos) { if let Some(v) = self.m.get_mut(&(x, y)) { v.retain(|e| e.2 != who); } }
    }
    /// сколько столбцов новой детали врезается в чужие; у родителя не считаются столбцы у плоскости стыка
    fn clashes(&self, pc: &FreePiece, q: usize, pos: V3, parent: Option<(usize, &Socket)>) -> usize {
        let mut n = 0;
        for (x, y, a, b) in Self::cells(pc, q, pos) {
            let Some(v) = self.m.get(&(x, y)) else { continue };
            for e in v {
                if e.1.min(b) - e.0.max(a) <= 24.0 { continue; }
                if let Some((who, s)) = parent {
                    if e.2 == who {
                        let (cx, cy) = ((x as f32 + 0.5) * COL, (y as f32 + 0.5) * COL);
                        let d = if s.side % 2 == 0 { (cy - s.pos[1]).abs() } else { (cx - s.pos[0]).abs() };
                        if d <= 40.0 { continue; }
                    }
                }
                // врезка в деталь другого этажа (снизу или сверху) заметна сильнее, чем неровность стыка
                n += if (e.0 - a).abs() >= STAIR_DROP { 4 } else { 1 };
                break;
            }
        }
        n
    }
}

/// сколько столбцов детали может заходить в соседей (неточность столбцов у стен); стиль с `seal` — почти нисколько:
/// детали, задевшие соседа углом, оставляют щели в пустоту
fn clash_tol(kit: &KitDef, n: usize) -> usize { if kit.seal { 2 } else { (n / 60).max(6) } }

fn snap(v: f32) -> f32 { (v / COL).round() * COL }

/// подходят ли ширины проёмов
fn widths_fit(a: f32, b: f32) -> bool { (a - b).abs() <= 0.3 * a.max(b) + 8.0 }

/// варианты постановки детали `pi` к открытому проёму `s` (в мире): поворот, точка, свой проём
fn fits_for(pieces: &[FreePiece], pi: usize, s: &Socket) -> Vec<(usize, V3, usize)> {
    let mut v = vec![];
    for (ti, t) in pieces[pi].sockets.iter().enumerate() {
        let q = (s.side + 2 + 4 - t.side) % 4;
        let r = rot_socket(t, q);
        if !widths_fit(s.width, r.width) { continue; }
        let pos = [snap(s.pos[0] - r.pos[0]), snap(s.pos[1] - r.pos[1]), snap(s.floor - r.floor)];
        v.push((q, pos, ti));
    }
    v
}

/// варианты постановки детали `pi` к проёму `sock` поставленной детали `at`: по снятым стыкам (если они есть
/// у набора), иначе по геометрии проёмов
fn fits_at(pieces: &[FreePiece], joints: &Joints, at: &FPlace, sock: usize, pi: usize) -> Vec<(usize, V3, usize)> {
    if joints.is_empty() { return fits_for(pieces, pi, &world_socket(pieces, at, sock)); }
    let Some(v) = joints.m.get(&(at.piece, sock)) else { return vec![] };
    v.iter().filter(|j| j.0 == pi).map(|&(_, sb, off, dq)| {
        let o = rot_cw(off, at.q);
        ((at.q + dq) % 4, [at.pos[0] + o[0], at.pos[1] + o[1], at.pos[2] + o[2]], sb)
    }).collect()
}

/// стыки деталей, снятые с настоящих ячеек: (деталь, проём) → (соседняя деталь, её проём, сдвиг соседа в системе
/// детали, поворот соседа относительно детали в четвертях). По ним детали встают ровно так, как их ставили
/// авторы игры, без щелей на стыках
#[derive(Clone, Debug, Default)]
pub struct Joints { pub m: HashMap<(usize, usize), Vec<(usize, usize, V3, usize)>>,
    /// стены-заглушки, снятые с ячеек игры: ширина проёма (по 32 ед.) → объект, сдвиг и поворот в системе проёма
    /// (как `plug` в стиле). Так авторы игры закрывали проёмы, к которым ничего не пристыковано
    pub walls: HashMap<i32, (String, V3, usize)>,
    /// проверенные заглушки (стиль с `seal`): (деталь, проём) → снятая стена, которая закрывает его без щели,
    /// или None — `plug` стиля. Нет ключа — по ширине из `walls`
    pub walls_at: HashMap<(usize, usize), Option<(String, V3, usize)>>,
    /// проёмы, которые ни одна заглушка не закрывает без щели: сборки, где их приходится закрывать, хуже
    pub unsealed: std::collections::HashSet<(usize, usize)>,
    /// проёмы шире тех, что рама с дверью (plug стиля) закрывает без щели (широкий конец галереи): в них дверь
    /// выхода не ставится
    pub gate_wide: std::collections::HashSet<(usize, usize)> }

impl Joints {
    pub fn is_empty(&self) -> bool { self.m.is_empty() }
    pub fn count(&self) -> usize { self.m.values().map(|v| v.len()).sum() }
}

/// снять стыки: в каждой ячейке — детали набора (номер детали, точка, поворот в четвертях); пары деталей,
/// у которых проёмы смотрят друг на друга и совпадают, дают стык. Из одинаковых стыков с разными сдвигами
/// (неточность расстановки) берётся самый частый
pub fn learn_joints(pieces: &[FreePiece], cells: &[Vec<(usize, V3, usize)>]) -> Joints {
    let mut seen: HashMap<(usize, usize, usize, usize, usize), HashMap<[i32; 3], usize>> = HashMap::new();
    for c in cells {
        for (i, a) in c.iter().enumerate() {
            for b in c.iter().skip(i + 1) {
                let (pa, pb) = (&pieces[a.0], &pieces[b.0]);
                // габариты рядом (с запасом)
                let near = |p: &FreePiece, pos: V3, q: usize| { let (c0, c1) = (rot_cw(p.min, q), rot_cw(p.max, q)); ([pos[0] + c0[0].min(c1[0]), pos[1] + c0[1].min(c1[1])], [pos[0] + c0[0].max(c1[0]), pos[1] + c0[1].max(c1[1])]) };
                let (la, ha) = near(pa, a.1, a.2);
                let (lb, hb) = near(pb, b.1, b.2);
                if la[0] > hb[0] + 64.0 || lb[0] > ha[0] + 64.0 || la[1] > hb[1] + 64.0 || lb[1] > ha[1] + 64.0 { continue; }
                let fa = FPlace { piece: a.0, q: a.2, pos: a.1, level: 0, parent: None, entry: None, removed: false };
                let fb = FPlace { piece: b.0, q: b.2, pos: b.1, level: 0, parent: None, entry: None, removed: false };
                for sa in 0..pa.sockets.len() {
                    let wa = world_socket(pieces, &fa, sa);
                    for sb in 0..pb.sockets.len() {
                        let wb = world_socket(pieces, &fb, sb);
                        if wb.side != (wa.side + 2) % 4 { continue; }
                        let (dn, dt) = if wa.side % 2 == 0 { ((wa.pos[1] - wb.pos[1]).abs(), (wa.pos[0] - wb.pos[0]).abs()) } else { ((wa.pos[0] - wb.pos[0]).abs(), (wa.pos[1] - wb.pos[1]).abs()) };
                        if dn > 48.0 || dt > 40.0 || (wa.floor - wb.floor).abs() > 32.0 || !widths_fit(wa.width, wb.width) { continue; }
                        let rel = |x: &(usize, V3, usize), y: &(usize, V3, usize)| -> ([i32; 3], usize) {
                            let d = rot_cw([y.1[0] - x.1[0], y.1[1] - x.1[1], y.1[2] - x.1[2]], (4 - x.2) % 4);
                            ([d[0].round() as i32, d[1].round() as i32, d[2].round() as i32], (y.2 + 4 - x.2) % 4)
                        };
                        let (o, dq) = rel(a, b);
                        *seen.entry((a.0, sa, b.0, sb, dq)).or_default().entry(o).or_default() += 1;
                        let (o, dq) = rel(b, a);
                        *seen.entry((b.0, sb, a.0, sa, dq)).or_default().entry(o).or_default() += 1;
                    }
                }
            }
        }
    }
    let mut j = Joints::default();
    let mut keys: Vec<_> = seen.keys().copied().collect();
    keys.sort();
    for k in keys {
        let offs = &seen[&k];
        let Some((o, _)) = offs.iter().max_by_key(|(o, n)| (**n, std::cmp::Reverse(**o))) else { continue };
        j.m.entry((k.0, k.1)).or_default().push((k.2, k.3, [o[0] as f32, o[1] as f32, o[2] as f32], k.4));
    }
    j
}

/// стыки с ячеек игры, а проёмы, которые в игре ни разу ни с чем не стыковались и лежат на другой высоте, чем
/// стыкованные (верх стен, уступы), убираются из деталей: это не проходы
pub fn learn_free(kit: &KitDef, pieces: &mut [FreePiece], cells: &[Vec<SeenRef>]) -> Joints {
    let jc = joint_cells(kit, pieces, cells);
    let j = learn_joints(pieces, &jc);
    if j.is_empty() { return j; }
    let mut changed = false;
    for (i, p) in pieces.iter_mut().enumerate() {
        let learned: Vec<f32> = (0..p.sockets.len()).filter(|s| j.m.contains_key(&(i, *s))).map(|s| p.sockets[s].floor).collect();
        if learned.is_empty() { continue; }
        let keep: Vec<bool> = (0..p.sockets.len()).map(|s| j.m.contains_key(&(i, s)) || learned.iter().any(|f| (p.sockets[s].floor - f).abs() < STAIR_DROP)).collect();
        if keep.iter().all(|k| *k) { continue; }
        let mut k = keep.iter();
        p.sockets.retain(|_| *k.next().unwrap_or(&true));
        changed = true;
    }
    let mut j = if changed { learn_joints(pieces, &jc) } else { j };
    j.walls = learn_walls(kit, pieces, cells);
    j
}

/// ключ ширины проёма для стен-заглушек
pub fn wall_key(w: f32) -> i32 { (w / 32.0).round() as i32 }

/// стены-заглушки: в ячейках игры у проёма детали набора, к которому не пристыкована другая деталь, стоит статика
/// не из набора (не дверь и не рама) — у самой точки проёма, повёрнутая на четверти. Самая частая для каждой
/// ширины проёма, если она закрывает заметную долю таких проёмов
pub fn learn_walls(kit: &KitDef, pieces: &[FreePiece], cells: &[Vec<SeenRef>]) -> HashMap<i32, (String, V3, usize)> {
    let ix: HashMap<&str, usize> = pieces.iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect();
    let quarter = |r: &SeenRef| -> Option<usize> {
        let qf = r.rot[2] / std::f32::consts::FRAC_PI_2;
        if (qf - qf.round()).abs() > 0.02 || r.rot[0].abs() > 0.02 || r.rot[1].abs() > 0.02 || (r.sc - 1.0).abs() > 0.01 { return None; }
        Some((qf.round() as i32).rem_euclid(4) as usize)
    };
    if kit.walls.is_empty() { return HashMap::new(); }
    let not_wall = |id: &str| !kit.walls.iter().any(|p| pat_match(p, id));
    let mut seen: HashMap<(i32, String, [i32; 3], usize), usize> = HashMap::new();
    let mut open_n: HashMap<i32, usize> = HashMap::new();
    for c in cells {
        let placed: Vec<FPlace> = c.iter().filter_map(|r| {
            let i = match ix.get(r.id.as_str()) { Some(i) => *i, None => *ix.get(kit.share_id(&r.id)?.as_str())? };
            Some(FPlace { piece: i, q: quarter(r)?, pos: r.pos, level: 0, parent: None, entry: None, removed: false })
        }).collect();
        if placed.is_empty() { continue; }
        let socks: Vec<Socket> = placed.iter().flat_map(|p| (0..pieces[p.piece].sockets.len()).map(move |s| world_socket(pieces, p, s))).collect();
        for (k, wa) in socks.iter().enumerate() {
            let joined = socks.iter().enumerate().any(|(m, wb)| {
                if m == k || wb.side != (wa.side + 2) % 4 { return false; }
                let (dn, dt) = if wa.side % 2 == 0 { ((wa.pos[1] - wb.pos[1]).abs(), (wa.pos[0] - wb.pos[0]).abs()) } else { ((wa.pos[0] - wb.pos[0]).abs(), (wa.pos[1] - wb.pos[1]).abs()) };
                dn <= 48.0 && dt <= 40.0 && (wa.floor - wb.floor).abs() <= 32.0
            });
            if joined { continue; }
            let wk = wall_key(wa.width);
            *open_n.entry(wk).or_default() += 1;
            let base = [wa.pos[0], wa.pos[1], wa.floor + kit.gate_z];
            let mut got: Vec<(String, [i32; 3], usize)> = vec![];
            for r in c {
                if r.tag != *b"STAT" || not_wall(&r.id) { continue; }
                let Some(rq) = quarter(r) else { continue };
                let d = rot_cw([r.pos[0] - base[0], r.pos[1] - base[1], r.pos[2] - base[2]], (4 - wa.side) % 4);
                if d[0].abs() > 0.6 * wa.width.max(64.0) || d[1].abs() > 96.0 || d[2].abs() > 160.0 { continue; }
                let key = (r.id.clone(), [(d[0] / 8.0).round() as i32 * 8, (d[1] / 8.0).round() as i32 * 8, (d[2] / 8.0).round() as i32 * 8], (rq + 4 - wa.side) % 4);
                if !got.contains(&key) { got.push(key); }
            }
            for (id, o, q) in got { *seen.entry((wk, id, o, q)).or_default() += 1; }
        }
    }
    if std::env::var("MFRCS_WALL_DBG").is_ok() {
        let mut v: Vec<_> = seen.iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(*x.1));
        eprintln!("[{}] open {:?}", kit.key, open_n);
        for x in v.iter().take(15) { eprintln!("  {:?} {}", x.0, x.1); }
    }
    let mut best: HashMap<i32, ((String, V3, usize), usize)> = HashMap::new();
    let mut keys: Vec<_> = seen.iter().collect();
    keys.sort_by(|a, b| a.0.cmp(b.0));
    for ((wk, id, o, q), n) in keys {
        if *n < 2 { continue; }
        let e = best.entry(*wk).or_insert(((String::new(), [0.0; 3], 0), 0));
        if *n > e.1 { *e = ((id.clone(), [o[0] as f32, o[1] as f32, o[2] as f32], *q), *n); }
    }
    best.into_iter().map(|(k, v)| (k, v.0)).collect()
}

/// детали набора в настоящих ячейках (свои и родственные по `decor_share`), только повёрнутые на четверти
pub fn joint_cells(kit: &KitDef, pieces: &[FreePiece], cells: &[Vec<SeenRef>]) -> Vec<Vec<(usize, V3, usize)>> {
    let ix: HashMap<&str, usize> = pieces.iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect();
    cells.iter().map(|c| c.iter().filter_map(|r| {
        let i = match ix.get(r.id.as_str()) { Some(i) => *i, None => *ix.get(kit.share_id(&r.id)?.as_str())? };
        let qf = r.rot[2] / std::f32::consts::FRAC_PI_2;
        if (qf - qf.round()).abs() > 0.02 || r.rot[0].abs() > 0.02 || r.rot[1].abs() > 0.02 || (r.sc - 1.0).abs() > 0.01 { return None; }
        Some((i, r.pos, (qf.round() as i32).rem_euclid(4) as usize))
    }).collect()).filter(|v: &Vec<_>| v.len() >= 2).collect()
}

/// параметры свободной сборки
#[derive(Clone, Debug)]
pub struct FreeParams { pub count: usize, pub levels: usize, pub branch: f32, pub dead_ends: f32, pub seed: u64,
    /// деталей на каждом уровне (пусто — `count` поровну)
    pub per_level: Vec<usize>,
    /// одна комната: зал стиля (`rooms` в стиле, иначе детали с самым большим полом), остальные проёмы закрыты
    pub room: bool,
    /// залы из плиток: размер зала-комнаты (ш, д) и сторона залов подземелья от и до; 0 — любые
    pub room_size: [usize; 4] }

/// стык: (деталь, проём) → (соседняя деталь, её проём, сдвиг, поворот)
type Joint = ((usize, usize), (usize, usize, V3, usize));

/// составная деталь номер `k` из плиток (номер детали, сдвиг, поворот) с проёмами `mouths` (плитка, сдвиг, поворот, её
/// проём) и её стыки в обе стороны: они берутся у плиток, соседи — только те, что допускает `with`
fn compose(pieces: &[FreePiece], joints: &Joints, tiles: &[(usize, V3, usize)], mouths: &[(usize, V3, usize, usize)], k: usize, with: &dyn Fn(usize) -> bool) -> (FreePiece, Vec<Joint>) {
    let mut sockets = vec![];
    let mut my_j: Vec<Joint> = vec![];
    for &(ti, pos, q, si) in mouths {
        let r = rot_socket(&pieces[ti].sockets[si], q);
        let cs = sockets.len();
        sockets.push(Socket { side: r.side, pos: [r.pos[0] + pos[0], r.pos[1] + pos[1]], width: r.width, floor: r.floor + pos[2] });
        for &(nb, nbs, off, dq) in joints.m.get(&(ti, si)).into_iter().flatten().filter(|x| with(x.0)) {
            let o = rot_cw(off, q);
            my_j.push(((k, cs), (nb, nbs, [o[0] + pos[0], o[1] + pos[1], o[2] + pos[2]], (q + dq) % 4)));
            // обратный стык: где встаёт зал, если плитка стоит у соседа в `off2` с поворотом `dq2`
            for &(t2, ts2, off2, dq2) in joints.m.get(&(nb, nbs)).into_iter().flatten() {
                if t2 != ti || ts2 != si { continue; }
                let cq = (dq2 + 4 - q) % 4;
                let p0 = rot_cw(pos, cq);
                my_j.push(((nb, nbs), (k, cs, [off2[0] - p0[0], off2[1] - p0[1], off2[2] - p0[2]], cq)));
            }
        }
    }
    // габарит, столбцы и пол — из плиток
    let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut cols: [Vec<(i32, i32, f32, f32)>; 4] = Default::default();
    let mut floor = vec![];
    for &(ti, pos, q) in tiles {
        let pc = &pieces[ti];
        let (a, b) = (rot_cw(pc.min, q), rot_cw(pc.max, q));
        for kk in 0..3 { mn[kk] = mn[kk].min(a[kk].min(b[kk]) + pos[kk]); mx[kk] = mx[kk].max(a[kk].max(b[kk]) + pos[kk]); }
        for (cq, c) in cols.iter_mut().enumerate() {
            let pp = rot_cw(pos, cq);
            let (ox, oy) = ((pp[0] / COL).round() as i32, (pp[1] / COL).round() as i32);
            c.extend(pc.cols[(q + cq) % 4].iter().map(|x| (x.0 + ox, x.1 + oy, x.2 + pp[2], x.3 + pp[2])));
        }
        for f in &pc.floor {
            let c = rot_cw([(f.0 as f32 + 0.5) * FLOOR_CELL, (f.1 as f32 + 0.5) * FLOOR_CELL, f.2], q);
            floor.push((((c[0] + pos[0]) / FLOOR_CELL).floor() as i32, ((c[1] + pos[1]) / FLOOR_CELL).floor() as i32, c[2] + pos[2]));
        }
    }
    for c in cols.iter_mut() { c.sort_by_key(|x| (x.0, x.1)); }
    let parts = tiles.iter().map(|&(i, pos, q)| (pieces[i].id.clone(), pos, q)).collect();
    (FreePiece { id: String::new(), sockets, min: mn, max: mx, cols, floor, with: vec![], weight: 2.0, parts, size: (0, 0), part_only: false }, my_j)
}

/// залы из плиток (`tiles` стиля): составные детали W×H (сторона 3–5 вдоль дверей, 2–5 поперёк) с дверью посередине
/// южного края, с ней и северной, с ней и восточной. Плитки встают по стыкам из игры (шаг набора), стыки дверей
/// зала берутся у плиток с дверью. Сами плитки после этого в сборку по одной не идут
pub fn add_tile_rooms(kit: &KitDef, pieces: &mut Vec<FreePiece>, joints: &mut Joints) {
    let Some(ts) = kit.tiles.clone() else { return };
    let ix = |id: &str, pieces: &[FreePiece]| pieces.iter().position(|p| p.id == id);
    for p in pieces.iter_mut() { if [&ts.corner, &ts.side, &ts.door, &ts.center].iter().any(|l| l.contains(&p.id)) { p.part_only = true; } }
    // открытые стороны плитки при повороте q (0 — север, 1 — восток, 2 — юг, 3 — запад)
    let sides = |pc: &FreePiece, q: usize| { let mut v = [false; 4]; for s in &pc.sockets { v[rot_socket(s, q).side] = true; } v };
    // проём двери у плитки с дверью: стыкуется с деталью не из плиток
    let tile_ids: Vec<&String> = ts.corner.iter().chain(&ts.side).chain(&ts.door).chain(&ts.center).collect();
    // проём двери — тот, у которого больше всего стыков с деталями не из плиток (у краёв плиток бывают
    // случайные совпадения с коридорами)
    let door_sock = |pieces: &[FreePiece], i: usize| (0..pieces[i].sockets.len())
        .map(|s| (s, joints.m.get(&(i, s)).map_or(0, |v| v.iter().filter(|x| !tile_ids.contains(&&pieces[x.0].id)).count())))
        .filter(|x| x.1 > 0).max_by_key(|x| (x.1, std::cmp::Reverse(x.0))).map(|x| x.0);
    let pick = |pieces: &[FreePiece], list: &[String], open: [bool; 4], out: Option<usize>, k: usize| -> Option<(usize, usize)> {
        let found: Vec<(usize, usize)> = list.iter().filter_map(|id| {
            let i = ix(id, pieces)?;
            let ds = if out.is_some() { Some(door_sock(pieces, i)?) } else { None };
            (0..4).find(|&q| sides(&pieces[i], q) == open && ds.is_none_or(|s| Some(rot_socket(&pieces[i].sockets[s], q).side) == out)).map(|q| (i, q))
        }).collect();
        if found.is_empty() { None } else { Some(found[k % found.len()]) }
    };
    const D: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];
    let st = ts.step;
    let base = pieces.len();
    let mut added: Vec<FreePiece> = vec![];
    let mut new_j: Vec<Joint> = vec![];
    for w in 3..=6usize {
        for h in 2..=6usize {
            for v in 0..3 {
                if v == 2 && h < 3 { continue; }
                let sides_v: Vec<usize> = match v { 0 => vec![2], 1 => vec![2, 0], _ => vec![2, 1] };
                let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < w as i32 && y < h as i32;
                let mut covered: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
                let mut parts = vec![];
                let mut tiles: Vec<(usize, V3, usize)> = vec![];
                let mut door_tiles: Vec<(usize, V3, usize, usize)> = vec![];
                let mut ok = true;
                // сначала двери: плитка с дверью (бывает в несколько клеток вдоль края) — ближе к середине края,
                // не на углу
                for &side in &sides_v {
                    let edge: Vec<(i32, i32)> = match side {
                        0 => (1..w as i32 - 1).map(|i| (i, h as i32 - 1)).collect(),
                        1 => (1..h as i32 - 1).map(|j| (w as i32 - 1, j)).collect(),
                        2 => (1..w as i32 - 1).map(|i| (i, 0)).collect(),
                        _ => (1..h as i32 - 1).map(|j| (0, j)).collect(),
                    };
                    let mid = (edge.len() as f32 - 1.0) / 2.0;
                    let mut best: Option<(f32, usize, (i32, i32), usize, Vec<(i32, i32)>)> = None;
                    for (n, id) in ts.door.iter().enumerate() {
                        let Some(ti) = ix(id, pieces) else { continue };
                        let Some(dsk) = door_sock(pieces, ti) else { continue };
                        let pc = &pieces[ti];
                        let (sx, sy) = (((pc.max[0] - pc.min[0]) / st).round().max(1.0) as i32, ((pc.max[1] - pc.min[1]) / st).round().max(1.0) as i32);
                        let (ax, ay) = (((pc.min[0] + st / 2.0) / st).round() as i32, ((pc.min[1] + st / 2.0) / st).round() as i32);
                        for q in 0..4 {
                            if rot_socket(&pc.sockets[dsk], q).side != side { continue; }
                            for (e, &(ci, cj)) in edge.iter().enumerate() {
                                let cells: Vec<(i32, i32)> = (ax..ax + sx).flat_map(|a| (ay..ay + sy).map(move |b| (a, b))).map(|(a, b)| { let r = rot_cw([a as f32, b as f32, 0.0], q); (ci + r[0].round() as i32, cj + r[1].round() as i32) }).collect();
                                if !cells.iter().all(|c| edge.contains(c) && !covered.contains(c)) { continue; }
                                let score = (e as f32 + (cells.len() as f32 - 1.0) / 2.0 - mid).abs() + n as f32 * 0.01;
                                if best.as_ref().is_none_or(|b| score < b.0) { best = Some((score, ti, (ci, cj), q, cells)); }
                            }
                        }
                    }
                    let Some((_, ti, (ci, cj), q, cells)) = best else { ok = false; break };
                    covered.extend(cells);
                    let pos = [ci as f32 * st, cj as f32 * st, 0.0];
                    parts.push((pieces[ti].id.clone(), pos, q));
                    door_tiles.push((ti, pos, q, side));
                }
                if !ok { continue; }
                for j in 0..h as i32 {
                    for i in 0..w as i32 {
                        if covered.contains(&(i, j)) { continue; }
                        let mut open = [false; 4];
                        for (d, (dx, dy)) in D.iter().enumerate() { open[d] = inside(i + dx, j + dy); }
                        let n = open.iter().filter(|o| **o).count();
                        let list = if n == 2 { &ts.corner } else if n == 3 { &ts.side } else { &ts.center };
                        let Some((ti, q)) = pick(pieces, list, open, None, (i * 7 + j * 3) as usize) else { ok = false; break };
                        let pos = [i as f32 * st, j as f32 * st, 0.0];
                        parts.push((pieces[ti].id.clone(), pos, q));
                        tiles.push((ti, pos, q));
                    }
                    if !ok { break; }
                }
                if !ok { continue; }
                tiles.extend(door_tiles.iter().map(|d| (d.0, d.1, d.2)));
                // проёмы зала — наружные проёмы плиток с дверью; стыки — от этих плиток
                let mouths: Vec<(usize, V3, usize, usize)> = door_tiles.iter().flat_map(|&(ti, pos, q, side)| {
                    let ds = door_sock(pieces, ti).filter(|&si| rot_socket(&pieces[ti].sockets[si], q).side == side);
                    ds.map(|si| (ti, pos, q, si))
                }).collect();
                if mouths.len() != sides_v.len() { continue; }
                let (mut pc, my_j) = compose(pieces, joints, &tiles, &mouths, base + added.len(), &|_| true);
                new_j.extend(my_j);
                pc.id = format!("tiles_{w}x{h}_{v}");
                pc.parts = parts;
                pc.size = (w, h);
                added.push(pc);
            }
        }
    }
    pieces.extend(added);
    for (key, val) in new_j { joints.m.entry(key).or_default().push(val); }
}

/// камеры (`chambers` стиля): залы, сложенные в пещерах игры из угловых, стенных и средних плиток, снимаются целиком —
/// каждая становится составной деталью, проёмы которой — входы, где в игре стыкуется обычный ход. Камера годится, если
/// закрыта со всех сторон. По умолчанию такие детали выключены (`part_only`): их включает тема (`theme_chambers`)
pub fn add_chambers(kit: &KitDef, pieces: &mut Vec<FreePiece>, joints: &mut Joints, cells: &[Vec<SeenRef>]) {
    if kit.chambers.is_empty() { return; }
    let tile: Vec<bool> = pieces.iter().map(|p| p.parts.is_empty() && kit.chambers.iter().any(|x| pat_match(x, &p.id))).collect();
    let mut seen = std::collections::HashSet::new();
    let mut found: Vec<Vec<(usize, V3, usize)>> = vec![];
    for c in joint_cells(kit, pieces, cells) {
        let rm: Vec<(usize, V3, usize)> = c.into_iter().filter(|t| tile[t.0]).collect();
        let bx: Vec<(V3, V3)> = rm.iter().map(|&(i, pos, q)| {
            let (a, b) = (rot_cw(pieces[i].min, q), rot_cw(pieces[i].max, q));
            (std::array::from_fn(|k| a[k].min(b[k]) + pos[k]), std::array::from_fn(|k| a[k].max(b[k]) + pos[k]))
        }).collect();
        let next = |u: usize, v: usize| {
            let ov: V3 = std::array::from_fn(|k| bx[u].1[k].min(bx[v].1[k]) - bx[u].0[k].max(bx[v].0[k]));
            ov[2] > 32.0 && ov[0].min(ov[1]) > -8.0 && ov[0].max(ov[1]) > 96.0
        };
        let mut done = vec![false; rm.len()];
        for first in 0..rm.len() {
            if done[first] { continue; }
            done[first] = true;
            let mut g = vec![first];
            let mut at = 0;
            while at < g.len() {
                let u = g[at];
                at += 1;
                for v in 0..rm.len() { if !done[v] && next(u, v) { done[v] = true; g.push(v); } }
            }
            // огромные залы в сборку не помещаются
            if !(2..=24).contains(&g.len()) { continue; }
            // одна и та же камера в разных ячейках и поворотах — один раз
            let form = (0..4).map(|q| {
                let mut v: Vec<(usize, [i32; 3], usize)> = g.iter().map(|&n| { let p = rot_cw(rm[n].1, q); (rm[n].0, p.map(|x| x.round() as i32), (rm[n].2 + q) % 4) }).collect();
                v.sort();
                let o = v[0].1;
                for x in v.iter_mut() { for k in 0..3 { x.1[k] -= o[k]; } }
                v.dedup();
                v
            }).min().unwrap_or_default();
            if form.len() >= 2 && seen.insert(form.clone()) { found.push(form.into_iter().map(|(i, p, q)| (i, p.map(|x| x as f32), q)).collect()); }
        }
    }
    let base = pieces.len();
    let mut added = vec![];
    let mut new_j = vec![];
    let hall = |nb: usize| !tile.get(nb).copied().unwrap_or(false) && pieces[nb].parts.is_empty();
    'found: for tiles in found {
        let bx: Vec<(V3, V3)> = tiles.iter().map(|&(i, pos, q)| {
            let (a, b) = (rot_cw(pieces[i].min, q), rot_cw(pieces[i].max, q));
            (std::array::from_fn(|k| a[k].min(b[k]) + pos[k]), std::array::from_fn(|k| a[k].max(b[k]) + pos[k]))
        }).collect();
        let mut mouths = vec![];
        for (n, &(ti, pos, q)) in tiles.iter().enumerate() {
            for (si, s) in pieces[ti].sockets.iter().enumerate() {
                let r = rot_socket(s, q);
                let (dx, dy) = (DIRS[r.side].0 as f32, DIRS[r.side].1 as f32);
                // за проёмом стоит другая плитка камеры — это её середина, а не вход
                let inner = [-0.3f32, 0.0, 0.3].iter().filter(|t| {
                    let (x, y, z) = (pos[0] + r.pos[0] + dx * 40.0 + dy * *t * r.width, pos[1] + r.pos[1] + dy * 40.0 + dx * *t * r.width, pos[2] + r.floor + 60.0);
                    bx.iter().enumerate().any(|(m, b)| m != n && x > b.0[0] && x < b.1[0] && y > b.0[1] && y < b.1[1] && z > b.0[2] && z < b.1[2])
                }).count();
                if inner >= 2 { continue; }
                // открытый край, к которому в игре обычный ход не пристыковывают, — дыра
                if !joints.m.get(&(ti, si)).is_some_and(|v| v.iter().any(|x| hall(x.0))) { continue 'found; }
                mouths.push((ti, pos, q, si));
            }
        }
        if mouths.is_empty() { continue; }
        let k = base + added.len();
        let (mut pc, j) = compose(pieces, joints, &tiles, &mouths, k, &hall);
        pc.id = format!("chamber_{}_{}", added.len(), tiles.len());
        pc.part_only = true;
        added.push(pc);
        new_j.extend(j);
    }
    pieces.extend(added);
    for (key, val) in new_j { joints.m.entry(key).or_default().push(val); }
}

/// детали для темы: просторные залы чаще (`theme_halls`), камеры включены (`theme_chambers` — их доля среди выбираемых).
/// None — годятся как есть
pub fn themed_pieces(kit: &KitDef, theme: usize, pieces: &[FreePiece]) -> Option<Vec<FreePiece>> {
    let (halls, share) = (kit.halls_of(theme), kit.chambers_of(theme));
    if halls == 1.0 && share <= 0.0 { return None; }
    let mut v = pieces.to_vec();
    if halls != 1.0 { for p in v.iter_mut().filter(|p| p.floor.len() >= 260) { p.weight *= halls; } }
    if share > 0.0 {
        // тупиковые камеры — среди тупиков, проходные — среди ходов
        for one in [true, false] {
            let all: f32 = v.iter().filter(|p| !p.part_only && (p.sockets.len() == 1) == one).map(|p| p.weight).sum();
            let mine = |p: &FreePiece| p.chamber() && (p.sockets.len() == 1) == one;
            let n = v.iter().filter(|p| mine(p)).count().max(1) as f32;
            for p in v.iter_mut().filter(|p| mine(p)) { p.part_only = false; p.weight = all * share / n; }
        }
    }
    Some(v)
}

/// детали-комнаты стиля: по `rooms` из стиля, иначе четверть деталей с самым большим полом
pub fn room_pieces(pieces: &[FreePiece], kit: &KitDef, ok: &dyn Fn(usize) -> bool) -> Vec<usize> {
    let named: Vec<usize> = (0..pieces.len()).filter(|&i| ok(i) && kit.rooms.iter().any(|p| pat_match(p, &pieces[i].id))).collect();
    if !named.is_empty() { return named; }
    let mut v: Vec<usize> = (0..pieces.len()).filter(|&i| ok(i) && !pieces[i].is_stair() && pieces[i].sockets.len() >= 2).collect();
    v.sort_by_key(|&i| std::cmp::Reverse(pieces[i].floor.len()));
    v.truncate((v.len() / 4).max(1));
    v
}

/// сборка; Err — с этим набором не собрать (код ошибки для окна)
pub fn free_generate(p: &FreeParams, pieces: &[FreePiece], joints: &Joints, kit: &KitDef) -> Result<FreePlan, String> {
    if pieces.is_empty() { return Err("none".into()); }
    // со снятыми стыками в дело идут только детали, у которых все проёмы встречались в игре: у остальных проём
    // мог быть закрыт чем-то, чего в наборе нет, и осталась бы дыра
    let rs = p.room_size;
    let size_ok = |i: usize| { let s = pieces[i].size; s.0 == 0 || rs[3] == 0 || (rs[2]..=rs[3]).contains(&s.0.max(s.1)) };
    let usable = |i: usize| !pieces[i].part_only && size_ok(i) && (joints.is_empty() || (0..pieces[i].sockets.len()).all(|s| joints.m.contains_key(&(i, s))));
    let stairs: Vec<usize> = (0..pieces.len()).filter(|&i| usable(i) && pieces[i].is_stair()).collect();
    // многоярусный сам по себе стиль: пандусы — обычные детали своего уровня
    let flat: Vec<usize> = (0..pieces.len()).filter(|&i| usable(i) && (kit.one_level || kit.slopes || !pieces[i].is_stair()) && pieces[i].sockets.len() >= 2).collect();
    let caps: Vec<usize> = (0..pieces.len()).filter(|&i| usable(i) && !pieces[i].is_stair() && pieces[i].sockets.len() == 1).collect();
    if flat.is_empty() { return Err("shape".into()); }
    let levels = p.levels.clamp(1, 10);
    // без лестниц уровни соединяются дверями (если в стиле есть дверь), иначе — один уровень
    let door_levels = stairs.is_empty() && levels > 1;
    if door_levels && kit.door.is_none() { return Err("stairs".into()); }
    let starts: Vec<usize> = { let s: Vec<usize> = (0..pieces.len()).filter(|&i| usable(i) && kit.start.iter().any(|pt| pat_match(pt, &pieces[i].id))).collect(); if !s.is_empty() { s } else {
        // без списка начал: деталь, у которой есть проём под раму выхода
        let f: Vec<usize> = flat.iter().copied().filter(|&i| (0..pieces[i].sockets.len()).any(|k| !joints.gate_wide.contains(&(i, k)))).collect();
        if f.is_empty() { flat.clone() } else { f }
    } };
    let count = p.count.max(3);
    if p.room {
        // комната: у стилей с входом (пещеры) — вход и зал за ним, иначе сам зал с дверью; прочие проёмы закрываются
        // отдельные комнаты со своей дверью (хижина Редорана) годятся и без снятых стыков
        let fixed_ok = |i: usize| usable(i) || kit.fixed_of(&pieces[i].id).is_some();
        // зал из плиток: заказанного размера (или ближайший), с одной дверью
        let tiled: Vec<usize> = (0..pieces.len()).filter(|&i| pieces[i].size.0 > 0 && pieces[i].sockets.len() == 1 && !pieces[i].part_only).collect();
        let rooms = if !tiled.is_empty() && rs[0] > 0 {
            let d = |i: usize| { let s = pieces[i].size; (s.0.abs_diff(rs[0]) + s.1.abs_diff(rs[1])).min(s.0.abs_diff(rs[1]) + s.1.abs_diff(rs[0])) };
            let best = tiled.iter().map(|&i| d(i)).min().unwrap_or(0);
            tiled.into_iter().filter(|&i| d(i) == best).collect()
        } else { room_pieces(pieces, kit, &fixed_ok) };
        if rooms.is_empty() { return Err("shape".into()); }
        let mut rng = Rng::new(p.seed);
        let mut last = String::from("shape");
        // у стилей с входом зал обычно не стыкуется со входом прямо: между ними до двух переходов
        let (st, fl, n) = if kit.start.is_empty() { (rooms.clone(), rooms.clone(), 1) } else {
            let mut fl = rooms.clone();
            fl.extend(flat.iter().copied().filter(|i| !rooms.contains(i)));
            (starts.clone(), fl, 4)
        };
        let rp = FreeParams { count: n, levels: 1, branch: 0.0, dead_ends: 0.0, seed: p.seed, per_level: vec![], room: true, room_size: p.room_size };
        let has_room = |plan: &FreePlan| plan.placed.iter().any(|x| !x.removed && rooms.contains(&x.piece));
        for _attempt in 0..200 {
            match try_build(&rp, pieces, joints, kit, &[], &fl, &caps, &st, n, 1, false, &mut rng) {
                Ok(plan) if plan.placed.iter().filter(|x| !x.removed).count() >= n.min(2) && has_room(&plan) => return Ok(with_walls(plan, pieces, joints)),
                Ok(_) => last = "shape".into(),
                Err(e) => last = e,
            }
        }
        return Err(last);
    }
    let mut rng = Rng::new(p.seed);
    let mut last = String::from("shape");
    // уровни с одной лестницей в наборе собираются не с первого раза: попыток больше
    let tries = if levels > 1 { 160 } else { 80 };
    // из нескольких удачных сборок — та, где меньше всего заглушек (заглушка — проём, закрытый рамой, а не стена)
    let mut best: Option<FreePlan> = None;
    let mut good = 0;
    // тема с камерами: сборка без единой камеры — только если иначе не вышло
    let want = flat.iter().chain(&caps).any(|&i| pieces[i].chamber());
    for _attempt in 0..tries {
        match try_build(p, pieces, joints, kit, &stairs, &flat, &caps, &starts, count, levels, door_levels, &mut rng) {
            Ok(plan) => {
                good += 1;
                // заглушка на проёме, который без щели не закрыть, — как десять обычных
                let score = |pl: &FreePlan| pl.plugs.len() + 10 * pl.plugs.iter().filter(|&&(a, s)| joints.unsealed.contains(&(pl.placed[a].piece, s))).count() + if want && !pl.alive().any(|(_, x)| pieces[x.piece].chamber()) { 1000 } else { 0 };
                if best.as_ref().is_none_or(|b| score(&plan) < score(b)) { best = Some(plan); }
                if best.as_ref().is_some_and(|b| score(b) == 0) || good >= 24 { break; }
            }
            Err(e) => last = e,
        }
    }
    best.map(|b| with_walls(b, pieces, joints)).ok_or(last)
}

/// стиль с `seal`: новая деталь не должна вставать проёмом к проёму чужой детали иначе, чем по стыку из игры, —
/// случайно сошедшиеся проёмы со сдвигом оставляют щель (обе стороны закрываются рамами, которые не сходятся)
fn bad_facing(kit: &KitDef, plan: &FreePlan, pieces: &[FreePiece], joints: &Joints, pi: usize, q: usize, pos: V3, parent: usize) -> bool {
    if !kit.seal { return false; }
    let me = FPlace { piece: pi, q, pos, level: 0, parent: None, entry: None, removed: false };
    for (bi, b) in plan.alive() {
        if bi == parent { continue; }
        for sb in 0..pieces[b.piece].sockets.len() {
            let wb = world_socket(pieces, b, sb);
            for sa in 0..pieces[pi].sockets.len() {
                let wa = world_socket(pieces, &me, sa);
                if wb.side != (wa.side + 2) % 4 { continue; }
                let (dn, dt) = if wa.side % 2 == 0 { ((wa.pos[1] - wb.pos[1]).abs(), (wa.pos[0] - wb.pos[0]).abs()) } else { ((wa.pos[0] - wb.pos[0]).abs(), (wa.pos[1] - wb.pos[1]).abs()) };
                if dn > 48.0 || dt > 40.0 || (wa.floor - wb.floor).abs() > 32.0 { continue; }
                let rel = rot_cw([pos[0] - b.pos[0], pos[1] - b.pos[1], pos[2] - b.pos[2]], (4 - b.q) % 4);
                let dq = (q + 4 - b.q) % 4;
                let ok = joints.m.get(&(b.piece, sb)).is_some_and(|v| v.iter().any(|j| j.0 == pi && j.1 == sa && j.3 == dq && (0..3).all(|k| (j.2[k] - rel[k]).abs() <= 2.0)));
                if !ok { return true; }
            }
        }
    }
    false
}

/// заглушкам плана — стены, снятые с игры, по ширине проёма
fn with_walls(mut plan: FreePlan, pieces: &[FreePiece], joints: &Joints) -> FreePlan {
    for &(a, s) in &plan.plugs {
        if let Some(w) = joints.walls_at.get(&(plan.placed[a].piece, s)) {
            if let Some(w) = w { plan.plug_walls.insert((a, s), w.clone()); }
            continue;
        }
        let ws = world_socket(pieces, &plan.placed[a], s);
        let k = wall_key(ws.width);
        if let Some(w) = joints.walls.get(&k).or_else(|| joints.walls.get(&(k - 1))).or_else(|| joints.walls.get(&(k + 1))) { plan.plug_walls.insert((a, s), w.clone()); }
    }
    plan
}

#[allow(clippy::too_many_arguments)]
fn try_build(p: &FreeParams, pieces: &[FreePiece], joints: &Joints, kit: &KitDef, stairs: &[usize], flat: &[usize], caps: &[usize], starts: &[usize],
    count: usize, levels: usize, door_levels: bool, rng: &mut Rng) -> Result<FreePlan, String> {
    let mut plan = FreePlan { levels, ..Default::default() };
    let mut occ = Occ::default();
    let mut open: Vec<Open> = vec![];
    let mut closing: Vec<Open> = vec![];
    let mut per_level = vec![0usize; levels];
    // выходы (детали начала) в тупиках: всего не больше kit.exits, остальное закрывается обычными тупиками
    let is_exit = |pi: usize| !kit.start.is_empty() && starts.contains(&pi);
    let mut exits_left = if kit.exits > 0 { kit.exits.saturating_sub(1) } else { usize::MAX };
    let quota = |k: usize| p.per_level.get(k).copied().filter(|&v| v > 0).unwrap_or(count.div_ceil(levels));
    // уровни дверями: каждый уровень — отдельная сборка ниже предыдущей
    let level_drop = pieces.iter().map(|pc| pc.max[2] - pc.min[2]).fold(0.0, f32::max) + 256.0;
    let mut cur = 0usize;
    let place = |plan: &mut FreePlan, occ: &mut Occ, pi: usize, q: usize, pos: V3, level: usize, parent: Option<(usize, usize)>, entry: Option<usize>| -> usize {
        let k = plan.placed.len();
        occ.add(&pieces[pi], q, pos, k);
        plan.placed.push(FPlace { piece: pi, q, pos, level, parent, entry, removed: false });
        k
    };
    // начало уровня: деталь в точке; у первого уровня один проём — выход (если есть дверь и деталь не из списка начал)
    let start_level = |plan: &mut FreePlan, occ: &mut Occ, open: &mut Vec<Open>, rng: &mut Rng, level: usize| -> usize {
        let pi = starts[rng.below(starts.len())];
        let q = rng.below(4);
        let k = place(plan, occ, pi, q, [0.0, 0.0, -(level as f32) * level_drop], level, None, None);
        // у отдельной комнаты проёмы закрыты её рамой и дверью
        let n = if kit.fixed_of(&pieces[pi].id).is_some() { 0 } else { pieces[pi].sockets.len() };
        // дверь — только в проём, который рама закрывает без щели (широкий конец галереи ею не закрыть)
        let fit: Vec<usize> = (0..n).filter(|&s| !joints.gate_wide.contains(&(pi, s))).collect();
        let reserved = if kit.door.is_some() && kit.start.is_empty() && n > 0 { Some(if fit.is_empty() { rng.below(n) } else { fit[rng.below(fit.len())] }) } else { None };
        for s in 0..n {
            if Some(s) == reserved { continue; }
            open.push(Open { at: k, sock: s, level });
        }
        if level == 0 { if let Some(s) = reserved { plan.exit = Some((k, s)); } }
        else if let Some(s) = reserved { if let Some(l) = plan.links.last_mut() { l.1 = (k, s); } }
        k
    };
    start_level(&mut plan, &mut occ, &mut open, rng, 0);
    per_level[0] = 1;
    let mut fails = 0;
    // камера идёт за несколько деталей: иначе шахта вырастает вдвое против заказанного
    let total = |plan: &FreePlan| plan.alive().map(|(_, x)| if pieces[x.piece].chamber() { (pieces[x.piece].parts.len() / 3).max(1) } else { 1 }).sum::<usize>();
    // камер — одна на дюжину деталей: каждая сама из дюжины плиток
    let chambers = |plan: &FreePlan| plan.alive().filter(|(_, x)| pieces[x.piece].chamber()).count();
    let most = (count / 12).max(1);
    while total(&plan) < count && fails < 300 {
        let here: Vec<usize> = (0..open.len()).filter(|&i| open[i].level == cur).collect();
        if here.is_empty() { break; }
        // ветвление: чаще продолжается последний проём (длинные ходы), иногда случайный
        let oi = if rng.chance(p.branch) { here[rng.below(here.len())] } else { *here.last().unwrap_or(&here[0]) };
        let o = open[oi];
        let s = world_socket(pieces, &plan.placed[o.at], o.sock);
        let need_down = levels > 1 && cur + 1 < levels && per_level[cur] >= quota(cur);
        if need_down && door_levels {
            // переход дверью: этот проём — дверь вниз, следующий уровень начинается заново ниже
            open.remove(oi);
            plan.links.push(((o.at, o.sock), (usize::MAX, 0)));
            cur += 1;
            let k = start_level(&mut plan, &mut occ, &mut open, rng, cur);
            per_level[cur] += 1;
            // у нового уровня нет зарезервированного проёма — вход сделает первый же проём
            if plan.links.last().is_some_and(|l| l.1.0 == usize::MAX) {
                if let Some(j) = open.iter().position(|x| x.at == k) {
                    let x = open.remove(j);
                    if let Some(l) = plan.links.last_mut() { l.1 = (x.at, x.sock); }
                }
            }
            continue;
        }
        let near_end = total(&plan) + 2 >= count;
        let mut pool: Vec<usize> = if need_down { stairs.to_vec() } else { flat.to_vec() };
        if !need_down && (near_end || rng.chance(p.dead_ends * 0.4)) { pool.extend(caps.iter().copied().filter(|&c| !is_exit(c) || exits_left > 0)); }
        if chambers(&plan) >= most { pool.retain(|&pi| !pieces[pi].chamber()); }
        // случайный порядок с учётом веса: частые в игре детали берутся чаще
        let mut keyed: Vec<(f32, usize)> = pool.iter().map(|&pi| (rng.unit().powf(1.0 / pieces[pi].weight.max(0.01)), pi)).collect();
        keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
        let pool: Vec<usize> = keyed.into_iter().map(|k| k.1).collect();
        let mut done = false;
        'try_pieces: for &pi in &pool {
            let mut opts = fits_at(pieces, joints, &plan.placed[o.at], o.sock, pi);
            rng.shuffle(&mut opts);
            // пещера идёт вниз: у наклонной детали чаще берётся поворот, при котором вход выше выхода
            if kit.slopes && rng.chance(kit.descend) {
                let rise = |ti: usize| pieces[pi].sockets.iter().enumerate().filter(|x| x.0 != ti).map(|x| x.1.floor).fold(f32::MAX, f32::min) - pieces[pi].sockets[ti].floor;
                opts.sort_by(|a, b| rise(a.2).total_cmp(&rise(b.2)));
            }
            for (q, pos, ti) in opts {
                let entry_floor = pieces[pi].sockets[ti].floor;
                // лестница: входим верхним проёмом, выходим нижним
                if need_down && !pieces[pi].sockets.iter().any(|x| x.floor <= entry_floor - STAIR_DROP) { continue; }
                let n = Occ::cells(&pieces[pi], q, pos).count();
                if occ.clashes(&pieces[pi], q, pos, Some((o.at, &s))) > clash_tol(kit, n) { continue; }
                if bad_facing(kit, &plan, pieces, joints, pi, q, pos, o.at) { continue; }
                // каждый новый проём должен хотя бы закрываться тупиком (иначе потом не закрыть)
                if !caps.is_empty() && kit.plug.is_empty() && kit.jamb.is_none() {
                    let k = plan.placed.len();
                    occ.add(&pieces[pi], q, pos, k);
                    let tmp = FPlace { piece: pi, q, pos, level: cur, parent: None, entry: None, removed: false };
                    let ok = (0..pieces[pi].sockets.len()).filter(|&si| si != ti).all(|si| {
                        let ws = world_socket(pieces, &tmp, si);
                        caps.iter().filter(|&&ci| pieces[ci].parts.is_empty()).any(|&ci| fits_at(pieces, joints, &tmp, si, ci).into_iter().any(|(cq, cp, _)| {
                            let cn = Occ::cells(&pieces[ci], cq, cp).count();
                            occ.clashes(&pieces[ci], cq, cp, Some((k, &ws))) <= clash_tol(kit, cn)
                        }))
                    });
                    occ.remove(&pieces[pi], q, pos, k);
                    if !ok { continue; }
                }
                let k = place(&mut plan, &mut occ, pi, q, pos, cur, Some((o.at, o.sock)), Some(ti));
                if is_exit(pi) { exits_left = exits_left.saturating_sub(1); }
                open.remove(oi);
                let mut went_down = false;
                for (si, x) in pieces[pi].sockets.iter().enumerate() {
                    if si == ti { continue; }
                    let d = x.floor - entry_floor;
                    if d <= -STAIR_DROP && need_down { open.push(Open { at: k, sock: si, level: cur + 1 }); went_down = true; }
                    else if d.abs() < STAIR_DROP || kit.one_level || kit.slopes { open.push(Open { at: k, sock: si, level: cur }); }
                    else { closing.push(Open { at: k, sock: si, level: cur }); }
                }
                per_level[cur] += 1;
                if went_down { cur += 1; per_level[cur] += 0; }
                done = true;
                break 'try_pieces;
            }
        }
        if !done { closing.push(o); open.remove(oi); fails += 1; }
    }
    if cur + 1 < levels { return Err("levels".into()); }
    if total(&plan) * 2 < count && !p.room { return Err("shape".into()); }
    // закрыть открытые проёмы: тупиком, заглушкой или убрать висячую деталь
    let mut todo: Vec<Open> = open.into_iter().chain(closing).collect();
    let mut guard = 0;
    while let Some(o) = todo.pop() {
        guard += 1;
        if guard > 2000 { return Err("close".into()); }
        if plan.placed[o.at].removed { continue; }
        let s = world_socket(pieces, &plan.placed[o.at], o.sock);
        let mut pool: Vec<usize> = caps.iter().copied().filter(|&c| !is_exit(c) || exits_left > 0).collect();
        if chambers(&plan) >= most { pool.retain(|&pi| !pieces[pi].chamber()); }
        // тупики — с той же частотой, что в игре
        if kit.slopes {
            let mut keyed: Vec<(f32, usize)> = pool.iter().map(|&pi| (rng.unit().powf(1.0 / pieces[pi].weight.max(0.01)), pi)).collect();
            keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
            pool = keyed.into_iter().map(|k| k.1).collect();
        } else { rng.shuffle(&mut pool); }
        // сначала обычные тупики, выход — только если больше нечем
        pool.sort_by_key(|&c| is_exit(c));
        let mut done = false;
        'caps: for &pi in &pool {
            for (q, pos, ti) in fits_at(pieces, joints, &plan.placed[o.at], o.sock, pi) {
                let n = Occ::cells(&pieces[pi], q, pos).count();
                if occ.clashes(&pieces[pi], q, pos, Some((o.at, &s))) > clash_tol(kit, n) { continue; }
                if bad_facing(kit, &plan, pieces, joints, pi, q, pos, o.at) { continue; }
                place(&mut plan, &mut occ, pi, q, pos, o.level, Some((o.at, o.sock)), Some(ti));
                if is_exit(pi) { exits_left = exits_left.saturating_sub(1); }
                done = true;
                break 'caps;
            }
        }
        if done { continue; }
        // висячая деталь (кроме начальной, лестниц, выхода и переходов): убрать, а её проём у родителя закрыть
        // заново. Заглушка (дверная рама вместо стены) — только там, где убрать нечего
        let has_children = plan.placed.iter().any(|x| !x.removed && x.parent.is_some_and(|pp| pp.0 == o.at));
        let at = &plan.placed[o.at];
        let pinned = plan.exit.is_some_and(|e| e.0 == o.at) || plan.links.iter().any(|l| l.0 .0 == o.at || l.1 .0 == o.at);
        // без тупиков в стиле убирать бессмысленно (проём родителя всё равно закрывать заглушкой), и сборка не должна
        // съёжиться меньше половины заказанного
        let big = plan.placed.iter().filter(|x| !x.removed).count() * 2 > count;
        let removable = !has_children && at.parent.is_some() && !pieces[at.piece].is_stair() && !pinned && guard < 1500
            && (kit.plug.is_empty() && kit.jamb.is_none() && joints.walls.is_empty() || !caps.is_empty() && big);
        if !removable && (!kit.plug.is_empty() || kit.jamb.is_some() || !joints.walls.is_empty()) { plan.plugs.push((o.at, o.sock)); continue; }
        if !removable { return Err("close".into()); }
        plan.plugs.retain(|p| p.0 != o.at);
        let (pa, ps) = at.parent.unwrap_or((0, 0));
        let lvl = at.level;
        plan.placed[o.at].removed = true;
        let (rp, rq, rpos) = (plan.placed[o.at].piece, plan.placed[o.at].q, plan.placed[o.at].pos);
        occ.remove(&pieces[rp], rq, rpos, o.at);
        todo.retain(|x| x.at != o.at);
        todo.push(Open { at: pa, sock: ps, level: lvl });
    }
    Ok(plan)
}

/// объекты по плану: детали, их спутники, двери и заглушки; `origin` — куда встаёт начало сборки
pub fn free_build(plan: &FreePlan, pieces: &[FreePiece], kit: &KitDef, origin: V3) -> Vec<Place> {
    let mut out = vec![];
    let at = |p: V3| [origin[0] + p[0], origin[1] + p[1], origin[2] + p[2]];
    for (_, p) in plan.alive() {
        let pc = &pieces[p.piece];
        // зал из плиток: ставятся плитки
        for (id, off, tq) in &pc.parts {
            let o = rot_cw(*off, p.q);
            let tw = pieces.iter().find(|x| x.id == *id).map(|x| x.with.clone()).unwrap_or_default();
            for t in std::iter::once(id).chain(tw.iter()) {
                out.push(Place { id: t.clone(), pos: at([p.pos[0] + o[0], p.pos[1] + o[1], p.pos[2] + o[2]]), rot: [0.0, 0.0, quarter_rad((p.q + tq) % 4)], sc: 1.0, kind: PlaceKind::Piece, dest: None, grp: 0 });
            }
        }
        if !pc.parts.is_empty() { continue; }
        out.push(Place { id: pc.id.clone(), pos: at(p.pos), rot: [0.0, 0.0, quarter_rad(p.q)], sc: 1.0, kind: PlaceKind::Piece, dest: None, grp: 0 });
        for w in &pc.with { out.push(Place { id: w.clone(), pos: at(p.pos), rot: [0.0, 0.0, quarter_rad(p.q)], sc: 1.0, kind: PlaceKind::Piece, dest: None, grp: 0 }); }
        for (id, off, fq) in kit.fixed_of(&pc.id).into_iter().flatten().chain(kit.mount.iter().filter(|m| pat_match(&m.0, &pc.id)).flat_map(|m| m.1.iter())) {
            let o = rot_cw(*off, p.q);
            let kind = if id.contains("door") && !id.contains("jamb") { PlaceKind::Door } else { PlaceKind::Jamb };
            out.push(Place { id: id.clone(), pos: at([p.pos[0] + o[0], p.pos[1] + o[1], p.pos[2] + o[2]]), rot: [0.0, 0.0, quarter_rad((p.q + fq) % 4)], sc: 1.0, kind, dest: None, grp: 0 });
        }
    }
    // рама и дверь в проёме; дверь смотрит наружу так же, как у сеточных стилей
    let gate = |out: &mut Vec<Place>, s: &Socket, with_door: bool, dest: Option<(V3, V3)>| {
        let base = [origin[0] + s.pos[0], origin[1] + s.pos[1], origin[2] + s.floor + kit.gate_z];
        let mut jp = base;
        if let Some((jid, jq)) = &kit.jamb {
            let q = (jq + s.side) % 4;
            out.push(Place { id: jid.clone(), pos: base, rot: [0.0, 0.0, quarter_rad(q)], sc: 1.0, kind: PlaceKind::Jamb, dest: None, grp: 0 });
            jp = base;
            if with_door {
                for (did, off, dq) in kit.door.iter().chain(kit.door2.iter()) {
                    let o = rot_cw(*off, q);
                    out.push(Place { id: did.clone(), pos: [jp[0] + o[0], jp[1] + o[1], jp[2] + o[2]], rot: [0.0, 0.0, quarter_rad((q + dq) % 4)], sc: 1.0, kind: PlaceKind::Door, dest, grp: 0 });
                }
            }
        } else if with_door {
            for (did, off, dq) in kit.door.iter().chain(kit.door2.iter()) {
                let o = rot_cw(*off, s.side);
                out.push(Place { id: did.clone(), pos: [jp[0] + o[0], jp[1] + o[1], jp[2] + o[2]], rot: [0.0, 0.0, quarter_rad((s.side + dq) % 4)], sc: 1.0, kind: PlaceKind::Door, dest, grp: 0 });
            }
        }
    };
    if let Some((a, s)) = plan.exit { gate(&mut out, &world_socket(pieces, &plan.placed[a], s), true, None); }
    for &(a, s) in &plan.plugs {
        let ws = world_socket(pieces, &plan.placed[a], s);
        let learned = plan.plug_walls.get(&(a, s)).map(|w| vec![w.clone()]);
        let plug = learned.as_ref().unwrap_or(&kit.plug);
        if plug.is_empty() { gate(&mut out, &ws, false, None); continue; }
        let base = [origin[0] + ws.pos[0], origin[1] + ws.pos[1], origin[2] + ws.floor + kit.gate_z];
        for (id, off, pq) in plug {
            let o = rot_cw(*off, ws.side);
            out.push(Place { id: id.clone(), pos: [base[0] + o[0], base[1] + o[1], base[2] + o[2]], rot: [0.0, 0.0, quarter_rad((ws.side + pq) % 4)], sc: 1.0, kind: PlaceKind::Jamb, dest: None, grp: 0 });
        }
    }
    // два проёма друг против друга, закрытые оба, дают одну и ту же стену дважды (лицом в разные стороны) — оставить одну
    let mut seen: Vec<(String, [i32; 3], i32)> = vec![];
    out.retain(|p| {
        if p.kind != PlaceKind::Jamb { return true; }
        let key = (p.id.clone(), p.pos.map(|x| x.round() as i32), (p.rot[2].rem_euclid(std::f32::consts::PI) * 100.0).round() as i32 % 314);
        if seen.contains(&key) { return false; }
        seen.push(key);
        true
    });
    // двери между уровнями: каждая ведёт к месту перед другой
    for &((a, sa), (b, sb)) in &plan.links {
        if b == usize::MAX { continue; }
        let (wa, wb) = (world_socket(pieces, &plan.placed[a], sa), world_socket(pieces, &plan.placed[b], sb));
        let front = |s: &Socket| -> (V3, V3) {
            // на шаг внутрь от проёма, лицом внутрь
            let (dx, dy) = (DIRS[s.side].0 as f32, DIRS[s.side].1 as f32);
            ([origin[0] + s.pos[0] - dx * 96.0, origin[1] + s.pos[1] - dy * 96.0, origin[2] + s.floor + 16.0], [0.0, 0.0, quarter_rad((s.side + 2) % 4)])
        };
        gate(&mut out, &wa, true, Some(front(&wb)));
        gate(&mut out, &wb, true, Some(front(&wa)));
    }
    out
}

/// середина залов из плиток (`center`): очаг посередине плиток `bare`, не в каждом зале
pub fn free_centers(plan: &FreePlan, pieces: &[FreePiece], kit: &KitDef, origin: V3, seed: u64) -> Vec<Place> {
    let mut rng = Rng::new(seed ^ 0xCE47);
    let mut out = vec![];
    if kit.center.is_empty() { return out; }
    for (n, (_, p)) in plan.alive().enumerate() {
        let pc = &pieces[p.piece];
        let mid: Vec<V3> = pc.parts.iter().filter(|(id, _, _)| kit.bare.iter().any(|(ps, _)| ps.iter().any(|x| pat_match(x, id)))).map(|(_, off, _)| *off).collect();
        if mid.is_empty() { continue; }
        let k = mid.len() as f32;
        let c = [mid.iter().map(|m| m[0]).sum::<f32>() / k, mid.iter().map(|m| m[1]).sum::<f32>() / k, mid.iter().map(|m| m[2]).fold(f32::MAX, f32::min)];
        for (id, ch) in &kit.center {
            if !rng.chance(*ch) { continue; }
            let o = rot_cw(c, p.q);
            out.push(Place { id: id.clone(), pos: [origin[0] + p.pos[0] + o[0], origin[1] + p.pos[1] + o[1], origin[2] + p.pos[2] + o[2]], rot: [0.0, 0.0, quarter_rad(rng.below(4))], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp: 8_000_000 + n as u32 });
            break;
        }
    }
    out
}

/// россыпь (`scatter` стиля или темы): у стен — на клетках пола у края, со случайным поворотом; плотность обстановки
/// множит число. Свои группы: врезаться в обстановку не дают проверки settle, а друг в друга — радиусы моделей
pub fn free_scatter(plan: &FreePlan, pieces: &[FreePiece], scatter: &[(Vec<String>, f32)], models: &HashMap<String, Geom>, origin: V3, density: f32, seed: u64) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    if scatter.is_empty() { return out; }
    let radius = |id: &str, sc: f32| models.get(id).filter(|g| !g.is_empty()).map_or(16.0, |g| (g.max[0] - g.min[0]).max(g.max[1] - g.min[1]) * 0.5 * sc);
    let mut at: Vec<(V3, f32)> = vec![];
    let mut rng = Rng::new(seed ^ 0x5CA7);
    for (n, (_, p)) in plan.alive().enumerate() {
        let pc = &pieces[p.piece];
        let cells: std::collections::HashSet<(i32, i32)> = pc.floor.iter().map(|c| (c.0, c.1)).collect();
        // круче 45° ничего не растёт
        let high: HashMap<(i32, i32), f32> = pc.floor.iter().map(|c| ((c.0, c.1), c.2)).collect();
        let steep = |c: &(i32, i32, f32)| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| high.get(&(c.0 + d.0, c.1 + d.1)).is_some_and(|z| (z - c.2).abs() > FLOOR_CELL));
        // край пола у стены, не в проёме
        let in_gap = |c: &(i32, i32, f32)| { let (x, y) = ((c.0 as f32 + 0.5) * FLOOR_CELL, (c.1 as f32 + 0.5) * FLOOR_CELL); pc.sockets.iter().any(|s| (s.pos[0] - x).hypot(s.pos[1] - y) < s.width * 0.5 + 64.0) };
        let edge: Vec<&(i32, i32, f32)> = pc.floor.iter().filter(|c| !in_gap(c) && !steep(c) && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| !cells.contains(&(c.0 + d.0, c.1 + d.1)))).collect();
        if edge.is_empty() { continue; }
        for (ids, per) in scatter {
            if ids.is_empty() { continue; }
            let want = per * (0.5 + density) * (pc.floor.len() as f32 / 64.0).clamp(0.5, 3.0);
            let k = want.floor() as usize + usize::from(rng.chance(want.fract()));
            // кучкой: грибы растут семьями
            let mut i = 0;
            while i < k {
                let c = edge[rng.below(edge.len())];
                let fam = 1 + rng.below(3);
                // семья — одна группа: грибы одной семьи могут касаться друг друга
                let grp = LAST_GRP + (n as u32) * 64 + i as u32;
                // семья — на соседних клетках у той же стены
                let near: Vec<&&(i32, i32, f32)> = edge.iter().filter(|e| (e.0 - c.0).abs() <= 3 && (e.1 - c.1).abs() <= 3 && (e.2 - c.2).abs() < 48.0).collect();
                for m in 0..fam.min(k - i) {
                    i += 1;
                    let id = ids[rng.below(ids.len())].clone();
                    let sc = 0.8 + rng.unit() * 0.4;
                    let r = radius(&id, sc);
                    // точка отсчёта модели бывает в середине ножки: на пол ставится низ
                    let low = models.get(&id).filter(|g| !g.is_empty()).map_or(0.0, |g| g.min[2] * sc);
                    for _ in 0..8 {
                        let e = if m == 0 { c } else { *near[rng.below(near.len())] };
                        let local = [(e.0 as f32 + 0.5) * FLOOR_CELL + rng.range(-12, 12) as f32, (e.1 as f32 + 0.5) * FLOOR_CELL + rng.range(-12, 12) as f32, e.2 - low];
                        let w = rot_cw(local, p.q);
                        let pos = [origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2]];
                        if at.iter().any(|(q, s)| (q[0] - pos[0]).hypot(q[1] - pos[1]) < r + s && (q[2] - pos[2]).abs() < 128.0) { continue; }
                        at.push((pos, r));
                        out.push(Place { id, pos, rot: [0.0, 0.0, rng.unit() * std::f32::consts::TAU], sc, kind: PlaceKind::Decor, dest: None, grp });
                        break;
                    }
                }
            }
        }
    }
    out
}

/// то, что растёт и лежит по всему полу (`theme_meadow`): водоросли, ракушки, пузыри. Ставится последним, прямо на пол
/// детали, поэтому проверка обстановки не нужна
#[allow(clippy::too_many_arguments)]
pub fn free_meadow(plan: &FreePlan, pieces: &[FreePiece], meadow: &[(Vec<String>, f32)], models: &HashMap<String, Geom>, places: &[Place], origin: V3, density: f32, seed: u64) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    let cells: usize = plan.alive().map(|(_, p)| pieces[p.piece].floor.len()).sum();
    if meadow.is_empty() || cells == 0 { return out; }
    let mean = cells as f32 / plan.alive().count() as f32;
    let mut rng = Rng::new(seed ^ 0x6EAD0);
    // камень занимает около половины своего габарита
    let busy: Vec<(V3, V3)> = places.iter().filter(|p| p.kind == PlaceKind::Decor).filter_map(|p| models.get(&p.id).filter(|g| !g.is_empty()).map(|g| { let (a, b) = world_box(g, p.pos, p.rot, p.sc); let m = |k: usize| (b[k] - a[k]) * if k < 2 { 0.2 } else { 0.0 }; (std::array::from_fn(|k| a[k] + m(k)), std::array::from_fn(|k| b[k] - m(k))) })).collect();
    let mut at: Vec<(V3, f32)> = vec![];
    // сначала редкое и крупное (ракушки), водоросли — на оставшееся место
    let mut order: Vec<usize> = (0..meadow.len()).collect();
    order.sort_by(|a, b| meadow[*a].1.total_cmp(&meadow[*b].1));
    for (n, (_, p)) in plan.alive().enumerate() {
        let pc = &pieces[p.piece];
        if pc.floor.is_empty() { continue; }
        let high: HashMap<(i32, i32), f32> = pc.floor.iter().map(|c| ((c.0, c.1), c.2)).collect();
        let slope = |c: &(i32, i32, f32)| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter_map(|d| high.get(&(c.0 + d.0, c.1 + d.1))).map(|z| (z - c.2).abs()).fold(0.0, f32::max);
        for &k in &order {
            let (ids, per) = &meadow[k];
            if ids.is_empty() { continue; }
            let want = per * (0.5 + density) * pc.floor.len() as f32 / mean;
            for _ in 0..want.floor() as usize + usize::from(rng.chance(want.fract())) {
                let id = &ids[rng.below(ids.len())];
                let g = models.get(id).filter(|g| !g.is_empty());
                let plant = id.contains("plant") || id.contains("flora_");
                for _ in 0..12 {
                    let c = &pc.floor[rng.below(pc.floor.len())];
                    let s = slope(c);
                    if s > if plant { FLOOR_CELL * 1.5 } else { FLOOR_CELL * 0.4 } { continue; }
                    // низ модели — чуть в грунте; свет без модели — над полом
                    let z = g.map_or(180.0, |g| -g.min[2] - 2.0 - if plant { s * 0.5 } else { 0.0 });
                    let w = rot_cw([(c.0 as f32 + rng.unit()) * FLOOR_CELL, (c.1 as f32 + rng.unit()) * FLOOR_CELL, c.2 + z], p.q);
                    let pos: V3 = std::array::from_fn(|k| origin[k] + p.pos[k] + w[k]);
                    let r = if g.is_none() { 0.0 } else if plant { 16.0 } else { 40.0 };
                    let foot = pos[2] - z;
                    if g.is_some() && (at.iter().any(|(q, s)| *s > 0.0 && (q[0] - pos[0]).hypot(q[1] - pos[1]) < (r + s).min(48.0) && (q[2] - foot).abs() < 96.0)
                        || busy.iter().any(|b| (0..2).all(|k| pos[k] > b.0[k] - r * 0.5 && pos[k] < b.1[k] + r * 0.5) && foot < b.1[2] && foot > b.0[2] - 64.0)) { continue; }
                    at.push(([pos[0], pos[1], foot], r));
                    out.push(Place { id: id.clone(), pos, rot: [0.0, 0.0, rng.unit() * std::f32::consts::TAU], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp: FILL_GRP + n as u32 });
                    break;
                }
            }
        }
    }
    out
}

/// сколько деталей в плане, считая плитки камер
fn tiles_in(plan: &FreePlan, pieces: &[FreePiece]) -> usize { plan.alive().map(|(_, p)| pieces[p.piece].parts.len().max(1)).sum() }

/// кладки (`theme_nest`): 5–6 яиц кучкой у стены, над серединой — свечение. Как в шахтах игры: не в проходе, далеко друг
/// от друга, чаще в камерах. При самой дальней от входа — существо (матка), если существа включены
#[allow(clippy::too_many_arguments)]
pub fn free_nests(plan: &FreePlan, pieces: &[FreePiece], nests: &[Nest], busy: &[(V3, V3)], models: &HashMap<String, Geom>, origin: V3, density: f32, creatures: bool, lights: bool, seed: u64) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    let mut rng = Rng::new(seed ^ 0x4E57);
    for nest in nests {
        let want = (nest.per * (0.5 + density) * tiles_in(plan, pieces) as f32).round() as usize;
        // места: середина кучки — на полу, вокруг на 96 ед. ровный пол, до стены недалеко
        let mut spots: Vec<(usize, V3)> = vec![];
        for (at, p) in plan.alive() {
            let pc = &pieces[p.piece];
            let high: HashMap<(i32, i32), f32> = pc.floor.iter().map(|c| ((c.0, c.1), c.2)).collect();
            let level = |c: &(i32, i32, f32), r: i32| (0..8).filter(|k| { let a = *k as f32 * std::f32::consts::FRAC_PI_4; let q = (c.0 + (a.cos() * r as f32).round() as i32, c.1 + (a.sin() * r as f32).round() as i32); high.get(&q).is_some_and(|z| (z - c.2).abs() < 40.0) }).count();
            for c in &pc.floor {
                if level(c, 3) < 8 || level(c, 2) < 8 || level(c, 5) >= 7 { continue; }
                let l = [(c.0 as f32 + 0.5) * FLOOR_CELL, (c.1 as f32 + 0.5) * FLOOR_CELL, c.2];
                if pc.sockets.iter().any(|s| (s.pos[0] - l[0]).hypot(s.pos[1] - l[1]) < s.width * 0.5 + 112.0) { continue; }
                spots.push((at, l));
            }
        }
        // матке — самое просторное место в самом дальнем от входа зале, где она помещается; кладки потом встают вокруг
        let queen: Option<(usize, V3, V3)> = if creatures && !nest.keeper.is_empty() {
            let far = |i: usize| (plan.placed[i].pos[0]).hypot(plan.placed[i].pos[1]);
            let girth = models.get(&nest.keeper).filter(|g| !g.is_empty()).map_or(96.0, |g| (0..2).map(|k| g.max[k].max(-g.min[k])).fold(48.0, f32::max) * 0.75);
            let mut order: Vec<usize> = plan.alive().map(|x| x.0).filter(|&i| pieces[plan.placed[i].piece].floor.len() >= 200).collect();
            order.sort_by(|a, b| far(*b).total_cmp(&far(*a)));
            order.into_iter().find_map(|at| {
                let p = &plan.placed[at];
                let pc = &pieces[p.piece];
                let cells: HashMap<(i32, i32), f32> = pc.floor.iter().map(|c| ((c.0, c.1), c.2)).collect();
                // сколько клеток ровного пола вокруг
                let room = |c: &(i32, i32, f32)| (1..12).find(|r| (0..8).any(|k| { let a = k as f32 * std::f32::consts::FRAC_PI_4; cells.get(&(c.0 + (a.cos() * *r as f32).round() as i32, c.1 + (a.sin() * *r as f32).round() as i32)).is_none_or(|z| (z - c.2).abs() > 40.0) })).unwrap_or(12);
                let mut v: Vec<(i32, V3)> = pc.floor.iter().map(|f| (room(f), [(f.0 as f32 + 0.5) * FLOOR_CELL, (f.1 as f32 + 0.5) * FLOOR_CELL, f.2])).filter(|x| x.0 >= 5).collect();
                v.sort_by_key(|x| std::cmp::Reverse(x.0));
                v.into_iter().map(|(_, l)| { let w = rot_cw(l, p.q); (at, l, [origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2]]) })
                    .find(|(_, l, w)| !busy.iter().any(|b| w[0] > b.0[0] - girth && w[0] < b.1[0] + girth && w[1] > b.0[1] - girth && w[1] < b.1[1] + girth && b.1[2] > w[2] + 6.0 && b.0[2] < w[2] + 160.0)
                        && !pc.sockets.iter().any(|s| (s.pos[0] - l[0]).hypot(s.pos[1] - l[1]) < s.width * 0.5 + 160.0))
            })
        } else { None };
        let mut set: Vec<(usize, V3)> = vec![];
        for _ in 0..want * 60 {
            if set.len() >= want || spots.is_empty() { break; }
            let (at, l) = spots[rng.below(spots.len())];
            let p = &plan.placed[at];
            // в ходах кладок меньше, чем в камерах
            if !pieces[p.piece].chamber() && rng.chance(0.4) { continue; }
            let w = rot_cw(l, p.q);
            let c = [origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2]];
            if set.iter().any(|(_, q)| (q[0] - c[0]).hypot(q[1] - c[1]) < 380.0 && (q[2] - c[2]).abs() < 256.0) { continue; }
            // не поверх камней и обстановки
            if busy.iter().any(|b| c[0] > b.0[0] - 84.0 && c[0] < b.1[0] + 84.0 && c[1] > b.0[1] - 84.0 && c[1] < b.1[1] + 84.0 && b.1[2] > c[2] + 6.0 && b.0[2] < c[2] + 40.0) { continue; }
            if queen.is_some_and(|q| (q.2[0] - c[0]).hypot(q.2[1] - c[1]) < 380.0 && (q.2[2] - c[2]).abs() < 256.0) { continue; }
            // ход мимо кладок остаётся
            let back = |v: &V3| rot_cw([v[0] - origin[0] - p.pos[0], v[1] - origin[1] - p.pos[1], 0.0], (4 - p.q) % 4);
            let taken: Vec<V3> = set.iter().filter(|s| s.0 == at).map(|s| back(&s.1)).chain(Some(l)).chain(queen.filter(|q| q.0 == at).map(|q| q.1)).collect();
            if !stays_open(plan, pieces, at, &|x, y| taken.iter().any(|t| (t[0] - x).hypot(t[1] - y) < 112.0)) { continue; }
            set.push((at, c));
        }
        for (n, &(_, c)) in set.iter().enumerate() {
            let grp = NEST_GRP + n as u32;
            let k = nest.count.0 + rng.below(nest.count.1 - nest.count.0 + 1);
            let turn = rng.unit() * std::f32::consts::TAU;
            for i in 0..k {
                // одно яйцо ближе к середине, остальные вокруг, до соседа 50–65
                let (r, a) = if i == 0 && k > 4 { (rng.unit() * 10.0, turn) } else { let m = (k - usize::from(k > 4)) as f32; (56.0 + rng.unit() * 22.0, turn + (i as f32 + rng.unit() * 0.3) * std::f32::consts::TAU / m) };
                let id = nest.ids[rng.below(nest.ids.len())].clone();
                let low = models.get(&id).filter(|g| !g.is_empty()).map_or(0.0, |g| g.min[2]);
                out.push(Place { id, pos: [c[0] + a.cos() * r, c[1] + a.sin() * r, c[2] - low], rot: [0.0, 0.0, rng.unit() * std::f32::consts::TAU], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp });
            }
            if lights && !nest.light.is_empty() { out.push(Place { id: nest.light.clone(), pos: [c[0], c[1], c[2] + 98.0], rot: [0.0; 3], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp }); }
        }
        // матка смотрит на ближайшую кладку
        if let Some((_, _, w)) = queen {
            let d = |c: &V3| (c[0] - w[0]).hypot(c[1] - w[1]);
            let rz = set.iter().map(|s| s.1).min_by(|a, b| d(a).total_cmp(&d(b))).map_or(0.0, |c| (c[0] - w[0]).atan2(c[1] - w[1]));
            out.push(Place { id: nest.keeper.clone(), pos: w, rot: [0.0, 0.0, rz], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp: NEST_GRP + 0x1_0000 });
        }
    }
    out
}

/// свисающее со свода (`theme_hang`): лозы. Число — на всю пещеру вместе с пришедшими из снимков. Длинная лоза в низком
/// ходе, как в игре, уходит верхом в свод, а низ остаётся у самого пола
#[allow(clippy::too_many_arguments)]
pub fn free_hang(plan: &FreePlan, pieces: &[FreePiece], kit: &KitDef, hang: &[(Vec<String>, f32)], models: &HashMap<String, Geom>, places: &[Place], origin: V3, density: f32, seed: u64) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    if hang.is_empty() { return out; }
    let mut world = super::intsettle::World::default();
    for p in free_build(plan, pieces, kit, origin).iter().filter(|p| p.kind == PlaceKind::Piece) { if let Some(g) = models.get(&p.id) { world.add_placed(g, p.pos, p.rot, p.sc); } }
    let mut rng = Rng::new(seed ^ 0x11A4);
    let mut tips: HashMap<&str, Vec<V3>> = HashMap::new();
    let cells: Vec<(usize, usize)> = plan.alive().flat_map(|(at, p)| (0..pieces[p.piece].floor.len()).map(move |c| (at, c))).collect();
    if cells.is_empty() { return out; }
    for (ids, per) in hang {
        if ids.is_empty() { continue; }
        let want = (per * (0.5 + density) * tiles_in(plan, pieces) as f32).round() as usize;
        let mut at: Vec<V3> = places.iter().filter(|p| ids.contains(&p.id)).map(|p| p.pos).collect();
        for _ in 0..want * 40 {
            if at.len() >= want { break; }
            let (pi, ci) = cells[rng.below(cells.len())];
            let p = &plan.placed[pi];
            let c = pieces[p.piece].floor[ci];
            let id = &ids[rng.below(ids.len())];
            let Some(g) = models.get(id).filter(|g| !g.is_empty()) else { continue };
            let w = rot_cw([(c.0 as f32 + 0.5) * FLOOR_CELL, (c.1 as f32 + 0.5) * FLOOR_CELL, c.2], p.q);
            let (x, y, z) = (origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2]);
            if at.iter().any(|q| (q[0] - x).hypot(q[1] - y) < 160.0 && (q[2] - z).abs() < 600.0) { continue; }
            let Some(roof) = world.roof(x, y, z + 96.0, z + 1200.0) else { continue };
            let height = g.max[2] - g.min[2];
            let turn = rng.unit() * std::f32::consts::TAU;
            // каждый верхний конец уходит в свод, иначе лоза висит в воздухе
            let m = obj_matrix([x, y, 0.0], [0.0, 0.0, turn], 1.0);
            let ends: Option<Vec<f32>> = tips.entry(id.as_str()).or_insert_with(|| super::intsettle::tips(g)).iter().map(|t| { let v = xform_point(&m, *t); world.roof(v[0], v[1], z + 64.0, z + 1400.0).map(|r| r + 6.0 - (t[2] - g.min[2])) }).collect();
            let Some(ends) = ends else { continue };
            let low = ends.into_iter().fold(roof - height + 12.0, f32::max).max(z + 14.0 + rng.unit() * 24.0);
            // выше свода от неё ничего не останется
            if low > roof - 48.0 { continue; }
            let pos = [x, y, low - g.min[2]];
            at.push([x, y, z]);
            out.push(Place { id: id.clone(), pos, rot: [0.0, 0.0, turn], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp: HANG_GRP + out.len() as u32 });
        }
    }
    out
}

/// рудные жилы (`theme_vein`): по одной сидят в стене, наружу выходит меньше половины, перед ними в воздухе своё свечение,
/// как в шахтах игры. Сначала — в тупиках и залах, затем где придётся; проход мимо жилы остаётся
#[allow(clippy::too_many_arguments)]
pub fn free_veins(kit: &KitDef, plan: &FreePlan, pieces: &[FreePiece], veins: &[Vein], models: &HashMap<String, Geom>, places: &[Place], origin: V3, density: f32, lights: bool, seed: u64) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    if veins.is_empty() { return out; }
    let mut world = super::intsettle::World::default();
    for p in free_build(plan, pieces, kit, origin).iter().filter(|p| p.kind == PlaceKind::Piece) { if let Some(g) = models.get(&p.id) { world.add_placed(g, p.pos, p.rot, p.sc); } }
    let mut rng = Rng::new(seed ^ 0xE0BE);
    // места у стен: клетка пола, за которой пола нет; направление — от стены внутрь
    struct Edge { at: usize, pos: V3, inward: [f32; 2], room: f32 }
    let mut edges: Vec<Edge> = vec![];
    for (at, p) in plan.alive() {
        let pc = &pieces[p.piece];
        if plan.exit.is_some_and(|e| e.0 == at) { continue; }
        let cells: HashMap<(i32, i32), f32> = pc.floor.iter().map(|c| ((c.0, c.1), c.2)).collect();
        for &(i, j, z) in &pc.floor {
            let (mut d, mut n) = ([0.0f32; 2], 0);
            for a in -2..=2 { for b in -2..=2 { if cells.contains_key(&(i + a, j + b)) { d[0] += a as f32; d[1] += b as f32; n += 1; } } }
            let l = d[0].hypot(d[1]);
            if n < 8 || l < 10.0 { continue; }
            let d = [d[0] / l, d[1] / l];
            let (x, y) = ((i as f32 + 0.5) * FLOOR_CELL, (j as f32 + 0.5) * FLOOR_CELL);
            if pc.sockets.iter().any(|s| (s.pos[0] - x).hypot(s.pos[1] - y) < s.width * 0.5 + 48.0) { continue; }
            // сколько пола до стены напротив
            let room = (1..24).take_while(|k| cells.contains_key(&(((x + d[0] * *k as f32 * FLOOR_CELL) / FLOOR_CELL).floor() as i32, ((y + d[1] * *k as f32 * FLOOR_CELL) / FLOOR_CELL).floor() as i32))).count() as f32 * FLOOR_CELL;
            let (w, v) = (rot_cw([x, y, z], p.q), rot_cw([d[0], d[1], 0.0], p.q));
            edges.push(Edge { at, pos: [origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2]], inward: [v[0], v[1]], room });
        }
    }
    if edges.is_empty() { return out; }
    let first = fill_spots(kit, plan, pieces);
    let mut set: Vec<V3> = vec![];
    for vein in veins {
        let ids: Vec<&String> = vein.ids.iter().filter(|id| models.get(*id).is_some_and(|g| !g.is_empty())).collect();
        // порода жилы — под пещеру: у адамантита есть камни для `pycave` и для остальных
        let py = kit.key.starts_with("py");
        let own: Vec<&String> = ids.iter().filter(|id| id.contains("_py") == py).copied().collect();
        let ids = if own.is_empty() { ids } else { own };
        if ids.is_empty() { continue; }
        let want = ((vein.per * (0.5 + density) * tiles_in(plan, pieces) as f32).round() as usize).max(1);
        let from = set.len();
        // попытки: по 40 на каждый тупик и зал, дальше — по всей пещере
        for k in 0..first.len() * 40 + want * 60 {
            if set.len() - from >= want { break; }
            let spot = first.get(k / 40).copied();
            if spot.is_some() && k % 40 == 0 { edges.sort_by_key(|e| Some(e.at) != spot); }
            let n = spot.map_or(edges.len(), |s| edges.partition_point(|e| e.at == s));
            if n == 0 { continue; }
            let e = &edges[rng.below(n)];
            // в тупике уже есть своя
            if spot.is_some() && set.iter().any(|q| edges[..n].iter().any(|e| (e.pos[0] - q[0]).hypot(e.pos[1] - q[1]) < 64.0 && (e.pos[2] - q[2]).abs() < 256.0)) { continue; }
            let id = ids[rng.below(ids.len())];
            let g = &models[id];
            let half = [(g.max[0] - g.min[0]) * 0.5, (g.max[1] - g.min[1]) * 0.5];
            // узкой стороной наружу, с разбросом
            let slant = (rng.unit() - 0.5) * 1.0;
            let out_by = half[0] * slant.sin().abs() + half[1] * slant.cos();
            let deep = 16.0 + rng.unit() * 40.0;
            if e.room < out_by - deep + 128.0 { continue; }
            let c = [e.pos[0] - e.inward[0] * deep, e.pos[1] - e.inward[1] * deep, e.pos[2] - 64.0 + rng.unit() * 112.0];
            if set.iter().any(|q| (q[0] - c[0]).hypot(q[1] - c[1]) < 320.0 && (q[2] - c[2]).abs() < 400.0) { continue; }
            // за краем пола действительно стена, а не обрыв или соседняя деталь
            let b = [e.pos[0] - e.inward[0] * 56.0, e.pos[1] - e.inward[1] * 56.0];
            if !world.touches([b[0] - 40.0, b[1] - 40.0, e.pos[2] + 48.0], [b[0] + 40.0, b[1] + 40.0, e.pos[2] + 112.0]) || world.floor(b[0], b[1], e.pos[2] - 48.0, e.pos[2] + 24.0).is_some() { continue; }
            // жилу не должен закрывать большой камень или обстановка перед ней
            let f = [e.pos[0] + e.inward[0] * 96.0, e.pos[1] + e.inward[1] * 96.0];
            if places.iter().any(|p| cave_rock(&p.id) && (p.pos[0] - f[0]).hypot(p.pos[1] - f[1]) < 128.0 && (p.pos[2] - e.pos[2]).abs() < 200.0) { continue; }
            let yaw = e.inward[0].atan2(e.inward[1]) + slant + if rng.chance(0.5) { std::f32::consts::PI } else { 0.0 };
            // треть жил наклонена
            let tilt = if rng.chance(0.35) { (rng.unit() - 0.5) * 1.4 } else { 0.0 };
            let grp = VEIN_GRP + set.len() as u32;
            set.push(c);
            out.push(Place { id: id.clone(), pos: c, rot: [tilt, 0.0, yaw], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp });
            if lights && !vein.light.is_empty() {
                let r = out_by - deep + 56.0;
                out.push(Place { id: vein.light.clone(), pos: [e.pos[0] + e.inward[0] * r, e.pos[1] + e.inward[1] * r, e.pos[2] + 112.0], rot: [0.0; 3], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp });
            }
        }
    }
    out
}

/// рельсы (`theme_rail`): одна прямая ветка вдоль стены по самому длинному ходу, с подъёмами, тупиковыми упорами и
/// тележкой. Прямой рельс — 256 ед., подъём — 128 с шагом 64 по высоте, упор — 128
pub fn free_rails(plan: &FreePlan, pieces: &[FreePiece], rail: &Rail, origin: V3, seed: u64) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    let mut rng = Rng::new(seed ^ 0x4A11);
    if !rng.chance(rail.chance) { return out; }
    // пол всей пещеры, без зала выхода; этажи друг над другом различаются высотой
    let mut floor: HashMap<(i32, i32), Vec<f32>> = HashMap::new();
    for (at, p) in plan.alive() {
        if plan.exit.is_some_and(|e| e.0 == at) { continue; }
        for c in &pieces[p.piece].floor {
            let w = rot_cw([(c.0 as f32 + 0.5) * FLOOR_CELL, (c.1 as f32 + 0.5) * FLOOR_CELL, c.2], p.q);
            let k = (((p.pos[0] + w[0]) / FLOOR_CELL).floor() as i32, ((p.pos[1] + w[1]) / FLOOR_CELL).floor() as i32);
            floor.entry(k).or_default().push(p.pos[2] + w[2]);
        }
    }
    let on = |x: i32, y: i32, z: f32| floor.get(&(x, y)).is_some_and(|v| v.iter().any(|h| (h - z).abs() < 30.0));
    let mut starts: Vec<((i32, i32), f32)> = floor.iter().flat_map(|(k, v)| v.iter().map(move |z| (*k, *z))).collect();
    starts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // звено: длина в клетках и подъём
    const PART: [(i32, f32); 3] = [(8, 0.0), (4, 64.0), (4, -64.0)];
    let mut best: Option<(i32, (i32, i32), f32, [i32; 2], Vec<usize>)> = None;
    for &((x, y), z) in &starts {
        // начала через клетку: путь от соседней почти тот же
        if (x + y) % 2 != 0 { continue; }
        for d in [[1, 0], [0, 1]] {
            for side in [-1, 1] {
                let n = [-d[1] * side, d[0] * side];
                // под рельсами пол, с одной стороны остаётся проход, другая — у стены
                let clear = |s: i32, h: f32| {
                    let c = [x + d[0] * s, y + d[1] * s];
                    (-1..=5).all(|k| on(c[0] + n[0] * k, c[1] + n[1] * k, h))
                };
                let fits = |s: i32, len: i32, h: f32, up: f32| (0..=len / 2).all(|k| clear(s + k * 2, h + up * (k * 2) as f32 / len as f32));
                if !fits(0, 4, z, 0.0) { continue; }
                let (mut s, mut h, mut set, mut ok) = (4, z, vec![], None);
                while set.len() < 24 {
                    if !set.is_empty() && fits(s, 4, h, 0.0) { ok = Some((s, set.len())); }
                    let Some(k) = (0..3).find(|&k| fits(s, PART[k].0, h, PART[k].1)) else { break };
                    s += PART[k].0;
                    h += PART[k].1;
                    set.push(k);
                }
                let Some((len, n)) = ok else { continue };
                set.truncate(n);
                if len >= 20 && best.as_ref().is_none_or(|b| len > b.0) { best = Some((len, (x, y), z, d, set)); }
            }
        }
    }
    let Some((_, at, z0, d, set)) = best else { return out };
    // +X детали смотрит вдоль `d`
    let turn = |d: [f32; 2]| -d[1].atan2(d[0]);
    let (fw, back) = (turn([d[0] as f32, d[1] as f32]), turn([-d[0] as f32, -d[1] as f32]));
    let mut put = |id: &str, s: f32, z: f32, rz: f32| out.push(Place { id: id.to_string(), pos: [origin[0] + (at.0 as f32 + 0.5 + d[0] as f32 * s) * FLOOR_CELL, origin[1] + (at.1 as f32 + 0.5 + d[1] as f32 * s) * FLOOR_CELL, origin[2] + z + 4.0], rot: [0.0, 0.0, rz], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp: RAIL_GRP });
    put(&rail.ids[2], 2.0, z0, back);
    let (mut s, mut z) = (4.0, z0);
    let flat: Vec<usize> = (0..set.len()).filter(|&i| set[i] == 0).collect();
    let cart = if flat.is_empty() { None } else { Some(flat[rng.below(flat.len())]) };
    for (i, &k) in set.iter().enumerate() {
        let (len, up) = PART[k];
        let mid = s + len as f32 * 0.5;
        match k { 0 => put(&rail.ids[0], mid, z, fw), 1 => put(&rail.ids[1], mid, z, back), _ => put(&rail.ids[1], mid, z - 64.0, fw) }
        // колёса на рельсах: тележка на 100 выше, длинной стороной вдоль пути
        if cart == Some(i) { put(&rail.ids[3], mid, z + 100.0, fw + std::f32::consts::FRAC_PI_2); }
        s += len as f32;
        z += up;
    }
    put(&rail.ids[2], s + 2.0, z, fw);
    out
}

/// останутся ли проёмы детали связаны полом, если занять места `shut`
fn stays_open(plan: &FreePlan, pieces: &[FreePiece], at: usize, shut: &dyn Fn(f32, f32) -> bool) -> bool {
    let pc = &pieces[plan.placed[at].piece];
    let mid = |c: &(i32, i32)| ((c.0 as f32 + 0.5) * FLOOR_CELL, (c.1 as f32 + 0.5) * FLOOR_CELL);
    let free: std::collections::HashSet<(i32, i32)> = pc.floor.iter().map(|c| (c.0, c.1)).filter(|c| { let (x, y) = mid(c); !shut(x, y) }).collect();
    let gates: Vec<(i32, i32)> = pc.sockets.iter().enumerate().filter(|(k, _)| !plan.plugs.contains(&(at, *k))).filter_map(|(_, s)| {
        let far = |c: &(i32, i32)| { let (x, y) = mid(c); (s.pos[0] - x).hypot(s.pos[1] - y) };
        free.iter().min_by(|a, b| far(a).total_cmp(&far(b)).then(a.cmp(b))).filter(|c| far(c) < s.width * 0.5 + 96.0).copied()
    }).collect();
    if gates.len() < open_ends(plan, pieces, at) { return false; }
    let Some(&first) = gates.first() else { return true };
    let mut seen = std::collections::HashSet::from([first]);
    let mut stack = vec![first];
    while let Some(c) = stack.pop() {
        for d in [(1, 0), (-1, 0), (0, 1), (0, -1)] { let n = (c.0 + d.0, c.1 + d.1); if free.contains(&n) && seen.insert(n) { stack.push(n); } }
    }
    gates.iter().all(|g| seen.contains(g))
}

/// места (`theme_camp`): по одному каждого вида на пещеру, в разных залах
pub fn free_camps(plan: &FreePlan, pieces: &[FreePiece], camps: &[Vec<Vec<DecorItem>>], kit: &KitDef, models: &HashMap<String, Geom>, allows: &dyn Fn(super::interior::Cat) -> bool, origin: V3, seed: u64, rules: &[(Vec<String>, f32)]) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    let is = |k: usize, id: &str| rules.get(k).is_some_and(|r| r.0.iter().any(|a| pat_match(a, id)));
    let mut busy = vec![];
    for (k, list) in camps.iter().enumerate() {
        // главная вещь уже пришла с другим местом (колокола при святилище) — второй не нужно; и наоборот, места,
        // которые принесли бы второй алтарь, не берутся
        if out.iter().any(|p| is(k, &p.id)) { continue; }
        let list: Vec<Vec<DecorItem>> = list.iter().filter(|c| !(0..k).any(|j| out.iter().any(|p| is(j, &p.id)) && c.iter().any(|i| is(j, &i.id)))).cloned().collect();
        if let Some((hall, mut v)) = free_camp(plan, pieces, &list, kit, models, allows, origin, seed ^ (k as u64) << 32, &busy) {
            busy.push(hall);
            for p in &mut v { p.grp = CAMP_GRP + k as u32; }
            out.extend(v);
        }
    }
    out
}

/// одно место, снятое с пещеры игры целиком, — в зал, где для него больше всего места.
/// Помост ложится на самую высокую точку пола под ним, остальное встаёт на пол или остаётся на своей опоре
#[allow(clippy::too_many_arguments)]
fn free_camp(plan: &FreePlan, pieces: &[FreePiece], camps: &[Vec<DecorItem>], kit: &KitDef, models: &HashMap<String, Geom>, allows: &dyn Fn(super::interior::Cat) -> bool, origin: V3, seed: u64, busy: &[usize]) -> Option<(usize, Vec<Place>)> {
    if camps.is_empty() { return None; }
    let mut rng = Rng::new(seed ^ 0xCA3F);
    let deck = |id: &str| kit.deck.iter().any(|p| pat_match(p, id));
    let mut best: Option<(f32, usize, Vec<Place>)> = None;
    let halls: Vec<usize> = plan.alive().filter(|(i, p)| plan.exit.is_none_or(|e| e.0 != *i) && !busy.contains(i) && pieces[p.piece].floor.len() >= 150).map(|(i, _)| i).collect();
    // жильё выбирается на пещеру, а не на зал: иначе всегда побеждало бы самое маленькое
    let first = rng.below(camps.len());
    for turn in 0..camps.len() {
        let camp: Vec<&DecorItem> = camps[(first + turn) % camps.len()].iter().filter(|i| allows(i.cat)).collect();
        if camp.len() < 4 { continue; }
        let geoms: Vec<Option<&Geom>> = camp.iter().map(|i| models.get(&i.id).filter(|g| !g.is_empty())).collect();
        let decks: Vec<usize> = (0..camp.len()).filter(|&n| deck(&camp[n].id)).collect();
        // главные вещи мест: первая — своя, но при алтаре бывают и колокола
        let mains: Vec<usize> = (0..camp.len()).filter(|&n| n == 0 || kit.themes.iter().flat_map(|t| &t.camps).any(|c| c.0.iter().any(|a| pat_match(a, &camp[n].id)))).collect();
        for &at in &halls {
            let p = &plan.placed[at];
            let pc = &pieces[p.piece];
            let cells: HashMap<(i32, i32), f32> = pc.floor.iter().map(|c| ((c.0, c.1), c.2)).collect();
            let floor = |x: f32, y: f32| cells.get(&((x / FLOOR_CELL).floor() as i32, (y / FLOOR_CELL).floor() as i32)).copied();
            for _ in 0..240 {
                // хорошее место уже есть — дальше не искать
                if best.as_ref().is_some_and(|b| b.0 > 0.95) { break; }
                let c = pc.floor[rng.below(pc.floor.len())];
                let (cx, cy) = ((c.0 as f32 + 0.5) * FLOOR_CELL, (c.1 as f32 + 0.5) * FLOOR_CELL);
                let ang = rng.below(24) as f32 * std::f32::consts::PI / 12.0;
                let (s, k) = ang.sin_cos();
                // в системе детали: место, поворот и габарит каждой вещи (высота пока от главной вещи)
                let put = |n: usize| -> (V3, V3, Option<(V3, V3)>) {
                    let i = camp[n];
                    let pos = [cx + i.pos[0] * k + i.pos[1] * s, cy - i.pos[0] * s + i.pos[1] * k, i.pos[2]];
                    let rot = turn_rot(i.rot, ang);
                    (pos, rot, geoms[n].map(|g| world_box(g, pos, rot, i.sc)))
                };
                // большинство мест не годится: сначала только настил, остальное — если он лёг
                let mut set: Vec<(V3, V3, Option<(V3, V3)>)> = vec![([0.0; 3], [0.0; 3], None); camp.len()];
                for &n in &decks { set[n] = put(n); }
                // пол под помостом: почти везде есть и перепад не больше высоты его свай
                let mut zs = vec![];
                let mut lost = 0;
                for &n in &decks {
                    let Some(g) = models.get(&camp[n].id) else { continue };
                    for (a, b) in [(0.1, 0.1), (0.9, 0.1), (0.1, 0.9), (0.9, 0.9), (0.5, 0.5), (0.5, 0.1), (0.5, 0.9), (0.1, 0.5), (0.9, 0.5)] {
                        let l = [(g.min[0] + (g.max[0] - g.min[0]) * a) * camp[n].sc, (g.min[1] + (g.max[1] - g.min[1]) * b) * camp[n].sc];
                        let (s, k) = set[n].1[2].sin_cos();
                        match floor(set[n].0[0] + l[0] * k + l[1] * s, set[n].0[1] - l[0] * s + l[1] * k) { Some(z) => zs.push(z), None => lost += 1 }
                    }
                }
                // высокое основание (площадка святилища) в игре уходит краями в стены и в пол
                let tall = decks.iter().filter_map(|&n| set[n].2.map(|b| b.1[2] - b.0[2])).fold(f32::MAX, f32::min) > 48.0 && !decks.is_empty();
                if tall && lost * 3 > zs.len() * 2 || !tall && lost * 6 > zs.len() { continue; }
                let (lo, hi) = zs.iter().fold((f32::MAX, f32::MIN), |a, z| (a.0.min(*z), a.1.max(*z)));
                if !zs.is_empty() && hi - lo > if tall { 52.0 } else { 96.0 } { continue; }
                let top = decks.iter().filter_map(|&n| set[n].2.map(|b| b.0[2])).fold(f32::MIN, f32::max);
                for n in 0..camp.len() { if !decks.contains(&n) { set[n] = put(n); } }
                let on_deck = |x: f32, y: f32| decks.iter().any(|&n| {
                    let Some(g) = models.get(&camp[n].id) else { return false };
                    let (s, k) = set[n].1[2].sin_cos();
                    let (dx, dy) = ((x - set[n].0[0]) / camp[n].sc, (y - set[n].0[1]) / camp[n].sc);
                    let l = [dx * k - dy * s, dx * s + dy * k];
                    (0..2).all(|q| l[q] > g.min[q] && l[q] < g.max[q])
                });
                // снизу вверх: опора раньше того, что на ней
                let mut order: Vec<usize> = (0..camp.len()).collect();
                order.sort_by(|a, b| { let z = |n: usize| set[n].2.map_or(set[n].0[2], |b| b.0[2]); z(*a).total_cmp(&z(*b)) });
                let base = if zs.is_empty() { None } else if tall { Some(lo - 16.0 - top) } else { Some(hi + 4.0 - top) };
                // подвешено к главной вещи (колокол на раме): высота общая с ней, и без колокола место не годится. По краям
                // круга колокол бывает чуть в стороне от тонкой рамы
                let hung = |n: usize| mains.iter().copied().filter(|&m| m != n).find(|&m| set[m].2.zip(set[n].2).is_some_and(|(h, b)| {
                    let (x, y) = ((b.0[0] + b.1[0]) / 2.0, (b.0[1] + b.1[1]) / 2.0);
                    x > h.0[0] - 24.0 && x < h.1[0] + 24.0 && y > h.0[1] - 24.0 && y < h.1[1] + 24.0 && b.0[2] > h.0[2] + 16.0 && b.1[2] - b.0[2] >= 16.0 && b.1[2] < h.1[2] + 4.0 && b.1[2] > h.1[2] - 60.0
                }));
                let mut dz: Vec<Option<f32>> = vec![None; camp.len()];
                for &n in &order {
                    let (x, y) = set[n].2.map_or((set[n].0[0], set[n].0[1]), |b| ((b.0[0] + b.1[0]) / 2.0, (b.0[1] + b.1[1]) / 2.0));
                    // нет пола детали — там стена, хотя бы туда и заходил край площадки
                    if decks.contains(&n) { dz[n] = base; continue; }
                    if floor(x, y).is_none() { continue; }
                    if base.is_some() && (deck(&camp[n].id) || on_deck(x, y)) { dz[n] = base; continue; }
                    let Some(b) = set[n].2 else { dz[n] = dz[0].or(base); continue };
                    if let Some(m) = hung(n) { dz[n] = dz[m]; continue; }
                    let host = (0..camp.len()).filter(|&m| m != n && dz[m].is_some()).filter(|&m| set[m].2.is_some_and(|h| (n != 0 || (h.1[0] - h.0[0]) * (h.1[1] - h.0[1]) > (b.1[0] - b.0[0]) * (b.1[1] - b.0[1]) * 0.5) && x > h.0[0] && x < h.1[0] && y > h.0[1] && y < h.1[1] && b.0[2] > h.0[2] + 4.0 && b.0[2] < h.1[2] + 6.0)).max_by(|a, b| set[*a].2.map_or(0.0, |h| h.1[2]).total_cmp(&set[*b].2.map_or(0.0, |h| h.1[2])));
                    dz[n] = match host { Some(m) => dz[m], None => floor(x, y).map(|z| z - b.0[2]) };
                }
                // главная вещь стоит на полу вся, углом в стену не уходит
                if set[0].2.is_some_and(|b| [(b.0[0], b.0[1]), (b.0[0], b.1[1]), (b.1[0], b.0[1]), (b.1[0], b.1[1])].iter().any(|c| floor(c.0, c.1).is_none())) { continue; }
                // мелочь, попавшая к проёму, не ставится; главная вещь и настил к проёму не подходят (проверка ниже)
                let gates: Vec<&Socket> = pc.sockets.iter().enumerate().filter(|(j, _)| !plan.plugs.contains(&(at, *j))).map(|x| x.1).collect();
                for n in 1..camp.len() { if !decks.contains(&n) && gates.iter().any(|s| (s.pos[0] - set[n].0[0]).hypot(s.pos[1] - set[n].0[1]) < s.width * 0.5 + 64.0) { dz[n] = None; } }
                if (1..camp.len()).any(|n| dz[n].is_none() && hung(n).is_some_and(|m| m == 0 || dz[m].is_some())) { continue; }
                let kept = dz.iter().flatten().count();
                if dz[0].is_none() || kept < 4 || kept * 10 < camp.len() * 6 { continue; }
                // ровнее и полнее — лучше
                let score = kept as f32 / camp.len() as f32 - if zs.is_empty() { 0.0 } else { (hi - lo) / 300.0 } + rng.unit() * 0.15;
                if best.as_ref().is_some_and(|b| b.0 >= score) { continue; }
                let solid: Vec<(V3, V3)> = (0..camp.len()).filter(|&n| dz[n].is_some() && !decks.contains(&n)).filter_map(|n| set[n].2).filter(|b| b.1[2] - b.0[2] > 24.0).collect();
                let shut = |x: f32, y: f32| solid.iter().any(|b| x > b.0[0] - 16.0 && x < b.1[0] + 16.0 && y > b.0[1] - 16.0 && y < b.1[1] + 16.0);
                // проёмы не загорожены и до них можно дойти
                let gap = gates.iter().any(|s| (0..camp.len()).any(|n| dz[n].is_some() && ((s.pos[0] - set[n].0[0]).hypot(s.pos[1] - set[n].0[1]) < s.width * 0.5 + 64.0
                    || tall && decks.contains(&n) && set[n].2.is_some_and(|b| s.pos[0] > b.0[0] - 32.0 && s.pos[0] < b.1[0] + 32.0 && s.pos[1] > b.0[1] - 32.0 && s.pos[1] < b.1[1] + 32.0))));
                if gap || !stays_open(plan, pieces, at, &shut) { continue; }
                let v = (0..camp.len()).filter_map(|n| dz[n].map(|d| {
                    let w = rot_cw([set[n].0[0], set[n].0[1], set[n].0[2] + d], p.q);
                    Place { id: camp[n].id.clone(), pos: [origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2]], rot: turn_rot(set[n].1, quarter_rad(p.q)), sc: camp[n].sc, kind: PlaceKind::Decor, dest: None, grp: CAMP_GRP }
                })).collect();
                best = Some((score, at, v));
            }
        }
        if best.is_some() { break; }
    }
    best.map(|b| (b.1, b.2))
}

/// гроздья кристаллов (`theme_cluster`): у стены, в разных деталях, грибы у подножия и свет; где уже что-то стоит, не растут
pub fn free_clusters(plan: &FreePlan, pieces: &[FreePiece], clusters: &[Cluster], models: &HashMap<String, Geom>, places: &[Place], lights: bool, origin: V3, seed: u64, round: u32) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    if clusters.is_empty() { return out; }
    let mut rng = Rng::new(seed ^ 0xC757 ^ (round as u64) << 24);
    let busy: Vec<(V3, V3)> = places.iter().filter(|p| p.kind == PlaceKind::Decor && !p.id.starts_with("flora_")).filter_map(|p| models.get(&p.id).filter(|g| !g.is_empty()).map(|g| world_box(g, p.pos, p.rot, p.sc))).collect();
    // где гроздь уже есть (из снимка игры или прошлого раза)
    let grown = |i: usize, id: &str| { let p = &plan.placed[i]; let pc = &pieces[p.piece]; let c = rot_cw([(pc.min[0] + pc.max[0]) / 2.0, (pc.min[1] + pc.max[1]) / 2.0, 0.0], p.q); let r = (pc.max[0] - pc.min[0]).max(pc.max[1] - pc.min[1]) * 0.5;
        places.iter().any(|q| q.id == id && (q.pos[0] - origin[0] - p.pos[0] - c[0]).abs() < r && (q.pos[1] - origin[1] - p.pos[1] - c[1]).abs() < r) };
    for (ci, cl) in clusters.iter().enumerate() {
        let mut spots: Vec<usize> = plan.alive().filter(|(i, p)| plan.exit.is_none_or(|e| e.0 != *i) && pieces[p.piece].floor.len() >= 30 && !grown(*i, &cl.ids[0])).map(|(i, _)| i).collect();
        let have = places.iter().filter(|p| p.grp & super::interior::TOP == 0 && p.grp >= CLUSTER_GRP && p.grp < FILL_GRP && p.id == cl.ids[0]).map(|p| p.grp).collect::<std::collections::HashSet<_>>().len();
        let want = ((plan.alive().count() as f32 * cl.per).round() as usize).max(1).saturating_sub(have);
        rng.shuffle(&mut spots);
        for (n, &i) in spots.iter().take(want).enumerate() {
            let p = &plan.placed[i];
            let pc = &pieces[p.piece];
            let cells: HashMap<(i32, i32), f32> = pc.floor.iter().map(|c| ((c.0, c.1), c.2)).collect();
            let floor = |x: f32, y: f32| cells.get(&((x / FLOOR_CELL).floor() as i32, (y / FLOOR_CELL).floor() as i32)).copied();
            let near_gap = |x: f32, y: f32| pc.sockets.iter().enumerate().any(|(k, s)| !plan.plugs.contains(&(i, k)) && (s.pos[0] - x).hypot(s.pos[1] - y) < s.width * 0.5 + 64.0);
            let world = |l: V3| { let w = rot_cw(l, p.q); [origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2]] };
            let taken = |w: V3, r: f32| busy.iter().any(|b| w[0] > b.0[0] - r && w[0] < b.1[0] + r && w[1] > b.0[1] - r && w[1] < b.1[1] + r && w[2] < b.1[2] && w[2] + 160.0 > b.0[2]);
            let edge: Vec<(f32, f32, f32)> = pc.floor.iter().filter(|c| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| !cells.contains_key(&(c.0 + d.0, c.1 + d.1))))
                .map(|c| ((c.0 as f32 + 0.5) * FLOOR_CELL, (c.1 as f32 + 0.5) * FLOOR_CELL, c.2)).filter(|c| !near_gap(c.0, c.1)).collect();
            if edge.is_empty() { continue; }
            let r = cl.ids.iter().filter_map(|id| models.get(id)).map(|g| (g.max[0] - g.min[0]).min(g.max[1] - g.min[1]) * 0.25 * cl.sc).fold(24.0, f32::max);
            let grp = CLUSTER_GRP + (round << 20) + (ci as u32) * 4096 + n as u32;
            for _ in 0..24 {
                let c = edge[rng.below(edge.len())];
                if taken(world([c.0, c.1, c.2]), r) || !stays_open(plan, pieces, i, &|x, y| (x - c.0).hypot(y - c.1) < r * 2.0) { continue; }
                // первый стоит почти прямо, соседи клонятся сильнее
                let mut at: Vec<(f32, f32)> = vec![];
                for k in 0..1 + rng.below(3) {
                    let e = if k == 0 { c } else {
                        let near: Vec<&(f32, f32, f32)> = edge.iter().filter(|e| { let d = (e.0 - c.0).hypot(e.1 - c.1); d > r && d < r * 3.5 && (e.2 - c.2).abs() < 64.0 && !at.iter().any(|a| (a.0 - e.0).hypot(a.1 - e.1) < r) && !taken(world([e.0, e.1, e.2]), r) }).collect();
                        if near.is_empty() { break; }
                        *near[rng.below(near.len())]
                    };
                    at.push((e.0, e.1));
                    let lean = if k == 0 { 0.35 } else { 0.6 };
                    let id = cl.ids[rng.below(cl.ids.len())].clone();
                    let rot = [(rng.unit() - 0.5) * 2.0 * lean, (rng.unit() - 0.5) * 2.0 * lean, rng.unit() * std::f32::consts::TAU];
                    let mut pos = world([e.0, e.1, e.2]);
                    // основание целиком в полу: у наклонённого кристалла один его край иначе приподнят
                    if let Some(g) = models.get(&id).filter(|g| !g.is_empty()) {
                        let m = obj_matrix(pos, rot, cl.sc);
                        let low = g.min[2] + (g.max[2] - g.min[2]) * 0.03;
                        let up = g.tris.iter().flatten().filter(|v| v[2] <= low).map(|v| {
                            let w = xform_point(&m, *v);
                            let l = rot_cw([w[0] - origin[0] - p.pos[0], w[1] - origin[1] - p.pos[1], 0.0], (4 - p.q) % 4);
                            w[2] - (floor(l[0], l[1]).unwrap_or(e.2).min(e.2 + 64.0) + origin[2] + p.pos[2])
                        }).fold(0.0, f32::max);
                        pos[2] -= up.min(160.0) + 6.0;
                    }
                    out.push(Place { id, pos, rot, sc: cl.sc, kind: PlaceKind::Decor, dest: None, grp });
                }
                let mut feet: Vec<(f32, f32)> = vec![];
                if !cl.foot.is_empty() {
                    for _ in 0..3 + rng.below(4) {
                        for _ in 0..8 {
                            let (a, d) = (rng.unit() * std::f32::consts::TAU, r * (0.9 + rng.unit() * 1.8));
                            let (x, y) = (c.0 + a.cos() * d, c.1 + a.sin() * d);
                            let Some(z) = floor(x, y) else { continue };
                            if near_gap(x, y) || (z - c.2).abs() > 64.0 || at.iter().any(|q| (q.0 - x).hypot(q.1 - y) < r * 0.8) || feet.iter().any(|q| (q.0 - x).hypot(q.1 - y) < 36.0) { continue; }
                            feet.push((x, y));
                            let id = cl.foot[rng.below(cl.foot.len())].clone();
                            let sc = 0.8 + rng.unit() * 0.4;
                            let low = models.get(&id).filter(|g| !g.is_empty()).map_or(0.0, |g| g.min[2] * sc);
                            out.push(Place { id, pos: world([x, y, z - low]), rot: [0.0, 0.0, rng.unit() * std::f32::consts::TAU], sc, kind: PlaceKind::Decor, dest: None, grp });
                            break;
                        }
                    }
                }
                if lights && !cl.light.is_empty() { out.push(Place { id: cl.light.clone(), pos: world([c.0, c.1, c.2 + 96.0]), rot: [0.0; 3], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp }); }
                break;
            }
        }
    }
    out
}

/// места темы — по группе на каждое; гроздья — между россыпью и наполнением
pub const CAMP_GRP: u32 = 9_000_000;
/// кладки (`theme_nest`) и свисающее со свода (`theme_hang`)
pub const NEST_GRP: u32 = 0x4800_0000;
pub const HANG_GRP: u32 = 0x4900_0000;
/// жилы (`theme_vein`) со своим светом и рельсы (`theme_rail`): проверка их не трогает, а мешающее им убирает
pub const VEIN_GRP: u32 = 0x4A00_0000;
pub const RAIL_GRP: u32 = 0x4B00_0000;
pub const CLUSTER_GRP: u32 = 0x5000_0000;

/// группы россыпи и наполнения — от этого числа: проверка обстановки разбирает их последними, и при наложении уходят
/// они, а не вещи из снимков игры
pub const LAST_GRP: u32 = 0x4000_0000;
pub const FILL_GRP: u32 = 0x6000_0000;

/// пустые тупики и залы: сколько клеток пола (32×32) у детали, чтобы её обставлять, и с какой площади она зал
const FILL_MIN: usize = 40;
const FILL_HALL: usize = 260;

/// открытые проёмы детали плана: не заглушки. Дверь выхода и дверь на другой уровень — тоже проход
pub fn open_ends(plan: &FreePlan, pieces: &[FreePiece], at: usize) -> usize {
    pieces[plan.placed[at].piece].sockets.len() - plan.plugs.iter().filter(|p| p.0 == at).count()
}

/// детали, которые не должны быть пустыми: тупики и большие залы пещеры
pub fn fill_spots(kit: &KitDef, plan: &FreePlan, pieces: &[FreePiece]) -> Vec<usize> {
    plan.alive().filter(|(i, p)| {
        let n = pieces[p.piece].floor.len();
        // вход в пещеру — не тупик: он и в игре пустой
        plan.exit.is_none_or(|e| e.0 != *i) && !kit.start.iter().any(|s| pat_match(s, &pieces[p.piece].id)) && (n >= FILL_HALL || n >= FILL_MIN && open_ends(plan, pieces, *i) <= 1)
    }).map(|(i, _)| i).collect()
}

/// заметная вещь: не свет, не звук, не лианы и не сам камень пещеры
pub fn counts_as_real(id: &str) -> bool {
    !(id.starts_with("light_") || id.starts_with("sound_") || id.contains("vine") || id.contains("ivy") || id.contains("cavern_beam") || id.contains("cave_plant") || id.contains("_rock_") && !id.starts_with("rock_") || id.contains("boulder"))
}

/// сколько заметных вещей стоит в детали плана
fn real_in(plan: &FreePlan, pieces: &[FreePiece], i: usize, places: &[Place], origin: V3, real: &dyn Fn(&str) -> bool) -> usize {
    let p = &plan.placed[i];
    let pc = &pieces[p.piece];
    // габарит детали в мире
    let c = [rot_cw(pc.min, p.q), rot_cw(pc.max, p.q)];
    let (x0, x1) = (c[0][0].min(c[1][0]) + p.pos[0] + origin[0], c[0][0].max(c[1][0]) + p.pos[0] + origin[0]);
    let (y0, y1) = (c[0][1].min(c[1][1]) + p.pos[1] + origin[1], c[0][1].max(c[1][1]) + p.pos[1] + origin[1]);
    let (z0, z1) = (pc.min[2] + p.pos[2] + origin[2], pc.max[2] + p.pos[2] + origin[2]);
    places.iter().filter(|d| d.kind == PlaceKind::Decor && real(&d.id) && d.pos[0] > x0 && d.pos[0] < x1 && d.pos[1] > y0 && d.pos[1] < y1 && d.pos[2] > z0 - 16.0 && d.pos[2] < z1).count()
}

/// тупики и залы без единой заметной вещи (для проверки)
#[cfg(test)]
pub fn empty_spots(kit: &KitDef, plan: &FreePlan, pieces: &[FreePiece], places: &[Place], origin: V3, real: &dyn Fn(&str) -> bool) -> (usize, Vec<String>) {
    let s = fill_spots(kit, plan, pieces);
    (s.len(), s.iter().filter(|&&i| real_in(plan, pieces, i, places, origin, real) == 0).map(|&i| pieces[plan.placed[i].piece].id.clone()).collect())
}

/// наполнение: в тупиках и залах, где после проверки меньше трёх заметных вещей, — кучка предметов темы у стены
#[allow(clippy::too_many_arguments)]
pub fn free_fill(kit: &KitDef, plan: &FreePlan, pieces: &[FreePiece], ids: &[String], models: &HashMap<String, Geom>, real: &dyn Fn(&str) -> bool, places: &[Place], origin: V3, seed: u64, round: u32, clutch: bool, sparse: bool) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    if ids.is_empty() { return out; }
    let mut rng = Rng::new(seed ^ 0xF111 ^ (round as u64) << 20);
    let mut at: Vec<(V3, f32)> = vec![];
    for i in fill_spots(kit, plan, pieces) {
        let p = &plan.placed[i];
        let pc = &pieces[p.piece];
        let have = real_in(plan, pieces, i, places, origin, real);
        if have >= if round == 0 && !sparse { 3 } else { 1 } { continue; }
        let cells: HashMap<(i32, i32), f32> = pc.floor.iter().map(|c| ((c.0, c.1), c.2)).collect();
        // не у проёма; в маленьком тупике — хотя бы не в самом проёме. Заложенный проём — та же стена
        let near_gap = |x: f32, y: f32, m: f32| pc.sockets.iter().enumerate().any(|(k, s)| !plan.plugs.contains(&(i, k)) && (s.pos[0] - x).hypot(s.pos[1] - y) < s.width * 0.5 + m);
        // клетки у стены и направление от неё: среднее направление на соседние клетки пола
        let edges = |m: f32| -> Vec<(f32, f32, f32, [f32; 2])> { pc.floor.iter().filter_map(|&(i, j, z)| {
            let (x, y) = ((i as f32 + 0.5) * FLOOR_CELL, (j as f32 + 0.5) * FLOOR_CELL);
            if near_gap(x, y, m) { return None; }
            let (mut d, mut n) = ([0.0f32; 2], 0);
            for a in -2..=2 { for b in -2..=2 { if cells.get(&(i + a, j + b)).is_some_and(|h| (h - z).abs() < 40.0) { d[0] += a as f32; d[1] += b as f32; n += 1; } } }
            let l = d[0].hypot(d[1]);
            (n >= 8 && l > 6.0).then(|| (x, y, z, [d[0] / l, d[1] / l]))
        }).collect() };
        let mut edge = edges(96.0);
        if edge.len() < 6 { edge = edges(0.0); }
        if edge.is_empty() {
            // узкий косой ход: у стены ровного места нет — любая клетка пола не в проёме
            edge = pc.floor.iter().map(|&(i, j, z)| ((i as f32 + 0.5) * FLOOR_CELL, (j as f32 + 0.5) * FLOOR_CELL, z, [0.0, 0.0])).filter(|c| !near_gap(c.0, c.1, 0.0)).collect();
        }
        if edge.is_empty() { continue; }
        if std::env::var_os("MFRCS_SETTLE_DBG").is_some() { eprintln!("наполнить {} (раунд {round}): пола {}, мест {}, есть {have}, деталь {:?}..{:?} на {:?}", pc.id, pc.floor.len(), edge.len(), pc.min, pc.max, p.pos); }
        // в рудных шахтах ящиков мало: главное там — жилы
        let want = if sparse { 2 + rng.below(3) } else { (3 + pc.floor.len() / 160).min(7) };
        let mut put = 0;
        // яйца лежат кладкой, а не поодиночке: кружок вокруг места у стены
        if clutch {
            let Some(g) = models.get(&ids[0]).filter(|g| !g.is_empty()) else { continue };
            let mut best: Vec<V3> = vec![];
            for _ in 0..24 {
                let s = edge[rng.below(edge.len())];
                let c = [s.0 + s.3[0] * 96.0, s.1 + s.3[1] * 96.0];
                let turn = rng.unit() * std::f32::consts::TAU;
                let v: Vec<V3> = (0..5).filter_map(|k| {
                    let a = turn + k as f32 * std::f32::consts::TAU / 5.0;
                    let (x, y) = (c[0] + a.cos() * 72.0, c[1] + a.sin() * 72.0);
                    let z = *cells.get(&((x / FLOOR_CELL).floor() as i32, (y / FLOOR_CELL).floor() as i32))?;
                    let w = rot_cw([x, y, z], p.q);
                    let pos = [origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2] - g.min[2]];
                    ((z - s.2).abs() < 72.0 && !places.iter().any(|o| (o.pos[0] - pos[0]).hypot(o.pos[1] - pos[1]) < 72.0 && (o.pos[2] - pos[2]).abs() < 96.0)).then_some(pos)
                }).collect();
                if v.len() > best.len() { best = v; }
                if best.len() == 5 { break; }
            }
            for (n, pos) in best.into_iter().enumerate() { out.push(Place { id: ids[0].clone(), pos, rot: [0.0, 0.0, rng.unit() * std::f32::consts::TAU], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp: FILL_GRP + (round << 24) + (i as u32) * 16 + n as u32 }); }
            continue;
        }
        // две кучки: в разных местах стены
        let mut seat = edge[rng.below(edge.len())];
        for k in 0..want {
            if k == want / 2 + 1 { seat = edge[rng.below(edge.len())]; }
            let id = &ids[rng.below(ids.len())];
            let Some(g) = models.get(id).filter(|g| !g.is_empty()) else { continue };
            let r = (g.max[0] - g.min[0]).max(g.max[1] - g.min[1]) * 0.5;
            let near: Vec<&(f32, f32, f32, [f32; 2])> = edge.iter().filter(|e| (e.0 - seat.0).hypot(e.1 - seat.1) < 176.0 && (e.2 - seat.2).abs() < 64.0).collect();
            for _ in 0..16 {
                let e = near[rng.below(near.len())];
                // от края пола внутрь на полразмера: спиной к стене, но не в ней
                let step = (r - 8.0).clamp(0.0, 96.0) + rng.range(0, 10) as f32;
                let (x, y) = (e.0 + e.3[0] * step, e.1 + e.3[1] * step);
                let Some(&z) = cells.get(&((x / FLOOR_CELL).floor() as i32, (y / FLOOR_CELL).floor() as i32)) else { continue };
                let w = rot_cw([x, y, z], p.q);
                let pos = [origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2] - g.min[2]];
                if at.iter().any(|(q, s)| (q[0] - pos[0]).hypot(q[1] - pos[1]) < (r + s) * 0.9 && (q[2] - pos[2]).abs() < 192.0) { continue; }
                at.push((pos, r));
                out.push(Place { id: id.clone(), pos, rot: [0.0, 0.0, rng.unit() * std::f32::consts::TAU], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp: FILL_GRP + (round << 24) + (i as u32) * 16 + put });
                put += 1;
                break;
            }
        }
    }
    out
}

/// центры и повороты деталей для обстановки
pub fn free_spots(plan: &FreePlan, pieces: &[FreePiece], origin: V3) -> Vec<(String, V3, usize)> {
    plan.alive().flat_map(|(_, p)| {
        let pc = &pieces[p.piece];
        let one = [(pc.id.clone(), [0.0f32; 3], 0usize)];
        let list: Vec<(String, V3, usize)> = if pc.parts.is_empty() { one.to_vec() } else { pc.parts.clone() };
        list.into_iter().map(move |(id, off, tq)| { let o = rot_cw(off, p.q); (id, [origin[0] + p.pos[0] + o[0], origin[1] + p.pos[1] + o[1], origin[2] + p.pos[2] + o[2]], (p.q + tq) % 4) })
    }).collect()
}

/// габарит плана в плоскости (для схемы)
pub fn free_bounds(plan: &FreePlan, pieces: &[FreePiece], level: Option<usize>) -> Option<([f32; 2], [f32; 2])> {
    let mut b: Option<([f32; 2], [f32; 2])> = None;
    for (_, p) in plan.alive() {
        if level.is_some_and(|l| p.level != l && !(pieces[p.piece].is_stair() && p.level + 1 == l)) { continue; }
        let pc = &pieces[p.piece];
        for c in [[pc.min[0], pc.min[1]], [pc.max[0], pc.max[1]], [pc.min[0], pc.max[1]], [pc.max[0], pc.min[1]]] {
            let w = rot_cw([c[0], c[1], 0.0], p.q);
            let (x, y) = (p.pos[0] + w[0], p.pos[1] + w[1]);
            b = Some(match b { None => ([x, y], [x, y]), Some((lo, hi)) => ([lo[0].min(x), lo[1].min(y)], [hi[0].max(x), hi[1].max(y)]) });
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// коробка-коридор: пол и стены по краям, проёмы на сторонах из списка
    fn corridor(len: f32, open: &[usize]) -> Geom {
        let h = len / 2.0;
        let mut g = Geom::default();
        let quad = |g: &mut Geom, a: V3, b: V3, c: V3, d: V3| { g.add_tri([a, b, c]); g.add_tri([a, c, d]); };
        quad(&mut g, [-h, -h, 0.0], [h, -h, 0.0], [h, h, 0.0], [-h, h, 0.0]);
        quad(&mut g, [-h, -h, 200.0], [h, -h, 200.0], [h, h, 200.0], [-h, h, 200.0]);
        for side in 0..4 {
            // стена: целиком или с проёмом посередине шириной 128
            let (dx, dy) = (DIRS[side].0 as f32, DIRS[side].1 as f32);
            let along = |t: f32| if side % 2 == 0 { [t, dy * h] } else { [dx * h, t] };
            let mut wall = |g: &mut Geom, t0: f32, t1: f32| {
                let (a, b) = (along(t0), along(t1));
                quad(g, [a[0], a[1], 0.0], [b[0], b[1], 0.0], [b[0], b[1], 200.0], [a[0], a[1], 200.0]);
            };
            if open.contains(&side) { wall(&mut g, -h, -64.0); wall(&mut g, 64.0, h); } else { wall(&mut g, -h, h); }
        }
        g
    }

    fn kit() -> KitDef { KitDef { key: "t".into(), free: true, pieces: vec!["*".into()], ..Default::default() } }

    #[test]
    fn sockets_are_found_on_open_sides() {
        let s = sockets(&corridor(256.0, &[0, 2]));
        assert_eq!(s.len(), 2, "{s:?}");
        assert!(s.iter().all(|x| (x.width - 128.0).abs() <= 16.0 && x.pos[0].abs() <= 8.0 && x.floor.abs() < 1.0));
    }

    #[test]
    fn free_dungeons_connect_without_overlap() {
        let k = kit();
        let geoms = vec![("hall".to_string(), corridor(256.0, &[0, 2])), ("corner".into(), corridor(256.0, &[0, 1])), ("t".into(), corridor(256.0, &[0, 1, 2])),
            ("x".into(), corridor(256.0, &[0, 1, 2, 3])), ("end".into(), corridor(256.0, &[2])), ("long".into(), corridor(512.0, &[0, 2]))];
        let pieces = make_free_pieces(&k, &geoms);
        for seed in 0..40 {
            let plan = free_generate(&FreeParams { count: 20, levels: 1, branch: 0.4, dead_ends: 0.2, seed, per_level: vec![], room: false, room_size: [0; 4] }, &pieces, &Joints::default(), &k).unwrap_or_else(|e| panic!("{seed}: {e}"));
            let alive: Vec<_> = plan.alive().collect();
            assert!(alive.len() >= 10);
            // все проёмы закрыты: у каждого проёма есть деталь, пристыкованная к нему, или он вход
            for (i, p) in &alive {
                for s in 0..pieces[p.piece].sockets.len() {
                    let used = p.entry == Some(s) || alive.iter().any(|(_, c)| c.parent == Some((*i, s)));
                    assert!(used || plan.exit == Some((*i, s)) || plan.plugs.contains(&(*i, s)), "{seed}: открытый проём");
                }
            }
            // детали не стоят друг в друге: центры разных деталей не совпадают
            for a in 0..alive.len() { for b in a + 1..alive.len() {
                let (pa, pb) = (alive[a].1.pos, alive[b].1.pos);
                assert!((pa[0] - pb[0]).abs() + (pa[1] - pb[1]).abs() > 1.0, "{seed}: две детали в одной точке");
            } }
        }
    }

    /// настоящие свободные стили: сборка без врезаний, все проёмы закрыты, картинки сверху (MFRCS_KIT_OUT)
    #[test]
    #[ignore = "нужны Morrowind.esm и NIF (MFRCS_AUDIT_DATA — папка Data Files)"]
    fn real_free_kits_build() {
        let data = std::path::PathBuf::from(std::env::var("MFRCS_AUDIT_DATA").unwrap());
        let outdir = std::path::PathBuf::from(std::env::var("MFRCS_KIT_OUT").unwrap());
        let only = std::env::var("MFRCS_KIT").unwrap_or_default();
        let mw = mfrcs::core::PluginFile::open(data.join("Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap();
        let mut mesh_of: HashMap<String, String> = HashMap::new();
        for i in 0..mw.recs.len() {
            if mw.recs[i].tag != *b"STAT" { continue; }
            let Ok(v) = mw.record_json(i) else { continue };
            if let (Some(id), Some(m)) = (v["id"].as_str(), v["mesh"].as_str()) { mesh_of.insert(id.to_lowercase(), m.to_lowercase()); }
        }
        // ячейки игры: объекты (ID, точка, поворот)
        let mut cells: Vec<Vec<SeenRef>> = vec![];
        for i in 0..mw.recs.len() {
            if mw.recs[i].tag != *b"CELL" { continue; }
            let Ok(v) = mw.record_json(i) else { continue };
            let Some(refs) = v["references"].as_array() else { continue };
            let f3 = |x: &serde_json::Value| -> V3 { let a = x.as_array(); let g = |k: usize| a.and_then(|a| a.get(k)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32; [g(0), g(1), g(2)] };
            cells.push(refs.iter().filter(|r| !r["deleted"].as_bool().unwrap_or(false)).map(|r| SeenRef { id: r["id"].as_str().unwrap_or("").to_lowercase(), tag: *b"STAT",
                pos: f3(&r["translation"]), rot: f3(&r["rotation"]), sc: r["scale"].as_f64().unwrap_or(1.0) as f32, script: false, to: None }).collect());
        }
        let mut report = String::new();
        for kit in parse_kits(DEFAULT_KITS).into_iter().filter(|k| k.free && (only.is_empty() || k.key == only)) {
            let mut ids: Vec<&String> = mesh_of.keys().filter(|k| kit.wants(k)).collect();
            ids.sort();
            let geoms: Vec<(String, Geom)> = ids.iter().filter_map(|id| {
                let path = data.join("Meshes").join(mesh_of.get(*id)?.replace('\\', "/"));
                Some(((*id).clone(), Geom::from_parts(&crate::app::nifview::extract(&std::fs::read(path).ok()?, false).ok()?)))
            }).collect();
            if geoms.is_empty() { report += &format!("[{}] нет NIF\n", kit.key); continue; }
            let pieces = make_free_pieces(&kit, &geoms);
            let mut pieces = pieces;
            let mut joints = learn_free(&kit, &mut pieces, &cells);
            add_tile_rooms(&kit, &mut pieces, &mut joints);
            add_chambers(&kit, &mut pieces, &mut joints, &cells);
            let socks: usize = pieces.iter().map(|p| p.sockets.len()).sum();
            let cover = (0..pieces.len()).flat_map(|i| (0..pieces[i].sockets.len()).map(move |s| (i, s))).filter(|k| joints.m.contains_key(k)).count();
            report += &format!("[{}] NIF {}, деталей {} (лестниц {}), стыков {}, проёмов со стыками {cover} из {socks}\n", kit.key, geoms.len(), pieces.len(), pieces.iter().filter(|p| p.is_stair()).count(), joints.count());
            report += &format!("  стены-заглушки: {:?}\n", { let mut w: Vec<_> = joints.walls.iter().collect(); w.sort_by_key(|x| *x.0); w });
            for (i, p) in pieces.iter().enumerate() {
                let miss: Vec<usize> = (0..p.sockets.len()).filter(|s| !joints.m.contains_key(&(i, *s))).collect();
                if !miss.is_empty() { report += &format!("    без стыков: {} {:?} из {}\n", p.id, miss, p.sockets.len()); }
                if std::env::var("MFRCS_JDUMP").is_ok() {
                    report += &format!("    {} {:?}..{:?}\n", p.id, p.min, p.max);
                    for (si, s) in p.sockets.iter().enumerate() {
                        let j: Vec<String> = joints.m.get(&(i, si)).map(|v| v.iter().map(|x| format!("{}#{} {:?} q{}", pieces[x.0].id, x.1, x.2, x.3)).collect()).unwrap_or_default();
                        report += &format!("      #{si} {s:?} -> {}\n", j.join("; "));
                    }
                }
            }
            let (mut ok, mut fail) = (0, 0);
            for seed in 0..10u64 {
                let levels = if seed % 2 == 1 { 3 } else { 1 };
                let fp = FreeParams { count: 24, levels, branch: 0.35, dead_ends: 0.2, seed, per_level: vec![], room: false, room_size: [0; 4] };
                match free_generate(&fp, &pieces, &joints, &kit) {
                    Ok(plan) => {
                        ok += 1;
                        let n = plan.alive().count();
                        let lv: std::collections::BTreeSet<usize> = plan.alive().map(|(_, p)| p.level).collect();
                        report += &format!("  зерно {seed} уровней {levels}: деталей {n}, уровни {lv:?}, заглушек {}, дверей-переходов {}\n", plan.plugs.len(), plan.links.len());
                        if seed < 4 { draw(&outdir.join(format!("free_{}_{seed}.ppm", kit.key)), &plan, &pieces); }
                    }
                    Err(e) => { fail += 1; report += &format!("  зерно {seed} уровней {levels}: {e}\n"); }
                }
            }
            report += &format!("  удачно {ok}, неудач {fail}\n");
            // комната: зал с выходом, прочие проёмы закрыты
            for seed in 0..3u64 {
                let fp = FreeParams { count: 24, levels: 1, branch: 0.35, dead_ends: 0.2, seed, per_level: vec![], room: true, room_size: [4, 3, 3, 5] };
                match free_generate(&fp, &pieces, &joints, &kit) {
                    Ok(plan) => {
                        let ids: Vec<&str> = plan.alive().map(|(_, p)| pieces[p.piece].id.as_str()).collect();
                        report += &format!("  комната {seed}: {ids:?}, заглушек {}, выход {}\n", plan.plugs.len(), plan.exit.is_some());
                        if seed == 0 { draw(&outdir.join(format!("room_{}.ppm", kit.key)), &plan, &pieces); }
                    }
                    Err(e) => report += &format!("  комната {seed}: {e}\n"),
                }
            }
        }
        std::fs::write(outdir.join("report_free.txt"), &report).unwrap();
        println!("{report}");
    }

    /// схема сверху: пол деталей, цвет — уровень
    fn draw(path: &std::path::Path, plan: &FreePlan, pieces: &[FreePiece]) {
        let Some((lo, hi)) = free_bounds(plan, pieces, None) else { return };
        let px = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / 800.0).max(4.0);
        let (w, h) = (((hi[0] - lo[0]) / px) as usize + 4, ((hi[1] - lo[1]) / px) as usize + 4);
        let mut img = vec![[20u8, 20, 20]; w * h];
        let cols = [[200u8, 190, 150], [120, 170, 220], [220, 130, 120], [140, 210, 140], [210, 160, 230], [230, 210, 110]];
        for (_, p) in plan.alive() {
            let c = cols[p.level % cols.len()];
            let k = (FLOOR_CELL / px).ceil() as i32;
            for f in &pieces[p.piece].floor {
                let v = rot_cw([(f.0 as f32 + 0.5) * FLOOR_CELL, (f.1 as f32 + 0.5) * FLOOR_CELL, 0.0], p.q);
                let (x, y) = (((p.pos[0] + v[0] - lo[0]) / px) as i32, h as i32 - 2 - ((p.pos[1] + v[1] - lo[1]) / px) as i32);
                for dy in -k / 2..=k / 2 { for dx in -k / 2..=k / 2 {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h { img[yy as usize * w + xx as usize] = c; }
                } }
            }
        }
        let mut mark = |s: &Socket, c: [u8; 3]| {
            let (x, y) = (((s.pos[0] - lo[0]) / px) as i32, h as i32 - 2 - ((s.pos[1] - lo[1]) / px) as i32);
            for dy in -3..=3 { for dx in -3..=3 { let (xx, yy) = (x + dx, y + dy); if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h { img[yy as usize * w + xx as usize] = c; } } }
        };
        if let Some((a, s)) = plan.exit { mark(&world_socket(pieces, &plan.placed[a], s), [60, 230, 90]); }
        for &(a, s) in &plan.plugs { mark(&world_socket(pieces, &plan.placed[a], s), [230, 50, 50]); }
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for c in img { out.extend_from_slice(&c); }
        std::fs::write(path, out).unwrap();
    }

}
