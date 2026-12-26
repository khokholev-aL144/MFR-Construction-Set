//! Окно «Файл → Функции → Генератор интерьера»: комната или подземелье из деталей стиля в открытой интерьерной ячейке.
//! Раскладка и подбор деталей — interior.rs (стили на сетке) и intfree.rs (свободная сборка по проёмам); здесь
//! детали читаются из загруженных плагинов, обстановка снимается с их интерьеров, а результат ставится в активный
//! плагин одним шагом отмены
use super::interior::*;
use super::intfree::*;
use super::intshell::{learn_shells, to_tiles, ShellPlan};
use super::inthouse::{furnish_house, learn_house, HouseBook, Stock, BAR_DOOR};
#[allow(unused_imports)]
use super::intsettle::{settle, settle_kit, Hold};
use super::r3edit::{CellKey, EOp};
use super::r3math::V3;
use super::rescleanup::tr;
use super::ui::*;
use super::i18n::tl;
use eframe::egui::{self, Color32, Sense, Stroke, Ui};
use serde_json::{json, Value};

/// детали и обстановка стиля, разобранные для текущего набора файлов
#[derive(Clone)]
pub struct KitData {
    pub key: String,
    pub gen: u64,
    /// стиль на сетке: детали и лестницы
    pub pieces: Vec<Piece>,
    pub stairs: Vec<GStair>,
    /// свободная сборка
    pub free: Vec<FreePiece>,
    /// стыки свободной сборки, снятые с ячеек игры
    pub joints: Joints,
    /// обстановка: [0] — из всех ячеек, [1 + k] — по теме k стиля
    pub decor: Vec<Decor>,
    /// темы-дома: места обстановки, снятые с домов игры (по темам, как `decor` без нулевой)
    pub books: Vec<HouseBook>,
    /// геометрия деталей и предметов обстановки (для проверки опор) и типы записей предметов
    pub models: std::collections::HashMap<String, Geom>,
    pub tags: std::collections::HashMap<String, [u8; 4]>,
    pub missing: Vec<String>,
}

impl KitData {
    /// есть ли детали для комнат (иначе — только коридоры)
    pub fn has_rooms(&self) -> bool { self.pieces.iter().any(|p| p.sig.iter().filter(|e| e.kind() == Req::Room).count() >= 2) }
    /// сколько уровней можно соединить: нужны лестницы, или дверь (на сетке — с рамой)
    pub fn max_levels(&self, kit: &KitDef) -> usize {
        if kit.one_level { return 1; }
        let ok = if kit.free { self.free.iter().any(|p| p.is_stair()) || kit.door.is_some() } else { !self.stairs.is_empty() || kit.door.is_some() && kit.jamb.is_some() };
        if ok { 10 } else { 1 }
    }
    pub fn count(&self) -> usize { self.pieces.len() + self.free.len() }
    /// обстановка выбранной темы (0 — любая)
    pub fn decor_of(&self, theme: usize) -> &Decor { self.decor.get(theme).filter(|d| d.snapshots() > 0).or(self.decor.first()).unwrap_or(&EMPTY_DECOR) }
    /// сколько снято с игры для темы: снимков, а у дома — мест обстановки
    pub fn snaps(&self, theme: usize) -> usize { theme.checked_sub(1).and_then(|t| self.books.get(t)).map(|b| b.native).filter(|n| *n > 0).unwrap_or_else(|| self.decor.get(theme).map_or(0, |d| d.snapshots())) }
    /// как держится предмет: свет, существа, крупное опускается на пол, статика может висеть, мелочь стоит
    /// темы для выбора: те, для которых в файлах есть обстановка; 0 («любая») — только у стиля без тем
    pub fn themes_of(&self, kit: &KitDef) -> Vec<usize> {
        let v: Vec<usize> = (1..=kit.themes.len()).filter(|&t| self.snaps(t) > 0).collect();
        if v.is_empty() { vec![0] } else { v }
    }

    pub fn hold(&self, id: &str) -> Hold {
        let tag = self.tags.get(id).copied().unwrap_or(*b"MISC");
        super::intsettle::hold_of(id, &tag, self.models.get(id))
    }
    /// заметная вещь: не свет, не существо, не звук, не лиана и не камень пещеры
    pub fn real(&self, id: &str) -> bool {
        self.tags.get(id).and_then(cat_of).is_some_and(|c| !matches!(c, Cat::Light | Cat::Creature)) && counts_as_real(id)
    }
}

/// разбор стиля по шагам (окно показывает полосу прогресса)
#[derive(Default)]
pub struct KitJob {
    pub kit: KitDef,
    pub gen: u64,
    stage: u8,
    ids: Vec<String>,
    next: usize,
    geoms: Vec<(String, Geom)>,
    missing: Vec<String>,
    pieces: Vec<Piece>,
    stairs: Vec<GStair>,
    free: Vec<FreePiece>,
    shapes: std::collections::HashMap<String, Shape>,
    cells: Vec<Vec<SeenRef>>,
    base: Vec<bool>,
    themed: Vec<Vec<bool>>,
    /// ячейки из списков `theme_cells`
    listed: Vec<Vec<bool>>,
    /// чем торгуют в ячейке (по темам)
    goods: Vec<Vec<Option<usize>>>,
    /// ячейки другого стиля, взятые только ради товара
    aside: Vec<bool>,
    joints: Joints,
    models: std::collections::HashMap<String, Geom>,
    tags: std::collections::HashMap<String, [u8; 4]>,
    decor: Vec<Decor>,
    books: Vec<HouseBook>,
    t0: Option<std::time::Instant>,
}

impl KitJob {
    pub fn new(kit: KitDef) -> KitJob { KitJob { kit, t0: Some(std::time::Instant::now()), ..Default::default() } }
    /// доля сделанного (0..1) и что делается сейчас
    pub fn progress(&self) -> (f32, &'static str) {
        let sub = if self.ids.is_empty() { 0.0 } else { self.next as f32 / self.ids.len() as f32 };
        let themes = self.kit.themes.len() as f32 + 1.0;
        // доли шагов примерно по времени: модели обстановки и проверка заглушек — самые долгие
        let (a, b, what) = match self.stage {
            0 | 1 => (0.0, 0.15, tr("модели деталей", "piece models")),
            2 | 3 => (0.15, 0.25, tr("интерьеры игры", "game interiors")),
            4 => (0.25, 0.35, tr("стыки деталей", "piece joints")),
            5 | 6 => (0.35, 0.45, tr("проверка стыков", "checking joints")),
            7 => (0.45, 0.75, tr("модели обстановки", "furnishing models")),
            8 => (0.75, 0.85, tr("заглушки проёмов", "opening plugs")),
            _ => (0.85, 1.0, tr("обстановка", "furnishing")),
        };
        let f = match self.stage { 1 | 7 => sub, s if s >= 9 => self.decor.len() as f32 / themes, _ => 0.0 };
        (a + (b - a) * f, what)
    }
}

/// число с кнопками − и + по краям (и ручным вводом)
fn spin<T: egui::emath::Numeric>(ui: &mut Ui, v: &mut T, r: std::ops::RangeInclusive<T>, step: f64) {
    let (lo, hi) = (r.start().to_f64(), r.end().to_f64());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if ui.small_button("−").clicked() { *v = T::from_f64((v.to_f64() - step).clamp(lo, hi)); }
        ui.add(egui::DragValue::new(v).range(r)).on_hover_cursor(egui::CursorIcon::Text);
        if ui.small_button("+").clicked() { *v = T::from_f64((v.to_f64() + step).clamp(lo, hi)); }
    });
}

/// ползунок с кнопками − и + (шаг — десятая часть) и значением в процентах
fn slider_pm(ui: &mut Ui, v: &mut f32, r: std::ops::RangeInclusive<f32>) {
    let (lo, hi) = (*r.start(), *r.end());
    let step = (hi - lo) / 10.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if ui.small_button("−").clicked() { *v = ((*v - step) / step).round() * step; *v = v.clamp(lo, hi); }
        ui.add(egui::Slider::new(v, r).show_value(false));
        if ui.small_button("+").clicked() { *v = ((*v + step) / step).round() * step; *v = v.clamp(lo, hi); }
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.weak(format!("{:.0}%", (*v - lo) / (hi - lo).max(1e-6) * 100.0));
    });
}

/// план для схемы и постановки
pub enum Plan { Grid(GridPlan), Free(FreePlan), Shell(ShellPlan) }

/// пустая обстановка (для стилей без снимков)
static EMPTY_DECOR: std::sync::LazyLock<Decor> = std::sync::LazyLock::new(Decor::default);

/// разобранные интерьеры для обстановки: (поколение данных, [(текст для отбора, объекты)])
pub type CellIndex = Option<(u64, Vec<(String, Vec<SeenRef>)>)>;

pub struct GenWin {
    /// предложенный размер (пока пользователь его не менял)
    count0: usize,
    pub kits: Vec<KitDef>,
    /// откуда наборы: файл рядом с EXE или встроенные
    pub kits_from: String,
    pub kit: usize,
    pub p: Params,
    pub room_w: i32,
    pub room_h: i32,
    pub doors: bool,
    pub decor: DecorOpts,
    pub at_camera: bool,
    pub data: Option<KitData>,
    plan: Option<(String, Result<Plan, String>)>,
    /// какой уровень показан на схеме
    pub view_level: usize,
    /// сколько записей деталей есть у каждого стиля в загруженных файлах (для списка стилей)
    avail: Option<(u64, Vec<usize>)>,
    pub notice: String,
    /// тема обстановки: 0 — любая, k — тема k-1 стиля
    pub theme: usize,
    /// выбрана тема-дом
    pub home: bool,
    /// тема-лавка (меняет умолчание для предметов)
    pub shop: bool,
    /// залить ячейку водой (темы с водой)
    pub water: bool,
    /// модели по ID для текущего набора файлов (номер набора и кэш)
    models: (u64, std::collections::HashMap<String, Option<Geom>>),
    /// разобранные стили: при переключении обратно разбор не повторяется
    done: std::collections::HashMap<String, KitData>,
    /// интерьеры загруженных .esm, разобранные один раз на все стили: текст для отбора (имя и ID объектов) и объекты
    pub cells: CellIndex,
    /// существа: 0 — как в игре (из снимков обстановки), k — набор k-1 стиля; клан: 0 — любой
    pub crea: usize,
    pub clan: usize,
    /// ID списков существ (LEVC) в загруженных файлах, строчными
    levc: (u64, Vec<String>),
    /// разбор стиля, идущий по шагам
    job: Option<Box<KitJob>>,
}

/// наборы из MFRCS_interiors.ini рядом с EXE, иначе встроенные. Файл от другой версии редактора не берётся
/// (в нём нет новых стилей и правок): третье значение — пояснение для окна
fn load_kits() -> (Vec<KitDef>, String, String) {
    let path = exe_dir().join("MFRCS_interiors.ini");
    let Ok(text) = std::fs::read_to_string(&path) else { return (parse_kits(DEFAULT_KITS), String::new(), String::new()) };
    if kits_version(&text) != kits_version(DEFAULT_KITS) {
        let note = if super::i18n::is_ru() { format!("Файл {} от другой версии редактора: взяты встроенные стили. Сохрани их в файл заново и перенеси свои правки.", path.display()) }
            else { format!("{} is from another editor version: built-in styles are used. Save them to the file again and move your edits there.", path.display()) };
        return (parse_kits(DEFAULT_KITS), String::new(), note);
    }
    let k = parse_kits(&text);
    if k.is_empty() { (parse_kits(DEFAULT_KITS), String::new(), String::new()) } else { (k, path.to_string_lossy().to_string(), String::new()) }
}

impl GenWin {
    /// раскладка-дом: тема-дом в режиме «Дом»
    fn is_house(&self, kit: &KitDef) -> bool { !kit.free && self.p.mode == Mode::Room && kit.house_of(self.theme).is_some() }

    /// дом в готовом корпусе (хижина): раскладки нет, выбираются только этажи
    fn is_shell(&self, kit: &KitDef) -> bool { self.is_house(kit) && kit.theme(self.theme).is_some_and(|t| !t.shells.is_empty()) }

    /// размеры по умолчанию для темы и режима: у дома они свои. `fresh` — тема только что выбрана
    fn theme_sizes(&mut self, kit: &KitDef, fresh: bool) {
        let home = kit.house_of(self.theme).filter(|_| !kit.free);
        // у лавки товар лежит на полках, у остальных тем предметы — по желанию
        if fresh {
            let shop = self.theme > 0 && kit.themes.get(self.theme - 1).is_some_and(|t| t.loot || t.public || !t.goods.is_empty());
            if shop != self.shop { self.decor.loot = shop; self.shop = shop; self.decor.goods = 0; }
        }
        if home.is_some() && fresh { self.p.mode = Mode::Room; } else if home.is_none() && self.home { self.p.mode = Mode::Dungeon; }
        if home.is_some() || self.home {
            let d = Params::default();
            let (rooms, lo, hi) = home.filter(|_| self.p.mode == Mode::Room).unwrap_or((d.rooms, d.room_min, d.room_max));
            (self.p.rooms, self.p.room_min, self.p.room_max, self.p.levels) = (rooms, lo, hi, 1);
            self.p.parlor = kit.theme(self.theme).filter(|_| home.is_some() && self.p.mode == Mode::Room).and_then(|t| t.parlor);
            if let Some(t) = kit.theme(self.theme).filter(|_| home.is_some() && self.p.mode == Mode::Room) { self.p.levels = t.floors.max(1); }
            self.p.level_rooms.clear();
        }
        self.home = home.is_some();
    }
}

impl Default for GenWin {
    fn default() -> GenWin {
        let (kits, kits_from, notice) = load_kits();
        GenWin { count0: Params::default().count, kits, kits_from, kit: usize::MAX, p: Params { seed: 1, ..Default::default() }, room_w: 4, room_h: 3, doors: true, decor: DecorOpts::default(),
            at_camera: true, data: None, plan: None, view_level: 0, avail: None, notice, theme: 0, home: false, shop: false, water: true, models: (0, Default::default()), done: Default::default(), cells: None, crea: 0, clan: 0, levc: (u64::MAX, vec![]), job: None }
    }
}

fn err_text(e: &str) -> &'static str {
    match e {
        "corner" => tr("В стиле нет угловой детали комнаты.", "The style has no room corner piece."),
        "center" => tr("В стиле нет детали середины комнаты: комната может быть только шириной в 2 клетки.", "The style has no room middle piece: rooms can only be 2 cells wide."),
        "door" => tr("В стиле нет детали комнаты с проходом в нужном месте.", "The style has no room piece with a passage where it is needed."),
        "exit" => tr("Выход наружу поставить негде.", "There is no place for the exit."),
        "tile" => tr("Детали не стыкуются для этой раскладки: попробуй другой вариант.", "The pieces do not fit this layout: try another variant."),
        "stairs" => tr("В стиле нет лестниц и дверей, чтобы соединить уровни: поставь 1 уровень.", "The style has no stairs or doors to connect levels: use 1 level."),
        "levels" => tr("Не удалось набрать столько уровней: попробуй другой вариант или больше деталей.", "Could not build that many levels: try another variant or more pieces."),
        "close" => tr("Не удалось закрыть все проходы: попробуй другой вариант.", "Could not close all passages: try another variant."),
        _ => tr("Для такой раскладки в стиле не хватает деталей (развилок, поворотов или тупиков).", "The style lacks pieces for this layout (junctions, turns or dead ends)."),
    }
}

/// очертания деталей свободной сборки для снятия обстановки
fn free_shapes(pieces: &[FreePiece], cave: bool) -> std::collections::HashMap<String, Shape> {
    pieces.iter().map(|p| (p.id.clone(), Shape {
        min: [p.min[0], p.min[1]], max: [p.max[0], p.max[1]],
        // у залов пещер дно бывает намного ниже проёмов (к нему ведёт помост)
        floor: p.sockets.iter().map(|s| s.floor).fold(if cave { p.min[2] } else { f32::MAX }, f32::min),
        top: p.sockets.iter().map(|s| s.floor).fold(f32::MIN, f32::max),
        mouths: p.sockets.iter().map(|s| s.pos).collect(),
    })).collect()
}

impl App {
    /// модель объекта (геометрия без коллизии и маркеров); кэш на время работы окна
    fn interior_model(&mut self, id: &str, cache: &mut std::collections::HashMap<String, Option<Geom>>) -> Option<Geom> {
        if let Some(g) = cache.get(id) { return g.clone(); }
        let g = self.r3_base_info(id).and_then(|b| b.model).and_then(|m| self.assets.read("Meshes", &m))
            .and_then(|bytes| super::nifview::extract(&bytes, false).ok()).map(|parts| Geom::from_parts(&parts)).filter(|g| !g.is_empty());
        cache.insert(id.to_string(), g.clone());
        g
    }

    /// поколение данных генератора: меняется при загрузке других файлов или папок данных, но не от правок
    /// активного плагина (поставленный интерьер не заставляет заново разбирать стиль и не сбрасывает выбор)
    pub(super) fn intgen_sig(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.resource_epoch.hash(&mut h);
        for (i, f) in self.files.iter().enumerate() {
            f.name().hash(&mut h);
            if Some(i) != self.active { f.recs.len().hash(&mut h); }
        }
        h.finish()
    }

    /// детали стиля из загруженных файлов и обстановка с их интерьеров (файлы .esm)
    /// интерьеры всех .esm один раз: (поколение данных, [(имя и ID объектов строчными, объекты)])
    fn interior_cells(&mut self, idx: &mut CellIndex) {
        if idx.as_ref().is_some_and(|c| c.0 == self.intgen_sig()) { return; }
        let mut out = vec![];
        for (fi, f) in self.files.iter().enumerate() {
            if !f.name().to_lowercase().ends_with(".esm") { continue; }
            let masters = super::render::masters_of(f);
            let own = f.name().to_lowercase();
            for ri in 0..f.recs.len() {
                let rec = &f.recs[ri];
                if rec.tag != *b"CELL" || !rec.extra.is_empty() || rec.hidden { continue; }
                // только интерьеры (флаг 1 в DATA)
                let interior = super::render::subs(f.raw(ri)).iter().find(|(st, _)| st == b"DATA").is_some_and(|(_, d)| d.first().is_some_and(|b| b & 1 != 0));
                if !interior { continue; }
                let mut refs = vec![];
                let mut ix = std::collections::HashMap::new();
                let mut info = Default::default();
                super::render::parse_cell(f, fi, ri, &masters, &own, &mut refs, &mut ix, &mut info);
                // имя ячейки, затем \u{1}, затем ID объектов
                let mut text = rec.id.to_lowercase();
                text.push('\u{1}');
                let seen: Vec<SeenRef> = refs.iter().filter(|e| !e.deleted).map(|e| (e.id.to_lowercase(), e.pos, e.rot, e.scale, e.door_destination.as_ref().map(|d| d.1.eq_ignore_ascii_case(&rec.id).then_some((d.0, e.door_turn))))).filter_map(|(id, pos, rot, sc, to)| {
                    text.push(' ');
                    text.push_str(&id);
                    let tag = self.win_placeable(&id)?;
                    let script = self.win.get(&(String::from_utf8_lossy(&tag).to_string(), id.clone()))
                        .is_some_and(|&(wf, wr)| super::render::subs(self.files[wf].raw(wr)).iter().any(|(st, d)| st == b"SCRI" && d.iter().any(|b| *b != 0)));
                    Some(SeenRef { id, tag, pos, rot, sc, script, to })
                }).collect();
                out.push((text, seen));
            }
        }
        *idx = Some((self.intgen_sig(), out));
    }

    /// разбор стиля целиком (тесты): все шаги подряд
    fn interior_kit_data(&mut self, kit: &KitDef, cache: &mut std::collections::HashMap<String, Option<Geom>>, idx: &mut CellIndex) -> KitData {
        let mut job = KitJob::new(kit.clone());
        loop { if let Some(d) = self.interior_kit_step(&mut job, cache, idx, None) { return d; } }
    }

    /// один шаг разбора стиля (окно делает по шагу за кадр и показывает полосу прогресса, а не замирает):
    /// модели деталей, ячейки игры, стыки, проверка стыков лучами, модели обстановки, заглушки, снимки обстановки.
    /// budget — сколько времени можно занять шагами с моделями (None — без ограничения)
    fn interior_kit_step(&mut self, job: &mut KitJob, cache: &mut std::collections::HashMap<String, Option<Geom>>, idx: &mut CellIndex, budget: Option<std::time::Duration>) -> Option<KitData> {
        use std::collections::HashMap;
        let t = std::time::Instant::now();
        let kit = job.kit.clone();
        let tlog = |what: &str, t0: std::time::Instant| if std::env::var("MFRCS_TIMING").is_ok() { eprintln!("[{}] {what}: {:.2} с", kit.key, t0.elapsed().as_secs_f32()); };
        let t0 = job.t0.unwrap_or(t);
        let more = |t: std::time::Instant| budget.is_none_or(|b| t.elapsed() < b);
        match job.stage {
            0 => {
                job.ids = self.ids(&[b"STAT"]).iter().map(|s| s.to_lowercase()).filter(|s| kit.wants(s)).collect();
                job.next = 0;
                job.stage = 1;
            }
            1 => {
                while job.next < job.ids.len() && more(t) {
                    let id = job.ids[job.next].clone();
                    match self.interior_model(&id, cache) { Some(g) => job.geoms.push((id, g)), None => job.missing.push(id) }
                    job.next += 1;
                }
                if job.next >= job.ids.len() { tlog("модели деталей", t0); job.stage = 2; }
            }
            2 => {
                let (mut pieces, stairs, mut free) = if kit.free { (vec![], vec![], make_free_pieces(&kit, &job.geoms)) } else { (make_pieces(&kit, &job.geoms), grid_stairs(&kit, &job.geoms), vec![]) };
                // спутники (потолки) и рамы должны быть в загруженных файлах
                for p in pieces.iter_mut() { p.with.retain(|w| self.win_placeable(w).is_some()); }
                for p in free.iter_mut() { p.with.retain(|w| self.win_placeable(w).is_some()); }
                job.shapes = if kit.free { free_shapes(&free, kit.cave) } else { grid_shapes(&kit, &pieces) };
                (job.pieces, job.stairs, job.free) = (pieces, stairs, free);
                job.themed = vec![vec![]; kit.themes.len()];
                job.listed = vec![vec![]; kit.themes.len()];
                job.goods = vec![vec![]; kit.themes.len()];
                tlog("детали", t0);
                job.stage = if job.shapes.is_empty() { 4 } else { 3 };
            }
            3 => {
                self.interior_cells(idx);
                tlog("ячейки игры", t0);
                let names: Vec<String> = job.shapes.keys().cloned().collect();
                for (low, refs) in idx.as_ref().map(|c| c.1.as_slice()).unwrap_or(&[]) {
                    let cell_name = low.split('\u{1}').next().unwrap_or("");
                    if !names.iter().chain(kit.like.iter().map(|l| &l.0)).chain(kit.themes.iter().flat_map(|t| &t.double)).any(|n| low.contains(n.as_str())) && !kit.decor_share.iter().skip(1).any(|n| low.contains(n.as_str())) && !kit.themes.iter().any(|t| t.goods_at(cell_name).is_some() || t.shells.iter().any(|s| low.contains(s.bodies[0].as_str()))) { continue; }
                    // корпуса хижин: своих деталей стиля в таких ячейках может не быть
                    let shell = kit.themes.iter().any(|t| t.shells.iter().any(|s| low.contains(s.bodies[0].as_str())));
                    let aside = !shell && !names.iter().chain(kit.like.iter().map(|l| &l.0)).chain(kit.themes.iter().flat_map(|t| &t.double)).any(|n| low.contains(n.as_str())) && !kit.decor_share.iter().skip(1).any(|n| low.contains(n.as_str()));
                    let ok = !aside && kit.decor_from.fits(low) && (kit.cells.is_empty() || kit.cells.iter().any(|c| cell_name.contains(c.as_str())));
                    job.base.push(ok);
                    for (k, th) in kit.themes.iter().enumerate() { job.themed[k].push(ok && th.fits(low)); job.listed[k].push(ok && th.lists(cell_name)); job.goods[k].push(th.goods_at(cell_name).map(|g| g.0)); }
                    job.aside.push(aside);
                    let mut refs = refs.clone();
                    for r in refs.iter_mut() { if let Some(id) = kit.local_rock(&r.id).filter(|id| self.win_placeable(id).is_some()) { r.id = id; } }
                    // корпусу нужны его собственные детали
                    if !shell { for r in refs.iter_mut() { if let Some(id) = kit.alike(&r.id).filter(|id| job.shapes.contains_key(id)) { r.id = id; } } }
                    job.cells.push(refs);
                }
                // тема со списком локаций — ровно эти локации; по словам — только если ни одной из них нет
                for k in 0..kit.themes.len() { if job.listed[k].contains(&true) { job.themed[k] = std::mem::take(&mut job.listed[k]); } }
                tlog("отбор ячеек", t0);
                job.stage = 4;
            }
            4 => {
                // детали по ячейкам-образцам стиля: только встречающиеся там, частые — чаще (башни Велоти, Вивек, гробницы)
                if kit.free && kit.pieces_from {
                    let mut n: HashMap<&str, usize> = HashMap::new();
                    for (c, _) in job.cells.iter().zip(&job.base).filter(|(_, ok)| **ok) { for r in c { *n.entry(r.id.as_str()).or_default() += 1; } }
                    let seen = |p: &FreePiece| n.get(p.id.as_str()).copied().unwrap_or(0);
                    // стиль без своих ячеек (другая сборка плагинов) остаётся с полным набором
                    if job.free.iter().filter(|p| seen(p) > 0).count() >= 4 {
                        job.free.retain(|p| seen(p) > 0 || kit.start.iter().any(|s| pat_match(s, &p.id)));
                        for p in job.free.iter_mut() { p.weight = 1.0 + (seen(p).max(1) as f32).ln(); }
                    }
                }
                // пещеры: детали с той же частотой, что в пещерах игры (у родственных наборов — вместе), а не-виденные — изредка
                if kit.slopes {
                    let mut n: HashMap<String, f32> = HashMap::new();
                    for r in job.cells.iter().flatten() {
                        if kit.wants(&r.id) { *n.entry(r.id.clone()).or_default() += 1.0; } else if let Some(id) = kit.share_id(&r.id) { *n.entry(id).or_default() += 1.0; }
                    }
                    let mean = n.values().sum::<f32>() / job.free.len().max(1) as f32;
                    for p in job.free.iter_mut() { p.weight = (n.get(&p.id).copied().unwrap_or(0.0) / mean.max(1.0)).max(0.02); }
                }
                for p in job.free.iter_mut() { for (pat, x) in &kit.weights { if pat_match(pat, &p.id) { p.weight *= x; } } }
                job.joints = if kit.free { learn_free(&kit, &mut job.free, &job.cells) } else { Joints::default() };
                tlog("стыки", t0);
                job.stage = 5;
            }
            5 => {
                if kit.free && kit.seal {
                    let g: HashMap<&str, &Geom> = job.geoms.iter().map(|(i, g)| (i.as_str(), g)).collect();
                    super::intseal::seal_joints(&job.free, &mut job.joints, &|id: &str| g.get(id).copied());
                    tlog("стыки лучами", t0);
                }
                job.stage = 6;
            }
            6 => {
                if kit.free { job.shapes = free_shapes(&job.free, kit.cave); }
                // залы из плиток — после снятия обстановки (у составных деталей своих снимков нет, обстановка — по плиткам)
                if kit.free { add_tile_rooms(&kit, &mut job.free, &mut job.joints); add_chambers(&kit, &mut job.free, &mut job.joints, &job.cells); }
                // модели: детали, рамы, двери, заглушки, спутники и всё, что стоит в ячейках-образцах
                job.models = std::mem::take(&mut job.geoms).into_iter().collect();
                let mut want: Vec<String> = kit.jamb.iter().map(|j| j.0.clone()).chain(kit.door.iter().chain(kit.door2.iter()).map(|d| d.0.clone())).chain(kit.exit.iter().flat_map(|e| [e.0.clone(), e.2.clone()])).chain(kit.plug.iter().map(|p| p.0.clone()))
                    .chain(kit.with.iter().flat_map(|w| w.1.clone())).collect();
                for c in &job.cells { for r in c { if cat_of(&r.tag).is_some() || r.tag == *b"DOOR" { job.tags.insert(r.id.clone(), r.tag); want.push(r.id.clone()); } } }
                // россыпь стиля и тем (грибы, яйца), наполнение тупиков и замены тем: модели и типы записей
                let mut extra: Vec<String> = (0..=kit.themes.len()).flat_map(|t| kit.scatter_of(t).iter().flat_map(|s| s.0.iter()).chain(kit.fill_of(t).iter()).chain(kit.meadow_of(t).iter().flat_map(|m| m.0.iter())).chain(kit.nests_of(t).iter().flat_map(|n| n.ids.iter().chain([&n.light, &n.keeper]).filter(|l| !l.is_empty()))).chain(kit.hang_of(t).iter().flat_map(|h| h.0.iter())).chain(kit.veins_of(t).iter().flat_map(|n| n.ids.iter().chain(Some(&n.light).filter(|l| !l.is_empty())))).chain(kit.rail_of(t).into_iter().flat_map(|r| r.ids.iter())).chain(kit.clusters_of(t).iter().flat_map(|c| c.ids.iter().chain(&c.foot).chain(Some(&c.light).filter(|l| !l.is_empty()))))).cloned().collect();
                for th in &kit.themes { extra.extend(want.iter().filter_map(|id| th.swapped(id).filter(|s| s != id))); }
                extra.sort();
                extra.dedup();
                for id in &extra {
                    if let Some(b) = self.r3_base_info(id) { job.tags.insert(id.clone(), b.tag); want.push(id.clone()); }
                }
                // стены-заглушки, снятые с игры (их проверяет seal)
                if kit.free && kit.seal { want.extend(job.joints.walls.values().map(|w| w.0.clone())); }
                want.sort();
                want.dedup();
                want.retain(|id| !job.models.contains_key(id));
                job.ids = want;
                job.next = 0;
                job.stage = 7;
            }
            7 => {
                while job.next < job.ids.len() && more(t) {
                    let id = job.ids[job.next].clone();
                    if let Some(g) = self.interior_model(&id, cache) { job.models.insert(id, g); }
                    job.next += 1;
                }
                if job.next >= job.ids.len() { tlog("модели обстановки", t0); job.stage = 8; }
            }
            8 => {
                // заглушки без щели: снятые стены и plug стиля проверяются на каждом проёме
                if kit.free && kit.seal {
                    let models = &job.models;
                    super::intseal::seal_plugs(&kit, &job.free, &mut job.joints, &|id: &str| models.get(id));
                    tlog("заглушки", t0);
                }
                job.stage = 9;
            }
            _ => {
                // снимки обстановки: сначала из всех ячеек стиля, потом по темам — по одной за шаг
                let k = job.decor.len();
                if let Some(t) = k.checked_sub(1).filter(|t| kit.themes[*t].house.is_some()) {
                    let book = self.interior_house(&kit, job, t, idx);
                    job.books.push(book);
                    job.decor.push(Decor::default());
                } else {
                let sel = if k == 0 { &job.base } else { &job.themed[k - 1] };
                let th = k.checked_sub(1).map(|t| &kit.themes[t]);
                let mut d = learn_decor(&kit, &job.shapes, &job.cells, sel, &job.models, th);
                if let Some(th) = th { d = theme_decor(&kit, th, d, &job.decor[0], &|id: &str| job.tags.contains_key(id), &|id: &str| job.models.get(id).filter(|g| !g.is_empty()).map(|g| (g.min, g.max))); }
                job.decor.push(d);
                if k > 0 { job.books.push(HouseBook::default()); }
                }
                tlog(&format!("тема {k}"), t0);
                if job.decor.len() > kit.themes.len() {
                    tlog("обстановка", t0);
                    let j = std::mem::take(job);
                    return Some(KitData { key: kit.key.clone(), gen: self.intgen_sig(), pieces: j.pieces, stairs: j.stairs, free: j.free, joints: j.joints, decor: j.decor, books: j.books, models: j.models, tags: j.tags, missing: j.missing });
                }
            }
        }
        None
    }

    /// места обстановки темы-дома. Ёмкости и мебель, у которых есть хозяин (свой ID на одну ячейку), заменяются самой
    /// частой записью с той же моделью; квестовое, ключи и деньги не берутся
    fn interior_house(&mut self, kit: &KitDef, job: &KitJob, theme: usize, idx: &CellIndex) -> HouseBook {
        use std::collections::HashMap;
        let mut freq: HashMap<&str, usize> = HashMap::new();
        for (c, _) in job.cells.iter().zip(&job.aside).filter(|(_, a)| !**a) { let ids: std::collections::HashSet<&str> = c.iter().map(|r| r.id.as_str()).collect(); for i in ids { *freq.entry(i).or_default() += 1; } }
        // товар бывает и в других локациях игры: что продают хотя бы в двух, то не чьё-то
        let goods = &kit.themes[theme].goods;
        let local: HashMap<&str, usize> = freq.clone();
        // у сундуков, мешков и бочек запись решает, что внутри: распространённая в игре остаётся собой, а не меняется
        // на соседнюю той же модели
        // в караулке так же и с оружием: каждое на стойке своё, но в игре обычное
        let arms = kit.themes[theme].loot;
        let kept = |r: &SeenRef| r.tag == *b"CONT" || arms && matches!(&r.tag, b"WEAP" | b"ARMO");
        let mut chests: HashMap<&str, usize> = job.cells.iter().flatten().filter(|r| kept(r)).map(|r| (r.id.as_str(), 0)).collect();
        for (_, c) in idx.as_ref().map(|c| c.1.as_slice()).unwrap_or(&[]) {
            let ids: std::collections::HashSet<&str> = c.iter().filter(|r| kept(r)).map(|r| r.id.as_str()).collect();
            for i in ids { if let Some(n) = chests.get_mut(i) { *n += 1; } }
        }
        if !goods.is_empty() {
            freq = job.cells.iter().flatten().map(|r| (r.id.as_str(), 0)).collect();
            for (_, c) in idx.as_ref().map(|c| c.1.as_slice()).unwrap_or(&[]) {
                let ids: std::collections::HashSet<&str> = c.iter().map(|r| r.id.as_str()).collect();
                for i in ids { if let Some(n) = freq.get_mut(i) { *n += 1; } }
            }
        }
        let mut ids: Vec<&str> = freq.keys().copied().collect();
        ids.sort_by_key(|i| (std::cmp::Reverse(local.get(i).copied().unwrap_or(0)), std::cmp::Reverse(freq[i]), i.to_string()));
        // самая частая запись каждой модели, без скрипта
        let scripted: std::collections::HashSet<&str> = job.cells.iter().flatten().filter(|r| r.script).map(|r| r.id.as_str()).collect();
        let mut common: HashMap<([u8; 4], String), &str> = HashMap::new();
        let mut stand: HashMap<&str, &str> = HashMap::new();
        for id in ids {
            let Some(b) = self.r3_base_info(id) else { continue };
            let bed = id.starts_with("active_de_") && (id.contains("_bed") || id == BAR_DOOR) || id.starts_with("active_com_b") || kit.themes[theme].must.iter().any(|p| pat_match(p, id));
            if scripted.contains(id) && !bed { continue; }
            let m = *common.entry((b.tag, b.model.unwrap_or_default().to_lowercase())).or_insert(id);
            stand.insert(id, if freq[id].max(chests.get(id).copied().unwrap_or(0)) >= 3 { id } else { m });
        }
        let pick = |r: &SeenRef| -> Option<(String, Cat)> {
            let cat = cat_of(&r.tag).filter(|c| *c != Cat::Creature)?;
            let r = &SeenRef { id: kit.themes[theme].swapped(&r.id)?, ..r.clone() };
            if r.id.starts_with("gold_") || r.id.starts_with("key_") || r.id.contains("marker") || kit.decor_skip.iter().any(|p| pat_match(p, &r.id)) { return None; }
            let id = *stand.get(r.id.as_str())?;
            // единственная в своём роде вещь — чья-то
            (freq[id] >= 2 || cat == Cat::Light || arms && cat == Cat::Loot && chests.get(id).is_some_and(|n| *n >= 2)).then(|| (id.to_string(), cat))
        };
        // на сколько стена отступает от края плитки: у ровной детали с одной стеной
        let h = kit.step / 2.0;
        let fz = grid_floor(&job.pieces);
        let face = job.pieces.iter().filter(|p| p.sig.iter().filter(|e| e.kind() == Req::Wall).count() == 1).find_map(|p| {
            let d = p.sig.iter().position(|e| e.kind() == Req::Wall)?;
            let mut w = super::intseal::World::new();
            w.add(job.models.get(&p.id)?, [0.0; 3], [0.0; 3], 1.0, 0);
            Some(h - w.ray([0.0, 0.0, fz + 60.0], [DIRS[d].0 as f32, DIRS[d].1 as f32, 0.0], h * 1.5)?.0)
        }).unwrap_or(0.0).max(0.0);
        if !kit.themes[theme].shells.is_empty() {
            let defs = &kit.themes[theme].shells;
            let cells: Vec<(&Vec<SeenRef>, bool)> = job.cells.iter().zip(job.themed[theme].iter().copied()).collect();
            let shell = learn_shells(defs, &cells, &job.models, &pick, &|id: &str| kit.themes[theme].swapped(id));
            let mut book = to_tiles(&shell, &job.models, kit.step, face);
            book.native = shell.zones.len();
            (book.armed, book.bent) = (kit.themes[theme].loot && book.zones.iter().any(|z| z.role == super::inthouse::Role::Shelf && super::inthouse::is_rack(&z.items[0].id)), true);
            book.shell = shell;
            return book;
        }
        let cells: Vec<&Vec<SeenRef>> = job.cells.iter().zip(&job.themed[theme]).filter(|(_, ok)| **ok).map(|(c, _)| c).collect();
        let th = &kit.themes[theme];
        if goods.is_empty() { let mut stock = Stock::default().of(th); (stock.face, stock.partition) = (if th.block { face } else { 0.0 }, kit.partition.clone()); return learn_house(kit, &job.pieces, &cells, &job.models, &pick, &stock); }
        // лавка: чем торгуют в каждой ячейке и что лежит на каких полках
        let near = |c: &Vec<SeenRef>, who: &str| -> Vec<SeenRef> {
            let Some(n) = c.iter().find(|r| r.id == who) else { return c.clone() };
            c.iter().filter(|r| (r.pos[0] - n.pos[0]).hypot(r.pos[1] - n.pos[1]) < 450.0 && (r.pos[2] - n.pos[2]).abs() < 200.0).cloned().collect()
        };
        let mut shops: Vec<(usize, Vec<SeenRef>)> = vec![];
        for (text, c) in idx.as_ref().map(|c| c.1.as_slice()).unwrap_or(&[]) {
            if let Some((g, who)) = kit.themes[theme].goods_at(text.split('\u{1}').next().unwrap_or("")) { shops.push((g, near(c, who))); }
        }
        let cell_goods = job.goods[theme].iter().zip(&job.themed[theme]).filter(|(_, ok)| **ok).map(|(g, _)| *g).collect();
        let mut stock = Stock::learn(goods.len(), cell_goods, &shops, &job.models, &pick).of(th);
        (stock.face, stock.partition) = (if th.block { face } else { 0.0 }, kit.partition.clone());
        // товар, которого в лавках темы нет: вещи по образцам со всей локации, каждая — по разу
        if !th.refill.is_empty() {
            stock.pool = vec![vec![]; goods.len()];
            for (text, c) in idx.as_ref().map(|c| c.1.as_slice()).unwrap_or(&[]) {
                let Some((g, _)) = th.goods_at(text.split('\u{1}').next().unwrap_or("")) else { continue };
                for (key, ids) in &th.refill {
                    let Some(g) = goods.iter().position(|x| x.key == *key).filter(|i| *i == g || th.goods[*i].cells.iter().any(|a| th.goods[g].cells.iter().any(|b| a.0 == b.0))) else { continue };
                    for r in c.iter().filter(|r| ids.iter().any(|p| pat_match(p, &r.id)) && !ids.iter().filter_map(|p| p.strip_prefix('!')).any(|p| pat_match(p, &r.id)) && r.rot[0].abs() + r.rot[1].abs() < 0.1) {
                        let Some((id, cat)) = pick(r) else { continue };
                        if !stock.pool[g].iter().any(|d| d.id == id) { stock.pool[g].push(DecorItem { id, cat, pos: [0.0; 3], rot: r.rot, sc: r.sc, from: 0 }); }
                    }
                }
            }
        }
        // кто за стойкой: у кого есть товар или услуги (обучение не в счёт)
        for r in cells.iter().flat_map(|c| c.iter()).filter(|r| r.tag == *b"NPC_") {
            let Some(&(fi, ri)) = self.win.get(&("NPC_".to_string(), r.id.clone())) else { continue };
            let bits = super::render::subs(self.files[fi].raw(ri)).iter().find(|(t, _)| t == b"AIDT").and_then(|(_, d)| Some(u32::from_le_bytes(d.get(8..12)?.try_into().ok()?))).unwrap_or(0);
            if bits & 0x3ffff & !0x4000 != 0 { stock.sellers.insert(r.id.clone()); }
        }
        let mut book = learn_house(kit, &job.pieces, &cells, &job.models, &pick, &stock);
        // лавка в готовом корпусе (хижине): её полки с товаром переносятся в торговый зал из деталей
        if th.block {
            let defs: Vec<ShellDef> = kit.themes.iter().flat_map(|t| t.shells.iter().cloned()).collect();
            for (c, good) in cells.iter().zip(job.goods[theme].iter().zip(&job.themed[theme]).filter(|(_, ok)| **ok).map(|(g, _)| *g)) {
                let Some(good) = good else { continue };
                let hut = to_tiles(&learn_shells(&defs, &[(*c, true)], &job.models, &pick, &|id: &str| th.swapped(id)), &job.models, kit.step, face);
                book.zones.extend(hut.zones.into_iter().filter(|z| z.items.iter().filter(|i| i.cat == Cat::Loot && (stock.sells_books(good) || !i.id.starts_with("bk_"))).count() >= 2)
                    .map(|z| super::inthouse::Zone { role: super::inthouse::Role::Goods, good: Some(good), ..z }));
            }
        }
        book
    }

    pub(super) fn open_interior_gen(&mut self) {
        self.open_tool(Kind::InteriorGen(Box::default()), "Interior Generator (beta)", [1000., 760.]);
    }

    pub(super) fn interior_dialog(&mut self, ui: &mut Ui, w: &mut GenWin) -> bool {
        let mut close = false;
        ui.spacing_mut().item_spacing = egui::vec2(10., 7.);
        // стили, у которых в загруженных файлах есть детали (как наборы статиков: пустые не показываются)
        if w.avail.as_ref().is_none_or(|a| a.0 != self.intgen_sig()) {
            let ids = self.ids(&[b"STAT"]);
            let counts = w.kits.iter().map(|k| ids.iter().filter(|s| k.wants(&s.to_lowercase())).count()).collect();
            w.avail = Some((self.intgen_sig(), counts));
        }
        if w.levc.0 != self.intgen_sig() {
            let mut v: Vec<String> = self.ids(&[b"LEVC"]).iter().map(|s| s.to_lowercase()).collect();
            v.sort();
            w.levc = (self.intgen_sig(), v);
        }
        let counts = w.avail.as_ref().map(|a| a.1.clone()).unwrap_or_default();
        let mut shown: Vec<usize> = (0..w.kits.len()).filter(|&i| counts.get(i).copied().unwrap_or(0) > 0).collect();
        // по алфавиту на языке окна
        let ru0 = super::i18n::is_ru();
        shown.sort_by_key(|&i| w.kits[i].name(ru0).to_lowercase());
        if shown.is_empty() {
            ui.label(tr("В загруженных файлах нет деталей ни одного стиля.", "The loaded files have no pieces of any style."));
            return ui.button(tl("Close")).clicked();
        }
        // по умолчанию — первый по алфавиту
        if !shown.contains(&w.kit) { w.kit = shown[0]; }
        w.decor.mult = w.kits[w.kit].decor_mult.max(1);
        let kit = w.kits[w.kit].clone();
        if w.data.as_ref().is_none_or(|d| d.key != kit.key || d.gen != self.intgen_sig()) {
            if w.models.0 != self.intgen_sig() { w.models = (self.intgen_sig(), Default::default()); w.done.clear(); }
            if let Some(old) = w.data.take() { if old.gen == self.intgen_sig() { w.done.insert(old.key.clone(), old); } }
            w.data = w.done.remove(&kit.key);
            if w.data.is_none() {
                // разбор по шагам: по шагу за кадр, окно показывает полосу прогресса
                if w.job.as_ref().is_none_or(|j| j.kit.key != kit.key || j.gen != self.intgen_sig()) { let mut j = KitJob::new(kit.clone()); j.gen = self.intgen_sig(); w.job = Some(Box::new(j)); }
                let mut cache = std::mem::take(&mut w.models.1);
                let mut idx = w.cells.take();
                let job = w.job.as_mut().unwrap();
                let d = self.interior_kit_step(job, &mut cache, &mut idx, Some(std::time::Duration::from_millis(60)));
                w.cells = idx;
                w.models.1 = cache;
                if d.is_some() { w.job = None; w.data = d; }
            } else { w.job = None; }
            w.theme = w.data.as_ref().map_or(0, |d| d.themes_of(&kit)[0]);
            w.theme_sizes(&kit, true);
            w.crea = 0;
            w.clan = 0;
            w.plan = None;
            // размер, если его не меняли, — обычный для стиля
            if w.p.count == w.count0 { w.p.count = if kit.count > 0 { kit.count } else { 30 }; w.count0 = w.p.count; }
        }
        // стиль ещё разбирается: выбор стиля, полоса прогресса и «Закрыть»
        if w.data.is_none() {
            if let Some(job) = &w.job {
                let (f, what) = job.progress();
                let ru = super::i18n::is_ru();
                ui.horizontal(|ui| {
                    ui.label(tr("Стиль", "Style"));
                    let label = |i: usize| format!("{} ({})", w.kits[i].name(ru), counts.get(i).copied().unwrap_or(0));
                    let current = label(w.kit);
                    egui::ComboBox::from_id_salt("intgen_kit").width(260.).selected_text(current).show_ui(ui, |ui| {
                        for &i in &shown { let l = label(i); ui.selectable_value(&mut w.kit, i, l); }
                    });
                });
                ui.add_space(8.);
                ui.label(if ru { format!("Стиль разбирается по интерьерам игры (один раз, потом переключение мгновенное): {what}…") } else { format!("Learning the style from game interiors (once, switching back is instant): {what}…") });
                ui.add(egui::ProgressBar::new(f).show_percentage().desired_width(420.));
                ui.ctx().request_repaint();
                ui.add_space(8.);
                return ui.button(tl("Close")).clicked();
            }
        }
        let ru = super::i18n::is_ru();
        // кнопки внизу всегда на виду, даже в маленьком окне
        egui::TopBottomPanel::bottom("intgen_bottom").frame(egui::Frame::default()).show_inside(ui, |ui| {
            ui.add_space(4.);
            ui.separator();
            let data = w.data.as_ref();
            let n_pieces = data.map_or(0, |d| d.count());
            let snaps = data.map_or(0, |d| d.snaps(w.theme).max(if w.theme > 0 && d.snaps(w.theme) == 0 { d.snaps(0) } else { 0 }));
            ui.label(if ru { format!("Деталей стиля: {n_pieces}. Снимков обстановки из интерьеров игры: {snaps}.") } else { format!("Style pieces: {n_pieces}. Furnishing snapshots from game interiors: {snaps}.") });
            ui.horizontal(|ui| {
                if w.kits_from.is_empty() {
                    ui.weak(tr("Стили встроенные.", "Built-in styles."));
                    if ui.button(tr("Сохранить стили в файл для правки", "Save styles to a file for editing")).clicked() {
                        let path = exe_dir().join("MFRCS_interiors.ini");
                        w.notice = match std::fs::write(&path, DEFAULT_KITS.replace("\r\n", "\n").replace('\n', "\r\n")) {
                            Ok(()) => if ru { format!("Сохранено: {}. Правь его и нажми «Перечитать стили».", path.display()) } else { format!("Saved: {}. Edit it and press Reload styles.", path.display()) },
                            Err(e) => e.to_string(),
                        };
                    }
                } else {
                    ui.weak(format!("{} {}", tr("Стили из файла:", "Styles from file:"), w.kits_from));
                }
                if ui.button(tr("Перечитать стили", "Reload styles")).clicked() {
                    (w.kits, w.kits_from, w.notice) = load_kits();
                    w.data = None;
                    // и недоделанный разбор: он шёл бы по прежним строкам файла
                    w.job = None;
                    w.done.clear();
                    w.plan = None;
                    w.avail = None;
                }
            });
            let cell_ok = self.r3.cell.is_some() && !self.r3.ext;
            if !cell_ok { ui.colored_label(ui.visuals().warn_fg_color, tr("Открой в окне рендера интерьерную ячейку: генератор ставит объекты в неё.", "Open an interior cell in the render window: the generator places objects there.")); }
            if !w.notice.is_empty() { ui.label(&w.notice); }
            let ready = matches!(&w.plan, Some((_, Ok(_)))) && cell_ok;
            ui.horizontal(|ui| {
                if ui.add_enabled(ready, egui::Button::new(tr("Создать в ячейке", "Create in Cell"))).clicked() { self.interior_place(w, &kit); }
                if ui.button(tl("Close")).clicked() { close = true; }
            });
            ui.add_space(2.);
        });
        egui::CentralPanel::default().frame(egui::Frame::default()).show_inside(ui, |ui| {
            // параметры слева, схема справа
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(400.);
                    egui::ScrollArea::vertical().id_salt("intgen_params").auto_shrink([false, true]).show(ui, |ui| {
                        Self::interior_params(ui, w, &kit, &shown, &counts);
                    });
                });
                ui.add_space(14.);
                ui.vertical(|ui| { Self::interior_preview(ui, w, &kit); });
            });
        });
        close
    }

    fn interior_params(ui: &mut Ui, w: &mut GenWin, kit: &KitDef, shown: &[usize], counts: &[usize]) {
        let ru = super::i18n::is_ru();
        let num = |ui: &mut Ui, v: &mut i32, r: std::ops::RangeInclusive<i32>| spin(ui, v, r, 1.0);
        let slide = |ui: &mut Ui, v: &mut f32, r: std::ops::RangeInclusive<f32>| slider_pm(ui, v, r);
        let n_levels = w.p.levels.clamp(1, 10);
        // числа на уровнях: по полю на уровень (пустые заполняются общим значением)
        let per_level = |ui: &mut Ui, v: &mut Vec<usize>, def: usize, r: std::ops::RangeInclusive<i32>| {
            if v.len() < 10 { v.resize(10, def); }
            ui.horizontal_wrapped(|ui| {
                for (k, x) in v.iter_mut().enumerate().take(n_levels) {
                    ui.label(format!("{}:", k + 1));
                    let mut c = *x as i32;
                    spin(ui, &mut c, r.clone(), 1.0);
                    *x = c.max(*r.start()) as usize;
                    ui.add_space(6.0);
                }
            });
        };
        egui::Grid::new("intgen_params").num_columns(2).spacing([12., 7.]).show(ui, |ui| {
            ui.label(tr("Стиль", "Style"));
            let label = |i: usize| format!("{} ({})", w.kits[i].name(ru), counts.get(i).copied().unwrap_or(0));
            let current = label(w.kit);
            egui::ComboBox::from_id_salt("intgen_kit").width(260.).selected_text(current).show_ui(ui, |ui| {
                for &i in shown { let l = label(i); ui.selectable_value(&mut w.kit, i, l); }
            });
            ui.end_row();
            // тема обстановки (логово Шестого дома, яичная шахта…): число — снимков обстановки в теме
            let themes = w.data.as_ref().map_or(vec![], |d| d.themes_of(kit));
            if themes != [0] {
                ui.label(tr("Тема", "Theme"));
                let snaps = |t: usize| w.data.as_ref().map_or(0, |d| d.snaps(t));
                let tlabel = |t: usize| if t == 0 { format!("{} ({})", tr("Любая", "Any"), snaps(0)) } else { format!("{} ({})", kit.themes[t - 1].name(ru), snaps(t)) };
                let cur = tlabel(w.theme.min(kit.themes.len()));
                let mut pick = w.theme;
                egui::ComboBox::from_id_salt("intgen_theme").width(260.).selected_text(cur).show_ui(ui, |ui| {
                    for t in themes { let l = tlabel(t); ui.selectable_value(&mut pick, t, l); }
                });
                if pick != w.theme { w.theme = pick; w.theme_sizes(kit, true); }
                ui.end_row();
            } else { w.theme = 0; }
            let home = !kit.free && kit.house_of(w.theme).is_some();
            if let Some(goods) = w.theme.checked_sub(1).and_then(|t| kit.themes.get(t)).map(|t| &t.goods).filter(|g| g.len() > 1) {
                ui.label(tr("Товар", "Goods"));
                w.decor.goods = w.decor.goods.min(goods.len() - 1);
                egui::ComboBox::from_id_salt("intgen_goods").width(260.).selected_text(goods[w.decor.goods].name(ru)).show_ui(ui, |ui| {
                    for (i, g) in goods.iter().enumerate() { ui.selectable_value(&mut w.decor.goods, i, g.name(ru)); }
                });
                ui.end_row();
            }
            if home {
                // дом (комнаты вплотную) или подземелье с коридорами — с одной и той же обстановкой темы
                ui.label(tr("Что строить", "Build"));
                let before = w.p.mode;
                ui.horizontal(|ui| {
                    ui.radio_value(&mut w.p.mode, Mode::Room, tr("Дом", "House"));
                    ui.radio_value(&mut w.p.mode, Mode::Dungeon, tr("Подземелье", "Dungeon"));
                });
                ui.end_row();
                if w.p.mode != before { w.theme_sizes(kit, false); }
            }
            let house = home && w.p.mode == Mode::Room;
            let shell = w.is_shell(kit);
            let aisle = kit.theme(w.theme).is_some_and(|t| t.aisle || t.jail.is_some());
            let cells = tr("клеток", "cells");
            if kit.free {
                ui.label(tr("Что строить", "Build"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut w.p.mode, Mode::Room, tr("Комната", "Room"));
                    ui.radio_value(&mut w.p.mode, Mode::Dungeon, tr("Подземелье", "Dungeon"));
                });
                ui.end_row();
            }
            if kit.free && w.p.mode == Mode::Room {
                ui.label("");
                ui.weak(tr("Зал стиля с выходом, прочие проёмы закрыты.", "A hall of the style with an exit, other openings closed."));
                ui.end_row();
                // залы из плиток (двемеры, крепость): размер задаётся
                if kit.tiles.is_some() {
                    ui.label(tr("Размер комнаты", "Room size"));
                    ui.horizontal(|ui| {
                        num(ui, &mut w.room_w, 3..=6);
                        ui.label("×");
                        num(ui, &mut w.room_h, 2..=6);
                        ui.label(cells);
                    });
                    ui.end_row();
                }
            } else if kit.free {
                if kit.tiles.is_some() {
                    ui.label(tr("Сторона зала", "Hall side"));
                    ui.horizontal(|ui| {
                        ui.label(tr("от", "from"));
                        num(ui, &mut w.p.room_min, 2..=6);
                        ui.label(tr("до", "to"));
                        num(ui, &mut w.p.room_max, 3..=6);
                        ui.label(cells);
                    });
                    ui.end_row();
                }
                if n_levels > 1 {
                    ui.label(tr("Деталей на уровнях", "Pieces per level"));
                    let def = w.p.count.div_ceil(n_levels).max(3);
                    per_level(ui, &mut w.p.level_count, def, 3..=150);
                } else {
                    ui.label(tr("Размер", "Size"));
                    ui.horizontal(|ui| {
                        let mut c = w.p.count as i32;
                        num(ui, &mut c, 5..=300);
                        w.p.count = c.max(5) as usize;
                        ui.label(tr("деталей (примерно, концевые сверх того)", "pieces (roughly, end pieces on top)"));
                    });
                }
                ui.end_row();
                ui.label(tr("Ветвление", "Branching"));
                slide(ui, &mut w.p.twist, 0.0..=1.0);
                ui.end_row();
                ui.label(tr("Тупики", "Dead ends"));
                slide(ui, &mut w.p.dead_ends, 0.0..=1.0);
                ui.end_row();
            } else {
                let rooms = w.data.as_ref().is_none_or(|d| d.has_rooms());
                if home {
                    // комнаты дома стоят вплотную: ни сетки, ни коридоров
                } else if rooms {
                    ui.label(tr("Что строить", "Build"));
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut w.p.mode, Mode::Room, tr("Комната", "Room"));
                        ui.radio_value(&mut w.p.mode, Mode::Dungeon, tr("Подземелье", "Dungeon"));
                    });
                    ui.end_row();
                } else {
                    // в стиле только коридоры: комнат не бывает
                    w.p.mode = Mode::Dungeon;
                    w.p.rooms = 0;
                }
                if w.p.mode == Mode::Room && !house {
                    ui.label(tr("Размер комнаты", "Room size"));
                    ui.horizontal(|ui| {
                        num(ui, &mut w.room_w, 2..=12);
                        ui.label("×");
                        num(ui, &mut w.room_h, 2..=12);
                        ui.label(cells);
                    });
                    ui.end_row();
                } else if !shell {
                    if !house {
                        ui.label(tr("Размер сетки", "Grid size"));
                        ui.horizontal(|ui| {
                            num(ui, &mut w.p.w, 5..=24);
                            ui.label("×");
                            num(ui, &mut w.p.h, 5..=24);
                            ui.label(cells);
                        });
                        ui.end_row();
                    }
                    if rooms {
                        if n_levels > 1 {
                            ui.label(if house { tr("Комнат на этажах", "Rooms per floor") } else { tr("Комнат на уровнях", "Rooms per level") });
                            per_level(ui, &mut w.p.level_rooms, w.p.rooms, i32::from(house)..=if house { 12 } else { 16 });
                        } else {
                            ui.label(tr("Комнат", "Rooms"));
                            let mut r = w.p.rooms as i32;
                            num(ui, &mut r, i32::from(house)..=if house { 12 } else { 16 });
                            w.p.rooms = r.max(0) as usize;
                            // один уровень: его число комнат — общее
                            if let Some(x) = w.p.level_rooms.first_mut() { *x = w.p.rooms; }
                        }
                        ui.end_row();
                        // в казарме каждая спальня — в одну клетку
                        if !(house && aisle) {
                        ui.label(tr("Сторона комнаты", "Room side"));
                        ui.horizontal(|ui| {
                            ui.label(tr("от", "from"));
                            num(ui, &mut w.p.room_min, 2..=6);
                            ui.label(tr("до", "to"));
                            num(ui, &mut w.p.room_max, 2..=8);
                        });
                        ui.end_row();
                        }
                        if let Some((lo, hi)) = w.p.parlor.as_mut().filter(|_| house) {
                            ui.label(tr("Сторона зала", "Hall side"));
                            ui.horizontal(|ui| {
                                ui.label(tr("от", "from"));
                                num(ui, lo, 2..=6);
                                ui.label(tr("до", "to"));
                                num(ui, hi, 2..=8);
                            });
                            ui.end_row();
                            *hi = (*hi).max(*lo);
                        }
                    }
                    if !house {
                        ui.label(tr("Извилистость", "Twistiness"));
                        slide(ui, &mut w.p.twist, 0.0..=1.0);
                        ui.end_row();
                        ui.label(tr("Тупики", "Dead ends"));
                        slide(ui, &mut w.p.dead_ends, 0.0..=1.0);
                        ui.end_row();
                        ui.label(tr("Кольца", "Loops"));
                        slide(ui, &mut w.p.loops, 0.0..=0.5);
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut w.doors, tr("Двери в комнаты", "Doors to rooms"));
                        ui.end_row();
                    }
                }
            }
            if kit.one_level { w.p.levels = 1; }
            if (w.p.mode == Mode::Dungeon || house) && !kit.one_level {
                ui.label(if house { tr("Этажей", "Floors") } else { tr("Уровней", "Levels") });
                let max = w.data.as_ref().map_or(10, |d| if shell { d.books[w.theme - 1].shell.floors_max() } else if house { if d.stairs.is_empty() { 1 } else { 5 } } else { d.max_levels(kit) });
                if max > 1 {
                    let mut n = w.p.levels as i32;
                    num(ui, &mut n, 1..=max as i32);
                    w.p.levels = n.clamp(1, max as i32) as usize;
                } else {
                    w.p.levels = 1;
                    ui.label(tr("1 (в стиле нет лестниц и дверей между уровнями)", "1 (the style has no stairs or doors between levels)"));
                }
                ui.end_row();
            }
            ui.label(tr("Обстановка", "Furnishing"));
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut w.decor.lights, tr("Свет", "Lights"));
                    ui.checkbox(&mut w.decor.clutter, tr("Мебель и мелочи", "Furniture"));
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut w.decor.containers, tr("Контейнеры", "Containers"));
                    ui.checkbox(&mut w.decor.loot, tr("Предметы", "Items"));
                    ui.checkbox(&mut w.decor.creatures, tr("Существа", "Creatures"));
                });
            });
            ui.end_row();
            // какие существа: как в игре или набор стиля (нежить домов, вампиры кланов, даэдра)
            if w.decor.creatures && !kit.creature_sets.is_empty() {
                ui.label(tr("Существа", "Creatures"));
                ui.vertical(|ui| {
                    let all = w.levc.1.clone();
                    let label = |k: usize| if k == 0 { tr("Как в игре", "As in the game").to_string() } else { let cs = &kit.creature_sets[k - 1]; format!("{} ({})", cs.name(ru), cs.ids(&all, None).len()) };
                    let cur = label(w.crea.min(kit.creature_sets.len()));
                    let before = w.crea;
                    egui::ComboBox::from_id_salt("intgen_crea").width(260.).selected_text(cur).show_ui(ui, |ui| {
                        for k in 0..=kit.creature_sets.len() {
                            if k > 0 && kit.creature_sets[k - 1].ids(&all, None).is_empty() { continue; }
                            let l = label(k);
                            ui.selectable_value(&mut w.crea, k, l);
                        }
                    });
                    if w.crea != before { w.clan = 0; }
                    if let Some(cs) = w.crea.checked_sub(1).and_then(|k| kit.creature_sets.get(k)) {
                        let clans = cs.clans(&all);
                        if !clans.is_empty() {
                            let cl = |k: usize| if k == 0 { tr("Любой клан", "Any clan").to_string() } else { let c = &clans[k - 1]; let mut ch = c.chars(); ch.next().map(|f| f.to_uppercase().chain(ch).collect()).unwrap_or_default() };
                            let cur = cl(w.clan.min(clans.len()));
                            egui::ComboBox::from_id_salt("intgen_clan").width(260.).selected_text(cur).show_ui(ui, |ui| {
                                for k in 0..=clans.len() { let l = cl(k); ui.selectable_value(&mut w.clan, k, l); }
                            });
                        }
                    }
                });
                ui.end_row();
            }
            if kit.water_of(w.theme) {
                ui.label(tr("Вода", "Water"));
                ui.checkbox(&mut w.water, tr("Затопить ячейку", "Flood the cell"));
                ui.end_row();
            }
            ui.label(tr("Плотность", "Density"));
            slide(ui, &mut w.decor.density, 0.0..=1.0);
            ui.end_row();
            ui.label(tr("Вариант", "Variant"));
            ui.horizontal(|ui| {
                spin(ui, &mut w.p.seed, 0..=u32::MAX as u64, 1.0);
                if ui.button(tr("Ещё вариант", "Another variant")).clicked() {
                    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
                    w.p.seed = Rng::new(t ^ w.p.seed).next_u64() % 1_000_000;
                }
            });
            ui.end_row();
            ui.label(tr("Где поставить", "Place"));
            ui.vertical(|ui| {
                ui.radio_value(&mut w.at_camera, true, tr("Под камерой", "Under the camera"));
                ui.radio_value(&mut w.at_camera, false, tr("В начале координат ячейки", "At the cell origin"));
            });
            ui.end_row();
        });
    }

    /// план по текущим параметрам (пересчитывается, когда параметры меняются)
    fn interior_plan(w: &mut GenWin, kit: &KitDef) {
        let Some(data) = &w.data else { return };
        let mut p = w.p.clone();
        let house = w.is_house(kit);
        (p.block, p.aisle) = kit.theme(w.theme).filter(|_| house).map_or((false, false), |t| (t.block, t.aisle));
        p.jail = kit.theme(w.theme).filter(|_| kit.house_of(w.theme).is_some()).and_then(|t| t.jail.clone());
        if p.mode == Mode::Room && !house { p.w = w.room_w; p.h = w.room_h; p.levels = 1; }
        if kit.one_level { p.levels = 1; }
        let key = format!("{}|{}|{:?}|{}", kit.key, if house { w.theme } else { 0 }, p, format_args!("{}/{}/{house}", kit.halls_of(w.theme), kit.chambers_of(w.theme)));
        if w.plan.as_ref().is_some_and(|(k, _)| *k == key) { return; }
        let r = if data.count() == 0 { Err("none".to_string()) }
            else if kit.free {
                let per_level: Vec<usize> = if p.levels > 1 { p.level_count.iter().take(p.levels).copied().collect() } else { vec![] };
                let count = if per_level.len() == p.levels && p.levels > 1 { per_level.iter().sum() } else { p.count };
                let fp = FreeParams { count, levels: p.levels, branch: p.twist * 0.6, dead_ends: p.dead_ends, seed: p.seed, per_level, room: p.mode == Mode::Room, room_size: [w.room_w.max(2) as usize, w.room_h.max(2) as usize, p.room_min.max(2) as usize, p.room_max.max(2) as usize] };
                let wide = themed_pieces(kit, w.theme, &data.free);
                free_generate(&fp, wide.as_deref().unwrap_or(&data.free), &data.joints, kit).map(Plan::Free)
            } else if w.is_shell(kit) {
                let defs = &kit.themes[w.theme - 1].shells;
                data.books[w.theme - 1].shell.plan(defs, &data.models, p.levels, p.seed).map(Plan::Shell).ok_or_else(|| "none".to_string())
            } else if house { generate_house(&p, &data.pieces, &data.stairs, kit.step).map(Plan::Grid) } else { generate_levels(&p, &data.pieces, &data.stairs, kit).map(Plan::Grid) };
        w.plan = Some((key, r));
    }

    fn interior_preview(ui: &mut Ui, w: &mut GenWin, kit: &KitDef) {
        Self::interior_plan(w, kit);
        let Some(data) = &w.data else { return };
        let n_levels = match &w.plan { Some((_, Ok(Plan::Grid(g)))) => g.levels.len(), Some((_, Ok(Plan::Free(f)))) => f.levels, Some((_, Ok(Plan::Shell(s)))) => s.cells.len(), _ => 1 };
        w.view_level = w.view_level.min(n_levels.saturating_sub(1));
        // переключатель уровней — только если их несколько, по кнопке на уровень
        if n_levels > 1 {
            ui.horizontal(|ui| {
                ui.label(tr("Уровень", "Level"));
                for k in 0..n_levels {
                    if ui.selectable_label(w.view_level == k, (k + 1).to_string()).clicked() { w.view_level = k; }
                }
            });
        }
        // под схемой — сводка и подпись цветов (до четырёх строк)
        let size = ui.available_width().min(ui.available_height() - 110.).clamp(240., 560.);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, Color32::from_gray(28));
        let green = Color32::from_rgb(90, 220, 110);
        let red = Color32::from_rgb(220, 70, 60);
        let yellow = Color32::from_rgb(235, 200, 60);
        let blue = Color32::from_rgb(90, 150, 240);
        let ru = super::i18n::is_ru();
        match &w.plan {
            Some((_, Ok(Plan::Grid(g)))) => {
                let k = w.view_level;
                let (l, _) = &g.levels[k];
                let c = (size - 16.) / (l.w.max(l.h) as f32 + 1.0);
                let origin = rect.center() - egui::vec2(l.w as f32 * c / 2., -(l.h as f32) * c / 2.);
                let at = |x: i32, y: i32| egui::pos2(origin.x + (x as f32 + 0.5) * c, origin.y - (y as f32 + 0.5) * c);
                let room = Color32::from_rgb(150, 135, 105);
                let hall = Color32::from_rgb(110, 115, 125);
                let mark = |x: i32, y: i32, d: usize, col: Color32| {
                    let ctr = at(x, y);
                    let (dx, dy) = DIRS[d];
                    let mid = egui::pos2(ctr.x + dx as f32 * c / 2., ctr.y - dy as f32 * c / 2.);
                    let half = if dx != 0 { egui::vec2(c * 0.06, c * 0.22) } else { egui::vec2(c * 0.22, c * 0.06) };
                    painter.rect_filled(egui::Rect::from_center_size(mid, half * 2.0), 0.0, col);
                };
                for (x, y) in l.used() {
                    let cell = l.at(x, y);
                    let ctr = at(x, y);
                    if cell.room.is_some() {
                        painter.rect_filled(egui::Rect::from_center_size(ctr, egui::vec2(c + 1.0, c + 1.0)), 0.0, room);
                    } else {
                        let kk = c * 0.36;
                        painter.rect_filled(egui::Rect::from_center_size(ctr, egui::vec2(kk, kk)), 0.0, hall);
                        for (d, (dx, dy)) in DIRS.iter().enumerate() {
                            if cell.link[d] == Req::Wall { continue; }
                            let end = egui::pos2(ctr.x + *dx as f32 * c / 2., ctr.y - *dy as f32 * c / 2.);
                            painter.line_segment([ctr, end], Stroke::new(kk, hall));
                        }
                    }
                    for d in 0..4 {
                        let exit = l.exit == Some((x, y, d));
                        if cell.door[d] || exit { mark(x, y, d, if exit { green } else { red }); }
                    }
                }
                // перегородки внутри комнат
                for (x, y) in l.used() {
                    for d in (0..2).filter(|&d| l.at(x, y).part[d]) {
                        let (dx, dy) = (DIRS[d].0 as f32, DIRS[d].1 as f32);
                        let m = at(x, y) + egui::vec2(dx, -dy) * (c / 2.0);
                        let side = egui::vec2(dy, dx) * (c / 2.0);
                        painter.line_segment([m - side, m + side], Stroke::new((c * 0.06).max(2.0), egui::Color32::from_gray(28)));
                    }
                }
                // переходы на соседние уровни: лестница — жёлтым, дверь — синим
                let link = if g.stair.is_some() { yellow } else { blue };
                if k + 1 < g.levels.len() { let (x, y, d) = g.links[k].0; mark(x, y, d, link); }
                if k > 0 { let (x, y, d) = g.links[k - 1].1; mark(x, y, d, link); }
                let n_rooms: usize = g.levels.iter().map(|(l, _)| l.rooms.len()).sum();
                let n_cells: usize = g.levels.iter().map(|(l, _)| l.used().count()).sum();
                let want = if w.p.mode == Mode::Room { 1 } else { (0..g.levels.len()).map(|k| w.p.level_rooms.get(k).copied().unwrap_or(w.p.rooms)).sum() };
                let rooms = if n_rooms < want { if ru { format!("комнат: {n_rooms} из {want} (больше не поместилось — увеличь сетку или уменьши комнаты)") } else { format!("rooms: {n_rooms} of {want} (no room for more: enlarge the grid or shrink the rooms)") } }
                    else if ru { format!("комнат: {n_rooms}") } else { format!("rooms: {n_rooms}") };
                ui.label(if ru { format!("Клеток: {n_cells}, {rooms}.") } else { format!("Cells: {n_cells}, {rooms}.") });
                ui.weak(if ru { "Зелёный — выход, красный — двери, тёмная линия — перегородка, жёлтый — лестница на соседний уровень, синий — дверь на соседний уровень." } else { "Green is the exit, red are doors, a dark line is a partition, yellow is the stair to the next level, blue is the door to the next level." });
            }
            Some((_, Ok(Plan::Free(f)))) => {
                let k = w.view_level;
                let pieces = &data.free;
                let on_level = |p: &FPlace| p.level == k || (pieces[p.piece].is_stair() && p.level + 1 == k);
                // рамка по полу деталей (габарит NIF у входов пещер много больше пола и уводил схему в угол)
                let mut fb: Option<([f32; 2], [f32; 2])> = None;
                for (_, p) in f.alive() {
                    if !on_level(p) { continue; }
                    for fl in &pieces[p.piece].floor {
                        let v = rot_cw([(fl.0 as f32 + 0.5) * FLOOR_CELL, (fl.1 as f32 + 0.5) * FLOOR_CELL, 0.0], p.q);
                        let (x, y) = (p.pos[0] + v[0], p.pos[1] + v[1]);
                        fb = Some(match fb { None => ([x, y], [x, y]), Some((lo, hi)) => ([lo[0].min(x), lo[1].min(y)], [hi[0].max(x), hi[1].max(y)]) });
                    }
                }
                if let Some((lo, hi)) = fb.or_else(|| free_bounds(f, pieces, Some(k))) {
                    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.0);
                    let sc = (size - 16.) / span;
                    let mid = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
                    let to = |x: f32, y: f32| egui::pos2(rect.center().x + (x - mid[0]) * sc, rect.center().y - (y - mid[1]) * sc);
                    let cell = (FLOOR_CELL * sc).max(1.0) + 0.5;
                    for (_, p) in f.alive() {
                        if !on_level(p) { continue; }
                        // выход наружу (деталь входа пещеры) — зелёным
                        let is_exit = kit.start.iter().any(|pt| pat_match(pt, &pieces[p.piece].id));
                        let col = if is_exit { Color32::from_rgb(70, 170, 90) } else if pieces[p.piece].is_stair() { Color32::from_rgb(170, 150, 90) } else { Color32::from_rgb(150, 135, 105) };
                        for fl in &pieces[p.piece].floor {
                            let v = rot_cw([(fl.0 as f32 + 0.5) * FLOOR_CELL, (fl.1 as f32 + 0.5) * FLOOR_CELL, 0.0], p.q);
                            painter.rect_filled(egui::Rect::from_center_size(to(p.pos[0] + v[0], p.pos[1] + v[1]), egui::vec2(cell, cell)), 0.0, col);
                        }
                    }
                    let dot = |s: &Socket, col: Color32| { painter.circle_filled(to(s.pos[0], s.pos[1]), 4.0, col); };
                    if let Some((a, s)) = f.exit { if on_level(&f.placed[a]) { dot(&world_socket(pieces, &f.placed[a], s), green); } }
                    for &(a, s) in &f.plugs { if on_level(&f.placed[a]) { dot(&world_socket(pieces, &f.placed[a], s), red); } }
                    for &((a, sa), (b, sb)) in &f.links {
                        if f.placed[a].level == k { dot(&world_socket(pieces, &f.placed[a], sa), blue); }
                        if b != usize::MAX && f.placed[b].level == k { dot(&world_socket(pieces, &f.placed[b], sb), blue); }
                    }
                    // лестницы и спуски — жёлтой рамкой
                    for (_, p) in f.alive() {
                        if !pieces[p.piece].is_stair() || !on_level(p) { continue; }
                        let one = FreePlan { placed: vec![FPlace { removed: false, ..p.clone() }], levels: 1, ..Default::default() };
                        if let Some((a, b)) = free_bounds(&one, pieces, None) { painter.rect_stroke(egui::Rect::from_two_pos(to(a[0], a[1]), to(b[0], b[1])), 0.0, Stroke::new(1.5f32, yellow), egui::StrokeKind::Inside); }
                    }
                }
                let n = f.alive().count();
                // концевые детали (одним проёмом) закрывают ветки после набора размера, их считаем отдельно
                let ends = f.alive().filter(|(_, p)| pieces[p.piece].sockets.len() == 1).count();
                ui.label(if ru { format!("Деталей: {n}, из них концевых: {ends}, уровней: {}.", f.levels) } else { format!("Pieces: {n}, end pieces among them: {ends}, levels: {}.", f.levels) });
                ui.weak(if ru { "Зелёный — выход, красный — заглушки, жёлтая рамка — лестница или спуск, синий — дверь на соседний уровень." } else { "Green is the exit, red are plugs, the yellow frame is a stair or slope, blue is the door to the next level." });
            }
            Some((_, Ok(Plan::Shell(s)))) => {
                let all = s.cells.iter().flatten().chain(&s.door);
                let (lo, hi) = all.fold(([f32::MAX; 2], [f32::MIN; 2]), |a, p| ([a.0[0].min(p[0]), a.0[1].min(p[1])], [a.1[0].max(p[0]), a.1[1].max(p[1])]));
                let sc = (size - 32.) / (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.0);
                let to = |p: [f32; 2]| egui::pos2(rect.center().x + (p[0] - (lo[0] + hi[0]) / 2.) * sc, rect.center().y - (p[1] - (lo[1] + hi[1]) / 2.) * sc);
                let c = 16.0 * sc + 0.5;
                for p in s.cells.get(w.view_level).into_iter().flatten() { painter.rect_filled(egui::Rect::from_center_size(to(*p), egui::vec2(c, c)), 0.0, Color32::from_rgb(150, 135, 105)); }
                if let Some(d) = s.door.filter(|_| w.view_level == 0) { painter.rect_filled(egui::Rect::from_center_size(to(d), egui::vec2(100. * sc, 20. * sc)), 0.0, green); }
                if let Some(d) = s.stair.filter(|_| s.cells.len() > 1) { painter.circle_filled(to(d), 5.0, yellow); }
                ui.label(if ru { format!("Готовый корпус из игры, этажей: {}. Обстановка собирается заново.", s.cells.len()) } else { format!("A ready building shell from the game, floors: {}. The furnishing is put together anew.", s.cells.len()) });
                ui.weak(tr("Зелёный — выход, жёлтый — лестница на соседний этаж.", "Green is the exit, yellow is the stair to the next floor."));
            }
            Some((_, Err(e))) => {
                let text = if e == "none" { tr("В загруженных файлах нет деталей этого стиля (или их NIF не найдены).", "The loaded files have no pieces of this style (or their NIFs are missing).") } else { err_text(e) };
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.), Color32::from_gray(200));
            }
            None => {}
        }
    }

    /// объекты по текущему плану (без постановки); `origin` — где встаёт начало
    fn interior_places(w: &GenWin, kit: &KitDef, origin: V3) -> Vec<Place> {
        let mut v = Self::interior_places0(w, kit, origin);
        Self::interior_creatures(w, kit, &mut v);
        v
    }

    /// существа обстановки — из выбранного набора (места — те же, что у существ в ячейках игры)
    fn interior_creatures(w: &GenWin, kit: &KitDef, v: &mut [Place]) {
        let Some(data) = &w.data else { return };
        let Some(cs) = w.crea.checked_sub(1).and_then(|k| kit.creature_sets.get(k)) else { return };
        let clans = cs.clans(&w.levc.1);
        let clan = w.clan.checked_sub(1).and_then(|k| clans.get(k)).map(|s| s.as_str());
        let ids = cs.ids(&w.levc.1, clan);
        if ids.is_empty() { return; }
        let mut rng = Rng::new(w.p.seed ^ 0xC4EA_7u64);
        for p in v.iter_mut().filter(|p| p.kind == PlaceKind::Decor && matches!(data.tags.get(&p.id), Some(b"CREA" | b"LEVC") | Some(b"NPC_"))) {
            p.id = ids[rng.below(ids.len())].clone();
        }
    }

    fn interior_places0(w: &GenWin, kit: &KitDef, origin: V3) -> Vec<Place> {
        let (Some((_, Ok(plan))), Some(data)) = (&w.plan, &w.data) else { return vec![] };
        match plan {
            Plan::Grid(g) => {
                let mut v = build_levels(g, &data.pieces, &data.stairs, kit, origin, w.doors || g.house || w.p.mode == Mode::Room);
                if kit.house_of(w.theme).is_some() { let add = furnish_house(g, &data.pieces, kit, &data.books[w.theme - 1], &data.models, &v, &w.decor, origin, w.p.seed); v.extend(add); }
                else { v.extend(decorate_levels(g, &data.pieces, kit, data.decor_of(w.theme), &w.decor, origin, w.p.seed)); }
                Self::interior_settle(data, kit, v)
            }
            Plan::Shell(s) => {
                // вещи стоят там же, где в игре, и опора у них своя: проверка опоры здесь только сняла бы лишнее
                data.books[w.theme - 1].shell.build(&kit.themes[w.theme - 1].shells, s, &data.models, &w.decor, origin, w.p.seed)
            }
            Plan::Free(f) => {
                let mut v = free_build(f, &data.free, kit, origin);
                v.extend(Self::interior_lived(data, kit, f, w.theme, &w.decor, origin, w.p.seed));
                let att = attach_decor(&v, data.decor_of(w.theme), &w.decor, w.p.seed, kit);
                v.extend(att);
                if w.decor.clutter { v.extend(free_centers(f, &data.free, kit, origin, w.p.seed)); }
                if w.decor.clutter { v.extend(free_scatter(f, &data.free, kit.scatter_of(w.theme), &data.models, origin, w.decor.density, w.p.seed)); }
                let mut v = Self::interior_settle(data, kit, v);
                Self::interior_fill(data, kit, f, w.theme, &w.decor, origin, w.p.seed, &mut v);
                v
            }
        }
    }

    /// обстановка по снимкам игры; в темах с жильём (`theme_camp`) — ещё и оно, на освобождённом от снимков месте
    fn interior_lived(data: &KitData, kit: &KitDef, f: &FreePlan, theme: usize, o: &DecorOpts, origin: V3, seed: u64) -> Vec<Place> {
        let decor = data.decor_of(theme);
        let mut v = decorate_spots_kit(&free_spots(f, &data.free, origin), decor, o, seed, kit);
        let camp = free_camps(f, &data.free, &decor.camps, kit, &data.models, &|c| o.allows(c), origin, seed, kit.camps_of(theme));
        let bx = |p: &Place| data.models.get(&p.id).filter(|g| !g.is_empty()).map_or((p.pos, p.pos), |g| world_box(g, p.pos, p.rot, p.sc));
        // второго алтаря или второй кровати рядом с перенесённым целиком местом не нужно: из снимков они уходят вместе
        // со всем, что вокруг них
        for (anchor, radius) in kit.camps_of(theme) {
            if !camp.iter().any(|p| anchor.iter().any(|a| pat_match(a, &p.id))) { continue; }
            let twins: Vec<V3> = v.iter().filter(|p| anchor.iter().any(|a| pat_match(a, &p.id))).map(|p| p.pos).collect();
            v.retain(|p| cave_rock(&p.id) || crystal(&p.id) || !twins.iter().any(|t| (t[0] - p.pos[0]).hypot(t[1] - p.pos[1]) < radius * 0.7 && (t[2] - p.pos[2]).abs() < 250.0));
        }
        // колокола из снимка, оставшиеся без рамы, тоже: свои пришли вместе с местом
        let acts: std::collections::HashSet<&str> = camp.iter().filter(|p| data.tags.get(&p.id).is_some_and(|t| t == b"ACTI")).map(|p| p.id.as_str()).collect();
        v.retain(|p| !acts.contains(p.id.as_str()));
        for k in 0..kit.camps_of(theme).len() {
            let (lo, hi) = camp.iter().filter(|p| p.grp == CAMP_GRP + k as u32).map(bx).fold(([f32::MAX; 3], [f32::MIN; 3]), |a, b| (std::array::from_fn(|k| a.0[k].min(b.0[k])), std::array::from_fn(|k| a.1[k].max(b.1[k]))));
            v.retain(|p| { let (a, b) = bx(p); !(0..3).all(|k| a[k] < hi[k] && b[k] > lo[k]) });
        }
        v.extend(camp);
        // кладки: яйца и свечение из снимков (обрезки чужих кладок) заменяются своими, целыми
        let nests = kit.nests_of(theme);
        if !nests.is_empty() {
            v.retain(|p| !nests.iter().any(|n| n.ids.contains(&p.id) || n.light == p.id || n.keeper == p.id));
            let busy: Vec<(V3, V3)> = v.iter().map(bx).filter(|b| b.1[2] > b.0[2] + 8.0).collect();
            v.extend(free_nests(f, &data.free, nests, &busy, &data.models, origin, o.density, o.creatures, o.lights, seed).into_iter().filter(|p| data.tags.get(&p.id).and_then(cat_of).is_some_and(|c| o.allows(c))));
        }
        // и лозы: у снимка свод был свой, а здесь каждая должна дотянуться до здешнего
        let hang = kit.hang_of(theme);
        v.retain(|p| !hang.iter().any(|h| h.0.contains(&p.id)));
        if o.clutter { let add = free_hang(f, &data.free, kit, kit.hang_of(theme), &data.models, &v, origin, o.density, seed); v.extend(add); }
        // водоросли и ракушки сажаются заново по всему полу (interior_fill)
        v.retain(|p| !kit.meadow_of(theme).iter().any(|m| m.0.contains(&p.id)));
        // жилы и рельсы: обрывки из снимков заменяются своими, целыми
        let veins = kit.veins_of(theme);
        if !veins.is_empty() {
            v.retain(|p| !veins.iter().any(|n| n.ids.contains(&p.id) || n.light == p.id));
            // склад ящиков в шахте один: снимок зала со складом иначе повторяется в каждом таком же зале
            let boxed = |p: &Place| p.id.contains("crate") || p.id.contains("barrel");
            let mut stock: std::collections::HashMap<u32, usize> = Default::default();
            for p in v.iter().filter(|p| boxed(p)) { *stock.entry(p.grp & !super::interior::TOP).or_default() += 1; }
            let main = stock.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|m| *m.0);
            v.retain(|p| { let g = p.grp & !super::interior::TOP; !boxed(p) || Some(g) == main || stock.get(&g).is_none_or(|n| *n < 4) });
            let add = free_veins(kit, f, &data.free, veins, &data.models, &v, origin, o.density, o.lights, seed);
            v.extend(add.into_iter().filter(|p| data.tags.get(&p.id).and_then(cat_of).is_some_and(|c| o.allows(c))));
        }
        if let Some(rail) = kit.rail_of(theme) {
            v.retain(|p| !p.id.starts_with("furn_rail"));
            if o.clutter && rail.ids.iter().all(|i| data.tags.contains_key(i)) { v.extend(free_rails(f, &data.free, rail, origin, seed)); }
        }
        v
    }

    /// тупики и залы пещер, оставшиеся пустыми после проверки, — предметами темы. Проверяется только добавленное:
    /// уже принятая обстановка не трогается
    #[allow(clippy::too_many_arguments)]
    fn interior_fill(data: &KitData, kit: &KitDef, f: &FreePlan, theme: usize, o: &DecorOpts, origin: V3, seed: u64, v: &mut Vec<Place>) {
        Self::interior_fill_ends(data, kit, f, theme, o, origin, seed, v);
        let add = free_meadow(f, &data.free, kit.meadow_of(theme), &data.models, v, origin, o.density, seed);
        v.extend(add.into_iter().filter(|p| data.tags.get(&p.id).and_then(cat_of).is_some_and(|c| o.allows(c))));
    }

    #[allow(clippy::too_many_arguments)]
    fn interior_fill_ends(data: &KitData, kit: &KitDef, f: &FreePlan, theme: usize, o: &DecorOpts, origin: V3, seed: u64, v: &mut Vec<Place>) {
        if !kit.cave { return; }
        let ok: Vec<String> = kit.fill_of(theme).iter().filter(|id| data.tags.get(*id).and_then(cat_of).is_some_and(|c| o.allows(c))).cloned().collect();
        // гроздья кристаллов: до четырёх попыток, без самого кристалла грозди нет
        let clusters: Vec<super::interior::Cluster> = kit.clusters_of(theme).iter().filter(|c| o.clutter && c.ids.iter().all(|i| data.tags.contains_key(i))).cloned().map(|mut c| { c.foot.retain(|i| data.tags.contains_key(i)); if !data.tags.contains_key(&c.light) { c.light.clear(); } c }).collect();
        for round in 0..4u32 {
            let add = free_clusters(f, &data.free, &clusters, &data.models, v, o.lights, origin, seed, round);
            if add.is_empty() { break; }
            let from = CLUSTER_GRP + (round << 20);
            let mut all = v.clone();
            all.extend(add);
            settle_kit(&mut all, &|id: &str| data.models.get(id).cloned(), &|id: &str| data.hold(id), Some(kit));
            let new: Vec<Place> = all.into_iter().filter(|p| p.kind == PlaceKind::Decor && (from..from + (1 << 20)).contains(&p.grp)).collect();
            let main: std::collections::HashSet<u32> = new.iter().filter(|p| clusters.iter().any(|c| c.ids.contains(&p.id))).map(|p| p.grp).collect();
            v.extend(new.into_iter().filter(|p| main.contains(&p.grp)));
        }
        // до восьми попыток: в тесном тупике проверка может убрать всё добавленное — тогда другие места и предметы
        let clutch = ok.len() == 1 && kit.nests_of(theme).iter().any(|n| n.ids.contains(&ok[0]));
        let sparse = !kit.veins_of(theme).is_empty();
        for round in 0..8u32 {
            let from = FILL_GRP + (round << 24);
            let add = free_fill(kit, f, &data.free, &ok, &data.models, &|id: &str| data.real(id), v, origin, seed, round, clutch, sparse);
            if add.is_empty() { return; }
            let mut all = v.clone();
            all.extend(add);
            settle_kit(&mut all, &|id: &str| data.models.get(id).cloned(), &|id: &str| data.hold(id), Some(kit));
            let mut new: Vec<Place> = all.into_iter().filter(|p| p.kind == PlaceKind::Decor && p.grp & super::interior::TOP == 0 && p.grp >= from).collect();
            // от кладки уцелело одно-два яйца — это уже не кладка
            if clutch { let near = new.iter().map(|p| new.iter().filter(|o| o.grp >> 4 == p.grp >> 4).count() >= 3).collect::<Vec<_>>(); let mut it = near.into_iter(); new.retain(|_| it.next().unwrap_or(true)); }
            v.extend(new);
        }
    }

    /// обстановка без висящих и наложенных предметов
    fn interior_settle(data: &KitData, kit: &KitDef, mut v: Vec<Place>) -> Vec<Place> {
        settle_kit(&mut v, &|id: &str| data.models.get(id).cloned(), &|id: &str| data.hold(id), Some(kit));
        v
    }

    /// пол начала плана относительно его точки (под камерой пол оказывается на уровне ног)
    fn interior_floor(w: &GenWin) -> f32 {
        let (Some((_, Ok(plan))), Some(data)) = (&w.plan, &w.data) else { return 0.0 };
        match plan {
            Plan::Grid(_) => grid_floor(&data.pieces),
            Plan::Shell(s) => { let b = &data.books[w.theme - 1].shell; b.skeletons.get(s.skeleton).and_then(|k| k.levels.first().copied()).unwrap_or(0.0) }
            Plan::Free(f) => f.placed.first().map_or(0.0, |p| data.free[p.piece].sockets.iter().map(|s| s.floor).fold(f32::MAX, f32::min) + p.pos[2]),
        }
    }

    fn interior_place(&mut self, w: &mut GenWin, kit: &KitDef) {
        if !matches!(&w.plan, Some((_, Ok(_)))) { return; }
        if self.active_or_new().is_none() { return; }
        let Some((cf, cr)) = self.r3.cell else { return };
        if self.r3.ext { return; }
        let floor = Self::interior_floor(w);
        // начало — на узле сетки привязки редактора (иначе детали потом не встают по сетке при правке)
        let st = if self.r3.snap_step >= 1.0 { self.r3.snap_step } else { 128.0 };
        let g = |v: f32| (v / st).round() * st;
        let origin: V3 = if w.at_camera {
            let c = self.r3.cam.pos;
            [g(c[0]), g(c[1]), g(c[2] - 96.0 - floor)]
        } else { [0.0, 0.0, g(-floor)] };
        let places = Self::interior_places(w, kit, origin);
        let cell_name = self.files[cf].recs[cr].id.clone();
        let cell = CellKey::Int(cell_name.to_lowercase());
        let mut ops = vec![];
        let mut skipped = 0usize;
        for pl in &places {
            let Some(tag) = self.win_placeable(&pl.id) else { skipped += 1; continue };
            let Ok(mut template) = serde_json::to_value(tes3::esp::Reference::default()) else { continue };
            template["id"] = Value::String(pl.id.clone());
            template["temporary"] = Value::Bool(!matches!(&tag, b"NPC_" | b"CREA") && pl.dest.is_none());
            if let Some((p, r)) = pl.dest {
                template["destination"] = json!({ "translation": [p[0], p[1], p[2]], "rotation": [r[0], r[1], r[2]], "cell": cell_name });
            }
            ops.push(EOp::Add { template, cell: cell.clone(), pos: pl.pos, rot: pl.rot, sc: pl.sc });
        }
        let n = ops.len();
        if w.water && kit.water_of(w.theme) {
            let top = w.data.as_ref().map_or(f32::MIN, |d| places.iter().filter(|p| p.kind == PlaceKind::Piece).filter_map(|p| d.models.get(&p.id).map(|g| world_box(g, p.pos, p.rot, p.sc).1[2])).fold(f32::MIN, f32::max));
            if top > f32::MIN { ops.push(EOp::Water { cell: cell.clone(), height: (top / 16.0).ceil() * 16.0 }); }
        }
        self.r3_commit(ops);
        self.cv_gen = u64::MAX;
        self.cv_refcache.clear();
        w.notice = if super::i18n::is_ru() { format!("Поставлено объектов: {n}{}. Отменить всё — Ctrl+Z.", if skipped > 0 { format!(" (пропущено без записи: {skipped})") } else { String::new() }) }
            else { format!("Objects placed: {n}{}. Undo all with Ctrl+Z.", if skipped > 0 { format!(" (skipped, no record: {skipped})") } else { String::new() }) };
        self.log(&w.notice.clone());
    }
}

#[cfg(test)]
#[path = "intshot.rs"]
mod intshot;

#[cfg(test)]
#[path = "intaudit.rs"]
mod intaudit;

#[cfg(test)]
mod tests {
    use super::*;
    use mfrcs::core::PluginFile;

    /// настоящий Morrowind.esm и NIF: окно рисуется, генерация ставит детали, рамы, двери и обстановку
    /// в ячейку активного плагина одним шагом отмены
    #[test]
    #[ignore = "нужны Morrowind.esm и NIF (MFRCS_GAME — папка с Data Files)"]
    fn generator_places_a_dungeon_into_the_open_cell_and_undoes_it() {
        use serde_json::json;
        let game = std::path::PathBuf::from(std::env::var("MFRCS_GAME").unwrap());
        let data = game.join("Data Files");
        let mut app = super::super::audit_tests::app();
        app.assets = super::super::assets::Assets::new(game.clone());
        let mw = PluginFile::open(data.join("Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap();
        let mut h = vec![0u8; 300]; h[..4].copy_from_slice(&1.3f32.to_le_bytes());
        let mut body = b"HEDR".to_vec(); body.extend(300u32.to_le_bytes()); body.extend(h);
        body.extend(b"MAST"); body.extend(14u32.to_le_bytes()); body.extend(b"Morrowind.esm\0");
        body.extend(b"DATA"); body.extend(8u32.to_le_bytes()); body.extend((std::fs::metadata(data.join("Morrowind.esm")).unwrap().len()).to_le_bytes());
        let mut bytes = b"TES3".to_vec(); bytes.extend((body.len() as u32).to_le_bytes()); bytes.extend([0; 8]); bytes.extend(body);
        app.files = vec![mw, PluginFile::from_bytes("gen.esp", bytes, Some("windows-1251")).unwrap()];
        app.active = Some(1);
        app.new_plugin = false;
        app.rebuild();
        let (cf, cr) = app.insert_value(*b"CELL", json!({"type": "Cell", "flags": "", "name": "Gen Test", "data": {"flags": "IS_INTERIOR", "grid": [0, 0]}, "references": []})).unwrap();
        app.r3.cell = Some((cf, cr));
        app.r3.ext = false;
        app.r3.cam.pos = [0.0, 0.0, 100.0];
        let refs = |app: &App| -> Vec<Value> {
            let (f, r) = app.files.iter().enumerate().flat_map(|(fi, f)| (0..f.recs.len()).map(move |ri| (fi, ri))).filter(|&(fi, ri)| fi == 1 && app.files[fi].recs[ri].tag == *b"CELL").last().unwrap();
            app.files[f].record_json(r).unwrap()["references"].as_array().cloned().unwrap_or_default()
        };
        let mut w = GenWin::default();
        let ctx = eframe::egui::Context::default();
        for k in 0..w.kits.len() {
            w.kit = k;
            w.p = Params { seed: 5 + k as u64, w: 7, h: 7, rooms: 2, levels: 1 + (k + 1) % 3, count: 20, ..Default::default() };
            w.decor = DecorOpts { creatures: true, loot: true, ..Default::default() };
            // окно рисуется (детали разбираются при первом показе, схема — по параметрам)
            // стиль разбирается по шагам (кадр за кадром, с полосой прогресса), потом рисуется окно с планом
            let mut frames = 0;
            loop {
                let _ = ctx.run(Default::default(), |ctx| { eframe::egui::CentralPanel::default().show(ctx, |ui| { app.interior_dialog(ui, &mut w); }); });
                frames += 1;
                if w.data.is_some() && w.plan.is_some() || frames > 5000 { break; }
            }
            if k == 0 { assert!(frames > 2, "разбор стиля должен идти по шагам, кадров {frames}"); }
            let kit = w.kits[k].clone();
            let data = w.data.as_ref().unwrap();
            if data.count() == 0 { continue; }
            if data.max_levels(&kit) == 1 && w.p.levels > 1 { eprintln!("{}: один уровень (нет лестниц)", kit.key); }
            let snaps = data.decor_of(0).snapshots();
            let lsn = data.decor_of(0).by_piece.values().flatten().filter(|s| s.iter().any(|i| i.cat == crate::app::interior::Cat::Light)).count();
            assert!(data.count() >= 5, "{}: {}", kit.key, data.count());
            let Some((_, Ok(_))) = &w.plan else { panic!("{}: нет раскладки {:?}", kit.key, w.plan.as_ref().map(|p| p.1.as_ref().err())) };
            let expect = App::interior_places(&w, &kit, [0.0; 3]).iter().filter(|p| app.win_placeable(&p.id).is_some()).count();
            assert!(expect > 0, "{}: пустая постановка", kit.key);
            let links = App::interior_places(&w, &kit, [0.0; 3]).iter().filter(|p| p.dest.is_some()).count();
            // набор существ: все существа обстановки — из выбранного набора (вампиры клана)
            if let Some(vi) = kit.creature_sets.iter().position(|c| c.key == "vampire") {
                w.crea = vi + 1;
                let clans = kit.creature_sets[vi].clans(&w.levc.1);
                w.clan = clans.iter().position(|c| c == "quarra").map_or(0, |i| i + 1);
                let v = App::interior_places(&w, &kit, [0.0; 3]);
                let data = w.data.as_ref().unwrap();
                let crea: Vec<&str> = v.iter().filter(|p| p.kind == PlaceKind::Decor && (p.id.starts_with("in_tomb_") || matches!(data.tags.get(&p.id), Some(b"CREA" | b"LEVC")))).map(|p| p.id.as_str()).collect();
                assert!(!crea.is_empty() && crea.iter().all(|c| *c == "in_tomb_vampire_quarra"), "{}: существа {crea:?}", kit.key);
                w.crea = 0;
                w.clan = 0;
            }
            let before = refs(&app).len();
            let sig = app.intgen_sig();
            app.interior_place(&mut w, &kit);
            // поставленный интерьер не заставляет разбирать стиль заново (и не сбрасывает выбор существ)
            assert_eq!(app.intgen_sig(), sig, "{}: стиль разбирался бы заново после постановки", kit.key);
            let after = refs(&app);
            assert_eq!(after.len() - before, expect, "{}: {}", kit.key, w.notice);
            assert!(after.iter().all(|r| r["temporary"].as_bool().is_some()));
            // пол под камерой: детали стоят на высоте камера − 96 − пол стиля
            let ids: std::collections::HashSet<String> = after.iter().filter_map(|r| r["id"].as_str().map(str::to_lowercase)).collect();
            assert!(kit.door.as_ref().is_none_or(|d| ids.contains(&d.0) || app.win_placeable(&d.0).is_none()), "{}: нет двери", kit.key);
            assert!(snaps == 0 || lsn == 0 || ids.iter().any(|i| i.starts_with("light")), "{}: нет света", kit.key);
            assert_eq!(after.iter().filter(|r| r["destination"].is_object()).count(), links, "{}: двери-переходы", kit.key);
            eprintln!("{}: уровней {}, объектов {}, переходов {links}", kit.key, w.p.levels, after.len() - before);
            app.do_undo();
            assert_eq!(refs(&app).len(), before, "{}: отмена одним шагом", kit.key);
        }
    }

    /// проверка готовых интерьеров: висящие и наложенные предметы, стыки деталей не как в игре.
    /// MFRCS_CHECK_ESP — плагин с ячейками генератора (иначе проверяются свежие сборки всех стилей)
    #[test]
    #[ignore = "нужны Morrowind.esm и NIF (MFRCS_GAME — папка с Data Files)"]
    fn audit_generated_interiors() {
        use std::collections::HashMap;
        let game = std::path::PathBuf::from(std::env::var("MFRCS_GAME").unwrap());
        let data = game.join("Data Files");
        let mut app = super::super::audit_tests::app();
        app.assets = super::super::assets::Assets::new(game.clone());
        let mw = PluginFile::open(data.join("Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap();
        let esp = std::env::var("MFRCS_CHECK_ESP").ok();
        app.files = vec![mw];
        if let Some(e) = &esp { app.files.push(PluginFile::open(e, Some("windows-1251")).unwrap()); }
        app.rebuild();
        let mut kits = parse_kits(DEFAULT_KITS);
        // только перечисленные стили: части аудита можно гонять одновременно
        if let Ok(only) = std::env::var("MFRCS_KIT") { let only: Vec<&str> = only.split(',').collect(); kits.retain(|k| only.contains(&k.key.as_str())); }
        let mut cache: HashMap<String, Option<Geom>> = HashMap::new();
        let mut datas: Vec<KitData> = vec![];
        let mut idx: CellIndex = None;
        for k in &kits { datas.push(app.interior_kit_data(k, &mut cache, &mut idx)); }
        let mut report = String::new();
        // стыки: пары деталей с проёмами друг против друга, сдвиг которых не совпал ни с одним стыком игры
        let seams = |d: &KitData, placed: &[(usize, V3, usize)]| -> (usize, usize) {
            let (mut bad, mut all) = (0, 0);
            for (i, a) in placed.iter().enumerate() {
                for b in placed.iter().skip(i + 1) {
                    let fa = FPlace { piece: a.0, q: a.2, pos: a.1, level: 0, parent: None, entry: None, removed: false };
                    let fb = FPlace { piece: b.0, q: b.2, pos: b.1, level: 0, parent: None, entry: None, removed: false };
                    for sa in 0..d.free[a.0].sockets.len() {
                        let wa = world_socket(&d.free, &fa, sa);
                        for sb in 0..d.free[b.0].sockets.len() {
                            let wb = world_socket(&d.free, &fb, sb);
                            if wb.side != (wa.side + 2) % 4 || (wa.pos[0] - wb.pos[0]).abs() > 48.0 || (wa.pos[1] - wb.pos[1]).abs() > 48.0 || (wa.floor - wb.floor).abs() > 32.0 { continue; }
                            all += 1;
                            let rel = super::super::interior::rot_cw([b.1[0] - a.1[0], b.1[1] - a.1[1], b.1[2] - a.1[2]], (4 - a.2) % 4);
                            let dq = (b.2 + 4 - a.2) % 4;
                            let ok = d.joints.m.get(&(a.0, sa)).is_some_and(|v| v.iter().any(|j| j.0 == b.0 && j.1 == sb && j.3 == dq && (0..3).all(|k| (j.2[k] - rel[k]).abs() <= 2.0)));
                            if !ok { bad += 1; }
                        }
                    }
                }
            }
            (bad, all)
        };
        let summary = |s: &super::super::intsettle::Settled| -> String {
            let top = |v: &Vec<String>| { let mut m: HashMap<&str, usize> = HashMap::new(); for x in v { *m.entry(x).or_default() += 1; } let mut l: Vec<_> = m.into_iter().collect(); l.sort_by(|a, b| b.1.cmp(&a.1)); l.iter().take(6).map(|(k, n)| format!("{k}×{n}")).collect::<Vec<_>>().join(", ") };
            format!("висят {} [{}]; наложены {} [{}]; ковры {}; опущено на пол {}; плашмя {:?}; снаружи {} [{}]; в стене {} [{}]", s.floating.len(), top(&s.floating), s.overlap.len(), top(&s.overlap), s.rugs.len(), s.dropped.len(), s.laid, s.outside.len(), top(&s.outside), s.in_wall.len(), top(&s.in_wall))
        };
        if esp.is_some() {
            let fi = 1;
            for ri in 0..app.files[fi].recs.len() {
                if app.files[fi].recs[ri].tag != *b"CELL" { continue; }
                let v = app.files[fi].record_json(ri).unwrap();
                let name = v["name"].as_str().unwrap_or("").to_string();
                let Some(refs) = v["references"].as_array() else { continue };
                if refs.is_empty() { continue; }
                let f3 = |x: &Value| -> V3 { let a = x.as_array(); let g = |k: usize| a.and_then(|a| a.get(k)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32; [g(0), g(1), g(2)] };
                let items: Vec<(String, V3, V3, f32)> = refs.iter().map(|r| (r["id"].as_str().unwrap_or("").to_lowercase(), f3(&r["translation"]), f3(&r["rotation"]), r["scale"].as_f64().unwrap_or(1.0) as f32)).collect();
                let (k, _) = kits.iter().enumerate().map(|(k, kit)| (k, items.iter().filter(|i| kit.wants(&i.0)).count())).max_by_key(|x| x.1).unwrap();
                let (kit, d) = (&kits[k], &datas[k]);
                let fixed = |id: &str| kit.wants(id) || kit.jamb.as_ref().is_some_and(|j| j.0 == id) || kit.door.as_ref().is_some_and(|j| j.0 == id) || kit.plug.iter().any(|p| p.0 == id) || kit.with.iter().any(|w| w.1.iter().any(|x| x == id));
                let mut places: Vec<Place> = items.iter().enumerate().map(|(n, i)| Place { id: i.0.clone(), pos: i.1, rot: i.2, sc: i.3, kind: if fixed(&i.0) { PlaceKind::Piece } else { PlaceKind::Decor }, dest: None, grp: n as u32 + 1 }).collect();
                let s = settle_kit(&mut places, &|id: &str| d.models.get(id).cloned(), &|id: &str| d.hold(id), Some(kit));
                let nomodel: Vec<&str> = items.iter().filter(|i| !fixed(&i.0) && !d.models.contains_key(&i.0)).map(|i| i.0.as_str()).collect();
                report += &format!("ячейка {name} ({}): объектов {} (без модели {}: {:?}); {}", kit.key, items.len(), nomodel.len(), &nomodel[..nomodel.len().min(5)], summary(&s));
                if kit.free {
                    let ix: HashMap<&str, usize> = d.free.iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect();
                    let placed: Vec<(usize, V3, usize)> = items.iter().filter_map(|i| Some((*ix.get(i.0.as_str())?, i.1, ((i.2[2] / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize))).collect();
                    let (bad, all) = seams(d, &placed);
                    report += &format!("; стыков не как в игре {bad} из {all}");
                }
                report += "\n";
            }
        } else {
            for (k, kit) in kits.iter().enumerate() {
                let d = &datas[k];
                if d.count() == 0 { continue; }
                let only = std::env::var("MFRCS_THEME").ok();
                for th in d.themes_of(kit).into_iter().filter(|&t| t == 0 || only.as_ref().is_none_or(|o| o.split(',').any(|o| o == kit.themes[t - 1].key))) {
                    let snaps = d.decor[th].snapshots();
                    let mut w = GenWin { kit: k, ..Default::default() };
                    w.kits = kits.clone();
                    w.theme = th;
                    w.p = Params { seed: 11 + parse_kits(DEFAULT_KITS).iter().position(|x| x.key == kit.key).unwrap_or(0) as u64, w: 9, h: 9, rooms: 3, levels: 1, count: if kit.count > 0 { kit.count } else { 30 }, ..Default::default() };
                    w.decor = DecorOpts { density: 0.8, loot: true, mult: kit.decor_mult.max(1), ..Default::default() };
                    w.data = Some(KitData { key: d.key.clone(), gen: d.gen, pieces: d.pieces.clone(), stairs: d.stairs.clone(), free: d.free.clone(), joints: d.joints.clone(), decor: d.decor.clone(), books: d.books.clone(), models: d.models.clone(), tags: d.tags.clone(), missing: vec![] });
                    App::interior_plan(&mut w, kit);
                    let Some((_, Ok(plan))) = &w.plan else { report += &format!("[{}] тема {th}: нет плана {:?}\n", kit.key, w.plan.as_ref().map(|p| p.1.as_ref().err())); continue };
                    let dd = w.data.as_ref().unwrap();
                    let mut raw = match plan {
                        Plan::Shell(x) => dd.books[th - 1].shell.build(&kit.themes[th - 1].shells, x, &dd.models, &w.decor, [0.0; 3], w.p.seed),
                        Plan::Grid(g) => { let mut v = build_levels(g, &dd.pieces, &dd.stairs, kit, [0.0; 3], true); if kit.house_of(th).is_some() { let add = furnish_house(g, &dd.pieces, kit, &dd.books[th - 1], &dd.models, &v, &w.decor, [0.0; 3], w.p.seed); v.extend(add); } else { v.extend(decorate_levels(g, &dd.pieces, kit, dd.decor_of(th), &w.decor, [0.0; 3], w.p.seed)); } v }
                        Plan::Free(f) => { let mut v = free_build(f, &dd.free, kit, [0.0; 3]); v.extend(App::interior_lived(dd, kit, f, th, &w.decor, [0.0; 3], w.p.seed)); v.extend(free_scatter(f, &dd.free, kit.scatter_of(th), &dd.models, [0.0; 3], w.decor.density, w.p.seed)); v }
                    };
                    let before = raw.iter().filter(|p| p.kind == PlaceKind::Decor).count();
                    // комнаты без обстановки (свет, существа и звуки не в счёт)
                    let empty_rooms = |raw: &[Place]| -> (usize, usize, Vec<String>) {
                        let rooms: Vec<(V3, V3, &str)> = raw.iter().filter(|p| p.kind == PlaceKind::Piece && p.id.contains("room") && !kit.with.iter().any(|w| w.1.contains(&p.id))).filter_map(|p| dd.models.get(&p.id).map(|g| { let (a, b) = world_box(g, p.pos, p.rot, p.sc); (a, b, p.id.as_str()) })).collect();
                        let real: Vec<V3> = raw.iter().filter(|p| p.kind == PlaceKind::Decor && dd.hold(&p.id) != Hold::Actor && !p.id.starts_with("light_") && !p.id.starts_with("sound_")).map(|p| p.pos).collect();
                        let empty: Vec<String> = rooms.iter().filter(|(a, b, _)| !real.iter().any(|p| (0..2).all(|k| p[k] >= a[k] && p[k] <= b[k]) && p[2] >= a[2] - 16.0 && p[2] <= b[2])).map(|r| r.2.to_string()).collect();
                        (empty.len(), rooms.len(), empty)
                    };
                    let empty0 = empty_rooms(&raw).0;
                    let nomodel = raw.iter().filter(|p| p.kind == PlaceKind::Decor && dd.hold(&p.id) != Hold::Actor && !dd.models.get(&p.id).is_some_and(|g| !g.is_empty())).count();
                    if nomodel > 0 { report += &format!("[{}] без модели {nomodel}\n", kit.key); }
                    let s = settle_kit(&mut raw, &|id: &str| dd.models.get(id).cloned(), &|id: &str| dd.hold(id), Some(kit));
                    if let Plan::Free(f) = plan {
                        let n = raw.len();
                        let t = std::time::Instant::now();
                        App::interior_fill(dd, kit, f, th, &w.decor, [0.0; 3], w.p.seed, &mut raw);
                        if raw.len() > n { report += &format!("[{}] наполнение тупиков и залов: +{}, {:.2} с\n", kit.key, raw.len() - n, t.elapsed().as_secs_f32()); }
                    }
                    if let (Plan::Free(f), true) = (plan, kit.cave) {
                        let (all, e) = empty_spots(kit, f, &dd.free, &raw, [0.0; 3], &|id: &str| dd.real(id));
                        report += &format!("[{}] пустых тупиков и залов {} из {all} {e:?}\n", kit.key, e.len());
                        let mut n: HashMap<&str, usize> = HashMap::new();
                        for p in raw.iter().filter(|p| p.kind == PlaceKind::Decor) { *n.entry(p.id.as_str()).or_default() += 1; }
                        let mut l: Vec<_> = n.into_iter().collect();
                        l.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
                        report += &format!("   состав: {}\n", l.iter().take(60).map(|(k, n)| format!("{k}×{n}")).collect::<Vec<_>>().join(", "));
                    }
                    let after = raw.iter().filter(|p| p.kind == PlaceKind::Decor).count();
                    let tname = if th == 0 { "любая".to_string() } else { kit.themes[th - 1].name_ru.clone() };
                    report += &format!("[{}] тема {tname}: снимков {snaps}, предметов {before} → {after}; {}", kit.key, summary(&s));
                    // повторная проверка готового: всё оставленное должно пройти её снова
                    let mut again = raw.clone();
                    let s2 = settle_kit(&mut again, &|id: &str| dd.models.get(id).cloned(), &|id: &str| dd.hold(id), Some(kit));
                    if s2.removed() > 0 { report += &format!("; ПОВТОРНО {}", summary(&s2)); }
                    if let Plan::Free(f) = plan {
                        let placed: Vec<(usize, V3, usize)> = f.alive().map(|(_, p)| (p.piece, p.pos, p.q)).collect();
                        let (bad, all) = seams(dd, &placed);
                        let exits = f.alive().filter(|(_, p)| kit.start.iter().any(|s| pat_match(s, &dd.free[p.piece].id))).count();
                        report += &format!("; стыков не как в игре {bad} из {all}; выходов {exits}");
                    }
                    // комнаты без обстановки после проверки (свет, существа и звуки не в счёт)
                    let er = empty_rooms(&raw);
                    report += &format!("; пустых комнат {} из {} (до проверки {}) {:?}", er.0, er.1, empty0, er.2);
                    report += "\n";
                    // три уровня: детали разных уровней не должны врезаться друг в друга
                    if th == 0 {
                        w.p.levels = 3;
                        w.p.rooms = 2;
                        w.plan = None;
                        App::interior_plan(&mut w, kit);
                        let dd = w.data.as_ref().unwrap();
                        match &w.plan {
                            Some((_, Ok(plan))) => {
                                let v = match plan { Plan::Grid(g) => build_levels(g, &dd.pieces, &dd.stairs, kit, [0.0; 3], true), Plan::Free(f) => free_build(f, &dd.free, kit, [0.0; 3]), Plan::Shell(_) => vec![] };
                                let bx: Vec<(V3, V3, &str)> = v.iter().filter(|p| p.kind == PlaceKind::Piece).filter_map(|p| dd.models.get(&p.id).map(|g| { let (a, b) = world_box(g, p.pos, p.rot, p.sc); (a, b, p.id.as_str()) })).collect();
                                let mut clash = vec![];
                                for i in 0..bx.len() { for j in i + 1..bx.len() {
                                    let o = (0..3).map(|k| (bx[i].1[k].min(bx[j].1[k]) - bx[i].0[k].max(bx[j].0[k])).max(0.0)).collect::<Vec<_>>();
                                    if o.iter().all(|&x| x > 48.0) && (bx[i].0[2] - bx[j].0[2]).abs() > 64.0 { clash.push(format!("{}~{}", bx[i].2, bx[j].2)); }
                                } }
                                let zs: Vec<f32> = match plan { Plan::Grid(g) => g.dz.clone(), Plan::Free(_) | Plan::Shell(_) => vec![] };
                                report += &format!("[{}] 3 уровня: деталей {}, наложений разных высот {} {:?}; высоты {:?}\n", kit.key, bx.len(), clash.len(), &clash[..clash.len().min(4)], zs);
                            }
                            other => report += &format!("[{}] 3 уровня: нет плана {:?}\n", kit.key, other.as_ref().map(|p| p.1.as_ref().err())),
                        }
                    }
                }
            }
        }
        if let Ok(o) = std::env::var("MFRCS_KIT_OUT") { std::fs::write(std::path::Path::new(&o).join("audit.txt"), &report).unwrap(); }
        println!("{report}");
    }

    /// все пещеры: спуски внутри уровня, дверь у выхода, порода родственной пещеры — в породе своей
    #[test]
    fn cave_kits_have_slopes_an_exit_door_and_their_own_rock() {
        let kits = parse_kits(DEFAULT_KITS);
        let caves: Vec<&KitDef> = kits.iter().filter(|k| k.cave).collect();
        assert_eq!(caves.len(), 5);
        for k in &caves {
            assert!(k.slopes && k.count > 0 && k.descend > 0.0, "{}", k.key);
            assert!(k.mount.iter().any(|m| m.0 == k.start[0] && m.1[0].0 == "ex_cave_door_01"), "{}", k.key);
        }
        let mold = caves.iter().find(|k| k.key == "moldcave").unwrap();
        assert_eq!(mold.local_rock("in_lava_rock_03").as_deref(), Some("in_mold_rock_03"));
        assert_eq!(mold.local_rock("in_mudcave_stal20").as_deref(), Some("in_moldcave_stal20"));
        assert_eq!(mold.local_rock("in_mudcave_17"), None);
        assert!(kits.iter().filter(|k| !k.cave).all(|k| !k.slopes && k.mount.is_empty() && k.local_rock("in_lava_rock_03").is_none()));
    }

    /// посадка вещей в пещерах: насколько низ (основание) выше или ниже опоры — у игры, у свежих сборок и в MFRCS_CHECK_ESP
    #[test]
    #[ignore = "нужны Morrowind.esm и NIF (MFRCS_GAME — папка с Data Files)"]
    fn cave_item_seats() {
        use std::collections::HashMap;
        let env = |k: &str| std::env::var(k).ok();
        let game = std::path::PathBuf::from(env("MFRCS_GAME").unwrap());
        let mut app = super::super::audit_tests::app();
        app.assets = super::super::assets::Assets::new(game.clone());
        app.files = vec![PluginFile::open(game.join("Data Files/Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap()];
        if let Some(e) = env("MFRCS_CHECK_ESP") { app.files.push(PluginFile::open(&e, Some("windows-1251")).unwrap()); }
        app.rebuild();
        let kits = parse_kits(DEFAULT_KITS);
        let only = env("MFRCS_KIT").unwrap_or_else(|| "mudcave".into());
        let theme = env("MFRCS_THEME").unwrap_or_else(|| "bandit".into());
        let seeds: u64 = env("MFRCS_SEEDS").and_then(|v| v.parse().ok()).unwrap_or(6);
        let mut cache: HashMap<String, Option<Geom>> = HashMap::new();
        let mut idx: CellIndex = None;
        let mut out = String::new();
        for (k, kit) in kits.iter().enumerate().filter(|(_, k)| only.split(',').any(|o| o == k.key)) {
            let d = app.interior_kit_data(kit, &mut cache, &mut idx);
            let mut sets: Vec<(String, Vec<Place>)> = vec![];
            for fi in 0..app.files.len() {
                for ri in 0..app.files[fi].recs.len() {
                    if app.files[fi].recs[ri].tag != *b"CELL" { continue; }
                    let v = app.files[fi].record_json(ri).unwrap();
                    let Some(refs) = v["references"].as_array() else { continue };
                    let f3 = |x: &Value| -> V3 { let a = x.as_array(); let g = |k: usize| a.and_then(|a| a.get(k)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32; [g(0), g(1), g(2)] };
                    let pl: Vec<Place> = refs.iter().map(|r| { let id = r["id"].as_str().unwrap_or("").to_lowercase(); Place { kind: if kit.wants(&id) || id.contains("cave") && id.starts_with("in_") { PlaceKind::Piece } else { PlaceKind::Decor }, id, pos: f3(&r["translation"]), rot: f3(&r["rotation"]), sc: r["scale"].as_f64().unwrap_or(1.0) as f32, dest: None, grp: 0 } }).collect();
                    if pl.iter().filter(|p| kit.wants(&p.id)).count() < 5 { continue; }
                    sets.push((if fi == 0 { "game" } else { "esp" }.to_string(), pl));
                }
            }
            let mut w = GenWin { kit: k, ..Default::default() };
            w.kits = kits.clone();
            w.theme = kit.themes.iter().position(|t| t.key == theme).map_or(0, |i| i + 1);
            w.decor = DecorOpts { mult: kit.decor_mult.max(1), ..Default::default() };
            w.data = Some(d.clone());
            for seed in (1..=seeds).map(|s| s + 100 * k as u64) {
                w.p = Params { seed, levels: 1, count: kit.count, ..Default::default() };
                w.plan = None;
                App::interior_plan(&mut w, kit);
                sets.push(("gen".into(), App::interior_places(&w, kit, [0.0; 3])));
            }
            for (from, pl) in &sets {
                let mut world = super::super::intsettle::World::default();
                for p in pl.iter().filter(|p| p.kind != PlaceKind::Decor) { if let Some(g) = d.models.get(&p.id) { world.add_placed(g, p.pos, p.rot, p.sc); } }
                let bx: Vec<Option<(V3, V3)>> = pl.iter().map(|p| d.models.get(&p.id).filter(|g| !g.is_empty()).map(|g| world_box(g, p.pos, p.rot, p.sc))).collect();
                for (i, p) in pl.iter().enumerate().filter(|(_, p)| p.kind == PlaceKind::Decor && !super::super::interior::cave_rock(&p.id)) {
                    let Some((lo, hi)) = bx[i] else { continue };
                    let g = &d.models[&p.id];
                    let mut near = super::super::intsettle::World::default();
                    for (j, q) in pl.iter().enumerate() {
                        if j == i || q.kind != PlaceKind::Decor { continue; }
                        let Some((a, b)) = bx[j] else { continue };
                        if a[0] < hi[0] && b[0] > lo[0] && a[1] < hi[1] && b[1] > lo[1] && a[2] < hi[2] && b[2] > lo[2] - 400.0 { near.add_placed(&d.models[&q.id], q.pos, q.rot, q.sc); }
                    }
                    let (low, foot) = super::super::intsettle::footing(g, p.pos, p.rot, p.sc);
                    let h = hi[2] - low;
                    let gaps: Vec<Value> = foot.iter().map(|&(x, y)| { let (a, b) = (world.floor(x, y, low - 400.0, low + h * 0.9), near.floor(x, y, low - 400.0, low + h * 0.9)); match (a, b) { (None, None) => Value::Null, _ => json!(((low - a.unwrap_or(f32::MIN).max(b.unwrap_or(f32::MIN))) * 10.0).round() / 10.0) } }).collect();
                    let touch = world.touches(lo, hi) || near.touches(lo, hi);
                    out += &format!("{}\n", json!([kit.key, from, p.id, format!("{:?}", d.hold(&p.id)), h.round(), gaps, touch, p.pos, p.grp, p.rot, (foot[1].0 - foot[2].0).abs().round()]));
                }
            }
        }
        std::fs::write(std::path::PathBuf::from(env("MFRCS_KIT_OUT").unwrap()).join(format!("seats_{only}.jsonl")), out).unwrap();
    }

    /// дома темы для сравнения с домами игры: объекты на вариант (MFRCS_KIT, MFRCS_THEME, MFRCS_SEEDS, MFRCS_ROOMS, MFRCS_LEVELS)
    #[test]
    #[ignore = "нужны Morrowind.esm и NIF (MFRCS_GAME — папка с Data Files)"]
    fn export_houses() {
        let env = |k: &str| std::env::var(k).ok();
        let num = |k: &str, d: usize| env(k).and_then(|v| v.parse().ok()).unwrap_or(d);
        let game = std::path::PathBuf::from(env("MFRCS_GAME").unwrap());
        let mut app = super::super::audit_tests::app();
        app.assets = super::super::assets::Assets::new(game.clone());
        app.files = vec![PluginFile::open(game.join("Data Files/Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap()];
        app.rebuild();
        // MFRCS_INI — проба стилей без пересборки
        let kits = parse_kits(&env("MFRCS_INI").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_else(|| DEFAULT_KITS.to_string()));
        let (key, theme) = (env("MFRCS_KIT").unwrap_or_else(|| "hlaalu".into()), env("MFRCS_THEME").unwrap_or_else(|| "house".into()));
        let k = kits.iter().position(|k| k.key == key).unwrap();
        let kit = kits[k].clone();
        let mut w = GenWin { kit: k, ..Default::default() };
        w.data = Some(app.interior_kit_data(&kit, &mut Default::default(), &mut None));
        w.theme = kit.themes.iter().position(|t| t.key == theme).unwrap() + 1;
        let data = w.data.as_ref().unwrap();
        let book = data.books[w.theme - 1].clone();
        let book = &book;
        println!("корпусов {}, этажи {:?}, рецепты корпусов {:?}", book.shell.skeletons.len(), book.shell.skeletons.iter().map(|s| s.levels.clone()).collect::<Vec<_>>(), book.shell.recipes);
        for z in &book.shell.zones { println!("место корпуса {:?} деталь {} из {} {:?}", z.role, z.body, z.from, z.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>()); }
        let shop = kit.themes[w.theme - 1].goods.len() > 1;
        println!("лестницы {:?}", data.stairs.iter().map(|s| (&s.id, s.high.floor - s.low.floor)).collect::<Vec<_>>());
        for p in &data.pieces { println!("деталь {} {:?}", p.id, p.sig.iter().map(|e| (e.kind(), e.floor)).collect::<Vec<_>>()); }
        println!("рецепты {:?}", book.recipes);
        for z in &book.zones { println!("место {:?} товар {:?} стен {} {:?} {:?}", z.role, z.good, z.walls, z.gaps, z.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>()); }
        let (rooms, lo, hi) = kit.house_of(w.theme).unwrap();
        let (parlor, floors) = kit.theme(w.theme).map(|t| (t.parlor, t.floors)).unwrap();
        let dungeon = env("MFRCS_DUNGEON").is_some();
        // лавки — каждый товар в свой файл houses_<товар>.json
        let goods: Vec<(usize, String)> = kit.themes[w.theme - 1].goods.iter().enumerate().map(|(i, g)| (i, format!("_{}", g.key))).collect();
        w.decor.loot = !goods.is_empty() || kit.themes[w.theme - 1].loot || kit.themes[w.theme - 1].public;
        for (good, suffix) in if goods.is_empty() { vec![(0, String::new())] } else { goods } {
        w.decor.goods = good;
        println!("== {suffix}");
        let mut houses = vec![];
        for seed in 1..=num("MFRCS_SEEDS", 8) as u64 {
            w.p = Params { seed, mode: if env("MFRCS_DUNGEON").is_some() { Mode::Dungeon } else { Mode::Room }, rooms: num("MFRCS_ROOMS", if dungeon { 4 } else { rooms }), levels: num("MFRCS_LEVELS", if dungeon { 1 } else { floors }), room_min: lo, room_max: hi, parlor: parlor.filter(|_| !dungeon), ..Default::default() };
            App::interior_plan(&mut w, &kit);
            let Some((_, Ok(plan))) = &w.plan else { panic!("{seed}: {:?}", w.plan.as_ref().map(|p| p.1.as_ref().err())) };
            let data = w.data.as_ref().unwrap();
            let t0 = std::time::Instant::now();
            let mut raw = match plan {
                Plan::Grid(g) => { let mut v = build_levels(g, &data.pieces, &data.stairs, &kit, [0.0; 3], true); let add = furnish_house(g, &data.pieces, &kit, book, &data.models, &v, &w.decor, [0.0; 3], seed); v.extend(add); v }
                Plan::Shell(x) => book.shell.build(&kit.themes[w.theme - 1].shells, x, &data.models, &w.decor, [0.0; 3], seed),
                Plan::Free(_) => vec![],
            };
            let shell = matches!(plan, Plan::Shell(_)).then(|| raw.clone());
            let t1 = t0.elapsed().as_millis();
            let st = settle_kit(&mut raw, &|id: &str| data.models.get(id).cloned(), &|id: &str| data.hold(id), Some(&kit));
            if let Some(v) = shell { raw = v; }
            println!("{seed}: мс {t1}+{}, предметов {}, висят {:?} наложены {:?} ковры {:?} снаружи {:?} в стене {:?}", t0.elapsed().as_millis() - t1, raw.iter().filter(|p| p.kind == PlaceKind::Decor).count(), st.floating, st.overlap, st.rugs, st.outside, st.in_wall);
            houses.push(json!(raw.iter().map(|p| json!([p.id, p.pos, p.rot, p.sc, p.grp])).collect::<Vec<_>>()));
        }
        std::fs::write(std::path::PathBuf::from(env("MFRCS_KIT_OUT").unwrap()).join(format!("houses{}{}.json", if shop { suffix } else if theme == "house" { String::new() } else { format!("_{theme}") }, if dungeon { "_dungeon" } else { "" })), serde_json::to_vec(&houses).unwrap()).unwrap();
        }
        // геометрия деталей и гобеленов — для замеров снаружи (MFRCS_TRIS=1)
        if env("MFRCS_TRIS").is_some() {
            let data = w.data.as_ref().unwrap();
            let m: serde_json::Map<String, Value> = data.models.iter().filter(|(k, _)| k.starts_with("in_hlaalu") || k.contains("tapestry")).map(|(k, g)| (k.clone(), json!(g.tris.iter().collect::<Vec<_>>()))).collect();
            std::fs::write(std::path::PathBuf::from(env("MFRCS_KIT_OUT").unwrap()).join("tris.json"), serde_json::to_vec(&m).unwrap()).unwrap();
        }
    }

    /// выгрузка для сравнения с пещерами игры: детали с проёмами, габариты моделей и сгенерированные пещеры одной темы
    /// (MFRCS_KIT — стили, MFRCS_THEME — тема, MFRCS_SEEDS — вариантов на стиль, MFRCS_KIT_OUT — папка)
    #[test]
    #[ignore = "requires Morrowind.esm and NIF files"]
    fn export_caves_for_comparison() {
        use std::collections::HashMap;
        let env = |k: &str| std::env::var(k).ok();
        let game = std::path::PathBuf::from(env("MFRCS_GAME").unwrap());
        let mut app = super::super::audit_tests::app();
        app.assets = super::super::assets::Assets::new(game.clone());
        app.files = vec![PluginFile::open(game.join("Data Files/Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap()];
        app.rebuild();
        let kits = parse_kits(DEFAULT_KITS);
        let only = env("MFRCS_KIT").unwrap_or_else(|| "moldcave".into());
        let theme = env("MFRCS_THEME").unwrap_or_else(|| "bandit".into());
        let seeds: u64 = env("MFRCS_SEEDS").and_then(|v| v.parse().ok()).unwrap_or(8);
        let out = std::path::PathBuf::from(env("MFRCS_KIT_OUT").unwrap());
        let mut cache: HashMap<String, Option<Geom>> = HashMap::new();
        let mut idx: CellIndex = None;
        for (k, kit) in kits.iter().enumerate().filter(|(_, k)| only.split(',').any(|o| o == k.key)) {
            let d = app.interior_kit_data(kit, &mut cache, &mut idx);
            let th = kit.themes.iter().position(|t| t.key == theme).map_or(0, |i| i + 1);
            let pieces: Vec<Value> = d.free.iter().map(|p| json!({ "id": p.id, "weight": p.weight, "floor": p.floor, "sockets": p.sockets.iter().map(|s| json!([s.side, s.pos, s.width, s.floor])).collect::<Vec<_>>() })).collect();
            let models: HashMap<&str, Value> = d.models.iter().map(|(id, g)| (id.as_str(), json!([g.min, g.max]))).collect();
            let mut w = GenWin { kit: k, ..Default::default() };
            w.kits = kits.clone();
            w.theme = th;
            w.decor = DecorOpts { mult: kit.decor_mult.max(1), creatures: env("MFRCS_CREATURES").is_some(), ..Default::default() };
            w.data = Some(d.clone());
            let mut caves = vec![];
            for seed in (1..=seeds).map(|s| s + 100 * k as u64) {
                w.p = Params { seed, levels: 1, count: if kit.count > 0 { kit.count } else { 30 }, ..Default::default() };
                w.plan = None;
                App::interior_plan(&mut w, kit);
                let t = std::time::Instant::now();
                let v = App::interior_places(&w, kit, [0.0; 3]);
                println!("расстановка {:.2} с", t.elapsed().as_secs_f32());
                caves.push(json!({ "seed": seed, "refs": v.iter().map(|p| json!([p.id, p.pos, p.rot, p.sc, p.kind == PlaceKind::Decor])).collect::<Vec<_>>() }));
            }
            std::fs::write(out.join(format!("cmp_{}.json", kit.key)), serde_json::to_vec(&json!({ "pieces": pieces, "models": models, "caves": caves })).unwrap()).unwrap();
            println!("{}: деталей {}, пещер {}", kit.key, pieces.len(), caves.len());
        }
    }

}
