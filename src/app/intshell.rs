//! Дом в готовом корпусе (`theme_shell`): хижина, башня или таверна, сделанные в игре одной моделью. Корпус ставится
//! как в игре, а обстановка собирается заново из мест разных домов с таким же корпусом: каждое место остаётся там,
//! где стояло, поэтому и у кривой стены мебель стоит как надо
use super::inthouse::*;
use super::interior::*;
use super::intsettle::World;
use super::r3math::V3;
use std::collections::HashMap;

/// место: вещи в системе детали, на полу которой они стоят
#[derive(Clone, Debug)]
pub struct ShellZone {
    pub role: Role, pub body: String, pub items: Vec<DecorItem>, pub rugs: Vec<DecorItem>, pub from: usize,
}

/// корпус из игры: детали, перегородки, двери. `bodies` — детали с полом (номер, высота пола, который это пол детали),
/// `levels` — высоты этажей сверху вниз
#[derive(Clone, Debug)]
pub struct Skeleton { pub def: usize, pub parts: Vec<Place>, pub bodies: Vec<(usize, f32, usize)>, pub levels: Vec<f32> }

#[derive(Clone, Debug, Default)]
pub struct ShellBook {
    pub skeletons: Vec<Skeleton>,
    pub zones: Vec<ShellZone>,
    /// сколько мест каждого назначения было у детали: (деталь, число)
    pub recipes: Vec<(String, [usize; ROLES])>,
    /// высота пола над началом каждой детали
    pub floors: HashMap<String, f32>,
    /// площадь пола, если этажей в детали несколько
    pub areas: HashMap<String, f32>,
}

/// имя этажа детали: у первого — ID самой детали
fn floor_key(id: &str, n: usize) -> String { if n == 0 { id.to_string() } else { format!("{id}^{n}") } }

/// план дома в корпусе; клетки пола для схемы, вход, лестница
#[derive(Clone, Debug)]
pub struct ShellPlan { pub skeleton: usize, pub cells: Vec<Vec<[f32; 2]>>, pub door: Option<[f32; 2]>, pub stair: Option<[f32; 2]> }

const CELL: f32 = 16.0;

fn is_counter(id: &str) -> bool { id.starts_with("furn_") && id.contains("_bar_") || id == BAR_DOOR }
fn is_hearth(id: &str) -> bool { id.contains("hearth") || id.contains("firepit") || id.contains("fireplace") }
/// вещь у очага: дрова, котелок, решётка
fn near_box(a: &(V3, V3), b: &(V3, V3), m: f32) -> bool { hits(&([a.0[0] - m, a.0[1] - m, a.0[2] - m], [a.1[0] + m, a.1[1] + m, a.1[2] + m]), b, 0.0) }
fn grow(b: &(V3, V3), m: f32) -> (V3, V3) { (std::array::from_fn(|k| b.0[k] - m), std::array::from_fn(|k| b.1[k] + m)) }

/// пол детали: самая частая высота поверхности, над которой можно стоять. None — это не помещение, а перегородка,
/// лестница или косяк
fn room_floor(g: &Geom) -> Option<f32> {
    let (w, l) = (g.max[0] - g.min[0], g.max[1] - g.min[1]);
    if w < 200.0 || l < 200.0 || g.max[2] - g.min[2] < 150.0 { return None; }
    let mut world = World::default();
    world.add_placed(g, [0.0; 3], [0.0; 3], 1.0);
    let mut n: HashMap<i32, usize> = HashMap::new();
    let mut all = 0;
    for i in 0..12 { for j in 0..12 {
        let (x, y) = (g.min[0] + w * (i as f32 + 0.5) / 12.0, g.min[1] + l * (j as f32 + 0.5) / 12.0);
        let Some(z) = world.floor(x, y, g.min[2] - 1.0, g.min[2] + (g.max[2] - g.min[2]) * 0.45) else { continue };
        if !world.above(x, y, z + 100.0, g.max[2] + 1.0) { continue; }
        *n.entry((z / 4.0).round() as i32).or_default() += 1;
        all += 1;
    } }
    let (z, k) = n.into_iter().max_by_key(|x| (x.1, x.0))?;
    (k * 2 >= all && k >= 20).then_some(z as f32 * 4.0)
}

/// все полы детали снизу вверх (башня одной моделью): высота и площадь. Площадки лестниц не в счёт
fn all_floors(g: &Geom) -> Vec<(f32, f32)> {
    const N: usize = 32;
    let (w, l) = (g.max[0] - g.min[0], g.max[1] - g.min[1]);
    let mut world = World::default();
    world.add_placed(g, [0.0; 3], [0.0; 3], 1.0);
    let mut n: HashMap<i32, usize> = HashMap::new();
    for i in 0..N { for j in 0..N {
        let (x, y) = (g.min[0] + w * (i as f32 + 0.5) / N as f32, g.min[1] + l * (j as f32 + 0.5) / N as f32);
        let mut top = g.max[2] + 1.0;
        while let Some(z) = world.floor(x, y, g.min[2] - 1.0, top) {
            if world.above(x, y, z + 100.0, g.max[2] + 1.0) && !world.above(x, y, z + 4.0, z + 100.0) { *n.entry((z / 8.0).round() as i32).or_default() += 1; }
            top = z - 8.0;
        }
    } }
    let big = n.values().copied().max().unwrap_or(0);
    let mut v: Vec<(f32, f32)> = n.into_iter().filter(|x| x.1 * 5 >= big * 2 && x.1 > 40).map(|(z, k)| (z as f32 * 8.0, k as f32 * w * l / (N * N) as f32)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

/// вещь в системе детали и обратно
fn into(d: &DecorItem, p: &Place) -> DecorItem { DecorItem { pos: turn(std::array::from_fn(|k| d.pos[k] - p.pos[k]), -p.rot[2]), rot: turn_rot(d.rot, -p.rot[2]), ..d.clone() } }
fn out_of(d: &DecorItem, p: &Place, a: f32) -> DecorItem { let v = turn(d.pos, p.rot[2] + a); DecorItem { pos: std::array::from_fn(|k| v[k] + p.pos[k]), rot: turn_rot(d.rot, p.rot[2] + a), ..d.clone() } }
fn boxes_of(v: &[DecorItem], models: &HashMap<String, Geom>) -> Vec<(V3, V3)> { v.iter().filter_map(|i| models.get(&i.id).filter(|g| !g.is_empty()).map(|g| world_box(g, i.pos, i.rot, i.sc))).collect() }

/// снять места с домов: `cells` — ячейки игры, `sample` — образцы темы (корпуса берутся со всех); `swap` — замены темы
pub fn learn_shells(defs: &[ShellDef], cells: &[(&Vec<SeenRef>, bool)], models: &HashMap<String, Geom>, pick: &dyn Fn(&SeenRef) -> Option<(String, Cat)>, swap: &dyn Fn(&str) -> Option<String>) -> ShellBook {
    let mut book = ShellBook::default();
    let mut tried: HashMap<String, Vec<f32>> = HashMap::new();
    let mut found: Vec<Skeleton> = vec![];
    for (ci, (cell, sample)) in cells.iter().enumerate() {
        for (di, def) in defs.iter().enumerate().filter(|d| *sample || !d.1.loft) {
            let Some(anchor) = cell.iter().find(|r| r.id == def.bodies[0]) else { continue };
            // всё — в систему корпуса
            let a = anchor.rot[2];
            let here = |p: V3| turn([p[0] - anchor.pos[0], p[1] - anchor.pos[1], p[2] - anchor.pos[2]], -a);
            let c: Vec<SeenRef> = cell.iter().map(|r| SeenRef { pos: here(r.pos), rot: turn_rot(r.rot, -a), to: r.to.map(|t| t.map(|(p, q)| (here(p), turn_rot(q, -a)))), ..r.clone() }).collect();
            // люк из дома игры в другую локацию в новом доме никуда не ведёт
            let part = |r: &SeenRef| def.bodies.contains(&r.id) || def.fixed.iter().any(|p| pat_match(p, &r.id)) || def.loose.iter().any(|p| pat_match(p, &r.id)) && !(r.id.contains("trap") && r.to == Some(None));
            let whole = def.bodies.iter().chain(&def.fixed).all(|p| c.iter().any(|r| pat_match(p, &r.id)));
            let parts: Vec<Place> = c.iter().filter(|r| part(r)).filter_map(|r| Some(Place { id: swap(&r.id)?, pos: r.pos, rot: r.rot, sc: r.sc, kind: if r.tag == *b"DOOR" { PlaceKind::Door } else { PlaceKind::Piece }, dest: r.to.flatten(), grp: 0 })).collect();
            let mut bodies: Vec<(usize, f32, usize)> = vec![];
            for (i, p) in parts.iter().enumerate().filter(|(_, p)| p.kind != PlaceKind::Door && p.rot[0].abs() + p.rot[1].abs() < 0.01) {
                let f = tried.entry(p.id.clone()).or_insert_with(|| {
                    let Some(g) = models.get(&p.id) else { return vec![] };
                    if !def.loft || !def.bodies.contains(&p.id) { return room_floor(g).into_iter().collect(); }
                    all_floors(g).into_iter().enumerate().map(|(n, (z, s))| { book.areas.insert(floor_key(&p.id, n), s); z }).collect()
                });
                for (n, f) in f.iter().enumerate() { book.floors.insert(floor_key(&p.id, n), *f); bodies.push((i, p.pos[2] + f, n)); }
            }
            if !bodies.iter().any(|b| parts[b.0].id == def.bodies[0]) { continue; }
            let mut levels: Vec<f32> = vec![];
            for b in &bodies { if !levels.iter().any(|z| (z - b.1).abs() < 40.0) { levels.push(b.1); } }
            levels.sort_by(|a, b| b.total_cmp(a));
            let sk = Skeleton { def: di, parts, bodies, levels };
            // места — и по корпусу с другими стенами подвала
            if *sample { learn_cell(&mut book, &sk, def, ci, &c, models, pick); }
            if !whole { break; }
            // одинаковые корпуса — один раз
            let key = |v: &[Place]| { let mut k: Vec<(String, [i32; 3])> = v.iter().map(|p| (p.id.clone(), p.pos.map(|x| (x / 16.0).round() as i32))).collect(); k.sort(); k };
            if !found.iter().any(|s| s.def == di && key(&s.parts) == key(&sk.parts)) { found.push(sk); }
            break;
        }
    }
    // корпус, в котором обставлен лишь один дом игры, повторил бы его точь-в-точь
    let many = |id: &str| { let mut v: Vec<usize> = book.zones.iter().filter(|z| z.body == id).map(|z| z.from).collect(); v.sort(); v.dedup(); v.len() > 1 };
    let ok: Vec<bool> = found.iter().map(|s| many(&defs[s.def].bodies[0])).collect();
    let any = ok.iter().any(|x| *x);
    book.skeletons = found.into_iter().zip(ok).filter(|x| x.1 || !any).map(|x| x.0).collect();
    book
}

/// места одной ячейки: на полу какой детали стоят, чего касается висящее
fn learn_cell(book: &mut ShellBook, sk: &Skeleton, def: &ShellDef, ci: usize, c: &[SeenRef], models: &HashMap<String, Geom>, pick: &dyn Fn(&SeenRef) -> Option<(String, Cat)>) {
    let room = |p: &Place| sk.bodies.iter().any(|b| std::ptr::eq(&sk.parts[b.0], p));
    let shell = world_of(sk, models, &|p| room(p));
    // свои детали: перегородки, столбы, лестница
    let inner = world_of(sk, models, &|p| !room(p));
    let each: Vec<World> = sk.bodies.iter().map(|b| { let p = &sk.parts[b.0]; let mut w = World::default(); if let Some(g) = models.get(&p.id) { w.add_placed(g, p.pos, p.rot, p.sc); } w }).collect();
    let things = things_of(c, models, &|id| (id.starts_with("in_") || id.starts_with("ex_")) && !is_hearth(id) || def.fixed.iter().chain(&def.loose).any(|p| pat_match(p, id)));
    let host = hosts(c, &things);
    // деталь под вещью и высота её пола
    let level_of = |b: &(V3, V3)| -> Option<(usize, f32)> {
        let m = center(b);
        let (k, z) = each.iter().enumerate().filter_map(|(k, w)| Some((k, w.floor(m[0], m[1], b.0[2] - 420.0, b.0[2] + 24.0)?))).max_by(|a, b| a.1.total_cmp(&b.1))?;
        // у башни одной моделью этажей несколько
        (0..sk.bodies.len()).find(|&i| sk.bodies[i].0 == sk.bodies[k].0 && (sk.bodies[i].1 - z).abs() < 24.0).map(|i| (i, z))
    };
    let load = |root: usize| -> Vec<usize> {
        let mut v = vec![root];
        let mut n = 0;
        while n < v.len() { let x = v[n]; v.extend((0..things.len()).filter(|&j| host[j] == Some(x) && pick(&c[things[j].0]).is_some())); n += 1; }
        v
    };
    let mut count = vec![[0usize; ROLES]; sk.bodies.len()];
    let mut taken = vec![false; things.len()];
    let mut add = |taken: &mut Vec<bool>, roots: &[usize], under: &[usize], extra: &[&SeenRef], role: Role, k: usize| {
        let at = &sk.parts[sk.bodies[k].0];
        let mut z = ShellZone { role, body: sk.key(&sk.bodies[k]), items: vec![], rugs: vec![], from: ci };
        let item = |r: &SeenRef| pick(r).map(|(id, cat)| into(&DecorItem { id, cat, pos: r.pos, rot: r.rot, sc: r.sc, from: ci as u32 }, at));
        let all: Vec<usize> = roots.iter().flat_map(|&r| load(r)).collect();
        for i in all.iter().copied().chain(under.iter().copied()) {
            if std::mem::replace(&mut taken[i], true) { continue; }
            let Some(d) = item(&c[things[i].0]) else { continue };
            if under.contains(&i) { z.rugs.push(d); } else { z.items.push(d); }
        }
        z.items.extend(extra.iter().filter_map(|r| item(r)));
        if z.items.is_empty() && z.rugs.is_empty() || role == Role::Other && z.items.len() == 1 && (z.items[0].id.starts_with("flora_grass") || z.items[0].id.contains("_lid_")) { return; }
        count[k][role as usize] += 1;
        book.zones.push(z);
    };
    // огонь без модели — вместе с очагом
    let bare: Vec<&SeenRef> = c.iter().filter(|r| r.tag == *b"LIGH" && models.get(&r.id).is_none_or(|g| g.is_empty())).collect();
    for i in 0..things.len() {
        if !is_hearth(&c[things[i].0].id) || taken[i] { continue; }
        let b = things[i].1;
        let Some((k, _)) = level_of(&b) else { continue };
        let mut v = vec![i];
        v.extend((0..things.len()).filter(|&j| j != i && host[j].is_none_or(|h| h == i) && near_box(&b, &things[j].1, 10.0) && !is_counter(&c[things[j].0].id) && !is_rug(&c[things[j].0].id, things[j].1.0, things[j].1.1) && main_role(&c[things[j].0].id, things[j].1.0, things[j].1.1).is_none() && !is_seat(&c[things[j].0].id)));
        let fire: Vec<&SeenRef> = bare.iter().copied().filter(|r| near_box(&b, &(r.pos, r.pos), 40.0)).collect();
        add(&mut taken, &v, &[], &fire, Role::Hearth, k);
    }
    // стойка: детали вплотную друг к другу и табуреты у неё
    let mut bars: Vec<usize> = (0..things.len()).filter(|&i| !taken[i] && is_counter(&c[things[i].0].id) && pick(&c[things[i].0]).is_some()).collect();
    while let Some(first) = bars.pop() {
        let mut v = vec![first];
        let mut n = 0;
        while n < v.len() { let b = things[v[n]].1; bars.retain(|&j| { let near = near_box(&b, &things[j].1, 14.0); if near { v.push(j); } !near }); n += 1; }
        let Some((k, _)) = v.iter().find_map(|&i| level_of(&things[i].1)) else { continue };
        if v.len() > 1 { let seats: Vec<usize> = (0..things.len()).filter(|&j| !taken[j] && host[j].is_none() && is_seat(&c[things[j].0].id) && v.iter().any(|&i| gap(&things[i].1, &things[j].1) < 50.0 && (things[i].1.0[2] - things[j].1.0[2]).abs() < 40.0)).collect(); v.extend(seats); }
        v.sort();
        let role = if v.len() > 2 { Role::Counter } else { Role::Other };
        add(&mut taken, &v, &[], &[], role, k);
    }
    let (mut ground, mut hung, mut rugs) = (vec![], vec![], vec![]);
    for (i, (r, b)) in things.iter().enumerate() {
        if host[i].is_some() || taken[i] || pick(&c[*r]).is_none() { continue; }
        let Some((_, z)) = level_of(b) else { continue };
        let up = b.0[2] - z;
        let thin = (b.1[0] - b.0[0]).min(b.1[1] - b.0[1]) < 14.0 && b.1[2] - b.0[2] > 60.0 && !c[*r].id.contains("screen") || def.loft && c[*r].id.contains("tapestry");
        if is_rug(&c[*r].id, b.0, b.1) && up < 40.0 { rugs.push(i); } else if up < 30.0 && !thin { ground.push(i); } else { hung.push(i); }
    }
    let mut free_rugs = rugs;
    for (g, b, main) in merge_near(c, &things, &ground) {
        let Some((k, _)) = level_of(&b) else { continue };
        let store = g.iter().any(|&i| { let r = &c[things[i].0]; r.tag == *b"CONT" && !r.id.starts_with("flora_") });
        let role = main.unwrap_or(if store { Role::Store } else { Role::Other });
        // то, что держится за здешнюю перегородку, без неё не ставится
        if g.iter().any(|&i| main_role(&c[things[i].0].id, things[i].1.0, things[i].1.1) == Some(Role::Shelf) && { let b = grow(&things[i].1, 6.0); inner.touches(b.0, b.1) && !shell.touches(b.0, b.1) }) { continue; }
        let under: Vec<usize> = if matches!(role, Role::Table | Role::Bed) { rugs_under(&things, &free_rugs, &b) } else { vec![] };
        free_rugs.retain(|i| !under.contains(i));
        add(&mut taken, &g, &under, &[], role, k);
    }
    for i in free_rugs { if let Some((k, _)) = level_of(&things[i].1) { add(&mut taken, &[], &[i], &[], Role::Rug, k); } }
    // висящее: шест с пучками, фонарь с крюком, полка — всё, что касается друг друга
    let mut left = hung;
    while let Some(first) = left.pop() {
        let mut v = vec![first];
        let mut n = 0;
        while n < v.len() { let b = things[v[n]].1; left.retain(|&j| { let near = near_box(&b, &things[j].1, 6.0); if near { v.push(j); } !near }); n += 1; }
        v.sort();
        let holds = |w: &World| v.iter().any(|&i| { let b = grow(&things[i].1, 8.0); w.touches(b.0, b.1) });
        if !holds(&shell) { continue; }
        let Some((k, _)) = v.iter().filter_map(|&i| level_of(&things[i].1)).next() else { continue };
        let lamp = v.iter().any(|&i| c[things[i].0].tag == *b"LIGH");
        let rack = v.iter().any(|&i| is_rack(&c[things[i].0].id));
        add(&mut taken, &v, &[], &[], if rack { Role::Shelf } else if lamp { Role::Lamp } else { Role::Wall }, k);
    }
    for (k, n) in count.into_iter().enumerate() { book.recipes.push((sk.key(&sk.bodies[k]), n)); }
}

/// пол этажа клетками: куда можно встать, и какая клетка от какой достижима
struct Grid { lo: [f32; 2], w: i32, h: i32, open: Vec<bool>, start: Vec<(i32, i32)> }

impl Grid {
    fn new(all: &World, z: f32, b: (V3, V3), door: Option<[f32; 2]>) -> Grid {
        let (lo, w, h) = ([b.0[0], b.0[1]], ((b.1[0] - b.0[0]) / CELL) as i32 + 1, ((b.1[1] - b.0[1]) / CELL) as i32 + 1);
        let mut g = Grid { lo, w, h, open: vec![false; (w * h) as usize], start: vec![] };
        for y in 0..h { for x in 0..w {
            let p = g.at(x, y);
            g.open[(y * w + x) as usize] = all.floor(p[0], p[1], z - 24.0, z + 24.0).is_some() && !all.touches([p[0] - 14.0, p[1] - 14.0, z + 26.0], [p[0] + 14.0, p[1] + 14.0, z + 110.0]);
        } }
        // откуда можно прийти: ближайшая к двери клетка и все прочие области попросторнее (к ним ведут лестницы)
        let near = |q: [f32; 2]| (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|c| g.open[(c.1 * w + c.0) as usize]).min_by(|a, b| { let d = |c: &(i32, i32)| { let p = g.at(c.0, c.1); (p[0] - q[0]).hypot(p[1] - q[1]) }; d(a).total_cmp(&d(b)) });
        let mut start: Vec<(i32, i32)> = door.and_then(near).into_iter().collect();
        let mut seen = g.reach(&g.open, &start);
        for y in 0..h { for x in 0..w {
            if !g.open[(y * w + x) as usize] || seen[(y * w + x) as usize] { continue; }
            let v = g.reach(&g.open, &[(x, y)]);
            // начало — в глубине области, а не с краю, где может встать мебель
            let deep = |x: i32, y: i32| (1..12).take_while(|r| (-r..=*r).all(|a| (-r..=*r).all(|b| (0..w).contains(&(x + a)) && (0..h).contains(&(y + b)) && v[((y + b) * w + x + a) as usize]))).count();
            if v.iter().filter(|b| **b).count() > if start.is_empty() { 10 } else { 40 } { start.extend((0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|c| v[(c.1 * w + c.0) as usize]).max_by_key(|c| deep(c.0, c.1))); }
            for (s, r) in seen.iter_mut().zip(&v) { *s |= r; }
        } }
        g.start = start;
        g.open = g.reach(&g.open, &g.start);
        g
    }
    fn at(&self, x: i32, y: i32) -> [f32; 2] { [self.lo[0] + (x as f32 + 0.5) * CELL, self.lo[1] + (y as f32 + 0.5) * CELL] }
    fn reach(&self, open: &[bool], from: &[(i32, i32)]) -> Vec<bool> {
        let mut seen = vec![false; open.len()];
        let mut v = from.to_vec();
        while let Some((x, y)) = v.pop() {
            if x < 0 || y < 0 || x >= self.w || y >= self.h { continue; }
            let i = (y * self.w + x) as usize;
            if seen[i] || !open[i] { continue; }
            seen[i] = true;
            v.extend(DIRS.iter().map(|d| (x + d.0, y + d.1)));
        }
        seen
    }
    /// занять место коробками; None — отрезает часть пола, загораживает вход или к месту `to` не подойти
    fn put(&self, open: &[bool], add: &[(V3, V3)], z: f32, to: &(V3, V3)) -> Option<Vec<bool>> {
        let mut v = open.to_vec();
        for y in 0..self.h { for x in 0..self.w {
            let (i, p) = ((y * self.w + x) as usize, self.at(x, y));
            if v[i] && add.iter().any(|b| b.0[2] < z + 90.0 && b.1[2] > z + 14.0 && p[0] > b.0[0] - 16.0 && p[0] < b.1[0] + 16.0 && p[1] > b.0[1] - 16.0 && p[1] < b.1[1] + 16.0) { v[i] = false; }
        } }
        if self.start.is_empty() || self.start.iter().any(|s| !v[(s.1 * self.w + s.0) as usize]) { return None; }
        let r = self.reach(&v, &self.start);
        if v.iter().filter(|b| **b).count() > r.iter().filter(|b| **b).count() + 10 { return None; }
        let near = (0..self.h).any(|y| (0..self.w).any(|x| r[(y * self.w + x) as usize] && { let p = self.at(x, y); p[0] > to.0[0] - 44.0 && p[0] < to.1[0] + 44.0 && p[1] > to.0[1] - 44.0 && p[1] < to.1[1] + 44.0 }));
        near.then_some(r)
    }
}

/// вещи места без выключенных в окне видов. Без опоры ничего не остаётся: вместе со столом уходит и посуда с него,
/// вместе с шестом — фонарь на нём
fn left_of<'a>(z: &'a ShellZone, o: &DecorOpts, models: &HashMap<String, Geom>) -> Vec<&'a DecorItem> {
    if z.items.iter().all(|i| o.allows(i.cat)) { return z.items.iter().collect(); }
    let boxes: Vec<(V3, V3)> = z.items.iter().map(|i| models.get(&i.id).filter(|g| !g.is_empty()).map_or((i.pos, i.pos), |g| world_box(g, i.pos, i.rot, i.sc))).collect();
    let base = boxes.iter().map(|b| b.0[2]).fold(f32::MAX, f32::min);
    let mut gone: Vec<usize> = (0..z.items.len()).filter(|&i| !o.allows(z.items[i].cat)).collect();
    let mut n = 0;
    while n < gone.len() {
        let b = boxes[gone[n]];
        for (i, x) in boxes.iter().enumerate() {
            if !gone.contains(&i) && (x.0[2] > base + 8.0 || matches!(z.role, Role::Lamp | Role::Wall)) && near_box(&b, x, 5.0) { gone.push(i); }
        }
        n += 1;
    }
    z.items.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|x| x.1).collect()
}

fn world_of(sk: &Skeleton, models: &HashMap<String, Geom>, keep: &dyn Fn(&Place) -> bool) -> World {
    let mut w = World::default();
    for p in sk.parts.iter().filter(|p| p.kind != PlaceKind::Door && keep(p)) { if let Some(g) = models.get(&p.id) { w.add_placed(g, p.pos, p.rot, p.sc); } }
    w
}
fn door_of(sk: &Skeleton) -> Option<[f32; 2]> { sk.parts.iter().filter(|p| p.kind == PlaceKind::Door).max_by(|a, b| a.pos[2].total_cmp(&b.pos[2])).map(|p| [p.pos[0], p.pos[1]]) }

impl Skeleton {
    fn key(&self, b: &(usize, f32, usize)) -> String { floor_key(&self.parts[b.0].id, b.2) }
    /// этаж, на который ведёт входная дверь
    fn entry(&self, models: &HashMap<String, Geom>, loft: bool) -> usize {
        let door = self.parts.iter().filter(|p| loft && p.kind == PlaceKind::Door).max_by(|a, b| a.pos[2].total_cmp(&b.pos[2])).and_then(|p| Some(world_box(models.get(&p.id)?, p.pos, p.rot, p.sc).0[2]));
        door.and_then(|z| (0..self.levels.len()).min_by(|&a, &b| (self.levels[a] - z).abs().total_cmp(&(self.levels[b] - z).abs()))).unwrap_or(0)
    }
    fn body(&self, b: &(usize, f32, usize), models: &HashMap<String, Geom>) -> Option<(V3, V3)> { let p = &self.parts[b.0]; Some(world_box(models.get(&p.id)?, p.pos, p.rot, p.sc)) }
    fn level(&self, k: usize) -> impl Iterator<Item = &(usize, f32, usize)> { let z = self.levels[k]; self.bodies.iter().filter(move |b| (b.1 - z).abs() < 40.0) }
    fn grid(&self, all: &World, k: usize, models: &HashMap<String, Geom>, entry: usize) -> Option<Grid> {
        let b = self.level(k).filter_map(|b| self.body(b, models)).reduce(join)?;
        Some(Grid::new(all, self.levels[k], b, door_of(self).filter(|_| k == entry)))
    }
}

impl ShellBook {
    /// сколько этажей бывает у корпусов
    pub fn floors_max(&self) -> usize { self.skeletons.iter().map(|s| s.levels.len()).max().unwrap_or(1) }

    pub fn plan(&self, defs: &[ShellDef], models: &HashMap<String, Geom>, floors: usize, seed: u64) -> Option<ShellPlan> {
        let mut rng = Rng::new(seed ^ 0x54E11);
        // такого числа этажей нет — ближайшее
        let best = self.skeletons.iter().map(|s| s.levels.len().abs_diff(floors)).min()?;
        let v: Vec<usize> = (0..self.skeletons.len()).filter(|&i| self.skeletons[i].levels.len().abs_diff(floors) == best).collect();
        let skeleton = v[rng.below(v.len())];
        let sk = &self.skeletons[skeleton];
        let all = world_of(sk, models, &|_| true);
        let entry = sk.entry(models, defs[sk.def].loft);
        let cells = (0..sk.levels.len()).map(|k| sk.grid(&all, k, models, entry).map_or(vec![], |g| (0..g.h).flat_map(|y| (0..g.w).map(move |x| (x, y))).filter(|c| g.open[(c.1 * g.w + c.0) as usize]).map(|c| g.at(c.0, c.1)).collect())).collect();
        let stair = sk.parts.iter().find(|p| p.id.contains("stair") || p.id.contains("ladder")).and_then(|p| models.get(&p.id).map(|g| center(&world_box(g, p.pos, p.rot, p.sc)))).map(|c| [c[0], c[1]]);
        Some(ShellPlan { skeleton, cells, door: door_of(sk), stair })
    }

    /// корпус и обстановка; начало — точка первой детали корпуса
    #[allow(clippy::too_many_arguments)]
    pub fn build(&self, defs: &[ShellDef], plan: &ShellPlan, models: &HashMap<String, Geom>, o: &DecorOpts, origin: V3, seed: u64) -> Vec<Place> {
        let sk = &self.skeletons[plan.skeleton];
        let def = &defs[sk.def];
        let mut rng = Rng::new(seed ^ 0x54E12);
        let mut out = sk.parts.clone();
        let all = world_of(sk, models, &|_| true);
        let thick = (o.density * 2.0).clamp(0.2, 1.6);
        let mut used = vec![false; self.zones.len()];
        let mut grp = 1u32;
        // у дверей и лестниц свободно
        let gates: Vec<(V3, V3)> = sk.parts.iter().filter(|p| p.kind == PlaceKind::Door).filter_map(|p| models.get(&p.id).filter(|g| !g.is_empty()).map(|g| { let b = world_box(g, p.pos, p.rot, p.sc); ([b.0[0] - 56.0, b.0[1] - 56.0, b.0[2] - 10.0], [b.1[0] + 56.0, b.1[1] + 56.0, b.0[2] + 120.0]) })).collect();
        let entry = sk.entry(models, def.loft);
        let mut slept = false;
        for k in 0..sk.levels.len() {
            let z = sk.levels[k];
            let Some(grid) = sk.grid(&all, k, models, entry) else { continue };
            let mut open = grid.open.clone();
            let mut busy: Vec<(V3, V3)> = gates.clone();
            let mut rugs: Vec<(V3, V3)> = vec![];
            if let Some(d) = door_of(sk).filter(|_| k == 0 && sk.parts[sk.bodies[0].0].id.contains("hut")) { busy.push(([d[0] - 60.0, d[1] - 40.0, z], [d[0] + 60.0, d[1] + 130.0, z + 130.0])); }
            // сколько чего нужно на каждой детали
            let mut level: Vec<(usize, World, [f32; ROLES], bool, String)> = sk.level(k).map(|b| {
                let me = &sk.parts[b.0];
                let key = sk.key(b);
                let v: Vec<&[usize; ROLES]> = self.recipes.iter().filter(|r| r.0 == key).map(|r| &r.1).collect();
                // подвал из мелких деталей: в части домов игры деталь пуста, берётся более полный из трёх образцов
                let tries = if sk.level(k).count() > 1 { 3 } else { 1 };
                let rec = if v.is_empty() { [0; ROLES] } else { *(0..tries).map(|_| v[rng.below(v.len())]).max_by_key(|r| r.iter().sum::<usize>()).unwrap() };
                let need = std::array::from_fn(|r| rec[r] as f32 * if r == Role::Hearth as usize || r == Role::Counter as usize { 1.0 } else { thick });
                (b.0, world_of(sk, models, &|p| !std::ptr::eq(p, me)), need, def.turn && me.id != def.bodies[0], key)
            }).collect();
            let at_least = |level: &mut Vec<(usize, World, [f32; ROLES], bool, String)>, role: Role| {
                if level.iter().any(|l| l.2[role as usize] >= 1.0) { return; }
                let ok: Vec<usize> = (0..level.len()).filter(|&i| self.zones.iter().any(|z| z.role == role && z.body == level[i].4)).collect();
                if let Some(&i) = ok.first() { level[i].2[role as usize] = 1.0; }
            };
            if k == entry { for r in [Role::Hearth, Role::Counter, Role::Table, Role::Lamp] { at_least(&mut level, r); } }
            if k + 1 == sk.levels.len() && !(def.loft && slept) { at_least(&mut level, Role::Bed); }
            // места разных домов мешают друг другу: чего не хватило до обычного для корпуса числа, добирается прочим
            let mut lack = vec![0usize; level.len()];
            let first = [Role::Counter, Role::Hearth, Role::Bed, Role::Table, Role::Shelf, Role::Goods, Role::Store, Role::Other, Role::Lamp, Role::Wall, Role::Rug].map(|r| (r, false));
            for (role, more) in first.into_iter().chain([Role::Store, Role::Shelf, Role::Other, Role::Wall].map(|r| (r, true)).into_iter().filter(|_| def.loft)) {
                for (li, (pi, inner, need, symmetric, key)) in level.iter().enumerate() {
                    let me = &sk.parts[*pi];
                    let x = if more { lack[li].min(2) as f32 } else { need[role as usize] };
                    let mut need = x as usize + usize::from(rng.chance(x.fract()));
                    let mut ids: Vec<(usize, usize)> = (0..self.zones.len()).filter(|&i| self.zones[i].role == role && self.zones[i].body == *key).flat_map(|i| (0..if *symmetric { 4 } else { 1 }).map(move |q| (i, q))).collect();
                    rng.shuffle(&mut ids);
                    ids.sort_by_key(|i| used[i.0]);
                    for (i, q) in ids {
                        if need == 0 { break; }
                        // второй раз в доме — только мелкие детали, которых в корпусе несколько
                        if used[i] && level.iter().filter(|l| sk.parts[l.0].id == me.id).count() < 2 { continue; }
                        let zn = &self.zones[i];
                        let a = quarter_rad(q);
                        let items: Vec<DecorItem> = zn.items.iter().map(|d| out_of(d, me, a)).collect();
                        let carpets: Vec<DecorItem> = zn.rugs.iter().map(|d| out_of(d, me, a)).collect();
                        let (solid, flat) = (boxes_of(&items, models), boxes_of(&carpets, models));
                        let on = |b: &(V3, V3), m: f32| [(0.0, 0.0), (-m, -m), (m, -m), (-m, m), (m, m)].iter().all(|f| all.floor((b.0[0] + b.1[0]) / 2.0 + f.0 * (b.1[0] - b.0[0]), (b.0[1] + b.1[1]) / 2.0 + f.1 * (b.1[1] - b.0[1]), z - 12.0, z + 12.0).is_some());
                        // гобелен висит и за мебелью, что стоит у той же стены
                        let cloth = def.loft && role == Role::Wall && items[0].id.contains("tapestry");
                        let body_of = |b: &(V3, V3)| if cloth { let k = usize::from(b.1[1] - b.0[1] < b.1[0] - b.0[0]); let mut c = *b; c.0[k] += 7.0; c.1[k] -= 7.0; c } else { *b };
                        if solid.iter().any(|b| { let b = body_of(b); busy.iter().any(|x| hits(&b, x, if cloth { -1.0 } else { 2.0 })) } || { let s = grow(b, -3.0); s.0.iter().zip(&s.1).all(|(a, b)| a < b) && inner.touches(s.0, s.1) }) { continue; }
                        if solid.iter().any(|b| b.0[2] < z + 16.0 && !on(b, 0.3)) || flat.iter().any(|b| !on(b, 0.4) || inner.touches([b.0[0] + 6.0, b.0[1] + 6.0, b.1[2] + 6.0], [b.1[0] - 6.0, b.1[1] - 6.0, b.1[2] + 30.0])) { continue; }
                        if flat.iter().any(|b| rugs.iter().any(|x| (0..2).all(|k| b.0[k] < x.1[k] && x.0[k] < b.1[k]))) { continue; }
                        let Some(body) = solid.iter().chain(&flat).copied().reduce(join) else { continue };
                        if !matches!(role, Role::Wall | Role::Lamp | Role::Rug) { match grid.put(&open, &solid, z, &body) { Some(v) => open = v, None => continue } }
                        for it in left_of(zn, o, models) { let it = out_of(it, me, a); out.push(Place { id: it.id.clone(), pos: it.pos, rot: it.rot, sc: it.sc, kind: if is_hearth(&it.id) { PlaceKind::Piece } else { PlaceKind::Decor }, dest: None, grp }); }
                        if o.allows(Cat::Clutter) { for it in &carpets { out.push(Place { id: it.id.clone(), pos: it.pos, rot: it.rot, sc: it.sc, kind: PlaceKind::Decor, dest: None, grp }); } }
                        grp += 1;
                        busy.extend(solid);
                        rugs.extend(flat);
                        used[i] = true;
                        slept |= role == Role::Bed;
                        need -= 1;
                        if more { lack[li] -= 1; }
                    }
                    if !more && role != Role::Rug { lack[li] += need; }
                }
            }
        }
        for p in out.iter_mut() { for k in 0..3 { p.pos[k] += origin[k]; if let Some(d) = p.dest.as_mut() { d.0[k] += origin[k]; } } }
        out
    }
}

/// те же места для комнат и коридоров из деталей (режим «Подземелье»): место поворачивается стеной на юг и прижимается
/// к ровной стене плитки, `face` — на сколько стена отступает от края плитки, `step` — её размер
pub fn to_tiles(book: &ShellBook, models: &HashMap<String, Geom>, step: f32, face: f32) -> HouseBook {
    let h = step / 2.0;
    let mut out = HouseBook::default();
    let walls: HashMap<&str, super::intseal::World> = book.floors.keys().filter_map(|id| { let mut w = super::intseal::World::new(); w.add(models.get(id.split('^').next()?)?, [0.0; 3], [0.0; 3], 1.0, 0); Some((id.as_str(), w)) }).collect();
    for z in &book.zones {
        let (Some(w), Some(&fz)) = (walls.get(z.body.as_str()), book.floors.get(&z.body)) else { continue };
        // фонарь на шесте: шест держится за стену, поэтому берутся только он и сам фонарь, а верёвки к другим шестам — нет
        let mut z = z.clone();
        let bx = |i: &DecorItem| models.get(&i.id).filter(|g| !g.is_empty()).map(|g| world_box(g, i.pos, i.rot, i.sc));
        let mut pole = None;
        if z.role == Role::Lamp && z.items.iter().any(|i| i.id.contains("rope")) {
            let pair = z.items.iter().filter(|i| i.cat == Cat::Light).find_map(|l| { let b = bx(l)?; z.items.iter().filter(|p| p.id.contains("pole")).find_map(|p| { let c = bx(p)?; near_box(&b, &c, 4.0).then(|| (p.clone(), l.clone(), c)) }) });
            let Some((p, l, c)) = pair else { continue };
            (z.items, pole) = (vec![p, l], Some(c));
        }
        let (solid, flat) = (boxes_of(&z.items, models), boxes_of(&z.rugs, models));
        let Some(body) = solid.iter().chain(&flat).copied().reduce(join) else { continue };
        let m = pole.map_or(center(&body), |c| center(&c));
        let near = (0..32).filter_map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 32.0;
            let d = [a.cos(), a.sin(), 0.0];
            let t = w.ray([m[0], m[1], (body.0[2] + body.1[2]) / 2.0], d, 400.0)?.0;
            // от края вещей, а не от середины
            let edge = ((body.1[0] - body.0[0]) / 2.0 * d[0].abs()).hypot((body.1[1] - body.0[1]) / 2.0 * d[1].abs());
            Some((t, t - edge, a))
        }).min_by(|a, b| a.0.total_cmp(&b.0));
        let free = z.role == Role::Lamp && pole.is_none() || matches!(z.role, Role::Rug | Role::Hearth) || near.is_none_or(|n| n.1 > 70.0);
        if free && (pole.is_some() || matches!(z.role, Role::Bed | Role::Shelf | Role::Wall)) { continue; }
        let (a, c) = match near.filter(|_| !free) {
            // направление на стену после поворота по часовой стрелке на `a` смотрит на юг
            Some((t, _, dir)) => (dir + std::f32::consts::FRAC_PI_2, [h, face + t]),
            None => (0.0, [h, h]),
        };
        let mv = |i: &DecorItem| { let v = turn([i.pos[0] - m[0], i.pos[1] - m[1], i.pos[2] - fz], a); DecorItem { pos: [v[0] + c[0], v[1] + c[1], v[2]], rot: turn_rot(i.rot, a), ..i.clone() } };
        let (mut items, carpets): (Vec<_>, Vec<_>) = (z.items.iter().map(mv).collect(), z.rugs.iter().map(mv).collect());
        let (solid, rugs) = (boxes_of(&items, models), boxes_of(&carpets, models));
        items.extend(carpets);
        // стойка из корпуса в комнату на сетке целиком не переносится
        if z.role == Role::Counter && body.1[0] - body.0[0] > step { continue; }
        // стойка в комнате из деталей — та же, что с товаром: в первой комнате
        let role = if z.role == Role::Counter { Role::Goods } else { z.role };
        out.zones.push(Zone { role, walls: u8::from(!free), items, solid, rugs, good: None, loads: vec![], clerk: None, gaps: [None; 4] });
    }
    out.native = out.zones.len();
    // размер образца — в клетках: по площади деталей с полом
    let mut cells: Vec<(f32, [usize; ROLES])> = vec![];
    for (id, n) in &book.recipes { if let Some(s) = book.areas.get(id) { cells.push((*s, *n)); } else if let Some(g) = models.get(id) { cells.push(((g.max[0] - g.min[0]) * (g.max[1] - g.min[1]) * 0.75, *n)); } }
    let big = cells.iter().map(|c| c.0).fold(0.0, f32::max);
    // мелкие детали обставлены по одной-две вещи: складываются, пока не наберётся комната
    let (mut area, mut sum) = (0.0, [0usize; ROLES]);
    cells.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (s, n) in cells {
        if n.iter().sum::<usize>() == 0 && s > 0.5 * big { continue; }
        area += s;
        for k in 0..ROLES { sum[k] += n[k]; }
        if area >= 1.5 * step * step { out.recipes.push(((area / (step * step)).round() as usize, sum)); (area, sum) = (0.0, [0; ROLES]); }
    }
    for r in out.recipes.iter_mut() { r.1[Role::Goods as usize] += std::mem::take(&mut r.1[Role::Counter as usize]); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// коробка: пол, четыре стены и потолок
    fn room(a: f32, h: f32) -> Geom {
        let mut t = vec![[[-a, -a, 0.0], [a, -a, 0.0], [a, a, 0.0]], [[-a, -a, 0.0], [a, a, 0.0], [-a, a, 0.0]]];
        for (p, q) in [([-a, -a], [a, -a]), ([a, -a], [a, a]), ([a, a], [-a, a]), ([-a, a], [-a, -a])] {
            t.push([[p[0], p[1], 0.0], [q[0], q[1], 0.0], [q[0], q[1], h]]);
            t.push([[p[0], p[1], 0.0], [q[0], q[1], h], [p[0], p[1], h]]);
        }
        // потолок: без него деталь не помещение
        t.extend([[[-a, -a, h], [a, -a, h], [a, a, h]], [[-a, -a, h], [a, a, h], [-a, a, h]]]);
        Geom { min: [-a, -a, 0.0], max: [a, a, h], tris: t.into() }
    }
    fn slab(a: f32, h: f32) -> Geom {
        let top = |z: f32| [[[-a, -a, z], [a, -a, z], [a, a, z]], [[-a, -a, z], [a, a, z], [-a, a, z]]];
        Geom { min: [-a, -a, 0.0], max: [a, a, h], tris: [top(0.0), top(h)].concat().into() }
    }
    fn all(r: &SeenRef) -> Option<(String, Cat)> { cat_of(&r.tag).map(|c| (r.id.clone(), c)) }

    #[test]
    fn hut_theme_uses_the_two_ready_shells() {
        let kits = parse_kits(DEFAULT_KITS);
        let kit = kits.iter().find(|k| k.key == "redoran").unwrap();
        let hut = kit.themes.iter().find(|t| t.key == "hut").unwrap();
        assert_eq!((hut.cells.len(), hut.shells.len()), (30, 2));
        assert_eq!(hut.shells.iter().map(|s| (s.bodies.len(), s.turn)).collect::<Vec<_>>(), [(1, false), (2, true)]);
    }

    #[test]
    fn furniture_keeps_its_place_in_a_turned_shell() {
        let models: HashMap<String, Geom> = [("in_hut", room(400.0, 300.0)), ("furn_hearth", slab(40.0, 80.0)), ("furn_table_01", slab(30.0, 40.0)), ("misc_cup", slab(4.0, 8.0)), ("chest_01", slab(20.0, 20.0)), ("active_bed_01", slab(30.0, 30.0))].map(|(k, g)| (k.to_string(), g)).into();
        let defs = vec![ShellDef { bodies: vec!["in_hut".into()], fixed: vec![], loose: vec![], turn: false, loft: false }];
        // дом в игре стоит со сдвигом и повёрнут на четверть
        let a = std::f32::consts::FRAC_PI_2;
        let at = |id: &str, tag: &[u8; 4], p: V3| { let q = turn(p, a); SeenRef { id: id.into(), tag: *tag, pos: [q[0] + 1000.0, q[1] - 500.0, q[2] + 64.0], rot: turn_rot([0.0; 3], a), sc: 1.0, script: false, to: None } };
        let cell = vec![at("in_hut", b"STAT", [0.0; 3]), at("furn_hearth", b"STAT", [0.0; 3]), at("furn_table_01", b"STAT", [-300.0, 200.0, 0.0]), at("misc_cup", b"MISC", [-300.0, 200.0, 40.0]), at("chest_01", b"CONT", [300.0, 300.0, 0.0]), at("active_bed_01", b"ACTI", [300.0, -300.0, 0.0])];
        let book = learn_shells(&defs, &[(&cell, true), (&cell, true)], &models, &all, &|id: &str| Some(id.to_string()));
        assert_eq!((book.skeletons.len(), book.recipes.len(), book.floors.get("in_hut").copied()), (1, 2, Some(0.0)));
        let plan = book.plan(&defs, &models, 1, 7).unwrap();
        // нужного числа этажей нет — берётся ближайшее
        assert_eq!(book.plan(&defs, &models, 2, 7).map(|p| p.cells.len()), Some(1));
        let o = DecorOpts { loot: true, ..Default::default() };
        let v = book.build(&defs, &plan, &models, &o, [10.0, 20.0, 30.0], 7);
        let cup = v.iter().find(|p| p.id == "misc_cup").expect("чашка на столе");
        assert!((cup.pos[0] + 290.0).abs() < 0.1 && (cup.pos[1] - 220.0).abs() < 0.1 && (cup.pos[2] - 70.0).abs() < 0.1, "{:?}", cup.pos);
        assert!(v.iter().any(|p| p.id == "furn_hearth" && p.kind == PlaceKind::Piece));
        // без мебели нет и посуды, что стояла на ней
        let v = book.build(&defs, &plan, &models, &DecorOpts { clutter: false, ..o }, [0.0; 3], 7);
        assert!(!v.iter().any(|p| p.id == "misc_cup" || p.id == "furn_table_01") && v.iter().any(|p| p.id == "chest_01"));
    }
}
