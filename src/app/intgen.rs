//! Окно «Файл → Функции → Генератор интерьера»: комната или подземелье из деталей стиля в открытой интерьерной ячейке.
//! Раскладка и подбор деталей — interior.rs (стили на сетке) и intfree.rs (свободная сборка по проёмам); здесь
//! детали читаются из загруженных плагинов, обстановка снимается с их интерьеров, а результат ставится в активный
//! плагин одним шагом отмены
use super::interior::*;
use super::intfree::*;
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
    /// как держится предмет: свет, существа, крупное опускается на пол, статика может висеть, мелочь стоит
    pub fn hold(&self, id: &str) -> Hold {
        let tag = self.tags.get(id).copied().unwrap_or(*b"MISC");
        super::intsettle::hold_of(id, &tag, self.models.get(id))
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
    joints: Joints,
    models: std::collections::HashMap<String, Geom>,
    tags: std::collections::HashMap<String, [u8; 4]>,
    decor: Vec<Decor>,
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
pub enum Plan { Grid(GridPlan), Free(FreePlan) }

/// пустая обстановка (для стилей без снимков)
static EMPTY_DECOR: std::sync::LazyLock<Decor> = std::sync::LazyLock::new(Decor::default);

/// разобранные интерьеры для обстановки: (поколение данных, [(текст для отбора, объекты)])
pub type CellIndex = Option<(u64, Vec<(String, Vec<SeenRef>)>)>;

pub struct GenWin {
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

impl Default for GenWin {
    fn default() -> GenWin {
        let (kits, kits_from, notice) = load_kits();
        GenWin { kits, kits_from, kit: usize::MAX, p: Params { seed: 1, ..Default::default() }, room_w: 4, room_h: 3, doors: true, decor: DecorOpts::default(),
            at_camera: true, data: None, plan: None, view_level: 0, avail: None, notice, theme: 0, models: (0, Default::default()), done: Default::default(), cells: None, crea: 0, clan: 0, levc: (u64::MAX, vec![]), job: None }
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
fn free_shapes(pieces: &[FreePiece]) -> std::collections::HashMap<String, Shape> {
    pieces.iter().map(|p| (p.id.clone(), Shape {
        min: [p.min[0], p.min[1]], max: [p.max[0], p.max[1]],
        floor: p.sockets.iter().map(|s| s.floor).fold(f32::MAX, f32::min),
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
                let seen: Vec<SeenRef> = refs.iter().filter(|e| !e.deleted).map(|e| (e.id.to_lowercase(), e.pos, e.rot, e.scale)).filter_map(|(id, pos, rot, sc)| {
                    text.push(' ');
                    text.push_str(&id);
                    let tag = self.win_placeable(&id)?;
                    let script = self.win.get(&(String::from_utf8_lossy(&tag).to_string(), id.clone()))
                        .is_some_and(|&(wf, wr)| super::render::subs(self.files[wf].raw(wr)).iter().any(|(st, d)| st == b"SCRI" && d.iter().any(|b| *b != 0)));
                    Some(SeenRef { id, tag, pos, rot, sc, script })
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
                job.shapes = if kit.free { free_shapes(&free) } else { grid_shapes(&kit, &pieces) };
                (job.pieces, job.stairs, job.free) = (pieces, stairs, free);
                job.themed = vec![vec![]; kit.themes.len()];
                tlog("детали", t0);
                job.stage = if job.shapes.is_empty() { 4 } else { 3 };
            }
            3 => {
                self.interior_cells(idx);
                tlog("ячейки игры", t0);
                let names: Vec<String> = job.shapes.keys().cloned().collect();
                for (low, refs) in idx.as_ref().map(|c| c.1.as_slice()).unwrap_or(&[]) {
                    if !names.iter().any(|n| low.contains(n.as_str())) && !kit.decor_share.iter().skip(1).any(|n| low.contains(n.as_str())) { continue; }
                    let cell_name = low.split('\u{1}').next().unwrap_or("");
                    let ok = kit.decor_from.fits(low) && (kit.cells.is_empty() || kit.cells.iter().any(|c| cell_name.contains(c.as_str())));
                    job.base.push(ok);
                    for (k, th) in kit.themes.iter().enumerate() { job.themed[k].push(ok && th.fits(low)); }
                    job.cells.push(refs.clone());
                }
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
                if kit.free { job.shapes = free_shapes(&job.free); }
                // залы из плиток — после снятия обстановки (у составных деталей своих снимков нет, обстановка — по плиткам)
                if kit.free { add_tile_rooms(&kit, &mut job.free, &mut job.joints); }
                // модели: детали, рамы, двери, заглушки, спутники и всё, что стоит в ячейках-образцах
                job.models = std::mem::take(&mut job.geoms).into_iter().collect();
                let mut want: Vec<String> = kit.jamb.iter().map(|j| j.0.clone()).chain(kit.door.iter().chain(kit.door2.iter()).map(|d| d.0.clone())).chain(kit.plug.iter().map(|p| p.0.clone()))
                    .chain(kit.with.iter().flat_map(|w| w.1.clone())).collect();
                for c in &job.cells { for r in c { if cat_of(&r.tag).is_some() || r.tag == *b"DOOR" { job.tags.insert(r.id.clone(), r.tag); want.push(r.id.clone()); } } }
                // россыпь стиля (грибы): модели и типы записей
                for id in kit.scatter.iter().flat_map(|s| s.0.iter()) {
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
                let sel = if k == 0 { &job.base } else { &job.themed[k - 1] };
                let d = learn_decor(&kit, &job.shapes, &job.cells, sel, &job.models);
                job.decor.push(d);
                if job.decor.len() > kit.themes.len() {
                    tlog("обстановка", t0);
                    let j = std::mem::take(job);
                    return Some(KitData { key: kit.key.clone(), gen: self.intgen_sig(), pieces: j.pieces, stairs: j.stairs, free: j.free, joints: j.joints, decor: j.decor, models: j.models, tags: j.tags, missing: j.missing });
                }
            }
        }
        None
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
            w.theme = 0;
            w.crea = 0;
            w.clan = 0;
            w.plan = None;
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
            let snaps = data.map_or(0, |d| d.decor_of(w.theme).snapshots());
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
            if !kit.themes.is_empty() {
                ui.label(tr("Тема", "Theme"));
                let snaps = |t: usize| w.data.as_ref().and_then(|d| d.decor.get(t)).map_or(0, |d| d.snapshots());
                let tlabel = |t: usize| if t == 0 { format!("{} ({})", tr("Любая", "Any"), snaps(0)) } else { format!("{} ({})", kit.themes[t - 1].name(ru), snaps(t)) };
                let cur = tlabel(w.theme.min(kit.themes.len()));
                egui::ComboBox::from_id_salt("intgen_theme").width(260.).selected_text(cur).show_ui(ui, |ui| {
                    for t in 0..=kit.themes.len() {
                        if t > 0 && snaps(t) == 0 && w.data.is_some() { continue; }
                        let l = tlabel(t);
                        ui.selectable_value(&mut w.theme, t, l);
                    }
                });
                ui.end_row();
            } else { w.theme = 0; }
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
                if rooms {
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
                if w.p.mode == Mode::Room {
                    ui.label(tr("Размер комнаты", "Room size"));
                    ui.horizontal(|ui| {
                        num(ui, &mut w.room_w, 2..=12);
                        ui.label("×");
                        num(ui, &mut w.room_h, 2..=12);
                        ui.label(cells);
                    });
                    ui.end_row();
                } else {
                    ui.label(tr("Размер сетки", "Grid size"));
                    ui.horizontal(|ui| {
                        num(ui, &mut w.p.w, 5..=24);
                        ui.label("×");
                        num(ui, &mut w.p.h, 5..=24);
                        ui.label(cells);
                    });
                    ui.end_row();
                    if rooms {
                        if n_levels > 1 {
                            ui.label(tr("Комнат на уровнях", "Rooms per level"));
                            per_level(ui, &mut w.p.level_rooms, w.p.rooms, 0..=16);
                        } else {
                            ui.label(tr("Комнат", "Rooms"));
                            let mut r = w.p.rooms as i32;
                            num(ui, &mut r, 0..=16);
                            w.p.rooms = r.max(0) as usize;
                            // один уровень: его число комнат — общее
                            if let Some(x) = w.p.level_rooms.first_mut() { *x = w.p.rooms; }
                        }
                        ui.end_row();
                        ui.label(tr("Сторона комнаты", "Room side"));
                        ui.horizontal(|ui| {
                            ui.label(tr("от", "from"));
                            num(ui, &mut w.p.room_min, 2..=6);
                            ui.label(tr("до", "to"));
                            num(ui, &mut w.p.room_max, 2..=8);
                        });
                        ui.end_row();
                    }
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
            if kit.one_level { w.p.levels = 1; }
            if w.p.mode == Mode::Dungeon && !kit.one_level {
                ui.label(tr("Уровней", "Levels"));
                let max = w.data.as_ref().map_or(10, |d| d.max_levels(kit));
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
        if p.mode == Mode::Room { p.w = w.room_w; p.h = w.room_h; p.levels = 1; }
        if kit.one_level { p.levels = 1; }
        let key = format!("{}|{:?}", kit.key, p);
        if w.plan.as_ref().is_some_and(|(k, _)| *k == key) { return; }
        let r = if data.count() == 0 { Err("none".to_string()) }
            else if kit.free {
                let per_level: Vec<usize> = if p.levels > 1 { p.level_count.iter().take(p.levels).copied().collect() } else { vec![] };
                let count = if per_level.len() == p.levels && p.levels > 1 { per_level.iter().sum() } else { p.count };
                let fp = FreeParams { count, levels: p.levels, branch: p.twist * 0.6, dead_ends: p.dead_ends, seed: p.seed, per_level, room: p.mode == Mode::Room, room_size: [w.room_w.max(2) as usize, w.room_h.max(2) as usize, p.room_min.max(2) as usize, p.room_max.max(2) as usize] };
                free_generate(&fp, &data.free, &data.joints, kit).map(Plan::Free)
            } else { generate_levels(&p, &data.pieces, &data.stairs, kit).map(Plan::Grid) };
        w.plan = Some((key, r));
    }

    fn interior_preview(ui: &mut Ui, w: &mut GenWin, kit: &KitDef) {
        Self::interior_plan(w, kit);
        let Some(data) = &w.data else { return };
        let n_levels = match &w.plan { Some((_, Ok(Plan::Grid(g)))) => g.levels.len(), Some((_, Ok(Plan::Free(f)))) => f.levels, _ => 1 };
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
                ui.weak(if ru { "Зелёный — выход, красный — двери, жёлтый — лестница на соседний уровень, синий — дверь на соседний уровень." } else { "Green is the exit, red are doors, yellow is the stair to the next level, blue is the door to the next level." });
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
                let mut v = build_levels(g, &data.pieces, &data.stairs, kit, origin, w.doors || w.p.mode == Mode::Room);
                v.extend(decorate_levels(g, &data.pieces, kit, data.decor_of(w.theme), &w.decor, origin, w.p.seed));
                Self::interior_settle(data, kit, v)
            }
            Plan::Free(f) => {
                let mut v = free_build(f, &data.free, kit, origin);
                v.extend(decorate_spots_kit(&free_spots(f, &data.free, origin), data.decor_of(w.theme), &w.decor, w.p.seed, kit));
                let att = attach_decor(&v, data.decor_of(w.theme), &w.decor, w.p.seed, kit);
                v.extend(att);
                if w.decor.clutter { v.extend(free_centers(f, &data.free, kit, origin, w.p.seed)); }
                if w.decor.clutter { v.extend(free_scatter(f, &data.free, kit, origin, w.decor.density, w.p.seed)); }
                Self::interior_settle(data, kit, v)
            }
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
        self.r3_commit(ops);
        self.cv_gen = u64::MAX;
        self.cv_refcache.clear();
        w.notice = if super::i18n::is_ru() { format!("Поставлено объектов: {n}{}. Отменить всё — Ctrl+Z.", if skipped > 0 { format!(" (пропущено без записи: {skipped})") } else { String::new() }) }
            else { format!("Objects placed: {n}{}. Undo all with Ctrl+Z.", if skipped > 0 { format!(" (skipped, no record: {skipped})") } else { String::new() }) };
        self.log(&w.notice.clone());
    }
}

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
        let kits = parse_kits(DEFAULT_KITS);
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
                for th in 0..=kit.themes.len() {
                    let snaps = d.decor[th].snapshots();
                    let mut w = GenWin { kit: k, ..Default::default() };
                    w.kits = kits.clone();
                    w.theme = th;
                    w.p = Params { seed: 11 + k as u64, w: 9, h: 9, rooms: 3, levels: 1, count: 30, ..Default::default() };
                    w.decor = DecorOpts { density: 0.8, loot: true, mult: kit.decor_mult.max(1), ..Default::default() };
                    w.data = Some(KitData { key: d.key.clone(), gen: d.gen, pieces: d.pieces.clone(), stairs: d.stairs.clone(), free: d.free.clone(), joints: d.joints.clone(), decor: d.decor.clone(), models: d.models.clone(), tags: d.tags.clone(), missing: vec![] });
                    App::interior_plan(&mut w, kit);
                    let Some((_, Ok(plan))) = &w.plan else { report += &format!("[{}] тема {th}: нет плана {:?}\n", kit.key, w.plan.as_ref().map(|p| p.1.as_ref().err())); continue };
                    let dd = w.data.as_ref().unwrap();
                    let mut raw = match plan {
                        Plan::Grid(g) => { let mut v = build_levels(g, &dd.pieces, &dd.stairs, kit, [0.0; 3], true); v.extend(decorate_levels(g, &dd.pieces, kit, dd.decor_of(th), &w.decor, [0.0; 3], w.p.seed)); v }
                        Plan::Free(f) => { let mut v = free_build(f, &dd.free, kit, [0.0; 3]); v.extend(decorate_spots_kit(&free_spots(f, &dd.free, [0.0; 3]), dd.decor_of(th), &w.decor, w.p.seed, &kit)); v.extend(free_scatter(f, &dd.free, kit, [0.0; 3], w.decor.density, w.p.seed)); v }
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
                    let s = settle(&mut raw, &|id: &str| dd.models.get(id).cloned(), &|id: &str| dd.hold(id));
                    let after = raw.iter().filter(|p| p.kind == PlaceKind::Decor).count();
                    let tname = if th == 0 { "любая".to_string() } else { kit.themes[th - 1].name_ru.clone() };
                    report += &format!("[{}] тема {tname}: снимков {snaps}, предметов {before} → {after}; {}", kit.key, summary(&s));
                    // повторная проверка готового: всё оставленное должно пройти её снова
                    let mut again = raw.clone();
                    let s2 = settle(&mut again, &|id: &str| dd.models.get(id).cloned(), &|id: &str| dd.hold(id));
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
                                let v = match plan { Plan::Grid(g) => build_levels(g, &dd.pieces, &dd.stairs, kit, [0.0; 3], true), Plan::Free(f) => free_build(f, &dd.free, kit, [0.0; 3]) };
                                let bx: Vec<(V3, V3, &str)> = v.iter().filter(|p| p.kind == PlaceKind::Piece).filter_map(|p| dd.models.get(&p.id).map(|g| { let (a, b) = world_box(g, p.pos, p.rot, p.sc); (a, b, p.id.as_str()) })).collect();
                                let mut clash = vec![];
                                for i in 0..bx.len() { for j in i + 1..bx.len() {
                                    let o = (0..3).map(|k| (bx[i].1[k].min(bx[j].1[k]) - bx[i].0[k].max(bx[j].0[k])).max(0.0)).collect::<Vec<_>>();
                                    if o.iter().all(|&x| x > 48.0) && (bx[i].0[2] - bx[j].0[2]).abs() > 64.0 { clash.push(format!("{}~{}", bx[i].2, bx[j].2)); }
                                } }
                                let zs: Vec<f32> = match plan { Plan::Grid(g) => g.dz.clone(), Plan::Free(_) => vec![] };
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

}
