//! Свободная сборка интерьера: детали не на сетке (двемерские коридоры, пещеры, гробницы Велоти) стыкуются
//! проёмами на краях габарита (`sockets`): новая деталь ставится так, чтобы её проём совпал с открытым
//! проёмом уже поставленной, и не должна врезаться в соседей. Лестницы и спуски (проёмы на разной высоте)
//! переводят сборку на следующий уровень.

use super::interior::*;
use super::r3math::V3;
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
    for t in &g.tris {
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
    let mut new_j: Vec<((usize, usize), (usize, usize, V3, usize))> = vec![];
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
                let k = base + added.len();
                let mut sockets = vec![];
                let mut my_j: Vec<((usize, usize), (usize, usize, V3, usize))> = vec![];
                for &(ti, pos, q, side) in &door_tiles {
                    for (si, s) in pieces[ti].sockets.iter().enumerate() {
                        let r = rot_socket(s, q);
                        if r.side != side || door_sock(pieces, ti) != Some(si) { continue; }
                        let cs = sockets.len();
                        sockets.push(Socket { side: r.side, pos: [r.pos[0] + pos[0], r.pos[1] + pos[1]], width: r.width, floor: r.floor + pos[2] });
                        for &(nb, nbs, off, dq) in joints.m.get(&(ti, si)).into_iter().flatten() {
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
                }
                if sockets.len() != sides_v.len() { continue; }
                new_j.extend(my_j);
                // габарит, столбцы и пол — из плиток
                let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
                let mut cols: [Vec<(i32, i32, f32, f32)>; 4] = Default::default();
                let mut floor = vec![];
                for &(ti, pos, q) in &tiles {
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
                added.push(FreePiece { id: format!("tiles_{w}x{h}_{v}"), sockets, min: mn, max: mx, cols, floor, with: vec![], weight: 2.0, parts, size: (w, h), part_only: false });
            }
        }
    }
    pieces.extend(added);
    for (key, val) in new_j { joints.m.entry(key).or_default().push(val); }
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
    let flat: Vec<usize> = (0..pieces.len()).filter(|&i| usable(i) && (kit.one_level || !pieces[i].is_stair()) && pieces[i].sockets.len() >= 2).collect();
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
    for _attempt in 0..tries {
        match try_build(p, pieces, joints, kit, &stairs, &flat, &caps, &starts, count, levels, door_levels, &mut rng) {
            Ok(plan) => {
                good += 1;
                // заглушка на проёме, который без щели не закрыть, — как десять обычных
                let score = |pl: &FreePlan| pl.plugs.len() + 10 * pl.plugs.iter().filter(|&&(a, s)| joints.unsealed.contains(&(pl.placed[a].piece, s))).count();
                if best.as_ref().is_none_or(|b| score(&plan) < score(b)) { best = Some(plan); }
                if best.as_ref().is_some_and(|b| b.plugs.is_empty()) || good >= 24 { break; }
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
    let total = |plan: &FreePlan| plan.placed.iter().filter(|p| !p.removed).count();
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
        // случайный порядок с учётом веса: частые в игре детали берутся чаще
        let mut keyed: Vec<(f32, usize)> = pool.iter().map(|&pi| (rng.unit().powf(1.0 / pieces[pi].weight.max(0.01)), pi)).collect();
        keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
        let pool: Vec<usize> = keyed.into_iter().map(|k| k.1).collect();
        let mut done = false;
        'try_pieces: for &pi in &pool {
            let mut opts = fits_at(pieces, joints, &plan.placed[o.at], o.sock, pi);
            rng.shuffle(&mut opts);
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
                        caps.iter().any(|&ci| fits_at(pieces, joints, &tmp, si, ci).into_iter().any(|(cq, cp, _)| {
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
                    else if d.abs() < STAIR_DROP || kit.one_level { open.push(Open { at: k, sock: si, level: cur }); }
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
        rng.shuffle(&mut pool);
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
        for (id, off, fq) in kit.fixed_of(&pc.id).into_iter().flatten() {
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

/// россыпь (`scatter` стиля): у стен — на клетках пола у края, со случайным поворотом; плотность обстановки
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

/// множит число. Свои группы: врезаться в обстановку не дают проверки settle
pub fn free_scatter(plan: &FreePlan, pieces: &[FreePiece], kit: &KitDef, origin: V3, density: f32, seed: u64) -> Vec<Place> {
    let mut out = vec![];
    if kit.scatter.is_empty() { return out; }
    let mut rng = Rng::new(seed ^ 0x5CA7);
    for (n, (_, p)) in plan.alive().enumerate() {
        let pc = &pieces[p.piece];
        let cells: std::collections::HashSet<(i32, i32)> = pc.floor.iter().map(|c| (c.0, c.1)).collect();
        // край пола у стены, не в проёме
        let in_gap = |c: &(i32, i32, f32)| { let (x, y) = ((c.0 as f32 + 0.5) * FLOOR_CELL, (c.1 as f32 + 0.5) * FLOOR_CELL); pc.sockets.iter().any(|s| (s.pos[0] - x).hypot(s.pos[1] - y) < s.width * 0.5 + 64.0) };
        let edge: Vec<&(i32, i32, f32)> = pc.floor.iter().filter(|c| !in_gap(c) && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| !cells.contains(&(c.0 + d.0, c.1 + d.1)))).collect();
        if edge.is_empty() { continue; }
        for (ids, per) in &kit.scatter {
            if ids.is_empty() { continue; }
            let want = per * (0.5 + density) * (pc.floor.len() as f32 / 64.0).clamp(0.5, 3.0);
            let k = want.floor() as usize + usize::from(rng.chance(want.fract()));
            // кучкой: грибы растут семьями
            let mut i = 0;
            while i < k {
                let c = edge[rng.below(edge.len())];
                let fam = 1 + rng.below(3);
                // семья — одна группа: грибы одной семьи могут касаться друг друга
                let grp = 0x4000_0000 + (n as u32) * 64 + i as u32;
                for _ in 0..fam.min(k - i) {
                    let local = [(c.0 as f32 + 0.5) * FLOOR_CELL + rng.range(-12, 12) as f32, (c.1 as f32 + 0.5) * FLOOR_CELL + rng.range(-12, 12) as f32, c.2];
                    let w = rot_cw(local, p.q);
                    let id = ids[rng.below(ids.len())].clone();
                    out.push(Place { id, pos: [origin[0] + p.pos[0] + w[0], origin[1] + p.pos[1] + w[1], origin[2] + p.pos[2] + w[2]], rot: [0.0, 0.0, rng.unit() * std::f32::consts::TAU], sc: 0.8 + rng.unit() * 0.4, kind: PlaceKind::Decor, dest: None, grp });
                    i += 1;
                }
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
                pos: f3(&r["translation"]), rot: f3(&r["rotation"]), sc: r["scale"].as_f64().unwrap_or(1.0) as f32, script: false }).collect());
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
