//! Дома (`theme_house`): комнаты стоят вплотную, без лабиринта, а обстановка собирается местами. Место — вещи,
//! которые в игре стоят вместе (кровать с тумбочкой, стол со стульями, полка с посудой, угол с мешками), снятые вместе
//! со стеной, у которой они стоят. Сколько мест какого назначения нужно дому, берётся с домов игры
use super::interior::*;
use super::r3math::V3;
use std::collections::HashMap;

/// назначение места
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role { Bed, Table, Shelf, Store, Other, Wall, Lamp, Rug, Goods, Counter, Hearth }
pub const ROLES: usize = 11;

/// калитка стойки
pub const BAR_DOOR: &str = "active_de_bar_door";

/// у какой стены стоит камин места `z`, повёрнутого на `q` четвертей; посреди клетки и за её краем — ни у какой
fn chimney_back(z: &Zone, q: usize, h: f32) -> Option<[f32; 2]> {
    let f = z.items.iter().find(|i| i.id.contains("fireplace"))?;
    let (x, y) = (f.pos[0] - h, f.pos[1] - h);
    let d = if x.abs() > y.abs() { [x.signum(), 0.0, 0.0] } else { [0.0, y.signum(), 0.0] };
    if !(h * 0.4..=h).contains(&x.abs().max(y.abs())) { return None; }
    let w = rot_cw(d, q);
    Some([w[0].round(), w[1].round()])
}
fn is_bar(id: &str) -> bool { id.starts_with("furn_de_bar_") || id.starts_with("furn_com_rm_bar_") || id == BAR_DOOR }
/// мебель ремесла и торговли: сама говорит, чем здесь занимаются
fn is_trade(id: &str) -> bool { ["furn_craft", "workbench", "weaponrack", "anvil", "forge"].iter().any(|w| id.contains(w)) }
/// ёмкость с товаром внутри (ящик доспехов, сундук с зельями): в чужой лавке ей не место
fn is_crate(id: &str) -> bool { ["armor", "bonemold", "weap", "ingr", "ingfine", "appar", "fineapp", "potion", "alchem", "book", "scroll", "repair", "ench"].iter().any(|w| id.contains(w)) }

/// место обстановки в системе плитки: её юго-западный угол — начало, для места у стены стена — южная,
/// для углового — южная и западная
#[derive(Clone, Debug)]
pub struct Zone {
    pub role: Role,
    /// у скольких стен стоит: 0 — посередине, 1 — у южной, 2 — в юго-западном углу
    pub walls: u8,
    /// вещи (высота — от пола)
    pub items: Vec<DecorItem>,
    /// габариты того, что занимает место, и ковров
    pub solid: Vec<(V3, V3)>,
    pub rugs: Vec<(V3, V3)>,
    /// лавка: чей это товар (None — обычная вещь) и какие полки с товаром на месте (одинаковые рядом не ставятся)
    pub good: Option<usize>,
    pub loads: Vec<usize>,
    /// стойка: где стоит торговец и сколько было до стен комнаты с каждой стороны (None — далеко)
    pub clerk: Option<V3>,
    pub gaps: [Option<f32>; 4],
}

/// что лежало на одной вещи (полке, столе, детали стойки) в лавке: в системе этой вещи
#[derive(Clone, Debug)]
pub struct Load { at: V3, good: usize, furn: String, sc: f32, items: Vec<DecorItem>, trade: usize,
    /// на какой высоте у мебели поверхность: обычный низ лежащих на ней вещей (что-то бывает и под ней)
    base: f32 }

/// товар лавок: чем торгуют в каждой ячейке-образце и что на каких полках лежало
#[derive(Clone, Debug, Default)]
pub struct Stock { kinds: usize, cells: Vec<Option<usize>>, loads: Vec<Load>, bookish: Vec<bool>,
    /// таверна: столы и полки остаются столами и полками, вместо товара — выпивка
    pub public: bool,
    /// первая комната — зал или гостиная: в ней не спят
    pub hall: bool,
    /// караулка (`Theme::loot`): стойка с оружием есть всегда
    pub armed: bool,
    /// детали с высоким потолком, перегородка, отступ стены от края клетки
    pub tall: Vec<String>, pub partition: String, pub face: f32,
    /// дом из туннельных деталей; со спальнями вдоль прохода
    pub block: bool, pub aisle: bool, pub bunks: bool, pub must: Vec<String>, pub pews: Vec<String>,
    /// чем заполняются полки, если своих лавок с таким товаром нет (`theme_refill`)
    pub pool: Vec<Vec<DecorItem>>,
    /// детали вдвое крупнее своих
    pub double: Vec<String>,
    /// кто торгует или оказывает услуги
    pub sellers: std::collections::HashSet<String> }

fn middle(mut v: Vec<f32>) -> Option<f32> { v.sort_by(f32::total_cmp); v.get(v.len() / 2).copied() }
fn is_loot(tag: &[u8; 4]) -> bool { cat_of(tag) == Some(Cat::Loot) }
/// сколько здесь товара: книги считаются только у книготорговца, еда и травы — от трёх штук
fn trade_of<'a>(tags: impl Iterator<Item = &'a [u8; 4]>, bookish: bool) -> usize {
    let (mut n, mut food) = (0, 0);
    for t in tags { if t == b"INGR" { food += 1; } else if is_loot(t) && (bookish || t != b"BOOK") { n += 1; } }
    n + if food >= 3 { food } else { 0 }
}

/// вещи ячейки с габаритами: (номер, габарит)
pub(super) type Things = Vec<(usize, (V3, V3))>;
pub(super) fn things_of(c: &[SeenRef], models: &HashMap<String, Geom>, own: &dyn Fn(&str) -> bool) -> Things {
    c.iter().enumerate().filter(|(_, r)| cat_of(&r.tag).is_some() && !own(&r.id)).filter_map(|(k, r)| models.get(&r.id).filter(|g| !g.is_empty()).map(|g| (k, world_box(g, r.pos, r.rot, r.sc)))).collect()
}
fn size(b: &(V3, V3)) -> f32 { (0..3).map(|k| b.1[k] - b.0[k]).product::<f32>() }
pub(super) fn center(b: &(V3, V3)) -> V3 { [(b.0[0] + b.1[0]) / 2.0, (b.0[1] + b.1[1]) / 2.0, (b.0[2] + b.1[2]) / 2.0] }
/// на чём стоит: самое высокое из того, что под серединой (ковёр — не опора)
pub(super) fn hosts(c: &[SeenRef], things: &Things) -> Vec<Option<usize>> {
    things.iter().map(|(k, b)| {
        let m = center(b);
        (0..things.len()).filter(|&j| {
            let (kj, o) = &things[j];
            kj != k && !is_rug(&c[*kj].id, o.0, o.1) && o.1[2] - o.0[2] >= 8.0 && size(o) > size(b) && m[0] >= o.0[0] && m[0] <= o.1[0] && m[1] >= o.0[1] && m[1] <= o.1[1] && b.0[2] >= o.0[2] + 4.0 && b.0[2] <= o.1[2] + 6.0
        }).min_by(|&i, &j| size(&things[i].1).total_cmp(&size(&things[j].1)))
    }).collect()
}
/// поворот по часовой стрелке на угол (как `rot_cw`, но любой)
pub(super) fn turn(v: V3, a: f32) -> V3 { let (s, c) = a.sin_cos(); [v[0] * c + v[1] * s, v[1] * c - v[0] * s, v[2]] }

impl Stock {
    /// снять товар с полок лавок: `shops` — (чем торгуют, вещи ячейки)
    pub fn learn(kinds: usize, cells: Vec<Option<usize>>, shops: &[(usize, Vec<SeenRef>)], models: &HashMap<String, Geom>, pick: &dyn Fn(&SeenRef) -> Option<(String, Cat)>) -> Stock {
        let mut s = Stock { kinds, cells, loads: vec![], bookish: vec![false; kinds], ..Default::default() };
        // чем больше торгуют: у книготорговца книги — товар, у остальных стоят на полке хозяина
        for (g, bookish) in s.bookish.iter_mut().enumerate() {
            let all = || shops.iter().filter(|x| x.0 == g).flat_map(|x| x.1.iter()).filter(|r| is_loot(&r.tag));
            *bookish = all().filter(|r| r.tag == *b"BOOK").count() * 2 > all().count();
        }
        for (good, c) in shops {
            let things = things_of(c, models, &|id| id.starts_with("in_") || id.starts_with("ex_"));
            let host = hosts(c, &things);
            for (root, (k, _)) in things.iter().enumerate() {
                let f = &c[*k];
                if !f.id.starts_with("furn_") || f.rot[0].abs() + f.rot[1].abs() > 0.01 { continue; }
                let on: Vec<usize> = (0..things.len()).filter(|&j| { let mut j = j; loop { match host[j] { Some(h) if h == root => return true, Some(h) if h != j && pick(&c[things[h].0]).is_some() => j = h, _ => return false } } }).collect();
                let on: Vec<(usize, DecorItem)> = on.into_iter().filter_map(|j| {
                    let r = &c[things[j].0];
                    let (id, cat) = pick(r)?;
                    let d = [(r.pos[0] - f.pos[0]) / f.sc, (r.pos[1] - f.pos[1]) / f.sc, (r.pos[2] - f.pos[2]) / f.sc];
                    Some((j, DecorItem { id, cat, pos: turn(d, -f.rot[2]), rot: turn_rot(r.rot, -f.rot[2]), sc: r.sc, from: 0 }))
                }).collect();
                let trade = trade_of(on.iter().map(|o| &c[things[o.0].0].tag), s.bookish[*good]);
                if trade < if is_bar(&f.id) || is_trade(&f.id) { 1 } else { 3 } { continue; }
                let base = middle(on.iter().map(|o| (things[o.0].1.0[2] - f.pos[2]) / f.sc).collect()).unwrap_or(0.0);
                let Some((id, _)) = pick(f) else { continue };
                s.loads.push(Load { at: f.pos, good: *good, furn: id, sc: f.sc, items: on.into_iter().map(|o| o.1).collect(), trade, base });
            }
        }
        s
    }

    /// чем эта тема отличается от простого дома
    pub fn of(mut self, th: &Theme) -> Stock {
        (self.public, self.hall, self.armed, self.double) = (th.public, th.parlor.is_some(), th.loot, th.double.clone());
        (self.tall, self.block, self.aisle) = (th.tall.clone(), th.block, th.aisle);
        (self.aisle, self.bunks, self.must, self.pews) = (th.aisle || th.jail.is_some(), th.bunks, th.must.clone(), th.pews.clone());
        self
    }

    pub fn sells_books(&self, good: usize) -> bool { self.bookish.get(good) == Some(&true) }

    /// полки, стоявшие в игре на этих местах
    fn native(&self, at: impl Iterator<Item = V3>) -> Vec<usize> { at.filter_map(|p| self.loads.iter().position(|l| l.at == p)).collect() }

    /// место с товаром `good` вместо своего: полки те же, на них — то, что лежало на таких же полках в лавках этого
    /// товара. `on` — (вещь места, что на ней); на деталь стойки без образца ложатся мелкие вещи
    fn dress(&self, z: &Zone, on: &[(usize, Vec<usize>)], good: usize, turn_no: usize, models: &HashMap<String, Geom>) -> Option<Zone> {
        let mut gone: Vec<usize> = on.iter().flat_map(|o| o.1.iter().copied()).filter(|&i| z.items[i].cat == Cat::Loot).collect();
        let (mut add, mut loads, mut trade) = (vec![], vec![], 0);
        for (n, (root, kids)) in on.iter().enumerate() {
            let f = &z.items[*root];
            let fit: Vec<usize> = (0..self.loads.len()).filter(|&i| { let l = &self.loads[i]; l.good == good && l.furn == f.id && (l.sc - f.sc).abs() < 0.02 }).collect();
            if !fit.is_empty() {
                let i = fit[(turn_no + n) % fit.len()];
                let l = &self.loads[i];
                add.extend(l.items.iter().map(|d| { let p = turn(d.pos, f.rot[2]); DecorItem { pos: std::array::from_fn(|k| f.pos[k] + p[k] * f.sc), rot: turn_rot(d.rot, f.rot[2]), ..d.clone() } }));
                gone.extend(kids);
                loads.push(i);
                trade += l.trade;
            } else if let Some(pool) = self.pool.get(good).filter(|p| !p.is_empty() && !is_bar(&f.id)) {
                // вещь на вещь: туда, где лежал чужой товар
                for (m, &k) in kids.iter().enumerate().filter(|(_, &k)| z.items[k].cat == Cat::Loot) {
                    let old = &z.items[k];
                    let d = &pool[(turn_no * 7 + n * 5 + m * 3) % pool.len()];
                    let (Some(a), Some(b)) = (models.get(&old.id).map(|g| world_box(g, old.pos, old.rot, old.sc)), models.get(&d.id).map(|g| world_box(g, [0.0; 3], d.rot, d.sc))) else { continue };
                    let (ca, cb) = (center(&a), center(&b));
                    add.push(DecorItem { pos: [ca[0] - cb[0], ca[1] - cb[1], a.0[2] - b.0[2]], ..d.clone() });
                    trade += 1;
                }
            } else if is_bar(&f.id) && (!kids.is_empty() || (turn_no + n) % 3 > 0) {
                // поверхность этой детали — по товару, который на ней где-нибудь лежал
                let Some(top) = middle(self.loads.iter().filter(|l| l.furn == f.id).map(|l| l.base).collect()) else { continue };
                let Some(b) = models.get(&f.id).map(|g| world_box(g, f.pos, f.rot, f.sc)) else { continue };
                let small: Vec<(&DecorItem, (V3, V3))> = self.loads.iter().filter(|l| l.good == good).flat_map(|l| l.items.iter()).filter(|_| self.pool.get(good).is_none_or(|p| p.is_empty())).chain(self.pool.get(good).into_iter().flatten()).filter(|d| d.cat == Cat::Loot || d.id.contains("soulgem"))
                    .filter_map(|d| models.get(&d.id).map(|g| (d, world_box(g, d.pos, d.rot, d.sc)))).filter(|(_, b)| (0..2).all(|k| b.1[k] - b.0[k] < 26.0) && b.1[2] - b.0[2] < 30.0).collect();
                if small.is_empty() { continue; }
                let long = usize::from(b.1[1] - b.0[1] > b.1[0] - b.0[0]);
                for side in [-14.0f32, 14.0] {
                    let (d, db) = small[(turn_no * 7 + n * 3 + usize::from(side > 0.0) * 5) % small.len()];
                    let (m, dm) = (center(&b), center(&db));
                    let mut p = [m[0] + d.pos[0] - dm[0], m[1] + d.pos[1] - dm[1], f.pos[2] + top * f.sc + d.pos[2] - db.0[2]];
                    p[long] += side;
                    add.push(DecorItem { pos: p, ..d.clone() });
                    trade += 1;
                }
                gone.extend(kids);
            }
        }
        if trade == 0 && z.role != Role::Counter { return None; }
        let mut v = z.clone();
        v.items = z.items.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, d)| d.clone()).chain(add).collect();
        v.solid = v.items.iter().filter_map(|d| models.get(&d.id).filter(|g| !g.is_empty()).map(|g| world_box(g, d.pos, d.rot, d.sc))).collect();
        (v.good, v.loads) = (Some(good), loads);
        Some(v)
    }
}

/// всё, что снято с домов темы
#[derive(Clone, Debug, Default)]
pub struct HouseBook {
    pub zones: Vec<Zone>,
    /// сколько из них сняты с игры как есть (у лавок к ним добавлены те же места с другим товаром)
    pub native: usize,
    /// таверна; первая комната — зал или гостиная
    pub public: bool, pub hall: bool, pub armed: bool,
    /// стены неровные: место подгоняется к ним; спальни вдоль прохода
    pub bent: bool, pub aisle: bool, pub bunks: bool,
    /// без этого дома не бывает: алтарь часовни
    pub must: Vec<String>,
    /// скамьи перед алтарём
    pub pews: Vec<String>,
    /// по домам игры: плиток и мест каждого назначения
    pub recipes: Vec<(usize, [usize; ROLES])>,
    /// дом в готовом корпусе (`theme_shell`)
    pub shell: super::intshell::ShellBook,
}

const NEAR_WALL: f32 = 72.0;

pub(super) fn is_rug(id: &str, lo: V3, hi: V3) -> bool { id.contains("_rug") || hi[2] - lo[2] < 8.0 && hi[0] - lo[0] > 80.0 && hi[1] - lo[1] > 80.0 }
pub(super) fn is_seat(id: &str) -> bool { ["chair", "stool", "bench"].iter().any(|w| id.contains(w)) }

/// главная вещь места: две такие в одно место не сливаются
pub(super) fn main_role(id: &str, lo: V3, hi: V3) -> Option<Role> {
    let wide = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if id.contains("_bed") || id.contains("_bunk") || id.contains("hammock") { return Some(Role::Bed); }
    if id.contains("fireplace") { return Some(Role::Hearth); }
    if id.starts_with("furn_") && id.contains("table") && wide >= 70.0 { return Some(Role::Table); }
    if ["shelf", "closet", "drawers", "desk", "winerack", "cupboard"].iter().any(|w| id.contains(w)) { return Some(Role::Shelf); }
    None
}

pub(super) fn is_rack(id: &str) -> bool { id.starts_with("furn_") && id.contains("weaponrack") }

pub(super) fn join(a: (V3, V3), b: (V3, V3)) -> (V3, V3) { (std::array::from_fn(|k| a.0[k].min(b.0[k])), std::array::from_fn(|k| a.1[k].max(b.1[k]))) }
pub(super) fn gap(a: &(V3, V3), b: &(V3, V3)) -> f32 {
    let d = |k: usize| (a.0[k] - b.1[k]).max(b.0[k] - a.1[k]).max(0.0);
    d(0).hypot(d(1))
}
pub(super) fn hits(a: &(V3, V3), b: &(V3, V3), m: f32) -> bool { (0..3).all(|k| a.0[k] < b.1[k] + if k < 2 { m } else { 0.0 } && b.0[k] < a.1[k] + if k < 2 { m } else { 0.0 }) }
/// из системы плитки в мир: `c` — центр плитки (z — пол), поворот на q четвертей
fn put(v: V3, h: f32, c: V3, q: usize) -> V3 { let w = rot_cw([v[0] - h, v[1] - h, v[2]], q); [c[0] + w[0], c[1] + w[1], c[2] + w[2]] }
fn put_box(b: &(V3, V3), h: f32, c: V3, q: usize) -> (V3, V3) {
    let (a, z) = (put(b.0, h, c, q), put(b.1, h, c, q));
    (std::array::from_fn(|k| a[k].min(z[k])), std::array::from_fn(|k| a[k].max(z[k])))
}

/// слияние стоящего на полу в места по близости: (вещи, габарит, назначение по главной)
pub(super) fn merge_near(c: &[SeenRef], things: &Things, ground: &[usize]) -> Vec<(Vec<usize>, (V3, V3), Option<Role>)> {
    let mut groups: Vec<(Vec<usize>, (V3, V3), Option<Role>)> = ground.iter().map(|&i| (vec![i], things[i].1, main_role(&c[things[i].0].id, things[i].1.0, things[i].1.1))).collect();
    loop {
        let mut best: Option<(f32, usize, usize)> = None;
        for i in 0..groups.len() {
            for j in i + 1..groups.len() {
                let (a, b) = (&groups[i], &groups[j]);
                if a.2.is_some() && b.2.is_some() { continue; }
                let id = |g: &(Vec<usize>, (V3, V3), Option<Role>)| if g.0.len() == 1 { c[things[g.0[0]].0].id.as_str() } else { "" };
                let pair = |x: &(Vec<usize>, (V3, V3), Option<Role>), y: &(Vec<usize>, (V3, V3), Option<Role>)| match y.2 {
                    Some(Role::Table) if is_seat(id(x)) => 90.0,
                    Some(Role::Bed) if id(x).contains("screen") => 110.0,
                    _ if id(x).starts_with("light_") => 60.0,
                    _ => 30.0f32,
                };
                let max = pair(a, b).max(pair(b, a));
                let u = join(a.1, b.1);
                let lim = if a.2.or(b.2).is_some() { 240.0 } else { 150.0 };
                if (0..2).any(|k| u.1[k] - u.0[k] > lim) || (a.1.0[2] - b.1.0[2]).abs() > 40.0 { continue; }
                let g = gap(&a.1, &b.1) / max;
                if g <= 1.0 && best.is_none_or(|x| g < x.0) { best = Some((g, i, j)); }
            }
        }
        let Some((_, i, j)) = best else { break };
        let b = groups.remove(j);
        let a = &mut groups[i];
        a.0.extend(b.0);
        a.1 = join(a.1, b.1);
        a.2 = a.2.or(b.2);
    }
    groups
}

/// ковры, большей частью лежащие под местом
pub(super) fn rugs_under(things: &Things, rugs: &[usize], b: &(V3, V3)) -> Vec<usize> {
    let area = |b: &(V3, V3)| (b.1[0] - b.0[0]) * (b.1[1] - b.0[1]);
    rugs.iter().copied().filter(|&i| { let r = &things[i].1; let o = |k: usize| (r.1[k].min(b.1[k]) - r.0[k].max(b.0[k])).max(0.0); (r.0[2] - b.0[2]).abs() < 30.0 && o(0) * o(1) > 0.4 * area(b).min(area(r)) }).collect()
}

/// снять места обстановки с домов игры. `pick` — какой записью ставить предмет ячейки и какого он вида (`None` —
/// не брать, вместе со всем, что на нём стоит)
pub fn learn_house(kit: &KitDef, pieces: &[Piece], cells: &[&Vec<SeenRef>], models: &HashMap<String, Geom>, pick: &dyn Fn(&SeenRef) -> Option<(String, Cat)>, stock: &Stock) -> HouseBook {
    let mut book = HouseBook { public: stock.public, hall: stock.hall, armed: stock.armed, bent: stock.block, aisle: stock.aisle, bunks: stock.bunks, must: stock.must.clone(), pews: stock.pews.clone(), ..Default::default() };
    let face = stock.face;
    let h = kit.step / 2.0;
    let floor = grid_floor(pieces);
    for (ci, c) in cells.iter().enumerate() {
        // плитки: центр (z — пол) и какие стороны — стены
        let mut tiles: Vec<(V3, [bool; 4])> = c.iter().filter_map(|r| {
            let p = pieces.iter().find(|p| p.id == r.id)?;
            let q = (r.rot[2] / std::f32::consts::FRAC_PI_2).round() as i32;
            let s = p.rotated(q.rem_euclid(4) as usize);
            Some(([r.pos[0], r.pos[1], r.pos[2] + floor], std::array::from_fn(|d| s[d].kind() == Req::Wall)))
        }).collect();
        // крупная деталь — четыре клетки; стена там, где рядом нет другой такой же. Деталь середины зала, которой
        // нет в наборе (столб), — клетка без стен
        let large: Vec<V3> = c.iter().filter(|r| stock.double.iter().any(|p| pat_match(p, &r.id))).map(|r| r.pos).collect();
        // пол у крупной детали бывает ниже, чем у своих
        let low = c.iter().find(|r| stock.double.iter().any(|p| pat_match(p, &r.id))).and_then(|r| walk_floor(models.get(&r.id)?, 0.0, 0.0)).filter(|z| (z - floor).abs() > 16.0).unwrap_or(floor);
        let mut wide: Vec<V3> = vec![];
        for p in &large {
            let shut: [bool; 4] = std::array::from_fn(|d| { let n = [p[0] + DIRS[d].0 as f32 * h * 4.0, p[1] + DIRS[d].1 as f32 * h * 4.0]; !large.iter().any(|o| (o[0] - n[0]).abs() < 8.0 && (o[1] - n[1]).abs() < 8.0 && (o[2] - p[2]).abs() < 8.0) });
            let off = |s: i32, axis: usize| s as f32 * (h - if (0..4).any(|d| shut[d] && [DIRS[d].0, DIRS[d].1][axis] == s) { kit.double_inset } else { 0.0 });
            for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let m = [p[0] + off(sx, 0), p[1] + off(sy, 1), p[2] + low];
                tiles.push((m, std::array::from_fn(|d| shut[d] && (DIRS[d].0 == sx || DIRS[d].1 == sy))));
                wide.push(m);
            }
        }
        if !stock.double.is_empty() { tiles.extend(c.iter().filter(|r| r.id.contains("_center") && kit.wants(&r.id) && !pieces.iter().any(|p| p.id == r.id)).map(|r| ([r.pos[0], r.pos[1], r.pos[2] + floor], [false; 4]))); }
        // комната под высоким потолком: стена там, где рядом нет другой клетки
        let tall: Vec<V3> = c.iter().filter(|r| stock.tall.iter().any(|p| pat_match(p, &r.id))).map(|r| [r.pos[0], r.pos[1], r.pos[2] + floor]).collect();
        let near_tile = |m: &V3, d: usize, tiles: &[(V3, [bool; 4])]| { let n = [m[0] + DIRS[d].0 as f32 * h * 2.0, m[1] + DIRS[d].1 as f32 * h * 2.0]; tall.iter().chain(tiles.iter().map(|t| &t.0)).any(|o| (o[0] - n[0]).abs() < 8.0 && (o[1] - n[1]).abs() < 8.0 && (o[2] - m[2]).abs() < 8.0) };
        let add: Vec<(V3, [bool; 4])> = tall.iter().map(|m| (*m, std::array::from_fn(|d| !near_tile(m, d, &tiles)))).collect();
        wide.extend(&tall);
        tiles.extend(add);
        // перегородка — тоже стена
        for r in c.iter().filter(|r| !stock.partition.is_empty() && r.id == stock.partition) {
            for t in tiles.iter_mut() { for d in 0..4 { let e = [t.0[0] + DIRS[d].0 as f32 * h, t.0[1] + DIRS[d].1 as f32 * h]; if (e[0] - r.pos[0]).abs() < 16.0 && (e[1] - r.pos[1]).abs() < 16.0 && (t.0[2] - floor - r.pos[2]).abs() < 16.0 { t.1[d] = true; } } }
        }
        let at = |x: f32, y: f32, z: f32| tiles.iter().filter(|t| (t.0[0] - x).abs() <= h && (t.0[1] - y).abs() <= h && z > t.0[2] - 24.0 && z < t.0[2] + kit.step).max_by(|a, b| a.0[2].total_cmp(&b.0[2]));
        // вещи с габаритами
        let own = |id: &str| (kit.wants(id) || id.starts_with("in_") || id.starts_with("ex_")) && !kit.hearth.iter().any(|h| h == id);
        let things = things_of(c, models, &own);
        // огонь камина — свет без модели
        let fires: Vec<&SeenRef> = c.iter().filter(|r| !kit.hearth.is_empty() && r.tag == *b"LIGH" && models.get(&r.id).is_none_or(|g| g.is_empty())).collect();
        let host = hosts(c, &things);
        let good = stock.cells.get(ci).copied().flatten();
        let bookish = good.is_some_and(|g| stock.bookish[g]);
        // стойка — отдельно от прочих вещей
        let bars: Vec<usize> = (0..things.len()).filter(|&i| good.is_some() && is_bar(&c[things[i].0].id)).collect();
        // что стоит на вещи, вместе с ней самой
        let load = |root: usize| -> Vec<usize> {
            let mut v = vec![root];
            let mut n = 0;
            while n < v.len() { let x = v[n]; v.extend((0..things.len()).filter(|&j| host[j] == Some(x) && pick(&c[things[j].0]).is_some())); n += 1; }
            v
        };
        // стена плитки рядом с габаритом: сторона и расстояние до линии стены
        let near = |b: &(V3, V3)| -> Vec<(usize, f32)> {
            let m = center(b);
            let Some((t, w)) = at(m[0], m[1], b.0[2]) else { return vec![] };
            let mut v: Vec<(usize, f32)> = (0..4).filter(|&d| w[d]).map(|d| (d, match d { 0 => t[1] + h - b.1[1], 1 => t[0] + h - b.1[0], 2 => b.0[1] - t[1] + h, _ => b.0[0] - t[0] + h } - face)).collect();
            v.sort_by(|a, b| a.1.total_cmp(&b.1));
            v
        };
        // табуреты у стойки таверны — часть стойки, если стол от них дальше
        let tables: Vec<usize> = (0..things.len()).filter(|&i| main_role(&c[things[i].0].id, things[i].1.0, things[i].1.1) == Some(Role::Table)).collect();
        let from = |i: usize, v: &[usize]| v.iter().filter(|&&j| (things[i].1.0[2] - things[j].1.0[2]).abs() < 60.0).map(|&j| gap(&things[i].1, &things[j].1)).fold(f32::MAX, f32::min);
        let at_bar: Vec<usize> = (0..things.len()).filter(|&i| stock.public && host[i].is_none() && is_seat(&c[things[i].0].id) && pick(&c[things[i].0]).is_some() && { let d = from(i, &bars); d < 60.0 && d < from(i, &tables) }).collect();
        let (mut ground, mut on_wall, mut lamps, mut rugs) = (vec![], vec![], vec![], vec![]);
        for (i, (k, b)) in things.iter().enumerate() {
            if host[i].is_some() || bars.contains(&i) || at_bar.contains(&i) || pick(&c[*k]).is_none() { continue; }
            let m = center(b);
            let Some((t, _)) = at(m[0], m[1], b.0[2]) else { continue };
            let up = b.0[2] - t[2];
            // гобелен висит, даже если низом касается пола
            let thin = (b.1[0] - b.0[0]).min(b.1[1] - b.0[1]) < 14.0 && b.1[2] - b.0[2] > 60.0 && !c[*k].id.contains("screen");
            // потолок крупной детали выше: что висит, для своих комнат не годится
            let low_wall = kit.double_inset > 0.0 && b.1[2] - t[2] < kit.step - 30.0 && near(b).first().is_some_and(|w| w.1 < 40.0);
            if (up >= 30.0 || thin) && wide.contains(t) && !low_wall { continue; }
            // помост музыкантов сам не берётся, и вещи с него тоже
            if c.iter().any(|p| p.id.contains("_platform") && (p.pos[0] - m[0]).abs() < 100.0 && (p.pos[1] - m[1]).abs() < 100.0 && (0.0..80.0).contains(&(b.0[2] - p.pos[2]))) { continue; }
            if is_rug(&c[*k].id, b.0, b.1) && up < 40.0 { rugs.push(i); }
            else if (thin || c[*k].id.contains("tapestry")) && near(b).first().is_some_and(|w| w.1 < 48.0) { on_wall.push(i); }
            else if c[*k].id.contains("tapestry") {}
            else if up < 30.0 { ground.push(i); }
            else if near(b).first().is_some_and(|w| w.1 < 40.0) { on_wall.push(i); }
            else if c[*k].tag == *b"LIGH" && ["lantern", "lamp", "chandelier"].iter().any(|w| c[*k].id.contains(w)) { lamps.push(i); }
        }
        // слияние стоящего рядом в места: стулья — к столу, ширма — к кровати, свеча — к ближайшему
        let groups = merge_near(c, &things, &ground);
        // места: чем заняты, у каких стен
        let mut count = [0usize; ROLES];
        let mut add = |roots: &[usize], under: &[usize], role: Role, body: (V3, V3)| {
            let m = center(&body);
            let Some((t, walls)) = at(m[0], m[1], body.0[2]).copied() else { return };
            let w: Vec<usize> = if role == Role::Rug { vec![] } else { near(&body).iter().filter(|w| w.1 < NEAR_WALL).map(|w| w.0).collect() };
            // угол — две соседние стены; первая по часовой стрелке становится южной
            let (n, d) = match (w.first(), w.iter().copied().find(|&d| w.contains(&((d + 1) % 4)) && walls[d])) { (_, Some(d)) => (2, d), (Some(&d), None) => (1, d), _ => (0, 2) };
            // шкаф или мешки посреди комнаты — от перегородки, которой у новой комнаты нет
            if n == 0 && matches!(role, Role::Hearth | Role::Bed | Role::Shelf | Role::Store | Role::Wall | Role::Other) { return; }
            let q = (6 - d) % 4;
            let local = |v: V3| { let l = rot_cw([v[0] - t[0], v[1] - t[1], v[2] - t[2]], q); [l[0] + h, l[1] + h, l[2]] };
            let turned = |b: &(V3, V3)| { let (a, z) = (local(b.0), local(b.1)); (std::array::from_fn(|k| a[k].min(z[k])), std::array::from_fn(|k| a[k].max(z[k]))) };
            let (mut items, mut solid) = (vec![], vec![]);
            // чем торгуют: сколько товара на месте, на чём он лежит
            let all: Vec<usize> = roots.iter().flat_map(|&r| load(r)).collect();
            let tag = |i: &usize| &c[things[*i].0].tag;
            let trade = if good.is_some() { trade_of(all.iter().map(tag), bookish) } else { 0 };
            let craft = good.is_some() && !stock.public && all.iter().any(|&i| { let r = &c[things[i].0]; is_trade(&r.id) || r.tag == *b"CONT" && is_crate(&r.id) });
            let goods = !stock.public && trade >= 3 || craft || role == Role::Wall && trade > 0;
            let role = if goods && matches!(role, Role::Table | Role::Shelf | Role::Store | Role::Other) { Role::Goods } else { role };
            let mut at_item: HashMap<usize, usize> = HashMap::new();
            for i in all.iter().copied().chain(under.iter().copied()) {
                let r = &c[things[i].0];
                let Some((id, cat)) = pick(r) else { continue };
                // случайный меч на чужом столе
                if good.is_some() && !goods && cat == Cat::Loot && r.tag != *b"BOOK" && !(stock.public && matches!(&r.tag, b"ALCH" | b"INGR")) { continue; }
                at_item.insert(i, items.len());
                items.push(DecorItem { id, cat, pos: local(r.pos), rot: turn_rot(r.rot, quarter_rad(q)), sc: r.sc, from: ci as u32 });
                if !under.contains(&i) { solid.push(turned(&things[i].1)); }
            }
            if role == Role::Hearth {
                let b = &things[roots.iter().copied().find(|&i| c[things[i].0].id.contains("fireplace")).unwrap_or(roots[0])].1;
                items.extend(fires.iter().filter(|r| hits(b, &(r.pos, r.pos), 30.0)).filter_map(|r| pick(r).map(|(id, cat)| DecorItem { id, cat, pos: local(r.pos), rot: r.rot, sc: r.sc, from: ci as u32 })));
            }
            // трава без грядки, крышка без ящика
            if items.is_empty() || role == Role::Other && items.len() == 1 && (items[0].id.starts_with("flora_grass") || items[0].id.contains("_lid_")) { return; }
            // фонарь подтягивается к своему крюку: в игре между ними бывает зазор
            if let (Role::Lamp, [a, b, ..]) = (role, &solid[..]) { items[0].pos[2] += (b.0[2] - a.1[2] + 2.0).max(0.0); }
            count[role as usize] += 1;
            let zone = Zone { role, walls: n, items, solid, rugs: under.iter().map(|&i| turned(&things[i].1)).collect(), good: good.filter(|_| goods), loads: stock.native(roots.iter().map(|&i| c[things[i].0].pos)), clerk: None, gaps: [None; 4] };
            if role == Role::Goods && !craft {
                // то же место с товаром других лавок
                let on: Vec<(usize, Vec<usize>)> = roots.iter().filter_map(|r| Some((*at_item.get(r)?, load(*r)[1..].iter().filter_map(|i| at_item.get(i).copied()).collect::<Vec<_>>()))).filter(|o| !o.1.is_empty()).collect();
                let n = book.zones.len();
                for g in 0..stock.kinds { for t in 0..3 { book.zones.extend(stock.dress(&zone, &on, g, n + t, models)); } }
            }
            book.native += 1;
            book.zones.push(zone);
        };
        let mut free_rugs = rugs.clone();
        for (g, b, main) in &groups {
            let store = g.iter().any(|&i| { let r = &c[things[i].0]; r.tag == *b"CONT" && !r.id.starts_with("flora_") });
            let role = main.unwrap_or(if store { Role::Store } else { Role::Other });
            // ковёр под столом или кроватью — часть места
            let under: Vec<usize> = if matches!(role, Role::Table | Role::Bed) {
                rugs_under(&things, &free_rugs, b)
            } else { vec![] };
            free_rugs.retain(|i| !under.contains(i));
            add(g, &under, role, *b);
        }
        for i in free_rugs { add(&[], &[i], Role::Rug, things[i].1); }
        // стойки для оружия висят рядом по нескольку, оружие лежит сразу на двух: всё вместе — одно место
        let (mut racks, mut on_wall): (Vec<usize>, Vec<usize>) = on_wall.into_iter().partition(|&i| is_rack(&c[things[i].0].id));
        while let Some(first) = racks.pop() {
            let mut v = vec![first];
            let mut n = 0;
            while n < v.len() { let b = things[v[n]].1; racks.retain(|&j| { let near = gap(&b, &things[j].1) < 40.0 && (b.0[2] - things[j].1.0[2]).abs() < 30.0; if near { v.push(j); } !near }); n += 1; }
            v.sort();
            let body = v.iter().map(|&i| things[i].1).reduce(join).unwrap_or_default();
            on_wall.retain(|&j| { let b = &things[j].1; let held = matches!(&c[things[j].0].tag, b"WEAP" | b"ARMO") && gap(&body, b) < 8.0 && hits(&([0.0, 0.0, body.0[2]], [1.0, 1.0, body.1[2]]), &([0.0, 0.0, b.0[2]], [1.0, 1.0, b.1[2]]), 0.0); if held { v.push(j); } !held });
            add(&v, &[], Role::Shelf, v.iter().map(|&i| things[i].1).reduce(join).unwrap_or_default());
        }
        // бра — свет, а не украшение стены
        for i in on_wall { let r = &c[things[i].0]; add(&[i], &[], if !kit.hearth.is_empty() && r.tag == *b"LIGH" && !r.id.contains("candle") { Role::Lamp } else { Role::Wall }, things[i].1); }
        for i in lamps {
            // фонарь — вместе с крюком, на котором висит
            let mut v = vec![i];
            v.extend((0..things.len()).filter(|&j| c[things[j].0].id.contains("hook") && pick(&c[things[j].0]).is_some() && gap(&things[i].1, &things[j].1) < 8.0 && (things[j].1.0[2] - things[i].1.1[2]).abs() < 24.0));
            add(&v, &[], Role::Lamp, things[i].1);
        }
        // стойки: детали вплотную друг к другу, товар на них, торговец за ними
        let mut left = bars;
        while let Some(first) = left.pop() {
            let mut v = vec![first];
            let mut n = 0;
            while n < v.len() { let b = things[v[n]].1; left.retain(|&j| { let near = gap(&b, &things[j].1) < 12.0 && (b.0[2] - things[j].1.0[2]).abs() < 60.0; if near { v.push(j); } !near }); n += 1; }
            if v.len() < if stock.public { 3 } else { 4 } { continue; }
            v.sort();
            let body = v.iter().map(|&i| things[i].1).reduce(join).unwrap_or_default();
            let m = center(&body);
            let Some((t, _)) = at(m[0], m[1], body.0[2] + 8.0).copied() else { continue };
            let Some(who) = c.iter().filter(|r| r.tag == *b"NPC_" && !r.id.contains("guard") && (!stock.public || stock.sellers.contains(&r.id)) && (r.pos[2] - body.0[2]).abs() < 100.0).map(|r| (gap(&(r.pos, r.pos), &body), r.pos)).filter(|x| x.0 < 150.0).min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
            // сколько от стойки до стены комнаты: стена плитки, где кончается стойка
            let gaps = std::array::from_fn(|d| {
                let (dx, dy) = (DIRS[d].0 as f32, DIRS[d].1 as f32);
                let ends = |b: &(V3, V3)| if dx + dy > 0.0 { if dx > 0.0 { b.1[0] } else { b.1[1] } } else if dx < 0.0 { -b.0[0] } else { -b.0[1] };
                v.iter().map(|&i| things[i].1).filter(|b| ends(b) > ends(&body) - 8.0).find_map(|b| {
                    let p = center(&b);
                    let (t, w) = at(p[0], p[1], b.0[2] + 8.0)?;
                    let g = if dx != 0.0 { t[0] * dx + h } else { t[1] * dy + h } - ends(&body);
                    (w[d] && g < 48.0).then_some(g)
                })
            });
            let local = |p: V3| [p[0] - m[0] + h, p[1] - m[1] + h, p[2] - t[2]];
            let (mut items, mut on) = (vec![], vec![]);
            // табурет — к той стойке, что рядом
            let seats = at_bar.iter().copied().filter(|&i| from(i, &v) < 60.0);
            for i in v.iter().copied().chain(seats) {
                let mut kids = vec![];
                let root = items.len();
                for j in load(i) {
                    let r = &c[things[j].0];
                    let Some((id, cat)) = pick(r) else { continue };
                    if j != i { kids.push(items.len()); }
                    items.push(DecorItem { id, cat, pos: local(r.pos), rot: r.rot, sc: r.sc, from: ci as u32 });
                }
                if items.len() > root { on.push((root, kids)); }
            }
            let zone = Zone { role: Role::Counter, walls: 0, solid: v.iter().map(|&i| (local(things[i].1.0), local(things[i].1.1))).collect(), items, rugs: vec![], good, loads: stock.native(v.iter().map(|&i| c[things[i].0].pos)), clerk: Some(local(who.1)), gaps };
            count[Role::Counter as usize] += 1;
            let n = book.zones.len();
            for g in 0..stock.kinds { for t in 0..2 { book.zones.extend(stock.dress(&zone, &on, g, n + t, models)); } }
            book.native += 1;
            book.zones.push(zone);
        }
        // под высоким потолком крупных деталей висящее не снималось: доля стен и света — по остальным клеткам
        if wide.len() < tiles.len() && kit.double_inset == 0.0 { for r in [Role::Wall, Role::Lamp] { count[r as usize] = count[r as usize] * tiles.len() / (tiles.len() - wide.len()); } }
        if !tiles.is_empty() && count.iter().sum::<usize>() > 0 { book.recipes.push((tiles.len(), count)); }
    }
    book
}

/// раскладка дома: на каждом этаже комнаты стоят вплотную друг к другу, вход — прямо в первую. Лестница занимает
/// `flight` клеток подряд между комнатами соседних этажей (0 — без лестниц). Связи — как в `GridPlan::links`
pub type House = (Vec<Layout>, Vec<((i32, i32, usize), (i32, i32, usize))>);

pub fn house_layout(p: &Params, pats: &std::collections::HashSet<[Req; 4]>, flight: usize, rng: &mut Rng) -> Option<House> {
    use Req::*;
    let has = |q: [Req; 4]| pats.contains(&canon(q));
    let (center_ok, side_ok) = (has([Room, Room, Room, Room]), has([Room, Room, Room, Wall]));
    let floors = if flight > 0 { p.levels.clamp(1, 5) } else { 1 };
    let (lo, hi) = (p.room_min.clamp(2, 8), p.room_max.clamp(p.room_min.clamp(2, 8), 8));
    let n = 48;
    let mut out: Vec<Layout> = vec![];
    let mut links = vec![];
    // клетки лестниц и верхняя клетка последней из них со стороной к ней
    if p.jail.is_some() { return Some((vec![jail_layout(p.rooms, p.exit, rng)], vec![])); }
    if p.block && p.aisle { return Some((vec![aisle_layout(p.rooms, p.exit, rng)], vec![])); }
    let mut wells: Vec<(i32, i32)> = vec![];
    let mut from: Option<(i32, i32, usize)> = None;
    for f in 0..floors {
        let want = p.level_rooms.get(f).copied().filter(|_| floors > 1).unwrap_or(p.rooms).clamp(1, 12);
        let mut l = Layout { w: n, h: n, cells: vec![LCell::default(); (n * n) as usize], rooms: vec![], exit: None };
        let door_ok = |l: &Layout, x: i32, y: i32, d: usize| { let mut c = *l.at(x, y); if c.link[d] != Wall || c.part[d] { return false; } c.link[d] = Pass; has(if p.block { tunnel(l, &c) } else { c.link }) };
        for k in 0..want {
            let mut done = false;
            for _ in 0..200 {
                let (lo, hi) = p.parlor.filter(|_| f == 0 && k == 0).unwrap_or((lo, hi));
                let (mut w, mut h) = (rng.range(lo, hi), rng.range(lo, hi));
                if !side_ok { (w, h) = (2, 2); } else if !center_ok && w > 2 && h > 2 { if rng.chance(0.5) { w = 2 } else { h = 2 } }
                // залы три на три бывают только нарочно
                if p.block && w > 2 && h > 2 && !(p.parlor.is_some() && f == 0 && k == 0) { if rng.chance(0.5) { w = 2 } else { h = 2 } }
                // первая комната — у лестницы или посередине, следующая — у стороны одной из готовых
                let (x, y) = match (k, from) {
                    (0, Some((tx, ty, _))) => (tx - rng.range(0, w - 1), ty - rng.range(0, h - 1)),
                    (0, None) => (n / 2 - w / 2, n / 2 - h / 2),
                    _ => {
                        let r = l.rooms[rng.below(l.rooms.len())];
                        match rng.below(4) {
                            0 => (rng.range(r[0] - w + 1, r[0] + r[2] - 1), r[1] + r[3]),
                            1 => (r[0] + r[2], rng.range(r[1] - h + 1, r[1] + r[3] - 1)),
                            2 => (rng.range(r[0] - w + 1, r[0] + r[2] - 1), r[1] - h),
                            _ => (r[0] - w, rng.range(r[1] - h + 1, r[1] + r[3] - 1)),
                        }
                    }
                };
                if x < 2 || y < 2 || x + w > n - 2 || y + h > n - 2 { continue; }
                let area = || (y..y + h).flat_map(move |cy| (x..x + w).map(move |cx| (cx, cy)));
                if area().any(|(cx, cy)| l.at(cx, cy).used || wells.contains(&(cx, cy))) { continue; }
                let mut t = l.clone();
                for (cx, cy) in area() {
                    let link = std::array::from_fn(|d| { let (nx, ny) = (cx + DIRS[d].0, cy + DIRS[d].1); if nx >= x && ny >= y && nx < x + w && ny < y + h { Room } else { Wall } });
                    t.cells[(cy * n + cx) as usize] = LCell { used: true, room: Some(k as u16), link, door: [false; 4], part: [false; 4] };
                }
                t.rooms.push([x, y, w, h]);
                if k == 0 {
                    if let Some((tx, ty, d)) = from { if !door_ok(&t, tx, ty, d) { continue; } t.cells[(ty * n + tx) as usize].link[d] = Pass; }
                } else {
                    let mut doors: Vec<(i32, i32, usize)> = area().flat_map(|(cx, cy)| (0..4).map(move |d| (cx, cy, d))).filter(|&(cx, cy, d)| {
                        let (nx, ny) = (cx + DIRS[d].0, cy + DIRS[d].1);
                        t.at(nx, ny).used && t.at(nx, ny).room != Some(k as u16) && door_ok(&t, cx, cy, d) && door_ok(&t, nx, ny, (d + 2) % 4)
                    }).collect();
                    if doors.is_empty() { continue; }
                    rng.shuffle(&mut doors);
                    let (cx, cy, d) = doors[0];
                    t.cells[(cy * n + cx) as usize].link[d] = Pass;
                    t.cells[(cy * n + cx) as usize].door[d] = true;
                    t.cells[((cy + DIRS[d].1) * n + cx + DIRS[d].0) as usize].link[(d + 2) % 4] = Pass;
                }
                l = t;
                done = true;
                break;
            }
            if !done && k == 0 { return None; }
        }
        // свободная стена, за которой ничего нет
        let outer = |l: &Layout, wells: &[(i32, i32)]| -> Vec<(i32, i32, usize)> {
            l.used().flat_map(|(x, y)| (0..4).map(move |d| (x, y, d))).filter(|&(x, y, d)| { let s = (x + DIRS[d].0, y + DIRS[d].1); !l.at(s.0, s.1).used && !wells.contains(&s) && door_ok(l, x, y, d) }).collect()
        };
        if f == 0 && p.exit {
            let v: Vec<_> = outer(&l, &wells).into_iter().filter(|&(x, y, _)| l.at(x, y).room == Some(0)).collect();
            if v.is_empty() { return None; }
            let (x, y, d) = v[rng.below(v.len())];
            l.cells[(y * n + x) as usize].link[d] = Pass;
            l.exit = Some((x, y, d));
        }
        if p.block && f + 1 == floors { for l in out.iter_mut().chain([&mut l]) { partitions(l, rng); } }
        if f + 1 < floors {
            // лестница не перед входной дверью
            let ex = l.exit.map(|(x, y, d)| (x + DIRS[d].0, y + DIRS[d].1));
            let v: Vec<_> = outer(&l, &wells).into_iter().filter(|&(x, y, d)| (1..=flight as i32).all(|i| { let s = (x + i * DIRS[d].0, y + i * DIRS[d].1); Some(s) != ex && s.0 > 0 && s.1 > 0 && s.0 < n - 1 && s.1 < n - 1 && !l.at(s.0, s.1).used && !wells.contains(&s) })).collect();
            if v.is_empty() { return None; }
            let (x, y, d) = v[rng.below(v.len())];
            l.cells[(y * n + x) as usize].link[d] = Pass;
            let far = flight as i32 + 1;
            let top = (x + far * DIRS[d].0, y + far * DIRS[d].1, (d + 2) % 4);
            // за входом и под лестницей на следующем этаже комнат нет
            wells.extend((1..far).map(|i| (x + i * DIRS[d].0, y + i * DIRS[d].1)));
            links.push(((x, y, d), top));
            from = Some(top);
        }
        out.push(l);
    }
    // сетка — по габариту всех этажей
    let used: Vec<(i32, i32)> = out.iter().flat_map(|l| l.used().collect::<Vec<_>>()).chain(wells.iter().copied()).collect();
    let (x0, y0) = (used.iter().map(|c| c.0).min()?, used.iter().map(|c| c.1).min()?);
    let (x1, y1) = (used.iter().map(|c| c.0).max()?, used.iter().map(|c| c.1).max()?);
    for l in out.iter_mut() {
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        let cells = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))).map(|(x, y)| *l.at(x, y)).collect();
        *l = Layout { w, h, cells, rooms: l.rooms.iter().map(|r| [r[0] - x0, r[1] - y0, r[2], r[3]]).collect(), exit: l.exit.map(|e| (e.0 - x0, e.1 - y0, e.2)) };
    }
    let mv = |a: (i32, i32, usize)| (a.0 - x0, a.1 - y0, a.2);
    Some((out, links.into_iter().map(|(a, b)| (mv(a), mv(b))).collect()))
}

/// стороны клетки для выбора детали: внутри комнаты из туннельных деталей и за перегородкой — проём. Зал от трёх на
/// три клетки собран из деталей зала
fn tunnel(l: &Layout, c: &LCell) -> [Req; 4] {
    let open = c.room.and_then(|r| l.rooms.get(r as usize)).is_some_and(|r| r[2] >= 3 && r[3] >= 3);
    std::array::from_fn(|d| if c.part[d] || c.link[d] == Req::Room && !open { Req::Pass } else { c.link[d] })
}
pub fn tunnels(l: &Layout) -> Layout {
    let mut t = l.clone();
    for (a, b) in t.cells.iter_mut().zip(&l.cells) { if b.used { a.link = tunnel(l, b); } }
    t
}

/// перегородки внутри комнат: комната остаётся проходимой. Иногда в другом проёме — дверь
fn partitions(l: &mut Layout, rng: &mut Rng) {
    for r in l.rooms.clone() {
        if r[2] < 2 || r[3] < 2 || r[2] >= 3 && r[3] >= 3 { continue; }
        let mut edges: Vec<(i32, i32, usize)> = (r[1]..r[1] + r[3]).flat_map(|y| (r[0]..r[0] + r[2]).flat_map(move |x| [(x, y, 0), (x, y, 1)])).filter(|e| l.at(e.0, e.1).link[e.2] == Req::Room).collect();
        rng.shuffle(&mut edges);
        let mut left = 1 + usize::from(r[2] * r[3] > 4);
        let set = |l: &mut Layout, (x, y, d): (i32, i32, usize), part: bool| for (x, y, d) in [(x, y, d), (x + DIRS[d].0, y + DIRS[d].1, (d + 2) % 4)] {
            let w = l.w;
            let c = &mut l.cells[(y * w + x) as usize];
            c.link[d] = if part { Req::Wall } else { Req::Pass };
            if part { c.part[d] = true; }
        };
        let whole = |l: &Layout| {
            let mut seen = vec![(r[0], r[1])];
            let mut n = 0;
            while n < seen.len() { let (x, y) = seen[n]; for d in (0..4).filter(|&d| l.at(x, y).link[d] != Req::Wall) { let s = (x + DIRS[d].0, y + DIRS[d].1); if s.0 >= r[0] && s.1 >= r[1] && s.0 < r[0] + r[2] && s.1 < r[1] + r[3] && !seen.contains(&s) { seen.push(s); } } n += 1; }
            seen.len() as i32 == r[2] * r[3]
        };
        let mut rest = vec![];
        for e in edges {
            if left > 0 { let mut t = l.clone(); set(&mut t, e, true); if whole(&t) { *l = t; left -= 1; continue; } }
            rest.push(e);
        }
        if let Some(&e) = rest.first().filter(|_| rng.chance(0.4)) { set(l, e, false); l.cells[(e.1 * l.w + e.0) as usize].door[e.2] = true; }
    }
}

/// казарма: проход и спальни в одну клетку по обе стороны от него, между спальнями перегородки
fn aisle_layout(rooms: usize, exit: bool, rng: &mut Rng) -> Layout {
    let n = rooms.clamp(2, 12) as i32;
    let one = if n >= 4 { (n + 1) / 2 } else { n };
    let (rows, long) = ([one, n - one], one);
    let turned = rng.chance(0.5);
    let (w, h) = if turned { (3, long) } else { (long, 3) };
    let mut l = Layout { w, h, cells: vec![LCell::default(); (w * h) as usize], rooms: vec![], exit: None };
    // координаты: вдоль прохода и поперёк (1 — сам проход)
    let at = |a: i32, b: i32| if turned { (b, a) } else { (a, b) };
    let side = |along: bool, plus: bool| match (along != turned, plus) { (true, true) => 1, (true, false) => 3, (false, true) => 0, _ => 2 };
    let (x, y) = at(0, 1);
    l.rooms.push(if turned { [x, y, 1, long] } else { [x, y, long, 1] });
    for a in 0..long {
        let (x, y) = at(a, 1);
        let c = l.cells.get_mut((y * w + x) as usize).unwrap();
        (c.used, c.room) = (true, Some(0));
        if a > 0 { c.link[side(true, false)] = Req::Room; }
        if a + 1 < long { c.link[side(true, true)] = Req::Room; }
        for plus in [false, true] { if a < rows[usize::from(plus)] { c.link[side(false, plus)] = Req::Pass; c.door[side(false, plus)] = true; } }
    }
    for (b, len, back) in [(0, rows[0], true), (2, rows[1], false)] {
        for a in 0..len {
            let (x, y) = at(a, b);
            let id = l.rooms.len() as u16;
            l.rooms.push([x, y, 1, 1]);
            let c = l.cells.get_mut((y * w + x) as usize).unwrap();
            (c.used, c.room) = (true, Some(id));
            c.link[side(false, back)] = Req::Pass;
            if a > 0 { c.part[side(true, false)] = true; }
            if a + 1 < len { c.part[side(true, true)] = true; }
        }
    }
    if exit {
        let a = if rng.chance(0.5) { 0 } else { long - 1 };
        let (x, y) = at(a, 1);
        let d = side(true, a > 0);
        l.cells[(y * w + x) as usize].link[d] = Req::Pass;
        l.exit = Some((x, y, d));
    }
    l
}

/// тюрьма: коридор, камеры в клетку по обе его стороны и комната стражи два на два в начале. Проход к камере — дверь
fn jail_layout(rooms: usize, exit: bool, rng: &mut Rng) -> Layout {
    let n = rooms.clamp(2, 12) as i32;
    let one = if n >= 4 { (n + 1) / 2 } else { n };
    let (turned, flip) = (rng.chance(0.5), rng.chance(0.5));
    let (long, wide) = (one + 2, if n >= 4 { 3 } else { 2 });
    let (w, h) = if turned { (wide, long) } else { (long, wide) };
    let mut l = Layout { w, h, cells: vec![LCell::default(); (w * h) as usize], rooms: vec![], exit: None };
    // вдоль коридора (стража — в начале) и поперёк: 1 — сам коридор
    let at = |a: i32, b: i32| { let a = if flip { long - 1 - a } else { a }; if turned { (b, a) } else { (a, b) } };
    let side = |along: bool, plus: bool| match (along != turned, plus != (along && flip)) { (true, true) => 1, (true, false) => 3, (false, true) => 0, _ => 2 };
    let mut set = |a: i32, b: i32, room: Option<u16>, links: &[(usize, Req)], door: Option<usize>| {
        let (x, y) = at(a, b);
        let c = &mut l.cells[(y * w + x) as usize];
        (c.used, c.room) = (true, room);
        for (d, r) in links { c.link[*d] = *r; }
        if let Some(d) = door { c.door[d] = true; }
    };
    for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let mut v = vec![(side(true, a == 0), Req::Room), (side(false, b == 0), Req::Room)];
        if (a, b) == (1, 1) { v.push((side(true, true), Req::Pass)); }
        set(a, b, Some(0), &v, None);
    }
    let mut cells = vec![];
    for a in 0..one {
        let mut v = vec![(side(true, false), Req::Pass)];
        if a + 1 < one { v.push((side(true, true), Req::Pass)); }
        for (b, len) in [(0, one), (2, n - one)] { if a < len && b < wide { v.push((side(false, b == 2), Req::Pass)); cells.push((a + 2, b)); } }
        set(a + 2, 1, None, &v, None);
    }
    for (i, (a, b)) in cells.iter().enumerate() { let d = side(false, *b == 0); set(*a, *b, Some(i as u16 + 1), &[(d, Req::Pass)], Some(d)); }
    let (p, q) = (at(0, 0), at(1, 1));
    l.rooms.push([p.0.min(q.0), p.1.min(q.1), 2, 2]);
    for (a, b) in cells { let (x, y) = at(a, b); l.rooms.push([x, y, 1, 1]); }
    if exit {
        let (x, y) = at(0, if rng.chance(0.5) { 0 } else { 1 });
        let d = side(true, false);
        l.cells[(y * w + x) as usize].link[d] = Req::Pass;
        l.exit = Some((x, y, d));
    }
    l
}

/// комната при обстановке
struct Spot { hall: bool, tiles: Vec<(V3, [Req; 4])>, area: (V3, V3), busy: Vec<(V3, V3)>, rugs: Vec<(V3, V3)>, doors: Vec<V3>, load: f32, depth: usize }

impl Spot {
    /// после постановки `add` от каждой двери можно дойти до остальных и подойти к `to`
    fn walkable(&self, add: &[(V3, V3)], to: Option<&(V3, V3)>) -> bool {
        let s = 16.0;
        let (w, h) = (((self.area.1[0] - self.area.0[0]) / s) as i32, ((self.area.1[1] - self.area.0[1]) / s) as i32);
        let z = self.area.0[2];
        let free = |x: i32, y: i32| {
            let (px, py) = (self.area.0[0] + (x as f32 + 0.5) * s, self.area.0[1] + (y as f32 + 0.5) * s);
            !self.busy.iter().chain(add).any(|b| b.0[2] < z + 90.0 && b.1[2] > z + 14.0 && px > b.0[0] - 18.0 && px < b.1[0] + 18.0 && py > b.0[1] - 18.0 && py < b.1[1] + 18.0)
        };
        let cell = |p: &V3| ((((p[0] - self.area.0[0]) / s) as i32).clamp(0, w - 1), (((p[1] - self.area.0[1]) / s) as i32).clamp(0, h - 1));
        let Some(first) = self.doors.first() else { return true };
        let mut seen = vec![false; (w * h) as usize];
        let mut v = vec![cell(first)];
        while let Some((x, y)) = v.pop() {
            if x < 0 || y < 0 || x >= w || y >= h || seen[(y * w + x) as usize] || !free(x, y) { continue; }
            seen[(y * w + x) as usize] = true;
            v.extend(DIRS.iter().map(|d| (x + d.0, y + d.1)));
        }
        let near = |b: &(V3, V3), r: f32| (0..h).any(|y| (0..w).any(|x| seen[(y * w + x) as usize] && { let (px, py) = (self.area.0[0] + (x as f32 + 0.5) * s, self.area.0[1] + (y as f32 + 0.5) * s); px > b.0[0] - r && px < b.1[0] + r && py > b.0[1] - r && py < b.1[1] + r }));
        self.doors.iter().all(|d| near(&(*d, *d), 24.0)) && to.is_none_or(|b| near(b, 40.0))
    }
}

/// висит ли гобелен как в игре: со стороны комнаты полотно ничем не закрыто (ни балкой, ни стойкой, ни стеной), а
/// позади него — стена. `axis`, `sign` — куда смотрит полотно
fn hangs_clear(walls: &super::intseal::World, cloth: &super::intseal::World, axis: usize, sign: f32) -> bool {
    const N: usize = 8;
    let along = 1 - axis;
    let mut dir = [0.0; 3];
    dir[axis] = -sign;
    let (mut all, mut wall) = (0, 0);
    for i in 0..N { for j in 0..N {
        let at = |k: usize, i: usize| cloth.lo[k] + (cloth.hi[k] - cloth.lo[k]) * (i as f32 + 0.5) / N as f32;
        let mut from = [0.0; 3];
        (from[along], from[2], from[axis]) = (at(along, i), at(2, j), (cloth.lo[axis] + cloth.hi[axis]) / 2.0 + sign * 45.0);
        let Some((t, _)) = cloth.ray(from, dir, 90.0) else { continue };
        all += 1;
        if let Some((w, _)) = walls.ray(from, dir, t + 48.0) { if w < t - 0.2 { return false; } wall += 1; }
    } }
    all > 0 && wall * 5 >= all * 4
}

/// габариты стойки в системе места: калитка и всё остальное
fn counter_boxes(z: &Zone, models: &HashMap<String, Geom>) -> (Vec<(V3, V3)>, Vec<(V3, V3)>) {
    let of = |door: bool| z.items.iter().filter(|i| (i.id == BAR_DOOR) == door && is_bar(&i.id)).filter_map(|i| models.get(&i.id).map(|g| world_box(g, i.pos, i.rot, i.sc))).collect();
    (of(true), of(false))
}

/// где встанет стойка: у тех же стен, что и в игре, с проходом с остальных сторон, а торговец и покупатель могут
/// подойти к своей стороне. Возвращает место, поворот и точку
fn place_counter(book: &HouseBook, models: &HashMap<String, Geom>, good: usize, r: &Spot, gates: &[(V3, V3)], h: f32, rng: &mut Rng) -> Option<(usize, usize, V3)> {
    let mut ids: Vec<usize> = (0..book.zones.len()).filter(|&i| book.zones[i].role == Role::Counter && book.zones[i].good.is_none_or(|g| g == good)).collect();
    rng.shuffle(&mut ids);
    for zi in ids {
        let z = &book.zones[zi];
        let (_, solid) = counter_boxes(z, models);
        let Some(body) = solid.iter().copied().reduce(join) else { continue };
        let mut spots = vec![];
        for q in 0..4 {
            let b = put_box(&body, h, [0.0; 3], q);
            // ближняя (0) и дальняя (1) стены по каждой оси
            let side = |d: usize| z.gaps[(d + 4 - q) % 4];
            let along = |k: usize| -> Vec<f32> {
                let (lo, hi) = if k == 0 { (side(3), side(1)) } else { (side(2), side(0)) };
                let (near, far) = (r.area.0[k] - b.0[k], r.area.1[k] - b.1[k]);
                match (lo, hi) {
                    (Some(a), Some(z)) => if (near + a - far + z).abs() < 6.0 { vec![near + a] } else { vec![] },
                    (Some(a), None) => if near + a <= far - 64.0 { vec![near + a] } else { vec![] },
                    (None, Some(z)) => if far - z >= near + 64.0 { vec![far - z] } else { vec![] },
                    _ => { let n = ((far - near - 128.0) / 32.0).floor() as i32; (0..=n.min(40)).map(|i| near + 64.0 + i as f32 * 32.0).collect() }
                }
            };
            for x in along(0) { for y in along(1) { spots.push((q, [x, y, r.area.0[2]])); } }
        }
        rng.shuffle(&mut spots);
        for (q, c) in spots.into_iter().take(40) {
            let boxes: Vec<(V3, V3)> = solid.iter().map(|b| put_box(b, h, c, q)).collect();
            if boxes.iter().any(|b| gates.iter().chain(&r.busy).any(|g| hits(b, g, 0.0))) { continue; }
            let Some(p) = z.clerk.map(|p| put(p, h, c, q)) else { continue };
            if (0..2).any(|k| p[k] < r.area.0[k] + 32.0 || p[k] > r.area.1[k] - 32.0) { continue; }
            let to = (p, p);
            if r.walkable(&boxes, Some(&to)) && r.walkable(&boxes, boxes.iter().copied().reduce(join).as_ref()) { return Some((zi, q, c)); }
        }
    }
    None
}

/// обстановка дома по комнатам: кровать — в дальней от входа, стол — у входа, остальное — где свободнее; у раскладки
/// с коридорами в них — свет, гобелены и вещи у стен. `built` — поставленные детали: по ним проверяются гобелены и ковры
#[allow(clippy::too_many_arguments)]
/// насколько отодвинуть место от стены или придвинуть к ней, чтобы вещи не входили в стену, а висящее её касалось
fn fit_wall(shell: &super::intsettle::World, z: &Zone, h: f32, c: V3, q: usize, sh: f32) -> Option<[f32; 2]> {
    let d = DIRS[(2 + q) % 4];
    let bx: Vec<(V3, V3)> = z.solid.iter().map(|b| put_box(&([b.0[0] + sh, b.0[1], b.0[2]], [b.1[0] + sh, b.1[1], b.1[2]]), h, c, q)).collect();
    let hung = z.walls > 0 && bx.iter().all(|b| b.0[2] > c[2] + 24.0);
    let steps: &[f32] = if z.walls == 0 { &[0.0] } else { &[0.0, 8.0, -8.0, 16.0, -16.0, 24.0, -24.0, 32.0, 40.0, 48.0] };
    steps.iter().map(|s| [-d.0 as f32 * s, -d.1 as f32 * s]).find(|m| {
        let mv = |b: &(V3, V3), g: f32, lo: f32| -> (V3, V3) { ([b.0[0] + m[0] - g, b.0[1] + m[1] - g, b.0[2] - g.min(0.0) + lo], [b.1[0] + m[0] + g, b.1[1] + m[1] + g, b.1[2] + g.min(0.0)]) };
        // висящее чуть входит в стену, как и в игре
        let deep = |b: &(V3, V3)| { let s = if hung { -8.0 } else { -3.0 }; let t = mv(b, s, if hung { 0.0 } else { 8.0 }); (0..3).all(|k| t.0[k] < t.1[k]) && shell.touches(t.0, t.1) };
        !bx.iter().skip(usize::from(z.role == Role::Lamp)).any(deep) && (!hung || bx.iter().take(if z.role == Role::Lamp { 1 } else { bx.len() }).any(|b| { let t = mv(b, 3.0, 0.0); shell.touches(t.0, t.1) }))
    })
}

pub fn furnish_house(plan: &GridPlan, pieces: &[Piece], kit: &KitDef, book: &HouseBook, models: &HashMap<String, Geom>, built: &[Place], o: &DecorOpts, origin: V3, seed: u64) -> Vec<Place> {
    let mut out = vec![];
    let mut shell = super::intsettle::World::default();
    let mut walls = super::intseal::World::new();
    for p in built.iter().filter(|p| p.kind != PlaceKind::Decor) { if let Some(g) = models.get(&p.id) { shell.add_placed(g, p.pos, p.rot, p.sc); walls.add(g, p.pos, p.rot, p.sc, 0); } }
    if book.zones.is_empty() || book.recipes.is_empty() { return out; }
    let mut rng = Rng::new(seed ^ 0x4005E);
    let h = kit.step / 2.0;
    let fz = grid_floor(pieces);
    let mut rooms: Vec<Spot> = vec![];
    // место из клеток `cells` (центр — с полом, связи)
    let spot = |cells: Vec<(V3, [Req; 4])>, hall: bool, depth: usize| -> Spot {
        let mut s = Spot { hall, tiles: vec![], area: ([0.0; 3], [0.0; 3]), busy: vec![], rugs: vec![], doors: vec![], load: 0.0, depth };
        for (c, link) in cells {
            for d in (0..4).filter(|&d| link[d] == Req::Pass) {
                let (dx, dy) = (DIRS[d].0 as f32, DIRS[d].1 as f32);
                s.doors.push([c[0] + dx * (h - 40.0), c[1] + dy * (h - 40.0), c[2]]);
                // перед проёмом свободно
                let m = [c[0] + dx * (h - 56.0), c[1] + dy * (h - 56.0)];
                let (ax, ay) = if dx != 0.0 { (56.0, 64.0) } else { (64.0, 56.0) };
                s.busy.push(([m[0] - ax, m[1] - ay, c[2] + 200.0], [m[0] + ax, m[1] + ay, c[2] + 201.0]));
            }
            s.tiles.push((c, link));
        }
        let c0 = s.tiles[0].0;
        let c1 = s.tiles[s.tiles.len() - 1].0;
        s.area = ([c0[0] - h, c0[1] - h, c0[2]], [c1[0] + h, c1[1] + h, c0[2] + kit.step]);
        s
    };
    for (k, (l, _)) in plan.levels.iter().enumerate() {
        let lo = level_origin(plan, kit, origin, k);
        let at = |x: i32, y: i32| { let c = cell_center(l, kit.step, lo, x, y); ([c[0], c[1], c[2] + fz], l.at(x, y).link) };
        // порядок комнат от входа: в доме комната пристраивается к готовым, поэтому хватает номера; в раскладке с
        // коридорами — по длине пути
        let mut rank: Vec<usize> = (0..l.rooms.len()).collect();
        if !plan.house {
            let start = if k > 0 { let (x, y, _) = plan.links[k - 1].1; Some((x, y)) } else { l.exit.map(|e| (e.0, e.1)) };
            let mut far: HashMap<(i32, i32), usize> = HashMap::new();
            let mut queue: std::collections::VecDeque<((i32, i32), usize)> = start.into_iter().map(|s| (s, 0)).collect();
            while let Some(((x, y), n)) = queue.pop_front() {
                if !l.inside(x, y) || !l.at(x, y).used || far.contains_key(&(x, y)) { continue; }
                far.insert((x, y), n);
                for d in (0..4).filter(|&d| l.at(x, y).link[d] != Req::Wall) { queue.push_back(((x + DIRS[d].0, y + DIRS[d].1), n + 1)); }
            }
            let path = |r: &[i32; 4]| (r[1]..r[1] + r[3]).flat_map(|y| (r[0]..r[0] + r[2]).map(move |x| (x, y))).filter_map(|c| far.get(&c).copied()).min().unwrap_or(0);
            let mut v: Vec<usize> = (0..l.rooms.len()).collect();
            v.sort_by_key(|&i| path(&l.rooms[i]));
            for (n, i) in v.into_iter().enumerate() { rank[i] = n; }
        }
        for (ri, r) in l.rooms.iter().enumerate() {
            let cells = (r[1]..r[1] + r[3]).flat_map(|y| (r[0]..r[0] + r[2]).map(move |x| (x, y))).map(|(x, y)| at(x, y)).collect();
            rooms.push(spot(cells, false, k * 16 + rank[ri]));
        }
        for (x, y) in l.used().filter(|&(x, y)| l.at(x, y).room.is_none()) { rooms.push(spot(vec![at(x, y)], true, 0)); }
    }
    // проход под лестницей на соседний уровень: поворот, поворот и коридор обратно
    for (k, ((x, r, side), (_, e, _))) in plan.links.iter().copied().enumerate().filter(|_| !plan.house && plan.stair.is_some()) {
        let l = &plan.levels[k].0;
        let lo = level_origin(plan, kit, origin, k + 1);
        let (sx, back, to_e) = (DIRS[side].0, (side + 2) % 4, if e > r { 0 } else { 2 });
        let mut add = |cx: i32, cy: i32, open: [usize; 2]| {
            let c = cell_center(l, kit.step, lo, cx, cy);
            rooms.push(spot(vec![([c[0], c[1], c[2] + fz], std::array::from_fn(|d| if open.contains(&d) { Req::Pass } else { Req::Wall }))], true, 0));
        };
        let xt = x + sx * (plan.flight as i32 + 1);
        add(xt, r, [back, to_e]);
        add(xt, e, [back, (to_e + 2) % 4]);
        for i in 1..=plan.flight as i32 { add(x + sx * i, e, [side, back]); }
    }
    // проёмы: занятое место хранится отдельно от мебели, чтобы не мешать проверке прохода
    let mut gates: Vec<Vec<(V3, V3)>> = rooms.iter_mut().map(|r| std::mem::take(&mut r.busy).into_iter().map(|b| ([b.0[0], b.0[1], r.area.0[2]], [b.1[0], b.1[1], r.area.0[2] + 150.0])).collect()).collect();
    let halls: Vec<usize> = (0..rooms.len()).filter(|&i| rooms[i].hall).collect();
    let main: Vec<usize> = (0..rooms.len()).filter(|&i| !rooms[i].hall).collect();
    let total: usize = main.iter().map(|&i| rooms[i].tiles.len()).sum();
    // образец — дом похожего размера; число мест — по площади и густоте
    let (rt, rc) = {
        let mut v: Vec<&(usize, [usize; ROLES])> = book.recipes.iter().collect();
        v.sort_by_key(|r| (r.0 as i64 - total as i64).abs());
        v[rng.below(v.len().min(5))]
    };
    let thick = (o.density * 2.0).clamp(0.2, 1.6);
    let mut need = [0usize; ROLES];
    // у домов в готовом корпусе стены кривые: место подгоняется к здешней стене, очаг — по одному на комнату
    let bent = book.bent || !book.shell.zones.is_empty();
    let hearths = book.zones.iter().any(|z| z.role == Role::Hearth);
    for k in (0..ROLES).filter(|&k| k != Role::Hearth as usize) {
        // сундуков и корзин в маленьких домах игры втрое больше на клетку, чем в больших: берётся середина
        let more = if k == Role::Store as usize { 1.5 } else { 1.0 };
        let x = rc[k] as f32 * total as f32 / (*rt).max(1) as f32 * thick * more;
        need[k] = x as usize + usize::from(rng.chance(x.fract()));
    }
    // лавка: торговый зал — первая комната от входа (или следующая, если стойка в неё не встаёт)
    let shop = book.zones.iter().any(|z| z.good.is_some());
    let mut sales = if shop { main.iter().copied().min_by_key(|&i| rooms[i].depth) } else { None };
    if shop && !book.public { need[Role::Goods as usize] = need[Role::Goods as usize].max(4); }
    need[Role::Bed as usize] = need[Role::Bed as usize].clamp(usize::from(!main.is_empty()), main.len().max(1));
    if book.bunks { need[Role::Bed as usize] = need[Role::Bed as usize].max((rc[Role::Bed as usize] as f32 * total as f32 / (*rt).max(1) as f32 * thick).ceil() as usize).max(main.len()).min(total); }
    // в таверне едят в зале: по столу на четыре клетки
    // в гостиной поместья — по столу на шесть
    let seats = if book.public { sales.map_or(1, |i| rooms[i].tiles.len().div_ceil(4) + 1) } else { 1 };
    need[Role::Table as usize] = need[Role::Table as usize].max(seats);
    // шкаф есть не везде: у ферм — в одной из шести
    let shelves = book.recipes.iter().filter(|r| r.1[Role::Shelf as usize] > 0).count() * 2 >= book.recipes.len();
    need[Role::Shelf as usize] = need[Role::Shelf as usize].max(usize::from(shelves));
    // в караулке — стойка с оружием и ещё что-нибудь из полок
    let rack = |i: usize| book.zones[i].role == Role::Shelf && is_rack(&book.zones[i].items[0].id);
    if book.armed { need[Role::Shelf as usize] = need[Role::Shelf as usize].max(2); }
    need[Role::Lamp as usize] = need[Role::Lamp as usize].max(main.len());
    // у башен вся кладовая в одной комнате: в зале подземелья столько ящиков завалили бы и середину
    if bent { need[Role::Store as usize] = need[Role::Store as usize].min(total + total / 4); }
    if hearths { need[Role::Hearth as usize] = main.len(); }
    // камин — один на дом, там, где над комнатой нет другой
    let chimney = book.zones.iter().any(|z| z.role == Role::Hearth && z.walls > 0);
    if chimney { need[Role::Hearth as usize] = 1; }
    let roof = main.iter().map(|&i| rooms[i].depth / 16).fold(None, |a: Option<usize>, b| Some(a.map_or(b, |a| if plan.house { a.max(b) } else { a.min(b) }))).unwrap_or(0);
    if book.aisle && plan.house { need[Role::Bed as usize] = main.len() - 1; }
    if bent { need[Role::Table as usize] = need[Role::Table as usize].max(main.len()); }
    let last = rooms.iter().map(|r| r.depth).max().unwrap_or(0);
    let mut used = vec![false; book.zones.len()];
    let mut shown: std::collections::HashSet<usize> = Default::default();
    let mut grp = 1u32;
    // стены клеток, где гобелен уже висит: на одной стене одной детали он один
    let mut hung: std::collections::HashSet<(i32, i32, i32, usize)> = Default::default();
    if shop {
        let mut order = main.clone();
        order.sort_by_key(|&i| rooms[i].depth);
        for ri in order {
            let Some((zi, q, c)) = place_counter(book, models, o.goods, &rooms[ri], &gates[ri], h, &mut rng) else { continue };
            let z = &book.zones[zi];
            for i in z.items.iter().filter(|i| o.allows(i.cat)) { out.push(Place { id: i.id.clone(), pos: put(i.pos, h, c, q), rot: turn_rot(i.rot, quarter_rad(q)), sc: i.sc, kind: PlaceKind::Decor, dest: None, grp }); }
            grp += 1;
            shown.extend(&z.loads);
            let (door, solid) = counter_boxes(z, models);
            let r = &mut rooms[ri];
            let solid: Vec<(V3, V3)> = solid.iter().map(|b| put_box(b, h, c, q)).collect();
            // вплотную к стойке ничего не ставится, полка на стене над ней — можно
            gates[ri].extend(solid.iter().map(|b| ([b.0[0] - 40.0, b.0[1] - 40.0, r.area.0[2]], [b.1[0] + 40.0, b.1[1] + 40.0, r.area.0[2] + 70.0])));
            r.busy.extend(solid);
            // к торговцу можно пройти через калитку, а его место и сама калитка остаются свободными
            gates[ri].extend(door.iter().map(|b| { let b = put_box(b, h, c, q); ([b.0[0] - 40.0, b.0[1] - 40.0, b.0[2] - 40.0], [b.1[0] + 40.0, b.1[1] + 40.0, b.1[2]]) }));
            if let Some(p) = z.clerk.map(|p| put(p, h, c, q)) {
                gates[ri].push(([p[0] - 40.0, p[1] - 40.0, r.area.0[2]], [p[0] + 40.0, p[1] + 40.0, r.area.0[2] + 150.0]));
                r.doors.push([p[0], p[1], r.area.0[2]]);
            }
            sales = Some(ri);
            break;
        }
    }
    // зал таверны, торговый зал, гостиная поместья: кроватям там не место
    let front = sales.or_else(|| main.iter().copied().filter(|_| book.hall || book.aisle && plan.house).min_by_key(|&i| rooms[i].depth));
    let dine = front.filter(|_| !book.public && book.hall).map_or(0, |i| (rooms[i].tiles.len() + 3) / if bent { 4 } else { 6 });
    if dine > 0 { need[Role::Table as usize] = need[Role::Table as usize].max(dine + 1); need[Role::Rug as usize] = need[Role::Rug as usize].max(1); }
    let mut beds = vec![0usize; rooms.len()];
    // только место со светом: торшер или лампа на стене
    let only_lit = std::cell::Cell::new(false);
    let holy = |i: usize| book.zones[i].items.iter().any(|t| book.must.iter().any(|m| pat_match(m, &t.id)));
    let only_holy = std::cell::Cell::new(false);
    // камин — у стены без окна
    let blank = std::cell::Cell::new(true);
    let shines = |i: usize| book.zones[i].items.iter().any(|t| t.id.starts_with("light"));
    // поставить место назначения `role` в комнату `ri`; `tile` — только в эту клетку
    let mut place = |rooms: &mut Vec<Spot>, ri: usize, role: Role, tile: Option<usize>, rng: &mut Rng, out: &mut Vec<Place>| -> bool {
        let mut ids: Vec<usize> = (0..book.zones.len()).filter(|&i| book.zones[i].role == role && book.zones[i].good.is_none_or(|g| g == o.goods) && (!only_lit.get() || shines(i)) && (!only_holy.get() || holy(i))).collect();
        rng.shuffle(&mut ids);
        // сначала ещё не стоявшее в этом доме
        // фонарь — сначала на крюке; гобеленов и настенных полок — в той же доле, что в игре: одно другим не заменяется
        ids.sort_by_key(|&i| (role == Role::Lamp && book.zones[i].items.len() < 2, used[i] || book.zones[i].loads.iter().any(|l| shown.contains(l))));
        if role == Role::Shelf && book.armed && !(0..used.len()).any(|i| used[i] && rack(i)) { ids.sort_by_key(|&i| !rack(i)); }
        // в гостиную — столы, за которыми сидят несколько человек
        if role == Role::Table && dine > 0 && Some(ri) == front { ids.sort_by_key(|&i| (used[i], book.zones[i].items.iter().filter(|t| is_seat(&t.id)).count() < 3)); }
        if let (Role::Wall, None, Some(&f)) = (role, tile, ids.get(rng.below(ids.len().max(1)))) {
            let cloth = |i: usize| book.zones[i].items[0].id.contains("tapestry");
            ids.retain(|&i| cloth(i) == cloth(f));
        }
        for &zi in ids.iter().take(40) {
            let z = &book.zones[zi];
            let r = &rooms[ri];
            let mut spots: Vec<(usize, usize, f32)> = vec![];
            for (ti, (_, link)) in r.tiles.iter().enumerate().filter(|(i, _)| tile.is_none_or(|t| t == *i)) {
                for q in 0..4 {
                    let wall = |d: usize| link[(d + q) % 4] == Req::Wall;
                    // место из угла годится и к ровной стене, но в углу лучше
                    let ok = match z.walls { 0 => true, 1 => wall(2), _ => wall(2) && wall(3) };
                    if ok { for sh in if z.walls == 2 || role == Role::Lamp { &[0.0f32][..] } else { &[0.0, 32.0, -32.0, 64.0, -64.0, 96.0, -96.0, 128.0, -128.0, 160.0, -160.0][..if bent { 11 } else { 7 }] } { spots.push((ti, q, *sh)); } }
                    else if z.walls == 2 && wall(2) && role == Role::Store { for sh in [32.0f32, 64.0, 0.0] { spots.push((ti, q, sh)); } }
                }
            }
            rng.shuffle(&mut spots);
            let cloth = role == Role::Wall && z.items[0].id.contains("tapestry");
            // гобелен висит ближе к середине стены: у краёв плитки его режут стойки и балки
            if cloth { spots.retain(|s| s.2.abs() < 80.0); spots.sort_by_key(|s| s.2.abs() as i32); }
            for (ti, q, sh) in spots.into_iter().take(60) {
                let mut c = r.tiles[ti].0;
                if bent && role != Role::Rug && (role != Role::Lamp || z.walls > 0) {
                    // подгонка сдвигает не больше чем на 48: что занято и с таким запасом, проверять незачем
                    if z.solid.iter().any(|b| { let b = put_box(&([b.0[0] + sh, b.0[1], b.0[2]], [b.1[0] + sh, b.1[1], b.1[2]]), h, c, q); r.busy.iter().chain(&gates[ri]).any(|x| hits(&b, x, -49.0)) }) { continue; }
                    let Some(d) = fit_wall(&shell, z, h, c, q, sh) else { continue };
                    (c[0], c[1]) = (c[0] + d[0], c[1] + d[1]);
                }
                let mv = |b: &(V3, V3)| put_box(&([b.0[0] + sh, b.0[1], b.0[2]], [b.1[0] + sh, b.1[1], b.1[2]]), h, c, q);
                let solid: Vec<(V3, V3)> = z.solid.iter().map(mv).collect();
                let rugs: Vec<(V3, V3)> = z.rugs.iter().map(mv).collect();
                // гобелен чуть уходит в толщу стены
                let edge = if role == Role::Hearth && chimney { -90.0 } else if role == Role::Wall || is_rack(&z.items[0].id) { -12.0 } else { 16.0 };
                // камин уходит в стену, а за ней ничего нет: ни комнаты, ни лестницы
                if role == Role::Hearth && chimney { let Some(d) = chimney_back(z, q, h) else { continue }; let c = r.tiles[ti].0; let b = [c[0] + d[0] * h * 2.0, c[1] + d[1] * h * 2.0];
                    // ниша окна за стеной: камин его закрыл бы
                    let win = |s: f32, z: f32| std::array::from_fn(|k| if k == 2 { c[2] + z } else { c[k] + d[k] * (h + 42.0) + s * if d[k] == 0.0 { 40.0 } else { 18.0 } });
                    if blank.get() && shell.touches(win(-1.0, 40.0), win(1.0, 160.0)) { continue; }
                    if shell.floor(b[0], b[1], c[2] + 8.0, c[2] + 200.0).is_some() || rooms.iter().flat_map(|r| &r.tiles).any(|t| (t.0[2] - c[2]).abs() < 8.0 && (t.0[0] - b[0]).hypot(t.0[1] - b[1]) < h) { continue; } }
                let inside = |b: &(V3, V3), m: f32| (0..2).all(|k| b.0[k] >= r.area.0[k] + m && b.1[k] <= r.area.1[k] - m);
                if !solid.iter().all(|b| inside(b, edge)) || !rugs.iter().all(|b| inside(b, 0.0)) { continue; }
                if solid.iter().any(|b| r.busy.iter().any(|x| hits(b, x, 3.0)) || gates[ri].iter().any(|x| hits(b, x, 0.0))) { continue; }
                if rugs.iter().any(|b| r.rugs.iter().any(|x| hits(&([b.0[0], b.0[1], 0.0], [b.1[0], b.1[1], 1.0]), &([x.0[0], x.0[1], 0.0], [x.1[0], x.1[1], 1.0]), 0.0))) { continue; }
                let side = (2 + q) % 4;
                let on = { let c = r.tiles[ti].0; (c[0] as i32, c[1] as i32, c[2] as i32, side) };
                // гобелен опускается и отходит от стены, пока его не перестанет что-либо закрывать
                let mut lift = [0.0f32; 3];
                if cloth {
                    if hung.contains(&on) { continue; }
                    let (axis, sign) = if DIRS[side].0 != 0 { (0, -DIRS[side].0 as f32) } else { (1, -DIRS[side].1 as f32) };
                    let it = &z.items[0];
                    let Some(g) = models.get(&it.id) else { continue };
                    let at = put([it.pos[0] + sh, it.pos[1], it.pos[2]], h, c, q);
                    let fit = [0.0f32, -6.0, -12.0, -18.0].iter().flat_map(|&dz| [0.0f32, 4.0, 8.0, 12.0, 18.0, 24.0][..if bent { 6 } else { 2 }].iter().map(move |out| { let mut v = [0.0, 0.0, dz]; v[axis] = sign * out; v })).find(|v| {
                        if solid[0].0[2] + v[2] < c[2] + 2.0_f32.min(solid[0].0[2] - c[2]) - 0.5 { return false; }
                        let mut cloth = super::intseal::World::new();
                        cloth.add(g, std::array::from_fn(|k| at[k] + v[k]), turn_rot(it.rot, quarter_rad(q)), it.sc, 0);
                        hangs_clear(&walls, &cloth, axis, sign)
                    });
                    let Some(v) = fit else { continue };
                    lift = v;
                }
                // фонарь подвешивается к здешнему потолку; где до него далеко, не вешается
                if let (Role::Lamp, Some(b)) = (role, solid.iter().copied().reduce(join).filter(|_| z.walls == 0 || !bent && !(z.items[0].cat == Cat::Light && !z.items[0].id.contains("lantern") && !kit.hearth.is_empty()))) {
                    let (x, y) = ((b.0[0] + b.1[0]) / 2.0, (b.0[1] + b.1[1]) / 2.0);
                    let held = |dz: f32| shell.touches([b.0[0], b.0[1], b.1[2] + dz - 4.0], [b.1[0], b.1[1], b.1[2] + dz + 4.0]);
                    if !held(0.0) {
                        let Some(dz) = shell.roof(x, y, b.1[2] - 48.0, b.1[2] + 64.0).map(|z| z - b.1[2] + 1.0).filter(|dz| held(*dz)) else { continue };
                        lift[2] = dz;
                    }
                }
                // ковёр не уходит краем в стену
                if rugs.iter().any(|b| shell.touches([b.0[0] + 6.0, b.0[1] + 6.0, b.1[2] + 6.0], [b.1[0] - 6.0, b.1[1] - 6.0, b.1[2] + 30.0])) { continue; }
                let body = solid.iter().copied().reduce(join);
                if !matches!(role, Role::Wall | Role::Lamp | Role::Rug) && !r.walkable(&solid, body.as_ref()) { continue; }
                for i in z.items.iter().filter(|i| o.allows(i.cat)) {
                    out.push(Place { id: i.id.clone(), pos: { let p = put([i.pos[0] + sh, i.pos[1], i.pos[2]], h, c, q); std::array::from_fn(|k| p[k] + lift[k]) }, rot: turn_rot(i.rot, quarter_rad(q)), sc: i.sc, kind: if kit.hearth.contains(&i.id) { PlaceKind::Piece } else { PlaceKind::Decor }, dest: None, grp });
                }
                grp += 1;
                if cloth { hung.insert(on); }
                used[zi] = true;
                shown.extend(&z.loads);
                let r = &mut rooms[ri];
                r.load += body.map_or(0.0, |b| if role == Role::Wall || role == Role::Lamp { 0.0 } else { (b.1[0] - b.0[0]) * (b.1[1] - b.0[1]) });
                r.busy.extend(solid);
                r.rugs.extend(rugs);
                return true;
            }
        }
        false
    };
    if !book.must.is_empty() {
        only_holy.set(true);
        let mut order = main.clone();
        order.sort_by_key(|&i| std::cmp::Reverse(rooms[i].tiles.len()));
        let roles: Vec<Role> = book.zones.iter().enumerate().filter(|(i, _)| holy(*i)).map(|(_, z)| z.role).collect();
        'must: for ri in order { for r in [Role::Table, Role::Other, Role::Shelf, Role::Store].into_iter().filter(|r| roles.contains(r)) {
            let from = out.len();
            // лучше у середины стены, чем в углу
            let mid: Vec<usize> = (0..rooms[ri].tiles.len()).filter(|&t| { let l = &rooms[ri].tiles[t].1; l.iter().filter(|x| **x == Req::Wall).count() == 1 && !l.contains(&Req::Pass) }).collect();
            if !mid.into_iter().map(Some).chain([None]).any(|t| place(&mut rooms, ri, r, t, &mut rng, &mut out)) { continue; }
            // ряды скамей: от алтаря в глубину зала, по две в ряд с проходом посередине
            let altar = out[from..].iter().find(|p| book.must.iter().any(|m| pat_match(m, &p.id))).and_then(|p| Some(center(&world_box(models.get(&p.id)?, p.pos, p.rot, p.sc))));
            let pew = book.pews.iter().filter(|p| o.allows(Cat::Clutter) && models.contains_key(*p)).nth(rng.below(book.pews.len().max(1)));
            if let (Some(a), Some((id, g))) = (altar, pew.and_then(|p| Some((p, models.get(p)?)))) {
                let r = &mut rooms[ri];
                let side = (0..4).min_by_key(|&d| (match d { 0 => r.area.1[1] - a[1], 1 => r.area.1[0] - a[0], 2 => a[1] - r.area.0[1], _ => a[0] - r.area.0[0] }) as i32).unwrap_or(0);
                let (dx, dy) = (-DIRS[side].0 as f32, -DIRS[side].1 as f32);
                // скамья — длинной стороной поперёк прохода
                let long_x = g.max[0] - g.min[0] >= g.max[1] - g.min[1];
                let turn = if long_x == (dy != 0.0) { 0.0 } else { std::f32::consts::FRAC_PI_2 };
                let half = (g.max[0] - g.min[0]).max(g.max[1] - g.min[1]) / 2.0;
                // проход — перед алтарём, но обе скамьи помещаются в зале
                for row in 0..4 { for s in [-1.0f32, 1.0] {
                    let (along, across) = (150.0 + row as f32 * 85.0, s * (half + 34.0));
                    let m = [a[0] + dx * along - dy * across, a[1] + dy * along + dx * across];
                    let p = Place { id: id.clone(), pos: [m[0], m[1], r.area.0[2] - g.min[2]], rot: [0.0, 0.0, turn], sc: 1.0, kind: PlaceKind::Decor, dest: None, grp: 800_000 + out.len() as u32 };
                    let b = world_box(g, p.pos, p.rot, 1.0);
                    if !(0..2).all(|k| b.0[k] >= r.area.0[k] + 40.0 && b.1[k] <= r.area.1[k] - 40.0) || r.busy.iter().chain(&gates[ri]).any(|x| hits(&b, x, 10.0)) { continue; }
                    out.push(p);
                    r.busy.push(b);
                } }
            }
            break 'must;
        } }
        only_holy.set(false);
    }
    for role in [Role::Hearth, Role::Goods, Role::Bed, Role::Table, Role::Shelf, Role::Lamp, Role::Store, Role::Other, Role::Rug, Role::Wall] {
        for n in 0..need[role as usize] {
            let mut order: Vec<usize> = main.clone();
            rng.shuffle(&mut order);
            let fill = |r: &Spot| (r.load / (r.tiles.len() as f32 * kit.step * kit.step) * 100.0) as i64;
            match role {
                Role::Goods => order.sort_by_key(|&i| (Some(i) != sales, fill(&rooms[i]))),
                Role::Bed => order.sort_by_key(|&i| (last - rooms[i].depth + n * 3) % (last + 1)),
                // хозяин ест и держит свои вещи не в торговом зале
                Role::Table if book.public => order.sort_by_key(|&i| ((Some(i) == sales) == (n % 4 == 3), fill(&rooms[i]))),
                Role::Bed if book.aisle => order.sort_by_key(|&i| beds[i]),
                // гостям — по комнате на каждого
                Role::Bed if book.public => order.sort_by_key(|&i| (beds[i], std::cmp::Reverse(rooms[i].depth))),
                Role::Table | Role::Shelf if shop && !book.public => order.sort_by_key(|&i| (Some(i) == sales, fill(&rooms[i]))),
                Role::Table if n < dine => order.sort_by_key(|&i| Some(i) != front),
                Role::Rug if n == 0 && dine > 0 => order.sort_by_key(|&i| Some(i) != front),
                Role::Table => order.sort_by_key(|&i| (rooms[i].depth + n) % (last + 1)),
                Role::Lamp | Role::Hearth => order.sort_by_key(|&i| (i + main.len() - n % main.len()) % main.len()),
                Role::Wall | Role::Rug => {}
                _ => order.sort_by_key(|&i| fill(&rooms[i])),
            }
            if role == Role::Bed && order.len() > 1 { order.retain(|&i| Some(i) != front); }
            if role == Role::Hearth { if chimney { order.retain(|&i| rooms[i].depth / 16 == roof); } else { order.truncate(1); } }
            blank.set(true);
            let from = out.len();
            for &ri in &order { if place(&mut rooms, ri, role, None, &mut rng, &mut out) { beds[ri] += usize::from(role == Role::Bed); break; } }
            // окна у всех стен — что ж, перед окном
            if role == Role::Hearth && chimney && out.len() == from { blank.set(false); for ri in order { if place(&mut rooms, ri, role, None, &mut rng, &mut out) { break; } } }
        }
    }
    // коридоры: свет через клетку, в тупике всегда что-то стоит, гобелены и вещи у стен
    let mut lit: Vec<V3> = vec![];
    for &ri in &halls {
        let (c, link) = rooms[ri].tiles[0];
        let end = link.iter().filter(|l| **l == Req::Pass).count() < 2;
        if !lit.iter().any(|p| (p[0] - c[0]).hypot(p[1] - c[1]) < kit.step * 1.5 && (p[2] - c[2]).abs() < 64.0) && place(&mut rooms, ri, Role::Lamp, None, &mut rng, &mut out) { lit.push(c); }
        let mut v = [Role::Store, Role::Other, Role::Shelf];
        if !end { rng.shuffle(&mut v); }
        if end || rng.chance(0.45 * thick) { for r in v { if place(&mut rooms, ri, r, None, &mut rng, &mut out) { break; } } }
        if rng.chance(0.55 * thick) { place(&mut rooms, ri, Role::Wall, None, &mut rng, &mut out); }
    }
    // голых углов не остаётся: клетка, где ничего не стоит, занимается мешками, полкой или хотя бы чем-нибудь на стене
    for ri in main.iter().copied() {
        for t in 0..rooms[ri].tiles.len() {
            let (c, link) = rooms[ri].tiles[t];
            if !bent && (link.contains(&Req::Pass) || !link.contains(&Req::Wall)) || !rng.chance(0.35 + o.density) { continue; }
            let tile = ([c[0] - h, c[1] - h, c[2]], [c[0] + h, c[1] + h, c[2] + 130.0]);
            if rooms[ri].busy.iter().any(|b| hits(b, &tile, 0.0) && { let m = [(b.0[0] + b.1[0]) / 2.0, (b.0[1] + b.1[1]) / 2.0]; (m[0] - c[0]).abs() < h && (m[1] - c[1]).abs() < h && b.0[2] < c[2] + 30.0 }) { continue; }
            // середина зала: стол с сиденьями или ковёр
            if !link.contains(&Req::Wall) {
                if !link.contains(&Req::Pass) && !place(&mut rooms, ri, Role::Table, Some(t), &mut rng, &mut out) { place(&mut rooms, ri, Role::Rug, Some(t), &mut rng, &mut out); }
                continue;
            }
            let mut v = vec![Role::Store, if Some(ri) == sales && !book.public { Role::Goods } else { Role::Shelf }, Role::Other];
            rng.shuffle(&mut v);
            // чаще всего в углах домов игры стоят сундуки, корзины и мешки
            if rng.chance(if Some(ri) == sales { 0.25 } else { 0.5 }) { v.sort_by_key(|r| *r != Role::Store); }
            if !v.into_iter().any(|r| place(&mut rooms, ri, r, Some(t), &mut rng, &mut out)) { place(&mut rooms, ri, Role::Wall, Some(t), &mut rng, &mut out); }
        }
    }
    // в больших комнатах свет доходит не везде: тёмной клетке — свой фонарь
    if bent || !kit.hearth.is_empty() {
        for ri in main.iter().chain(&halls).copied() {
            let reach = kit.step * if !bent { 1.3 } else if rooms[ri].hall { 1.4 } else { 0.9 };
            for t in 0..rooms[ri].tiles.len() {
                let c = rooms[ri].tiles[t].0;
                if out.iter().any(|p| p.id.starts_with("light") && (p.pos[2] - c[2]).abs() < 300.0 && (p.pos[0] - c[0]).hypot(p.pos[1] - c[1]) < reach) { continue; }
                if place(&mut rooms, ri, Role::Lamp, Some(t), &mut rng, &mut out) { continue; }
                only_lit.set(true);
                let _ = place(&mut rooms, ri, Role::Other, Some(t), &mut rng, &mut out) || place(&mut rooms, ri, Role::Store, Some(t), &mut rng, &mut out);
                only_lit.set(false);
            }
        }
        // на перегородках, как и в игре, висят гобелены: не больше одного с каждой стороны
        let mut cloths: Vec<&DecorItem> = book.zones.iter().filter(|z| z.role == Role::Wall).map(|z| &z.items[0]).filter(|i| i.id.contains("tapestry") && o.allows(i.cat)).collect();
        rng.shuffle(&mut cloths);
        let mut next = cloths.iter().cycle();
        for p in built.iter().filter(|p| !kit.partition.is_empty() && p.id == kit.partition) {
            let across = p.rot[2].sin().abs() < 0.5;
            for sign in [1.0f32, -1.0] {
                if !rng.chance(0.5 * thick) { continue; }
                let Some(it) = next.next() else { break };
                let Some(g) = models.get(&it.id) else { continue };
                let axis = usize::from(across);
                let turn = match (across, sign > 0.0) { (true, true) => 0.0, (true, false) => 180.0, (false, true) => 90.0, _ => 270.0f32 };
                let found = [14.0f32, 17.0, 20.0, 24.0].iter().flat_map(|&d| [0.0f32, -12.0, -24.0].map(|dz| (d, dz))).find_map(|(d, dz)| {
                    let mut at = p.pos;
                    at[axis] += sign * d;
                    at[2] += 188.0 + dz;
                    let b = world_box(g, at, [0.0, 0.0, turn.to_radians()], it.sc);
                    if rooms.iter().any(|r| r.busy.iter().any(|x| hits(&b, x, 0.0))) { return None; }
                    let mut cloth = super::intseal::World::new();
                    cloth.add(g, at, [0.0, 0.0, turn.to_radians()], it.sc, 0);
                    hangs_clear(&walls, &cloth, axis, sign).then_some(at)
                });
                if let Some(pos) = found { out.push(Place { id: it.id.clone(), pos, rot: [0.0, 0.0, turn.to_radians()], sc: it.sc, kind: PlaceKind::Decor, dest: None, grp }); grp += 1; }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(a: f32, h: f32) -> Geom { Geom { min: [-a, -a, 0.0], max: [a, a, h], tris: vec![[[-a, -a, 0.0], [a, -a, 0.0], [a, a, h]]].into() } }
    fn seen(id: &str, tag: &[u8; 4], pos: V3) -> SeenRef { SeenRef { id: id.into(), tag: *tag, pos, rot: [0.0; 3], sc: 1.0, script: false, to: None } }
    fn all(r: &SeenRef) -> Option<(String, Cat)> { cat_of(&r.tag).map(|c| (r.id.clone(), c)) }

    #[test]
    fn shop_theme_lists_goods_and_sample_cells() {
        let kits = parse_kits(DEFAULT_KITS);
        let kit = kits.iter().find(|k| k.key == "hlaalu").unwrap();
        let shop = kit.themes.iter().find(|t| t.key == "shop").unwrap();
        assert_eq!(shop.goods.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(), ["smith", "pawn", "trader", "tailor", "alchemist", "books", "enchanter"]);
        assert_eq!(shop.cells.len(), 15);
        assert_eq!(shop.goods_at("balmora, meldor: armorer"), Some((0, "")));
        assert_eq!(shop.goods_at("balmora, guild of mages"), Some((6, "galbedir")));
        assert!(shop.goods_at("balmora, council club").is_none());
        // гильдия и лавки других городов дают только товар, места обстановки — лавки Хлаалу
        assert!(!shop.lists("balmora, guild of mages") && shop.lists("suran, verara rendo: clothier"));
        // у каждого образца есть товар
        assert!(shop.cells.iter().all(|c| shop.goods.iter().any(|g| g.cells.iter().any(|x| x.0 == *c))));
    }

    /// все клетки раскладки, до которых можно дойти от первой
    fn reached(l: &Layout) -> usize {
        let first = l.used().next().unwrap();
        let mut seen = vec![first];
        let mut n = 0;
        while n < seen.len() {
            let (x, y) = seen[n];
            for d in (0..4).filter(|&d| l.at(x, y).link[d] != Req::Wall && !l.at(x, y).part[d]) {
                let s = (x + DIRS[d].0, y + DIRS[d].1);
                if l.inside(s.0, s.1) && l.at(s.0, s.1).used && !seen.contains(&s) { seen.push(s); }
            }
            n += 1;
        }
        seen.len()
    }

    #[test]
    fn redoran_themes_list_the_approved_cells() {
        let kits = parse_kits(DEFAULT_KITS);
        let kit = kits.iter().find(|k| k.key == "redoran").unwrap();
        let th = |k: &str| kit.themes.iter().find(|t| t.key == k).unwrap();
        let n: Vec<usize> = ["hut", "skar", "shop", "tavern", "manor", "guard", "barracks"].iter().map(|k| th(k).cells.len()).collect();
        assert_eq!((kit.themes.len(), n), (7, vec![30, 5, 10, 6, 13, 5, 4]));
        // у каждой темы есть режим «Дом»
        assert!(kit.themes.iter().all(|t| t.house.is_some()));
        assert!(["skar", "shop", "manor", "barracks"].iter().all(|k| th(k).block && th(k).shells.is_empty()) && ["hut", "guard", "tavern"].iter().all(|k| !th(k).shells.is_empty()));
        assert!(th("barracks").aisle && th("tavern").public && th("guard").loot && !kit.partition.is_empty());
        let shop = th("shop");
        assert_eq!(shop.goods.len(), 7);
        assert!(shop.cells.iter().all(|c| shop.goods.iter().any(|g| g.cells.iter().any(|x| x.0 == *c))));
    }

    #[test]
    fn partitions_and_aisle_leave_every_cell_reachable() {
        for seed in 1..=60 {
            let mut rng = Rng::new(seed);
            for n in 2..=12 {
                let l = aisle_layout(n, true, &mut rng);
                assert_eq!((l.rooms.len(), reached(&l)), (n + 1, l.used().count()), "казарма {n}, {seed}");
                assert!(l.exit.is_some());
            }
            let (w, h) = (2 + rng.below(3) as i32, 2);
            let mut l = Layout { w, h, cells: vec![LCell { used: true, room: Some(0), ..Default::default() }; (w * h) as usize], rooms: vec![[0, 0, w, h]], exit: None };
            for y in 0..h { for x in 0..w { for d in 0..4 { if l.inside(x + DIRS[d].0, y + DIRS[d].1) { l.cells[(y * w + x) as usize].link[d] = Req::Room; } } } }
            partitions(&mut l, &mut rng);
            assert_eq!(reached(&l), (w * h) as usize, "{w}x{h}, {seed}");
            assert!(l.cells.iter().any(|c| c.part.contains(&true)));
            // за перегородкой деталь стоит проёмом, а не стеной
            assert!(tunnels(&l).cells.iter().zip(&l.cells).all(|(a, b)| (0..4).all(|d| !b.part[d] || a.link[d] == Req::Pass)));
        }
    }

    #[test]
    fn imperial_themes_list_the_approved_cells() {
        let kits = parse_kits(DEFAULT_KITS);
        let count = |key: &str| kits.iter().find(|k| k.key == key).unwrap().themes.iter().map(|t| (t.key.clone(), t.cells.len())).collect::<HashMap<_, _>>();
        let (town, fort) = (count("common"), count("imperial"));
        assert_eq!(["hut", "house", "shop", "tavern", "guard"].map(|k| town[k]), [19, 6, 8, 6, 4]);
        assert_eq!(["garrison", "prison", "office", "chapel"].map(|k| fort[k]), [8, 5, 6, 3]);
        let kit = kits.iter().find(|k| k.key == "imperial").unwrap();
        let th = |k: &str| kit.themes.iter().find(|t| t.key == k).unwrap();
        assert!(th("prison").jail.is_some() && th("garrison").bunks && !th("chapel").must.is_empty() && !th("chapel").pews.is_empty());
    }

    #[test]
    fn every_jail_cell_is_reached_from_the_corridor() {
        for seed in 1..=60 {
            let mut rng = Rng::new(seed);
            for n in 2..=12 {
                let l = jail_layout(n, true, &mut rng);
                assert_eq!((l.rooms.len(), reached(&l)), (n + 1, l.used().count()), "камер {n}, {seed}");
                assert!(l.exit.is_some());
                // у каждой камеры ровно одна дверь
                for i in 1..=n as u16 { assert_eq!(l.cells.iter().filter(|c| c.room == Some(i)).flat_map(|c| c.door).filter(|d| *d).count(), 1, "камера {i} из {n}, {seed}"); }
            }
        }
    }

    #[test]
    fn fireplace_stands_only_with_its_back_to_a_wall() {
        let zone = |y: f32, a: f32| Zone { role: Role::Hearth, walls: 1, items: vec![DecorItem { id: "in_imp_fireplace_grand".into(), cat: Cat::Clutter, pos: [128.0, 128.0 + y, 0.0], rot: [0.0, 0.0, a], sc: 1.0, from: 0 }], solid: vec![], rugs: vec![], good: None, loads: vec![], clerk: None, gaps: [None; 4] };
        assert_eq!(chimney_back(&zone(-88.0, std::f32::consts::PI), 0, 128.0), Some([0.0, -1.0]));
        // посреди комнаты и за её краем камин не ставится
        assert_eq!(chimney_back(&zone(20.0, 0.0), 0, 128.0), None);
        assert_eq!(chimney_back(&zone(140.0, 0.0), 0, 128.0), None);
        for q in 0..4 {
            let b = chimney_back(&zone(88.0, 0.0), q, 128.0).unwrap();
            let p = turn([0.0, 88.0, 0.0], quarter_rad(q));
            assert!((p[0] / 88.0 - b[0]).abs() + (p[1] / 88.0 - b[1]).abs() < 1e-3, "{q}: {b:?} {p:?}");
        }
    }

    #[test]
    fn manor_and_tavern_have_a_large_first_room() {
        let kits = parse_kits(DEFAULT_KITS);
        let kit = kits.iter().find(|k| k.key == "hlaalu").unwrap();
        let th = |k: &str| kit.themes.iter().find(|t| t.key == k).unwrap();
        let (manor, tavern) = (th("manor"), th("tavern"));
        assert_eq!((manor.cells.len(), manor.public, manor.goods.len()), (9, false, 0));
        assert_eq!((tavern.cells.len(), tavern.public, tavern.goods.len()), (6, true, 1));
        assert!(tavern.cells.iter().all(|c| tavern.goods[0].cells.iter().any(|x| x.0 == *c)));
        assert!(tavern.swapped("potion_skooma_01").is_none() && tavern.swapped("potion_local_brew_01").is_some());
        let farm = th("farm");
        assert_eq!((farm.cells.len(), farm.house, farm.goods.len()), (6, Some((1, 2, 3)), 0));
        // караулка — башня в три этажа, на стойках сразу лежит оружие
        let guard = th("guard");
        assert_eq!((guard.cells.len(), guard.house, guard.floors, guard.loot), (5, Some((1, 2, 3)), 3, true));
        assert!(!["house", "shop", "manor", "tavern", "farm"].iter().any(|k| th(k).loot));
        // у прочих тем зала нет, этаж один
        assert!(["house", "shop", "farm"].iter().all(|k| th(k).parlor.is_none() && th(k).floors == 1));
        let reqs = [Req::Wall, Req::Pass, Req::Room];
        let pats = (0..81).map(|n| canon(std::array::from_fn(|d| reqs[n / 3usize.pow(d as u32) % 3]))).collect();
        for seed in 1..=20 {
            let p = Params { mode: Mode::Room, rooms: 2, room_min: 2, room_max: 2, parlor: Some((4, 4)), levels: 1, ..Default::default() };
            let (floors, _) = house_layout(&p, &pats, 0, &mut Rng::new(seed)).unwrap();
            let sizes: Vec<(i32, i32)> = floors[0].rooms.iter().map(|r| (r[2], r[3])).collect();
            assert_eq!(sizes[0], (4, 4), "{seed}: {sizes:?}");
            assert!(sizes[1..].iter().all(|s| *s == (2, 2)), "{seed}: {sizes:?}");
        }
    }

    #[test]
    fn owners_books_are_not_goods_except_at_a_bookseller() {
        assert_eq!(trade_of([b"BOOK", b"BOOK", b"WEAP"].into_iter(), false), 1);
        assert_eq!(trade_of([b"BOOK", b"BOOK", b"MISC"].into_iter(), true), 2);
        // две буханки — еда хозяина, полка трав — товар
        assert_eq!(trade_of([b"INGR", b"INGR"].into_iter(), false), 0);
        assert_eq!(trade_of([b"INGR", b"INGR", b"INGR"].into_iter(), false), 3);
    }

    #[test]
    fn any_angle_turn_matches_quarter_turns() {
        for q in 0..4 { let (a, b) = (turn([10.0, 3.0, 5.0], quarter_rad(q)), rot_cw([10.0, 3.0, 5.0], q)); assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-3), "{q}: {a:?} {b:?}"); }
    }

    /// полка оружейника с товаром другой лавки: оружие уходит, книги ложатся туда же, где лежали на такой же полке
    #[test]
    fn shelf_is_redressed_with_goods_of_another_shop() {
        let models: HashMap<String, Geom> = [("furn_shelf", cube(40.0, 100.0)), ("sword", cube(4.0, 4.0)), ("tome", cube(4.0, 4.0))].into_iter().map(|(i, g)| (i.to_string(), g)).collect();
        let on = |id: &str, tag: &[u8; 4], x: f32| { let mut v = vec![seen("furn_shelf", b"STAT", [x, 0.0, 0.0])]; v.extend((0..3).map(|k| seen(id, tag, [x + k as f32 * 10.0, 0.0, 50.0]))); v };
        let shops = [(0, on("sword", b"WEAP", 0.0)), (1, on("tome", b"BOOK", 500.0))];
        let s = Stock::learn(2, vec![Some(0)], &shops, &models, &all);
        assert_eq!((s.loads.len(), s.bookish.clone()), (2, vec![false, true]));
        let item = |id: &str, cat, x: f32, z: f32| DecorItem { id: id.into(), cat, pos: [x, 200.0, z], rot: [0.0; 3], sc: 1.0, from: 0 };
        let z = Zone { role: Role::Goods, walls: 1, items: vec![item("furn_shelf", Cat::Clutter, 100.0, 0.0), item("sword", Cat::Loot, 100.0, 50.0)], solid: vec![], rugs: vec![], good: Some(0), loads: vec![], clerk: None, gaps: [None; 4] };
        let v = s.dress(&z, &[(0, vec![1])], 1, 0, &models).unwrap();
        assert_eq!(v.good, Some(1));
        assert_eq!(v.items.iter().map(|i| (i.id.as_str(), i.pos[0], i.pos[2])).collect::<Vec<_>>(), [("furn_shelf", 100.0, 0.0), ("tome", 100.0, 50.0), ("tome", 110.0, 50.0), ("tome", 120.0, 50.0)]);
        // товара, которого ни на одной такой полке не было, на ней и не появится
        assert!(s.dress(&Zone { items: vec![item("furn_other", Cat::Clutter, 0.0, 0.0), z.items[1].clone()], ..z.clone() }, &[(0, vec![1])], 1, 0, &models).is_none());
    }
}
