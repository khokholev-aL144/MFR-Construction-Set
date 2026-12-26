//! Генератор интерьеров: комната или подземелье из модульных деталей стиля (идея — генераторы Blockhead,
//! код свой). Проёмы деталей не задаются вручную, а меряются по геометрии NIF: на каждой стороне клетки
//! проверяется, есть ли под точкой пол. Так набор работает с деталями любого плагина, если они лежат на сетке.

use super::r3math::{obj_matrix, xform_point, V3};

/// треугольник в координатах детали
pub type Tri = [V3; 3];

/// число проб вдоль стороны клетки
pub const SAMPLES: usize = 16;

/// стороны клетки: север (+Y), восток (+X), юг (-Y), запад (-X)
pub const DIRS: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];

/// геометрия детали без маркеров и коллизии
#[derive(Clone, Default)]
pub struct Geom {
    /// общие для всех копий: модель бочки одна, сколько бы стилей и проверок её ни держало
    pub tris: std::sync::Arc<Vec<Tri>>, pub min: V3, pub max: V3 }

impl Geom {
    pub fn from_parts(parts: &[super::nifview::RawPart]) -> Geom {
        let mut g = Geom { tris: Default::default(), min: [f32::MAX; 3], max: [f32::MIN; 3] };
        for p in parts.iter().filter(|p| !p.coll && !p.bill && !p.mk) {
            for t in p.idx.chunks_exact(3) {
                let (Some(a), Some(b), Some(c)) = (p.v.get(t[0] as usize), p.v.get(t[1] as usize), p.v.get(t[2] as usize)) else { continue };
                g.push([*a, *b, *c]);
            }
        }
        g
    }

    pub fn add_tri(&mut self, t: Tri) { self.push(t); }

    fn push(&mut self, t: Tri) {
        for v in &t { for k in 0..3 { self.min[k] = self.min[k].min(v[k]); self.max[k] = self.max[k].max(v[k]); } }
        std::sync::Arc::make_mut(&mut self.tris).push(t);
    }

    /// геометрия, поставленная со сдвигом и поворотом (как объект в ячейке)
    pub fn placed(&self, pos: V3, rot: V3) -> Geom {
        let m = obj_matrix(pos, rot, 1.0);
        let mut g = Geom { tris: std::sync::Arc::new(Vec::with_capacity(self.tris.len())), min: [f32::MAX; 3], max: [f32::MIN; 3] };
        for t in self.tris.iter() { g.push([xform_point(&m, t[0]), xform_point(&m, t[1]), xform_point(&m, t[2])]); }
        g
    }

    pub fn merge(&mut self, other: &Geom) { for t in other.tris.iter() { self.push(*t); } }

    pub fn is_empty(&self) -> bool { self.tris.is_empty() }
}

/// высота пола под точкой: самый верхний обращённый вверх треугольник в полосе `lo..hi`
pub fn floor_at(g: &Geom, x: f32, y: f32, lo: f32, hi: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for t in g.tris.iter() {
        let (a, b, c) = (t[0], t[1], t[2]);
        let (minx, maxx) = (a[0].min(b[0]).min(c[0]), a[0].max(b[0]).max(c[0]));
        let (miny, maxy) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
        if x < minx || x > maxx || y < miny || y > maxy { continue; }
        // нормаль: пол смотрит вверх (у пола без обратной стороны порядок вершин любой, поэтому по модулю)
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len < 1e-6 || n[2].abs() / len < 0.7 { continue; }
        // барицентрические координаты в плоскости XY
        let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if d.abs() < 1e-6 { continue; }
        let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d;
        let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d;
        let l3 = 1.0 - l1 - l2;
        if l1 < -1e-4 || l2 < -1e-4 || l3 < -1e-4 { continue; }
        let z = l1 * a[2] + l2 * b[2] + l3 * c[2];
        if z < lo || z > hi { continue; }
        if best.is_none_or(|bz| z > bz) { best = Some(z); }
    }
    best
}

/// сторона клетки: где вдоль неё есть пол (бит на пробу, по возрастанию X для севера/юга и Y для востока/запада) и его высота
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edge { pub open: u16, pub floor: i32 }

impl Edge {
    pub fn count(&self) -> u32 { self.open.count_ones() }
    /// вид стороны: стена; проход (стены с обеих сторон проёма — коридор, дверь); комната продолжается (проём доходит до угла клетки)
    pub fn kind(&self) -> Req {
        if self.count() <= 2 { Req::Wall } else if self.open & (1 | 1 << (SAMPLES - 1)) != 0 { Req::Room } else { Req::Pass }
    }
    /// стыкуются ли две стороны соседних клеток (смотрящие друг на друга)
    pub fn fits(&self, other: &Edge) -> bool {
        let (a, b) = (self.kind(), other.kind());
        if a == Req::Wall && b == Req::Wall { return true; }
        a == b && (self.open ^ other.open).count_ones() <= 3 && (self.floor - other.floor).abs() <= 16
    }
}

/// проёмы клетки по четырём сторонам (север, восток, юг, запад)
pub type Sig = [Edge; 4];

/// пересекает ли отрезок `a→b` треугольник (Мёллер — Трумбор)
pub fn segment_hits(t: &Tri, a: V3, b: V3) -> bool {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let e1 = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
    let e2 = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
    let p = [d[1] * e2[2] - d[2] * e2[1], d[2] * e2[0] - d[0] * e2[2], d[0] * e2[1] - d[1] * e2[0]];
    let det = e1[0] * p[0] + e1[1] * p[1] + e1[2] * p[2];
    if det.abs() < 1e-8 { return false; }
    let inv = 1.0 / det;
    let s = [a[0] - t[0][0], a[1] - t[0][1], a[2] - t[0][2]];
    let u = (s[0] * p[0] + s[1] * p[1] + s[2] * p[2]) * inv;
    if !(0.0..=1.0).contains(&u) { return false; }
    let q = [s[1] * e1[2] - s[2] * e1[1], s[2] * e1[0] - s[0] * e1[2], s[0] * e1[1] - s[1] * e1[0]];
    let v = (d[0] * q[0] + d[1] * q[1] + d[2] * q[2]) * inv;
    if v < 0.0 || u + v > 1.0 { return false; }
    let k = (e2[0] * q[0] + e2[1] * q[1] + e2[2] * q[2]) * inv;
    (0.0..=1.0).contains(&k)
}

/// высота «глаз» над полом при проверке прохода: выше порогов и ступеней, ниже низких арок
pub const EYE: f32 = 64.0;

/// меряет стороны клетки размером `step` с центром в `c`. Точка у края клетки проходима, если под ней есть пол
/// (в нижней части детали, `lo..hi`) и от центра клетки до неё на высоте `EYE` над полом не мешает стена.
pub fn probe(g: &Geom, c: [f32; 2], step: f32, lo: f32, hi: f32) -> Sig {
    let h = step / 2.0;
    let inset = (step / 64.0).max(3.0);
    let hi = hi.max(lo + 64.0);
    let center_floor = floor_at(g, c[0], c[1], lo, hi);
    let mut sig: Sig = [Edge::default(); 4];
    for (d, (dx, dy)) in DIRS.iter().enumerate() {
        let mut floors = vec![];
        let mut open = 0u16;
        for s in 0..SAMPLES {
            let t = -h + step * (s as f32 + 0.5) / SAMPLES as f32;
            let (x, y) = if *dx != 0 { (c[0] + *dx as f32 * (h - inset), c[1] + t) } else { (c[0] + t, c[1] + *dy as f32 * (h - inset)) };
            let Some(z) = floor_at(g, x, y, lo, hi) else { continue };
            // от центра (или с того же края, если в центре пола нет) к точке у края
            let from = match center_floor { Some(cz) => [c[0], c[1], cz.max(z) + EYE], None => [c[0] * 0.5 + x * 0.5, c[1] * 0.5 + y * 0.5, z + EYE] };
            let to = [x, y, z + EYE];
            if g.tris.iter().any(|t| segment_hits(t, from, to)) { continue; }
            open |= 1 << s;
            floors.push(z);
        }
        floors.sort_by(|a, b| a.total_cmp(b));
        let floor = floors.get(floors.len() / 2).map_or(0, |z| (z / 8.0).round() as i32 * 8);
        sig[d] = Edge { open, floor };
    }
    sig
}

/// поворот на четверть оборота по часовой стрелке (как поворот объекта Morrowind на +90°): сторона d переходит в d+1
pub fn rotate_sig(s: &Sig, quarter: usize) -> Sig {
    let mut out = *s;
    for _ in 0..quarter % 4 {
        let prev = out;
        for d in 0..4 {
            // пробы идут по возрастанию координаты: у севера по X, у востока по Y; при повороте по часовой
            // север становится востоком (X → -Y: порядок переворачивается), восток югом (Y → X: порядок сохраняется) и т. д.
            let e = prev[d];
            let flip = d % 2 == 0;
            out[(d + 1) % 4] = Edge { open: if flip { reverse16(e.open) } else { e.open }, floor: e.floor };
        }
    }
    out
}

fn reverse16(v: u16) -> u16 { v.reverse_bits() >> (16 - SAMPLES as u32) }

/// угол поворота объекта для четверти оборота (радианы, как в записи ячейки)
pub fn quarter_rad(q: usize) -> f32 { (q % 4) as f32 * std::f32::consts::FRAC_PI_2 }

/// какой должна быть сторона клетки по раскладке
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Req { #[default] Wall = 0, Pass = 1, Room = 2 }

/// виды сторон без учёта поворота (наименьший из четырёх поворотов)
pub fn canon(p: [Req; 4]) -> [Req; 4] {
    (0..4).map(|q| [p[q % 4], p[(q + 1) % 4], p[(q + 2) % 4], p[(q + 3) % 4]]).min().unwrap_or(p)
}

pub fn kinds(s: &Sig) -> [Req; 4] { [s[0].kind(), s[1].kind(), s[2].kind(), s[3].kind()] }

/// разбор детали по геометрии: проёмы сторон и есть ли окно. `None` — деталь не годится для сетки
/// (нет проходов, пол на разной высоте: лестницы, спуски, вторые этажи)
pub fn analyze(g: &Geom, step: f32) -> Option<(Sig, [bool; 4])> {
    if g.is_empty() { return None; }
    let (lo, hi) = (g.min[2] - 1.0, g.min[2] + (g.max[2] - g.min[2]) * 0.35);
    let mut sig = probe(g, [0.0, 0.0], step, lo, hi);
    let hi2 = hi.max(lo + 64.0);
    let reference = match floor_at(g, 0.0, 0.0, lo, hi2) {
        Some(z) => (z / 8.0).round() as i32 * 8,
        None => sig.iter().filter(|e| e.kind() != Req::Wall).map(|e| e.floor).min()?,
    };
    let mut window = [false; 4];
    // проём выше пола — окно (подоконник), для прохода это стена
    for (d, e) in sig.iter_mut().enumerate() { if e.kind() != Req::Wall && e.floor > reference + 40 { *e = Edge::default(); window[d] = true; } }
    if sig.iter().all(|e| e.kind() == Req::Wall) { return None; }
    if sig.iter().any(|e| e.kind() != Req::Wall && (e.floor - reference).abs() > 16) { return None; }
    // лестница в тупике (вход только с одной стороны): в середине клетки пол уходит вверх или вниз.
    // Края не смотрим: у Телванни и пещер пол плавно загибается в стены
    // смотрим крест через середину клетки (лестницы между сторонами отсекает проверка высоты пола выше)
    let r = step * 0.2;
    for k in 0..7 {
        let t = -r + 2.0 * r * k as f32 / 6.0;
        for (x, y) in [(t, 0.0), (0.0, t)] {
            // выше пола на рост и больше — верх скамьи или постамента, а не ступень
            if let Some(z) = floor_at(g, x, y, lo, reference as f32 + 72.0) { if (z - reference as f32).abs() > 48.0 { return None; } }
        }
    }
    // комната: проём стороны может не доходить до угла только там, где соседняя сторона — стена или дверь;
    // иначе это внутренний угол (комната буквой Г), прямоугольным комнатам он не нужен
    for d in 0..4 {
        if sig[d].kind() != Req::Room { continue; }
        // пробы стороны идут по возрастанию X (север, юг) или Y (восток, запад)
        let (low, high) = if d % 2 == 0 { (3, 1) } else { (2, 0) };
        if sig[d].open & 1 == 0 && sig[low].kind() == Req::Room { return None; }
        if sig[d].open & (1 << (SAMPLES - 1)) == 0 && sig[high].kind() == Req::Room { return None; }
    }
    Some((sig, window))
}

/// деталь набора, разобранная по геометрии
#[derive(Clone, Debug)]
pub struct Piece { pub id: String, pub sig: Sig, pub with: Vec<String>, pub weight: f32,
    /// высота детали от низа до верха (уровни друг под другом не должны задевать друг друга)
    pub tall: f32,
    /// стороны с окном: окно смотрит только наружу, не в коридор и не в соседнюю комнату
    pub win: [bool; 4] }

impl Piece {
    pub fn rotated(&self, q: usize) -> Sig { rotate_sig(&self.sig, q) }
    /// стороны с окном после поворота
    pub fn win_rot(&self, q: usize) -> [bool; 4] { std::array::from_fn(|d| self.win[(d + 4 - q % 4) % 4]) }
}

/// детали набора из геометрии подходящих ID (ID строчными); порядок — по ID, чтобы зерно давало то же на любом ПК
pub fn make_pieces(kit: &KitDef, geoms: &[(String, Geom)]) -> Vec<Piece> {
    let mut v: Vec<Piece> = geoms.iter().filter(|(id, _)| kit.wants(id)).filter_map(|(id, g)| {
        let (sig, window) = analyze(g, kit.step)?;
        let often: f32 = kit.weights.iter().filter(|w| pat_match(&w.0, id)).map(|w| w.1).product();
        Some(Piece { id: id.clone(), sig, with: kit.with_of(id), weight: often * if window.iter().any(|&w| w) { 0.25 } else { 1.0 }, tall: g.max[2] - g.min[2], win: window })
    }).collect();
    // пол у всех деталей на одной высоте: детали другого уровня (переходы, площадки) отбрасываются
    let mut count: std::collections::HashMap<i32, usize> = std::collections::HashMap::new();
    for p in &v { for e in p.sig.iter().filter(|e| e.kind() != Req::Wall) { *count.entry(e.floor).or_default() += 1; } }
    if let Some((&main, _)) = count.iter().max_by_key(|(z, n)| (**n, -**z)) {
        v.retain(|p| p.sig.iter().all(|e| e.kind() == Req::Wall || (e.floor - main).abs() <= 16));
    }
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

/// плитки зала: зал W×H собирается из углов, краёв и середин на шаге `step`, двери — плитки края с проёмом наружу
#[derive(Clone, Debug, Default)]
pub struct TileSet { pub step: f32, pub corner: Vec<String>, pub side: Vec<String>, pub door: Vec<String>, pub center: Vec<String> }

/// описание стиля (набора деталей)
#[derive(Clone, Debug, Default)]
pub struct KitDef {
    pub key: String,
    pub name_ru: String,
    pub name_en: String,
    pub step: f32,
    /// ID деталей, `*` в конце — любое окончание
    pub pieces: Vec<String>,
    pub skip: Vec<String>,
    /// что ставится вместе с деталью в ту же точку с тем же поворотом
    pub with: Vec<(String, Vec<String>)>,
    /// дверная рама и её поворот (в четвертях) на северной стороне клетки
    pub jamb: Option<(String, usize)>,
    /// `partition = деталь`: перегородка между клетками комнаты (темы с `theme_block`)
    pub partition: String,
    /// `like = a > b, ...`: детали образцов, которые при снятии обстановки считаются своими той же формы (штукатурка,
    /// камень, дорогая отделка)
    pub like: Vec<(String, String)>,
    /// `double_inset = n`: на сколько стена крупной детали (`theme_double`) стоит ближе к её середине, чем край
    pub double_inset: f32,
    /// `hearth = a, ...`: камины: в игре это детали здания, а здесь — обстановка у стены верхнего этажа (труба выше потолка)
    pub hearth: Vec<String>,
    /// дверь: ID, сдвиг от рамы (в системе рамы), поворот относительно рамы
    pub door: Option<(String, V3, usize)>,
    /// вторая створка двойной двери (`door2`, как `door`): двемерские двери из двух половин
    pub door2: Option<(String, V3, usize)>,
    /// `exit = рама поворот | дверь x y z q`: выход наружу, если он не такой, как двери внутри (дверь-переход)
    pub exit: Option<(String, usize, String, V3, usize)>,
    /// свободная сборка (детали не на сетке, стыкуются проёмами)
    pub free: bool,
    /// с каких деталей начинать свободную сборку (вход); пусто — с любой
    pub start: Vec<String>,
    /// чем закрыть проём, к которому ничего не подошло: ID, сдвиг от середины проёма (северная сторона), поворот
    pub plug: Vec<(String, V3, usize)>,
    /// высота точки рамы над полом проёма (свободная сборка)
    pub gate_z: f32,
    /// обстановку брать и с родственных деталей: первая приставка — своя, остальные — чужие с той же геометрией
    pub decor_share: Vec<String>,
    /// насколько глубже края габарита искать проём (свободная сборка)
    pub socket_inset: f32,
    /// архитектура, которую можно брать в обстановку (деревянные помосты пещер и т. п.)
    pub decor_keep: Vec<String>,
    /// темы обстановки: обстановка берётся только из ячеек игры с такими объектами
    pub themes: Vec<Theme>,
    /// из каких ячеек вообще снимать обстановку (слова, !не-слова; пусто — из всех)
    pub decor_from: Theme,
    /// `cells = слова`: обстановка и частота деталей — только из ячеек, в имени которых есть одно из слов
    pub cells: Vec<String>,
    /// наборы существ на выбор
    pub creature_sets: Vec<CreatureSet>,
    /// только видимые источники света (городские стили: без светильников-«лампочек» без модели)
    pub visible_lights: bool,
    /// обстановка, которую не брать никогда
    pub decor_skip: Vec<String>,
    /// сколько всего выходов (деталей из `start`) в свободной сборке; 0 — сколько выйдет
    pub exits: usize,
    /// детали только те, что встречаются в ячейках `decor_from`, и с их частотой
    pub pieces_from: bool,
    /// детали-залы для режима «Комната» свободной сборки
    pub rooms: Vec<String>,
    /// стены-заглушки (ID с *): где и как их ставить у проёма, редактор снимает с ячеек игры
    pub walls: Vec<String>,
    /// залы из плиток (свободная сборка): шаг, углы, края, края с дверью, середины
    pub tiles: Option<TileSet>,
    /// `levels = 1`: стиль сам многоярусный (башни Велоти) — пандусы идут в дело внутри одного уровня, выбора уровней нет
    pub one_level: bool,
    /// вес деталей: образец и во сколько раз чаще брать
    pub weights: Vec<(String, f32)>,
    /// сколько снимков обстановки ставить в одну деталь (густота стиля), по умолчанию 1
    pub decor_mult: usize,
    /// `seal = 1`: стыки со щелью (проверка лучами по геометрии) не берутся
    pub seal: bool,
    /// россыпь у стен (грибы в пещерах): ID (повтор — чаще) и сколько штук на деталь в среднем
    pub scatter: Vec<(Vec<String>, f32)>,
    /// отдельные комнаты-детали со своей рамой и дверью (как в ячейках игры): образец детали → ID, сдвиг, поворот
    pub fixed: Vec<(String, Vec<(String, V3, usize)>)>,
    /// `bare = детали | что можно`: середины залов — свободный проход: на этих деталях только перечисленная мелочь,
    /// существа и звуки (без мебели и светильников)
    pub bare: Vec<(Vec<String>, Vec<String>)>,
    /// `spacing = ID | расстояние`: такие предметы ставятся не ближе друг к другу (`creatures` — все существа)
    pub spacing: Vec<(Vec<String>, f32)>,
    /// `on_top = ID | доля | до скольких | радиус`: на свободных алтарях — 1..n вещей, снятых с таких же алтарей в игре
    pub on_top: Vec<(Vec<String>, f32, usize, f32)>,
    /// `center = ID | доля`: что ставится посередине зала из плиток (на деталях `bare`)
    pub center: Vec<(String, f32)>,
    /// `ensure = ID | деталей на один`: не меньше одного такого предмета на столько деталей (сундуки с добычей)
    pub ensure: Vec<(Vec<String>, f32)>,
    /// `near = ID | детали | радиус`: такие предметы только рядом с этими деталями (бра — на косяке двери)
    pub near: Vec<(Vec<String>, Vec<String>, f32)>,
    /// `attach = деталь | ID | доля`: на поставленную деталь (косяк) — такие предметы, как они висят на ней в игре
    pub attach: Vec<(Vec<String>, Vec<String>, f32)>,
    /// `to_wall = ID | до скольких | с какой доли высоты`: предмет придвигается к ближайшей стене, если она не дальше
    /// этого; третье число (0–0.9) — стены должна касаться часть выше этой доли (сидящий скелет — спиной, а не ступнёй)
    pub to_wall: Vec<(Vec<String>, f32, f32)>,
    /// `cave = 1`: неровный пол. Мелочь и сундуки не свешиваются с края, грибы не входят друг в друга, у мокрых мест
    /// обстановка не берётся, тупики и большие залы не остаются пустыми
    pub cave: bool,
    /// `deck = ID`: части настила (помосты, ступени, перила) — только целиком: нет одной части — нет ни настила,
    /// ни того, что на нём
    pub deck: Vec<String>,
    /// `chambers = ID`: плитки камер (пещеры): камера снимается с ячеек игры целиком
    pub chambers: Vec<String>,
    /// `open = ID | радиус`: ставится только там, где вокруг свободно (кострище — не посреди хода)
    pub open: Vec<(Vec<String>, f32)>,
    /// `fill = ID` (повтор — чаще): чем обставляются пустые тупики и залы, если тема не выбрана
    pub fill: Vec<String>,
    /// `slopes = 1`: наклонные ходы и залы с выходами на разной высоте — обычные детали уровня (пещеры идут вниз)
    pub slopes: bool,
    /// `descend = 0..1`: как часто из возможных поворотов наклонной детали берётся тот, что ведёт вниз
    pub descend: f32,
    /// `mount = деталь: ID x y z q, …`: что всегда стоит на детали (дверь у выхода из пещеры)
    pub mount: Vec<(String, Vec<(String, V3, usize)>)>,
    /// `count = n`: сколько деталей предлагать для стиля (0 — общее число)
    pub count: usize,
}

/// набор существ (`creatures = ключ | Имя | Name | образцы ID / запасные образцы | clan=приставка`): существа
/// обстановки заменяются случайными из списков с такими ID. Группы через `/` — запасные: берётся первая,
/// у которой в загруженных файлах есть списки. `!образец` — не брать. `clan=приставка` — выбор по окончанию ID
#[derive(Clone, Debug, Default)]
pub struct CreatureSet { pub key: String, pub name_ru: String, pub name_en: String, pub groups: Vec<Vec<String>>, pub none: Vec<String>, pub clan: Option<String> }

impl CreatureSet {
    pub fn name(&self, ru: bool) -> &str { if ru || self.name_en.is_empty() { &self.name_ru } else { &self.name_en } }
    /// подходящие ID из загруженных (строчными); clan — окончание после приставки клана
    pub fn ids(&self, all: &[String], clan: Option<&str>) -> Vec<String> {
        for g in &self.groups {
            let v: Vec<String> = all.iter().filter(|id| g.iter().any(|p| pat_match(p, id)) && !self.none.iter().any(|p| pat_match(p, id)))
                .filter(|id| match (clan, &self.clan) { (Some(c), Some(pre)) => id.strip_prefix(pre.as_str()) == Some(c), _ => true }).cloned().collect();
            if !v.is_empty() { return v; }
        }
        vec![]
    }
    /// кланы: окончания ID после приставки
    pub fn clans(&self, all: &[String]) -> Vec<String> {
        let Some(pre) = &self.clan else { return vec![] };
        let mut v: Vec<String> = self.ids(all, None).iter().filter_map(|id| id.strip_prefix(pre.as_str()).map(|s| s.to_string())).filter(|s| !s.is_empty()).collect();
        v.sort();
        v.dedup();
        v
    }
}

/// корпус дома одной моделью: первый этаж (или единственный), под ним прочие; детали, которые есть всегда (дверь, косяк,
/// лестница), и те, что бывают (окна, перегородки). `turn` — нижний этаж одинаков со всех четырёх сторон, `loft` —
/// в одной модели несколько этажей (башня), корпуса берутся только с локаций-образцов
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShellDef { pub bodies: Vec<String>, pub fixed: Vec<String>, pub loose: Vec<String>, pub turn: bool, pub loft: bool }

/// тема обстановки: ячейка подходит, если в ней есть объект с одним из слов `any` (или список пуст) и нет
/// объектов со словами `none`
#[derive(Clone, Debug, Default)]
pub struct Theme { pub key: String, pub name_ru: String, pub name_en: String, pub any: Vec<String>, pub none: Vec<String>,
    /// `theme_cells`: точный список локаций темы (имя, имя с частью после запятой или образец с `*`). Если ни одной
    /// такой локации в загруженных файлах нет, ячейки берутся по словам
    pub cells: Vec<String>,
    /// `theme_rare = ключ | n`: предметы, которых нигде в локациях темы не бывает хотя бы n в одной, не берутся
    pub rare: usize,
    /// `theme_swap = ключ | откуда > куда`: замена предметов (жилы чужой шахты → свои); пусто справа — убрать
    pub swap: Vec<(String, String)>,
    /// `theme_scatter`, `theme_fill`: своя россыпь и своё наполнение пустых мест вместо `scatter` и `fill` стиля
    pub scatter: Option<Vec<(Vec<String>, f32)>>, pub fill: Vec<String>,
    /// `theme_cluster = ключ | ID | масштаб | что у подножия | свет | на деталь`: гроздья кристаллов
    pub clusters: Vec<Cluster>,
    /// `theme_camp = ключ | ID | радиус`: место вокруг такой вещи (кровать мага, алтарь, колокола) снимается с пещер
    /// игры целиком; строк может быть несколько — по одному месту каждого вида на пещеру
    pub camps: Vec<(Vec<String>, f32)>,
    /// `theme_halls = ключ | x`: во сколько раз чаще обычного берутся просторные залы
    pub halls: f32,
    /// `theme_chambers = ключ | доля`: камеры, снятые с игры целиком (`chambers` стиля), — их доля среди деталей
    pub chambers: f32,
    /// `theme_nest`: кладки (яйца кучкой под своим свечением)
    pub nests: Vec<Nest>,
    /// `theme_hang = ключ | ID | на деталь`: свисает со свода (лозы)
    pub hang: Vec<(Vec<String>, f32)>,
    /// `theme_vein`: рудные жилы в стенах
    pub veins: Vec<Vein>,
    /// `theme_rail`: рельсы с тележкой
    pub rail: Option<Rail>,
    /// `theme_house = ключ | комнат | сторона от-до`: тема — дом (inthouse.rs): комнаты вплотную, обстановка местами
    pub house: Option<(usize, i32, i32)>,
    /// там же дальше: `| сторона зала от-до | этажей` — у таверны и поместья первая комната просторнее прочих
    pub parlor: Option<(i32, i32)>, pub floors: usize,
    /// `theme_public = ключ | 1`: таверна — столы и полки в зале у стойки, в прочих комнатах спальни для гостей
    pub public: bool,
    /// `theme_shell = ключ | корпус [+ нижний этаж] | что стоит всегда | что бывает [| turn]`: дом в готовом корпусе
    pub shells: Vec<ShellDef>,
    /// `theme_loot = ключ | 1`: караулка — «Предметы» включены сразу, оружие со стоек остаётся на них
    pub loot: bool,
    /// `theme_block = ключ | комнаты` или `коридор`: дом из туннельных деталей: комната — несколько клеток, открытых
    /// друг в друга, с перегородками; «коридор» — спальни по обе стороны прохода
    pub block: bool, pub aisle: bool,
    /// `theme_jail = ключ | ID x y z q`: тюрьма: камеры в клетку по обе стороны коридора и комната стражи у входа; дверь камер
    pub jail: Option<(String, V3, usize)>,
    /// `theme_bunks = ключ | 1`: гарнизон: кроватей столько, сколько в игре, а не по одной на комнату
    pub bunks: bool,
    /// `theme_must = ключ | a*, ...`: такая вещь есть всегда (алтарь часовни), в самой просторной комнате
    pub must: Vec<String>,
    /// `theme_pews = ключ | a, ...`: скамьи рядами перед такой вещью, лицом к ней
    pub pews: Vec<String>,
    /// `theme_refill = ключ | товар | a*, ...`: своих лавок с таким товаром нет: на полки чужих ложатся эти вещи из локаций товара
    pub refill: Vec<(String, Vec<String>)>,
    /// `theme_tall = ключ | a*, ...`: детали образцов с высоким потолком: обстановка на полу снимается и с них
    pub tall: Vec<String>,
    /// `theme_double = ключ | a*, ...`: детали образцов вдвое крупнее своих: обстановка на полу снимается и с них
    pub double: Vec<String>,
    /// `theme_water = ключ | 1`: затопленные локации (гроты): детали с водой годятся, ячейка заливается
    pub water: bool,
    /// `theme_meadow = ключ | ID, ... | на деталь`: растёт и лежит по всему полу (водоросли, ракушки, пузыри)
    pub meadow: Vec<(Vec<String>, f32)>,
    /// `theme_goods`: чем торгует лавка (список «Товар» в окне)
    pub goods: Vec<Goods> }

/// `theme_goods = ключ | товар | Имя | Name | локации`: локации этого товара. Локация вне `theme_cells` даёт только товар
/// на полках; `локация@ID` — только вещи рядом с этим NPC
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Goods { pub key: String, pub name_ru: String, pub name_en: String, pub cells: Vec<(String, String)> }

impl Goods {
    pub fn name(&self, ru: bool) -> &str { if ru || self.name_en.is_empty() { &self.name_ru } else { &self.name_en } }
}

/// локация `cell` (строчными) по записи из списка: имя, имя с частью после запятой или образец с `*`
fn cell_is(c: &str, cell: &str) -> bool {
    if c.contains('*') { pat_match(c, cell) } else { cell.strip_prefix(c).is_some_and(|r| r.is_empty() || r.starts_with(',')) }
}

/// `theme_vein = ключ | ID | на деталь | свет`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vein { pub ids: Vec<String>, pub per: f32, pub light: String }

/// `theme_rail = ключ | прямой, подъём, упор, тележка | доля пещер с рельсами`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rail { pub ids: Vec<String>, pub chance: f32 }

/// `theme_nest = ключ | ID | сколько в кладке, от-до | свет | кладок на деталь | существо при самой дальней кладке`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nest { pub ids: Vec<String>, pub count: (usize, usize), pub light: String, pub per: f32, pub keeper: String }

/// гроздь: 1–3 крупных предмета, мелочь у подножия и свет
#[derive(Clone, Debug, Default)]
pub struct Cluster { pub ids: Vec<String>, pub sc: f32, pub foot: Vec<String>, pub light: String, pub per: f32 }

impl Theme {
    pub fn name(&self, ru: bool) -> &str { if ru || self.name_en.is_empty() { &self.name_ru } else { &self.name_en } }
    /// подходит ли ячейка (текст записи строчными)
    pub fn fits(&self, low: &str) -> bool { (self.any.is_empty() || self.any.iter().any(|w| low.contains(w.as_str()))) && !self.none.iter().any(|w| low.contains(w.as_str())) }
    /// локация из списка темы (имя строчными)
    pub fn lists(&self, cell: &str) -> bool { self.cells.iter().any(|c| cell_is(c, cell)) }
    /// чем торгуют в локации (имя строчными) и рядом с кем смотреть (пусто — везде)
    pub fn goods_at(&self, cell: &str) -> Option<(usize, &str)> {
        self.goods.iter().enumerate().find_map(|(i, g)| g.cells.iter().find(|c| cell_is(&c.0, cell)).map(|c| (i, c.1.as_str())))
    }
    /// ID после замены (None — предмет убирается)
    pub fn swapped(&self, id: &str) -> Option<String> {
        let Some((from, to)) = self.swap.iter().find(|(f, _)| pat_match(f, id)) else { return Some(id.to_string()) };
        if to.is_empty() { return None; }
        Some(match (from.strip_suffix('*'), to.strip_suffix('*')) { (Some(f), Some(t)) => format!("{t}{}", id.strip_prefix(f).unwrap_or("")), _ => to.clone() })
    }
}

impl KitDef {
    /// россыпь и наполнение пустых мест для темы (0 — любая)
    pub fn scatter_of(&self, theme: usize) -> &[(Vec<String>, f32)] {
        theme.checked_sub(1).and_then(|t| self.themes.get(t)).and_then(|t| t.scatter.as_deref()).unwrap_or(&self.scatter)
    }
    pub fn fill_of(&self, theme: usize) -> &[String] {
        theme.checked_sub(1).and_then(|t| self.themes.get(t)).map(|t| t.fill.as_slice()).filter(|f| !f.is_empty()).unwrap_or(&self.fill)
    }
    pub fn camps_of(&self, theme: usize) -> &[(Vec<String>, f32)] { theme.checked_sub(1).and_then(|t| self.themes.get(t)).map_or(&[], |t| t.camps.as_slice()) }
    /// во сколько раз чаще берутся просторные залы в этой теме
    pub fn nests_of(&self, theme: usize) -> &[Nest] { theme.checked_sub(1).and_then(|t| self.themes.get(t)).map_or(&[], |t| t.nests.as_slice()) }
    pub fn hang_of(&self, theme: usize) -> &[(Vec<String>, f32)] { theme.checked_sub(1).and_then(|t| self.themes.get(t)).map_or(&[], |t| t.hang.as_slice()) }
    pub fn veins_of(&self, theme: usize) -> &[Vein] { theme.checked_sub(1).and_then(|t| self.themes.get(t)).map_or(&[], |t| t.veins.as_slice()) }
    pub fn rail_of(&self, theme: usize) -> Option<&Rail> { theme.checked_sub(1).and_then(|t| self.themes.get(t)).and_then(|t| t.rail.as_ref()) }
    pub fn chambers_of(&self, theme: usize) -> f32 { theme.checked_sub(1).and_then(|t| self.themes.get(t)).map_or(0.0, |t| t.chambers) }
    pub fn meadow_of(&self, theme: usize) -> &[(Vec<String>, f32)] { theme.checked_sub(1).and_then(|t| self.themes.get(t)).map_or(&[], |t| t.meadow.as_slice()) }
    pub fn water_of(&self, theme: usize) -> bool { theme.checked_sub(1).and_then(|t| self.themes.get(t)).is_some_and(|t| t.water) }
    pub fn house_of(&self, theme: usize) -> Option<(usize, i32, i32)> { theme.checked_sub(1).and_then(|t| self.themes.get(t)).and_then(|t| t.house) }
    pub fn theme(&self, theme: usize) -> Option<&Theme> { theme.checked_sub(1).and_then(|t| self.themes.get(t)) }
    pub fn halls_of(&self, theme: usize) -> f32 { theme.checked_sub(1).and_then(|t| self.themes.get(t)).map(|t| t.halls).filter(|h| *h > 0.0).unwrap_or(1.0) }
    pub fn clusters_of(&self, theme: usize) -> &[Cluster] { theme.checked_sub(1).and_then(|t| self.themes.get(t)).map_or(&[], |t| t.clusters.as_slice()) }
    pub fn name(&self, ru: bool) -> &str { if ru || self.name_en.is_empty() { &self.name_ru } else { &self.name_en } }
    pub fn wants(&self, lc: &str) -> bool {
        self.pieces.iter().any(|p| pat_match(p, lc)) && !self.skip.iter().any(|p| pat_match(p, lc))
    }
    /// камень родственной пещеры в породе этой (in_lava_rock_03 → in_mold_rock_03): формы у них одни и те же
    pub fn alike(&self, lc: &str) -> Option<String> { self.like.iter().find_map(|(a, b)| lc.strip_prefix(a.as_str()).map(|r| format!("{b}{r}"))) }
    pub fn local_rock(&self, lc: &str) -> Option<String> {
        if !self.cave { return None; }
        let own = self.decor_share.first()?;
        for p in &self.decor_share[1..] {
            if let Some(rest) = lc.strip_prefix(p.as_str()).filter(|r| CAVE_ROCK.iter().any(|w| r.starts_with(w))) { return Some(format!("{own}{rest}")); }
            let (ps, os) = (p.strip_suffix("cave").unwrap_or(p), own.strip_suffix("cave").unwrap_or(own));
            if let Some(rest) = lc.strip_prefix(ps).filter(|r| r.starts_with("_rock") || r.starts_with("boulder")) { return Some(format!("{os}{rest}")); }
        }
        None
    }

    /// ID детали этого набора, если чужая деталь из родственного набора имеет ту же геометрию (in_mudcave_17 → in_bonecave_17)
    pub fn share_id(&self, lc: &str) -> Option<String> {
        let own = self.decor_share.first()?;
        self.decor_share[1..].iter().find_map(|p| lc.strip_prefix(p.as_str()).map(|rest| format!("{own}{rest}")))
    }
    pub fn fixed_of(&self, lc: &str) -> Option<&Vec<(String, V3, usize)>> {
        self.fixed.iter().find(|(k, _)| pat_match(k, lc)).map(|(_, v)| v)
    }
    pub fn with_of(&self, lc: &str) -> Vec<String> {
        self.with.iter().filter(|(k, _)| pat_match(k, lc)).flat_map(|(_, v)| v.clone()).collect()
    }
}

/// сравнение ID с образцом: `*` в любом месте — любая последовательность символов
pub fn pat_match(pat: &str, lc: &str) -> bool {
    let pat = pat.to_lowercase();
    let parts: Vec<&str> = pat.split('*').collect();
    if parts.len() == 1 { return pat == lc; }
    let mut rest = lc;
    for (i, p) in parts.iter().enumerate() {
        if i == 0 { let Some(r) = rest.strip_prefix(p) else { return false }; rest = r; }
        else if i == parts.len() - 1 { return rest.ends_with(p); }
        else { let Some(k) = rest.find(p) else { return false }; rest = &rest[k + p.len()..]; }
    }
    true
}

/// встроенные наборы; файл рядом с EXE того же вида их заменяет
pub const DEFAULT_KITS: &str = include_str!("interior_kits.ini");

/// версия файла наборов (`version = …` до первого раздела); у старых файлов её нет
pub fn kits_version(text: &str) -> Option<String> {
    for raw in text.lines() {
        let line = raw.split([';', '#']).next().unwrap_or("").trim();
        if line.starts_with('[') { return None; }
        if let Some((k, v)) = line.split_once('=') { if k.trim().eq_ignore_ascii_case("version") { return Some(v.trim().to_string()); } }
    }
    None
}

/// вросшая порода пещер родственных наборов: сталактиты, столбы, рамы проходов
const CAVE_ROCK: [&str; 3] = ["_stal", "_form", "_doorway"];

/// порода пещеры: камни, валуны, сталактиты, столбы. Они вросли в стены, пол и друг в друга, и это в порядке вещей
pub fn cave_rock(id: &str) -> bool {
    id.starts_with("in_") && (id.contains("_rock_") || id.contains("boulder") || CAVE_ROCK.iter().any(|w| id.contains(&format!("cave{w}"))))
}

/// большой кристалл пещеры: растёт из пола, часто наклонно, и опоры под всем габаритом не имеет
pub fn crystal(id: &str) -> bool { id.starts_with("act_crystal_0") || id.starts_with("in_t_crystal_0") }

/// голый огонь (пламя, горящие поленья): бывает только в очаге, камине или кострище
pub fn bare_fire(id: &str) -> bool {
    id.starts_with("light_fire") || id.starts_with("light_logpile") || id.starts_with("furn_log") || id.contains("firelogs") || id.contains("fire_logs")
}

/// очаг, камин, кострище: в нём огонь к месту
pub fn fire_holder(id: &str) -> bool {
    ["fireplace", "hearth", "firepit", "fire_pit", "pitfire", "brazier"].iter().any(|w| id.contains(w)) && !bare_fire(id)
}

/// разбор файла наборов (ini: [ключ], затем «имя = значение»; `;` и `#` — комментарии)
/// `ID x y z q` — дверь: сдвиг от рамы и поворот
fn door_of(val: &str) -> Option<(String, V3, usize)> {
    let w: Vec<&str> = val.split_whitespace().collect();
    let n = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    Some((w.first()?.to_lowercase(), [n(1), n(2), n(3)], (n(4) as i64).rem_euclid(4) as usize))
}

pub fn parse_kits(text: &str) -> Vec<KitDef> {
    let mut out: Vec<KitDef> = vec![];
    // `[@имя]` — общие строки, `use = имя` — вставить их в стиль
    let clean = |raw: &str| raw.split([';', '#']).next().unwrap_or("").trim().to_string();
    let mut shared: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let mut body: Vec<String> = vec![];
    let mut at: Option<String> = None;
    for line in text.lines().map(clean).filter(|l| !l.is_empty()) {
        if let Some(k) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) { at = k.trim().strip_prefix('@').map(|s| s.to_lowercase()); if at.is_some() { continue; } }
        match &at { Some(k) => shared.entry(k.clone()).or_default().push(line), None => body.push(line) }
    }
    let lines = body.into_iter().flat_map(|l| match l.split_once('=') {
        Some((k, v)) if k.trim().eq_ignore_ascii_case("use") => shared.get(&v.trim().to_lowercase()).cloned().unwrap_or_default(),
        _ => vec![l],
    });
    for line in lines {
        if let Some(k) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push(KitDef { key: k.trim().to_lowercase(), step: 256.0, ..Default::default() });
            continue;
        }
        let Some(kit) = out.last_mut() else { continue };
        let Some((name, val)) = line.split_once('=') else { continue };
        let val = val.trim();
        let list = || val.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
        let key = name.trim().to_lowercase();
        match key.as_str() {
            "name" => {
                let (ru, en) = val.split_once('|').unwrap_or((val, val));
                kit.name_ru = ru.trim().to_string();
                kit.name_en = en.trim().to_string();
            }
            "exit" => {
                if let Some((a, b)) = val.split_once('|') {
                    let (a, b): (Vec<&str>, Vec<&str>) = (a.split_whitespace().collect(), b.split_whitespace().collect());
                    let n = |i: usize| b.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                    if let (Some(j), Some(d)) = (a.first(), b.first()) {
                        kit.exit = Some((j.to_lowercase(), a.get(1).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0) % 4, d.to_lowercase(), [n(1), n(2), n(3)], (n(4) as i64).rem_euclid(4) as usize));
                    }
                }
            }
            "mode" => kit.free = val.eq_ignore_ascii_case("free"),
            "start" => kit.start.extend(list()),
            "decor_share" => kit.decor_share = list(),
            "gate_z" => { if let Ok(v) = val.parse::<f32>() { kit.gate_z = v; } }
            "decor_keep" => kit.decor_keep.extend(list()),
            "decor_skip" => kit.decor_skip.extend(list()),
            "exits" => { if let Ok(v) = val.parse::<usize>() { kit.exits = v; } }
            "pieces_from" => kit.pieces_from = val == "1" || val.eq_ignore_ascii_case("yes"),
            "rooms" => kit.rooms.extend(list()),
            "cells" => kit.cells.extend(list()),
            "creatures" => {
                let f: Vec<&str> = val.split('|').map(str::trim).collect();
                if f.len() >= 4 {
                    let mut cs = CreatureSet { key: f[0].to_lowercase(), name_ru: f[1].to_string(), name_en: f[2].to_string(), ..Default::default() };
                    for g in f[3].split('/') {
                        let mut grp = vec![];
                        for w in g.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
                            match w.strip_prefix('!') { Some(n) => cs.none.push(n.to_string()), None => grp.push(w) }
                        }
                        if !grp.is_empty() { cs.groups.push(grp); }
                    }
                    cs.clan = f.get(4).and_then(|x| x.strip_prefix("clan=")).map(|x| x.trim().to_lowercase());
                    kit.creature_sets.push(cs);
                }
            }
            "walls" => kit.walls.extend(list()),
            "levels" => kit.one_level = val.trim() == "1",
            "tiles" => {
                let f: Vec<&str> = val.split('|').map(|s| s.trim()).collect();
                let l = |i: usize| -> Vec<String> { f.get(i).map(|s| s.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect()).unwrap_or_default() };
                if f.len() >= 5 { if let Ok(step) = f[0].parse::<f32>() { kit.tiles = Some(TileSet { step, corner: l(1), side: l(2), door: l(3), center: l(4) }); } }
            }
            "slopes" => kit.slopes = val == "1",
            "descend" => { if let Ok(v) = val.parse::<f32>() { kit.descend = v.clamp(0.0, 1.0); } }
            "count" => { if let Ok(v) = val.parse::<usize>() { kit.count = v.min(300); } }
            "fixed" | "mount" => {
                if let Some((a, b)) = val.split_once(':') {
                    let items = b.split(',').filter_map(|it| {
                        let w: Vec<&str> = it.split_whitespace().collect();
                        let n = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                        w.first().map(|id| (id.to_lowercase(), [n(1), n(2), n(3)], (n(4) as i64).rem_euclid(4) as usize))
                    }).collect::<Vec<_>>();
                    let to = if key == "mount" { &mut kit.mount } else { &mut kit.fixed };
                    if !items.is_empty() { to.push((a.trim().to_lowercase(), items)); }
                }
            }
            "weight" => {
                for item in val.split(',') {
                    if let Some((a, b)) = item.split_once(':') { if let Ok(x) = b.trim().parse::<f32>() { kit.weights.push((a.trim().to_lowercase(), x.clamp(0.01, 100.0))); } }
                }
            }
            "cave" => kit.cave = val != "0",
            "deck" => kit.deck.extend(list()),
            "chambers" => kit.chambers.extend(list()),
            "fill" => kit.fill.extend(list()),
            "open" => {
                if let Some((a, b)) = val.split_once('|') {
                    if let Ok(r) = b.trim().parse::<f32>() { kit.open.push((a.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect(), r.clamp(32.0, 512.0))); }
                }
            }
            "theme_cells" | "theme_rare" | "theme_swap" | "theme_scatter" | "theme_fill" | "theme_cluster" | "theme_camp" | "theme_halls" | "theme_chambers" | "theme_nest" | "theme_hang" | "theme_vein" | "theme_rail" | "theme_house" | "theme_water" | "theme_meadow" | "theme_goods" | "theme_public" | "theme_shell" | "theme_loot" | "theme_block" | "theme_jail" | "theme_bunks" | "theme_must" | "theme_pews" | "theme_refill" | "theme_tall" | "theme_double" => {
                let Some((k, v)) = val.split_once('|') else { continue };
                let k = k.trim().to_lowercase();
                let Some(th) = kit.themes.iter_mut().find(|t| t.key == k) else { continue };
                let words = |s: &str| s.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
                match key.as_str() {
                    "theme_cells" => th.cells.extend(words(v)),
                    "theme_meadow" => { let (a, b) = v.split_once('|').unwrap_or((v, "")); th.meadow.push((words(a), b.trim().parse::<f32>().unwrap_or(1.0).clamp(0.0, 200.0))); }
                    "theme_goods" => {
                        let f: Vec<&str> = v.splitn(4, '|').map(str::trim).collect();
                        if f.len() == 4 {
                            let cells = words(f[3]).into_iter().map(|c| c.split_once('@').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((c, String::new()))).collect();
                            th.goods.push(Goods { key: f[0].to_lowercase(), name_ru: f[1].to_string(), name_en: f[2].to_string(), cells });
                        }
                    }
                    "theme_double" => th.double.extend(words(v)),
                    "theme_tall" => th.tall.extend(words(v)),
                    "theme_block" => { th.block = true; th.aisle = v.trim() == "коридор"; }
                    "theme_public" => th.public = v.trim() == "1",
                    "theme_shell" => {
                        let f: Vec<&str> = v.split('|').map(str::trim).collect();
                        let bodies: Vec<String> = f[0].split('+').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
                        let list = |i: usize| f.get(i).map(|s| words(s)).unwrap_or_default();
                        if !bodies.is_empty() { th.shells.push(ShellDef { bodies, fixed: list(1), loose: list(2), turn: f.get(3) == Some(&"turn"), loft: f.get(3) == Some(&"loft") }); }
                    }
                    "theme_jail" => th.jail = door_of(v),
                    "theme_bunks" => th.bunks = v.trim() == "1",
                    "theme_refill" => { if let Some((g, ids)) = v.split_once('|') { th.refill.push((g.trim().to_lowercase(), words(ids))); } }
                    "theme_pews" => th.pews.extend(words(v)),
                    "theme_must" => th.must.extend(words(v)),
                    "theme_loot" => th.loot = v.trim() == "1",
                    "theme_water" => th.water = v.trim() == "1",
                    "theme_rare" => th.rare = v.trim().parse().unwrap_or(0),
                    "theme_swap" => th.swap.extend(words(v).iter().map(|w| { let (a, b) = w.split_once('>').unwrap_or((w, "")); (a.trim().to_string(), b.trim().to_string()) })),
                    "theme_fill" => th.fill.extend(words(v)),
                    "theme_cluster" => {
                        let f: Vec<&str> = v.split('|').map(str::trim).collect();
                        let num = |i: usize, d: f32| f.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(d);
                        let c = Cluster { ids: words(f[0]), sc: num(1, 1.0).clamp(0.1, 4.0), foot: f.get(2).map(|s| words(s)).unwrap_or_default(), light: f.get(3).map(|s| s.to_lowercase()).unwrap_or_default(), per: num(4, 0.1).clamp(0.0, 2.0) };
                        if !c.ids.is_empty() { th.clusters.push(c); }
                    }
                    "theme_camp" => { let (a, b) = v.split_once('|').unwrap_or((v, "")); th.camps.push((words(a), b.trim().parse::<f32>().unwrap_or(400.0).clamp(128.0, 1024.0))); }
                    "theme_nest" => {
                        let f: Vec<&str> = v.split('|').map(str::trim).collect();
                        let (a, b) = f.get(1).and_then(|x| x.split_once('-')).unwrap_or(("5", "6"));
                        let lo = a.trim().parse::<usize>().unwrap_or(5).clamp(1, 20);
                        let low = |i: usize| f.get(i).map(|s| s.to_lowercase()).unwrap_or_default();
                        let n = Nest { ids: words(f[0]), count: (lo, b.trim().parse::<usize>().unwrap_or(6).clamp(lo, 20)), light: low(2), per: f.get(3).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.2).clamp(0.0, 4.0), keeper: low(4) };
                        if !n.ids.is_empty() { th.nests.push(n); }
                    }
                    "theme_hang" => { let (a, b) = v.split_once('|').unwrap_or((v, "")); th.hang.push((words(a), b.trim().parse::<f32>().unwrap_or(1.0).clamp(0.0, 10.0))); }
                    "theme_vein" => {
                        let f: Vec<&str> = v.split('|').map(str::trim).collect();
                        let n = Vein { ids: words(f[0]), per: f.get(1).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.25).clamp(0.0, 4.0), light: f.get(2).map(|s| s.to_lowercase()).unwrap_or_default() };
                        if !n.ids.is_empty() { th.veins.push(n); }
                    }
                    "theme_rail" => { let (a, b) = v.split_once('|').unwrap_or((v, "")); let ids = words(a); if ids.len() == 4 { th.rail = Some(Rail { ids, chance: b.trim().parse::<f32>().unwrap_or(0.5).clamp(0.0, 1.0) }); } }
                    "theme_house" => {
                        let f: Vec<&str> = v.split('|').map(str::trim).collect();
                        let side = |s: &str| { let (lo, hi) = s.split_once('-').unwrap_or((s, s)); let lo = lo.trim().parse::<i32>().unwrap_or(2).clamp(2, 8); (lo, hi.trim().parse::<i32>().unwrap_or(3).clamp(lo, 8)) };
                        let (lo, hi) = side(f.get(1).copied().unwrap_or("2-3"));
                        th.house = Some((f[0].parse::<usize>().unwrap_or(2).clamp(1, 12), lo, hi));
                        th.parlor = f.get(2).filter(|s| !s.is_empty()).map(|s| side(s));
                        th.floors = f.get(3).and_then(|s| s.parse::<usize>().ok()).unwrap_or(1).clamp(1, 5);
                    }
                    "theme_chambers" => th.chambers = v.trim().parse::<f32>().unwrap_or(0.0).clamp(0.0, 10.0),
                    "theme_halls" => th.halls = v.trim().parse::<f32>().unwrap_or(1.0).clamp(0.1, 10.0),
                    _ => {
                        // пустая россыпь — тоже своя: в шахтах грибы стиля не нужны
                        let s = th.scatter.get_or_insert_with(Vec::new);
                        if let Some((a, b)) = v.rsplit_once(':') { s.push((words(a), b.trim().parse::<f32>().unwrap_or(2.0).clamp(0.0, 20.0))); }
                    }
                }
            }
            "scatter" => {
                if let Some((a, b)) = val.rsplit_once(':') {
                    let n = b.trim().parse::<f32>().unwrap_or(2.0).clamp(0.0, 20.0);
                    kit.scatter.push((a.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect(), n));
                }
            }
            "seal" => kit.seal = val.trim() != "0",
            "bare" | "spacing" | "on_top" | "center" | "ensure" | "near" | "attach" | "to_wall" => {
                let f: Vec<&str> = val.split('|').map(str::trim).collect();
                let ids = |i: usize| -> Vec<String> { f.get(i).map(|x| x.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect()).unwrap_or_default() };
                let num = |i: usize, d: f32| f.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(d);
                match key.as_str() {
                    "bare" => kit.bare.push((ids(0), ids(1))),
                    "spacing" => kit.spacing.push((ids(0), num(1, 512.0).max(0.0))),
                    "on_top" => kit.on_top.push((ids(0), num(1, 0.5).clamp(0.0, 1.0), (num(2, 3.0) as usize).clamp(1, 8), num(3, 70.0).clamp(8.0, 512.0))),
                    "center" => { for id in ids(0) { kit.center.push((id, num(1, 0.5).clamp(0.0, 1.0))); } }
                    "near" => kit.near.push((ids(0), ids(1), num(2, 160.0).max(0.0))),
                    "attach" => kit.attach.push((ids(0), ids(1), num(2, 0.5).clamp(0.0, 1.0))),
                    "to_wall" => kit.to_wall.push((ids(0), num(1, 96.0).clamp(0.0, 512.0), num(2, 0.0).clamp(0.0, 0.9))),
                    _ => kit.ensure.push((ids(0), num(1, 12.0).max(1.0))),
                }
            }
            "decor_mult" => { if let Ok(v) = val.parse::<usize>() { kit.decor_mult = v.clamp(1, 4); } }
            "lights" => kit.visible_lights = val.eq_ignore_ascii_case("visible"),
            "decor_from" => {
                for w in val.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
                    match w.strip_prefix('!') { Some(n) => kit.decor_from.none.push(n.to_string()), None => kit.decor_from.any.push(w) }
                }
            }
            "theme" => {
                // theme = ключ | имя | name | слова, !не-слова
                let f: Vec<&str> = val.split('|').map(str::trim).collect();
                if f.len() >= 4 {
                    let mut th = Theme { key: f[0].to_lowercase(), name_ru: f[1].to_string(), name_en: f[2].to_string(), ..Default::default() };
                    for w in f[3].split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
                        match w.strip_prefix('!') { Some(n) => th.none.push(n.to_string()), None => th.any.push(w) }
                    }
                    kit.themes.push(th);
                }
            }
            "socket_inset" => { if let Ok(v) = val.parse::<f32>() { kit.socket_inset = v.clamp(0.0, 256.0); } }
            "plug" => {
                for item in val.split(',') {
                    let w: Vec<&str> = item.split_whitespace().collect();
                    let Some(id) = w.first() else { continue };
                    let n = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                    kit.plug.push((id.to_lowercase(), [n(1), n(2), n(3)], (n(4) as i64).rem_euclid(4) as usize));
                }
            }
            "step" => { if let Ok(v) = val.parse::<f32>() { if v >= 16.0 { kit.step = v; } } }
            "pieces" => kit.pieces.extend(list()),
            "skip" => kit.skip.extend(list()),
            "with" => {
                if let Some((a, b)) = val.split_once(':') {
                    kit.with.push((a.trim().to_lowercase(), b.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect()));
                }
            }
            "partition" => kit.partition = val.trim().to_lowercase(),
            "double_inset" => kit.double_inset = val.trim().parse().unwrap_or(0.0),
            "hearth" => kit.hearth.extend(val.split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty())),
            "like" => kit.like.extend(val.split(',').filter_map(|w| w.split_once('>')).map(|(a, b)| (a.trim().to_lowercase(), b.trim().to_lowercase()))),
            "jamb" => {
                let w: Vec<&str> = val.split_whitespace().collect();
                if let Some(id) = w.first() { kit.jamb = Some((id.to_lowercase(), w.get(1).and_then(|q| q.parse().ok()).unwrap_or(0) % 4)); }
            }
            "door" | "door2" => {
                if let Some(d) = door_of(&val) { if key == "door" { kit.door = Some(d); } else { kit.door2 = Some(d); } }
            }
            _ => {}
        }
    }
    out.retain(|k| !k.pieces.is_empty());
    for k in out.iter_mut() { if k.name_ru.is_empty() { k.name_ru = k.key.clone(); } }
    out
}

// ---------------------------------------------------------------- случайные числа

/// простой генератор (splitmix64): одно и то же зерно даёт ту же раскладку на любом ПК
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng { Rng(seed ^ 0x9E37_79B9_7F4A_7C15) }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next_u64() % n as u64) as usize } }
    pub fn unit(&mut self) -> f32 { (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32 }
    pub fn chance(&mut self, p: f32) -> bool { self.unit() < p }
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 { if hi <= lo { lo } else { lo + self.below((hi - lo + 1) as usize) as i32 } }
    pub fn shuffle<T>(&mut self, v: &mut [T]) { for i in (1..v.len()).rev() { let j = self.below(i + 1); v.swap(i, j); } }
}

// ---------------------------------------------------------------- раскладка

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Room, Dungeon }

#[derive(Clone, Debug)]
pub struct Params {
    pub mode: Mode,
    /// размер сетки (для комнаты — размер комнаты) в клетках
    pub w: i32,
    pub h: i32,
    pub rooms: usize,
    pub room_min: i32,
    pub room_max: i32,
    /// дом: сторона первой комнаты (зала таверны, гостиной поместья), если она своя
    pub parlor: Option<(i32, i32)>,
    /// дом из туннельных деталей; спальни вдоль прохода (`Theme::block`, `Theme::aisle`)
    pub block: bool, pub aisle: bool,
    /// тюрьма: дверь камер (`Theme::jail`)
    pub jail: Option<(String, V3, usize)>,
    /// извилистость коридоров 0..1
    pub twist: f32,
    /// доля тупиков, которые остаются 0..1
    pub dead_ends: f32,
    /// вероятность лишних проходов (кольца) 0..1
    pub loops: f32,
    pub seed: u64,
    /// уровней (подземелье): 1..10
    pub levels: usize,
    /// комнат на каждом уровне (пусто или короче числа уровней — остальным `rooms`)
    pub level_rooms: Vec<usize>,
    /// свободная сборка: деталей на каждом уровне
    pub level_count: Vec<usize>,
    /// свободная сборка: сколько деталей на все уровни
    pub count: usize,
    /// обязательные проходы наружу на краю сетки (к лестнице или двери на соседний уровень): клетка и сторона
    pub gates: Vec<(i32, i32, usize)>,
    /// нужен ли выход наружу
    pub exit: bool,
}

impl Default for Params {
    fn default() -> Params { Params { mode: Mode::Dungeon, w: 9, h: 9, rooms: 4, room_min: 2, room_max: 4, parlor: None, block: false, aisle: false, jail: None, twist: 0.5, dead_ends: 0.1, loops: 0.05, seed: 1, levels: 1, level_rooms: vec![], level_count: vec![], count: 30, gates: vec![], exit: true } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LCell { pub used: bool, pub room: Option<u16>, pub link: [Req; 4], pub door: [bool; 4],
    /// на этой стороне перегородка: деталь открыта, а пройти нельзя
    pub part: [bool; 4] }

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub cells: Vec<LCell>,
    /// комнаты: x, y, ширина, высота
    pub rooms: Vec<[i32; 4]>,
    /// выход наружу: клетка и сторона
    pub exit: Option<(i32, i32, usize)>,
}

impl Layout {
    fn new(w: i32, h: i32) -> Layout { Layout { w, h, cells: vec![LCell::default(); (w * h).max(0) as usize], rooms: vec![], exit: None } }
    pub fn inside(&self, x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < self.w && y < self.h }
    pub fn at(&self, x: i32, y: i32) -> &LCell { &self.cells[(y * self.w + x) as usize] }
    fn at_mut(&mut self, x: i32, y: i32) -> &mut LCell { let w = self.w; &mut self.cells[(y * w + x) as usize] }
    fn link(&mut self, x: i32, y: i32, d: usize, r: Req) {
        self.at_mut(x, y).link[d] = r;
        let (nx, ny) = (x + DIRS[d].0, y + DIRS[d].1);
        if self.inside(nx, ny) { self.at_mut(nx, ny).link[(d + 2) % 4] = r; }
    }
    fn degree(&self, x: i32, y: i32) -> usize { self.at(x, y).link.iter().filter(|r| **r != Req::Wall).count() }
    pub fn used(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        (0..self.h).flat_map(move |y| (0..self.w).map(move |x| (x, y))).filter(|&(x, y)| self.at(x, y).used)
    }
}

/// какие сочетания сторон есть в наборе (без учёта поворота)
pub fn patterns(pieces: &[Piece]) -> std::collections::HashSet<[Req; 4]> {
    pieces.iter().map(|p| canon(kinds(&p.sig))).collect()
}

/// раскладка комнат и коридоров; Err — с этим набором такую раскладку не собрать
/// дойти от клетки `a` до `b` по коридорам (не через комнаты) меньше чем за `limit` шагов
fn corridor_dist(l: &Layout, a: (i32, i32), b: (i32, i32), limit: usize) -> bool {
    let mut front = vec![a];
    let mut seen = std::collections::HashSet::from([a]);
    for _ in 0..limit {
        if front.contains(&b) { return true; }
        let mut next = vec![];
        for (x, y) in front {
            for (d, (dx, dy)) in DIRS.iter().enumerate() {
                let n = (x + dx, y + dy);
                if l.at(x, y).link[d] != Req::Pass || !l.inside(n.0, n.1) || l.at(n.0, n.1).room.is_some() { continue; }
                if seen.insert(n) { next.push(n); }
            }
        }
        front = next;
    }
    front.contains(&b)
}

pub fn make_layout(p: &Params, pats: &std::collections::HashSet<[Req; 4]>, rng: &mut Rng) -> Result<Layout, String> {
    use Req::*;
    let has = |x: [Req; 4]| pats.contains(&canon(x));
    let corner_ok = has([Room, Room, Wall, Wall]);
    let side_ok = has([Room, Room, Room, Wall]);
    let center_ok = has([Room, Room, Room, Room]);
    // самая большая сторона комнаты, которую можно собрать: без боковых деталей — 2, без середины — 2 по одной оси
    let max_side = if !corner_ok { 0 } else if side_ok { 64 } else { 2 };
    // без угловой детали с дверью дверь бывает только посередине стороны: комнаты от 3 клеток
    let corner_door = has([Room, Room, Pass, Wall]) || has([Room, Room, Wall, Pass]);
    let min_side = if !corner_door && side_ok && center_ok { 3 } else { 2 };
    // без тупиковой детали тупики не оставляются
    let dead_ends = if has([Pass, Wall, Wall, Wall]) { p.dead_ends } else { 0.0 };
    let room_cells = |l: &mut Layout, k: usize, r: [i32; 4]| {
        for y in r[1]..r[1] + r[3] {
            for x in r[0]..r[0] + r[2] {
                let c = l.at_mut(x, y);
                c.used = true;
                c.room = Some(k as u16);
                for (d, (dx, dy)) in DIRS.iter().enumerate() {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= r[0] && ny >= r[1] && nx < r[0] + r[2] && ny < r[1] + r[3] { c.link[d] = Room; }
                }
            }
        }
    };
    // дверь из клетки комнаты по стороне d: годится, если такая деталь есть
    let door_ok = |l: &Layout, x: i32, y: i32, d: usize| { let mut q = l.at(x, y).link; q[d] = Pass; has(q) };
    match p.mode {
        Mode::Room => {
            if max_side == 0 { return Err("corner".into()); }
            let (w, h) = (p.w.clamp(min_side, max_side.clamp(min_side, 16)), p.h.clamp(min_side, max_side.clamp(min_side, 16)));
            if (w > 2 && h > 2) && !center_ok { return Err("center".into()); }
            let mut l = Layout::new(w, h);
            l.rooms.push([0, 0, w, h]);
            room_cells(&mut l, 0, [0, 0, w, h]);
            let mut cands = vec![];
            for (x, y) in l.used().collect::<Vec<_>>() {
                for (d, (dx, dy)) in DIRS.iter().enumerate() {
                    if !l.inside(x + dx, y + dy) && door_ok(&l, x, y, d) { cands.push((x, y, d)); }
                }
            }
            if cands.is_empty() { return Err("door".into()); }
            let (x, y, d) = cands[rng.below(cands.len())];
            l.link(x, y, d, Pass);
            l.at_mut(x, y).door[d] = true;
            l.exit = Some((x, y, d));
            Ok(l)
        }
        Mode::Dungeon => {
            let (w, h) = (p.w.clamp(3, 40), p.h.clamp(3, 40));
            let mut l = Layout::new(w, h);
            // комнаты: чаще у края сетки (коридоры тогда идут серединой), с промежутком в клетку, чтобы коридор мог
            // их обойти
            if max_side > 0 {
                let (rmin, rmax) = (p.room_min.clamp(min_side, max_side.max(min_side)), p.room_max.clamp(min_side, max_side.max(min_side)));
                // не влезают — несколько попыток расстановки, в каждой следующей комнаты меньше (до наименьшего размера);
                // берётся та, где комнат больше всего
                let rmax = rmax.max(rmin);
                let mut best: Vec<[i32; 4]> = vec![];
                for round in 0..12i32 {
                    if best.len() >= p.rooms { break; }
                    let top = (rmax - round / 2).max(rmin);
                    let mut rooms: Vec<[i32; 4]> = vec![];
                    for _ in 0..p.rooms * 60 {
                        if rooms.len() >= p.rooms { break; }
                        let (mut rw, mut rh) = (rng.range(rmin, top), rng.range(rmin, top));
                        if !center_ok { if rng.chance(0.5) { rw = 2; } else { rh = 2; } }
                        if rw > w - 2 || rh > h - 2 { continue; }
                        let mut x = rng.range(0, w - rw);
                        let mut y = rng.range(0, h - rh);
                        if rng.chance(0.7) { x = if rng.chance(0.5) { 0 } else { w - rw }; }
                        if rng.chance(0.7) { y = if rng.chance(0.5) { 0 } else { h - rh }; }
                        let clash = rooms.iter().any(|o| x < o[0] + o[2] + 1 && o[0] < x + rw + 1 && y < o[1] + o[3] + 1 && o[1] < y + rh + 1);
                        if !clash { rooms.push([x, y, rw, rh]); }
                    }
                    if rooms.len() > best.len() { best = rooms; }
                }
                for r in best {
                    let k = l.rooms.len();
                    l.rooms.push(r);
                    room_cells(&mut l, k, r);
                }
            }
            // лабиринт по всем остальным клеткам (обход в глубину; извилистость — как часто сворачивать)
            let mut seen = vec![false; (w * h) as usize];
            for (i, c) in l.cells.iter().enumerate() { seen[i] = c.room.is_some(); }
            let start = loop {
                let (x, y) = (rng.below(w as usize) as i32, rng.below(h as usize) as i32);
                if !seen[(y * w + x) as usize] { break (x, y); }
            };
            seen[(start.1 * w + start.0) as usize] = true;
            l.at_mut(start.0, start.1).used = true;
            let mut stack: Vec<(i32, i32, Option<usize>)> = vec![(start.0, start.1, None)];
            while let Some(&(x, y, last)) = stack.last() {
                let free: Vec<usize> = (0..4).filter(|&d| { let (nx, ny) = (x + DIRS[d].0, y + DIRS[d].1); l.inside(nx, ny) && !seen[(ny * w + nx) as usize] }).collect();
                if free.is_empty() { stack.pop(); continue; }
                let d = match last { Some(ld) if free.contains(&ld) && !rng.chance(p.twist) => ld, _ => free[rng.below(free.len())] };
                let (nx, ny) = (x + DIRS[d].0, y + DIRS[d].1);
                seen[(ny * w + nx) as usize] = true;
                l.at_mut(nx, ny).used = true;
                l.link(x, y, d, Pass);
                stack.push((nx, ny, Some(d)));
            }
            // двери комнат: одна обязательно, вторая — по вероятности колец
            let mut keep = vec![false; (w * h) as usize];
            for k in 0..l.rooms.len() {
                let r = l.rooms[k];
                let mut cands = vec![];
                for y in r[1]..r[1] + r[3] {
                    for x in r[0]..r[0] + r[2] {
                        for (d, (dx, dy)) in DIRS.iter().enumerate() {
                            let (nx, ny) = (x + dx, y + dy);
                            if l.inside(nx, ny) && l.at(nx, ny).room.is_none() && l.at(nx, ny).used && l.at(x, y).link[d] == Wall && door_ok(&l, x, y, d) { cands.push((x, y, d)); }
                        }
                    }
                }
                if cands.is_empty() { return Err("door".into()); }
                rng.shuffle(&mut cands);
                let n = if cands.len() > 1 && rng.chance(p.loops * 4.0) { 2 } else { 1 };
                let mut made = 0;
                let mut first: Option<(i32, i32)> = None;
                for &(x, y, d) in &cands {
                    if made >= n { break; }
                    if !door_ok(&l, x, y, d) { continue; }
                    let (ox, oy) = (x + DIRS[d].0, y + DIRS[d].1);
                    // вторая дверь — из другого коридора: по коридорам от первой двери до неё не меньше 5 клеток
                    if let Some(f) = first { if corridor_dist(&l, f, (ox, oy), 5) { continue; } }
                    first.get_or_insert((ox, oy));
                    l.link(x, y, d, Pass);
                    l.at_mut(x, y).door[d] = true;
                    let (nx, ny) = (x + DIRS[d].0, y + DIRS[d].1);
                    keep[(ny * w + nx) as usize] = true;
                    made += 1;
                }
            }
            // проходы к соседним уровням: клетка у края, сторона наружу
            for &(gx, gy, gd) in &p.gates {
                if !l.inside(gx, gy) || l.at(gx, gy).room.is_some() || !l.at(gx, gy).used { return Err("exit".into()); }
                l.link(gx, gy, gd, Pass);
                keep[(gy * w + gx) as usize] = true;
            }
            // выход: коридор у края сетки (не там, где проходы к уровням)
            if p.exit {
                let mut border = vec![];
                for (x, y) in l.used().collect::<Vec<_>>() {
                    if l.at(x, y).room.is_some() || p.gates.iter().any(|g| (g.0, g.1) == (x, y)) { continue; }
                    for (d, (dx, dy)) in DIRS.iter().enumerate() { if !l.inside(x + dx, y + dy) { border.push((x, y, d)); } }
                }
                if border.is_empty() { return Err("exit".into()); }
                let (ex, ey, ed) = border[rng.below(border.len())];
                l.link(ex, ey, ed, Pass);
                l.exit = Some((ex, ey, ed));
                keep[(ey * w + ex) as usize] = true;
            }
            // тупики обрезаются, кроме дверей, выхода и малой доли оставленных
            let mut decided = vec![false; (w * h) as usize];
            loop {
                let mut changed = false;
                for (x, y) in l.used().collect::<Vec<_>>() {
                    let i = (y * w + x) as usize;
                    if l.at(x, y).room.is_some() || keep[i] || l.degree(x, y) > 1 { continue; }
                    if l.degree(x, y) == 1 && !decided[i] {
                        decided[i] = true;
                        if rng.chance(dead_ends) { keep[i] = true; continue; }
                    }
                    for d in 0..4 { if l.at(x, y).link[d] != Wall { l.link(x, y, d, Wall); } }
                    *l.at_mut(x, y) = LCell::default();
                    changed = true;
                }
                if !changed { break; }
            }
            // кольца: лишний проход между соседними коридорами
            for (x, y) in l.used().collect::<Vec<_>>() {
                if l.at(x, y).room.is_some() { continue; }
                for d in 0..2 {
                    let (nx, ny) = (x + DIRS[d].0, y + DIRS[d].1);
                    if !l.inside(nx, ny) || !l.at(nx, ny).used || l.at(nx, ny).room.is_some() || l.at(x, y).link[d] != Wall { continue; }
                    if rng.chance(p.loops) {
                        let (mut a, mut b) = (l.at(x, y).link, l.at(nx, ny).link);
                        a[d] = Pass; b[(d + 2) % 4] = Pass;
                        if has(a) && has(b) { l.link(x, y, d, Pass); }
                    }
                }
            }
            for (x, y) in l.used().collect::<Vec<_>>() {
                if !has(l.at(x, y).link) { return Err("shape".into()); }
            }
            Ok(l)
        }
    }
}

/// поставленная деталь: клетка, номер детали, поворот в четвертях
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile { pub x: i32, pub y: i32, pub piece: usize, pub q: usize }

/// подбор деталей под раскладку: виды сторон совпадают с раскладкой, проёмы соседей стыкуются; перебор с возвратом
pub fn tile(l: &Layout, pieces: &[Piece], rng: &mut Rng) -> Option<Vec<Tile>> {
    let cells: Vec<(i32, i32)> = l.used().collect();
    let rot: Vec<[Sig; 4]> = pieces.iter().map(|p| [p.rotated(0), p.rotated(1), p.rotated(2), p.rotated(3)]).collect();
    // кандидаты клетки: случайный порядок с учётом веса (окна реже)
    let cands: Vec<Vec<(usize, usize)>> = cells.iter().map(|&(x, y)| {
        let want = l.at(x, y).link;
        let mut v: Vec<(f32, (usize, usize))> = vec![];
        for (pi, p) in pieces.iter().enumerate() {
            for q in 0..4 {
                if kinds(&rot[pi][q]) != want { continue; }
                // окно — только на сторону, за которой ничего нет
                let w = p.win_rot(q);
                if (0..4).any(|d| w[d] && l.inside(x + DIRS[d].0, y + DIRS[d].1) && l.at(x + DIRS[d].0, y + DIRS[d].1).used) { continue; }
                // одна и та же деталь при симметрии даёт одинаковые повороты: не важно, перебор всё равно короткий
                v.push((rng.unit().powf(1.0 / p.weight.max(0.01)), (pi, q)));
            }
        }
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.into_iter().map(|e| e.1).collect()
    }).collect();
    if cands.iter().any(|c| c.is_empty()) { return None; }
    let index: std::collections::HashMap<(i32, i32), usize> = cells.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    let mut pick: Vec<usize> = vec![0; cells.len()];
    let mut i = 0usize;
    let mut steps = 0usize;
    while i < cells.len() {
        steps += 1;
        if steps > 200_000 { return None; }
        if pick[i] >= cands[i].len() {
            pick[i] = 0;
            if i == 0 { return None; }
            i -= 1;
            pick[i] += 1;
            continue;
        }
        let (pi, q) = cands[i][pick[i]];
        let sig = rot[pi][q];
        let (x, y) = cells[i];
        let ok = (0..4).all(|d| {
            let Some(&j) = index.get(&(x + DIRS[d].0, y + DIRS[d].1)) else { return true };
            if j >= i { return true; }
            let (pj, qj) = cands[j][pick[j]];
            sig[d].fits(&rot[pj][qj][(d + 2) % 4])
        });
        if ok { i += 1; } else { pick[i] += 1; }
    }
    Some(cells.iter().enumerate().map(|(i, &(x, y))| { let (piece, q) = cands[i][pick[i]]; Tile { x, y, piece, q } }).collect())
}

/// поворот точки на четверть оборота по часовой стрелке (как объект Morrowind), q раз
pub fn rot_cw(v: V3, q: usize) -> V3 {
    let mut p = v;
    for _ in 0..q % 4 { p = [p[1], -p[0], p[2]]; }
    p
}

/// поворот объекта (углы записи ячейки) после поворота всего вокруг вертикали на `dz` (как прибавка к углу Z
/// у объекта без наклона); у наклонённых предметов углы пересчитываются через матрицу
pub fn turn_rot(rot: V3, dz: f32) -> V3 {
    use super::r3math::{mmul, rot_xyz};
    let m = mmul(&rot_xyz([0.0, 0.0, dz]), &rot_xyz(rot));
    // m = Rx(A)·Ry(B)·Rz(C), углы записи — с обратным знаком
    let b = m[8].clamp(-1.0, 1.0).asin();
    let (a, c) = if b.cos().abs() > 1e-4 { ((-m[9]).atan2(m[10]), (-m[4]).atan2(m[0])) } else { (m[6].atan2(m[5]), 0.0) };
    let wrap = |v: f32| { let t = std::f32::consts::TAU; let w = v.rem_euclid(t); if w > std::f32::consts::PI { w - t } else { w } };
    [wrap(-a), wrap(-b), wrap(-c)]
}

/// объект для постановки в ячейку
#[derive(Clone, Debug, PartialEq)]
pub struct Place { pub id: String, pub pos: V3, pub rot: V3, pub sc: f32, pub kind: PlaceKind,
    /// дверь-переход: куда ведёт (точка и поворот в той же ячейке)
    pub dest: Option<(V3, V3)>,
    /// обстановка: номер места (предметы одного снимка друг другу не мешают)
    pub grp: u32 }

impl Place {
    fn quarter(id: &str, pos: V3, q: usize, kind: PlaceKind) -> Place { Place { id: id.to_string(), pos, rot: [0.0, 0.0, quarter_rad(q)], sc: 1.0, kind, dest: None, grp: 0 } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind { Piece, Jamb, Door, Decor }

/// центр клетки в мире: сетка центрирована на `origin`
pub fn cell_center(l: &Layout, step: f32, origin: V3, x: i32, y: i32) -> V3 {
    [origin[0] + (x as f32 - (l.w - 1) as f32 / 2.0) * step, origin[1] + (y as f32 - (l.h - 1) as f32 / 2.0) * step, origin[2]]
}

/// детали, рамы и двери по раскладке
pub fn build(l: &Layout, tiles: &[Tile], pieces: &[Piece], kit: &KitDef, origin: V3, doors: bool) -> Vec<Place> {
    let mut out = vec![];
    for t in tiles {
        let c = cell_center(l, kit.step, origin, t.x, t.y);
        let p = &pieces[t.piece];
        out.push(Place::quarter(&p.id, c, t.q, PlaceKind::Piece));
        for w in &p.with { out.push(Place::quarter(w, c, t.q, PlaceKind::Piece)); }
    }
    // перегородки: одна на сторону
    if let Some(id) = Some(&kit.partition).filter(|s| !s.is_empty()) {
        for (x, y) in l.used() { for d in (0..2).filter(|&d| l.at(x, y).part[d]) {
            let c = cell_center(l, kit.step, origin, x, y);
            out.push(Place::quarter(id, [c[0] + DIRS[d].0 as f32 * kit.step / 2.0, c[1] + DIRS[d].1 as f32 * kit.step / 2.0, c[2]], d, PlaceKind::Piece));
        } }
    }
    // двери комнат и выход
    let mut gates: Vec<(i32, i32, usize, bool)> = vec![];
    for (x, y) in l.used() { for d in 0..4 { if l.at(x, y).door[d] { gates.push((x, y, d, doors)); } } }
    if let Some((x, y, d)) = l.exit { if !gates.iter().any(|g| (g.0, g.1, g.2) == (x, y, d)) { gates.push((x, y, d, true)); } else if let Some(g) = gates.iter_mut().find(|g| (g.0, g.1, g.2) == (x, y, d)) { g.3 = true; } }
    for (x, y, d, with_door) in gates {
        if let Some((j, jq, door, off, dq)) = kit.exit.as_ref().filter(|_| l.exit == Some((x, y, d))) {
            let own = KitDef { step: kit.step, jamb: Some((j.clone(), *jq)), door: Some((door.clone(), *off, *dq)), ..Default::default() };
            grid_gate(&mut out, l, &own, origin, x, y, d, true, None);
            continue;
        }
        grid_gate(&mut out, l, kit, origin, x, y, d, with_door, None);
    }
    out
}

/// рама (и дверь) на стороне `d` клетки; `dest` — дверь-переход в той же ячейке
#[allow(clippy::too_many_arguments)]
fn grid_gate(out: &mut Vec<Place>, l: &Layout, kit: &KitDef, origin: V3, x: i32, y: i32, d: usize, with_door: bool, dest: Option<(V3, V3)>) {
    let Some((jid, jq)) = &kit.jamb else { return };
    let c = cell_center(l, kit.step, origin, x, y);
    let h = kit.step / 2.0;
    let jp = [c[0] + DIRS[d].0 as f32 * h, c[1] + DIRS[d].1 as f32 * h, c[2]];
    let q = (jq + d) % 4;
    out.push(Place::quarter(jid, jp, q, PlaceKind::Jamb));
    if with_door {
        for (did, off, dq) in kit.door.iter().chain(kit.door2.iter()) {
            let o = rot_cw(*off, q);
            let mut p = Place::quarter(did, [jp[0] + o[0], jp[1] + o[1], jp[2] + o[2]], (q + dq) % 4, PlaceKind::Door);
            p.dest = dest;
            out.push(p);
        }
    }
}

// ---------------------------------------------------------------- уровни сеточных стилей

/// лестница сеточного стиля: деталь в клетку с проходами на противоположных сторонах на разной высоте
#[derive(Clone, Debug)]
pub struct GStair { pub id: String, pub high: Socket, pub low: Socket }

impl GStair {
    /// подъём по сетке высот в 32: у проёмов бывают пороги, а детали игры стоят ровно
    pub fn rise(&self) -> f32 { (((self.high.floor - self.low.floor) / 32.0).round() * 32.0).max(32.0) }
}

/// лестницы среди деталей стиля (по геометрии; в обычный подбор они не попадают)
pub fn grid_stairs(kit: &KitDef, geoms: &[(String, Geom)]) -> Vec<GStair> {
    let h = kit.step / 2.0;
    let mut v: Vec<GStair> = geoms.iter().filter(|(id, _)| kit.wants(id)).filter_map(|(id, g)| {
        if g.max[0] - g.min[0] > kit.step + 48.0 || g.max[1] - g.min[1] > kit.step + 48.0 { return None; }
        let mut so = sockets(g);
        if so.len() < 2 { so = sockets_by(g, 0.0, true); }
        if so.len() != 2 || (so[0].side + 2) % 4 != so[1].side { return None; }
        for s in &so {
            let (plane, along) = if s.side % 2 == 0 { (s.pos[1], s.pos[0]) } else { (s.pos[0], s.pos[1]) };
            if (plane.abs() - h).abs() > 24.0 || along.abs() > 32.0 { return None; }
        }
        if (so[0].floor - so[1].floor).abs() < 96.0 { return None; }
        let (high, low) = if so[0].floor > so[1].floor { (so[0], so[1]) } else { (so[1], so[0]) };
        Some(GStair { id: id.clone(), high, low })
    }).collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

/// общая высота пола деталей стиля (в системе детали)
pub fn grid_floor(pieces: &[Piece]) -> f32 {
    pieces.iter().flat_map(|p| p.sig.iter()).filter(|e| e.kind() != Req::Wall).map(|e| e.floor).min().unwrap_or(0) as f32
}

/// раскладка всех уровней сеточного стиля: уровни стоят друг под другом (с запасом по высоте, чтобы детали
/// не задевали друг друга). Переход — лестничный пролёт за краем сетки: лестницы подряд вниз, разворот двумя
/// поворотами и коридор обратно под пролётом к краю нижнего уровня. Чётные уровни уходят вниз на восток,
/// нечётные — на запад, так пролёты не встречаются. Без лестниц уровни соединяются дверями-переходами
#[derive(Clone, Debug)]
pub struct GridPlan {
    pub levels: Vec<(Layout, Vec<Tile>)>,
    /// переход между уровнями k и k+1: проход с уровня k (клетка, сторона) и вход на уровень k+1
    pub links: Vec<((i32, i32, usize), (i32, i32, usize))>,
    /// своя дверь комнат (решётка камеры)
    pub door: Option<(String, V3, usize)>,
    /// лестница (номер в списке лестниц) или двери
    pub stair: Option<usize>,
    /// лестниц в пролёте
    pub flight: usize,
    /// высота каждого уровня относительно первого
    pub dz: Vec<f32>,
    /// дом (inthouse.rs): этажи вверх, лестница — `flight` клеток подряд между комнатами соседних этажей
    pub house: bool,
}

/// деталь-коридор с проходами ровно на сторонах `open` (поворот подбирается), подходящая к соседу `prev` на стороне `back`
fn pass_piece(pieces: &[Piece], open: [bool; 4], prev: Option<(&Sig, usize)>) -> Option<(usize, usize)> {
    let want: [Req; 4] = std::array::from_fn(|d| if open[d] { Req::Pass } else { Req::Wall });
    // сначала то, что подходит к соседу, иначе любой коридор нужного вида
    for strict in [true, false] {
        let mut best: Option<(usize, usize)> = None;
        for (pi, p) in pieces.iter().enumerate() {
            for q in 0..4 {
                let s = p.rotated(q);
                if kinds(&s) != want { continue; }
                if strict { if let Some((ps, back)) = prev { if !s[back].fits(&ps[(back + 2) % 4]) { continue; } } }
                if best.is_none_or(|b| p.weight > pieces[b.0].weight) { best = Some((pi, q)); }
            }
        }
        if best.is_some() { return best; }
    }
    None
}

pub fn generate_levels(p: &Params, pieces: &[Piece], stairs: &[GStair], kit: &KitDef) -> Result<GridPlan, String> {
    let n = if p.mode == Mode::Dungeon { p.levels.clamp(1, 10) } else { 1 };
    let exit = kit.jamb.is_some();
    if n == 1 {
        let q = Params { gates: vec![], exit: exit || p.mode == Mode::Room, rooms: p.level_rooms.first().copied().unwrap_or(p.rooms), ..p.clone() };
        let (l, t) = generate(&q, pieces)?;
        return Ok(GridPlan { door: p.jail.clone(), levels: vec![(l, t)], links: vec![], stair: None, flight: 0, dz: vec![0.0], house: false });
    }
    // лестница годится, если в стиле есть повороты и прямые коридоры для разворота
    let turns = pass_piece(pieces, [true, true, false, false], None).is_some() && pass_piece(pieces, [false, true, false, true], None).is_some();
    let stair = if stairs.is_empty() || !turns { None } else { Some((p.seed as usize) % stairs.len()) };
    if stair.is_none() && (kit.door.is_none() || kit.jamb.is_none()) { return Err("stairs".into()); }
    let (w, h) = (p.w.clamp(3, 40), p.h.clamp(3, 40));
    // запас по высоте: самая высокая деталь (с лестницей) и ещё немного
    let tall = pieces.iter().map(|pc| pc.tall).fold(0.0, f32::max).max(kit.step * 0.5) + 64.0;
    let (flight, gap) = match stair {
        Some(si) => { let d = (stairs[si].high.floor - stairs[si].low.floor).max(32.0); let m = (tall / d).ceil().max(1.0) as usize; (m, m as f32 * d) }
        None => (0, tall + 64.0),
    };
    let mut rng = Rng::new(p.seed ^ 0x1E7E1);
    let mut last = String::from("shape");
    for attempt in 0..30u64 {
        let mut links = vec![];
        for k in 0..n - 1 {
            let side = if k % 2 == 0 { 1 } else { 3 };
            let x = if side == 1 { w - 1 } else { 0 };
            let r = rng.range(0, h - 1);
            // со ступенями вход на нижний уровень — в соседнем ряду (коридор под пролётом), с дверями — тот же
            let e = if stair.is_none() { r } else if r + 1 < h && (r == 0 || rng.chance(0.5)) { r + 1 } else { r - 1 };
            links.push(((x, r, side), (x, e, side)));
        }
        let mut levels = vec![];
        for k in 0..n {
            let mut gates = vec![];
            if k > 0 { gates.push(links[k - 1].1); }
            if k + 1 < n { gates.push(links[k].0); }
            let rooms = p.level_rooms.get(k).copied().unwrap_or(p.rooms);
            let q = Params { seed: p.seed.wrapping_add(k as u64 * 7919 + attempt * 104_729), gates, exit: exit && k == 0, w, h, rooms, ..p.clone() };
            match generate(&q, pieces) { Ok(v) => levels.push(v), Err(e) => { last = e; break; } }
        }
        if levels.len() < n { continue; }
        let dz = (0..n).map(|k| -(k as f32) * gap).collect();
        return Ok(GridPlan { door: p.jail.clone(), levels, links, stair, flight, dz, house: false });
    }
    Err(last)
}

/// дом: раскладка этажей (inthouse.rs) и подбор деталей к ней
pub fn generate_house(p: &Params, pieces: &[Piece], stairs: &[GStair], step: f32) -> Result<GridPlan, String> {
    let pats = patterns(pieces);
    let mut rng = Rng::new(p.seed ^ 0x40_05E5);
    for _ in 0..60 {
        let stair = if stairs.is_empty() { None } else { Some(rng.below(stairs.len())) };
        // этаж — высота клетки: столько лестниц подряд, сколько нужно на неё
        let flight = stair.map_or(0, |s| (step / stairs[s].rise()).ceil() as usize);
        let Some((ls, links)) = super::inthouse::house_layout(p, &pats, flight, &mut rng) else { continue };
        let Some(levels) = ls.into_iter().map(|l| tile(&if p.block { super::inthouse::tunnels(&l) } else { l.clone() }, pieces, &mut rng).map(|t| (l, t))).collect::<Option<Vec<_>>>() else { continue };
        let rise = stair.map_or(0.0, |s| flight as f32 * stairs[s].rise());
        let dz = (0..levels.len()).map(|k| k as f32 * rise).collect();
        return Ok(GridPlan { door: p.jail.clone(), levels, links, stair, flight, dz, house: true });
    }
    Err("shape".into())
}

/// начало уровня k (центр его сетки): все уровни друг под другом
pub fn level_origin(plan: &GridPlan, _kit: &KitDef, origin: V3, k: usize) -> V3 {
    [origin[0], origin[1], origin[2] + plan.dz[k]]
}

/// объекты всех уровней: детали, двери, лестничные пролёты или двери-переходы между уровнями
pub fn build_levels(plan: &GridPlan, pieces: &[Piece], stairs: &[GStair], kit: &KitDef, origin: V3, doors: bool) -> Vec<Place> {
    let own = plan.door.as_ref().map(|d| KitDef { door: Some(d.clone()), ..kit.clone() });
    let kit = own.as_ref().unwrap_or(kit);
    let mut out = vec![];
    let floor = grid_floor(pieces);
    let n = plan.levels.len();
    for (k, (l, t)) in plan.levels.iter().enumerate() {
        let o = level_origin(plan, kit, origin, k);
        out.extend(build(l, t, pieces, kit, o, doors));
        if k + 1 == n { continue; }
        let ((x, r, side), (_, e, _)) = plan.links[k];
        let o2 = level_origin(plan, kit, origin, k + 1);
        let sx = DIRS[side].0;
        let back = (side + 2) % 4;
        if let Some(st) = plan.stair.and_then(|si| stairs.get(si)).filter(|_| plan.house) {
            // нижний проём лестницы — к комнате этого этажа
            let up = ((floor - st.low.floor) / 32.0).round() * 32.0;
            for i in 0..plan.flight as i32 {
                let c = cell_center(l, kit.step, o, x + sx * (i + 1), r + DIRS[side].1 * (i + 1));
                out.push(Place::quarter(&st.id, [c[0], c[1], c[2] + up + i as f32 * st.rise()], (back + 4 - st.low.side) % 4, PlaceKind::Piece));
            }
            continue;
        }
        match plan.stair {
            Some(si) => {
                let st = &stairs[si];
                let d = st.high.floor - st.low.floor;
                // верхний проём лестницы смотрит назад, к уровню
                let q = (back + 4 - st.high.side) % 4;
                for i in 0..plan.flight {
                    let c = cell_center(l, kit.step, o, x + sx * (i as i32 + 1), r);
                    out.push(Place::quarter(&st.id, [c[0], c[1], c[2] + floor - st.high.floor - i as f32 * d], q, PlaceKind::Piece));
                }
                // разворот: два поворота за пролётом и коридор обратно к уровню k+1
                let xt = x + sx * (plan.flight as i32 + 1);
                let to_e = if e > r { 0 } else { 2 };
                let mut put = |cx: i32, cy: i32, open: [bool; 4], prev: Option<(&Sig, usize)>| -> Option<Sig> {
                    let (pi, q) = pass_piece(pieces, open, prev)?;
                    let c = cell_center(l, kit.step, o2, cx, cy);
                    out.push(Place::quarter(&pieces[pi].id, c, q, PlaceKind::Piece));
                    for wd in &pieces[pi].with { out.push(Place::quarter(wd, c, q, PlaceKind::Piece)); }
                    Some(pieces[pi].rotated(q))
                };
                let mut a = [false; 4];
                a[back] = true;
                a[to_e] = true;
                let sa = put(xt, r, a, None);
                let mut b = [false; 4];
                b[back] = true;
                b[(to_e + 2) % 4] = true;
                let mut prev = put(xt, e, b, sa.as_ref().map(|s| (s, (to_e + 2) % 4)));
                let mut hall = [false; 4];
                hall[side] = true;
                hall[back] = true;
                for i in (1..=plan.flight as i32).rev() {
                    prev = put(x + sx * i, e, hall, prev.as_ref().map(|s| (s, side)));
                }
            }
            None => {
                let a = cell_center(l, kit.step, o, x, r);
                let b = cell_center(&plan.levels[k + 1].0, kit.step, o2, x, e);
                // перед дверью на соседнем уровне, лицом от неё
                let to_b = ([b[0], b[1], b[2] + floor + 16.0], [0.0, 0.0, quarter_rad(back)]);
                let to_a = ([a[0], a[1], a[2] + floor + 16.0], [0.0, 0.0, quarter_rad(back)]);
                grid_gate(&mut out, l, kit, o, x, r, side, true, Some(to_b));
                grid_gate(&mut out, &plan.levels[k + 1].0, kit, o2, x, e, side, true, Some(to_a));
            }
        }
    }
    out
}

/// обстановка всех уровней
pub fn decorate_levels(plan: &GridPlan, pieces: &[Piece], kit: &KitDef, decor: &Decor, o: &DecorOpts, origin: V3, seed: u64) -> Vec<Place> {
    let mut spots = vec![];
    for (k, (l, t)) in plan.levels.iter().enumerate() {
        let lo = level_origin(plan, kit, origin, k);
        spots.extend(t.iter().map(|t| (pieces[t.piece].id.clone(), cell_center(l, kit.step, lo, t.x, t.y), t.q)));
    }
    decorate_spots(&spots, decor, o, seed)
}

// ---------------------------------------------------------------- декор

/// вид предмета обстановки (для переключателей окна)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cat { Light, Container, Creature, Clutter, Loot }

pub fn cat_of(tag: &[u8; 4]) -> Option<Cat> {
    match tag {
        b"LIGH" => Some(Cat::Light),
        b"CONT" => Some(Cat::Container),
        b"CREA" | b"LEVC" => Some(Cat::Creature),
        b"STAT" | b"MISC" | b"ACTI" | b"INGR" => Some(Cat::Clutter),
        b"WEAP" | b"ARMO" | b"CLOT" | b"ALCH" | b"APPA" | b"LOCK" | b"PROB" | b"REPA" | b"BOOK" => Some(Cat::Loot),
        _ => None,
    }
}

/// объект настоящей ячейки (ID строчными)
#[derive(Clone, Debug)]
pub struct SeenRef { pub id: String, pub tag: [u8; 4], pub pos: V3, pub rot: V3, pub sc: f32,
    /// у записи есть скрипт (квестовые сундуки, ловушки): такие не берутся
    pub script: bool,
    /// куда ведёт дверь-переход: в этой же ячейке (точка, поворот), `Some(None)` — в другом месте
    pub to: Option<Option<(V3, V3)>> }

/// предмет снимка в системе детали
#[derive(Clone, Debug)]
pub struct DecorItem { pub id: String, pub cat: Cat, pub pos: V3, pub rot: V3, pub sc: f32,
    /// номер ячейки, с которой снято
    pub from: u32 }

/// обстановка, снятая с настоящих интерьеров: для каждой детали — снимки того, что стояло в её клетке
#[derive(Clone, Debug, Default)]
pub struct Decor { pub by_piece: std::collections::HashMap<String, Vec<Vec<DecorItem>>>, pub cells: usize,
    /// `attach`: что висело на детали (косяке) в игре — по ID детали, в её системе (поворот снят)
    pub attached: std::collections::HashMap<String, Vec<Vec<DecorItem>>>,
    /// `theme_camp`: места целиком, в системе главной вещи (она первая), — по списку на каждую строку ключа
    pub camps: Vec<Vec<Vec<DecorItem>>>,
    /// предметы, обычные для этих ячеек: есть хотя бы в четверти из них (и не меньше чем в двух)
    pub typical: std::collections::HashSet<String> }

impl Decor {
    pub fn snapshots(&self) -> usize { self.by_piece.values().map(|v| v.len()).sum() }
}

/// где у детали можно брать обстановку: габарит в плоскости, пол, середины проходов (их не загораживать)
#[derive(Clone, Debug)]
pub struct Shape { pub min: [f32; 2], pub max: [f32; 2], pub floor: f32, pub mouths: Vec<[f32; 2]>,
    /// пол самого высокого проёма (у наклонных ходов и многоярусных залов выше `floor`)
    pub top: f32 }

/// очертания сеточных деталей: клетка, проходы — середины сторон-проходов
pub fn grid_shapes(kit: &KitDef, pieces: &[Piece]) -> std::collections::HashMap<String, Shape> {
    let h = kit.step / 2.0;
    pieces.iter().map(|p| (p.id.clone(), Shape {
        min: [-h, -h], max: [h, h],
        floor: p.sig.iter().filter(|e| e.kind() != Req::Wall).map(|e| e.floor).min().unwrap_or(0) as f32,
        top: p.sig.iter().filter(|e| e.kind() != Req::Wall).map(|e| e.floor).min().unwrap_or(0) as f32,
        mouths: (0..4).filter(|&e| p.sig[e].kind() == Req::Pass).map(|e| [DIRS[e].0 as f32 * h, DIRS[e].1 as f32 * h]).collect(),
    })).collect()
}

/// габарит объекта в мире (по углам габарита модели)
pub fn world_box(g: &Geom, pos: V3, rot: V3, sc: f32) -> (V3, V3) {
    let m = obj_matrix(pos, rot, sc);
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for k in 0..8 {
        let c = [if k & 1 == 0 { g.min[0] } else { g.max[0] }, if k & 2 == 0 { g.min[1] } else { g.max[1] }, if k & 4 == 0 { g.min[2] } else { g.max[2] }];
        let w = xform_point(&m, c);
        for i in 0..3 { lo[i] = lo[i].min(w[i]); hi[i] = hi[i].max(w[i]); }
    }
    (lo, hi)
}

/// основа ID для многочастной мебели: furn_com_rm_bar_03 → furn_com_rm_bar
fn stem(id: &str) -> &str { id.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_') }

/// ячейка затоплена (вода, кувшинки, водоросли): её обстановка в сухой зал не годится
fn flooded(c: &[SeenRef]) -> bool { c.iter().any(|r| is_wet(&r.id)) }

fn is_wet(id: &str) -> bool { id.contains("water") || id.contains("lilypad") || id.contains("kelp") }

/// снимок взят не из локаций темы (своих для детали мало): в `DecorItem::from`
const BORROWED: u32 = 1 << 31;

/// тема на своих локациях: замены предметов и дополнение снимков. У детали, которой в локациях темы не было или почти
/// не было, берутся её снимки из остальных ячеек стиля — но только предметы, которые в этой теме встречаются
pub fn theme_decor(kit: &KitDef, th: &Theme, mut d: Decor, base: &Decor, known: &dyn Fn(&str) -> bool, size: &dyn Fn(&str) -> Option<(V3, V3)>) -> Decor {
    let swap = |s: &[DecorItem]| -> Vec<DecorItem> { s.iter().filter_map(|i| { let id = th.swapped(&i.id)?; (id == i.id || known(&id)).then(|| DecorItem { id, ..i.clone() }) }).collect() };
    for v in d.by_piece.values_mut() { for s in v.iter_mut() { *s = swap(s); } v.retain(|s| !s.is_empty()); }
    d.by_piece.retain(|_, v| !v.is_empty());
    if !kit.cave || d.by_piece.is_empty() { return d; }
    // в чужих снимках — только то, что для темы обычно (грибы из одной яичной шахты не делают их частыми во всех)
    let ids: std::collections::HashSet<String> = d.by_piece.values().flatten().flatten().map(|i| i.id.clone()).filter(|i| d.typical.contains(i)).collect();
    let deck = |id: &str| kit.deck.iter().any(|p| pat_match(p, id));
    // ящики и бочки чужих снимков заменяются ёмкостями темы похожего размера: место обжито, но не по-бандитски
    let boxes: Vec<(&String, V3, V3)> = th.fill.iter().filter(|i| ["crate_", "barrel_", "urn_", "com_", "chest_"].iter().any(|p| i.starts_with(p)) && known(i)).filter_map(|i| size(i).map(|(a, b)| (i, a, b))).collect();
    let stand_in = |i: &DecorItem| -> Option<DecorItem> {
        if i.cat != Cat::Container || i.id.starts_with("flora_") || i.id.starts_with("rock_") || i.id.contains("corpse") { return None; }
        let (a, b) = size(&i.id)?;
        let near: Vec<&(&String, V3, V3)> = boxes.iter().filter(|(_, c, e)| (0..3).all(|k| (0.6..1.5).contains(&((e[k] - c[k]) / (b[k] - a[k]).max(1.0))))).collect();
        let (id, c, _) = near.get((i.pos[0].abs() + i.pos[1].abs()) as usize % near.len().max(1))?;
        Some(DecorItem { id: id.to_string(), pos: [i.pos[0], i.pos[1], i.pos[2] + (a[2] - c[2]) * i.sc], ..i.clone() })
    };
    for (pid, snaps) in &base.by_piece {
        let own = d.by_piece.get(pid).map_or(0, |v| v.len());
        if own >= 3 { continue; }
        let mut add: Vec<Vec<DecorItem>> = snaps.iter().filter_map(|s| {
            // настил — только целиком
            let whole = s.iter().filter(|i| deck(&i.id)).all(|i| ids.contains(&i.id));
            let v: Vec<DecorItem> = s.iter().filter_map(|i| if ids.contains(&i.id) { (whole || !deck(&i.id)).then(|| i.clone()) } else { stand_in(i) }).map(|i| DecorItem { from: i.from | BORROWED, ..i }).collect();
            (!v.is_empty()).then_some(v)
        }).collect();
        // сначала те, где уцелело больше
        add.sort_by_key(|v| std::cmp::Reverse((v.iter().filter(|i| !matches!(i.cat, Cat::Light | Cat::Creature) && !cave_rock(&i.id) && !i.id.starts_with("flora_") && !i.id.starts_with("sound_")).count(), v.len())));
        add.truncate(6);
        if !add.is_empty() { d.by_piece.entry(pid.clone()).or_default().extend(add); }
    }
    d
}

/// снять обстановку: в каждой ячейке детали набора (на сетке, повёрнутые на четверти) дают систему координат,
/// предметы в их клетке переводятся в неё. Берутся только частые предметы (не уникальные), без дверей,
/// НПС, маркеров и чужой архитектуры. Предмет берётся только вместе с тем, на чём он стоит: если стол, полка
/// или помост не попали в снимок (редкие, за краем клетки, у прохода), снятое с них тоже не берётся; части
/// многочастной мебели (барная стойка) — только все вместе. `sel` — какие ячейки брать (тема), `models` —
/// геометрия моделей по ID (без неё правило опоры для предмета не действует)
pub fn learn_decor(kit: &KitDef, shapes: &std::collections::HashMap<String, Shape>, cells: &[Vec<SeenRef>], sel: &[bool], models: &std::collections::HashMap<String, Geom>, theme: Option<&Theme>) -> Decor {
    use std::collections::HashMap;
    let mut freq: HashMap<&str, usize> = HashMap::new();
    for c in cells { for r in c { *freq.entry(r.id.as_str()).or_default() += 1; } }
    // редкое в локациях темы: нигде не набирается `rare` штук в одной локации
    let rare = theme.map_or(0, |t| t.rare);
    let mut most: HashMap<&str, usize> = HashMap::new();
    // во скольких локациях темы предмет есть: в большом списке взятое из одной-единственной локации теме не свойственно
    let mut wide: HashMap<&str, usize> = HashMap::new();
    let mut themed = 0;
    if theme.is_some() && kit.cave {
        for c in cells.iter().enumerate().filter(|(i, _)| sel.get(*i).copied().unwrap_or(true)).map(|x| x.1) {
            let mut n: HashMap<&str, usize> = HashMap::new();
            for r in c { *n.entry(r.id.as_str()).or_default() += 1; }
            themed += 1;
            for (k, v) in n { *wide.entry(k).or_default() += 1; let m = most.entry(k).or_default(); *m = v.max(*m); }
        }
    }
    let drowned = theme.is_some_and(|t| t.water);
    let deck = |id: &str| kit.deck.iter().any(|p| pat_match(p, id));
    let slim = KitDef { cave: kit.cave, free: kit.free, deck: kit.deck.clone(), ..Default::default() };
    let jamb_door: Vec<&str> = kit.jamb.iter().map(|j| j.0.as_str()).chain(kit.door.iter().map(|d| d.0.as_str())).chain(kit.plug.iter().map(|p| p.0.as_str())).collect();
    let keep = |id: &str| kit.decor_keep.iter().any(|p| pat_match(p, id));
    // архитектура: не обстановка и не помеха
    let arch = |r: &SeenRef| -> bool {
        // каменная рама дощатой двери: деталь по имени, но проёмов у неё нет, ставится вместе с дверью
        if kit.cave && r.id.contains("cave_doorway") && keep(&r.id) { return false; }
        if kit.wants(&r.id) || kit.share_id(&r.id).is_some() || jamb_door.contains(&r.id.as_str()) || r.tag == *b"DOOR" && !(kit.cave && keep(&r.id)) { return true; }
        r.tag == *b"STAT" && !keep(&r.id) && (r.id.starts_with("in_") || r.id.starts_with("ex_") || r.id.starts_with("t_") && r.id.contains("_in"))
    };
    let skip = |r: &SeenRef| -> Option<Cat> {
        // дощатая дверь в раме посреди хода
        let cat = if kit.cave && r.tag == *b"DOOR" && keep(&r.id) { Cat::Clutter } else { cat_of(&r.tag)? };
        // со скриптом — обычно квестовые (сундук, ловушка), они единичны; частые контейнеры со скриптом (урны с прахом
        // во всех гробницах) и звуки — обычная обстановка
        let common_script = freq.get(r.id.as_str()).copied().unwrap_or(0) >= 20 && (cat == Cat::Container || r.id.starts_with("sound_"));
        // спальники в игре — активаторы со скриптом сна
        // и то, что тема сама ставит в пустые места (кристаллы у магов)
        let own = theme.is_some_and(|t| kit.cave && (t.fill.contains(&r.id) || t.clusters.iter().any(|c| c.ids.contains(&r.id))));
        // и то, что стоит во многих локациях темы (колокола Шестого дома звенят скриптом)
        let own = own || themed >= 2 && theme.is_some_and(|t| !t.camps.is_empty()) && r.tag == *b"ACTI" && { let n = wide.get(r.id.as_str()).copied().unwrap_or(0); n >= 2 && n * 4 >= themed };
        let common_script = common_script || own || kit.cave && (r.id.contains("bedroll") || r.id.starts_with("active_de_") && r.id.contains("_bed"));
        if r.script && !common_script || r.id.starts_with("gold_") || r.id.starts_with("key_") || r.id.contains("lilypad") || r.id.contains("kelp") { return None; }
        if kit.decor_skip.iter().any(|p| pat_match(p, &r.id)) && !(drowned && r.id.starts_with("active_bubbles")) { return None; }
        if themed >= 8 && cat != Cat::Light && wide.get(r.id.as_str()).copied().unwrap_or(0) < 2 { return None; }
        if rare > 0 && most.get(r.id.as_str()).copied().unwrap_or(0) < rare { return None; }
        // в городских стилях свет только от видимых светильников
        if cat == Cat::Light && kit.visible_lights && models.get(&r.id).is_none_or(|g| g.is_empty()) { return None; }
        // свет не бывает уникальным: его берём и редкий (в редких стилях частых светильников нет)
        if cat != Cat::Light && !own && !keep(&r.id) && freq.get(r.id.as_str()).copied().unwrap_or(0) < 5 && wide.get(r.id.as_str()).copied().unwrap_or(0) < 2 || r.id.contains("marker") || arch(r) { return None; }
        Some(cat)
    };
    // в коротком списке локаций камни, балки, растения и факелы свойственны теме, если есть хоть в одной
    let plain = |id: &str| cave_rock(id) || id.starts_with("flora_") || id.starts_with("in_cavern_beam") || id.starts_with("in_cave_plant") || id.contains("tikitorch");
    let mut out = Decor { typical: wide.iter().filter(|(id, n)| **n * 4 >= themed && (**n >= 2 || themed < 3 || themed < 8 && plain(id))).map(|(k, _)| k.to_string()).collect(), ..Default::default() };
    for (ci, c) in cells.iter().enumerate() {
        // в пещерах вода обычно только в части локации: не берутся лишь детали с водой, а не вся локация
        if !sel.get(ci).copied().unwrap_or(true) || !kit.cave && flooded(c) { continue; }
        let wet: Vec<V3> = if kit.cave && !drowned { c.iter().filter(|r| is_wet(&r.id)).map(|r| r.pos).collect() } else { vec![] };
        // габариты и связи «стоит на» / «часть того же предмета» между неархитектурными объектами
        let boxes: Vec<Option<(V3, V3)>> = c.iter().map(|r| if arch(r) { None } else { models.get(&r.id).map(|g| world_box(g, r.pos, r.rot, r.sc)) }).collect();
        let mut edges: Vec<Vec<usize>> = vec![vec![]; c.len()];
        for i in 0..c.len() {
            let Some((al, ah)) = boxes[i] else { continue };
            for j in 0..c.len() {
                if i == j { continue; }
                let Some((bl, bh)) = boxes[j] else { continue };
                let (vol_a, vol_b) = ((ah[0] - al[0]) * (ah[1] - al[1]) * (ah[2] - al[2]), (bh[0] - bl[0]) * (bh[1] - bl[1]) * (bh[2] - bl[2]));
                // j стоит на i (сверху или на полке внутри): центр j над i, низ j в высотах i, j меньше
                let (cx, cy) = ((bl[0] + bh[0]) / 2.0, (bl[1] + bh[1]) / 2.0);
                let on = ah[2] - al[2] >= 8.0 && vol_b < vol_a && cx >= al[0] && cx <= ah[0] && cy >= al[1] && cy <= ah[1] && bl[2] >= al[2] + 4.0 && bl[2] <= ah[2] + 6.0;
                // части одного предмета: одна основа ID, вплотную, на одной высоте
                let part = stem(&c[i].id) == stem(&c[j].id) && ah[2] - al[2] >= 16.0 && bh[2] - bl[2] >= 16.0
                    && (0..3).all(|k| al[k] <= bh[k] + 4.0 && bl[k] <= ah[k] + 4.0) && (al[2] - bl[2]).abs() < 8.0;
                // части настила держатся друг за друга, какими бы разными они ни были
                let part = part || deck(&c[i].id) && deck(&c[j].id) && (0..3).all(|k| al[k] <= bh[k] + 4.0 && bl[k] <= ah[k] + 4.0);
                // дверь — только со своей рамой
                let part = part || c[j].tag == *b"DOOR" && c[i].id.contains("cave_doorway") && (0..3).all(|k| al[k] <= bh[k] && bl[k] <= ah[k]);
                if on || part { edges[i].push(j); }
            }
        }
        let mut used = false;
        for p in c {
            let pid = if shapes.contains_key(&p.id) { p.id.clone() } else { match kit.share_id(&p.id) { Some(s) => s, None => continue } };
            let Some(shape) = shapes.get(&pid) else { continue };
            let qf = p.rot[2] / std::f32::consts::FRAC_PI_2;
            if (qf - qf.round()).abs() > 0.02 || p.rot[0].abs() > 0.02 || p.rot[1].abs() > 0.02 { continue; }
            let q = (qf.round() as i32).rem_euclid(4) as usize;
            let floor = shape.floor;
            if wet.iter().any(|w| { let l = rot_cw([w[0] - p.pos[0], w[1] - p.pos[1], 0.0], (4 - q) % 4); l[0] > shape.min[0] && l[0] < shape.max[0] && l[1] > shape.min[1] && l[1] < shape.max[1] && (w[2] - p.pos[2] - floor).abs() < 512.0 }) { continue; }
            // что берётся и что «отравлено» (не берётся, а значит не берётся и всё, что на нём)
            let mut take: Vec<Option<(Cat, V3)>> = vec![None; c.len()];
            let mut dead = vec![false; c.len()];
            for (k, r) in c.iter().enumerate() {
                if arch(r) { continue; }
                let d = [r.pos[0] - p.pos[0], r.pos[1] - p.pos[1], r.pos[2] - p.pos[2]];
                let l = rot_cw(d, (4 - q) % 4);
                let rock = kit.cave && cave_rock(&r.id);
                let inside = l[0] > shape.min[0] && l[0] < shape.max[0] && l[1] > shape.min[1] && l[1] < shape.max[1] && l[2] >= floor - if rock { 192.0 } else { 32.0 } && l[2] <= (if kit.cave { shape.top } else { floor }) + if rock { 1536.0 } else { 384.0 };
                let cat = skip(r);
                // проход не загораживать: у середины проёма-прохода ничего, кроме света
                let wide = kit.open.iter().find(|(ids, _)| ids.iter().any(|p| pat_match(p, &r.id))).map(|o| o.1 + 32.0);
                // камень у края проёма проходу не мешает; камень поперёк проёма его закрывает
                let gate = kit.cave && (r.id.contains("cave_doorway") || r.tag == *b"DOOR");
                let mouth = if gate { false } else if rock { boxes[k].is_none_or(|(a, b)| shape.mouths.iter().any(|m| { let w = rot_cw([m[0], m[1], 0.0], q); (0..2).all(|x| a[x] - 40.0 < p.pos[x] + w[x] && b[x] + 40.0 > p.pos[x] + w[x]) && a[2] < p.pos[2] + shape.top + 128.0 && b[2] > p.pos[2] + floor + 24.0 })) } else { cat.is_some_and(|c| c != Cat::Light || wide.is_some()) && shape.mouths.iter().any(|m| (l[0] - m[0]).hypot(l[1] - m[1]) < wide.unwrap_or(96.0)) };
                match cat { Some(cat) if inside && !mouth => take[k] = Some((cat, l)), _ => dead[k] = boxes[k].is_some() }
            }
            let mut stack: Vec<usize> = (0..c.len()).filter(|&k| dead[k]).collect();
            while let Some(k) = stack.pop() {
                for &j in &edges[k] { if !dead[j] && !(kit.cave && cave_rock(&c[j].id)) { dead[j] = true; stack.push(j); } }
                // части одного предмета связаны в обе стороны
                for j in 0..c.len() { if !dead[j] && edges[j].contains(&k) && (stem(&c[j].id) == stem(&c[k].id) || deck(&c[j].id) && deck(&c[k].id)) { dead[j] = true; stack.push(j); } }
            }
            let mut snap: Vec<DecorItem> = (0..c.len()).filter(|&k| !dead[k]).filter_map(|k| take[k].map(|(cat, l)| {
                let r = &c[k];
                DecorItem { id: r.id.clone(), cat, pos: l, rot: turn_rot(r.rot, -quarter_rad(q)), sc: r.sc, from: ci as u32 }
            })).collect();
            if std::env::var_os("MFRCS_SNAP_DBG").is_some() {
                for (k, r) in c.iter().enumerate() { if let Some(t) = &take[k] { eprintln!("СНЯТ {} {} {:?}", if dead[k] { "связь" } else { "взят" }, r.id, t.0); } else if boxes[k].is_some() && !arch(r) && skip(r).is_none() { eprintln!("СНЯТ отбор {} {pid}", r.id); } }
            }
            // огонь без очага в снимке (очаг был частью здания) остался бы висеть в комнате
            if !snap.iter().any(|i| fire_holder(&i.id)) { snap.retain(|i| !bare_fire(&i.id)); }
            // снимок проверяется на самой детали: что держалось только на чужом (соседняя деталь, помост не из
            // набора, неснятый предмет), то и в новой комнате повиснет
            if let Some(pg) = models.get(&p.id) {
                let tags: std::collections::HashMap<&str, [u8; 4]> = c.iter().map(|r| (r.id.as_str(), r.tag)).collect();
                let mut pl = vec![Place { id: p.id.clone(), pos: [0.0; 3], rot: [0.0; 3], sc: 1.0, kind: PlaceKind::Piece, dest: None, grp: 0 }];
                // то, что ставится вместе с деталью (потолок), тоже её часть
                for w in kit.with_of(&p.id) { if models.contains_key(&w) { pl.push(Place { id: w, pos: [0.0; 3], rot: [0.0; 3], sc: 1.0, kind: PlaceKind::Piece, dest: None, grp: 0 }); } }
                pl.extend(snap.iter().enumerate().map(|(k, i)| Place { id: format!("{k}|{}", i.id), pos: i.pos, rot: i.rot, sc: i.sc, kind: PlaceKind::Decor, dest: None, grp: 1 }));
                let piece = pg.clone();
                let geom = |id: &str| -> Option<Geom> { if id == p.id { return Some(piece.clone()) } models.get(id.split_once('|').map_or(id, |s| s.1)).cloned() };
                let hold = |id: &str| { let id = id.split_once('|').map_or(id, |s| s.1); super::intsettle::hold_of(id, tags.get(id).unwrap_or(b"MISC"), models.get(id)) };
                let st = super::intsettle::settle_kit(&mut pl, &geom, &hold, Some(&slim));
                if std::env::var_os("MFRCS_SNAP_DBG").is_some() {
                    for (w, l) in [("висит", &st.floating), ("врезан", &st.overlap), ("снаружи", &st.outside), ("стена", &st.in_wall), ("ковёр", &st.rugs)] { for i in l { eprintln!("СНЯТ {w} {}", i.split_once('|').map_or(i.as_str(), |s| s.1)); } }
                }
                let kept: Vec<(usize, V3)> = pl.iter().filter_map(|x| x.id.split_once('|').map(|s| (s.0.parse().unwrap_or(usize::MAX), x.pos))).collect();
                snap = kept.into_iter().filter_map(|(k, pos)| snap.get(k).map(|i| DecorItem { pos, ..i.clone() })).collect();
            }
            if !snap.is_empty() { out.by_piece.entry(pid).or_default().push(snap); used = true; }
        }
        if used { out.cells += 1; }
    }
    // одинаковые снимки (одна и та же комната в разных ячейках) не нужны дважды
    for v in out.by_piece.values_mut() {
        let mut seen = std::collections::HashSet::new();
        v.retain(|s| seen.insert(s.iter().map(|i| format!("{}{:.0}{:.0}{:.0}", i.id, i.pos[0], i.pos[1], i.pos[2])).collect::<String>()));
    }
    let mains: Vec<&String> = theme.iter().flat_map(|t| &t.camps).flat_map(|c| &c.0).collect();
    for (anchor, radius) in theme.filter(|_| kit.cave).map_or(&[][..], |t| t.camps.as_slice()) {
        let mut found: Vec<Vec<DecorItem>> = vec![];
        for (ci, c) in cells.iter().enumerate().filter(|(i, _)| sel.get(*i).copied().unwrap_or(true)) {
            for a in c.iter().filter(|r| anchor.iter().any(|p| pat_match(p, &r.id))) {
                let near = |r: &SeenRef| (r.pos[0] - a.pos[0]).hypot(r.pos[1] - a.pos[1]) < *radius && (-90.0..300.0).contains(&(r.pos[2] - a.pos[2]));
                let mut camp: Vec<DecorItem> = c.iter().filter(|r| near(r) && !arch(r) && r.tag != *b"DOOR").filter_map(|r| {
                    let cat = skip(r).filter(|c| *c != Cat::Creature)?;
                    if cave_rock(&r.id) || crystal(&r.id) || r.id.starts_with("flora_") || r.id.starts_with("rock_") || r.id.starts_with("sound_") { return None; }
                    // колокол без рамы, оставшейся за краем круга, не нужен: он принадлежит ближайшей главной вещи
                    if r.script && r.tag == *b"ACTI" {
                        let far = |m: &SeenRef| (0..3).map(|k| (m.pos[k] - r.pos[k]).powi(2)).sum::<f32>();
                        if c.iter().filter(|m| mains.iter().any(|p| pat_match(p, &m.id))).min_by(|x, y| far(x).total_cmp(&far(y))).is_some_and(|m| !near(m)) { return None; }
                    }
                    Some(DecorItem { id: r.id.clone(), cat, pos: [r.pos[0] - a.pos[0], r.pos[1] - a.pos[1], r.pos[2] - a.pos[2]], rot: r.rot, sc: r.sc, from: ci as u32 })
                }).collect();
                // главная вещь — первой
                camp.sort_by(|x, y| x.pos.iter().map(|v| v.abs()).sum::<f32>().total_cmp(&y.pos.iter().map(|v| v.abs()).sum::<f32>()));
                if camp.len() >= 5 && camp[0].pos == [0.0; 3] { found.push(camp); }
            }
        }
        let mut seen = std::collections::HashSet::new();
        found.retain(|s| seen.insert(s.iter().map(|i| format!("{}{:.0}{:.0}{:.0}", i.id, i.pos[0], i.pos[1], i.pos[2])).collect::<String>()));
        out.camps.push(found);
    }
    // что висит на косяках: в системе косяка, по каждому косяку игры отдельно
    for (hosts, items, _) in &kit.attach {
        for (ci, c) in cells.iter().enumerate() {
            if !sel.get(ci).copied().unwrap_or(true) || flooded(c) { continue; }
            for h in c.iter().filter(|r| hosts.iter().any(|p| pat_match(p, &r.id))) {
                let mut snap = vec![];
                for r in c.iter().filter(|r| items.iter().any(|p| pat_match(p, &r.id))) {
                    let d = [r.pos[0] - h.pos[0], r.pos[1] - h.pos[1], r.pos[2] - h.pos[2]];
                    if d[0].hypot(d[1]) > 192.0 || d[2].abs() > 256.0 { continue; }
                    let Some(cat) = cat_of(&r.tag) else { continue };
                    snap.push(DecorItem { id: r.id.clone(), cat, pos: rot_z(d, h.rot[2]), rot: turn_rot(r.rot, -h.rot[2]), sc: r.sc, from: ci as u32 });
                }
                if !snap.is_empty() { out.attached.entry(h.id.clone()).or_default().push(snap); }
            }
        }
    }
    out
}

/// `attach`: на поставленные детали (косяки) — то, что висело на них в игре (бра по сторонам двери)
pub fn attach_decor(places: &[Place], decor: &Decor, o: &DecorOpts, seed: u64, kit: &KitDef) -> Vec<Place> {
    let mut rng = Rng::new(seed ^ 0xA77A);
    let mut out = vec![];
    for (n, h) in places.iter().filter(|p| p.kind != PlaceKind::Decor).enumerate() {
        let Some((_, _, chance)) = kit.attach.iter().find(|(hs, _, _)| hs.iter().any(|p| pat_match(p, &h.id))) else { continue };
        let Some(pool) = decor.attached.get(&h.id).filter(|v| !v.is_empty()) else { continue };
        if !rng.chance(*chance) { continue; }
        for i in pool[rng.below(pool.len())].iter().filter(|i| o.allows(i.cat)) {
            let w = rot_z(i.pos, -h.rot[2]);
            out.push(Place { id: i.id.clone(), pos: [h.pos[0] + w[0], h.pos[1] + w[1], h.pos[2] + w[2]], rot: turn_rot(i.rot, h.rot[2]), sc: i.sc, kind: PlaceKind::Decor, dest: None, grp: 7_000_000 + n as u32 });
        }
    }
    out
}

/// переключатели обстановки
#[derive(Clone, Copy, Debug)]
pub struct DecorOpts { pub lights: bool, pub containers: bool, pub creatures: bool, pub clutter: bool, pub loot: bool, pub density: f32,
    /// сколько снимков на деталь (густота стиля)
    pub mult: usize,
    /// лавка: какой товар (номер в `Theme::goods`)
    pub goods: usize }

impl Default for DecorOpts { fn default() -> DecorOpts { DecorOpts { lights: true, containers: true, creatures: false, clutter: true, loot: false, density: 0.5, mult: 1, goods: 0 } } }

impl DecorOpts {
    pub fn allows(&self, c: Cat) -> bool { match c { Cat::Light => self.lights, Cat::Container => self.containers, Cat::Creature => self.creatures, Cat::Clutter => self.clutter, Cat::Loot => self.loot } }
}

/// обстановка по деталям: в клетку ставится один из снимков той же детали, повёрнутый вместе с ней
pub fn decorate(l: &Layout, tiles: &[Tile], pieces: &[Piece], kit: &KitDef, decor: &Decor, o: &DecorOpts, origin: V3, seed: u64) -> Vec<Place> {
    let spots: Vec<(String, V3, usize)> = tiles.iter().map(|t| (pieces[t.piece].id.clone(), cell_center(l, kit.step, origin, t.x, t.y), t.q)).collect();
    decorate_spots(&spots, decor, o, seed)
}

/// обстановка по поставленным деталям (ID, точка, поворот в четвертях)
pub fn decorate_spots(spots: &[(String, V3, usize)], decor: &Decor, o: &DecorOpts, seed: u64) -> Vec<Place> {
    decorate_spots_kit(spots, decor, o, seed, &KitDef::default())
}

/// вещь, снятая с алтаря в игре: в системе алтаря (поворот алтаря снят)
#[derive(Clone, Debug)]
struct TopItem { id: String, cat: Cat, pos: V3, rot: V3, host_rz: f32, sc: f32,
    /// в игре не лежит рядом с урной (тело на алтаре): только на пустой алтарь и одно
    lone: bool }

/// группа вещи, добавленной на алтарь (`on_top`): опора — снимок алтаря, но с его предметами она не должна
/// пересекаться (лук не в сундучке)
pub const TOP: u32 = 1 << 31;

/// повернуть точку плоскости на угол (рад) вокруг вертикали против часовой (угол Z записи — по часовой)
fn rot_z(v: V3, a: f32) -> V3 { let (s, c) = a.sin_cos(); [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]] }

/// что лежит на алтарях (`on_top`) в снимках игры: вещи по алтарю; частые спутники (урны) — отдельно, их не добавлять
fn top_pools(decor: &Decor, kit: &KitDef) -> Vec<(Vec<TopItem>, std::collections::HashSet<String>)> {
    kit.on_top.iter().map(|(hosts, _, _, rad)| {
        let mut items: Vec<TopItem> = vec![];
        let mut freq: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut nhost = 0usize;
        // вещи по алтарям: что лежало вместе (для «одиночек» — тела без урн)
        let mut together: Vec<Vec<String>> = vec![];
        for snaps in decor.by_piece.values() {
            for s in snaps {
                for h in s.iter().filter(|i| hosts.iter().any(|p| pat_match(p, &i.id))) {
                    nhost += 1;
                    let mut seen = std::collections::HashSet::new();
                    let first = items.len();
                    for i in s.iter() {
                        if std::ptr::eq(i, h) || hosts.iter().any(|p| pat_match(p, &i.id)) || i.id.starts_with("sound_") || i.id.starts_with("in_") { continue; }
                        if !matches!(i.cat, Cat::Loot | Cat::Clutter | Cat::Container | Cat::Light) { continue; }
                        let d = rot_z([i.pos[0] - h.pos[0], i.pos[1] - h.pos[1], i.pos[2] - h.pos[2]], h.rot[2]);
                        if d[0].abs() > *rad || d[1].abs() > *rad || d[2] < 16.0 || d[2] > 160.0 { continue; }
                        if seen.insert(i.id.clone()) { *freq.entry(i.id.clone()).or_default() += 1; }
                        items.push(TopItem { id: i.id.clone(), cat: i.cat, pos: d, rot: i.rot, host_rz: h.rot[2], sc: i.sc, lone: false });
                    }
                    together.push(items[first..].iter().map(|i| i.id.clone()).collect());
                }
            }
        }
        // спутник — то, что стоит на каждом третьем алтаре и чаще (урна с прахом): он и так приходит со снимком
        let comp: std::collections::HashSet<String> = freq.into_iter().filter(|(_, n)| *n * 3 >= nhost.max(1)).map(|(k, _)| k).collect();
        // одиночка: крупный контейнер, который ни разу не лежал вместе со спутником (тело — 8 из 1248 алтарей игры)
        let with_comp: std::collections::HashSet<String> = together.iter().filter(|t| t.iter().any(|x| comp.contains(x))).flatten().cloned().collect();
        for i in items.iter_mut() { i.lone = i.cat == Cat::Container && !with_comp.contains(&i.id); }
        items.retain(|i| !comp.contains(&i.id));
        (items, comp)
    }).collect()
}

/// обстановка точек деталей по снимкам игры и правилам стиля (`bare`, `spacing`, `on_top`, `ensure`)
pub fn decorate_spots_kit(spots: &[(String, V3, usize)], decor: &Decor, o: &DecorOpts, seed: u64, kit: &KitDef) -> Vec<Place> {
    let mut rng = Rng::new(seed ^ 0xDEC0);
    let mut out = vec![];
    let mut sound_at: Vec<V3> = vec![];
    // правила разрежения: где уже стоят предметы каждой группы
    let mut spaced: Vec<Vec<V3>> = vec![vec![]; kit.spacing.len()];
    let spacing_of = |id: &str, cat: Cat| kit.spacing.iter().position(|(ids, _)| ids.iter().any(|p| if p == "creatures" { cat == Cat::Creature } else { pat_match(p, id) }));
    // настоящая обстановка снимка (не свет, не существа, не звуки) из разрешённых настройками видов
    let real = |s: &Vec<DecorItem>| s.iter().any(|i| o.allows(i.cat) && !matches!(i.cat, Cat::Light | Cat::Creature) && !i.id.starts_with("sound_"));
    // запас для комнат, у которых в игре своих снимков нет или они пусты: снимки других комнат стиля
    let mut room_keys: Vec<&String> = decor.by_piece.keys().filter(|k| k.contains("room")).collect();
    room_keys.sort();
    let mut room_spare: Vec<&Vec<DecorItem>> = room_keys.iter().flat_map(|k| decor.by_piece[*k].iter()).filter(|s| real(s)).collect();
    if room_spare.is_empty() {
        // у комнат стиля нет ни одного снимка с обстановкой — тогда снимки любых деталей стиля
        let mut keys: Vec<&String> = decor.by_piece.keys().collect();
        keys.sort();
        room_spare = keys.iter().flat_map(|k| decor.by_piece[*k].iter()).filter(|s| real(s)).collect();
    }
    let no_pool: Vec<Vec<DecorItem>> = vec![];
    // пещера обставлена как одно место: снимки берутся с двух-трёх пещер игры, с остальных — только если у этих
    // для детали ничего нет
    let homes: Vec<u32> = if kit.cave {
        let mut n: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
        for (id, _, _) in spots { for s in decor.by_piece.get(id).into_iter().flatten() { if real(s) { *n.entry(s[0].from).or_default() += 1; } } }
        let mut v: Vec<(f32, u32)> = n.into_iter().map(|(k, w)| (rng.unit().powf(if k & BORROWED != 0 { 4.0 } else { 1.0 } / w as f32), k)).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.into_iter().take(3).map(|x| x.1).collect()
    } else { vec![] };
    let real_ids: std::collections::HashSet<&str> = decor.by_piece.values().flatten().flatten()
        .filter(|i| !matches!(i.cat, Cat::Light | Cat::Creature) && !i.id.starts_with("sound_")).map(|i| i.id.as_str()).collect();
    let mut used: std::collections::HashSet<(&str, usize)> = std::collections::HashSet::new();
    for (si, (id, c, q)) in spots.iter().enumerate() {
        // комната не бывает пустой (просьба Эла): даже без своих снимков она обставляется снимками других комнат
        let room = id.contains("room");
        let pool = decor.by_piece.get(id).unwrap_or(&no_pool);
        if pool.is_empty() && !(room && !room_spare.is_empty()) { continue; }
        let start = out.len();
        // середина зала: только разрешённая мелочь, существа и звуки — проход свободен
        let bare = kit.bare.iter().find(|(ps, _)| ps.iter().any(|p| pat_match(p, id))).map(|b| &b.1);
        // свет других снимков этой же детали: второй фонарь у того же места не нужен (у двери пещеры — по одному с
        // каждой стороны, а не по два)
        let mut lit_at: Vec<(u32, V3)> = vec![];
        for k in 0..o.mult.clamp(1, 4) {
        let sounds = &mut sound_at;
        // у каждого снимка своя группа: разные снимки одной детали не врезаются друг в друга
        let grp = (si * 4 + k) as u32 + 1;
        let put = |items: &[DecorItem], pick: fn(&DecorItem) -> bool, out: &mut Vec<Place>, lit_at: &mut Vec<(u32, V3)>, sounds: &mut Vec<V3>, spaced: &mut Vec<Vec<V3>>| {
            for i in items {
                if !o.allows(i.cat) || !pick(i) { continue; }
                if let Some(ok) = bare { if !(i.cat == Cat::Creature || i.id.starts_with("sound_") || ok.iter().any(|p| pat_match(p, &i.id))) { continue; } }
                let w = rot_cw(i.pos, *q);
                let at = [c[0] + w[0], c[1] + w[1], c[2] + w[2]];
                // звуки (стоны, шёпот) — не гуще, чем в ячейках игры: один на 768 ед.
                if i.id.starts_with("sound_") {
                    if sounds.iter().any(|p: &V3| (p[0] - at[0]).hypot(p[1] - at[1]) < 768.0) { continue; }
                    sounds.push(at);
                }
                if let Some(g) = spacing_of(&i.id, i.cat) {
                    let d = kit.spacing[g].1;
                    if spaced[g].iter().any(|p| (p[0] - at[0]).hypot(p[1] - at[1]) < d && (p[2] - at[2]).abs() < 256.0) { continue; }
                    spaced[g].push(at);
                }
                if i.cat == Cat::Light {
                    if lit_at.iter().any(|(g, p)| *g != grp && (p[0] - at[0]).hypot(p[1] - at[1]) < 192.0 && (p[2] - at[2]).abs() < 192.0) { continue; }
                    lit_at.push((grp, at));
                }
                out.push(Place { id: i.id.clone(), pos: at, rot: turn_rot(i.rot, quarter_rad(*q)), sc: i.sc, kind: PlaceKind::Decor, dest: None, grp });
            }
        };
        let mut lit = k > 0 || bare.is_some();
        if kit.cave {
            // одна деталь — один снимок целиком: так в игре. Порода есть всегда, прочее — по густоте
            if k > 0 || pool.is_empty() { continue; }
            // один и тот же лагерь дважды в пещере не встречается, пока есть другие снимки
            let fresh = |s: &&Vec<DecorItem>| !used.contains(&(id.as_str(), s.as_ptr() as usize));
            let mut own: Vec<&Vec<DecorItem>> = pool.iter().filter(|s| homes.contains(&s[0].from)).filter(fresh).collect();
            if own.is_empty() { own = pool.iter().filter(|s| s[0].from & BORROWED == 0).filter(fresh).collect(); }
            if own.is_empty() { own = pool.iter().filter(fresh).collect(); }
            let mut draw = || if own.is_empty() { &pool[rng.below(pool.len())] } else { own[rng.below(own.len())] };
            // из трёх снимков — самый обжитой: часть вещей проверка всё равно уберёт
            let lived = |s: &Vec<DecorItem>| s.iter().filter(|i| o.allows(i.cat) && !matches!(i.cat, Cat::Light | Cat::Creature) && !cave_rock(&i.id) && !i.id.starts_with("flora_") && !i.id.starts_with("sound_")).count() * 100 + s.len();
            let mut s = draw();
            for _ in 0..2 { let b = draw(); if lived(b) > lived(s) { s = b; } }
            let all: fn(&DecorItem) -> bool = |_| true;
            used.insert((id.as_str(), s.as_ptr() as usize));
            put(s, if rng.chance(0.4 + o.density) { all } else { |i| i.cat == Cat::Light || cave_rock(&i.id) }, &mut out, &mut lit_at, sounds, &mut spaced);
            // в игре тёмных мест немного: снимок без света дополняется светом другого
            if o.lights && !s.iter().any(|i| i.cat == Cat::Light) && rng.chance(0.6) {
                let lights: Vec<&Vec<DecorItem>> = pool.iter().filter(|s| s.iter().any(|i| i.cat == Cat::Light)).collect();
                if !lights.is_empty() { put(lights[rng.below(lights.len())], |i| i.cat == Cat::Light, &mut out, &mut lit_at, sounds, &mut spaced); }
            }
            continue;
        }
        if !pool.is_empty() && rng.chance(o.density) {
            let s = &pool[rng.below(pool.len())];
            put(s, |_| true, &mut out, &mut lit_at, sounds, &mut spaced);
            lit = lit || s.iter().any(|i| i.cat == Cat::Light);
        }
        // свет нужен чаще прочего: без него комнаты тёмные
        if o.lights && !lit && rng.chance(0.25 + o.density * 0.5) {
            let lights: Vec<&Vec<DecorItem>> = pool.iter().filter(|s| s.iter().any(|i| i.cat == Cat::Light)).collect();
            if !lights.is_empty() { put(lights[rng.below(lights.len())], |i| i.cat == Cat::Light, &mut out, &mut lit_at, sounds, &mut spaced); }
        }
        // последний проход: если комната осталась пустой — снимок с настоящей обстановкой, без учёта плотности
        if room && k + 1 == o.mult.clamp(1, 4) {
            let own: Vec<&Vec<DecorItem>> = pool.iter().filter(|s| real(s)).collect();
            let cand = if own.is_empty() { &room_spare } else { &own };
            // если пусто — до двух вещей: одну проверка расстановки может убрать (в стене, без опоры)
            let had = out[start..].iter().any(|p| real_ids.contains(p.id.as_str()));
            for _ in 0..6 {
                if had || cand.is_empty() || out[start..].iter().filter(|p| real_ids.contains(p.id.as_str())).count() >= 2 { break; }
                put(cand[rng.below(cand.len())], |_| true, &mut out, &mut lit_at, sounds, &mut spaced);
            }
        }
        }
    }
    // на свободных алтарях — вещи, как на алтарях в игре (на каждом втором примерно)
    if !kit.on_top.is_empty() && (o.loot || o.clutter) {
        let pools = top_pools(decor, kit);
        let mut add = vec![];
        for (r, (hosts, chance, max, rad)) in kit.on_top.iter().enumerate() {
            let (items, comp) = &pools[r];
            if items.is_empty() { continue; }
            for h in out.iter().filter(|p| hosts.iter().any(|x| pat_match(x, &p.id))) {
                let local = |p: &Place| rot_z([p.pos[0] - h.pos[0], p.pos[1] - h.pos[1], p.pos[2] - h.pos[2]], h.rot[2]);
                let near = |p: &&Place| p.grp == h.grp && !std::ptr::eq(*p, h) && { let d = local(p); d[0].abs() <= *rad && d[1].abs() <= *rad && d[2] >= 16.0 && d[2] <= 160.0 };
                // уже что-то лежит, кроме урны — не трогать
                if out.iter().filter(near).any(|p| !comp.contains(&p.id)) { continue; }
                if !rng.chance(*chance) { continue; }
                let taken: Vec<V3> = out.iter().filter(near).map(local).collect();
                let mut mine: Vec<(V3, bool, bool)> = vec![];
                let n = 1 + rng.below(*max);
                for _ in 0..n * 6 {
                    if mine.len() >= n || mine.iter().any(|m| m.1) { break; }
                    let it = &items[rng.below(items.len())];
                    if !o.allows(it.cat) { continue; }
                    // тело — только на пустой алтарь и без прочего
                    if it.lone && !(taken.is_empty() && mine.is_empty()) { continue; }
                    // не в урну и не друг в друга; сундучок шире прочих (в игре до соседа не меньше 33)
                    let box_ = it.cat == Cat::Container;
                    let d = |t: &V3| (t[0] - it.pos[0]).hypot(t[1] - it.pos[1]);
                    if taken.iter().any(|t| d(t) < if box_ { 36.0 } else { 22.0 }) || mine.iter().any(|m| d(&m.0) < if box_ || m.2 { 40.0 } else { 22.0 }) { continue; }
                    mine.push((it.pos, it.lone, box_));
                    let w = rot_z(it.pos, -h.rot[2]);
                    add.push(Place { id: it.id.clone(), pos: [h.pos[0] + w[0], h.pos[1] + w[1], h.pos[2] + w[2]], rot: turn_rot(it.rot, h.rot[2] - it.host_rz), sc: it.sc, kind: PlaceKind::Decor, dest: None, grp: h.grp | TOP });
                }
            }
        }
        out.extend(add);
    }
    // не меньше одного сундука на столько-то деталей: сундук из снимка той же детали в игре
    // `creatures` в ensure — любые существа снимков
    let crea_ids: std::collections::HashSet<&str> = decor.by_piece.values().flatten().flatten().filter(|i| i.cat == Cat::Creature).map(|i| i.id.as_str()).collect();
    for (ri, (ids, per)) in kit.ensure.iter().enumerate() {
        let crea = ids.iter().any(|p| p == "creatures");
        let is = |id: &str| ids.iter().any(|p| pat_match(p, id)) || crea && crea_ids.contains(id);
        let need = ((spots.len() as f32 / per).round() as usize).max(1);
        let mut have: Vec<V3> = out.iter().filter(|p| is(&p.id)).map(|p| p.pos).collect();
        if have.len() >= need { continue; }
        let mut order: Vec<usize> = (0..spots.len()).collect();
        for i in (1..order.len()).rev() { let j = rng.below(i + 1); order.swap(i, j); }
        for si in order {
            if have.len() >= need { break; }
            let (id, c, q) = &spots[si];
            if !crea && kit.bare.iter().any(|(ps, _)| ps.iter().any(|p| pat_match(p, id))) { continue; }
            let Some(pool) = decor.by_piece.get(id) else { continue };
            let cand: Vec<&DecorItem> = pool.iter().flatten().filter(|i| is(&i.id) && o.allows(i.cat)).collect();
            if cand.is_empty() { continue; }
            let i = cand[rng.below(cand.len())];
            let w = rot_cw(i.pos, *q);
            let at = [c[0] + w[0], c[1] + w[1], c[2] + w[2]];
            if have.iter().any(|p| (p[0] - at[0]).hypot(p[1] - at[1]) < 512.0) { continue; }
            have.push(at);
            out.push(Place { id: i.id.clone(), pos: at, rot: turn_rot(i.rot, quarter_rad(*q)), sc: i.sc, kind: PlaceKind::Decor, dest: None, grp: 9_000_000 + ri as u32 * 100_000 + si as u32 });
        }
    }
    out
}

/// полный план: раскладка и подбор деталей, при неудаче — следующие попытки с тем же зерном
pub fn generate(p: &Params, pieces: &[Piece]) -> Result<(Layout, Vec<Tile>), String> {
    let pats = patterns(pieces);
    let mut rng = Rng::new(p.seed);
    let mut last = String::from("shape");
    for _ in 0..60 {
        match make_layout(p, &pats, &mut rng) {
            Ok(l) => { if let Some(t) = tile(&l, pieces, &mut rng) { return Ok((l, t)); } last = "tile".into(); }
            Err(e) => last = e,
        }
    }
    Err(last)
}

// ---------------------------------------------------------------- проёмы на краях детали (свободная сборка)

/// проём на краю габарита детали: сторона (север, восток, юг, запад), середина проёма на плоскости края,
/// ширина и высота пола. Так стыкуются детали не на сетке: двемерские коридоры, пещеры, залы разного размера
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Socket { pub side: usize, pub pos: [f32; 2], pub width: f32, pub floor: f32 }

/// все горизонтальные поверхности над точкой (высоты по возрастанию)
fn surfaces_at(g: &Geom, x: f32, y: f32) -> Vec<f32> {
    let mut v = vec![];
    for t in g.tris.iter() {
        let (a, b, c) = (t[0], t[1], t[2]);
        if x < a[0].min(b[0]).min(c[0]) || x > a[0].max(b[0]).max(c[0]) || y < a[1].min(b[1]).min(c[1]) || y > a[1].max(b[1]).max(c[1]) { continue; }
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len < 1e-6 || n[2].abs() / len < 0.6 { continue; }
        let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if d.abs() < 1e-6 { continue; }
        let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d;
        let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d;
        let l3 = 1.0 - l1 - l2;
        if l1 < -1e-4 || l2 < -1e-4 || l3 < -1e-4 { continue; }
        v.push(l1 * a[2] + l2 * b[2] + l3 * c[2]);
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v
}

/// пол под точкой у края: самая нижняя поверхность, над которой есть место для прохода (потолок выше на 100+
/// или ничего); высота с запасом над ним свободна
pub fn walk_floor(g: &Geom, x: f32, y: f32) -> Option<f32> {
    let s = surfaces_at(g, x, y);
    let f = *s.first()?;
    // над полом до роста ничего нет (иначе это верх стены или ступени под низким сводом)
    if s.iter().any(|z| *z > f + 12.0 && *z < f + 110.0) { return None; }
    Some(f)
}

/// проёмы на четырёх краях габарита детали
pub fn sockets(g: &Geom) -> Vec<Socket> { sockets_in(g, 0.0) }

/// проёмы; если на краю стороны проёма нет, он ищется глубже, до `max_inset` (колонны и арки по краю залов
/// крепостей выступают за плоскость стыка)
pub fn sockets_in(g: &Geom, max_inset: f32) -> Vec<Socket> { sockets_by(g, max_inset, false) }

/// `steep` — крутая лестница: взгляд изнутри идёт вдоль ступеней, а не ровно (ровный упирается в них)
fn sockets_by(g: &Geom, max_inset: f32, steep: bool) -> Vec<Socket> {
    let mut out = vec![];
    if g.is_empty() { return out; }
    const STEP: f32 = 8.0;
    for side in 0..4 {
        let (dx, dy) = (DIRS[side].0 as f32, DIRS[side].1 as f32);
        // плоскость края и ось вдоль него
        let edge = match side { 0 => g.max[1], 1 => g.max[0], 2 => g.min[1], _ => g.min[0] };
        let (a0, a1) = if side % 2 == 0 { (g.min[0], g.max[0]) } else { (g.min[1], g.max[1]) };
        let depth = if side % 2 == 0 { g.max[1] - g.min[1] } else { g.max[0] - g.min[0] };
        let n = ((a1 - a0) / STEP).floor() as i32;
        // проём ищется на краю габарита, а если там его нет — чуть глубже: колонны и арки по краю (залы
        // крепостей) выступают за плоскость стыка. Снаружи от плоскости до края габарита проход свободен
        let before = out.len();
        let mut inset = 0.0f32;
        while out.len() == before && inset <= (depth * 0.3).min(max_inset) {
        let plane = edge - if side % 2 == 0 { dy } else { dx } * inset;
        let mut run: Vec<(f32, f32)> = vec![];
        let mut gap = 0;
        let flush = |run: &mut Vec<(f32, f32)>, out: &mut Vec<Socket>| {
            if run.len() as f32 * STEP >= 80.0 {
                let (t0, t1) = (run[0].0, run[run.len() - 1].0);
                let mut fl: Vec<f32> = run.iter().map(|r| r.1).collect();
                fl.sort_by(|a, b| a.total_cmp(b));
                let mid = (t0 + t1) / 2.0;
                let pos = if side % 2 == 0 { [mid, plane] } else { [plane, mid] };
                out.push(Socket { side, pos, width: t1 - t0 + STEP, floor: fl[fl.len() / 2] });
            }
            run.clear();
        };
        for i in 0..=n {
            let t = a0 + STEP * (i as f32 + 0.5);
            if t > a1 { break; }
            let at = |inset: f32| if side % 2 == 0 { (t, plane - dy * inset) } else { (plane - dx * inset, t) };
            let (x, y) = at(6.0);
            let ok = walk_floor(g, x, y).filter(|f| {
                let (ix, iy) = at(72.0);
                let (ox, oy) = at(-2.0 - inset);
                let z = f + EYE;
                let up = if steep { walk_floor(g, ix, iy).map_or(z, |f| f + EYE) } else { z };
                !g.tris.iter().any(|tr| segment_hits(tr, [ix, iy, up], [ox, oy, z]))
            });
            match ok {
                Some(f) => {
                    if let Some(l) = run.last() { if (l.1 - f).abs() > 40.0 { flush(&mut run, &mut out); } }
                    run.push((t, f)); gap = 0;
                }
                None => { gap += 1; if gap > 1 { flush(&mut run, &mut out); } }
            }
        }
        flush(&mut run, &mut out);
        inset += STEP;
        }
    }
    out
}

/// проём после поворота детали на четверти по часовой стрелке
pub fn rot_socket(s: &Socket, q: usize) -> Socket {
    let p = rot_cw([s.pos[0], s.pos[1], 0.0], q);
    Socket { side: (s.side + q) % 4, pos: [p[0], p[1]], ..*s }
}

#[cfg(test)]
mod tests {

    /// темы пещер: точные списки локаций, замены предметов, общие строки стилей
    #[test]
    fn cave_themes_follow_the_listed_cells() {
        let kits = parse_kits(DEFAULT_KITS);
        for key in ["moldcave", "mudcave", "lavacave", "bonecave", "pycave"] {
            let k = kits.iter().find(|k| k.key == key).unwrap();
            assert!(k.cave && k.themes.len() == 9 && !k.deck.is_empty() && !k.fill.is_empty());
            let th = |t: &str| k.themes.iter().find(|x| x.key == t).unwrap();
            assert!(th("sixth").lists("ilunibi, soul's rattle") && th("sixth").lists("abinabi") && !th("sixth").lists("abinabius"));
            assert!(th("eggmine").lists("gnisis, eggmine") && th("eggmine").lists("shulk egg mine, queen's lair") && !th("eggmine").lists("solstheim, legge"));
            assert!(th("bandit").lists("milk") && !th("bandit").lists("sud") && th("mage").lists("sud"));
            assert_eq!(th("diamond").swapped("rock_ebony_03").as_deref(), Some("rock_diamond_03"));
            assert_eq!(th("diamond").swapped("crate_01_ebony"), None);
            assert_eq!(th("diamond").swapped("barrel_01").as_deref(), Some("barrel_01"));
            // в шахтах россыпи грибов нет, в яичных — яйца
            assert!(k.scatter_of(1 + k.themes.iter().position(|t| t.key == "ebony").unwrap()).is_empty());
            let egg = 1 + k.themes.iter().position(|t| t.key == "eggmine").unwrap();
            for ore in ["ebony", "glass", "diamond", "adamant"] { let n = k.themes.iter().position(|t| t.key == ore).unwrap() + 1; assert!(k.veins_of(n)[0].ids.len() == 7 && k.rail_of(n).is_some_and(|r| r.ids.len() == 4) && k.chambers_of(n) > 0.0, "{ore}"); }
            assert!(k.veins_of(egg).is_empty() && k.rail_of(egg).is_none());
            assert!(k.scatter_of(egg).is_empty() && k.nests_of(egg)[0].ids == ["egg_kwama00"] && k.nests_of(egg)[0].count == (5, 6) && k.nests_of(egg)[0].keeper == "kwama queen");
            assert!(k.hang_of(egg)[0].0.len() == 7 && k.chambers_of(egg) > 0.0 && k.chambers_of(0) == 0.0);
            let mage = 1 + k.themes.iter().position(|t| t.key == "mage").unwrap();
            assert!(k.clusters_of(0).is_empty() && k.themes[mage - 1].camps.len() == 1);
            let sixth = 1 + k.themes.iter().position(|t| t.key == "sixth").unwrap();
            assert!(k.camps_of(sixth).len() == 2 && k.halls_of(sixth) > 1.0 && k.halls_of(mage) == 1.0);
            let grotto = 1 + k.themes.iter().position(|t| t.key == "grotto").unwrap();
            assert!(k.water_of(grotto) && !k.water_of(mage) && !k.water_of(0) && k.scatter_of(grotto).is_empty() && k.meadow_of(grotto).len() == 4 && k.meadow_of(mage).is_empty());
            assert!(th("grotto").lists("mudan grotto") && !th("grotto").lists("mudan") && th("grotto").swapped("ex_dwrv_ruin00").is_none() && th("grotto").swapped("door_dwrv_load00").is_none());
            let c = &k.clusters_of(mage)[0];
            assert_eq!((c.ids[0].as_str(), c.sc, c.light.as_str(), c.foot.len()), ("act_crystal_01_pulse", 0.5, "blue_256_pulse", 5));
            assert!(k.decor_skip.iter().any(|p| pat_match(p, "misc_uniq_egg_of_gold")));
        }
    }

    /// наборы существ гробниц: «любая» нежить — списки *_all (без них — без окончания), дома, кланы вампиров,
    /// даэдра без кланфиров
    /// правила гробниц: середина зала без мебели и света, редкий свет не гуще заданного, вещи на свободных
    /// алтарях (урна — спутник, её не добавлять), сундук на каждые N деталей
    #[test]
    fn tomb_rules_keep_hall_middle_free_and_fill_altars() {
        let kits = parse_kits("[t]\nname = t|t\npieces = mid, wall\nbare = mid | bone*\nspacing = brazier | 600\non_top = altar | 1 | 2 | 70\nensure = chest* | 4\n");
        let kit = &kits[0];
        let it = |id: &str, cat: Cat, pos: V3| DecorItem { id: id.into(), cat, pos, rot: [0.0; 3], sc: 1.0, from: 0 };
        let mut d = Decor::default();
        // середина зала: в снимке игры алтарь, жаровня и кость — остаётся только кость
        d.by_piece.insert("mid".into(), vec![vec![it("altar", Cat::Clutter, [0.0; 3]), it("brazier", Cat::Light, [50.0, 0.0, 0.0]), it("bone_a", Cat::Clutter, [-50.0, 0.0, 0.0])]]);
        // у стены: алтарь с урной; в другом снимке на алтаре ещё и золото
        d.by_piece.insert("wall".into(), vec![
            vec![it("altar", Cat::Clutter, [0.0; 3]), it("urn", Cat::Container, [10.0, 0.0, 60.0]), it("brazier", Cat::Light, [100.0, 0.0, 0.0])],
            vec![it("altar", Cat::Clutter, [0.0; 3]), it("urn", Cat::Container, [10.0, 0.0, 60.0])],
            vec![it("altar", Cat::Clutter, [0.0; 3]), it("urn", Cat::Container, [10.0, 0.0, 60.0]), it("gold", Cat::Loot, [-30.0, 10.0, 60.0]), it("chest_a", Cat::Container, [0.0, 100.0, 0.0])],
        ]);
        let o = DecorOpts { density: 1.0, loot: true, ..Default::default() };
        let mid = decorate_spots_kit(&[("mid".into(), [0.0; 3], 0)], &d, &o, 1, kit);
        assert!(mid.iter().all(|p| p.id == "bone_a"), "{mid:?}");
        let spots: Vec<(String, V3, usize)> = (0..8).map(|k| ("wall".to_string(), [k as f32 * 256.0, 0.0, 0.0], 0)).collect();
        let v = decorate_spots_kit(&spots, &d, &o, 3, kit);
        let br: Vec<f32> = v.iter().filter(|p| p.id == "brazier").map(|p| p.pos[0]).collect();
        assert!(br.windows(2).all(|w| (w[1] - w[0]).abs() >= 600.0) && !br.is_empty(), "{br:?}");
        // каждый алтарь без вещей получил 1–2 вещи (урну не добавляет)
        let alt: Vec<&Place> = v.iter().filter(|p| p.id == "altar").collect();
        for a in &alt {
            let on: Vec<&Place> = v.iter().filter(|p| p.grp & !TOP == a.grp && p.id != "altar" && (p.pos[0] - a.pos[0]).abs() < 70.0 && p.pos[2] > a.pos[2] + 16.0).collect();
            assert!(on.iter().any(|p| p.id == "gold") && on.iter().filter(|p| p.id == "urn").count() == 1, "{on:?}");
        }
        assert!(v.iter().filter(|p| p.id == "chest_a").count() >= 2);
    }

    #[test]
    fn tomb_creature_sets_pick_lists_by_name() {
        let kits = parse_kits(DEFAULT_KITS);
        let k = kits.iter().find(|k| k.key == "velothi_tomb").unwrap();
        let set = |key: &str| k.creature_sets.iter().find(|c| c.key == key).unwrap().clone();
        let all: Vec<String> = ["in_tomb_all_lev+0", "in_tomb_all_lev+0_all", "in_tomb_bone_lev+2_all", "in_tomb_all_lev+0_hlaalu", "in_tomb_skele_lev-2_redoran",
            "in_tomb_all_lev+0_redoran_venim", "in_tomb_all_lev+0_telvanni", "in_tomb_vampire_aundae", "in_tomb_vampire_quarra", "in_dae_all_lev+0", "in_dae_clanfear_lev+0", "in_dae_atronach_lev+2"]
            .iter().map(|s| s.to_string()).collect();
        assert_eq!(set("undead").ids(&all, None), vec!["in_tomb_all_lev+0_all", "in_tomb_bone_lev+2_all"]);
        let old: Vec<String> = all.iter().filter(|s| !s.ends_with("_all")).cloned().collect();
        assert_eq!(set("undead").ids(&old, None), vec!["in_tomb_all_lev+0"]);
        assert_eq!(set("hlaalu").ids(&all, None), vec!["in_tomb_all_lev+0_hlaalu"]);
        assert_eq!(set("redoran").ids(&all, None), vec!["in_tomb_skele_lev-2_redoran"]);
        assert_eq!(set("vampire").clans(&all), vec!["aundae", "quarra"]);
        assert_eq!(set("vampire").ids(&all, Some("quarra")), vec!["in_tomb_vampire_quarra"]);
        assert_eq!(set("daedra").ids(&all, None), vec!["in_dae_all_lev+0", "in_dae_atronach_lev+2"]);
    }

    use super::*;

    fn edge(bits: u16) -> Edge { Edge { open: bits, floor: 0 } }
    const P: u16 = 0b0001_1111_1111_1000;
    const R: u16 = 0xFFFF;

    /// условный набор: коридоры и комнаты всех видов
    fn toy() -> Vec<Piece> {
        let mk = |id: &str, s: [u16; 4]| Piece { id: id.into(), sig: [edge(s[0]), edge(s[1]), edge(s[2]), edge(s[3])], with: vec![], weight: 1.0, tall: 256.0, win: [false; 4] };
        vec![
            mk("hall", [P, 0, P, 0]), mk("corner", [P, P, 0, 0]), mk("t", [P, P, P, 0]), mk("x", [P, P, P, P]), mk("end", [P, 0, 0, 0]),
            mk("center", [R, R, R, R]), mk("side", [R, R, R, 0]), mk("rcorner", [0, R, R, 0]),
            mk("entry", [P, R, R, R]), mk("centry", [P, R, R, 0]),
        ]
    }

    #[test]
    fn edge_kinds_follow_the_opening_shape() {
        assert_eq!(edge(0).kind(), Req::Wall);
        assert_eq!(edge(P).kind(), Req::Pass);
        assert_eq!(edge(0b1111_1111_1111_1000).kind(), Req::Room);
        assert_eq!(edge(0b0000_0000_0000_0110).kind(), Req::Wall);
        assert!(edge(P).fits(&edge(0b0001_1111_1111_1100)));
        assert!(!edge(P).fits(&edge(R)));
    }

    #[test]
    fn rotations_match_the_object_matrix() {
        use crate::app::r3math::{obj_matrix, xform_point};
        let close = |a: V3, b: V3| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-2);
        let v = [10.0, 20.0, 30.0];
        for q in 0..4 { assert!(close(rot_cw(v, q), xform_point(&obj_matrix([0.0; 3], [0.0, 0.0, quarter_rad(q)], 1.0), v))); }
        for (rot, dz) in [([0.3, -0.2, 1.0], 1.2), ([0.0, 0.0, 0.5], -3.0), ([1.2, 0.4, -2.0], 4.712), ([0.0, 1.4, 0.3], 1.2)] {
            let turned = obj_matrix([0.0; 3], turn_rot(rot, dz), 1.0);
            let want = crate::app::r3math::mmul(&obj_matrix([0.0; 3], [0.0, 0.0, dz], 1.0), &obj_matrix([0.0; 3], rot, 1.0));
            for p in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] { assert!(close(xform_point(&turned, p), xform_point(&want, p)), "{rot:?} {dz}"); }
        }
    }

    #[test]
    fn kit_file_is_parsed() {
        let kits = parse_kits(DEFAULT_KITS);
        assert!(kits.len() >= 3);
        let imp = kits.iter().find(|k| k.key == "imperial").unwrap();
        assert!(imp.wants("in_impsmall_hall_01"));
        assert!(!imp.wants("in_c_plain_hall_small"));
        assert_eq!(imp.jamb, Some(("in_impsmall_doorjam_01".into(), 1)));
        assert_eq!(imp.door, Some(("in_impsmall_door_01".into(), [-4.0, 60.0, -32.0], 0)));
        let dae = kits.iter().find(|k| k.key == "daedric").unwrap();
        assert_eq!(dae.step, 512.0);
        assert_eq!(dae.with_of("in_dae_room_l_floor_01"), vec!["in_dae_room_l_roof_03".to_string()]);
        assert!(pat_match("a*b*c", "axxbyyc") && !pat_match("a*b*c", "axxbyy") && pat_match("*_01", "x_01"));
    }

    /// каждая раскладка связна, все стороны совпадают с подобранными деталями, соседние детали стыкуются
    pub(super) fn check(l: &Layout, tiles: &[Tile], pieces: &[Piece]) {
        let at: std::collections::HashMap<(i32, i32), &Tile> = tiles.iter().map(|t| ((t.x, t.y), t)).collect();
        assert_eq!(at.len(), l.used().count());
        for (x, y) in l.used() {
            let t = at[&(x, y)];
            let s = pieces[t.piece].rotated(t.q);
            assert_eq!(kinds(&s), l.at(x, y).link, "клетка {x},{y}");
            for d in 0..4 {
                let (nx, ny) = (x + DIRS[d].0, y + DIRS[d].1);
                if let Some(n) = at.get(&(nx, ny)) { assert!(s[d].fits(&pieces[n.piece].rotated(n.q)[(d + 2) % 4]), "стык {x},{y} {d}"); }
                else if l.at(x, y).link[d] != Req::Wall { assert_eq!(l.exit, Some((x, y, d)), "проход в пустоту {x},{y} {d}"); }
            }
        }
        let start = l.exit.map(|e| (e.0, e.1)).unwrap();
        let mut seen = std::collections::HashSet::from([start]);
        let mut q = vec![start];
        while let Some((x, y)) = q.pop() {
            for d in 0..4 {
                let n = (x + DIRS[d].0, y + DIRS[d].1);
                if l.at(x, y).link[d] != Req::Wall && l.inside(n.0, n.1) && seen.insert(n) { q.push(n); }
            }
        }
        assert_eq!(seen.len(), l.used().count(), "не все клетки достижимы");
    }

    #[test]
    fn dungeons_are_connected_and_every_seam_fits() {
        let pieces = toy();
        for seed in 0..200 {
            let p = Params { seed, w: 5 + (seed % 8) as i32, h: 5 + (seed % 5) as i32, rooms: 1 + seed as usize % 5, twist: (seed % 10) as f32 / 10.0, ..Default::default() };
            let (l, t) = generate(&p, &pieces).unwrap_or_else(|e| panic!("зерно {seed}: {e}"));
            check(&l, &t, &pieces);
            assert!(l.rooms.iter().all(|r| (0..4).all(|k| r[k] >= 0)));
        }
        // одно зерно — одна раскладка
        let p = Params { seed: 7, ..Default::default() };
        assert_eq!(generate(&p, &pieces).unwrap().1, generate(&p, &pieces).unwrap().1);
    }

    #[test]
    fn single_room_has_one_exit_with_a_door() {
        let pieces = toy();
        let kit = parse_kits(DEFAULT_KITS).into_iter().find(|k| k.key == "common").unwrap();
        for seed in 0..50 {
            let p = Params { mode: Mode::Room, w: 2 + seed as i32 % 4, h: 2 + seed as i32 % 3, seed, ..Default::default() };
            let (l, t) = generate(&p, &pieces).unwrap();
            check(&l, &t, &pieces);
            let places = build(&l, &t, &pieces, &kit, [0.0; 3], true);
            assert_eq!(places.iter().filter(|p| p.kind == PlaceKind::Door).count(), 1);
            assert_eq!(places.iter().filter(|p| p.kind == PlaceKind::Piece).count(), (p.w * p.h) as usize);
        }
    }

    #[test]
    fn missing_shapes_are_reported_instead_of_holes() {
        // без середины комнаты и без боковых деталей комнаты остаются 2×N
        let pieces: Vec<Piece> = toy().into_iter().filter(|p| p.id != "center" && p.id != "x").collect();
        for seed in 0..60 {
            let p = Params { seed, w: 9, h: 9, rooms: 3, loops: 0.3, ..Default::default() };
            if let Ok((l, t)) = generate(&p, &pieces) {
                check(&l, &t, &pieces);
                assert!(l.rooms.iter().all(|r| r[2] == 2 || r[3] == 2));
            }
        }
        let none: Vec<Piece> = toy().into_iter().filter(|p| p.id == "hall").collect();
        assert!(generate(&Params { mode: Mode::Room, ..Default::default() }, &none).is_err());
    }

    /// настоящие детали Morrowind.esm: подземелья всех стилей собираются без щелей и тупиков в стену;
    /// сшитая геометрия соседних деталей перемеряется заново, картинки сверху — в MFRCS_KIT_OUT
    #[test]
    #[ignore = "нужны Morrowind.esm и NIF (MFRCS_AUDIT_DATA — папка Data Files)"]
    fn real_kits_generate_clean_dungeons() {
        use std::collections::HashMap;
        let data = std::path::PathBuf::from(std::env::var("MFRCS_AUDIT_DATA").unwrap());
        let outdir = std::path::PathBuf::from(std::env::var("MFRCS_KIT_OUT").unwrap());
        let mw = mfrcs::core::PluginFile::open(data.join("Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap();
        let mut mesh_of: HashMap<String, String> = HashMap::new();
        for i in 0..mw.recs.len() {
            if mw.recs[i].tag != *b"STAT" { continue; }
            let Ok(v) = mw.record_json(i) else { continue };
            if let (Some(id), Some(m)) = (v["id"].as_str(), v["mesh"].as_str()) { mesh_of.insert(id.to_lowercase(), m.to_lowercase()); }
        }
        let geom = |id: &str| -> Option<Geom> {
            let path = data.join("Meshes").join(mesh_of.get(id)?.replace('\\', "/"));
            Some(Geom::from_parts(&crate::app::nifview::extract(&std::fs::read(path).ok()?, false).ok()?))
        };
        let mut report = String::new();
        // все интерьеры Morrowind.esm как списки объектов
        let mut tag_of: HashMap<String, [u8; 4]> = HashMap::new();
        for r in &mw.recs { if !r.id.is_empty() { tag_of.entry(r.id.to_lowercase()).or_insert(r.tag); } }
        let scripted: std::collections::HashSet<String> = (0..mw.recs.len()).filter(|&i| mw.recs[i].tag != *b"CELL" && !mw.recs[i].id.is_empty()).filter(|&i| mw.record_json(i).is_ok_and(|v| v["script"].as_str().is_some_and(|s| !s.is_empty()))).map(|i| mw.recs[i].id.to_lowercase()).collect();
        let masters = crate::app::render::masters_of(&mw);
        let mut cells: Vec<Vec<SeenRef>> = vec![];
        for r in 0..mw.recs.len() {
            if mw.recs[r].tag != *b"CELL" || !mw.recs[r].extra.is_empty() { continue; }
            let mut refs = vec![]; let mut ix = HashMap::new(); let mut info = Default::default();
            crate::app::render::parse_cell(&mw, 0, r, &masters, "morrowind.esm", &mut refs, &mut ix, &mut info);
            cells.push(refs.iter().filter(|e| !e.deleted).filter_map(|e| { let id = e.id.to_lowercase(); Some(SeenRef { tag: *tag_of.get(&id)?, script: scripted.contains(&id), id, pos: e.pos, rot: e.rot, sc: e.scale, to: None }) }).collect());
        }
        let only = std::env::var("MFRCS_KIT").unwrap_or_default();
        for kit in parse_kits(DEFAULT_KITS).into_iter().filter(|k| !k.free && (only.is_empty() || k.key == only)) {
            let mut ids: Vec<&String> = mesh_of.keys().filter(|k| kit.wants(k)).collect();
            ids.sort();
            let geoms: Vec<(String, Geom)> = ids.iter().filter_map(|id| Some(((*id).clone(), geom(id)?))).collect();
            let pieces = make_pieces(&kit, &geoms);
            let st = grid_stairs(&kit, &geoms);
            report += &format!("[{}] лестницы: {:?}\n", kit.key, st.iter().map(|s| (s.id.clone(), s.high.floor, s.low.floor)).collect::<Vec<_>>());
            report += &format!("[{}] деталей {}: {}\n", kit.key, pieces.len(), pieces.iter().map(|p| format!("{}:{}", p.id, kinds(&p.sig).iter().map(|k| (*k as u8).to_string()).collect::<String>())).collect::<Vec<_>>().join(" "));
            let decor = learn_decor(&kit, &grid_shapes(&kit, &pieces), &cells, &vec![true; cells.len()], &std::collections::HashMap::new(), None);
            report += &format!("  обстановка: ячеек {}, снимков {}: {}\n", decor.cells, decor.snapshots(), decor.by_piece.iter().map(|(k, v)| format!("{k}={}", v.len())).collect::<Vec<_>>().join(" "));
            let gmap: HashMap<String, Geom> = geoms.into_iter().chain(pieces.iter().flat_map(|p| p.with.iter()).filter_map(|w| Some((w.clone(), geom(w)?)))).collect();
            let (mut ok, mut fail, mut seams) = (0, 0, 0);
            for seed in 0..12u64 {
                let rooms_ok = pieces.iter().any(|p| p.sig.iter().filter(|e| e.kind() == Req::Room).count() >= 2);
                let mode = if seed % 4 == 3 && rooms_ok { Mode::Room } else { Mode::Dungeon };
                let p = Params { mode, seed, w: if mode == Mode::Room { 3 + seed as i32 % 3 } else { 8 }, h: if mode == Mode::Room { 3 } else { 8 }, rooms: 3, ..Default::default() };
                let (l, t) = match generate(&p, &pieces) { Ok(v) => v, Err(e) => { fail += 1; report += &format!("  зерно {seed}: {e}\n"); continue } };
                check(&l, &t, &pieces);
                let mut places = build(&l, &t, &pieces, &kit, [0.0; 3], true);
                let dec = decorate(&l, &t, &pieces, &kit, &decor, &DecorOpts { creatures: true, ..Default::default() }, [0.0; 3], seed);
                if seed == 0 {
                    let mut by: std::collections::BTreeMap<String, usize> = Default::default();
                    for d in &dec { *by.entry(d.id.clone()).or_default() += 1; }
                    report += &format!("  зерно 0: обстановки {} — {:?}\n", dec.len(), by);
                }
                places.extend(dec);
                assert!(places.iter().all(|p| p.kind != PlaceKind::Jamb || mesh_of.contains_key(&p.id)), "нет рамы");
                // геометрия по клеткам
                let mut cellg: HashMap<(i32, i32), Geom> = HashMap::new();
                for t in &t {
                    let c = cell_center(&l, kit.step, [0.0; 3], t.x, t.y);
                    let e = cellg.entry((t.x, t.y)).or_default();
                    e.merge(&gmap[&pieces[t.piece].id].placed(c, [0.0, 0.0, quarter_rad(t.q)]));
                    for w in &pieces[t.piece].with { if let Some(g) = gmap.get(w) { e.merge(&g.placed(c, [0.0, 0.0, quarter_rad(t.q)])); } }
                }
                let mut sig_at: HashMap<(i32, i32), Sig> = HashMap::new();
                for t in &t {
                    let own = &cellg[&(t.x, t.y)];
                    let own_piece = gmap[&pieces[t.piece].id].placed(cell_center(&l, kit.step, [0.0; 3], t.x, t.y), [0.0; 3]);
                    let (lo, hi) = (own_piece.min[2] - 1.0, own_piece.min[2] + (own_piece.max[2] - own_piece.min[2]) * 0.35);
                    let mut g = own.clone();
                    for d in 0..4 { if let Some(n) = cellg.get(&(t.x + DIRS[d].0, t.y + DIRS[d].1)) { g.merge(n); } }
                    let c = cell_center(&l, kit.step, [0.0; 3], t.x, t.y);
                    let mut s = probe(&g, [c[0], c[1]], kit.step, lo, hi);
                    let reference = s.iter().filter(|e| e.kind() != Req::Wall).map(|e| e.floor).min().unwrap_or(0);
                    for e in s.iter_mut() { if e.kind() != Req::Wall && e.floor > reference + 40 { *e = Edge::default(); } }
                    assert_eq!(kinds(&s), l.at(t.x, t.y).link, "{} зерно {seed}: клетка {},{} {} после сшивки", kit.key, t.x, t.y, pieces[t.piece].id);
                    sig_at.insert((t.x, t.y), s);
                }
                for (&(x, y), s) in &sig_at {
                    for d in 0..2 {
                        if let Some(n) = sig_at.get(&(x + DIRS[d].0, y + DIRS[d].1)) {
                            assert!(s[d].fits(&n[(d + 2) % 4]), "{} зерно {seed}: стык {x},{y} {d}", kit.key);
                            if s[d].kind() != Req::Wall { seams += 1; }
                        }
                    }
                }
                ok += 1;
                if seed < 4 || mode == Mode::Room { draw(&outdir.join(format!("{}_{seed}.ppm", kit.key)), &l, &kit, &cellg, &places); }
            }
            report += &format!("  удачных раскладок {ok}, неудач {fail}, проходных стыков {seams}\n");
            assert!(ok >= 10, "{}: {report}", kit.key);
        }
        std::fs::write(outdir.join("report.txt"), report).unwrap();
    }

    /// картинка сверху: пол светлый (темнее — ниже), стены тёмные, рамы синие, двери красные
    fn draw(path: &std::path::Path, l: &Layout, kit: &KitDef, cellg: &std::collections::HashMap<(i32, i32), Geom>, places: &[Place]) {
        let px = 8.0f32;
        let (w, h) = (((l.w as f32 + 1.0) * kit.step / px) as usize, ((l.h as f32 + 1.0) * kit.step / px) as usize);
        let (x0, y0) = (-(l.w as f32 + 1.0) * kit.step / 2.0, -(l.h as f32 + 1.0) * kit.step / 2.0);
        let mut img = vec![[30u8, 30, 40]; w * h];
        let mut zb = vec![f32::MIN; w * h];
        let floor = cellg.values().map(|g| g.min[2]).fold(f32::MAX, f32::min);
        for g in cellg.values() {
            for t in g.tris.iter() {
                if t.iter().any(|v| v[2] > floor + 200.0) { continue; }
                let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
                let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
                let flat = n[2].abs() / len > 0.7;
                let p: Vec<(f32, f32, f32)> = t.iter().map(|q| ((q[0] - x0) / px, (h as f32) - (q[1] - y0) / px, q[2])).collect();
                let (minx, maxx) = (p.iter().map(|q| q.0).fold(f32::MAX, f32::min).floor().max(0.0) as usize, p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil().min(w as f32 - 1.0) as usize);
                let (miny, maxy) = (p.iter().map(|q| q.1).fold(f32::MAX, f32::min).floor().max(0.0) as usize, p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil().min(h as f32 - 1.0) as usize);
                let d = (p[1].1 - p[2].1) * (p[0].0 - p[2].0) + (p[2].0 - p[1].0) * (p[0].1 - p[2].1);
                for yy in miny..=maxy {
                    for xx in minx..=maxx {
                        let (fx, fy) = (xx as f32 + 0.5, yy as f32 + 0.5);
                        let z;
                        if d.abs() < 1e-6 {
                            // вертикальная стена сверху — отрезок: закрашиваем, если пиксель рядом
                            let near = (0..3).any(|k| { let (a, b) = (p[k], p[(k + 1) % 3]); let (dx, dy) = (b.0 - a.0, b.1 - a.1); let l2 = dx * dx + dy * dy; if l2 < 1e-6 { return false; } let s = (((fx - a.0) * dx + (fy - a.1) * dy) / l2).clamp(0.0, 1.0); let (cx, cy) = (a.0 + s * dx - fx, a.1 + s * dy - fy); cx * cx + cy * cy < 0.5 });
                            if !near { continue; }
                            z = p.iter().map(|q| q.2).fold(f32::MIN, f32::max);
                        } else {
                            let l1 = ((p[1].1 - p[2].1) * (fx - p[2].0) + (p[2].0 - p[1].0) * (fy - p[2].1)) / d;
                            let l2 = ((p[2].1 - p[0].1) * (fx - p[2].0) + (p[0].0 - p[2].0) * (fy - p[2].1)) / d;
                            let l3 = 1.0 - l1 - l2;
                            if l1 < -0.01 || l2 < -0.01 || l3 < -0.01 { continue; }
                            z = l1 * p[0].2 + l2 * p[1].2 + l3 * p[2].2;
                        }
                        let i = yy * w + xx;
                        if z <= zb[i] { continue; }
                        zb[i] = z;
                        img[i] = if flat && z < floor + 60.0 { let k = (200.0 - (floor + 60.0 - z)).clamp(80.0, 220.0) as u8; [k, k, k.saturating_sub(20)] } else { [90, 70, 50] };
                    }
                }
            }
        }
        for p in places {
            let col = match p.kind { PlaceKind::Jamb => [40, 80, 255], PlaceKind::Door => [255, 40, 40], PlaceKind::Decor => if p.id.starts_with("light") { [255, 230, 0] } else { [0, 200, 90] }, _ => continue };
            let (cx, cy) = (((p.pos[0] - x0) / px) as i32, h as i32 - ((p.pos[1] - y0) / px) as i32);
            let r = if p.kind == PlaceKind::Decor { 1 } else { 3 };
            for dy in -r..=r { for dx in -r..=r { let (x, y) = (cx + dx, cy + dy); if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h { img[y as usize * w + x as usize] = col; } } }
        }
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for c in img { out.extend_from_slice(&c); }
        std::fs::write(path, out).unwrap();
    }
    #[test]
    #[ignore]
    fn diag_pieces() {
        let data = std::path::PathBuf::from(std::env::var("MFRCS_AUDIT_DATA").unwrap());
        let pre: Vec<String> = std::env::var("MFRCS_DIAG").unwrap().split(',').map(|s| s.to_string()).collect();
        let step: f32 = std::env::var("MFRCS_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(256.0);
        let mw = mfrcs::core::PluginFile::open(data.join("Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap();
        let mut v = vec![];
        for i in 0..mw.recs.len() {
            if mw.recs[i].tag != *b"STAT" { continue; }
            let Ok(j) = mw.record_json(i) else { continue };
            let (Some(id), Some(m)) = (j["id"].as_str(), j["mesh"].as_str()) else { continue };
            let id = id.to_lowercase();
            if !pre.iter().any(|p| pat_match(p, &id)) { continue; }
            let path = data.join("Meshes").join(m.replace('\\', "/"));
            let Ok(b) = std::fs::read(&path) else { println!("{id}: нет {m}"); continue };
            let Ok(parts) = crate::app::nifview::extract(&b, false) else { println!("{id}: не разобран"); continue };
            v.push((id, Geom::from_parts(&parts)));
        }
        v.sort_by(|a, b| a.0.cmp(&b.0));
        for (id, g) in &v {
            let c = [(g.min[0] + g.max[0]) / 2.0, (g.min[1] + g.max[1]) / 2.0];
            let (lo, hi) = (g.min[2] - 1.0, g.min[2] + (g.max[2] - g.min[2]) * 0.35);
            let s = probe(g, c, step, lo, hi);
            let a = analyze(g, step).map(|(s, w)| format!("{:?}{}", kinds(&s), if w.iter().any(|&x| x) { " окно" } else { "" })).unwrap_or("-".into());
            let so = sockets(g).iter().map(|k| format!("{}@({:.0},{:.0})w{:.0}f{:.0}", ["N", "E", "S", "W"][k.side], k.pos[0], k.pos[1], k.width, k.floor)).collect::<Vec<_>>().join(" ");
            println!("{id}: [{so}]");
            println!("    x {:.0}..{:.0} y {:.0}..{:.0} z {:.0}..{:.0} | c {:.0},{:.0}: {} | {a}", g.min[0], g.max[0], g.min[1], g.max[1], g.min[2], g.max[2], c[0], c[1],
                s.iter().map(|e| format!("{:016b}@{}", e.open, e.floor)).collect::<Vec<_>>().join(" "));
        }
    }

}
