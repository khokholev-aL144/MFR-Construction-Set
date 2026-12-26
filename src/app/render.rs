//! 3D-окно (Render Window): сцена ячейки (объекты, ландшафт), камера как в TES CS, горячие клавиши, выбор объектов.
//! Рисование идёт на видеокарте (r3gl), здесь: разбор данных ячейки, загрузка моделей и текстур порциями, отсечение, ввод.
use super::nifview;
use super::r3gl::{self, Batch, Frame, LineV, PartData, Shared, TexData, ISTRIDE, KIND_BILL, KIND_FACE, KIND_POLE, KIND_COLL, KIND_LAND, KIND_MODEL, KIND_WATER, BumpData};
use super::r3edit::{CellKey, EOp, RefSrc};
use super::r3math::*;
use super::ui::*;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Ui, Vec2};
use mfrcs::core::*;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::i18n::{is_ru, tl};

const SELECTION_AXES: [(&str, V3, [f32; 4]); 3] = [
    ("X", [1., 0., 0.], [1., 0.1, 0.1, 1.]),
    ("Y", [0., 1., 0.], [0.1, 1., 0.1, 1.]),
    ("Z", [0., 0., 1.], [0.2, 0.4, 1., 1.]),
];

// ---------------------------------------------------------------- разбор записей

pub(super) fn subs(raw: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = vec![];
    let mut q = 16;
    while q + 8 <= raw.len() {
        let l = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
        let e = (q + 8 + l).min(raw.len());
        let mut t = [0u8; 4];
        t.copy_from_slice(&raw[q..q + 4]);
        out.push((t, &raw[q + 8..e]));
        q += 8 + l;
    }
    out
}

pub(super) fn le_u32(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).unwrap_or(0) }
fn le_f32(b: &[u8], o: usize) -> f32 { f32::from_bits(le_u32(b, o)) }

pub(super) fn text(enc: &'static encoding_rs::Encoding, b: &[u8]) -> String {
    let b = match b.iter().position(|&c| c == 0) { Some(p) => &b[..p], None => b };
    enc.decode(b).0.to_string()
}

/// мастера плагина (в порядке заголовка)
pub(super) fn masters_of(f: &PluginFile) -> Vec<String> {
    if f.recs.is_empty() { return vec![]; }
    subs(f.raw(0)).into_iter().filter(|(t, _)| t == b"MAST").map(|(_, d)| text(f.enc, d).to_lowercase()).collect()
}

/// объекты ячейки с таким ID (записи одной ячейки из всех файлов сливаются): владелец, номер и запись, где объект определен последним
pub(super) fn cell_refs(files: &[PluginFile], recs: &[(usize, usize)], id: &str) -> Vec<(String, u32, usize, usize)> {
    let mut refs: Vec<RefE> = vec![];
    let mut ix: HashMap<(String, u32), usize> = HashMap::new();
    let mut info = CellInfo::default();
    for &(fi, ri) in recs { let f = &files[fi]; parse_cell(f, fi, ri, &masters_of(f), &f.name().to_lowercase(), &mut refs, &mut ix, &mut info); }
    refs.into_iter().filter(|r| !r.deleted && r.id.eq_ignore_ascii_case(id)).map(|r| (r.owner, r.num, r.file, r.rec)).collect()
}

pub(super) fn personal_refs(files: &[PluginFile], recs: &[(usize, usize)], npc: &str) -> Vec<(String, RefSrc)> {
    let mut refs = Vec::new();
    let mut index = HashMap::new();
    let mut info = CellInfo::default();
    for &(file, rec) in recs {
        let f = &files[file];
        parse_cell(f, file, rec, &masters_of(f), &f.name().to_lowercase(), &mut refs, &mut index, &mut info);
    }
    let npc = npc.to_lowercase();
    refs.into_iter().filter(|r| !r.deleted && r.personal_owner.as_ref()
        .is_some_and(|owner| owner.to_lowercase() == npc))
        .map(|r| (r.id, RefSrc { owner: r.owner, num: r.num, file: r.file, rec: r.rec })).collect()
}

/// сколько объектов в ячейке с учётом всех файлов (записи одной ячейки в мастерах и плагинах сливаются, объект считается один раз)
pub(super) fn cell_ref_total(files: &[PluginFile], recs: &[(usize, usize)]) -> u32 {
    let mut refs: Vec<RefE> = vec![];
    let mut ix: HashMap<(String, u32), usize> = HashMap::new();
    let mut info = CellInfo::default();
    for &(fi, ri) in recs { let f = &files[fi]; parse_cell(f, fi, ri, &masters_of(f), &f.name().to_lowercase(), &mut refs, &mut ix, &mut info); }
    refs.iter().filter(|r| !r.deleted).count() as u32
}

/// сколько раз объект с таким ID лежит в ячейке и первый такой объект
pub(super) fn cell_use(files: &[PluginFile], recs: &[(usize, usize)], id: &str) -> (u32, Option<(String, u32)>) {
    let m = cell_refs(files, recs, id);
    (m.len() as u32, m.first().map(|r| (r.0.clone(), r.1)))
}

#[derive(Clone)]
pub(super) struct RefE { pub owner: String, personal_owner: Option<String>, pub num: u32, pub id: String, pub(super) pos: V3, pub(super) rot: V3, pub(super) scale: f32, pub(super) deleted: bool, pub file: usize, pub(super) rec: usize, pub door_destination: Option<([f32; 3], String)>, pub(super) door_turn: V3,
    /// удалённый объект: ID, положение, поворот и масштаб его последней неудалённой версии из более раннего файла (мастера)
    pub(super) prev: Option<(String, V3, V3, f32)> }

#[derive(Default, Clone)]
pub(super) struct CellInfo { fogc: [f32; 3], fogd: f32, ambient: [f32; 3], sun: [f32; 3], water: Option<f32>, interior: bool, has_water: bool, has_ambi: bool }

pub(super) fn parse_cell(f: &PluginFile, fi: usize, r: usize, masters: &[String], own: &str, refs: &mut Vec<RefE>, ix: &mut HashMap<(String, u32), usize>, info: &mut CellInfo) {
    let mut cur: Option<RefE> = None;
    let mut in_refs = false;
    let push = |cur: &mut Option<RefE>, refs: &mut Vec<RefE>, ix: &mut HashMap<(String, u32), usize>| {
        if let Some(c) = cur.take() {
            let key = (c.owner.clone(), c.num);
            let mut c = c;
            if let Some(&i) = ix.get(&key) {
                if c.deleted { c.prev = if refs[i].deleted { refs[i].prev.clone() } else { Some((refs[i].id.clone(), refs[i].pos, refs[i].rot, refs[i].scale)) }; }
                refs[i] = c;
            } else { ix.insert(key, refs.len()); refs.push(c); }
        }
    };
    for (t, d) in subs(f.raw(r)) {
        match &t {
            b"DATA" if !in_refs => { let fl = le_u32(d, 0); info.interior = fl & 1 != 0; info.has_water = fl & 2 != 0; }
            b"AMBI" if !in_refs && d.len() >= 12 => {
                info.has_ambi = true;
                info.ambient = [d[0] as f32 / 255.0, d[1] as f32 / 255.0, d[2] as f32 / 255.0];
                info.sun = [d[4] as f32 / 255.0, d[5] as f32 / 255.0, d[6] as f32 / 255.0];
                if d.len() >= 16 { info.fogc = [d[8] as f32 / 255.0, d[9] as f32 / 255.0, d[10] as f32 / 255.0]; info.fogd = le_f32(d, 12); }
            }
            b"WHGT" if !in_refs => info.water = Some(le_f32(d, 0)),
            b"FRMR" => {
                push(&mut cur, refs, ix);
                in_refs = true;
                let v = le_u32(d, 0);
                let mi = (v >> 24) as usize;
                let owner = if mi == 0 { own.to_string() } else { masters.get(mi - 1).cloned().unwrap_or_default() };
                cur = Some(RefE { owner, personal_owner: None, num: v & 0xFFFFFF, id: String::new(), pos: [0.; 3], rot: [0.; 3], scale: 1.0, deleted: false, file: fi, rec: r, door_destination: None, door_turn: [0.; 3], prev: None });
            }
            b"NAME" if in_refs => { if let Some(c) = cur.as_mut() { c.id = text(f.enc, d); } }
            b"ANAM" if in_refs => { if let Some(c) = cur.as_mut() { c.personal_owner = Some(text(f.enc, d)); } }
            b"XSCL" if in_refs => { if let Some(c) = cur.as_mut() { c.scale = le_f32(d, 0); } }
            b"DATA" if in_refs && d.len() >= 24 => { if let Some(c) = cur.as_mut() { c.pos = [le_f32(d, 0), le_f32(d, 4), le_f32(d, 8)]; c.rot = [le_f32(d, 12), le_f32(d, 16), le_f32(d, 20)]; } }
            b"DODT" if d.len() >= 24 => {
                if let Some(c) = cur.as_mut() { (c.door_destination, c.door_turn) = (Some(([le_f32(d, 0), le_f32(d, 4), le_f32(d, 8)], String::new())), [le_f32(d, 12), le_f32(d, 16), le_f32(d, 20)]); }
            }
            b"DNAM" => {
                if let Some((_, name)) = cur.as_mut().and_then(|c| c.door_destination.as_mut()) { *name = text(f.enc, d); }
            }
            b"DELE" if in_refs => { if let Some(c) = cur.as_mut() { c.deleted = true; } }
            _ => {}
        }
    }
    push(&mut cur, refs, ix);
}

pub(super) fn world_test_refs(files: &[PluginFile], group: &[(usize, usize)], origins: &[(String, Vec<String>)]) -> Vec<RefE> {
    let mut refs = Vec::new();
    let mut index = HashMap::new();
    for &(f, r) in group {
        let (owner, masters) = &origins[f];
        parse_cell(&files[f], f, r, masters, owner, &mut refs, &mut index, &mut CellInfo::default());
    }
    refs.retain(|r| !r.deleted);
    refs
}

// ---------------------------------------------------------------- данные сцены

pub struct PickData { pub parts: Vec<(Vec<[f32; 3]>, Vec<u32>, bool)> }

#[derive(PartialEq, Clone, Copy)]
pub enum MState { Pending, Ready, Failed }

pub struct ModelE { pub path: String, pub st: MState, pub triangles: usize, pub parts: Vec<usize>, pub mparts: Vec<usize>, pub sparts: Vec<usize>, pub pick: Arc<PickData>, pub bmin: V3, pub bmax: V3, pub center: V3, pub rad: f32, pub marker: bool }

#[derive(Default, Debug, PartialEq, Eq)]
struct RenderCounts {
    objects: usize,
    triangles: usize,
    lights: usize,
    npcs: usize,
    creatures: usize,
}

pub struct SInst {
    pub model: usize, pub mat: M4, pub inv: M4, pub pos: V3, pub rot: V3, pub sc: f32, pub id: String, pub tag: [u8; 4],
    pub owner: String, pub num: u32, pub file: usize, pub rec: usize, pub light: Option<f32>, pub lcol: [f32; 3], pub wc: V3, pub wr: f32, pub marker: bool,
    /// масштаб из записи существа (Scale в форме Creature), умножается на масштаб ссылки
    pub bsc: f32,
    /// объект мастера, удалённый активным плагином: виден серым, правке не поддаётся, его можно восстановить
    pub ghost: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Camera { pub pos: V3, pub yaw: f32, pub pitch: f32 }
impl Camera {
    pub fn fwd(&self) -> V3 { let (sy, cy) = self.yaw.sin_cos(); let (sp, cp) = self.pitch.sin_cos(); [cp * sy, cp * cy, sp] }
    pub fn right(&self) -> V3 { let (sy, cy) = self.yaw.sin_cos(); [cy, -sy, 0.] }
    fn up(&self) -> V3 { cross(self.right(), self.fwd()) }
    fn rotate(&mut self, delta: Vec2) {
        self.yaw += delta.x * 0.005;
        self.pitch = (self.pitch - delta.y * 0.005).clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
    }
    fn preset(&mut self, top: bool, selection: Option<(V3, f32)>) {
        self.yaw = if top { 0.0 } else { std::f32::consts::FRAC_PI_4 };
        self.pitch = if top { -std::f32::consts::FRAC_PI_2 } else { -0.6 };
        if let Some((center, radius)) = selection {
            self.pos = sub(center, mul(self.fwd(), (radius * 2.6).max(250.0)));
        }
    }
}

pub(super) struct BaseInfo { pub(super) tag: [u8; 4], pub(super) model: Option<String>, pub(super) radius: Option<f32>, pub(super) lcol: [f32; 3], bsc: f32 }

/// нажатие левой кнопки: что было под курсором
#[derive(Clone)]
pub struct Press { pub pos: Pos2, pub obj: Option<usize>, pub hit: V3, pub ctrl: bool,
    /// нажали мимо модели, но внутри рамки выбранного объекта: как в TES CS, это только снимает выбор
    pub void: bool }

/// идет правка объектов мышью: 0 перенос, 1 поворот, 2 масштаб
pub struct EditSt { pub kind: u8, pub targets: Vec<usize>, pub orig: Vec<(V3, V3, f32)>, pub grab: V3, pub mouse0: Pos2, pub acc: f32, pub changed: bool, pub refi: usize, pub mode: u32, pub rot_axis: usize, pub last_ang: Option<f32> }

/// скопированные объекты: шаблон json, положение, поворот, масштаб
/// меню «Add item» по ПКМ в пустом месте окна рендера
pub struct AddMenu { pub at: Pos2, pub world: Option<V3>, pub text: String, pub ids: Vec<(String, [u8; 4])>, pub focus: bool }

/// типы записей, которые можно поставить в ячейку
pub const PLACEABLE: [&[u8; 4]; 19] = [b"ACTI", b"ALCH", b"APPA", b"ARMO", b"BOOK", b"CLOT", b"CONT", b"CREA", b"DOOR", b"INGR", b"LEVC", b"LIGH", b"LOCK", b"MISC", b"NPC_", b"PROB", b"REPA", b"STAT", b"WEAP"];

pub struct ClipItem { pub template: serde_json::Value, pub pos: V3, pub rot: V3, pub sc: f32, pub cell: Option<CellKey> }

const FLY_KEYS: &[(u8, egui::Key)] = &[
    (9, egui::Key::F9), (6, egui::Key::F6), (7, egui::Key::F7), (11, egui::Key::F11),
];

pub(super) fn fly_keys() -> &'static [(u8, egui::Key)] { FLY_KEYS }

struct FlyView {
    viewport: egui::ViewportId,
    grab_distance: Option<f32>,
    checked_grid: Option<(i32, i32)>,
}

fn fly_motion(cam: &Camera, keys: &HashSet<egui::Key>) -> V3 {
    use egui::Key;
    let axis = |pos, neg| (i32::from(keys.contains(&pos)) - i32::from(keys.contains(&neg))) as f32;
    let direction = add(
        add(mul(cam.fwd(), axis(Key::W, Key::S)), mul(cam.right(), axis(Key::D, Key::A))),
        [0., 0., axis(Key::E, Key::Q)],
    );
    let length = len(direction);
    if length > 0.0001 { mul(direction, 1.0 / length) } else { [0.; 3] }
}

fn fly_approach(distance: f32) -> f32 { (distance - 72.0).max(0.0) }

pub struct R3 {
    fly: Option<FlyView>,
    pub(super) fly_requested: bool,
    pub press: Option<Press>,
    pub edit: Option<EditSt>,
    pub clip: Vec<ClipItem>,
    pub(super) ownership: super::ownership::Marks,
    /// окно рендера активно (последний щелчок был по нему): горячие клавиши работают и без курсора над окном, как в CS
    pub kb_active: bool,
    pub sel_after: Option<Vec<(String, u32)>>,
    pub shared: Arc<Mutex<Shared>>,
    pub cell: Option<(usize, usize)>,
    pub title: String,
    pub insts: Vec<SInst>,
    pub(super) cell_objects: Vec<usize>,
    pub models: Vec<ModelE>,
    model_ix: HashMap<String, usize>,
    pub(super) body_idx: HashMap<(String, u8, bool), (usize, usize)>,
    pub(super) body_gen: u64,
    pub(super) npc_cache: HashMap<String, Arc<Vec<nifview::RawPart>>>,
    pub pg: Vec<mfrcs::pgrid::PGrid>,
    pub pg_edit: bool,
    pub pg_sel: Vec<super::pgedit::PgSel>,
    pub pg_drag: Option<super::pgedit::PgDrag>,
    pub pg_names: HashMap<(i32, i32), String>,
    pub pg_dirty: Vec<(i32, i32)>,
    pub pg_error: bool,
    pub view_cmd: Option<char>,
    pub(super) skels: HashMap<String, Option<std::sync::Arc<nifview::Skel>>>,
    tex_ix: HashMap<String, Option<usize>>,
    pub next_part: usize,
    next_tex: usize,
    mq: VecDeque<usize>,
    pub land_q: VecDeque<(i32, i32)>,
    /// LTEX каждого файла: (файл, индекс) -> (ID, файл текстуры)
    pub(super) land_names: HashMap<(usize, u32), (String, String)>,
    /// правка текстур ландшафта: номера VTEX в счёте активного плагина (значение, ID LTEX) и ещё не записанные в него LTEX
    pub land_active: Option<usize>,
    pub land_act: Vec<(u16, String)>,
    pub land_act_new: Vec<u16>,
    /// общий для всех файлов ключ текстуры по ID (для смешивания слоёв на стыке ячеек из разных плагинов)
    land_keys: HashMap<String, u16>,
    pub land_tris: Vec<PickData>,
    pub cam: Camera,
    pub bright: bool,
    /// показывать объекты мастеров, удалённые активным плагином (серые полупрозрачные, только выбор и восстановление)
    pub show_deleted: bool,
    pub fog_on: bool,
    pub snap_grid: bool, pub snap_angle: bool, pub snap_step: f32, pub snap_deg: f32, pub snap_axis: u8, pub snap_tilt: bool, pub rot_cursor: bool, pub sel_style: u8,
    pub keys: std::collections::HashSet<egui::Key>,
    pub drag: Option<u8>,
    pub wire: bool,
    pub markers: bool,
    pub smoke: bool,
    pub borders: bool,
    pub step_animation: bool,
    anim_frame: u32,
    anim_models: HashMap<usize, (usize, u32)>,
    print_screen_down: bool,
    pub coll: bool,
    pub lights: bool,
    pub objects: bool,
    pub sel: BTreeSet<usize>,
    /// выделение до одиночного щелчка по одному из выбранных объектов: двойной щелчок по нему открывает форму и
    /// возвращает остальных (номер экземпляра, выделение, поколение данных и число экземпляров)
    pub sel_before: Option<(usize, BTreeSet<usize>, u64, usize)>,
    /// меню Q и скрытые объекты (владелец -> номера), ландшафт и вода, камера из QuickStart
    pub menu: Option<super::r3menu::MenuSt>,
    /// рамка массового выделения: где нажали ЛКМ на пустом месте
    pub boxsel: Option<Pos2>,
    pub hide_land: bool, pub hide_water: bool,
    pub group_scale: bool, pub world_rot: bool, group_rotate: bool, pub land_sensitivity: f32, clip_factor: f32,
    pub(super) travel_draft: Option<TravelDraft>,
    travel_markers: HashMap<CellKey, Vec<(V3, V3)>>,
    travel_gen: Option<u64>,
    /// последний выбранный объект: от него идет привязка к сетке (как в CSSE)
    pub sel_last: Option<usize>,
    pub gen_seen: u64,
    pub ext: bool,
    pub grid: (i32, i32),
    pub info: CellInfo,
    pub models_total: usize,
    pub loading: bool,
    pub last_err: String,
    pivot: Option<V3>,
    per_part: Vec<Vec<u32>>,
    /// середина и радиус полупрозрачных частей: их рисуют от дальних к ближним
    blended: HashMap<usize, (V3, f32)>,
    pub visible: usize,
    /// вид, поставленный в начале загрузки ячейки; None — уточнять вид в конце не нужно
    pub fit_cam: Option<Camera>,
    pub frame_ms: f32,
    pub reload: bool,
    pub radius: i32, pub rot_pivot: Option<(V3, f32)>,
    pub hover_id: Option<String>,
    /// курсор над выбранным объектом (курсор «перемещение», как в TES CS)
    pub hover_sel: bool,
    pub land_src: HashMap<(i32, i32), (usize, usize)>,
    pub static_parts: Vec<usize>,
    land_stamp: Option<u64>,
    water_tiles: Vec<(V3, V3)>,
    water_parts: Vec<usize>,
    pub hover_dist: f32,
    pub hover_stale: bool,
    door_idx: HashMap<String, Vec<DoorSrc>>,
    door_gen: u64,
    /// после загрузки ячейки выделить объект и показать его вблизи
    pub focus: Option<Focus>,
    /// правка высот ландшафта: режим, рабочие копии высот ячеек (мировые единицы, 65x65), изменённые ячейки, части и выбор по ячейкам
    pub land_edit: bool,
    pub land_key: bool,
    pub land_col: HashMap<(i32, i32), Vec<u8>>,
    pub land_tex: HashMap<(i32, i32), [u16; 256]>,
    pub land_dh: Vec<(i32, i32)>,
    pub land_over: HashMap<(i32, i32), Vec<f32>>,
    pub land_dirty: Vec<(i32, i32)>,
    pub land_hist: Vec<LandSnap>,
    pub land_redo: Vec<LandSnap>,
    pub land_snap: Option<LandSnap>,
    pub land_changed: bool,
    pub land_pid: HashMap<(i32, i32, u16), usize>,
    pub land_pick_ix: HashMap<(i32, i32), usize>,
    pub land_stroke: Option<super::landedit::Stroke>,
    pub paint_pt: [f32; 3],
    pub land_pickhold: bool,
    pub land_ring: Option<(V3, f32)>,
    pub ls: super::landset::LandSet,
    /// слои (окно Layers, как в CSSE)
    pub layers: super::layers::Layers,
}

/// дверь, чья точка назначения лежит в ячейке: положение стрелки и откуда она (дверь в своей ячейке)
#[derive(Clone)]
pub struct DoorSrc { pub pos: V3, pub rot: V3, pub owner: String, pub num: u32, pub file: usize, pub rec: usize, pub cell: CellKey, pub dest_cell: String }

/// состояние правок ландшафта до мазка (для Undo/Redo внутри режима правки)
#[derive(Clone, Default)]
pub struct LandSnap { pub over: HashMap<(i32, i32), Vec<f32>>, pub col: HashMap<(i32, i32), Vec<u8>>, pub tex: HashMap<(i32, i32), [u16; 256]>, pub dh: Vec<(i32, i32)>, pub dirty: Vec<(i32, i32)> }

/// что показать после загрузки ячейки
#[derive(Clone, Debug)]
pub enum Focus { Obj(String, u32), Marker(V3), Travel }

#[derive(Clone)]
pub(super) struct TravelDraft {
    pub cell: CellKey,
    pub owner: u64,
    pub row: usize,
    pub pos: Option<V3>,
    pub rot: V3,
}

pub(super) fn travel_cell(name: &str, pos: V3) -> CellKey {
    if name.is_empty() {
        CellKey::Ext(format!("{},{}", (pos[0] / 8192.0).floor() as i32, (pos[1] / 8192.0).floor() as i32))
    } else {
        CellKey::Int(name.to_lowercase())
    }
}

const TRAVEL_MESH: &str = "Meshes\\marker_travel.nif";
const TRAVEL_MARKER: &str = "TravelMarker";
const TRAVEL_DRAFT: &str = "TravelMarker (AI)";

impl Default for R3 {
    fn default() -> R3 {
        let mut r = R3 {
            show_deleted: false, fly: None, fly_requested: false, press: None, edit: None, clip: vec![], ownership: Default::default(), kb_active: false, sel_after: None,
            shared: Arc::new(Mutex::new(Shared::default())), cell: None, title: String::new(), insts: vec![], cell_objects: vec![], models: vec![], model_ix: HashMap::new(), body_idx: HashMap::new(), body_gen: u64::MAX, npc_cache: HashMap::new(), skels: HashMap::new(), pg: vec![], pg_edit: false, pg_sel: vec![], pg_drag: None, pg_names: HashMap::new(), pg_dirty: vec![], pg_error: false, view_cmd: None, tex_ix: HashMap::new(),
            next_part: 0, next_tex: 0, mq: VecDeque::new(), land_q: VecDeque::new(), land_names: HashMap::new(), land_active: None, land_act: vec![], land_act_new: vec![], land_keys: HashMap::new(), land_tris: vec![],
            cam: Camera { pos: [0., -1500., 800.], yaw: 0.0, pitch: -0.4 }, bright: true, fog_on: false, snap_grid: false, snap_angle: false, snap_step: 128.0, snap_deg: 45.0, snap_axis: 0, snap_tilt: true, rot_cursor: true, sel_style: 0, keys: Default::default(), drag: None, wire: false, markers: true, smoke: false, borders: false, step_animation: false, anim_frame: 0, anim_models: HashMap::new(), print_screen_down: false, coll: false, lights: false, objects: true,
            sel: BTreeSet::new(), sel_before: None, travel_draft: None, travel_markers: HashMap::new(), travel_gen: None, sel_last: None, gen_seen: u64::MAX, ext: false, grid: (0, 0), info: CellInfo::default(), models_total: 0, loading: false, last_err: String::new(), pivot: None,
            per_part: vec![], blended: HashMap::new(), visible: 0, fit_cam: None, frame_ms: 0.0, reload: false, radius: 1, rot_pivot: None, hover_id: None, hover_sel: false, land_src: HashMap::new(), static_parts: vec![], land_stamp: None, water_tiles: vec![], water_parts: vec![], hover_dist: 1500.0, hover_stale: true, door_idx: HashMap::new(), door_gen: u64::MAX, focus: None, land_edit: false, land_key: false, land_col: HashMap::new(), land_tex: HashMap::new(), land_dh: vec![], land_over: HashMap::new(), land_dirty: vec![], land_hist: vec![], land_redo: vec![], land_snap: None, land_changed: false, land_pid: HashMap::new(), land_pick_ix: HashMap::new(), menu: None, boxsel: None, hide_land: false, hide_water: false, group_scale: false, world_rot: true, group_rotate: true, land_sensitivity: 1., clip_factor: 1., land_stroke: None, land_ring: None, paint_pt: [f32::MAX; 3], land_pickhold: false, ls: Default::default(), layers: Default::default(),
        };
        r.make_builtin();
        r
    }
}

/// плоскость воды на высоте z с текстурными координатами в мировых единицах (одно повторение на 768)
/// журнал моделей, которые не удалось показать целиком (MFRCS_nif.log рядом с MFRCS.exe); каждая строка пишется один раз за запуск
fn nif_log(rel: &str, msg: &str) {
    use std::io::Write;
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let line = format!("{rel}: {msg}");
    if let Ok(mut s) = SEEN.lock() { if s.contains(&line) { return; } s.push(line.clone()); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(super::ui::exe_dir().join("MFRCS_nif.log")) { let _ = writeln!(f, "{line}"); }
}

/// координаты добавочных слоёв (от детальной текстуры до светящейся) у вершин, где этих слоёв нет
const NO_LAYERS: [f32; r3gl::VSTRIDE - 12] = [0.; r3gl::VSTRIDE - 12];

/// при переходе к соседней ячейке модели прежних мест копятся; после этого числа сцена собирается заново
const MODELS_KEPT: usize = 3000;

fn water_quad(x0: f32, y0: f32, x1: f32, y1: f32, z: f32) -> (Vec<f32>, Vec<u32>) {
    let k = 1.0 / 768.0;
    let mut v = vec![];
    for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] { v.extend_from_slice(&[x, y, z, 0., 0., 1., x * k, y * k, 1., 1., 1., 1.]); v.extend_from_slice(&NO_LAYERS); }
    (v, vec![0, 1, 2, 0, 2, 3])
}

fn box_geom(mn: V3, mx: V3) -> (Vec<f32>, Vec<u32>) {
    let mut v = vec![];
    let mut idx = vec![];
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0., 0., 1.], [[mn[0], mn[1], mx[2]], [mx[0], mn[1], mx[2]], [mx[0], mx[1], mx[2]], [mn[0], mx[1], mx[2]]]),
        ([0., 0., -1.], [[mn[0], mx[1], mn[2]], [mx[0], mx[1], mn[2]], [mx[0], mn[1], mn[2]], [mn[0], mn[1], mn[2]]]),
        ([0., -1., 0.], [[mn[0], mn[1], mn[2]], [mx[0], mn[1], mn[2]], [mx[0], mn[1], mx[2]], [mn[0], mn[1], mx[2]]]),
        ([0., 1., 0.], [[mx[0], mx[1], mn[2]], [mn[0], mx[1], mn[2]], [mn[0], mx[1], mx[2]], [mx[0], mx[1], mx[2]]]),
        ([-1., 0., 0.], [[mn[0], mx[1], mn[2]], [mn[0], mn[1], mn[2]], [mn[0], mn[1], mx[2]], [mn[0], mx[1], mx[2]]]),
        ([1., 0., 0.], [[mx[0], mn[1], mn[2]], [mx[0], mx[1], mn[2]], [mx[0], mx[1], mx[2]], [mx[0], mn[1], mx[2]]]),
    ];
    for (n, q) in faces.iter() {
        let b = (v.len() / r3gl::VSTRIDE) as u32;
        for (k, p) in q.iter().enumerate() {
            v.extend_from_slice(p); v.extend_from_slice(n); v.extend_from_slice(&[(k & 1) as f32, (k >> 1) as f32]); v.extend_from_slice(&[1.; 4]); v.extend_from_slice(&NO_LAYERS);
        }
        idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    (v, idx)
}

fn pick_of(v: &[f32], idx: &[u32]) -> (Vec<[f32; 3]>, Vec<u32>, bool) {
    let pts = v.chunks(r3gl::VSTRIDE).map(|c| [c[0], c[1], c[2]]).collect();
    (pts, idx.to_vec(), true)
}

fn group_rotation_center(edit: &EditSt, enabled: bool) -> Option<V3> {
    (enabled && edit.orig.len() > 1).then(|| {
        let sum = edit.orig.iter().fold([0.; 3], |sum, &(pos, _, _)| add(sum, pos));
        mul(sum, 1. / edit.orig.len() as f32)
    })
}

/// очередь куполов неба: такие части рисуются первыми и не обрезаются дальностью видимости
const DOME: i32 = -10_000;

/// место полупрозрачной части в очереди: дальние раньше ближних, а то, внутри чего стоит камера (купол неба), раньше всего и от большего к меньшему.
/// Расстояния округлены примерно до 8 %, чтобы соседние копии одной модели рисовались одним вызовом.
fn blend_order(dist: f32, rad: f32) -> i32 {
    let step = |v: f32| (v.max(1.0).ln() * 12.0) as i32;
    if dist < rad * 0.6 && rad > 500.0 { DOME - (rad.min(1e6) * 10.0) as i32 } else { -step(dist) }
}

impl R3 {
    /// ID LTEX по значению VTEX из LAND файла fi: таблица того же файла (как в игре), иначе ближайшего более раннего
    pub(super) fn ltex_id(&self, fi: usize, v: u16) -> Option<String> {
        if v == 0 { return None; }
        (0..=fi).rev().find_map(|f| self.land_names.get(&(f, v as u32 - 1)).map(|e| e.0.clone()))
    }

    /// ID LTEX по номеру в счёте активного плагина (номера в правке ландшафта)
    pub(super) fn act_id(&self, v: u16) -> Option<String> {
        if v == 0 { return None; }
        self.land_act.iter().find(|e| e.0 == v).map(|e| e.1.clone())
    }

    fn key_of(&mut self, id: Option<String>) -> u16 {
        let Some(id) = id else { return 0 };
        let n = self.land_keys.len() as u16 + 1;
        *self.land_keys.entry(id.to_lowercase()).or_insert(n)
    }

    fn key_id(&self, key: u16) -> Option<String> {
        if key == 0 { return None; }
        self.land_keys.iter().find(|e| *e.1 == key).map(|e| e.0.clone())
    }

    /// номера VTEX ячейки -> общие ключи текстур; edited = номера из правки (счёт активного плагина)
    fn tile_keys(&mut self, fi: usize, edited: bool, t: &[u16; 256]) -> [u16; 256] {
        let mut out = [0u16; 256];
        for i in 0..256 {
            let id = if edited && self.land_active.is_some() { self.act_id(t[i]).or_else(|| self.ltex_id(fi, t[i])) } else { self.ltex_id(fi, t[i]) };
            out[i] = self.key_of(id);
        }
        out
    }
}

impl R3 {
    /// индекс модели по пути (создает запись и ставит в очередь загрузки, если ее еще нет)
    pub(super) fn model_for(&mut self, path: String) -> usize {
        let key = path.to_lowercase();
        if let Some(&i) = self.model_ix.get(&key) { return i; }
        let marker = key.contains("marker");
        let i = self.models.len();
        self.models.push(ModelE { path, st: MState::Pending, triangles: 0, parts: vec![], mparts: vec![], sparts: vec![], pick: Arc::new(PickData { parts: vec![] }), bmin: [0.; 3], bmax: [0.; 3], center: [0.; 3], rad: 1.0, marker });
        self.model_ix.insert(key, i);
        self.mq.push_back(i);
        i
    }

    fn make_builtin(&mut self) {
        // 0: заглушка для NPC (нет модели в записи), 1: модель не найдена
        let defs: [(V3, V3, [f32; 4], &str); 2] = [([-18., -18., 0.], [18., 18., 128.], [0.95, 0.65, 0.25, 1.0], "npc"), ([-12., -12., 0.], [12., 12., 24.], [0.85, 0.30, 0.30, 1.0], "missing")];
        for (mn, mx, col, name) in defs {
            let (v, idx) = box_geom(mn, mx);
            let pid = self.next_part; self.next_part += 1;
            let pick = pick_of(&v, &idx);
            if let Ok(mut s) = self.shared.lock() { s.parts_new.push((pid, PartData { verts: v, idx, env: None, detail: None, decal: None, glow: None, bump: None, material_ambient: [0.0; 3], emissive: [0.0; 3], tex: None, mode: 0, thr: 0, two: false, col, clamp: 3, kind: KIND_MODEL })); }
            let c = mul(add(mn, mx), 0.5);
            self.models.push(ModelE { path: format!("*{name}"), st: MState::Ready, triangles: 0, parts: vec![pid], mparts: vec![], sparts: vec![], pick: Arc::new(PickData { parts: vec![pick] }), bmin: mn, bmax: mx, center: c, rad: len(sub(mx, c)), marker: false });
        }
    }

    /// переход в соседнюю ячейку: загруженные модели и текстуры остаются, большая часть их нужна и там
    fn leave_cell(&mut self) {
        self.pivot = None;
        self.anim_frame = 0;
        self.insts.clear();
        self.cell_objects.clear();
        self.sel.clear();
    }

    pub fn reset_scene(&mut self) {
        self.leave_cell();
        self.anim_models.clear();
        self.mq.clear();
        self.land_q.clear();
        self.land_tris.clear();
        self.static_parts.clear();
        self.land_stamp = None;
        self.water_tiles.clear();
        self.water_parts.clear();
        self.land_pid.clear(); self.land_pick_ix.clear();
        self.npc_cache.clear();
        self.models.clear();
        self.model_ix.clear();
        self.tex_ix.clear();
        self.next_part = 0;
        self.blended.clear();
        self.next_tex = 0;
        if let Ok(mut s) = self.shared.lock() { s.clear = true; s.parts_new.clear(); s.parts_remove.clear(); s.tex_new.clear(); s.tex_bytes = 0; s.tex_wait = 0; s.tex_bad.clear(); s.scene += 1; }
        self.make_builtin();
    }
}

// ---------------------------------------------------------------- загрузка ячейки

impl App {
    pub(super) fn r3_base_info(&self, id: &str) -> Option<BaseInfo> {
        let lc = id.to_lowercase();
        const TAGS: [&[u8; 4]; 20] = [b"LEVC", b"STAT", b"DOOR", b"ACTI", b"CONT", b"CREA", b"NPC_", b"LIGH", b"MISC", b"WEAP", b"ARMO", b"CLOT", b"BOOK", b"INGR", b"ALCH", b"APPA", b"LOCK", b"PROB", b"REPA", b"BODY"];
        for t in TAGS.iter() {
            let Some(&(fi, ri)) = self.win.get(&(String::from_utf8_lossy(&t[..]).to_string(), lc.clone())) else { continue };
            let f = &self.files[fi];
            let mut model = None;
            let mut radius = None;
            let mut lcol = [1.0f32; 3];
            let mut bsc = 1.0f32;
            for (st, d) in subs(f.raw(ri)) {
                match &st {
                    b"MODL" => { let m = text(f.enc, d); if !m.trim().is_empty() { model = Some(m); } }
                    b"XSCL" if **t == *b"CREA" && d.len() >= 4 => { let v = le_f32(d, 0); if v > 0.0 && v.is_finite() { bsc = v; } }
                    b"LHDT" | b"DATA" if **t == *b"LIGH" && d.len() >= 19 => { radius = Some(le_u32(d, 12) as f32); lcol = [d[16] as f32 / 255.0, d[17] as f32 / 255.0, d[18] as f32 / 255.0]; }
                    _ => {}
                }
            }
            return Some(BaseInfo { tag: **t, model, radius, lcol, bsc });
        }
        None
    }

    /// индекс назначений дверей: ключ - имя интерьера (строчными) или "x,y" внешней ячейки
    pub(super) fn r3_door_index(&self, r3: &mut R3) {
        if r3.door_gen == self.gen { return; }
        r3.door_gen = self.gen;
        let mut m: HashMap<(String, u32), (String, DoorSrc)> = HashMap::new();
        for (fi, file) in self.files.iter().enumerate() {
            let masters = masters_of(file);
            let own = file.name().to_lowercase();
            for (ri, rec) in file.recs.iter().enumerate() {
                if &rec.tag != b"CELL" || rec.hidden { continue; }
                let cell = if rec.extra.is_empty() { CellKey::Int(rec.id.to_lowercase()) } else { CellKey::Ext(rec.extra.clone()) };
                let mut key: Option<(String, u32)> = None;
                let mut dodt: Option<(V3, V3)> = None;
                let mut dnam = String::new();
                let mut dele = false;
                let mut fin = |key: &mut Option<(String, u32)>, dodt: &mut Option<(V3, V3)>, dnam: &mut String, dele: &mut bool, m: &mut HashMap<(String, u32), (String, DoorSrc)>| {
                    if let Some(k) = key.take() {
                        match (dodt.take(), *dele) {
                            (Some((p, r)), false) => {
                                let ck = if dnam.trim().is_empty() { format!("{},{}", (p[0] / 8192.0).floor() as i32, (p[1] / 8192.0).floor() as i32) } else { dnam.to_lowercase() };
                                let src = DoorSrc { pos: p, rot: r, owner: k.0.clone(), num: k.1, file: fi, rec: ri, cell: cell.clone(), dest_cell: dnam.clone() };
                                m.insert(k, (ck, src));
                            }
                            _ => { m.remove(&k); }
                        }
                    }
                    dnam.clear(); *dele = false;
                };
                for (t, d) in subs(file.raw(ri)) {
                    match &t {
                        b"FRMR" => {
                            fin(&mut key, &mut dodt, &mut dnam, &mut dele, &mut m);
                            let v = le_u32(d, 0);
                            let mi = (v >> 24) as usize;
                            let owner = if mi == 0 { own.clone() } else { masters.get(mi - 1).cloned().unwrap_or_default() };
                            key = Some((owner, v & 0xFFFFFF));
                        }
                        b"DODT" if d.len() >= 24 => { dodt = Some(([le_f32(d, 0), le_f32(d, 4), le_f32(d, 8)], [le_f32(d, 12), le_f32(d, 16), le_f32(d, 20)])); }
                        b"DNAM" if key.is_some() => { dnam = text(file.enc, d); }
                        b"DELE" if key.is_some() => { dele = true; }
                        _ => {}
                    }
                }
                fin(&mut key, &mut dodt, &mut dnam, &mut dele, &mut m);
            }
        }
        let mut idx: HashMap<String, Vec<DoorSrc>> = HashMap::new();
        let mut all: Vec<(String, DoorSrc)> = m.into_values().collect();
        all.sort_by(|a, b| (&a.1.owner, a.1.num).cmp(&(&b.1.owner, b.1.num)));
        for (ck, src) in all { idx.entry(ck).or_default().push(src); }
        r3.door_idx = idx;
    }

    /// сколько стрелок DoorMarker TES CS показывает в ячейке: интерьер по имени, экстерьер по сетке
    pub fn ensure_door_idx(&mut self) {
        let mut r3 = std::mem::take(&mut self.r3);
        self.r3_door_index(&mut r3);
        self.r3 = r3;
    }

    fn door_key(key: &CellKey) -> String { match key { CellKey::Int(n) => n.to_lowercase(), CellKey::Ext(g) => g.replace(' ', "") } }

    /// стрелки DoorMarker ячейки (индекс дверей должен быть готов: ensure_door_idx)
    pub fn door_markers_of(&self, key: &CellKey) -> Vec<DoorSrc> { self.r3.door_idx.get(&Self::door_key(key)).cloned().unwrap_or_default() }


    /// загружает ячейку (запись f,r) в окно рендера
    fn r3_travel_index(&self, r3: &mut R3) {
        if r3.travel_gen == Some(self.gen) { return; }
        r3.travel_gen = Some(self.gen);
        r3.travel_markers.clear();
        for tag in [b"NPC_", b"CREA"] {
            for &(f, r) in self.by_type.get(tag).into_iter().flatten() {
                let file = &self.files[f];
                if file.recs[r].deleted() { continue; }
                let mut subs = subs(file.raw(r)).into_iter().peekable();
                while let Some((tag, data)) = subs.next() {
                    if &tag != b"DODT" || data.len() < 24 { continue; }
                    let pos = std::array::from_fn(|i| le_f32(data, i * 4));
                    let rot = std::array::from_fn(|i| le_f32(data, 12 + i * 4));
                    let cell = if subs.peek().is_some_and(|(tag, _)| tag == b"DNAM") {
                        text(file.enc, subs.next().unwrap().1)
                    } else { String::new() };
                    if !pos.iter().chain(rot.iter()).all(|v| v.is_finite()) { continue; }
                    let rows = r3.travel_markers.entry(travel_cell(&cell, pos)).or_default();
                    if !rows.contains(&(pos, rot)) { rows.push((pos, rot)); }
                }
            }
        }
    }

    pub fn r3_load_cell(&mut self, f: usize, r: usize) {
        let mut r3 = std::mem::take(&mut self.r3);
        for (_, (preview, _)) in r3.anim_models.drain() {
            let model = &mut r3.models[preview];
            if let Ok(mut shared) = r3.shared.lock() { shared.parts_remove.append(&mut model.parts); }
            model.pick = Arc::new(PickData { parts: vec![] });
            model.st = MState::Failed;
        }

        let same = r3.cell == Some((f, r));
        let (mut id, extra) = { let rec = &self.files[f].recs[r]; (rec.id.clone(), rec.extra.clone()) };
        let ext = !extra.is_empty();
        let near = ext && r3.ext && r3.cell.is_some() && r3.models.len() < MODELS_KEPT && extra.split_once(',')
            .and_then(|(x, y)| Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?)))
            .is_some_and(|(x, y)| (x - r3.grid.0).abs().max((y - r3.grid.1).abs()) <= 2 * self.st.ext_radius.clamp(0, 2) + 1);
        if same { r3.insts.clear(); }
        else if near { r3.leave_cell(); }
        else { r3.reset_scene(); }
        r3.cell = Some((f, r));
        if ext && id.is_empty() { id = self.cell_title(f, r); }
        r3.ext = ext;
        let mut grid = (0, 0);
        if ext {
            let mut it = extra.split(',');
            grid = (it.next().and_then(|x| x.parse().ok()).unwrap_or(0), it.next().and_then(|x| x.parse().ok()).unwrap_or(0));
        }
        r3.grid = grid;
        r3.title = if ext { if id.is_empty() { format!("({}, {})", grid.0, grid.1) } else { format!("{id} ({}, {})", grid.0, grid.1) } } else { id.clone() };
        let rad = if ext { self.st.ext_radius.clamp(0, 2) } else { 0 };
        r3.radius = rad;
        let want: Vec<(i32, i32)> = if ext { let mut v = vec![]; for dy in -rad..=rad { for dx in -rad..=rad { v.push((grid.0 + dx, grid.1 + dy)); } } v } else { vec![] };
        // сливаем объекты всех записей нужных ячеек: последний файл побеждает по ключу (владелец, номер)
        let mut refs: Vec<RefE> = vec![];
        let mut ix: HashMap<(String, u32), usize> = HashMap::new();
        let mut info = CellInfo::default();
        let mut land: HashMap<(i32, i32), (usize, usize)> = HashMap::new();
        let mut cell_water: HashMap<(i32, i32), f32> = HashMap::new();
        let mut pg_src: HashMap<(i32, i32), (usize, usize)> = HashMap::new();
        let mut pg_names: HashMap<(i32, i32), String> = HashMap::new();
        // таблицы LTEX перечитываются при каждой загрузке: после записи ландшафта в плагине могут появиться новые
        r3.land_names.clear();
        for (fi, file) in self.files.iter().enumerate() {
            let masters = masters_of(file);
            let own = file.name().to_lowercase();
            for (ri, rec) in file.recs.iter().enumerate() {
                if rec.hidden { continue; }
                if &rec.tag == b"CELL" {
                    let hit = if ext { want.iter().any(|g| rec.extra == format!("{},{}", g.0, g.1)) } else { rec.extra.is_empty() && rec.id.eq_ignore_ascii_case(&id) };
                    if hit {
                        let mut ci = CellInfo::default();
                        parse_cell(file, fi, ri, &masters, &own, &mut refs, &mut ix, &mut ci);
                        if ext { if let Some(g) = want.iter().find(|g| rec.extra == format!("{},{}", g.0, g.1)) { pg_names.insert(*g, rec.id.clone()); } }
                        if ext { let mut it = rec.extra.split(','); if let (Some(x), Some(y)) = (it.next().and_then(|v| v.parse::<i32>().ok()), it.next().and_then(|v| v.parse::<i32>().ok())) { cell_water.insert((x, y), ci.water.unwrap_or(0.0)); } }
                        if !ext || (rec.extra == extra) { info = ci; }
                    }
                } else if ext && &rec.tag == b"LAND" {
                    if let Some(g) = want.iter().find(|g| rec.extra == format!("{},{}", g.0, g.1)) { land.insert(*g, (fi, ri)); }
                } else if &rec.tag == b"PGRD" {
                    if ext { if let Some(g) = want.iter().find(|g| rec.extra == format!("{},{}", g.0, g.1)) { pg_src.insert(*g, (fi, ri)); } }
                    else if rec.extra.is_empty() && rec.id.eq_ignore_ascii_case(&id) { pg_src.insert((0, 0), (fi, ri)); }
                } else if &rec.tag == b"LTEX" && !rec.deleted() {
                    let mut idx = None; let mut name = String::new();
                    for (st, d) in subs(file.raw(ri)) { match &st { b"INTV" => idx = Some(le_u32(d, 0)), b"DATA" => name = text(file.enc, d), _ => {} } }
                    if let Some(i) = idx { r3.land_names.insert((fi, i), (rec.id.clone(), name)); }
                }
            }
        }
        r3.info = info;
        // путевые сетки: победившие записи PGRD (последний файл побеждает)
        let keep_pg = same && r3.pg_edit && !r3.pg_dirty.is_empty();
        if !keep_pg { r3.pg.clear(); }
        let mut keys: Vec<(i32, i32)> = if keep_pg { vec![] } else { pg_src.keys().cloned().collect() };
        keys.sort();
        for g in keys {
            let (pf, pr) = pg_src[&g];
            if let Some(v) = self.files[pf].record_json(pr).ok().and_then(|v| mfrcs::pgrid::PGrid::from_json(&v, ext, Some((pf, pr)))) { r3.pg.push(v); }
        }
        r3.pg_names = pg_names;
        if !same {
            r3.pg_sel.clear();
            r3.pg_drag = None;
        } else {
            // Undo and reload can remove the point that was selected before the edit.
            let grids = &r3.pg;
            r3.pg_sel.retain(|(coords, point)| grids.iter().any(|grid| {
                grid.grid == *coords && (*point as usize) < grid.pts.len()
            }));
        }
        // экземпляры
        let mut cache: HashMap<String, Option<BaseInfo>> = HashMap::new();
        let mut want_models: Vec<usize> = vec![];
        let show_deleted = r3.show_deleted;
        let active = self.active;
        for re in refs.iter() {
            // удалённый активным плагином объект мастера: рисуем его прежнюю версию серой
            let ghost = re.deleted && show_deleted && re.prev.is_some() && Some(re.file) == active;
            if (re.deleted && !ghost) || re.id.is_empty() { continue; }
            let ghost_src;
            let re = if ghost {
                let (id, pos, rot, scale) = re.prev.clone().unwrap();
                ghost_src = RefE { id, pos, rot, scale, ..re.clone() };
                &ghost_src
            } else { re };
            if re.id.is_empty() { continue; }
            let lc = re.id.to_lowercase();
            if !cache.contains_key(&lc) { let b = self.r3_base_info(&re.id); cache.insert(lc.clone(), b); }
            let Some(bi) = cache.get(&lc).and_then(|b| b.as_ref()) else { continue };
            let mi = match &bi.model {
                // у NPC своя модель = свой скелет/анимация, тело и одежда собираются из частей на нём
                Some(_) if &bi.tag == b"NPC_" => r3.model_for(format!("*NPC\\{}\\{:x}", re.id, self.npc_sig(&re.id))),
                Some(m) => {
                    let path = if m.to_lowercase().starts_with("meshes\\") { m.clone() } else { format!("Meshes\\{m}") };
                    r3.model_for(path)
                }
                None if &bi.tag == b"NPC_" => r3.model_for(format!("*NPC\\{}\\{:x}", re.id, self.npc_sig(&re.id))),
                None if &bi.tag == b"LEVC" => r3.model_for("Meshes\\marker_creature.nif".to_string()),
                None => if &bi.tag == b"CREA" { 0 } else if &bi.tag == b"LIGH" { usize::MAX } else { 1 },
            };
            let mat = obj_matrix(re.pos, re.rot, (if re.scale > 0.0 { re.scale } else { 1.0 }) * bi.bsc);
            let sc = if re.scale > 0.0 { re.scale } else { 1.0 };
            if mi != usize::MAX { r3.insts.push(SInst { bsc: bi.bsc, model: mi, mat, inv: inv_affine(&mat), pos: re.pos, rot: re.rot, sc, id: re.id.clone(), tag: bi.tag, owner: re.owner.clone(), num: re.num, file: re.file, rec: re.rec, light: bi.radius, lcol: bi.lcol, wc: re.pos, wr: 50.0, marker: r3.models[mi].marker, ghost }); }
            if bi.radius.is_some() && bi.model.is_none() {
                let lm = r3.model_for("Meshes\\marker_light.nif".to_string());
                let mat = obj_matrix(re.pos, [0.; 3], 1.0);
                r3.insts.push(SInst { bsc: 1.0, model: lm, mat, inv: inv_affine(&mat), pos: re.pos, rot: [0.; 3], sc: 1.0, id: re.id.clone(), tag: bi.tag, owner: re.owner.clone(), num: re.num, file: re.file, rec: re.rec, light: bi.radius, lcol: bi.lcol, wc: re.pos, wr: 50.0, marker: true, ghost });
            }
        }
        r3.cell_objects = r3.insts.iter().enumerate()
            .filter(|(_, inst)| !ext || self.files[inst.file].recs[inst.rec].extra == extra)
            .map(|(i, _)| i).collect();
        // стрелки дверей: точки назначения телепортов других ячеек, попадающие в эту ячейку (как в TES CS)
        self.r3_door_index(&mut r3);
        let mut dests: Vec<DoorSrc> = vec![];
        if ext { for g in &want { if let Some(v) = r3.door_idx.get(&format!("{},{}", g.0, g.1)) { dests.extend(v.iter().cloned()); } } }
        else if let Some(v) = r3.door_idx.get(&id.to_lowercase()) { dests.extend(v.iter().cloned()); }
        if !dests.is_empty() {
            let am = r3.model_for("Meshes\\marker_arrow.nif".to_string());
            for d in dests {
                let (p, rot) = (d.pos, d.rot);
                let mat = obj_matrix(p, rot, 1.0);
                r3.insts.push(SInst { bsc: 1.0, model: am, mat, inv: inv_affine(&mat), pos: p, rot, sc: 1.0, id: "DoorMarker".to_string(), tag: *b"STAT", owner: String::new(), num: 0, file: usize::MAX, rec: 0, light: None, lcol: [1.0; 3], wc: p, wr: 50.0, marker: true, ghost: false });
            }
        }
        self.r3_travel_index(&mut r3);
        let travel_cells = if ext {
            want.iter().map(|(x, y)| CellKey::Ext(format!("{x},{y}"))).collect()
        } else { vec![CellKey::Int(id.to_lowercase())] };
        for cell in travel_cells {
            if let Some(markers) = r3.travel_markers.get(&cell).cloned() {
                for (pos, rot) in markers { r3.push_travel_marker(TRAVEL_MARKER, pos, rot); }
            }
        }
        let water = if ext {
            let mut cells: Vec<_> = cell_water.into_iter().collect();
            cells.sort_by_key(|(grid, _)| *grid);
            cells.into_iter().map(|((x, y), z)| {
                let (x, y) = (x as f32 * 8192.0, y as f32 * 8192.0);
                ([x, y, z], [x + 8192.0, y + 8192.0, z])
            }).collect()
        } else if r3.info.has_water {
            let z = r3.info.water.unwrap_or(0.0);
            let mut center = [0.0; 3];
            let mut n = 0;
            for inst in r3.insts.iter().filter(|s| !s.marker) {
                center = add(center, inst.pos);
                n += 1;
            }
            center = mul(center, 1.0 / n.max(1) as f32);
            vec![([center[0] - 90000.0, center[1] - 90000.0, z], [center[0] + 90000.0, center[1] + 90000.0, z])]
        } else { vec![] };
        if r3.water_tiles != water {
            if let Ok(mut shared) = r3.shared.lock() { shared.parts_remove.append(&mut r3.water_parts); }
            let tex = self.r3_tex(&mut r3, "water\\water00.dds");
            let col = match (ext, tex.is_some()) {
                (true, true) => [0.85, 1.35, 1.8, 0.19],
                (true, false) => [0.20, 0.38, 0.52, 0.17],
                (false, true) => [1.55, 1.55, 1.6, 0.17],
                (false, false) => [0.50, 0.52, 0.55, 0.15],
            };
            for &(lo, hi) in &water {
                let (verts, idx) = water_quad(lo[0], lo[1], hi[0], hi[1], lo[2]);
                let id = r3.next_part;
                r3.next_part += 1;
                if let Ok(mut shared) = r3.shared.lock() {
                    shared.parts_new.push((id, PartData { verts, idx, env: None, detail: None, decal: None, glow: None, bump: None, material_ambient: [0.0; 3], emissive: [0.0; 3], tex, mode: 2, thr: 0, two: true, col, clamp: 3, kind: KIND_WATER }));
                }
                r3.water_parts.push(id);
            }
            r3.water_tiles = water;
        }
        r3.models_total = r3.models.iter().filter(|m| m.st == MState::Pending).count();
        use std::hash::{Hash, Hasher};
        let mut stamp = std::collections::hash_map::DefaultHasher::new();
        for g in &want {
            if let Some(&(f, r)) = land.get(g) {
                g.hash(&mut stamp);
                self.files[f].raw(r).hash(&mut stamp);
            }
        }
        let stamp = stamp.finish();
        if r3.land_stamp != Some(stamp) {
            if let Ok(mut shared) = r3.shared.lock() { shared.parts_remove.append(&mut r3.static_parts); }
            r3.land_q.clear();
            r3.land_tris.clear();
            r3.land_pid.clear();
            r3.land_pick_ix.clear();
            r3.land_q.extend(want.iter().filter(|g| land.contains_key(g)).copied());
            r3.land_stamp = Some(stamp);
        }
        r3.land_src = land;
        r3.loading = true;
        r3.gen_seen = self.gen;
        // камера сразу у места загрузки; когда размеры моделей станут известны, вид уточнится, если его не меняли
        if !same { r3.fit_view(); r3.fit_cam = Some(r3.cam); }
        self.r3 = r3;
        self.st.render_win = true;
        self.layers_resolve();
    }
}

// ---------------------------------------------------------------- порционная загрузка моделей, текстур, ландшафта

impl App {
    fn r3_tex(&mut self, r3: &mut R3, name: &str) -> Option<usize> {
        let mut key = name.replace('/', "\\").to_lowercase();
        if key.starts_with("textures\\") { key = key[9..].to_string(); }
        if let Some(t) = r3.tex_ix.get(&key) { return *t; }
        r3log(&format!("T {key}"));
        let res = self.assets.packed("Textures", &key).map(|bytes| {
            let id = r3.next_tex; r3.next_tex += 1;
            r3gl::decode(&r3.shared, id, key.clone(), bytes);
            id
        });
        r3.tex_ix.insert(key, res);
        res
    }

    fn r3_load_model(&mut self, r3: &mut R3, mi: usize) {
        let path = r3.models[mi].path.clone();
        let rel = path.splitn(2, '\\').nth(1).unwrap_or(&path).to_string();
        r3log(&format!("M {rel}"));
        let is_npc = path.starts_with("*NPC\\");
        let bytes = if is_npc { None } else { self.assets.read("Meshes", &rel) };
        let parts = if is_npc { let p = self.npc_parts(r3, &rel, None); if p.is_empty() { None } else { Some(p) } } else { match &bytes { None => { r3log(&format!("NOFILE {rel}")); None } Some(b) => match nifview::extract(b, r3.models[mi].marker) { Ok(p) => { if p.is_empty() { r3log(&format!("EMPTY {rel}")); nif_log(&rel, "в модели нет геометрии"); } for w in nifview::take_warnings() { nif_log(&rel, &w); } Some(p) } Err(e) => { r3log(&format!("ERR {rel}: {e}")); nif_log(&rel, &e); let _ = nifview::take_warnings(); None } } } };
        // у существ модель из записи бывает голым скелетом без геометрии (dwwlk.nif), а тело лежит в x-версии рядом (xdwwlk.nif), как ее грузит игра
        let parts = if !is_npc && parts.as_ref().map_or(true, |p| p.is_empty()) {
            let (dir, file) = match rel.rfind(['\\', '/']) { Some(i) => (&rel[..=i], &rel[i + 1..]), None => ("", rel.as_str()) };
            let alt = format!("{dir}x{file}");
            match self.assets.read("Meshes", &alt).and_then(|b| nifview::extract(&b, r3.models[mi].marker).ok()) { Some(p) if !p.is_empty() => { let _ = nifview::take_warnings(); r3log(&format!("XALT {alt}")); Some(p) } _ => parts }
        } else { parts };
        let Some(parts) = parts.filter(|p| !p.is_empty()) else { let fb = if is_npc { 0 } else { 1 }; r3.models[mi].st = MState::Failed; r3.models[mi].parts = r3.models[fb].parts.clone(); r3.models[mi].pick = r3.models[fb].pick.clone(); r3.models[mi].bmin = r3.models[fb].bmin; r3.models[mi].bmax = r3.models[fb].bmax; r3.models[mi].center = r3.models[fb].center; r3.models[mi].rad = r3.models[fb].rad; return; };
        self.r3_upload_model(r3, mi, parts, false);
    }

    fn r3_upload_model(&mut self, r3: &mut R3, mi: usize, parts: Vec<nifview::RawPart>, replace: bool) {
        let path = r3.models[mi].path.clone();
        let old = if replace { std::mem::take(&mut r3.models[mi].parts) } else { vec![] };
        let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
        let any_vis = parts.iter().any(|p| !p.coll);
        let any_solid = parts.iter().any(|p| !p.coll && !p.bill);
        for p in parts.iter().filter(|p| if any_solid { !p.coll && !p.bill } else { !any_vis || !p.coll }) { for v in &p.v { for k in 0..3 { mn[k] = mn[k].min(v[k]); mx[k] = mx[k].max(v[k]); } } }
        let mut ids = vec![];
        let mut mids = vec![];
        let mut sids = vec![];
        let mut pick = PickData { parts: vec![] };
        for (part_index, p) in parts.iter().enumerate() {
            let tex = p.tex.as_ref().and_then(|t| self.r3_tex(r3, t));
            let env = p.env.as_ref().and_then(|t| self.r3_tex(r3, t));
            let detail = p.detail.as_ref().and_then(|d| self.r3_tex(r3, &d.texture).map(|id| (id, d.clamp)));
            let decal = p.decal.as_ref().and_then(|d| self.r3_tex(r3, &d.texture).map(|id| (id, d.clamp)));
            let glow = p.glow.as_ref().and_then(|d| self.r3_tex(r3, &d.texture).map(|id| (id, d.clamp)));
            let bump = p.bump.as_ref().filter(|_| env.is_some()).and_then(|b| {
                self.r3_tex(r3, &b.map.texture).map(|id| BumpData {
                    id, clamp: b.map.clamp, luma: b.luma, matrix: b.matrix,
                })
            });
            let grey = p.tex.is_some() && tex.is_none();
            let n = p.v.len();
            let mut verts = Vec::with_capacity(n * r3gl::VSTRIDE);
            for i in 0..n {
                let (pos, nrm) = match &p.face { Some(f) => (f.center, f.at[i]), None => (p.v[i], p.n.get(i).copied().unwrap_or([0., 0., 1.])) };
                verts.extend_from_slice(&pos);
                verts.extend_from_slice(&nrm);
                verts.extend_from_slice(p.uv.get(i).unwrap_or(&[0., 0.]));
                let default_color = [1., 1., 1., if decal.is_some() { p.alpha } else { 1.0 }];
                verts.extend_from_slice(p.c.get(i).unwrap_or(&default_color));
                verts.extend_from_slice(p.detail.as_ref().and_then(|d| d.uv.get(i)).unwrap_or(&[0.0; 2]));
                verts.extend_from_slice(p.bump.as_ref().and_then(|b| b.map.uv.get(i)).unwrap_or(&[0.0; 2]));
                verts.extend_from_slice(p.decal.as_ref().and_then(|d| d.uv.get(i)).unwrap_or(&[0.0; 2]));
                verts.extend_from_slice(p.glow.as_ref().and_then(|d| d.uv.get(i)).unwrap_or(&[0.0; 2]));
            }
            if !p.coll && !p.bill { pick.parts.push((p.v.clone(), p.idx.clone(), p.two)); }
            let pid = old.get(part_index).copied().unwrap_or_else(|| {
                let id = r3.next_part;
                r3.next_part += 1;
                id
            });
            let col = if grey { [0.62, 0.60, 0.56, 1.0] } else { [p.col[0], p.col[1], p.col[2], if p.mode == 2 || p.mode == 6 { p.alpha } else { 1.0 }] };
            // лампочка источника света без модели: колба полупрозрачная, как в TES CS (крестик остаётся сплошным)
            let glass = path.to_lowercase().ends_with("marker_light.nif") && p.idx.len() / 3 > 24;
            let col = if glass { [col[0], col[1], col[2], 0.42] } else { col };
            if let Ok(mut s) = r3.shared.lock() { s.parts_new.push((pid, PartData { verts, idx: p.idx.clone(), env, detail, decal, glow, bump, material_ambient: if grey { [0.0; 3] } else { p.ambient }, emissive: if grey { [0.0; 3] } else { p.emissive }, tex, mode: if glass { 2 } else { p.mode }, thr: p.thr, two: p.two, col, clamp: p.clamp, kind: if p.coll { KIND_COLL } else if p.bill { KIND_BILL } else if let Some(f) = &p.face { if f.pole { KIND_POLE } else { KIND_FACE } } else { KIND_MODEL } })); }
            let soft = !p.coll && (glass || p.mode == 2 || p.mode == 6);
            if soft && !p.v.is_empty() {
                let (lo, hi) = p.v.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), v| (std::array::from_fn(|k| lo[k].min(v[k])), std::array::from_fn(|k| hi[k].max(v[k]))));
                r3.blended.insert(pid, (mul(add(lo, hi), 0.5), len(sub(hi, lo)) * 0.5));
            } else { r3.blended.remove(&pid); }
            ids.push(pid);
            if p.mk { mids.push(pid); }
            // дым и туман (частицы без огня и искр) можно скрыть: остаётся каркас объекта
            if p.bill && { let t = p.tex.as_deref().unwrap_or("").to_lowercase(); !(t.contains("fire") || t.contains("flame") || t.contains("spark")) } { sids.push(pid); }
        }
        if old.len() > parts.len() {
            if let Ok(mut s) = r3.shared.lock() { s.parts_remove.extend(&old[parts.len()..]); }
        }
        let c = mul(add(mn, mx), 0.5);
        let m = &mut r3.models[mi];
        m.triangles = parts.iter().filter(|part| !part.coll && !part.mk).map(|part| part.idx.len() / 3).sum();
        m.mparts = mids; m.sparts = sids; m.parts = ids; m.pick = Arc::new(pick); m.bmin = mn; m.bmax = mx; m.center = c; m.rad = len(sub(mx, c)).max(1.0); m.st = MState::Ready;
    }

    fn r3_step_animation(&mut self) {
        let mut r3 = std::mem::take(&mut self.r3);
        let selected = r3.sel_last.filter(|i| r3.sel.contains(i)).or_else(|| r3.sel.iter().min().copied());
        let mut targets: Vec<_> = if let Some(i) = selected { vec![i] } else {
            r3.per_part.iter().flatten().map(|&i| i as usize).collect()
        };
        targets.sort_unstable();
        targets.dedup();
        let mut updated = 0;
        for i in targets {
            let Some(inst) = r3.insts.get(i) else { continue };
            if inst.marker || inst.model < 2 || r3.models[inst.model].st != MState::Ready { continue; }
            if selected.is_none() && matches!(&inst.tag, b"CREA" | b"NPC_") { continue; }
            if &inst.tag == b"CREA" {
                let kind = &inst.id;
                let inherited = self.win.get(&("CREA".into(), kind.to_lowercase())).and_then(|&(fi, ri)| {
                    let file = &self.files[fi];
                    subs(file.raw(ri)).into_iter().find(|(tag, _)| tag == b"CNAM").map(|(_, d)| text(file.enc, d))
                });
                let sound = self.by_type.get(b"SNDG").into_iter().flatten().filter_map(|&(fi, ri)| {
                    let file = &self.files[fi];
                    let mut source = None;
                    let mut snd = None;
                    let mut ty = u32::MAX;
                    for (tag, data) in subs(file.raw(ri)) {
                        match &tag {
                            b"CNAM" => source = Some(text(file.enc, data)),
                            b"SNAM" => snd = Some(text(file.enc, data)),
                            b"DATA" if data.len() == 4 => ty = le_u32(data, 0),
                            _ => {}
                        }
                    }
                    let source = source?;
                    let rank = if source.eq_ignore_ascii_case(kind) { 0 } else if inherited.as_deref().is_some_and(|p| !p.is_empty() && p.eq_ignore_ascii_case(&source)) { 1 } else { return None; };
                    snd.filter(|s| !s.is_empty()).map(|s| (rank, ty, s))
                }).min().map(|(_, _, s)| s);
                if let Some(sound) = sound { self.play_sound_id(&sound); }
            }
            let mi = inst.model;
            let path = r3.models[mi].path.clone();
            let Some((prefix, relative)) = path.split_once('\\') else { continue };
            let frame = r3.anim_models.get(&i).map_or(0, |(_, frame)| frame.wrapping_add(1));
            let parts = if prefix == "*NPC" {
                self.npc_parts(&mut r3, relative, Some(frame))
            } else {
                let mut at = |name: &str| {
                    let bytes = self.assets.read("Meshes", name)?;
                    let kf = super::animation::companion(&mut self.assets, name);
                    let preview = super::animation::frame(&bytes, kf.as_deref(), frame)?;
                    nifview::extract(&preview, false).ok().filter(|parts| !parts.is_empty())
                };
                at(relative).or_else(|| {
                    let (dir, name) = relative.rsplit_once('\\').map_or(("", relative), |(dir, name)| (dir, name));
                    let alternate = if dir.is_empty() { format!("x{name}") } else { format!("{dir}\\x{name}") };
                    at(&alternate)
                }).unwrap_or_default()
            };
            if parts.is_empty() { continue; }
            let preview = if let Some(&(preview, _)) = r3.anim_models.get(&i) { preview } else {
                let preview = r3.models.len();
                r3.models.push(ModelE {
                    path, st: MState::Pending, triangles: 0, parts: vec![], mparts: vec![], sparts: vec![],
                    pick: Arc::new(PickData { parts: vec![] }), bmin: [0.; 3], bmax: [0.; 3],
                    center: [0.; 3], rad: 1., marker: false,
                });
                preview
            };
            r3.anim_models.insert(i, (preview, frame));
            r3.anim_frame = frame;
            self.r3_upload_model(&mut r3, preview, parts, true);
            r3.insts[i].model = preview;
            updated += 1;
        }
        if updated > 0 {
            r3log(&format!("ANIMATION frame={} models={updated}", r3.anim_frame));
            self.log(format!("{} {}", tl("Animation frame"), r3.anim_frame));
        } else {
            self.log(tl("No supported animation in the selected or visible models."));
        }
        self.r3 = r3;
    }

    fn r3_build_land(&mut self, r3: &mut R3, g: (i32, i32)) {
        let Some(&(fi, ri)) = r3.land_src.get(&g) else { return };
        let (mut hoff, mut hd, mut nm, mut cl, mut vt) = (0f32, vec![], vec![], vec![], vec![]);
        for (t, d) in subs(self.files[fi].raw(ri)) {
            match &t {
                b"VHGT" if d.len() >= 4 + 4225 => { hoff = le_f32(d, 0); hd = d[4..4 + 4225].iter().map(|&b| b as i8).collect::<Vec<i8>>(); }
                b"VNML" if d.len() >= 12675 => nm = d[..12675].iter().map(|&b| b as i8).collect::<Vec<i8>>(),
                b"VCLR" if d.len() >= 12675 => cl = d[..12675].to_vec(),
                b"VTEX" if d.len() >= 512 => vt = (0..256).map(|i| u16::from_le_bytes([d[i * 2], d[i * 2 + 1]])).collect::<Vec<u16>>(),
                _ => {}
            }
        }
        if hd.is_empty() { return; }
        let mut h = vec![0f32; 65 * 65];
        let over = r3.land_over.get(&g).cloned();
        r3log(&format!("LANDBUILD {:?} over={}", g, over.is_some()));
        let mut row_off = hoff;
        for y in 0..65 {
            row_off += hd[y * 65] as f32;
            h[y * 65] = row_off * 8.0;
            let mut col_off = row_off;
            for x in 1..65 { col_off += hd[y * 65 + x] as f32; h[y * 65 + x] = col_off * 8.0; }
        }
        if let Some(o) = &over { h = o.clone(); }
        if let Some(c) = r3.land_col.get(&g) { cl = c.clone(); }
        if let Some(o) = &over { h = o.clone(); }
        // текстуры плиток: в файле хранятся блоками 4x4. Номер VTEX у каждого плагина свой (а в правке ландшафта -
        // в счёте активного плагина), поэтому для смешивания переводим номера в общий ключ по ID LTEX
        let mut tiles = [0u16; 256];
        if vt.len() == 256 {
            let mut rp = 0;
            for y1 in 0..4 { for x1 in 0..4 { for y2 in 0..4 { for x2 in 0..4 { tiles[(y1 * 4 + y2) * 16 + (x1 * 4 + x2)] = vt[rp]; rp += 1; } } } }
        }
        let tiles = match r3.land_tex.get(&g).copied() { Some(t) => r3.tile_keys(fi, true, &t), None => r3.tile_keys(fi, false, &tiles) };
        // соседние ячейки (если загружены): нормали и текстуры на границе считаем по обе ее стороны, иначе виден шов
        let mut nb_nm: HashMap<(i32, i32), Vec<i8>> = HashMap::new();
        let mut nb_vt: HashMap<(i32, i32), [u16; 256]> = HashMap::new();
        let mut nb_file: HashMap<(i32, i32), usize> = HashMap::new();
        for dy in -1..=1 { for dx in -1..=1 {
            if dx == 0 && dy == 0 { continue; }
            let ng = (g.0 + dx, g.1 + dy);
            let Some(&(nf, nr)) = r3.land_src.get(&ng) else { continue };
            nb_file.insert(ng, nf);
            for (t, d) in subs(self.files[nf].raw(nr)) {
                match &t {
                    b"VNML" if d.len() >= 12675 => { nb_nm.insert(ng, d[..12675].iter().map(|&b| b as i8).collect()); }
                    b"VTEX" if d.len() >= 512 => {
                        let v: Vec<u16> = (0..256).map(|i| u16::from_le_bytes([d[i * 2], d[i * 2 + 1]])).collect();
                        let mut t16 = [0u16; 256];
                        let mut rp = 0;
                        for y1 in 0..4 { for x1 in 0..4 { for y2 in 0..4 { for x2 in 0..4 { t16[(y1 * 4 + y2) * 16 + (x1 * 4 + x2)] = v[rp]; rp += 1; } } } }
                        nb_vt.insert(ng, t16);
                    }
                    _ => {}
                }
            }
        } }
        for (ng, t) in nb_vt.iter_mut() {
            let nf = nb_file.get(ng).copied().unwrap_or(fi);
            *t = match r3.land_tex.get(ng).copied() { Some(o) => r3.tile_keys(nf, true, &o), None => r3.tile_keys(nf, false, t) };
        }
        let (ox, oy) = (g.0 as f32 * 8192.0, g.1 as f32 * 8192.0);
        let vpos = |x: usize, y: usize| -> V3 { [ox + x as f32 * 128.0, oy + y as f32 * 128.0, h[y * 65 + x]] };
        let vnrm = |x: usize, y: usize| -> V3 {
            if over.is_some() { return super::landedit::normal_at(&h, x, y); }
            if nm.len() < 12675 { return [0., 0., 1.]; }
            let xs: &[(i32, usize)] = if x == 0 { &[(0, 0), (-1, 64)] } else if x == 64 { &[(0, 64), (1, 0)] } else { &[(0, x)] };
            let ys: &[(i32, usize)] = if y == 0 { &[(0, 0), (-1, 64)] } else if y == 64 { &[(0, 64), (1, 0)] } else { &[(0, y)] };
            let mut acc = [0f32; 3];
            for &(dx, xx) in xs { for &(dy, yy) in ys {
                let src: Option<&Vec<i8>> = if dx == 0 && dy == 0 { Some(&nm) } else { nb_nm.get(&(g.0 + dx, g.1 + dy)) };
                if let Some(n) = src {
                    let o = (yy * 65 + xx) * 3;
                    let v = norm([n[o] as f32, n[o + 1] as f32, n[o + 2] as f32]);
                    for k in 0..3 { acc[k] += v[k]; }
                }
            } }
            norm(acc)
        };
        let vcol = |x: usize, y: usize| -> [f32; 4] {
            if cl.len() < 12675 { return [1., 1., 1., 1.]; }
            let o = (y * 65 + x) * 3;
            [cl[o] as f32 / 255.0, cl[o + 1] as f32 / 255.0, cl[o + 2] as f32 / 255.0, 1.0]
        };
        // плавное смешивание текстур: вес текстуры в углу плитки - доля из четырех соседних плиток с этой текстурой;
        // внутри плитки веса интерполируются, слои рисуются по порядку номеров с накопленной прозрачностью
        let tex_of = |tx: i32, ty: i32| -> Option<u16> {
            if (0..16).contains(&tx) && (0..16).contains(&ty) { return Some(tiles[ty as usize * 16 + tx as usize]); }
            let (dx, dy) = (if tx < 0 { -1 } else if tx >= 16 { 1 } else { 0 }, if ty < 0 { -1 } else if ty >= 16 { 1 } else { 0 });
            nb_vt.get(&(g.0 + dx, g.1 + dy)).map(|t| t[(ty - dy * 16) as usize * 16 + (tx - dx * 16) as usize])
        };
        let corner = |cx: i32, cy: i32| -> Vec<(u16, f32)> {
            let mut v: Vec<(u16, f32)> = vec![];
            let mut n = 0.0f32;
            for (dx, dy) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
                if let Some(t) = tex_of(cx + dx, cy + dy) { n += 1.0; match v.iter_mut().find(|e| e.0 == t) { Some(e) => e.1 += 1.0, None => v.push((t, 1.0)) } }
            }
            for e in v.iter_mut() { e.1 /= n.max(1.0); }
            v
        };
        let wt_at = |c: &Vec<(u16, f32)>, t: u16| -> f32 { c.iter().find(|e| e.0 == t).map_or(0.0, |e| e.1) };
        let mut layers: std::collections::BTreeMap<u16, (Vec<f32>, Vec<u32>)> = Default::default();
        for ty in 0..16i32 { for tx in 0..16i32 {
            let cs = [corner(tx, ty), corner(tx + 1, ty), corner(tx, ty + 1), corner(tx + 1, ty + 1)];
            let mut set: Vec<u16> = cs.iter().flat_map(|c| c.iter().map(|e| e.0)).collect();
            set.sort(); set.dedup();
            let mut cum = [[0f32; 5]; 5];
            for (k, &t) in set.iter().enumerate() {
                let (w00, w10, w01, w11) = (wt_at(&cs[0], t), wt_at(&cs[1], t), wt_at(&cs[2], t), wt_at(&cs[3], t));
                let ent = layers.entry(t).or_default();
                let base = (ent.0.len() / r3gl::VSTRIDE) as u32;
                for j in 0..5usize { for i in 0..5usize {
                    let (u, v) = (i as f32 / 4.0, j as f32 / 4.0);
                    let w = (1.0 - u) * (1.0 - v) * w00 + u * (1.0 - v) * w10 + (1.0 - u) * v * w01 + u * v * w11;
                    cum[j][i] += w;
                    let al = if k == 0 { 1.0 } else if cum[j][i] > 1e-6 { (w / cum[j][i]).clamp(0.0, 1.0) } else { 0.0 };
                    let (x, y) = (tx as usize * 4 + i, ty as usize * 4 + j);
                    let mut c = vcol(x, y); c[3] = al;
                    ent.0.extend_from_slice(&vpos(x, y)); ent.0.extend_from_slice(&vnrm(x, y)); ent.0.extend_from_slice(&[u, v]); ent.0.extend_from_slice(&c); ent.0.extend_from_slice(&NO_LAYERS);
                } }
                for j in 0..4u32 { for i in 0..4u32 {
                    let a = base + j * 5 + i;
                    ent.1.extend_from_slice(&[a, a + 1, a + 6, a, a + 6, a + 5]);
                } }
            }
        } }
        // слои, которых больше нет в ячейке (текстуру закрасили целиком), убираем, иначе старый слой виден поверх нового
        let stale: Vec<(i32, i32, u16)> = r3.land_pid.keys().filter(|k| (k.0, k.1) == g && !layers.contains_key(&k.2)).copied().collect();
        for k in stale {
            if let Some(p) = r3.land_pid.remove(&k) {
                r3.static_parts.retain(|&x| x != p);
                if let Ok(mut s) = r3.shared.lock() { s.parts_remove.push(p); }
            }
        }
        for (ti, (verts, idx)) in layers {
            // файл текстуры берём у победившей записи LTEX с этим ID (как в игре)
            let name = r3.key_id(ti).and_then(|id| {
                let file = self.win.get(&("LTEX".to_string(), id.clone())).and_then(|&(f, r)| subs(self.files[f].raw(r)).into_iter().find(|(t, _)| t == b"DATA").map(|(_, d)| text(self.files[f].enc, d)));
                file.or_else(|| r3.land_names.values().find(|e| e.0.eq_ignore_ascii_case(&id)).map(|e| e.1.clone()))
            });
            let tex = name.as_ref().and_then(|n| self.r3_tex(r3, n));
            let col = if tex.is_none() { [0.45, 0.40, 0.32, 1.0] } else { [1., 1., 1., 1.] };
            let pid = match r3.land_pid.get(&(g.0, g.1, ti)) { Some(&p) => p, None => { let p = r3.next_part; r3.next_part += 1; r3.land_pid.insert((g.0, g.1, ti), p); r3.static_parts.push(p); p } };
            if let Ok(mut s) = r3.shared.lock() { s.parts_new.push((pid, PartData { verts, idx, env: None, detail: None, decal: None, glow: None, bump: None, material_ambient: [0.0; 3], emissive: [0.0; 3], tex, mode: 3, thr: 0, two: true, col, clamp: 3, kind: KIND_LAND })); }
        }
        // для выбора: вся сетка
        let pts: Vec<[f32; 3]> = (0..65 * 65).map(|i| vpos(i % 65, i / 65)).collect();
        let mut idx = vec![];
        for y in 0..64u32 { for x in 0..64u32 { let a = y * 65 + x; idx.extend_from_slice(&[a, a + 1, a + 66, a, a + 66, a + 65]); } }
        match r3.land_pick_ix.get(&g) { Some(&i) => r3.land_tris[i] = PickData { parts: vec![(pts, idx, true)] }, None => { r3.land_pick_ix.insert(g, r3.land_tris.len()); r3.land_tris.push(PickData { parts: vec![(pts, idx, true)] }); } }
    }

    /// грузит порцию данных за кадр; true, если ещё осталась работа
    pub fn r3_pump(&mut self) -> bool {
        if !self.r3.loading { return false; }
        let mut r3 = std::mem::take(&mut self.r3);
        // файл не распаковался: берётся запасной (другой формат или корень Textures)
        let bad = r3.shared.lock().map(|mut s| std::mem::take(&mut s.tex_bad)).unwrap_or_default();
        for (id, name) in bad {
            if let Some(img) = self.assets.rgba("Textures", &name) {
                if let Ok(mut s) = r3.shared.lock() { s.push_tex(id, TexData { w: img.w as u32, h: img.h as u32, rgba: img.rgba.clone() }); }
            }
        }
        // в полёте важнее плавность, в остальное время — скорость загрузки
        let budget = if r3.fly.is_some() { 10 } else { 40 };
        let t0 = Instant::now();
        while t0.elapsed().as_millis() < budget {
            if let Some(g) = r3.land_q.pop_front() { self.r3_build_land(&mut r3, g); continue; }
            if let Some(mi) = r3.mq.pop_front() { self.r3_load_model(&mut r3, mi); continue; }
            break;
        }
        let more = !r3.mq.is_empty() || !r3.land_q.is_empty();
        if !more {
            r3.loading = false;
            if r3.fit_cam.take().is_some_and(|c| c == r3.cam) { r3.fit_view(); }
            // отладка: MFRCS_R3FOCUS="id[,расстояние[,yaw градусов[,pitch градусов]]]" ставит камеру на первый объект с таким ID
            if let Ok(v) = std::env::var("MFRCS_R3CAM") {
                let p: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if p.len() == 5 { r3.cam = Camera { pos: [p[0], p[1], p[2]], yaw: p[3].to_radians(), pitch: p[4].to_radians() }; }
            } else
            if let Ok(v) = std::env::var("MFRCS_R3FOCUS") {
                let mut it = v.split(',');
                let id = it.next().unwrap_or("").to_lowercase();
                let d: f32 = it.next().and_then(|x| x.parse().ok()).unwrap_or(260.0);
                let yaw: f32 = it.next().and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0).to_radians();
                let pit: f32 = it.next().and_then(|x| x.parse::<f32>().ok()).unwrap_or(-8.0).to_radians();
                if std::env::var_os("MFRCS_R3MARK").is_none() { r3.markers = false; }
                if let Some(dp) = std::env::var_os("MFRCS_R3DUMP") { let mut o = String::new(); for s in &r3.insts { o += &format!("{}\t{:.1}\t{:.1}\t{:.1}\t{:.4}\t{:.4}\t{:.4}\t{:.3}\t{}\n", s.id, s.pos[0], s.pos[1], s.pos[2], s.rot[0], s.rot[1], s.rot[2], s.sc, r3.models[s.model].path); } let _ = std::fs::write(dp, o); }
                if std::env::var("MFRCS_PGEDIT").is_ok() { r3.pg_edit = true; }
                if id == "*pg" {
                    if let Some(g) = r3.pg.first().filter(|g| !g.pts.is_empty()) {
                        let w = g.world(0);
                        let cam = Camera { pos: [0.; 3], yaw, pitch: pit };
                        let f = cam.fwd();
                        r3.cam = Camera { pos: [w[0] - f[0] * d, w[1] - f[1] * d, w[2] - f[2] * d], yaw, pitch: pit };
                    }
                } else
                if let Some(ix) = r3.insts.iter().position(|s| s.id.to_lowercase() == id) {
                    if std::env::var_os("MFRCS_R3SEL").is_some() { r3.sel.clear(); r3.sel.insert(ix); }
                    let s = &r3.insts[ix];
                    let tgt = [s.pos[0], s.pos[1], s.pos[2] + 90.0];
                    let cam = Camera { pos: [0.; 3], yaw, pitch: pit };
                    let f = cam.fwd();
                    r3.cam = Camera { pos: [tgt[0] - f[0] * d, tgt[1] - f[1] * d, tgt[2] - f[2] * d], yaw, pitch: pit };
                }
            }
        }
        self.r3 = r3;
        more
    }
}

// ---------------------------------------------------------------- камера, отсечение, выбор

impl R3 {
    pub(super) fn path_water_level(&self) -> Option<f32> {
        if self.ext { Some(0.0) }
        else { self.info.water.filter(|h| self.info.has_water && h.is_finite()) }
    }

    pub fn door_markers_all(&self) -> Vec<DoorSrc> { self.door_idx.values().flatten().cloned().collect() }

    fn push_travel_marker(&mut self, id: &str, pos: V3, rot: V3) -> usize {
        let model = self.model_for(TRAVEL_MESH.into());
        if self.models[model].st == MState::Pending { self.loading = true; }
        let mat = obj_matrix(pos, rot, 1.0);
        let i = self.insts.len();
        self.insts.push(SInst {
            bsc: 1.0, model, mat, inv: inv_affine(&mat), pos, rot, sc: 1.0, id: id.into(),
            tag: *b"STAT", owner: String::new(), num: 0, file: usize::MAX, rec: 0,
            light: None, lcol: [1.0; 3], wc: pos, wr: 50.0, marker: true, ghost: false,
        });
        i
    }

    pub(super) fn clear_travel_draft(&mut self) {
        if self.travel_draft.take().is_none() { return; }
        if matches!(self.focus, Some(Focus::Travel)) { self.focus = None; }
        // Draft instances are appended after normal scene objects.
        if self.insts.last().is_some_and(|s| s.id == TRAVEL_DRAFT) {
            let last = self.insts.len() - 1;
            self.insts.pop();
            self.sel.remove(&last);
            if self.sel_last == Some(last) { self.sel_last = None; }
            self.hover_stale = true;
        }
    }

    /// найти экземпляр для показа: объект по (владелец, номер) или стрелку по положению
    fn focus_inst(&self, f: &Focus) -> Option<usize> {
        match f {
            Focus::Obj(o, n) => self.insts.iter().position(|s| &s.owner == o && s.num == *n && !s.marker).or_else(|| self.insts.iter().position(|s| &s.owner == o && s.num == *n)),
            Focus::Marker(p) => self.insts.iter().position(|s| s.file == usize::MAX && s.id == "DoorMarker" && (s.pos[0] - p[0]).abs() < 2.0 && (s.pos[1] - p[1]).abs() < 2.0 && (s.pos[2] - p[2]).abs() < 2.0),
            Focus::Travel => self.insts.iter().position(|s| s.id == TRAVEL_DRAFT),
        }
    }

    /// объект можно править: он из плагина, а не служебная стрелка двери
    /// стрелка DoorMarker: перетаскивается и поворачивается, а записывается в точку назначения двери
    pub fn is_door_marker(&self, i: usize) -> bool { self.insts.get(i).map_or(false, |s| s.file == usize::MAX && s.id == "DoorMarker") }

    /// экземпляр принадлежит выбранному объекту (у светильника выбранной может быть лампочка или модель)
    pub fn is_selected_obj(&self, i: usize) -> bool {
        if self.sel.contains(&i) { return true; }
        let Some(s) = self.insts.get(i) else { return false };
        s.num != 0 && self.sel.iter().any(|&j| self.insts.get(j).map_or(false, |t| t.num == s.num && t.owner == s.owner))
    }

    /// луч и габаритная рамка модели экземпляра (в осях объекта): расстояние до входа или None
    pub fn ray_box(&self, s: &SInst, o: V3, d: V3) -> Option<f32> {
        let m = self.models.get(s.model)?;
        if m.st != MState::Ready || m.bmin[0] > m.bmax[0] { return None; }
        let lo = xform_point(&s.inv, o);
        let ld = sub(xform_point(&s.inv, add(o, d)), lo);
        let (mut t0, mut t1) = (0f32, f32::MAX);
        for k in 0..3 {
            if ld[k].abs() < 1e-9 { if lo[k] < m.bmin[k] || lo[k] > m.bmax[k] { return None; } continue; }
            let (a, b) = ((m.bmin[k] - lo[k]) / ld[k], (m.bmax[k] - lo[k]) / ld[k]);
            t0 = t0.max(a.min(b)); t1 = t1.min(a.max(b));
            if t0 > t1 { return None; }
        }
        Some(t0)
    }

    pub fn editable(&self, i: usize) -> bool { self.insts.get(i).map_or(false, |s| s.file != usize::MAX && s.num != 0 && !s.ghost) }

    /// все экземпляры, принадлежащие выбранным объектам (у светильника это еще и лампочка)
    pub fn edit_targets(&self) -> Vec<usize> {
        let keys: Vec<(&str, u32)> = self.sel.iter().filter(|&&i| self.editable(i)).map(|&i| (self.insts[i].owner.as_str(), self.insts[i].num)).collect();
        (0..self.insts.len()).filter(|&j| self.editable(j) && keys.iter().any(|k| k.0 == self.insts[j].owner && k.1 == self.insts[j].num)).collect()
    }

    /// главный экземпляр объекта (не лампочка-маркер) для каждого выбранного объекта
    pub fn sel_refs(&self) -> Vec<usize> {
        let mut out: Vec<usize> = vec![];
        for j in self.edit_targets() {
            let s = &self.insts[j];
            match out.iter().position(|&o| self.insts[o].owner == s.owner && self.insts[o].num == s.num) {
                Some(p) => { if self.insts[out[p]].marker && !s.marker { out[p] = j; } }
                None => out.push(j),
            }
        }
        out
    }

    fn primary_ref(&self, refs: &[usize]) -> Option<usize> {
        self.sel_last
            .filter(|i| self.sel.contains(i))
            .and_then(|i| self.insts.get(i))
            .and_then(|selected| refs.iter().copied().find(|&i| {
                let reference = &self.insts[i];
                reference.owner == selected.owner && reference.num == selected.num
            }))
            .or_else(|| refs.first().copied())
    }

    pub fn set_inst(&mut self, i: usize, pos: V3, rot: V3, sc: f32) {
        let mat = obj_matrix(pos, rot, sc * self.insts[i].bsc);
        let s = &mut self.insts[i];
        s.mat = mat; s.inv = inv_affine(&mat); s.pos = pos; s.rot = rot; s.sc = sc;
    }

    /// правки по итогам перетаскивания: для каждого объекта его новое положение, поворот и масштаб
    pub fn edit_ops(&self, ed: &EditSt) -> Vec<EOp> {
        let mut out: Vec<EOp> = vec![];
        let mut seen: Vec<(String, u32)> = vec![];
        for &j in &ed.targets {
            let s = &self.insts[j];
            if self.is_door_marker(j) {
                if let Some(k) = ed.targets.iter().position(|&t| t == j) {
                    let op = ed.orig[k].0;
                    if let Some(d) = self.door_markers_all().into_iter().find(|d| (d.pos[0] - op[0]).abs() < 0.5 && (d.pos[1] - op[1]).abs() < 0.5 && (d.pos[2] - op[2]).abs() < 0.5) {
                        out.push(EOp::Dest(RefSrc { owner: d.owner.clone(), num: d.num, file: d.file, rec: d.rec }, d.cell.clone(), s.pos, s.rot));
                    }
                }
                continue;
            }
            // The marker flag controls drawing. Placed editor meshes still have a real reference.
            if !self.editable(j) || seen.iter().any(|k| k.0 == s.owner && k.1 == s.num) { continue; }
            seen.push((s.owner.clone(), s.num));
            out.push(EOp::Set(RefSrc { owner: s.owner.clone(), num: s.num, file: s.file, rec: s.rec }, s.pos, s.rot, s.sc));
        }
        out
    }

    pub fn begin_edit(&mut self, kind: u8, grab: V3, mouse0: Pos2) {
        let mut targets = self.edit_targets();
        targets.extend(self.sel.iter().copied().filter(|&i| self.is_door_marker(i)));
        if targets.is_empty() { return; }
        let orig = targets.iter().map(|&i| (self.insts[i].pos, self.insts[i].rot, self.insts[i].sc)).collect();
        // опорный объект: последний выбранный (если он среди целей), иначе последний в списке
        let refi = self.sel_last.and_then(|l| {
            let (ow, nu) = (self.insts.get(l)?.owner.clone(), self.insts.get(l)?.num);
            targets.iter().position(|&t| self.insts[t].owner == ow && self.insts[t].num == nu)
        }).or_else(|| self.sel_last.and_then(|l| targets.iter().position(|&t| t == l && self.is_door_marker(t)))).unwrap_or(targets.len() - 1);
        self.edit = Some(EditSt { kind, targets, orig, grab, mouse0, acc: 0.0, changed: false, refi, mode: u32::MAX, rot_axis: 99, last_ang: None });
    }

    /// перенос по движению луча: по умолчанию в плоскости XY, с зажатыми X/Y/Z вдоль оси
    /// клавиша-модификатор отпущена или нажата посреди перетаскивания: считаем движение заново от текущего положения,
    /// иначе объект «отлетает» на расстояние, накопленное в прежнем режиме
    fn rebase_edit(&mut self) {
        let cur: Vec<(V3, V3, f32)> = match self.edit.as_ref() { Some(e) => e.targets.iter().map(|&i| (self.insts[i].pos, self.insts[i].rot, self.insts[i].sc)).collect(), None => return };
        if let Some(e) = self.edit.as_mut() { e.orig = cur; e.acc = 0.0; }
    }

    pub fn drag_move(&mut self, o: V3, d: V3, keys: &std::collections::HashSet<egui::Key>, alt: bool, move_factor: f32) {
        {
            let mode = (keys.contains(&egui::Key::Z) as u32) | ((keys.contains(&egui::Key::X) as u32) << 1) | ((keys.contains(&egui::Key::Y) as u32) << 2) | ((alt as u32) << 3);
            let prev = self.edit.as_ref().map(|e| e.mode);
            if let Some(pm) = prev {
                if pm != mode {
                    if pm != u32::MAX {
                        self.rebase_edit();
                        // точка захвата: где луч пересекает плоскость нового режима через текущее положение опорного объекта
                        let (rp, kz) = { let e = self.edit.as_ref().unwrap(); (e.orig[e.refi].0, mode & 1 != 0) };
                        let hit = if kz { let f = self.cam.fwd(); ray_plane(o, d, rp, norm([f[0], f[1], 0.0])) } else { ray_plane(o, d, rp, [0., 0., 1.]) };
                        if let (Some(t), Some(e)) = (hit, self.edit.as_mut()) { e.grab = add(o, mul(d, t)); }
                    }
                    if let Some(e) = self.edit.as_mut() { e.mode = mode; }
                }
            }
        }
        // Alt: объект встает на поверхность под курсором, его «верх» (ось Z) выравнивается по нормали поверхности
        if alt {
            let Some(ed) = self.edit.as_ref() else { return };
            let skip = ed.targets.clone();
            if let Some((hit, n)) = self.surface_hit(o, d, &skip) {
                let ed = self.edit.as_ref().unwrap();
                let (p0, r0, sc0) = ed.orig[ed.refi];
                let one = ed.targets.len() == 1;
                // какая локальная ось объекта смотрит от поверхности: Z (ноги на полу), Y (тыл) или X (бок)
                let la: V3 = match self.snap_axis { 1 => [0., 1., 0.], 2 => [1., 0., 0.], 3 => [0., 0., -1.], 4 => [0., -1., 0.], 5 => [-1., 0., 0.], _ => [0., 0., 1.] };
                let tilt = one && self.snap_tilt;
                let rcur = rot_xyz(r0);
                let rnew = if tilt { mmul(&rot_between(norm(xform_dir(&rcur, la)), n), &rcur) } else { rcur };
                let rr0 = if tilt { euler_from_rot(&rnew) } else { r0 };
                // опорное направление для «ног»: нормаль при наклоне, иначе вертикаль
                let nn = if tilt { n } else { [0., 0., 1.] };
                let m = &self.models[self.insts[ed.targets[ed.refi]].model];
                let rm = mmul(&rnew, &scale(sc0));
                let mut low = f32::MAX;
                for k in 0..8 {
                    let c = [if k & 1 == 0 { m.bmin[0] } else { m.bmax[0] }, if k & 2 == 0 { m.bmin[1] } else { m.bmax[1] }, if k & 4 == 0 { m.bmin[2] } else { m.bmax[2] }];
                    low = low.min(dot(xform_dir(&rm, c), nn));
                }
                if !low.is_finite() || low == f32::MAX { low = 0.0; }
                let delta = sub(sub(hit, mul(nn, low)), p0);
                let ed = self.edit.as_ref().unwrap();
                let list: Vec<(usize, V3, V3, f32)> = ed.targets.iter().zip(ed.orig.iter()).map(|(&i, &(p, r, sc))| {
                    let rr = if one { rr0 } else { r };
                    (i, add(p, delta), rr, sc)
                }).collect();
                if let Some(e) = self.edit.as_mut() { e.changed = true; }
                for (i, p, r, sc) in list { self.set_inst(i, p, r, sc); }
                return;
            }
        }
        let Some(ed) = self.edit.as_ref() else { return };
        let g = ed.grab;
        let (kx, ky, kz) = (keys.contains(&egui::Key::X), keys.contains(&egui::Key::Y), keys.contains(&egui::Key::Z));
        let mut delta = [0f32; 3];
        if kz {
            let f = self.cam.fwd();
            let n = norm([f[0], f[1], 0.0]);
            if let Some(t) = ray_plane(o, d, g, n) { delta[2] = o[2] + d[2] * t - g[2]; } else { return; }
        } else {
            let Some(t) = ray_plane(o, d, g, [0., 0., 1.]) else { return };
            let p = add(o, mul(d, t));
            delta = [p[0] - g[0], p[1] - g[1], 0.0];
            if kx && !ky { delta[1] = 0.0; }
            if ky && !kx { delta[0] = 0.0; }
        }
        delta = mul(delta, move_factor);
        // привязка к сетке: первый объект встает на кратные шагу координаты по осям, вдоль которых идет перенос, остальные сдвигаются так же
        if self.snap_grid && self.snap_step >= 1.0 && !ed.orig.is_empty() {
            let (o0, st) = (ed.orig[ed.refi].0, self.snap_step);
            let axes = if kz { [false, false, true] } else { [!(ky && !kx), !(kx && !ky), false] };
            for a in 0..3 { if axes[a] { delta[a] = (((o0[a] + delta[a]) / st).round() * st) - o0[a]; } }
        }
        let list: Vec<(usize, V3, V3, f32)> = ed.targets.iter().zip(ed.orig.iter()).map(|(&i, &(p, r, sc))| (i, add(p, delta), r, sc)).collect();
        if len(delta) > 0.01 { if let Some(e) = self.edit.as_mut() { e.changed = true; } }
        for (i, p, r, sc) in list { self.set_inst(i, p, r, sc); }
    }

    /// поворот вокруг мировой оси на накопленный угол
    pub fn apply_rot(&mut self, axis: usize) {
        if let Some(e) = self.edit.as_ref() {
            if e.rot_axis != axis {
                let first = e.rot_axis == 99;
                if !first { self.rebase_edit(); }
                if let Some(e) = self.edit.as_mut() { e.rot_axis = axis; }
            }
        }
        let Some(ed) = self.edit.as_ref() else { return };
        let mut a = ed.acc;
        if self.snap_angle && self.snap_deg >= 1.0 { let st = self.snap_deg.to_radians(); a = (a / st).round() * st; }
        let rotation = world_axis_rot(axis, a);
        let pivot = group_rotation_center(ed, self.group_rotate);
        let list: Vec<(usize, V3, V3, f32)> = ed.targets.iter().zip(ed.orig.iter()).map(|(&i, &(p, r, sc))| {
            let m = if pivot.is_some() || self.world_rot { mmul(&rotation, &rot_xyz(r)) } else { mmul(&rot_xyz(r), &rotation) };
            let p = pivot.map_or(p, |c| add(c, xform_dir(&rotation, sub(p, c))));
            (i, p, euler_from_rot(&m), sc)
        }).collect();
        if a.abs() > 1e-4 { if let Some(e) = self.edit.as_mut() { e.changed = true; } }
        for (i, p, r, sc) in list { self.set_inst(i, p, r, sc); }
    }

    pub fn apply_scale(&mut self, f: f32) {
        let Some(ed) = self.edit.as_ref() else { return };
        let c0 = ed.orig[ed.refi].0;
        let grp = self.group_scale && ed.targets.len() > 1;
        let list: Vec<(usize, V3, V3, f32)> = ed.targets.iter().zip(ed.orig.iter()).map(|(&i, &(p, r, sc))| { let nsc = (sc * f).clamp(0.5, 2.0); let k = nsc / sc; (i, if grp { add(c0, mul(sub(p, c0), k)) } else { p }, r, nsc) }).collect();
        if (f - 1.0).abs() > 1e-3 { if let Some(e) = self.edit.as_mut() { e.changed = true; } }
        for (i, p, r, sc) in list { self.set_inst(i, p, r, sc); }
    }

    /// выбор показывается рамкой-габаритом (иначе синим контуром): по настройке, по умолчанию рамка у существ и NPC
    pub fn sel_box(&self, tag: &[u8; 4]) -> bool { self.sel_style == 2 || (self.sel_style == 0 && (tag == b"CREA" || tag == b"NPC_")) }

    pub fn world_center(&self, s: &SInst) -> (V3, f32) {
        let m = &self.models[s.model];
        (xform_point(&s.mat, m.center), m.rad * s.sc)
    }

    fn count_instances(&self, indices: impl IntoIterator<Item = usize>) -> RenderCounts {
        let mut counts = RenderCounts::default();
        for inst in indices.into_iter().filter_map(|i| self.insts.get(i)).filter(|inst| inst.file != usize::MAX) {
            counts.objects += 1;
            counts.lights += usize::from(&inst.tag == b"LIGH");
            counts.npcs += usize::from(&inst.tag == b"NPC_");
            counts.creatures += usize::from(&inst.tag == b"CREA");
            if !inst.marker {
                if let Some(model) = self.models.get(inst.model).filter(|model| model.st == MState::Ready) {
                    counts.triangles += model.triangles;
                }
            }
        }
        counts
    }

    pub(super) fn cell_stats_text(&self) -> Option<String> {
        self.cell?;
        let cell = self.count_instances(self.cell_objects.iter().copied());
        let selected = self.count_instances(self.sel.iter().copied());
        let label = if is_ru() {
            format!("Объекты: {}   Треугольники: {}   Источники света: {}   NPC: {}   Существа: {}   |   Выбрано: {} объектов, {} треугольников, {} светильников",
                cell.objects, cell.triangles, cell.lights, cell.npcs, cell.creatures, selected.objects, selected.triangles, selected.lights)
        } else {
            format!("Objects: {}   Triangles: {}   Lights: {}   NPCs: {}   Creatures: {}   |   Selection: {} objects, {} triangles, {} lights",
                cell.objects, cell.triangles, cell.lights, cell.npcs, cell.creatures, selected.objects, selected.triangles, selected.lights)
        };
        Some(label)
    }

    fn selection_axis_extent(&self, inst: &SInst) -> f32 {
        (self.world_center(inst).1 * 0.6).clamp(30., 500.)
    }

    fn draw_axis_labels(&self, painter: &egui::Painter, vp: &M4, rect: Rect) {
        let primary = self.sel_last.filter(|i| self.sel.contains(i));
        let Some(inst) = primary.into_iter().chain(self.sel.iter().copied()).filter_map(|i| self.insts.get(i))
            .find(|inst| !self.sel_box(&inst.tag)) else { return };
        let extent = self.selection_axis_extent(inst);
        let screen = |pos| Self::pg_screen(vp, rect, pos).map(|(p, _)| p).filter(|p| p.is_finite());
        let center = screen(inst.pos);
        let safe = rect.shrink(12.);
        if !safe.is_positive() { return; }
        for (i, (label, direction, color)) in SELECTION_AXES.into_iter().enumerate() {
            let offset = mul(direction, extent);
            let endpoint = screen(add(inst.pos, offset)).or_else(|| screen(sub(inst.pos, offset)));
            let Some(endpoint) = endpoint else { continue };
            let Some(pos) = axis_label_pos(safe, center, endpoint, i) else { continue };
            let text_color = Color32::from_rgb(
                (color[0] * 205. + 50.) as u8,
                (color[1] * 205. + 50.) as u8,
                (color[2] * 205. + 50.) as u8,
            );
            let text = painter.layout_no_wrap(label.to_owned(), FontId::proportional(13.), text_color);
            let badge = Rect::from_center_size(pos, text.size() + Vec2::new(8., 3.));
            painter.rect_filled(badge, 3., Color32::from_black_alpha(192));
            painter.galley(pos - text.size() * 0.5, text, text_color);
        }
    }

    pub fn fit_view(&mut self) {
        let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
        let mut n = 0;
        for s in &self.insts {
            if s.marker { continue; }
            let (c, _) = self.world_center(s);
            for k in 0..3 { mn[k] = mn[k].min(c[k]); mx[k] = mx[k].max(c[k]); }
            n += 1;
        }
        if n == 0 {
            if self.ext { let c = [self.grid.0 as f32 * 8192.0 + 4096.0, self.grid.1 as f32 * 8192.0 + 4096.0, 0.0]; mn = c; mx = c; } else { return; }
        }
        let c = mul(add(mn, mx), 0.5);
        let radius = (len(sub(mx, mn)) * 0.5).clamp(300.0, 12000.0);
        self.cam.yaw = 0.0;
        self.cam.pitch = -0.55;
        let dist = if self.ext { 7000.0 } else { radius * 1.5 };
        self.cam.pos = sub(c, mul(self.cam.fwd(), dist));
        if self.ext { self.cam.pos[2] = self.cam.pos[2].max(1500.0); }
    }

    pub fn sel_center(&self) -> Option<(V3, f32)> {
        if self.sel.is_empty() { return None; }
        let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
        for &i in &self.sel { if let Some(s) = self.insts.get(i) { let (c, r) = self.world_center(s); for k in 0..3 { mn[k] = mn[k].min(c[k] - r); mx[k] = mx[k].max(c[k] + r); } } }
        Some((mul(add(mn, mx), 0.5), (len(sub(mx, mn)) * 0.5).max(60.0)))
    }

    pub(super) fn visible_inst(&self, s: &SInst) -> bool {
        if !self.objects { return false; }
        if s.marker && !self.markers { return false; }
        if self.layers.culled(s) { return false; }
        true
    }

    /// пересечение луча со сценой: объект (индекс) или None; второй результат — расстояние до ландшафта
    pub fn pick(&self, o: V3, d: V3) -> (Option<(usize, f32)>, Option<f32>) { self.pick_ex(o, d, &[]) }

    /// расстояние до ландшафта вдоль луча
    pub fn land_hit(&self, o: V3, d: V3) -> Option<f32> {
        let mut land: Option<f32> = None;
        for pd in &self.land_tris {
            for (pts, idx, _) in &pd.parts {
                for t in idx.chunks_exact(3) {
                    if let Some(h) = ray_tri(o, d, pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]) { if land.map_or(true, |x| h < x) { land = Some(h); } }
                }
            }
        }
        land
    }

    /// то же, но объекты из skip не учитываются; грани, повернутые от луча обратной стороной, пропускаются (как в TES CS)
    pub fn pick_ex(&self, o: V3, d: V3, skip: &[usize]) -> (Option<(usize, f32)>, Option<f32>) {
        let mut best: Option<(usize, f32)> = None;
        for (i, s) in self.insts.iter().enumerate() {
            // объекты скрытого слоя не выбираются, даже когда видны полупрозрачными
            if !self.visible_inst(s) || self.layers.hidden(s) || skip.contains(&i) { continue; }
            let m = &self.models[s.model];
            if m.st == MState::Pending { continue; }
            let (c, r) = self.world_center(s);
            // луч-сфера
            let oc = sub(c, o);
            let tca = dot(oc, d);
            let d2 = dot(oc, oc) - tca * tca;
            if d2 > r * r * 1.1 { continue; }
            if tca < -r { continue; }
            let lo = xform_point(&s.inv, o);
            let ld = xform_dir(&s.inv, d);
            let Some(tb) = ray_aabb(lo, ld, m.bmin, m.bmax) else { continue };
            if let Some((_, bt)) = best { if tb > bt { continue; } }
            let mut hit: Option<f32> = None;
            for (pts, idx, two) in &m.pick.parts {
                for t in idx.chunks_exact(3) {
                    if let Some(h) = ray_tri_c(lo, ld, pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize], !*two) { if hit.map_or(true, |x| h < x) { hit = Some(h); } }
                }
            }
            if let Some(h) = hit {
                // An in-place copy initially shares its geometry with the target. Keep the
                // selected reference under the cursor when both surfaces have the same depth.
                if best.is_none_or(|(j, bt)| h < bt || h == bt && self.sel.contains(&i) && !self.sel.contains(&j)) {
                    best = Some((i, h));
                }
            }
        }
        let mut land: Option<f32> = None;
        for pd in &self.land_tris {
            for (pts, idx, _) in &pd.parts {
                for t in idx.chunks_exact(3) {
                    if let Some(h) = ray_tri(o, d, pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]) { if land.map_or(true, |x| h < x) { land = Some(h); } }
                }
            }
        }
        (best, land)
    }

    /// точка и нормаль ближайшей поверхности под лучом (объекты кроме skip и ландшафт); нормаль смотрит к лучу
    pub fn surface_hit(&self, o: V3, d: V3, skip: &[usize]) -> Option<(V3, V3)> {
        let (obj, land) = self.pick_ex(o, d, skip);
        let use_obj = match (obj, land) { (Some((_, a)), Some(b)) => a <= b, (Some(_), None) => true, _ => false };
        let (t, mut n) = if use_obj {
            let (i, t) = obj?;
            let s = &self.insts[i];
            let m = &self.models[s.model];
            let lo = xform_point(&s.inv, o);
            let ld = xform_dir(&s.inv, d);
            let mut best: Option<(f32, V3)> = None;
            for (pts, idx, two) in &m.pick.parts {
                for tr in idx.chunks_exact(3) {
                    let (a, b, c) = (pts[tr[0] as usize], pts[tr[1] as usize], pts[tr[2] as usize]);
                    if let Some(h) = ray_tri_c(lo, ld, a, b, c, !*two) {
                        if best.map_or(true, |(bt, _)| h < bt) { best = Some((h, cross(sub(b, a), sub(c, a)))); }
                    }
                }
            }
            let (_, nl) = best?;
            // нормаль в мир: для равномерного масштаба достаточно матрицы поворота
            (t, norm(xform_dir(&s.mat, nl)))
        } else {
            let t = land?;
            let mut nn = [0., 0., 1.];
            'f: for pd in &self.land_tris {
                for (pts, idx, _) in &pd.parts {
                    for tr in idx.chunks_exact(3) {
                        let (a, b, c) = (pts[tr[0] as usize], pts[tr[1] as usize], pts[tr[2] as usize]);
                        if let Some(h) = ray_tri(o, d, a, b, c) { if (h - t).abs() < 1e-3 { nn = norm(cross(sub(b, a), sub(c, a))); break 'f; } }
                    }
                }
            }
            (t, nn)
        };
        if dot(n, d) > 0.0 { n = mul(n, -1.0); }
        Some((add(o, mul(d, t)), n))
    }

    fn view_proj(&self, aspect: f32) -> M4 {
        let view = look_dir(self.cam.pos, self.cam.fwd(), self.cam.up());
        mmul(&perspective(1.1, aspect.max(0.1), 4.0, 150000.0 * self.clip_factor), &view)
    }

    /// собирает кадр: отсечение по пирамиде видимости и по размеру на экране, группировка по частям моделей
    pub fn build_frame(&mut self, aspect: f32, vpx: (f32, f32)) {
        let vp = self.view_proj(aspect);
        // плоскости из матрицы
        let row = |i: usize| [vp[i], vp[4 + i], vp[8 + i], vp[12 + i]];
        let (r0, r1, r2, r3r) = (row(0), row(1), row(2), row(3));
        let mut planes: Vec<[f32; 4]> = vec![];
        for (a, sgn) in [(r0, 1.0f32), (r0, -1.0), (r1, 1.0), (r1, -1.0), (r2, 1.0), (r2, -1.0)] {
            let mut p = [r3r[0] + sgn * a[0], r3r[1] + sgn * a[1], r3r[2] + sgn * a[2], r3r[3] + sgn * a[3]];
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-9);
            for v in p.iter_mut() { *v /= l; }
            planes.push(p);
        }
        let cam = self.cam.pos;
        if self.per_part.len() < self.next_part { self.per_part.resize(self.next_part, vec![]); }
        for v in self.per_part.iter_mut() { v.clear(); }
        let mut vis = 0;
        for (i, s) in self.insts.iter().enumerate() {
            if !self.visible_inst(s) { continue; }
            let m = &self.models[s.model];
            if m.st == MState::Pending { continue; }
            let (c, r) = self.world_center(s);
            if planes.iter().any(|p| p[0] * c[0] + p[1] * c[1] + p[2] * c[2] + p[3] < -r) { continue; }
            let dist = len(sub(c, cam));
            if r < dist * 0.0012 { continue; }
            vis += 1;
            for &pid in &m.parts { if !self.markers && m.mparts.contains(&pid) { continue; } if !self.smoke && m.sparts.contains(&pid) { continue; } self.per_part[pid].push(i as u32); }
        }
        self.visible = vis;
        let mut insts: Vec<f32> = Vec::with_capacity((vis * 2 + 4) * ISTRIDE);
        let mut batches: Vec<Batch> = vec![];
        // единичный экземпляр для ландшафта и воды
        insts.extend_from_slice(&IDENT); insts.extend_from_slice(&[0., 0., 0., 0.]);
        for &pid in self.static_parts.iter().chain(&self.water_parts) { batches.push(Batch { part: pid, first: 0, count: 1, sel: false }); }
        let mut push = |insts: &mut Vec<f32>, i: u32| {
            let s = &self.insts[i as usize];
            insts.extend_from_slice(&s.mat);
            // x: выбран (1) и полупрозрачный слой (+2); yzw: цвет подсветки слоя
            let sel = if self.sel.contains(&(i as usize)) { 1.0 } else { 0.0 };
            if s.ghost { insts.extend_from_slice(&[sel + 2.0, 0.55, 0.55, 0.58]); return; }
            match self.layers.tint(s) { Some((c, ghost)) => insts.extend_from_slice(&[sel + if ghost { 2.0 } else { 0.0 }, c[0].max(0.004), c[1], c[2]]), None => insts.extend_from_slice(&[sel, 0., 0., 0.]) }
        };
        let mut soft: Vec<(i32, usize, u32)> = vec![];
        for (pid, list) in self.per_part.iter().enumerate() {
            if list.is_empty() { continue; }
            if let Some(&(c, r)) = self.blended.get(&pid) {
                soft.extend(list.iter().map(|&i| {
                    let s = &self.insts[i as usize];
                    (blend_order(len(sub(xform_point(&s.mat, c), cam)), r * len([s.mat[0], s.mat[1], s.mat[2]])), pid, i)
                }));
                continue;
            }
            let first = (insts.len() / ISTRIDE) as u32;
            let has_sel = list.iter().any(|&i| self.sel.contains(&(i as usize)));
            for &i in list { push(&mut insts, i); }
            batches.push(Batch { part: pid, first, count: list.len() as u32, sel: has_sel });
        }
        soft.sort_unstable();
        let domes: Vec<usize> = soft.iter().filter(|s| s.0 <= DOME).map(|s| s.1).collect();
        for (_, pid, i) in soft {
            let first = (insts.len() / ISTRIDE) as u32;
            push(&mut insts, i);
            let sel = self.sel.contains(&(i as usize));
            match batches.last_mut() {
                Some(b) if b.part == pid && b.first + b.count == first => { b.count += 1; b.sel |= sel; }
                _ => batches.push(Batch { part: pid, first, count: 1, sel }),
            }
        }
        // выбранные экземпляры отдельным списком: по нему рисуется контур
        let mut sel_batches: Vec<Batch> = vec![];
        if !self.sel.is_empty() {
            for (pid, list) in self.per_part.iter().enumerate() {
                let sl: Vec<u32> = list.iter().cloned().filter(|&i| self.sel.contains(&(i as usize)) && !self.sel_box(&self.insts[i as usize].tag)).collect();
                if sl.is_empty() { continue; }
                let first = (insts.len() / ISTRIDE) as u32;
                for &i in &sl { insts.extend_from_slice(&self.insts[i as usize].mat); insts.extend_from_slice(&[1.0, 0., 0., 0.]); }
                sel_batches.push(Batch { part: pid, first, count: sl.len() as u32, sel: true });
            }
        }
        let mut ownership_batches = Vec::new();
        if !self.ownership.is_empty() {
            for (part, list) in self.per_part.iter().enumerate() {
                let first = (insts.len() / ISTRIDE) as u32;
                for &i in list {
                    let s = &self.insts[i as usize];
                    let Some(rgb) = self.ownership.get(&s.owner).and_then(|refs| refs.get(&s.num)) else { continue };
                    if s.marker { continue; }
                    insts.extend_from_slice(&s.mat);
                    insts.extend_from_slice(&[0., rgb[0], rgb[1], rgb[2]]);
                }
                let count = (insts.len() / ISTRIDE) as u32 - first;
                if count != 0 { ownership_batches.push(Batch { part, first, count, sel: false }); }
            }
        }
        // линии
        let mut top: Vec<LineV> = vec![];
        let mut tris: Vec<LineV> = vec![];
        let mut depth: Vec<LineV> = vec![];
        let mut seg = |v: &mut Vec<LineV>, a: V3, b: V3, c: [f32; 4]| { v.push(LineV { p: a, c }); v.push(LineV { p: b, c }); };
        for &i in &self.sel {
            let Some(s) = self.insts.get(i) else { continue };
            let m = &self.models[s.model];
            if self.sel_box(&s.tag) {
                // у существ и NPC выбор показывается рамкой-габаритом модели: рёбра по осям X красные, Y зелёные, Z синие
                let (a, b) = (m.bmin, m.bmax);
                let pt = |x: usize, y: usize, z: usize| xform_point(&s.mat, [if x == 0 { a[0] } else { b[0] }, if y == 0 { a[1] } else { b[1] }, if z == 0 { a[2] } else { b[2] }]);
                for y in 0..2 { for z in 0..2 { seg(&mut depth, pt(0, y, z), pt(1, y, z), [1.0, 0.1, 0.1, 1.0]); } }
                for x in 0..2 { for z in 0..2 { seg(&mut depth, pt(x, 0, z), pt(x, 1, z), [0.1, 1.0, 0.1, 1.0]); } }
                for x in 0..2 { for y in 0..2 { seg(&mut depth, pt(x, y, 0), pt(x, y, 1), [0.2, 0.4, 1.0, 1.0]); } }
                continue;
            }
            let extent = self.selection_axis_extent(s);
            for (_, direction, color) in SELECTION_AXES {
                let offset = mul(direction, extent);
                seg(&mut top, sub(s.pos, offset), add(s.pos, offset), color);
            }
        }
        if self.pg_edit { self.pg_lines(&mut depth, &mut tris, &mut top); }
        if self.borders && self.ext && !self.hide_land {
            let mut edges = HashSet::new();
            let c = [1.0, 0.88, 0.14, 0.92];
            let mut cells: Vec<_> = self.land_pick_ix.iter().collect();
            cells.sort_unstable_by_key(|(&grid, _)| grid);
            for (&(x, y), &i) in cells {
                let Some((points, _, _)) = self.land_tris[i].parts.first() else { continue };
                for (key, first, stride) in [
                    ((x, y, false), 0, 1),
                    ((x, y + 1, false), 64 * 65, 1),
                    ((x, y, true), 0, 65),
                    ((x + 1, y, true), 64, 65),
                ] {
                    if edges.insert(key) {
                        for k in 0..64 {
                            let a = add(points[first + k * stride], [0.0, 0.0, 4.0]);
                            let b = add(points[first + (k + 1) * stride], [0.0, 0.0, 4.0]);
                            seg(&mut depth, a, add(a, mul(sub(b, a), 0.78)), c);
                        }
                    }
                }
            }
        }
        if self.lights {
            for s in &self.insts {
                let Some(rad) = s.light else { continue };
                if !self.visible_inst(s) { continue; }
                let c = [1.0, 0.85, 0.3, 0.7];
                let n = 32;
                for k in 0..n {
                    let (a0, a1) = (k as f32 / n as f32 * std::f32::consts::TAU, (k + 1) as f32 / n as f32 * std::f32::consts::TAU);
                    let (p0, p1) = ((a0.cos() * rad, a0.sin() * rad), (a1.cos() * rad, a1.sin() * rad));
                    seg(&mut depth, add(s.pos, [p0.0, p0.1, 0.0]), add(s.pos, [p1.0, p1.1, 0.0]), c);
                    seg(&mut depth, add(s.pos, [p0.0, 0.0, p0.1]), add(s.pos, [p1.0, 0.0, p1.1]), c);
                    seg(&mut depth, add(s.pos, [0.0, p0.0, p0.1]), add(s.pos, [0.0, p1.0, p1.1]), c);
                }
            }
        }
        // ближайшие к камере источники света (для режима без Bright Light)
        let mut ls: Vec<(f32, [f32; 8])> = vec![];
        if !self.bright {
            for s in &self.insts {
                let Some(rad) = s.light else { continue };
                if rad < 1.0 { continue; }
                let d = len(sub(s.pos, cam));
                ls.push((d, [s.pos[0], s.pos[1], s.pos[2], rad, s.lcol[0], s.lcol[1], s.lcol[2], 0.0]));
            }
            ls.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        }
        let lights: Vec<[f32; 8]> = ls.into_iter().take(64).map(|x| x.1).collect();
        // FOG: атмосфера интерьера или дистанционный туман экстерьера.
        let exterior = !self.info.interior;
        let fog_active = self.fog_on && (exterior || self.info.fogd > 0.0);
        let (fog, fog_color) = if fog_active && exterior {
            let end = (8192.0 * (self.radius.max(1) as f32 + 0.25)).min(150000.0 * self.clip_factor * 0.94);
            ([end * 0.2, end, 1.0, 0.0], [0.55, 0.57, 0.60])
        } else if fog_active {
            ([600.0, 7000.0 * (1.15 - self.info.fogd.min(1.0) * 0.6), 1.0, 0.0], self.info.fogc)
        } else { ([0.0; 4], self.info.fogc) };
        let frame = Frame {
            vp, cam, fwd: self.cam.fwd(), right: self.cam.right(), up: self.cam.up(), fog, fogc: fog_color, vps: [2.0 / vpx.0.max(1.0), 2.0 / vpx.1.max(1.0)], bright: self.bright, wire: self.wire, show_coll: self.coll, hide_land: self.hide_land, hide_water: self.hide_water,
            ambient: if self.info.interior && self.info.has_ambi { self.info.ambient } else if self.info.ambient == [0.; 3] { [0.45; 3] } else { self.info.ambient }, sun: if self.info.interior && self.info.has_ambi { self.info.sun } else if self.info.sun == [0.; 3] { [0.8; 3] } else { self.info.sun }, sun_dir: norm([-0.3, -0.4, -0.85]), lights,
            bg: if fog_active { fog_color } else { [70.0 / 255.0, 52.0 / 255.0, 40.0 / 255.0] }, batches, domes, sel_batches, ownership_batches, lines_depth: depth, lines_top: top, tris_depth: tris,
        };
        if let Ok(mut s) = self.shared.lock() { s.frame = frame; s.insts = insts; }
    }
}

// ---------------------------------------------------------------- окно

impl App {
    pub(super) fn fly_viewport(&self) -> Option<egui::ViewportId> {
        self.r3.fly.as_ref().map(|fly| fly.viewport)
    }

    pub(super) fn stop_fly(&mut self, ctx: &egui::Context) {
        let Some(fly) = self.r3.fly.take() else { return };
        if fly.grab_distance.is_some() {
            if let Some(edit) = self.r3.edit.take() {
                for (index, (pos, rot, scale)) in edit.targets.into_iter().zip(edit.orig) {
                    if index < self.r3.insts.len() { self.r3.set_inst(index, pos, rot, scale); }
                }
            }
        }
        ctx.send_viewport_cmd_to(fly.viewport, egui::ViewportCommand::CursorGrab(egui::viewport::CursorGrab::None));
        ctx.send_viewport_cmd_to(fly.viewport, egui::ViewportCommand::CursorVisible(true));
        ctx.request_repaint_of(fly.viewport);
        self.r3.keys.clear();
        self.r3.hover_stale = true;
    }

    fn fly_frame(&mut self, ui: &mut Ui, rect: Rect, hovered: bool, events: &[egui::Event], focused: bool) -> bool {
        use egui::{Key, PointerButton, ViewportCommand};
        let ctx = ui.ctx();
        let hotkey = fly_keys().iter().find(|(number, _)| *number == self.st.fly_key).map_or(Key::F9, |&(_, key)| key);
        let pressed = |wanted| events.iter().any(|event| matches!(event,
            egui::Event::Key { key, physical_key, pressed: true, repeat: false, modifiers }
            if physical_key.unwrap_or(*key) == wanted && (wanted == Key::Escape || !modifiers.any())));
        let available = self.r3.cell.is_some() && !self.r3.land_edit && !self.r3.pg_edit
            && self.r3.menu.is_none() && self.add_menu.is_none();
        if let Some(fly) = &self.r3.fly {
            if fly.viewport != ctx.viewport_id() { return false; }
            if !focused || !available || pressed(Key::Escape) || pressed(hotkey) {
                if pressed(Key::Escape) { ctx.input_mut(|i| { i.consume_key(i.modifiers, Key::Escape); }); }
                self.stop_fly(ctx);
                return true;
            }
        } else {
            if !available || !focused || ctx.memory(|m| m.any_popup_open())
                || ui.input(|i| i.pointer.any_down()) || self.r3.edit.is_some()
            {
                return false;
            }
            let shortcut = hovered && !ctx.wants_keyboard_input() && pressed(hotkey);
            let requested = std::mem::take(&mut self.r3.fly_requested);
            if !shortcut && !requested { return false; }
            ctx.memory_mut(|memory| { if let Some(id) = memory.focused() { memory.surrender_focus(id); } });
            ctx.send_viewport_cmd(ViewportCommand::CursorPosition(rect.center()));
            ctx.send_viewport_cmd(ViewportCommand::CursorGrab(egui::viewport::CursorGrab::Locked));
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(false));
            self.r3.fly = Some(FlyView { viewport: ctx.viewport_id(), grab_distance: None, checked_grid: None });
            self.r3.keys.clear();
            self.r3.drag = None;
            self.r3.press = None;
            self.r3.rot_pivot = None;
            self.r3.boxsel = None;
            self.r3.hover_id = None;
            self.r3.hover_sel = false;
            self.rpress = None;
            ctx.request_repaint();
            return true;
        }

        let (dt, mods, select, jump, grab, release) = ui.input(|i| (
            i.stable_dt.min(0.05), i.modifiers,
            i.pointer.button_pressed(PointerButton::Primary),
            i.pointer.button_pressed(PointerButton::Middle),
            i.pointer.button_pressed(PointerButton::Secondary),
            i.pointer.button_released(PointerButton::Secondary),
        ));
        let motion = events.iter().filter_map(|event| match event {
            egui::Event::MouseMoved(delta) => Some(*delta),
            _ => None,
        }).fold(Vec2::ZERO, |sum, delta| sum + delta);
        let r3 = &mut self.r3;
        r3.cam.rotate(motion * self.st.speeds[3] / ctx.pixels_per_point());
        let motion = fly_motion(&r3.cam, &r3.keys);
        if motion != [0.; 3] && !mods.command && !mods.alt {
            let speed = if r3.ext { 1500.0 } else { 500.0 };
            let boost = if mods.shift { 3.0 } else { 1.0 };
            r3.cam.pos = add(r3.cam.pos, mul(motion, speed * boost * self.st.speeds[5] * dt));
            ctx.request_repaint();
        }

        let mut ops = Vec::new();
        let held = r3.fly.as_ref().and_then(|fly| fly.grab_distance);
        if let Some(distance) = held {
            if release {
                r3.fly.as_mut().unwrap().grab_distance = None;
                if let Some(edit) = r3.edit.take() {
                    if edit.changed { ops = r3.edit_ops(&edit); }
                }
            } else if let Some(edit) = &r3.edit {
                let target = add(r3.cam.pos, mul(r3.cam.fwd(), distance));
                let delta = sub(target, edit.grab);
                let targets: Vec<_> = edit.targets.iter().copied().zip(edit.orig.iter().copied()).collect();
                if len(delta) > 0.01 { r3.edit.as_mut().unwrap().changed = true; }
                for (index, (pos, rot, scale)) in targets { r3.set_inst(index, add(pos, delta), rot, scale); }
            }
        } else if select || jump || grab && !release {
            let (origin, direction) = (r3.cam.pos, r3.cam.fwd());
            let (object, land) = r3.pick(origin, direction);
            let land = land.filter(|_| !r3.hide_land);
            let object = object.filter(|&(_, t)| land.is_none_or(|land| t <= land));
            if jump {
                if let Some(distance) = object.map(|(_, t)| t).or(land) {
                    r3.cam.pos = add(origin, mul(direction, fly_approach(distance)));
                }
            } else if select {
                if !mods.command { r3.sel.clear(); }
                if let Some((index, _)) = object {
                    if !mods.command || !r3.sel.remove(&index) { r3.sel.insert(index); r3.sel_last = Some(index); }
                }
            } else if let Some((index, distance)) = object.filter(|&(index, _)| r3.editable(index)) {
                if !r3.sel.contains(&index) { r3.sel.clear(); r3.sel.insert(index); }
                r3.sel_last = Some(index);
                r3.begin_edit(0, add(origin, mul(direction, distance)), rect.center());
                if r3.edit.is_some() { r3.fly.as_mut().unwrap().grab_distance = Some(distance); }
            }
        }
        if !ops.is_empty() {
            let mut keep = None;
            self.r3_commit_keep(ops, &mut keep);
            if keep.is_some() { self.r3.sel_after = keep; }
            self.r3.reload = true;
            ctx.request_repaint();
        }
        // Only recenter the exterior scene when the camera crosses into a new cell.
        if self.r3.ext && self.r3.edit.is_none() && !self.r3.reload {
            let [x, y, _] = self.r3.cam.pos;
            let grid = ((x / 8192.).floor() as i32, (y / 8192.).floor() as i32);
            let fly = self.r3.fly.as_mut().unwrap();
            if fly.checked_grid != Some(grid) && grid != self.r3.grid {
                fly.checked_grid = Some(grid);
                let cell = self.r3_cell_winner(&CellKey::Ext(format!("{},{}", grid.0, grid.1)));
                if let Some((file, record)) = cell {
                    let cam = self.r3.cam;
                    self.r3_load_cell(file, record);
                    self.r3.fit_cam = None;
                    self.r3.cam = cam;
                    ctx.request_repaint();
                }
            }
        }
        true
    }

    /// содержимое окна Render Window
    pub fn render_window(&mut self, ui: &mut Ui) {
        let t0 = Instant::now();
        if self.r3_pump() { ui.ctx().request_repaint(); }
        else if let Ok(s) = self.r3.shared.lock() {
            // текстуры ещё распаковываются в фоне
            if !s.tex_bad.is_empty() { self.r3.loading = true; }
            if s.tex_wait > 0 || !s.tex_new.is_empty() || !s.tex_bad.is_empty() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(15)); }
        }
        // данные изменились (правка, отмена, загрузка плагинов): перечитываем ячейку, не трогая камеру
        if let Some((f, r)) = self.r3.cell {
            let busy = ui.input(|i| i.pointer.any_down());
            if (self.r3.gen_seen != self.gen || self.r3.reload) && !busy && f < self.files.len() && r < self.files[f].recs.len() {
                let mut keep: Vec<(String, u32)> = self.r3.sel.iter().filter_map(|&i| self.r3.insts.get(i).filter(|s| s.file != usize::MAX).map(|s| (s.owner.clone(), s.num))).collect();
                let mk_keep: Vec<V3> = self.r3.sel.iter().filter(|&&i| self.r3.is_door_marker(i)).map(|&i| self.r3.insts[i].pos).collect();
                let preferred = self.r3.sel_last
                    .filter(|i| self.r3.sel.contains(i))
                    .and_then(|i| self.r3.insts.get(i))
                    .map(|s| (s.owner.clone(), s.num));
                if let Some(sa) = self.r3.sel_after.take() { keep = sa; }
                let preferred = preferred.filter(|key| keep.contains(key)).or_else(|| keep.first().cloned());
                self.r3.reload = false;
                self.r3_load_cell(f, r);
                let sel: BTreeSet<usize> = self.r3.insts.iter().enumerate().filter(|(_, s)| (s.file != usize::MAX && keep.iter().any(|k| k.0 == s.owner && k.1 == s.num)) || (s.file == usize::MAX && s.id == "DoorMarker" && mk_keep.iter().any(|p| (p[0] - s.pos[0]).abs() < 0.5 && (p[1] - s.pos[1]).abs() < 0.5 && (p[2] - s.pos[2]).abs() < 0.5))).map(|(i, _)| i).collect();
                self.r3.sel_last = preferred.and_then(|key| sel.iter().copied().find(|&i| {
                    let s = &self.r3.insts[i];
                    s.owner == key.0 && s.num == key.1
                })).or_else(|| sel.first().copied());
                self.r3.sel = sel;
            }
        }
        // выбран объект из соседней ячейки: она становится основной, вокруг подгружаются соседи по настройке (как в TES CS)
        if self.r3.fly.is_none() && self.r3.ext && !self.r3.loading && self.r3.edit.is_none() && self.r3.reload == false && !ui.input(|i| i.pointer.any_down()) {
            let g = self.r3.grid;
            let other = self.r3.sel_last.filter(|i| self.r3.sel.contains(i)).and_then(|i| self.r3.insts.get(i)).filter(|s| s.file != usize::MAX || s.id == "DoorMarker").map(|s| ((s.pos[0] / 8192.0).floor() as i32, (s.pos[1] / 8192.0).floor() as i32)).filter(|&c| c != g);
            if let Some(c) = other {
                if let Some(w) = self.r3_cell_winner(&CellKey::Ext(format!("{},{}", c.0, c.1))) {
                    let keep: Vec<(String, u32)> = self.r3.sel.iter().filter_map(|&i| self.r3.insts.get(i).filter(|s| s.file != usize::MAX).map(|s| (s.owner.clone(), s.num))).collect();
                    self.r3.sel_after = Some(keep);
                    r3log(&format!("RECENTRE {:?} -> {:?}", g, c));
                    self.r3.cell = Some(w);
                    self.r3.reload = true;
                    ui.ctx().request_repaint();
                }
            }
        }
        let draft_here = self.r3.travel_draft.as_ref().is_some_and(|draft| {
            self.r3.cell.and_then(|(f, r)| super::r3edit::rec_cell_key(&self.files[f], r)).as_ref() == Some(&draft.cell)
        });
        if draft_here && !self.r3.loading && self.r3.insts.last().is_none_or(|s| s.id != TRAVEL_DRAFT) {
            let draft = self.r3.travel_draft.as_ref().unwrap();
            let (mut pos, rot) = (draft.pos, draft.rot);
            if pos.is_none() {
                self.r3.fit_view();
                let skip: Vec<_> = self.r3.insts.iter().enumerate().filter(|(_, s)| s.marker).map(|(i, _)| i).collect();
                pos = self.r3.surface_hit(self.r3.cam.pos, self.r3.cam.fwd(), &skip).map(|(p, _)| p)
                    .or_else(|| self.r3.insts.iter().find(|s| !s.marker).map(|s| s.pos));
            }
            if let Some(p) = pos {
                self.r3.travel_draft.as_mut().unwrap().pos = Some(p);
                self.r3.push_travel_marker(TRAVEL_DRAFT, p, rot);
            }
        }
        // показать объект: выделить и подлететь (после загрузки ячейки, когда модели уже известны)
        if let Some(fc) = self.r3.focus.clone() {
            if self.r3.loading || matches!(fc, Focus::Travel) && self.r3.models.iter().any(|m| m.path == TRAVEL_MESH && m.st == MState::Pending) {
                ui.ctx().request_repaint();
            }
            else {
                self.r3.focus = None;
                match self.r3.focus_inst(&fc) {
                    Some(i) => {
                        let r3 = &mut self.r3;
                        r3.sel.clear();
                        r3.sel.insert(i); r3.sel_last = Some(i);
                        if let Some((c, rad)) = r3.sel_center() { let d = (rad * 2.6).max(250.0); r3.cam.pos = sub(c, mul(r3.cam.fwd(), d)); }
                        r3.hover_stale = true;
                        ui.ctx().request_repaint();
                    }
                    None => self.status = (if super::i18n::is_ru() { "Объект не показан в окне рендера (нет модели или удален)" } else { "The object is not shown in the Render Window (no model or it is deleted)" }).to_string(),
                }
            }
        }
        // отладка: MFRCS_REFSHOW=id открывает форму первого объекта с таким ID
        if let Ok(want) = std::env::var("MFRCS_REFSHOW") {
            use std::sync::atomic::{AtomicBool, Ordering};
            static DONE: AtomicBool = AtomicBool::new(false);
            if !self.r3.loading && !self.r3.insts.is_empty() && !DONE.load(Ordering::Relaxed) {
                if let Some(s) = self.r3.insts.iter().find(|s| s.id.eq_ignore_ascii_case(&want) && s.num != 0) {
                    DONE.store(true, Ordering::Relaxed);
                    let (src, id) = (RefSrc { owner: s.owner.clone(), num: s.num, file: s.file, rec: s.rec }, s.id.clone());
                    self.open_ref_form(src, &id);
                }
            }
        }
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::CLICK | Sense::DRAG);
        if rect.width() < 20.0 || rect.height() < 20.0 {
            if self.fly_viewport() == Some(ui.ctx().viewport_id()) { self.stop_fly(ui.ctx()); }
            return;
        }
        let id = resp.id;
        let hovered = resp.hovered();
        // клавиши берем по физическим кодам (работают в любой раскладке); поле ввода в другом окне блокирует их
        let (evs, win_focus) = ui.input(|i| (i.events.clone(), i.focused));
        let mut presses: Vec<egui::Key> = vec![];
        let (mut ev_copy, mut ev_cut, mut ev_paste) = (false, false, false);
        let mut key_paste = None;
        let mut has_paste_key = false;
        for e in &evs {
            match e { egui::Event::WindowFocused(false) => self.r3.keys.clear(), egui::Event::Copy => { ev_copy = true; r3log("EV copy"); } egui::Event::Cut => ev_cut = true, egui::Event::Paste(_) => { ev_paste = true; r3log("EV paste"); } _ => {} }
            if let egui::Event::Key { key, physical_key, pressed, repeat, modifiers } = e {
                let k = physical_key.unwrap_or(*key);
                if *pressed && modifiers.command {
                    match k {
                        egui::Key::C if !repeat => ev_copy = true,
                        egui::Key::X if !repeat => ev_cut = true,
                        _ if k == egui::Key::V || *key == egui::Key::V => {
                            has_paste_key = true;
                            if !repeat { key_paste = Some(modifiers.shift); }
                            continue;
                        }
                        _ => {}
                    }
                }
                if *pressed { if !*repeat { presses.push(k); } self.r3.keys.insert(k); } else { self.r3.keys.remove(&k); }
            }
        }
        if self.fly_frame(ui, rect, hovered, &evs, win_focus) {
            ui.ctx().data_mut(|d| d.remove_temp::<bool>(egui::Id::new("r3_hover")));
            self.r3.paint_render_scene(ui, rect, t0);
            return;
        }
        // щелчок по окну рендера снимает фокус с поля ввода в другом окне, иначе клавиши и отмена были бы заблокированы
        if hovered && ui.input(|i| i.pointer.any_pressed()) { ui.memory_mut(|m| { if let Some(f) = m.focused() { m.surrender_focus(f); } }); }
        if hovered && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary)) { self.find = None; }
        let text_focus = ui.memory(|m| m.focused().is_some());
        if ui.input(|i| i.pointer.any_pressed() || !i.focused) {
            self.r3.kb_active = hovered && ui.input(|i| i.focused);
            if self.r3.kb_active { ui.data_mut(|d| d.remove_temp::<u64>(super::grid::active_id())); }
        }
        let list_active = ui.ctx().data(|d| d.get_temp::<u64>(super::grid::active_id())).is_some();
        let keys_ok = (self.r3.kb_active || hovered && !list_active) && !text_focus && self.r3.menu.is_none();
        // слои: Ctrl/Shift + цифры (как в CSSE)
        if keys_ok { self.layers_hotkeys(ui.ctx(), &evs); } else if self.r3.menu.is_none() { self.layers_tick(ui.ctx(), None); }
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("r3_hover"), keys_ok));
        let (mut want_del, mut want_dup, mut want_drop) = (false, false, false);
        #[link(name = "user32")]
        unsafe extern "system" { fn GetAsyncKeyState(key: i32) -> i16; }
        let snapshot = unsafe { GetAsyncKeyState(0x2C) } as u16;
        let down = snapshot & 0x8000 != 0;
        let print_screen = snapshot & 1 != 0 || down && !self.r3.print_screen_down;
        self.r3.print_screen_down = down;
        let focused = ui.input(|i| i.focused && !i.modifiers.command && !i.modifiers.alt);
        let step_animation = std::mem::take(&mut self.r3.step_animation)
            || focused && keys_ok && (print_screen || presses.contains(&egui::Key::F8));
        // Ctrl+C / X / V по физическим клавишам: в русской раскладке egui не присылает событий Copy / Cut / Paste
        let mut paste_in_place = key_paste.unwrap_or(false);
        if has_paste_key { ev_paste = key_paste.is_some(); }
        if !keys_ok { ev_copy = false; ev_cut = false; ev_paste = false; }
        // команды из меню Edit (работают и без курсора над окном)
        match self.clip_req.take() { Some('x') => ev_cut = true, Some('c') => ev_copy = true, Some('v') => ev_paste = true, Some('p') => { ev_paste = true; paste_in_place = true; } _ => {} }
        let aspect = rect.width() / rect.height();
        let (sn_st, sn_dg, sn_ax, sn_ti, rot_c, sel_st) = (self.st.snap_step, self.st.snap_deg, self.st.snap_axis, self.st.snap_tilt, self.st.rot_cursor, self.st.sel_style);
        let shift_orbit = self.st.shift_orbit;
        if keys_ok && focused && hovered && self.r3.kb_active && !list_active
            && !ui.input(|i| i.modifiers.any()) && presses.contains(&egui::Key::H)
        { self.land_toggle(); }
        let [land, object_rotate, object_move, camera_rotate, camera_zoom, camera_pan, clip] = self.st.speeds;
        let r3 = &mut self.r3;
        r3.group_rotate = self.st.group_rotate;
        r3.land_sensitivity = land;
        r3.clip_factor = clip;
        r3.snap_step = sn_st; r3.snap_deg = sn_dg; r3.snap_axis = sn_ax; r3.group_scale = self.st.group_scale; r3.world_rot = self.st.world_rot; r3.snap_tilt = sn_ti; r3.rot_cursor = rot_c; r3.sel_style = sel_st;
        let mut moved = false;

        // ---- ввод ----
        let inp = ui.input(|i| (i.stable_dt.min(0.1), i.modifiers, i.pointer.delta(), i.raw_scroll_delta.y));
        let (dt, mods, pdelta, scroll) = inp;
        let (space, vkey) = (r3.keys.contains(&egui::Key::Space), r3.keys.contains(&egui::Key::V));
        // кнопки мыши читаем напрямую: перетаскивание принадлежит окну, если нажали над ним
        let (b_mid, b_sec_raw, b_pri) = ui.input(|i| (i.pointer.middle_down(), i.pointer.secondary_down(), i.pointer.primary_down()));
        // в режиме правки ландшафта ПКМ красит и не должен вращать камеру
        let b_sec = b_sec_raw && !r3.land_edit;
        if !(b_mid || b_sec || b_pri) { r3.drag = None; }
        else if r3.drag.is_none() && hovered && !text_focus { r3.drag = Some(if b_mid { 1 } else if b_sec { 2 } else { 0 }); }
        let fwd = r3.cam.fwd();
        let pivot = |r3: &R3| -> V3 { r3.sel_center().map(|c| c.0).or(r3.pivot).unwrap_or_else(|| add(r3.cam.pos, mul(r3.cam.fwd(), 1500.0))) };
        // вид из меню View: Isometric (C) и Top (T)
        if let Some(c) = r3.view_cmd.take() {
            r3.cam.preset(c == 'T', r3.sel_center());
            moved = true;
        }
        // перемещение камеры стрелками
        let mut open_menu = false;
        if keys_ok {
            let down = |k: egui::Key| r3.keys.contains(&k);
            let speed = 900.0 * dt * camera_pan * if mods.ctrl { 4.0 } else { 1.0 };
            let mut mv = [0f32; 3];
            if down(egui::Key::ArrowUp) { if mods.shift { mv[2] += 1.0; } else { mv = add(mv, fwd); } }
            if down(egui::Key::ArrowDown) { if mods.shift { mv[2] -= 1.0; } else { mv = sub(mv, fwd); } }
            if down(egui::Key::ArrowRight) { mv = add(mv, r3.cam.right()); }
            if down(egui::Key::ArrowLeft) { mv = sub(mv, r3.cam.right()); }
            if mv != [0.; 3] { r3.cam.pos = add(r3.cam.pos, mul(mv, speed)); moved = true; }
            let rot = 1.4 * dt * camera_rotate;
            if down(egui::Key::Home) { r3.cam.yaw -= rot; moved = true; }
            if down(egui::Key::PageUp) { r3.cam.yaw += rot; moved = true; }
            if down(egui::Key::PageDown) { r3.cam.pitch = (r3.cam.pitch - rot).clamp(-1.55, 1.55); moved = true; }
            if down(egui::Key::End) { r3.cam.pitch = (r3.cam.pitch + rot).clamp(-1.55, 1.55); moved = true; }
            if moved { ui.ctx().request_repaint(); }
            let pressed = |k: egui::Key| presses.contains(&k);
            if !mods.command && !mods.shift {
                if pressed(egui::Key::A) { r3.bright = !r3.bright; }
                if pressed(egui::Key::B) { r3.borders = !r3.borders; }
                if pressed(egui::Key::L) { r3.lights = !r3.lights; }
                if pressed(egui::Key::M) { r3.markers = !r3.markers; }
                if pressed(egui::Key::W) { r3.wire = !r3.wire; }
                if pressed(egui::Key::D) { r3.sel.clear(); }
                if pressed(egui::Key::Q) && focused && hovered && r3.kb_active && !list_active && !r3.sel.is_empty() && !r3.pg_edit && !r3.land_edit { open_menu = true; }
                if pressed(egui::Key::C) || pressed(egui::Key::T) {
                    r3.cam.preset(pressed(egui::Key::T), r3.sel_center());
                    moved = true;
                }
            }
            if mods.shift && !mods.command && pressed(egui::Key::C) { r3.objects = !r3.objects; }
            if pressed(egui::Key::F4) { r3.coll = !r3.coll; }
            if pressed(egui::Key::F5) { r3.reload = true; }
            if pressed(egui::Key::Delete) { want_del = true; }
            if mods.command && !mods.shift && pressed(egui::Key::D) { want_dup = true; }
            if !mods.command && !mods.shift && pressed(egui::Key::F) { want_drop = true; }
        }
        // мышь: колесо, средняя кнопка, правая кнопка
        let shift_rotate = mods.shift && pdelta != Vec2::ZERO && (
            r3.drag == Some(1) && b_mid
            || hovered && !b_pri && !b_sec && !b_mid && r3.edit.is_none()
        );
        if shift_rotate {
            if shift_orbit {
                let (point, distance) = r3.rot_pivot.unwrap_or_else(|| {
                    let point = pivot(r3);
                    (point, len(sub(r3.cam.pos, point)).max(50.0))
                });
                r3.rot_pivot = Some((point, distance));
                r3.cam.rotate(pdelta * camera_rotate);
                r3.cam.pos = sub(point, mul(r3.cam.fwd(), distance));
            } else {
                r3.cam.rotate(pdelta * camera_rotate);
            }
            moved = true;
        } else if r3.drag == Some(1) && b_mid && !mods.shift {
            if vkey {
                r3.cam.pos = add(r3.cam.pos, mul(fwd, -pdelta.y * r3.hover_dist.clamp(150.0, 9000.0) * 0.004 * camera_zoom));
            } else {
                let k = r3.hover_dist.clamp(150.0, 9000.0) * 0.0016 * camera_pan;
                r3.cam.pos = add(r3.cam.pos, add(mul(r3.cam.right(), -pdelta.x * k), mul(r3.cam.up(), pdelta.y * k)));
            }
            moved = true;
        } else if r3.drag == Some(2) && b_sec && r3.sel.is_empty() {
            r3.cam.rotate(pdelta * camera_rotate);
            moved = true;
        } else if hovered && space && pdelta != Vec2::ZERO {
            let k = r3.hover_dist.clamp(150.0, 9000.0) * 0.0016 * camera_pan;
            r3.cam.pos = add(r3.cam.pos, add(mul(r3.cam.right(), -pdelta.x * k), mul(r3.cam.up(), pdelta.y * k)));
            moved = true;
        } else if hovered && vkey && pdelta != Vec2::ZERO {
            r3.cam.pos = add(r3.cam.pos, mul(fwd, -pdelta.y * r3.hover_dist.clamp(150.0, 9000.0) * 0.004 * camera_zoom));
            moved = true;
        }
        if hovered && scroll != 0.0 {
            let dist = r3.hover_dist.clamp(150.0, 9000.0);
            r3.cam.pos = add(r3.cam.pos, mul(r3.cam.fwd(), scroll * dist * 0.0022 * camera_zoom));
            moved = true;
        }
        if !mods.shift || !shift_orbit || scroll != 0.0 { r3.rot_pivot = None; }
        if moved { ui.ctx().request_repaint(); }

        // ---- луч под курсором, выбор и правка объектов ----
        let vp = r3.view_proj(aspect);
        let ivp = inv4(&vp);
        let to_ray = |p: Pos2| unproject(&ivp, (p.x - rect.min.x) / rect.width(), (p.y - rect.min.y) / rect.height());
        let ray = resp.hover_pos().map(to_ray);
        let latest = ui.input(|i| i.pointer.latest_pos());
        let ray_any = latest.map(to_ray);
        let ptr = latest.unwrap_or(Pos2::ZERO);
        let (mut lp, mut lr, mut rp, mut rr) = ui.input(|i| (i.pointer.button_pressed(egui::PointerButton::Primary), i.pointer.button_released(egui::PointerButton::Primary), i.pointer.button_pressed(egui::PointerButton::Secondary), i.pointer.button_released(egui::PointerButton::Secondary)));
        let mut dbl = ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
        if draft_here && !r3.pg_edit && !r3.land_edit && resp.clicked() && !space && !mods.shift {
            if let Some((o, d)) = ray {
                let skip: Vec<_> = r3.insts.iter().enumerate().filter(|(_, s)| s.marker).map(|(i, _)| i).collect();
                if let Some((pos, _)) = r3.surface_hit(o, d, &skip) {
                    let draft = r3.travel_draft.as_mut().unwrap();
                    draft.pos = Some(pos);
                    let rot = draft.rot;
                    let i = match r3.focus_inst(&Focus::Travel) {
                        Some(i) => { r3.set_inst(i, pos, rot, 1.0); i }
                        None => r3.push_travel_marker(TRAVEL_DRAFT, pos, rot),
                    };
                    r3.sel.clear(); r3.sel.insert(i); r3.sel_last = Some(i);
                    r3.hover_stale = true;
                    ui.ctx().request_repaint();
                }
            }
            lp = false; lr = false; dbl = false;
            r3.press = None;
        }
        // режим правки путевой сетки: мышь и клавиши принадлежат сетке, объекты не трогаем
        let mut pg_changed: Vec<(i32, i32)> = vec![];
        if r3.pg_edit {
            let pin = super::pgedit::PgIn { lp: lp && hovered, add_point: resp.clicked_by(egui::PointerButton::Secondary) || resp.double_clicked(), lr, b_pri, ptr, ray, ray_any, zdown: r3.keys.contains(&egui::Key::Z), ctrl: mods.command, presses: &presses, keys_ok, vp, rect };
            pg_changed = r3.pg_input(&pin);
            for g in &pg_changed { if !r3.pg_dirty.contains(g) { r3.pg_dirty.push(*g); } }
            pg_changed.clear();
            lp = false; lr = false; rp = false; rr = false; dbl = false; want_del = false;
            r3.press = None;
            r3.drag = None;
            ui.ctx().request_repaint();
        }
        if open_menu { if let Some(p) = ui.input(|i| i.pointer.latest_pos()) { r3.menu = Some(super::r3menu::MenuSt { at: p, sub: None }); } }
        let mut open_form: Option<(RefSrc, String)> = None;
        let mut open_marker: Option<V3> = None;
        let mut ops: Vec<EOp> = vec![];
        // наведение: подсказка и расстояние для масштаба движений камеры
        if let Some((o, d)) = ray {
            if r3.edit.is_none() && r3.rot_pivot.is_none() && (pdelta != Vec2::ZERO || r3.hover_stale) {
                let (obj, land) = r3.pick(o, d);
                r3.hover_stale = false;
                r3.hover_id = obj.map(|(i, _)| r3.insts[i].id.clone());
                r3.hover_sel = obj.map_or(false, |(i, _)| r3.is_selected_obj(i));
                let t = match (obj, land) { (Some((_, a)), Some(b)) => Some(a.min(b)), (Some((_, a)), None) => Some(a), (None, b) => b };
                if let Some(t) = t { r3.hover_dist = t; r3.pivot = Some(add(o, mul(d, t))); }
            }
        } else if r3.edit.is_none() { r3.hover_id = None; r3.hover_sel = false; }
        if hovered && (r3.hover_sel && r3.edit.is_none() && r3.boxsel.is_none() && !b_pri || r3.edit.as_ref().map_or(false, |e| e.kind == 0)) { ui.ctx().set_cursor_icon(egui::CursorIcon::Move); }
        // нажатие и отпускание могут прийти в одном кадре (быстрый щелчок): владельцем перетаскивания становимся по самому нажатию
        if r3.drag.is_none() && hovered && !text_focus { if lp { r3.drag = Some(0); } else if rp { r3.drag = Some(2); } }
        // нажатие левой: запоминаем, что под курсором
        if lp && r3.drag == Some(0) {
            if let Some((o, d)) = ray {
                let (mut obj, _) = r3.pick(o, d);
                // мимо модели, но внутри рамки выбранного объекта (ближе того, во что попали): только снять выбор, ничего не хватать
                let mut void = false;
                if !mods.command && obj.map_or(true, |(i, _)| !r3.is_selected_obj(i)) {
                    if let Some(tb) = r3.sel.iter().filter_map(|&j| r3.insts.get(j).and_then(|s| r3.ray_box(s, o, d))).reduce(f32::min) {
                        if obj.map_or(true, |(_, t)| tb < t) { obj = None; void = true; }
                    }
                }
                r3.press = Some(Press { pos: ptr, obj: obj.map(|x| x.0), hit: obj.map(|(_, t)| add(o, mul(d, t))).unwrap_or([0.; 3]), ctrl: mods.command, void });
            }
        }
        // правая: поворот выбранных объектов (без выбора вращает камеру)
        if rp && r3.drag == Some(2) && !r3.sel.is_empty() { r3.begin_edit(1, [0.; 3], ptr); }
        let keys = r3.keys.clone();
        if b_pri && r3.drag == Some(0) {
            if let Some(pr) = r3.press.clone() {
                if r3.edit.is_none() && pr.obj.is_none() && !pr.void && r3.boxsel.is_none() && (ptr - pr.pos).length() > 4.0 { r3.boxsel = Some(pr.pos); }
                if r3.edit.is_none() && (ptr - pr.pos).length() > 4.0 {
                    if let Some(i) = pr.obj {
                        if r3.editable(i) || r3.is_door_marker(i) {
                            if !r3.sel.contains(&i) { if !pr.ctrl { r3.sel.clear(); } r3.sel.insert(i); r3.sel_last = Some(i); }
                            let kind = if keys.contains(&egui::Key::S) { 2 } else { 0 };
                            r3.begin_edit(kind, pr.hit, pr.pos);
                        }
                    }
                }
                if let Some((k, m0)) = r3.edit.as_ref().map(|e| (e.kind, e.mouse0)) {
                    if k == 0 { if let Some((o, d)) = ray_any { r3.drag_move(o, d, &keys, mods.alt, object_move); } }
                    else if k == 2 { r3.apply_scale(((m0.y - ptr.y) * 0.005).exp()); }
                    ui.ctx().request_repaint();
                }
            }
        }
        if b_sec && r3.drag == Some(2) && r3.edit.as_ref().map_or(false, |e| e.kind == 1) {
            let ax_n = if keys.contains(&egui::Key::X) { 0 } else if keys.contains(&egui::Key::Y) { 1 } else { 2 };
            let (ax, dd) = if r3.rot_cursor {
                // как в TES CS: объект поворачивается вслед за курсором, который обходит его на экране
                let axis_w: V3 = match ax_n { 0 => [1., 0., 0.], 1 => [0., 1., 0.], _ => [0., 0., 1.] };
                let centre = r3.edit.as_ref().and_then(|e| { let o = group_rotation_center(e, r3.group_rotate).unwrap_or(e.orig[e.refi].0); let v = [o[0], o[1], o[2], 1.0]; let mut c = [0f32; 4]; for r in 0..4 { c[r] = vp[r] * v[0] + vp[4 + r] * v[1] + vp[8 + r] * v[2] + vp[12 + r]; } if c[3] <= 0.0 { None } else { Some(Pos2::new(rect.min.x + (c[0] / c[3] * 0.5 + 0.5) * rect.width(), rect.min.y + (0.5 - c[1] / c[3] * 0.5) * rect.height())) } });
                let mut d_ang = 0.0;
                if let Some(c) = centre {
                    let v = ptr - c;
                    if v.length() > 8.0 {
                        let a = v.y.atan2(v.x);
                        if let Some(e) = r3.edit.as_mut() {
                            if let Some(pa) = e.last_ang { let mut d = a - pa; while d > std::f32::consts::PI { d -= 2.0 * std::f32::consts::PI; } while d < -std::f32::consts::PI { d += 2.0 * std::f32::consts::PI; } d_ang = -d; }
                            e.last_ang = Some(a);
                        }
                    }
                }
                // ось смотрит на зрителя: против часовой стрелки на экране совпадает с положительным поворотом
                let sg = if dot(axis_w, fwd) < 0.0 { 1.0 } else { -1.0 };
                (ax_n, sg * d_ang * 100.0)
            } else {
                match ax_n { 0 => (0, pdelta.y), 1 => (1, pdelta.x), _ => (2, -pdelta.x) }
            };
            if let Some(e) = r3.edit.as_mut() { e.acc += dd * 0.01 * object_rotate; }
            r3.apply_rot(ax);
            ui.ctx().request_repaint();
        }
        if lr {
            if let Some(p0) = r3.boxsel.take() {
                // отпустили рамку: выбираются объекты, чей центр попал в неё (Ctrl добавляет к выбору)
                let bx = Rect::from_two_pos(p0, ptr);
                let add_to = r3.press.as_ref().map_or(false, |p| p.ctrl);
                let hit: Vec<usize> = (0..r3.insts.len()).filter(|&i| {
                    let s = &r3.insts[i];
                    // объекты без модели (списки существ, звуки, светильники без модели) видны маркером — рамка берёт и их,
                    // иначе «Вырезать» оставлял бы их в ячейке
                    r3.editable(i) && r3.visible_inst(s) && !r3.layers.hidden(s) && R3::pg_screen(&vp, rect, r3.world_center(s).0).map_or(false, |(p, _)| bx.contains(p))
                }).collect();
                if !add_to { r3.sel.clear(); }
                for &i in &hit { r3.sel.insert(i); r3.sel_last = Some(i); }
                // опорным остаётся объект основной ячейки, иначе рамка через границу ячеек переключила бы основную ячейку
                let g = r3.grid;
                if r3.ext { if let Some(&m) = hit.iter().rev().find(|&&i| { let p = r3.insts[i].pos; ((p[0] / 8192.0).floor() as i32, (p[1] / 8192.0).floor() as i32) == g }) { r3.sel_last = Some(m); } }
                r3.press = None;
            } else if r3.edit.as_ref().map_or(false, |e| e.kind != 1) {
                if let Some(ed) = r3.edit.take() { if ed.changed { ops = r3.edit_ops(&ed); } }
            } else if let Some(pr) = r3.press.clone() {
                if pr.void && r3.edit.is_none() { r3.sel.clear(); }
                else if (ptr - pr.pos).length() <= 4.0 && r3.edit.is_none() {
                    if dbl { if let Some(i) = pr.obj { if r3.editable(i) { let s = &r3.insts[i]; open_form = Some((RefSrc { owner: s.owner.clone(), num: s.num, file: s.file, rec: s.rec }, s.id.clone())); } else if r3.insts[i].file == usize::MAX && r3.insts[i].id == "DoorMarker" { open_marker = Some(r3.insts[i].pos); } } }
                    let stamp = (r3.gen_seen, r3.insts.len());
                    let back = r3.sel_before.take().filter(|b| dbl && !pr.ctrl && pr.obj == Some(b.0) && (b.2, b.3) == stamp);
                    match pr.obj {
                        Some(i) if back.is_some() => { r3.sel = back.unwrap().1; r3.sel_last = Some(i); }
                        Some(i) => {
                            if !pr.ctrl && r3.sel.len() > 1 && r3.sel.contains(&i) { r3.sel_before = Some((i, r3.sel.clone(), stamp.0, stamp.1)); }
                             if pr.ctrl { if !r3.sel.remove(&i) { r3.sel.insert(i); r3.sel_last = Some(i); } } else { r3.sel.clear(); r3.sel.insert(i); r3.sel_last = Some(i); } }
                        None => { if !pr.ctrl { r3.sel.clear(); } }
                    }
                }
            }
            r3.press = None;
        }
        if rr { if r3.edit.as_ref().map_or(false, |e| e.kind == 1) { if let Some(ed) = r3.edit.take() { if ed.changed { ops = r3.edit_ops(&ed); } } } }
        // что нужно знать про выбранные объекты для удаления, копирования, переноса на пол
        let need_sel = want_del || want_dup || want_drop || ev_copy || ev_cut;
        let mut selected_refs = if need_sel || ev_paste && paste_in_place {
            r3.sel_refs()
        } else {
            Vec::new()
        };
        let primary = r3.primary_ref(&selected_refs);
        // Keep the copied primary reference first so the clipboard has an unambiguous paste anchor.
        if ev_copy || ev_cut {
            if let Some(i) = selected_refs.iter().position(|&i| Some(i) == primary) {
                selected_refs.swap(0, i);
            }
        }
        let transform = |j: usize| {
            let s = &r3.insts[j];
            (RefSrc { owner: s.owner.clone(), num: s.num, file: s.file, rec: s.rec }, s.pos, s.rot, s.sc)
        };
        let paste_target = if ev_paste && paste_in_place { primary.map(transform) } else { None };
        let selinfo: Vec<_> = if need_sel { selected_refs.into_iter().map(transform).collect() } else { Vec::new() };
        let mut drops: Vec<(RefSrc, V3, V3, f32)> = vec![];
        if want_drop {
            let skip = r3.edit_targets();
            for (src, pos, rot, sc) in selinfo.iter() {
                let j = r3.insts.iter().position(|s| s.owner == src.owner && s.num == src.num && !s.marker);
                let (top, bottom) = match j { Some(j) => { let s = &r3.insts[j]; let m = &r3.models[s.model]; let mut lo = f32::MAX; let mut hi = f32::MIN; for k in 0..8 { let c = xform_point(&s.mat, [if k & 1 == 0 { m.bmin[0] } else { m.bmax[0] }, if k & 2 == 0 { m.bmin[1] } else { m.bmax[1] }, if k & 4 == 0 { m.bmin[2] } else { m.bmax[2] }]); lo = lo.min(c[2]); hi = hi.max(c[2]); } (hi, lo) } None => (pos[2] + 5.0, pos[2]) };
                let o = [pos[0], pos[1], top.max(pos[2]) + 1.0];
                let (obj, land) = r3.pick_ex(o, [0., 0., -1.], &skip);
                let t = match (obj, land) { (Some((_, a)), Some(b)) => Some(a.min(b)), (Some((_, a)), None) => Some(a), (None, b) => b };
                if let Some(t) = t {
                    let dz = o[2] - t - bottom;
                    if dz.abs() > 0.001 {
                        drops.push((src.clone(), [pos[0], pos[1], pos[2] + dz], *rot, *sc));
                    }
                }
            }
        }
        let cell_id = r3.cell.map(|(f, r)| (f, r));
        let ext_cell = r3.ext;
        // точка вставки: под курсором; если по новой ячейке курсор ещё не водили — перед камерой
        let paste_at = r3.pivot.or_else(|| Some(add(r3.cam.pos, mul(r3.cam.fwd(), 400.0))));
        // ---- действия с данными плагинов (после отпускания заимствования окна рендера) ----
        if let Some((src, id)) = open_form { self.open_ref_form(src, &id); }
        if !pg_changed.is_empty() { self.pg_commit(pg_changed); }
        if let Some(p) = open_marker { self.open_marker_form(p); }
        let mut sel_after: Option<Vec<(String, u32)>> = None;
        let mut done_edit = false;
        if !ops.is_empty() { done_edit = true; self.r3_commit_keep(ops, &mut sel_after); }
        if want_del && !selinfo.is_empty() {
            done_edit = true;
            let o: Vec<EOp> = selinfo.iter().map(|(s, ..)| EOp::Del(s.clone())).collect();
            self.r3.sel.clear();
            self.r3_commit(o);
        }
        if !drops.is_empty() { done_edit = true; let o: Vec<EOp> = drops.into_iter().map(|(s, p, r, sc)| EOp::Set(s, p, r, sc)).collect(); self.r3_commit_keep(o, &mut sel_after); }
        if want_dup && !selinfo.is_empty() {
            let mut cache = std::collections::HashMap::new();
            let mut o: Vec<EOp> = vec![];
            for (s, p, r, sc) in selinfo.iter() {
                if let (Some(t), Some(k)) = (self.r3_item_json(s, &mut cache), self.r3_cell_key_of(s)) { o.push(EOp::Add { template: t, cell: k, pos: *p, rot: *r, sc: *sc }); }
            }
            if !o.is_empty() { done_edit = true; let made = self.r3_commit(o); sel_after = Some(made); }
        }
        if ev_copy || ev_cut {
            let mut cache = std::collections::HashMap::new();
            let mut clip = vec![];
            for (s, p, r, sc) in selinfo.iter() { if let Some(t) = self.r3_item_json(s, &mut cache) { clip.push(ClipItem { template: t, pos: *p, rot: *r, sc: *sc, cell: self.r3_cell_key_of(s) }); } }
            if !clip.is_empty() { self.log((if super::i18n::is_ru() { format!("Скопировано объектов: {}", clip.len()) } else { format!("Objects copied: {}", clip.len()) })); ui.ctx().copy_text(format!("MFRCS objects: {}", clip.len())); self.r3.clip = clip; }
            if ev_cut && !selinfo.is_empty() {
                done_edit = true;
                let o: Vec<EOp> = selinfo.iter().map(|(s, ..)| EOp::Del(s.clone())).collect();
                self.r3.sel.clear();
                self.r3_commit(o);
            }
        }
        if ev_paste && !self.r3.clip.is_empty() {
            let clip = &self.r3.clip;
            let target_cell = paste_target.as_ref().and_then(|(src, ..)| self.r3_cell_key_of(src));
            let offset = if paste_in_place {
                None
            } else {
                let n = clip.len() as f32;
                let (mut cx, mut cy, mut cz) = (0.0, 0.0, f32::MAX);
                for c in clip {
                    cx += c.pos[0] / n;
                    cy += c.pos[1] / n;
                    cz = cz.min(c.pos[2]);
                }
                paste_at.map(|p| sub(p, [cx, cy, cz]))
            };
            let int_id = cell_id.map(|(f, r)| self.files[f].recs[r].id.to_lowercase()).unwrap_or_default();
            let mut o: Vec<EOp> = vec![];
            for (i, c) in clip.iter().enumerate() {
                let (pos, rot, sc) = match &paste_target {
                    Some((_, pos, rot, sc)) if clip.len() == 1 => (*pos, *rot, *sc),
                    Some((_, pos, ..)) if i == 0 => (*pos, c.rot, c.sc),
                    Some((_, pos, ..)) => (add(*pos, sub(c.pos, clip[0].pos)), c.rot, c.sc),
                    None => (offset.map_or(c.pos, |delta| add(c.pos, delta)), c.rot, c.sc),
                };
                let cell = match (&target_cell, ext_cell, i) {
                    (Some(cell @ CellKey::Int(_)), _, _) | (Some(cell), _, 0) => cell.clone(),
                    (_, true, _) => CellKey::Ext(format!("{},{}", (pos[0] / 8192.0).floor() as i32, (pos[1] / 8192.0).floor() as i32)),
                    _ => CellKey::Int(int_id.clone()),
                };
                // копия в другую ячейку: владелец не переносится (как в CSSE), иначе предметы окажутся «чужими» в новом месте
                let mut template = c.template.clone();
                if c.cell.as_ref().map_or(false, |k| *k != cell) {
                    if let Some(m) = template.as_object_mut() { for k in ["owner", "owner_global", "owner_faction", "owner_faction_rank"] { m.remove(k); } }
                }
                o.push(EOp::Add { template, cell, pos, rot, sc });
            }
            done_edit = true;
            let made = self.r3_commit(o);
            sel_after = Some(made);
        }
        // перетаскивание записи из Object Window в окно рендера: объект встает под курсором
        let mut add_req: Option<(String, [u8; 4], Option<V3>)> = None;
        let mut add_many: Vec<(String, [u8; 4])> = vec![];
        let mut many_at: Option<V3> = None;
        // отдельные окна: записи бросают из окна Object Window, отпускание кнопки ловит оно и передает сюда место на экране
        if let Some(inner) = ui.ctx().input(|i| i.viewport().inner_rect) { self.render_scr = Some((rect.translate(inner.min.to_vec2()), inner.min.to_vec2())); }
        let ext = self.r3_drop.take();
        let cur = match &ext { Some((_, first, more)) => Some((first.clone(), more.clone(), true)), None => self.dnd.clone().map(|f| (f, self.dnd_more.clone(), false)) };
        if let Some(((did, dtag), more, is_ext)) = cur {
            let ray_drop = match &ext { Some((p, _, _)) => Some(to_ray(*p)), None => ray_any };
            if is_ext || ui.input(|i| i.pointer.any_released()) && latest.map_or(false, |p| rect.contains(p) && ui.ctx().layer_id_at(p).map_or(true, |l| l == ui.layer_id())) {
                let at = ray_drop.and_then(|(o, d)| { let (obj, land) = self.r3.pick(o, d); match (obj, land) { (Some((_, a)), Some(b)) => Some(a.min(b)), (Some((_, a)), None) => Some(a), (None, b) => b }.map(|t| add(o, mul(d, t))) });
                // несколько объектов сразу: ставятся рядом в линию под курсором, одним шагом отмены
                let all: Vec<(String, [u8; 4])> = std::iter::once((did, dtag)).chain(more.into_iter()).collect();
                for (id, t) in all {
                    if PLACEABLE.iter().any(|x| **x == t) { add_many.push((id, t)); }
                    else { self.log(format!("{}: {}", id, tl("this object type cannot be placed in the render window"))); }
                }
                if add_many.len() == 1 { let (id, t) = add_many.pop().unwrap(); add_req = Some((id, t, at)); } else { many_at = at; }
            }
        }
        // ПКМ без движения по пустому месту (ничего не выбрано): меню «Add item»
        if rp && hovered { self.rpress = latest; }
        if rr {
            if let (Some(p0), Some(p1)) = (self.rpress.take(), latest) {
                if (p1 - p0).length() < 4.0 && self.r3.sel.is_empty() && self.r3.cell.is_some() && self.add_menu.is_none() && !self.r3.land_edit {
                    let mut ids: Vec<(String, [u8; 4])> = vec![];
                    for t in PLACEABLE.iter() { for id in self.ids(&[*t]).iter() { ids.push((id.clone(), **t)); } }
                    ids.sort_by_key(|x| x.0.to_lowercase());
                    self.add_menu = Some(AddMenu { at: p1, world: self.r3.pivot, text: String::new(), ids, focus: true });
                }
            }
        }
        if let Some(mut m) = self.add_menu.take() {
            let mut keep = true;
            let mut chosen: Option<(String, [u8; 4])> = None;
            egui::Area::new(egui::Id::new("r3_add_menu")).order(egui::Order::Foreground).fixed_pos(m.at).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(230.0);
                    ui.label(tl("Add item by ID"));
                    let q = m.text.trim().to_lowercase();
                    let exact = self.win_placeable(&q);
                    let bad = !q.is_empty() && exact.is_none();
                    let mut te = egui::TextEdit::singleline(&mut m.text).desired_width(220.0);
                    if bad { te = te.text_color(egui::Color32::from_rgb(200, 30, 30)); }
                    let r = ui.add(te);
                    if m.focus { r.request_focus(); m.focus = false; }
                    if bad { ui.colored_label(egui::Color32::from_rgb(200, 30, 30), tl("not an object that can be placed")); }
                    let hits: Vec<&(String, [u8; 4])> = if q.is_empty() { vec![] } else { m.ids.iter().filter(|x| x.0.to_lowercase().contains(&q)).take(8).collect() };
                    for h in hits { if ui.selectable_label(false, format!("{}  ({})", h.0, type_title(&h.1))).clicked() { chosen = Some((h.0.clone(), h.1)); } }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { if let Some(t) = exact { chosen = Some((m.text.trim().to_string(), t)); } }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) { keep = false; }
                });
            });
            if ui.input(|i| i.pointer.any_pressed()) { if let Some(p) = ui.input(|i| i.pointer.interact_pos()) { if !egui::Rect::from_min_size(m.at, egui::vec2(240.0, 260.0)).contains(p) { keep = false; } } }
            if let Some((id, t)) = chosen { add_req = Some((id, t, m.world)); keep = false; }
            if keep { self.add_menu = Some(m); }
        }
        if self.r3.menu.is_some() { if self.r3_menu_ui(ui.ctx(), &mut sel_after) { done_edit = true; } }
        if let Some((id, tag, at)) = add_req {
            if let Some(made) = self.r3_add_new(&id, tag, at) { sel_after = Some(made); done_edit = true; }
        }
        if !add_many.is_empty() {
            if let Some(made) = self.r3_add_many(&add_many, many_at) { sel_after = Some(made); done_edit = true; }
        }
        if step_animation {
            self.r3_step_animation();
            ui.ctx().request_repaint();
        }
        if done_edit { self.r3.sel_after = sel_after.take().or(self.r3.sel_after.take()); self.r3.reload = true; ui.ctx().request_repaint(); }
        let r3 = &mut self.r3;

        r3.land_ring = None;
        if r3.land_edit && r3.cell.is_some() {
            let lin = super::landedit::LandIn { lp: lp && hovered, lr, b_pri, rp: rp && hovered, rr, b_sec: b_sec_raw && hovered, ptr, pdelta, ray_any, ctrl: mods.command };
            r3.land_input(&self.files, &lin);
            lp = false; lr = false; rp = false; rr = false; dbl = false; want_del = false;
            r3.press = None; r3.drag = None;
            ui.ctx().request_repaint();
        }
        if !b_pri { r3.boxsel = None; }
        r3.paint_render_scene(ui, rect, t0);
    }
}

impl R3 {
    fn paint_render_scene(&mut self, ui: &mut Ui, rect: Rect, started: Instant) {
        let r3 = self;
        r3.build_frame(rect.width() / rect.height(), (rect.width(), rect.height()));
        let sh = r3.shared.clone();
        ui.painter().add(egui::Shape::Callback(egui::PaintCallback { rect, callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| { r3gl::paint(&sh, &info, painter); })) }));
        let (vp, calls, tris, err) = r3.shared.lock().map(|s| {
            r3.draw_axis_labels(&ui.painter_at(rect), &s.frame.vp, rect);
            (s.frame.vp, s.draw_calls, s.tris, s.err.clone())
        }).unwrap_or(([0.; 16], 0, 0, None));
        let mut lines: Vec<String> = vec![];
        if r3.cell.is_none() { lines.push(tl("Double-click a cell in Cell View to load it here").to_string()); }
        else {
            lines.push(format!("{}   {}: {}/{}   {} {}  {} {}", r3.title, tl("Objects"), r3.visible, r3.insts.len(), calls, tl("draw calls"), tris / 1000, "k tris"));
            if r3.loading { lines.push(format!("{} {}/{}", tl("Loading models:"), r3.models_total.saturating_sub(r3.mq.len()), r3.models_total)); }
        }
        if r3.pg_edit {
            lines.push(format!("{}: {} {}, {} {}, {} {}, {} {}", if is_ru() { "Путевая сетка" } else { "Path grid" }, if is_ru() { "точек" } else { "points" }, r3.pg.iter().map(|g| g.pts.len()).sum::<usize>(), if is_ru() { "сетей" } else { "networks" }, r3.pg.iter().map(|g| g.components()).sum::<usize>(), if is_ru() { "одиночных" } else { "isolated" }, r3.pg.iter().map(|g| g.connected_points().into_iter().filter(|linked| !linked).count()).sum::<usize>(), if is_ru() { "выбрано" } else { "selected" }, r3.pg_sel.len()));
            lines.push(if is_ru() { "ЛКМ - выбрать и тянуть (Z + ЛКМ - по высоте), Ctrl + щелчок по другой точке - связать/разорвать".to_string() } else { "LMB select/drag (Z + LMB: height), Ctrl + click another point: connect/disconnect".to_string() });
            lines.push(tl("Right-click or double-click a surface: new point. Del: delete. Esc: deselect.").to_string());
        }
        if let Some(i) = r3.sel.iter().next() { if let Some(s) = r3.insts.get(*i) { lines.push(format!("{}: {} ({}){}", tl("Selected"), s.id, type_title(&s.tag), if r3.sel.len() > 1 { format!("  (+{})", r3.sel.len() - 1) } else { String::new() })); } }
        else if let Some(h) = &r3.hover_id { lines.push(h.clone()); }
        if let Some(e) = err { lines.push(format!("OpenGL: {e}")); }
        let painter = ui.painter_at(rect);
        if r3.fly.is_some() {
            lines.push(tl("Fly   Esc to exit").to_string());
            let center = rect.center();
            for offset in [Vec2::new(8., 0.), Vec2::new(0., 8.)] {
                painter.line_segment([center - offset, center + offset], egui::Stroke::new(3., Color32::BLACK));
                painter.line_segment([center - offset, center + offset], egui::Stroke::new(1., Color32::WHITE));
            }
        }
        if let (Some(p0), Some(ptr)) = (r3.boxsel, ui.input(|i| i.pointer.latest_pos())) {
            painter.rect_stroke(Rect::from_two_pos(p0, ptr), 0.0, egui::Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Inside);
            ui.ctx().request_repaint();
        }
        if let Some((c, rad)) = r3.land_ring {
            let pts: Vec<Pos2> = (0..=48).filter_map(|i| { let a = i as f32 / 48.0 * std::f32::consts::TAU; R3::pg_screen(&vp, rect, [c[0] + a.cos() * rad, c[1] + a.sin() * rad, c[2]]).map(|x| x.0) }).collect();
            if pts.len() > 2 { painter.add(egui::Shape::line(pts, egui::Stroke::new(1.5, Color32::from_rgb(255, 230, 60)))); }
        }
        let mut y = rect.min.y + 6.0;
        for l in lines {
            let g = painter.layout_no_wrap(l, FontId::proportional(13.0), Color32::WHITE);
            let r = Rect::from_min_size(Pos2::new(rect.min.x + 6.0, y), g.size() + Vec2::new(8.0, 2.0));
            painter.rect_filled(r, 3.0, Color32::from_black_alpha(130));
            painter.galley(Pos2::new(r.min.x + 4.0, r.min.y + 1.0), g, Color32::WHITE);
            y += r.height() + 2.0;
        }
        r3.frame_ms = started.elapsed().as_secs_f32() * 1000.0;
    }
}

fn axis_label_pos(rect: Rect, center: Option<Pos2>, endpoint: Pos2, axis: usize) -> Option<Pos2> {
    let Some(center) = center.filter(|&p| rect.contains(p)) else {
        return rect.contains(endpoint).then_some(endpoint);
    };
    let delta = endpoint - center;
    let desired = if delta.length_sq() < 64. {
        // In a straight-on view, the axis toward the camera projects almost to a point.
        [Vec2::new(14., 0.), Vec2::new(0., -14.), Vec2::new(-14., 0.)][axis]
    } else {
        delta + delta.normalized() * 8.
    };
    let edge_fraction = |lo: f32, hi: f32, origin: f32, motion: f32| {
        if motion > 0. { (hi - origin) / motion }
        else if motion < 0. { (lo - origin) / motion }
        else { 1. }
    };
    let t = edge_fraction(rect.left(), rect.right(), center.x, desired.x)
        .min(edge_fraction(rect.top(), rect.bottom(), center.y, desired.y)).min(1.);
    Some(center + desired * t)
}

/// отладка: MFRCS_R3LOG=путь - дописывать запрошенные модели и текстуры
pub(super) fn r3log(s: &str) {
    if let Some(p) = std::env::var_os("MFRCS_R3LOG") { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{s}"); } }
}

#[cfg(test)]
mod viewport_tests {
    use super::*;

    #[test]
    fn sky_dome_is_drawn_before_everything_inside_it() {
        let (dome, inner, far, near) = (blend_order(300., 19_500.), blend_order(300., 15_000.), blend_order(5000., 90.), blend_order(200., 90.));
        assert!(dome < inner && inner < far && far < near);
        assert_eq!(blend_order(1020., 50.), blend_order(1050., 50.));
    }

    #[test]
    fn fly_movement_and_surface_approach_are_bounded() {
        use egui::Key;
        let cam = Camera { pos: [0.; 3], yaw: 0., pitch: 0. };
        let keys = |keys: &[Key]| keys.iter().copied().collect();
        assert_eq!(fly_motion(&cam, &keys(&[Key::W, Key::S])), [0.; 3]);
        assert_eq!(fly_motion(&cam, &keys(&[Key::Q])), [0., 0., -1.]);
        assert_eq!(fly_motion(&cam, &keys(&[Key::E])), [0., 0., 1.]);
        let diagonal = fly_motion(&cam, &keys(&[Key::W, Key::D]));
        assert!(diagonal[0] > 0. && diagonal[1] > 0. && (len(diagonal) - 1.0).abs() < 0.001);
        assert_eq!(fly_approach(1000.0), 928.0);
        assert_eq!(fly_approach(35.0), 0.0);
    }

    #[test]
    fn fly_capture_responds_to_raw_motion_and_releases_on_escape_or_focus_loss() {
        use egui::{Event, Key, Modifiers};
        let mut app = super::super::audit_tests::app();
        app.st.fly_key = 7;
        app.r3.cell = Some((0, 0));
        let ctx = egui::Context::default();
        let key = |key| Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let mut frame = |event, focused| {
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let rect = ui.max_rect();
                    assert!(app.fly_frame(ui, rect, true, std::slice::from_ref(&event), focused));
                });
            });
            let grab = output.viewport_output[&egui::ViewportId::ROOT].commands.iter().find_map(|command| {
                if let egui::ViewportCommand::CursorGrab(mode) = command { Some(*mode) } else { None }
            });
            (app.fly_viewport(), app.r3.cam.yaw, grab)
        };
        use egui::viewport::CursorGrab;
        let (viewport, _, grab) = frame(key(Key::F7), true);
        assert_eq!(viewport, Some(egui::ViewportId::ROOT));
        assert_eq!(grab, Some(CursorGrab::Locked));
        assert!(frame(Event::MouseMoved(Vec2::new(24., 0.)), true).1 > 0.);
        assert_eq!(frame(key(Key::Escape), true).2, Some(CursorGrab::None));
        assert_eq!(frame(key(Key::F7), true).0, Some(egui::ViewportId::ROOT));
        let (viewport, _, grab) = frame(Event::WindowFocused(false), false);
        assert_eq!(viewport, None);
        assert_eq!(grab, Some(CursorGrab::None));
    }

    #[test]
    fn axis_label_stays_on_the_axis_at_the_viewport_edge() {
        let rect = Rect::from_min_max(Pos2::new(10., 10.), Pos2::new(100., 100.));
        let center = Pos2::new(40., 50.);
        let label = axis_label_pos(rect, Some(center), Pos2::new(160., 20.), 0).unwrap();
        assert!((label.x - 100.).abs() < 0.001);
        assert!((label.y - 35.).abs() < 0.001);
        assert_eq!(axis_label_pos(rect, Some(center), center, 2), Some(Pos2::new(26., 50.)));
        assert_eq!(axis_label_pos(rect, None, Pos2::new(160., 20.), 0), None);
    }

    #[test]
    fn group_pivot_keeps_a_rope_and_its_lamp_together() {
        let edit = EditSt {
            kind: 1, targets: vec![0, 1], orig: vec![([10., 0., 4.], [0.; 3], 1.), ([-10., 0., 4.], [0.; 3], 1.)],
            grab: [0.; 3], mouse0: Pos2::ZERO, acc: 0., changed: false, refi: 0, mode: 0, rot_axis: 2, last_ang: None,
        };
        let center = group_rotation_center(&edit, true).unwrap();
        assert_eq!(center, [0., 0., 4.]);
        assert!(group_rotation_center(&edit, false).is_none());
        let matrix = world_axis_rot(2, std::f32::consts::FRAC_PI_2);
        let rotate = |position| add(center, xform_dir(&matrix, sub(position, center)));
        let (a, b) = (rotate(edit.orig[0].0), rotate(edit.orig[1].0));
        assert!((len(sub(a, b)) - 20.).abs() < 1e-4);
        assert!(a[0].abs() < 1e-4 && (a[1].abs() - 10.).abs() < 1e-4);
    }

    #[test]
    fn top_view_is_vertical_and_north_is_up_after_rotating() {
        let mut r3 = R3::default();
        let target = [640.0, -350.0, 7000.0];
        r3.cam.yaw = 2.5;
        r3.cam.preset(true, Some((target, 80.0)));
        assert_eq!(r3.cam.yaw, 0.0);
        assert!((r3.cam.pos[0] - target[0]).abs() < 0.001);
        assert!((r3.cam.pos[1] - target[1]).abs() < 0.001);
        let vp = r3.view_proj(1.0);
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(600.0));
        let center = R3::pg_screen(&vp, rect, target).unwrap().0;
        let north = R3::pg_screen(&vp, rect, add(target, [0.0, 80.0, 0.0])).unwrap().0;
        let east = R3::pg_screen(&vp, rect, add(target, [80.0, 0.0, 0.0])).unwrap().0;
        assert!((north.x - center.x).abs() < 0.01 && north.y < center.y);
        assert!((east.y - center.y).abs() < 0.01 && east.x > center.x);
        let before = r3.cam.pos;
        r3.cam.preset(false, None);
        for _ in 0..100 { r3.cam.rotate(Vec2::new(30.0, -10.0)); }
        assert_eq!(r3.cam.pos, before);
    }

    #[test]
    fn same_cell_refresh_preserves_terrain_and_draws_its_sloped_boundaries() {
        fn sub(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
            out.extend(tag); out.extend((data.len() as u32).to_le_bytes()); out.extend(data);
        }
        fn record(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
            out.extend(tag); out.extend((data.len() as u32).to_le_bytes()); out.extend([0; 8]); out.extend(data);
        }
        let mut hedr = [0; 300];
        hedr[..4].copy_from_slice(&1.3f32.to_le_bytes());
        let mut header = vec![];
        sub(&mut header, b"HEDR", &hedr);
        let mut cell = vec![];
        sub(&mut cell, b"NAME", b"Terrain\0");
        sub(&mut cell, b"DATA", &[0; 12]);
        let mut land = vec![];
        sub(&mut land, b"INTV", &[0; 8]);
        sub(&mut land, b"DATA", &[1, 0, 0, 0]);
        let mut heights = 800.0f32.to_le_bytes().to_vec();
        heights.extend([1; 65 * 65]);
        sub(&mut land, b"VHGT", &heights);
        let mut bytes = vec![];
        record(&mut bytes, b"TES3", &header);
        record(&mut bytes, b"CELL", &cell);
        record(&mut bytes, b"LAND", &land);
        let plugin = PluginFile::from_bytes("terrain.esp", bytes, Some("windows-1251")).unwrap();
        let context = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut app = App::new(&context, vec![]);
        app.files = vec![plugin];
        app.r3_load_cell(0, 1);
        while app.r3_pump() {}
        assert!(!app.r3.static_parts.is_empty());
        // ландшафт, вода и заглушки: каждой вершине столько чисел, сколько читает видеокарта
        for (id, part) in &app.r3.shared.lock().unwrap().parts_new {
            assert_eq!(part.verts.len() % r3gl::VSTRIDE, 0, "part {id}");
            assert_eq!(part.idx.iter().max().map(|&i| i as usize + 1), Some(part.verts.len() / r3gl::VSTRIDE), "part {id}");
        }
        assert!(!app.r3.water_parts.is_empty());
        let parts = app.r3.static_parts.clone();
        for _ in 0..12 {
            app.gen += 1;
            app.r3_load_cell(0, 1);
            assert_eq!(app.r3.static_parts, parts);
            assert!(app.r3.land_q.is_empty());
        }
        app.r3.borders = true;
        app.r3.build_frame(1.0, (600.0, 600.0));
        let shared = app.r3.shared.lock().unwrap();
        let edge = &shared.frame.lines_depth;
        assert_eq!(edge.len(), 4 * 64 * 2);
        assert!(edge.iter().all(|v| v.p[2] > 6000.0));
        assert!(edge.iter().any(|v| v.p[2] > 6600.0));
        assert!(edge.chunks_exact(2).all(|line| line[0].p[..2] != line[1].p[..2]));
    }

    #[test]
    fn neighbour_cells_keep_loaded_models_and_the_camera_waits_at_the_new_cell() {
        use serde_json::json;
        let mut app = super::super::audit_tests::app();
        app.st.ext_radius = 1;
        let cells: Vec<_> = [[0, 0], [1, 0], [40, 40]].into_iter().map(|grid| app.insert_value(*b"CELL", json!({
            "type": "Cell", "flags": "", "name": "", "data": {"flags": "", "grid": grid}, "references": []
        })).unwrap()).collect();
        let over = |app: &App, x: f32| (app.r3.cam.pos[0] - (x * 8192. + 4096.)).abs() < 1.;
        app.r3_load_cell(cells[0].0, cells[0].1);
        assert!(app.r3.loading && over(&app, 0.));
        let model = app.r3.model_for("Meshes\\zz.nif".into());
        while app.r3_pump() {}
        app.r3_load_cell(cells[1].0, cells[1].1);
        assert!(over(&app, 1.) && app.r3.model_ix.get("meshes\\zz.nif") == Some(&model));
        // камеру подвинули до конца загрузки: она остаётся где поставили
        app.r3.cam.pos[0] = 77.;
        while app.r3_pump() {}
        assert_eq!(app.r3.cam.pos[0], 77.);
        app.r3_load_cell(cells[2].0, cells[2].1);
        assert!(over(&app, 40.) && app.r3.model_ix.is_empty());
    }

    #[test]
    fn textures_are_decoded_in_background_for_the_current_scene_only() {
        let mut r3 = R3::default();
        let mut tga = vec![0u8; 18];
        tga[2] = 2; tga[12] = 2; tga[14] = 1; tga[16] = 32;
        tga.extend([0, 0, 255, 255, 255, 0, 0, 255]);
        let wait = |r3: &R3| for _ in 0..400 {
            if r3.shared.lock().unwrap().tex_wait == 0 { return; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        r3gl::decode(&r3.shared, 1, "a.tga".into(), tga.clone());
        r3.reset_scene();
        r3gl::decode(&r3.shared, 2, "b.tga".into(), tga);
        r3gl::decode(&r3.shared, 3, "c.dds".into(), b"broken".to_vec());
        wait(&r3);
        let s = r3.shared.lock().unwrap();
        assert_eq!(s.tex_wait, 0);
        assert_eq!(s.tex_new.iter().map(|(id, t)| (*id, t.w, t.h)).collect::<Vec<_>>(), [(2, 2, 1)]);
        assert_eq!((s.tex_bytes, s.tex_bad.as_slice()), (8, &[(3, "c.dds".to_string())][..]));
    }

    /// MFRCS_TEST_ROOT — папка с Data Files, MFRCS_TEST_PLUGIN — плагин, MFRCS_TEST_CELL — «x,y»
    #[test]
    #[ignore = "requires local game data"]
    fn exterior_load_time() {
        let env = |n: &str| std::env::var(n).unwrap();
        let root = std::path::PathBuf::from(env("MFRCS_TEST_ROOT"));
        let mut app = super::super::audit_tests::app();
        app.assets = super::super::assets::Assets::new(root.clone());
        app.files = vec![PluginFile::open(&root.join("Data Files").join(env("MFRCS_TEST_PLUGIN")).display().to_string(), None).unwrap()];
        app.rebuild();
        app.st.ext_radius = 2;
        let (f, r) = app.r3_cell_winner(&CellKey::Ext(env("MFRCS_TEST_CELL"))).unwrap();
        for _ in 0..2 {
            app.r3.reset_scene();
            app.r3.cell = None;
            let t = Instant::now();
            app.r3_load_cell(f, r);
            let refs = t.elapsed();
            let mut longest = 0;
            loop { let p = Instant::now(); let more = app.r3_pump(); longest = longest.max(p.elapsed().as_millis()); if !more { break; } }
            let models = t.elapsed();
            while { let mut s = app.r3.shared.lock().unwrap(); s.tex_new.clear(); s.tex_bytes = 0; s.tex_wait > 0 } { std::thread::sleep(std::time::Duration::from_millis(2)); }
            eprintln!("objects {} models {} textures {}: refs {refs:?}, models {models:?}, longest step {longest} ms, textures {:?}", app.r3.insts.len(), app.r3.models.len(), app.r3.next_tex, t.elapsed());
        }
    }
}

#[cfg(test)]
mod drop_audit {
    use super::*;

    #[test]
    #[ignore = "uses local Balmora records and meshes without saving"]
    fn f_drops_workbench_and_group_of_plants_in_balmora() {
        let game = std::path::PathBuf::from(std::env::var_os("MFRCS_AUDIT_GAME").unwrap());
        let data = game.join("Data Files");
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, vec![]);
        app.assets = super::super::assets::Assets::new(game);
        app.files = ["Morrowind.esm", "Tribunal.esm", "Bloodmoon.esm", "MFR.esm"]
            .into_iter().map(|name| PluginFile::open(data.join(name).to_str().unwrap(), Some("windows-1251")).unwrap()).collect();
        app.active = None;
        app.rebuild();
        app.st.sel_style = 2;
        let cell = CellKey::Ext("-3,-2".into());
        let (fi, ri) = app.r3_cell_winner(&cell).unwrap();
        app.r3_load_cell(fi, ri);
        while app.r3_pump() {}
        let mut points = Vec::new();
        for dy in (640..7400).step_by(220) {
            for dx in (640..7400).step_by(220) {
                let xy = [-3. * 8192. + dx as f32, -2. * 8192. + dy as f32];
                let origin = [xy[0], xy[1], 6000.];
                let (object, land) = app.r3.pick(origin, [0., 0., -1.]);
                if let (None, Some(distance)) = (object, land) {
                    let z = origin[2] - distance;
                    if points.last().is_none_or(|p: &[f32; 3]| (p[2] - z).abs() > 3.) {
                        points.push([xy[0], xy[1], z]);
                    }
                }
                if points.len() == 5 { break; }
            }
            if points.len() == 5 { break; }
        }
        assert_eq!(points.len(), 5, "need five distinct terrain heights in Balmora");
        let mut refs = Vec::new();
        for (i, p) in points.iter().enumerate() {
            let id = if i == 0 { "furn_workbench" } else { "flora_chokeweed_02" };
            let tag = app.win_placeable(id).expect(id);
            let made = app.r3_add_new(id, tag, Some([p[0], p[1], p[2] + 128.])).expect("create audit reference");
            assert_eq!(made.len(), 1);
            refs.extend(made);
        }
        let frame = |app: &mut App, events| {
            let _ = ctx.run(egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 650.))),
                focused: true, events, ..Default::default()
            }, |ctx| { egui::CentralPanel::default().show(ctx, |ui| app.render_window(ui)); });
        };
        frame(&mut app, vec![]);
        while app.r3_pump() {}
        app.r3.sel = app.r3.insts.iter().enumerate()
            .filter(|(_, s)| refs.iter().any(|(owner, num)| s.owner == *owner && s.num == *num))
            .map(|(i, _)| i).collect();
        assert_eq!(app.r3.sel.len(), 5);
        app.r3.build_frame(1.5, (1000., 650.));
        {
            let shared = app.r3.shared.lock().unwrap();
            assert_eq!(shared.frame.lines_depth.len(), 5 * 24);
            assert!(shared.frame.lines_top.is_empty());
        }
        app.r3.kb_active = true;
        frame(&mut app, vec![egui::Event::Key {
            key: egui::Key::F, physical_key: Some(egui::Key::F),
            pressed: true, repeat: false, modifiers: egui::Modifiers::NONE,
        }]);
        frame(&mut app, vec![]);
        while app.r3_pump() {}
        for ((owner, num), p) in refs.iter().zip(&points) {
            let s = app.r3.insts.iter().find(|s| s.owner == *owner && s.num == *num).unwrap();
            let model = &app.r3.models[s.model];
            assert!(model.st == MState::Ready, "{} model did not load", s.id);
            let bottom = xform_point(&s.mat, model.bmin)[2];
            assert_eq!(s.pos[..2], p[..2]);
            assert_eq!(s.rot, [0.; 3]);
            assert!((bottom - p[2]).abs() < 0.02, "{}: bottom {bottom}, terrain {}", s.id, p[2]);
            eprintln!("{} ({:.1},{:.1}) terrain={:.3} model_bottom={bottom:.3} z_after={:.3}", s.id, p[0], p[1], p[2], s.pos[2]);
        }
    }

    fn marker_paste_workflow(with_game_meshes: bool) {
        use egui::{Event, Key, Modifiers, PointerButton, RawInput};
        use serde_json::json;

        let mut app = super::super::audit_tests::app();
        app.st.sep_windows = false;
        app.st.rot_cursor = false;
        if with_game_meshes {
            app.assets = super::super::assets::Assets::new(std::path::PathBuf::from("../../.."));
        }
        let marker = "bs_EditorMarker_box_01_50x3a";
        app.insert_value(*b"ACTI", json!({
            "type": "Activator", "flags": "", "id": marker, "name": "", "script": "",
            "mesh": "MFR\\h\\d_EditorMarker_box.nif"
        })).unwrap();
        app.insert_value(*b"STAT", json!({
            "type": "Static", "flags": "", "id": "terrain_rock_rm_17", "mesh": "f\\Terrain_Rock_RM_17.nif"
        })).unwrap();
        let origin = [-12252.398, 20348.289, 2956.710];
        let reference = |id, num, pos| json!({
            "id": id, "mast_index": 0, "refr_index": num, "temporary": false,
            "translation": pos, "rotation": [0., 0., 0.],
        });
        let (f, _) = app.insert_value(*b"CELL", json!({
            "type": "Cell", "flags": "", "name": "Oblivion, Attribution's Share",
            "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
            "references": [reference(marker, 0x545d, origin),
                reference("terrain_rock_rm_17", 0x545e, [-12252.398, 40348.289, 2956.710])]
        })).unwrap();
        // Reopen the bytes so edits exercise the existing CELL patching path used by an ESP.
        app.files[f] = PluginFile::from_bytes("audit.esp", app.files[f].to_bytes(), Some("windows-1251")).unwrap();
        app.rebuild();
        app.recount_max_ref();
        let (_, record) = app.find_winner(b"CELL", "Oblivion, Attribution's Share").unwrap();
        app.r3_load_cell(f, record);
        app.r3.markers = true;
        while app.r3_pump() {}
        if with_game_meshes {
            for s in &app.r3.insts {
                assert!(app.r3.models[s.model].st == MState::Ready, "{} model did not load", s.id);
            }
        }
        assert!(app.r3.insts.iter().find(|s| s.num == 0x545d).unwrap().marker);
        let source = 0x545d;
        let rock = 0x545e;
        let moved_marker = 0x545f;
        let copy = 0x5460;
        let next_copy = 0x5461;

        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 650.));
        let time = std::cell::Cell::new(0.);
        let frame_at = |app: &mut App, dt: f64, events| {
            time.set(time.get() + dt);
            let _ = ctx.run(RawInput {
                screen_rect: Some(screen), time: Some(time.get()), focused: true, events,
                ..Default::default()
            }, |ctx| {
                app.global_keys(ctx, true);
                // Immediate viewports/passes must not execute a second Undo for the same event.
                app.global_keys(ctx, true);
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| app.render_window(ui));
            });
        };
        let mut frame = |app: &mut App, events: Vec<Event>| frame_at(app, 0.35, events);
        let button = |pos, button, pressed| Event::PointerButton {
            pos, button, pressed, modifiers: Modifiers::NONE,
        };
        let key = |key, shift, command, pressed| Event::Key {
            key, physical_key: Some(key), pressed, repeat: false,
            modifiers: Modifiers { ctrl: command, command, shift, ..Modifiers::NONE }
        };
        let at = |app: &mut App, num| {
            let inst = app.r3.insts.iter().find(|s| s.num == num).unwrap();
            let (center, rad) = app.r3.world_center(inst);
            app.r3.cam.yaw = 0.;
            app.r3.cam.pitch = -0.75;
            app.r3.cam.pos = sub(center, mul(app.r3.cam.fwd(), (rad * 3.8).max(200.)));
            let ivp = inv4(&app.r3.view_proj(screen.width() / screen.height()));
            for offset in [Vec2::ZERO, Vec2::new(0., 20.), Vec2::new(0., -20.), Vec2::new(20., 0.), Vec2::new(-20., 0.)] {
                let p = screen.center() + offset;
                let (o, d) = unproject(&ivp, p.x / screen.width(), p.y / screen.height());
                if app.r3.pick(o, d).0.is_some_and(|(i, _)| app.r3.insts[i].num == num) { return p; }
            }
            panic!("reference {num:x} could not be picked");
        };
        let drag = |app: &mut App, frame: &mut dyn FnMut(&mut App, Vec<Event>), start, kind, delta: Vec2| {
            let end = start + delta;
            frame(app, vec![Event::PointerMoved(start)]);
            frame(app, vec![button(start, kind, true)]);
            frame(app, vec![Event::PointerMoved(end)]);
            frame(app, vec![button(end, kind, false)]);
            frame(app, vec![]);
        };
        let paste = |app: &mut App, frame: &mut dyn FnMut(&mut App, Vec<Event>)| {
            frame(app, vec![key(Key::V, true, true, true), Event::Paste("clipboard".into())]);
            frame(app, vec![key(Key::V, true, true, false)]);
        };
        let state = |app: &App, num: u32| {
            app.files[f].record_json(record).unwrap()["references"].as_array().unwrap().iter()
                .find(|it| it["refr_index"].as_u64() == Some(u64::from(num))).cloned()
        };
        let transform = |it: serde_json::Value| {
            (it["translation"].clone(), it["rotation"].clone(), it["scale"].clone())
        };

        frame(&mut app, vec![]);
        let start = at(&mut app, source);
        frame(&mut app, vec![Event::PointerMoved(start)]);
        frame(&mut app, vec![button(start, PointerButton::Primary, true)]);
        frame(&mut app, vec![button(start, PointerButton::Primary, false)]);
        assert_eq!(app.r3.insts[app.r3.sel_last.unwrap()].num, source);
        // двойной щелчок по одному из выбранных объектов открывает форму и не сбрасывает остальных
        let both: BTreeSet<usize> = app.r3.insts.iter().enumerate().filter(|(_, s)| s.num == source || s.num == rock).map(|(i, _)| i).collect();
        assert!(both.len() >= 2);
        app.r3.sel = both.clone();
        frame_at(&mut app, 2.0, vec![]);
        for step in [true, false, true, false] { frame_at(&mut app, 0.05, vec![button(start, PointerButton::Primary, step)]); }
        assert_eq!(app.r3.sel, both);
        assert!(app.pending.len() + app.dlgs.len() > 0);
        app.pending.clear();
        app.dlgs.clear();
        // а одиночный щелчок по-прежнему оставляет выбранным только его
        frame(&mut app, vec![]);
        frame(&mut app, vec![button(start, PointerButton::Primary, true)]);
        frame(&mut app, vec![button(start, PointerButton::Primary, false)]);
        assert_eq!(app.r3.sel_refs().len(), 1);
        frame(&mut app, vec![Event::Copy]);
        paste(&mut app, &mut frame);
        assert_eq!(app.r3.insts[app.r3.sel_last.unwrap()].num, moved_marker);

        let start = at(&mut app, moved_marker);
        drag(&mut app, &mut frame, start, PointerButton::Primary, Vec2::new(80., 25.));
        let translated = state(&app, moved_marker).unwrap();
        assert_ne!(translated["translation"], state(&app, source).unwrap()["translation"]);
        let start = at(&mut app, moved_marker);
        frame(&mut app, vec![key(Key::X, false, false, true)]);
        drag(&mut app, &mut frame, start, PointerButton::Secondary, Vec2::new(30., 45.));
        frame(&mut app, vec![key(Key::X, false, false, false)]);
        let tilted = state(&app, moved_marker).unwrap();
        assert_eq!(tilted["translation"], translated["translation"]);
        assert_ne!(tilted["rotation"], translated["rotation"]);
        paste(&mut app, &mut frame);
        assert_eq!(transform(state(&app, copy).unwrap()), transform(tilted.clone()));

        let start = at(&mut app, copy);
        drag(&mut app, &mut frame, start, PointerButton::Primary, Vec2::new(-85., 14.));
        let shifted = state(&app, copy).unwrap();
        assert_ne!(shifted["translation"], tilted["translation"]);
        paste(&mut app, &mut frame);
        assert_eq!(transform(state(&app, next_copy).unwrap()), transform(shifted.clone()));

        frame(&mut app, vec![key(Key::Z, false, true, true)]);
        frame(&mut app, vec![key(Key::Z, false, true, true)]);
        frame(&mut app, vec![key(Key::Z, false, true, false)]);
        assert!(state(&app, next_copy).is_none());
        assert_eq!(state(&app, copy).unwrap(), shifted);
        assert_eq!(state(&app, moved_marker).unwrap(), tilted);

        let original_rock = state(&app, rock).unwrap();
        let start = at(&mut app, rock);
        drag(&mut app, &mut frame, start, PointerButton::Primary, Vec2::new(75., -20.));
        assert_ne!(state(&app, rock).unwrap()["translation"], original_rock["translation"]);
        assert_eq!(state(&app, copy).unwrap(), shifted);
        assert_eq!(state(&app, moved_marker).unwrap(), tilted);
        for (num, saved) in [(copy, shifted), (moved_marker, tilted)] {
            let inst = app.r3.insts.iter().find(|s| s.num == num).unwrap();
            for i in 0..3 {
                assert_eq!(inst.pos[i], saved["translation"][i].as_f64().unwrap() as f32);
                assert_eq!(inst.rot[i], saved["rotation"][i].as_f64().unwrap() as f32);
            }
        }
        frame(&mut app, vec![key(Key::Z, false, true, true)]);
        frame(&mut app, vec![key(Key::Z, false, true, false)]);
        assert_eq!(state(&app, rock).unwrap(), original_rock);
    }

    #[test]
    fn moved_marker_pastes_undoes_and_survives_scene_reload() {
        marker_paste_workflow(false);
    }

    #[test]
    #[ignore = "uses the installed editor marker and rock meshes"]
    fn moved_marker_paste_workflow_with_game_meshes() {
        marker_paste_workflow(true);
    }

}
