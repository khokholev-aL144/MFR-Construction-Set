use super::columns::{self, TabDef};
use super::i18n::tl;
use super::editor::{self, Vocab};
use super::lookups::{self, Names};
use super::tools::{self, DiffRec, Hit, Issue};
use super::widgets as w;
use eframe::egui::{self, Color32, Key, Pos2, Rect, RichText, Sense, Stroke, TextEdit, Vec2};
use mfrcs::core::*;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(super) const DEFAULT_SNAP_STEP: f32 = 128.0;
pub(super) const DEFAULT_SNAP_ANGLE: f32 = 45.0;

pub fn app_icon() -> Option<std::sync::Arc<egui::IconData>> {
    static ICON: std::sync::OnceLock<Option<std::sync::Arc<egui::IconData>>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        let img = image::load_from_memory_with_format(include_bytes!("../../MFR.ico"), image::ImageFormat::Ico).ok()?.to_rgba8();
        Some(std::sync::Arc::new(egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }))
    }).clone()
}

/// журнал сбоев рядом с программой: при панике или аварии Windows пишется MFRCS_crash.log
pub fn crash_log(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(exe_dir().join("MFRCS_crash.log")) { let _ = writeln!(f, "[v{VERSION}] {msg}"); }
}
/// шаг последнего важного действия (перезаписывается): если программа упала без паники, видно, на чём
pub fn crumb(step: &str) { let _ = std::fs::write(exe_dir().join("MFRCS_last_step.log"), format!("v{VERSION}: {step}\n")); }

#[cfg(windows)]
unsafe extern "system" fn seh_filter(info: *const u8) -> i32 {
    // EXCEPTION_POINTERS { ExceptionRecord*, ContextRecord* }; EXCEPTION_RECORD { u32 code, u32 flags, ptr record, ptr address }
    let rec = *(info as *const *const u8);
    let code = *(rec as *const u32);
    let addr = *(rec.add(16) as *const usize);
    crash_log(&(if super::i18n::is_ru() { format!("Авария Windows: код {code:#010x} по адресу {addr:#x}{}", if code == 0xC00000FD { " (переполнение стека)" } else { "" }) } else { format!("Windows crash: code {code:#010x} at address {addr:#x}{}", if code == 0xC00000FD { " (переполнение стека)" } else { "" }) }));
    0 // EXCEPTION_CONTINUE_SEARCH: дальше обычное завершение
}
#[cfg(windows)]
extern "system" { fn SetUnhandledExceptionFilter(f: unsafe extern "system" fn(*const u8) -> i32) -> usize; }

pub use mfrcs::core::QUIET_PANIC;

fn install_crash_hooks() {
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let msg = (if super::i18n::is_ru() { format!("Паника: {info}\n{bt}") } else { format!("Panic: {info}\n{bt}") });
        crash_log(&msg);
        if QUIET_PANIC.with(|q| q.get()) { return; }
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("MFR Construction Set").set_description((if super::i18n::is_ru() { format!("Сбой программы. Подробности записаны в MFRCS_crash.log рядом с MFRCS.exe.\n\n{info}") } else { format!("The program crashed. Details are written to MFRCS_crash.log next to MFRCS.exe.\n\n{info}") })).set_buttons(rfd::MessageButtons::Ok).show();
    }));
    #[cfg(windows)]
    unsafe { SetUnhandledExceptionFilter(seh_filter); }
}

pub fn run() {
    install_crash_hooks();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let st = Settings::load();
    // отдельные окна на мониторах с разным масштабом Windows (например, 150% и 100%) давали разный масштаб egui,
    // и egui на каждом кадре заново загружал весь атлас шрифтов для каждого окна: все тормозило.
    // С отдельными окнами программа работает в одном масштабе системы (на втором мониторе Windows сама растягивает окно)
    #[cfg(windows)]
    if st.sep_windows { system_dpi_aware(); }
    let opts = eframe::NativeOptions {
        viewport: { let mut b = egui::ViewportBuilder::default().with_inner_size([st.win_w, st.win_h]).with_min_inner_size([900.0, 500.0]).with_maximized(true).with_title(format!("MFR Construction Set {VERSION}")); if let Some(i) = app_icon() { b = b.with_icon(i); } b },
        depth_buffer: 24,
        stencil_buffer: 8,
        // без вертикальной синхронизации: при окнах на разных мониторах каждое окно ждало кадр своего монитора и все тормозило;
        // частоту кадров ограничивает frame_limit
        vsync: false,
        ..Default::default()
    };
    let _ = eframe::run_native("MFR Construction Set", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, args.clone())))));
}

pub struct Settings { pub(super) data_paths: super::assets::DataPaths, pub fly_key: u8, pub sep_windows: bool, pub dark: bool, pub zoom: f32, pub enc: String, pub quick: Vec<String>, pub tab: usize, pub win_w: f32, pub win_h: f32, pub cell_view: bool, pub obj_win: bool, pub render_win: bool, pub toolbar: bool, pub statusbar: bool, pub sort_ids: bool, pub ru: bool, pub hover_preview: bool, pub order: Vec<String>, pub remember_windows: bool, pub layout: [[f32; 4]; 3], pub nifskope: String, pub game_exe: String, pub openmw_exe: String, pub pin_default: bool, pub center_forms: bool, pub shift_orbit: bool, pub ext_radius: i32, pub snap_step: f32, pub snap_deg: f32, pub snap_axis: u8, pub snap_tilt: bool, pub rot_cursor: bool, pub sel_style: u8, pub limit512: bool, pub move_cells: bool, pub hl_mod: bool, pub clear_flt_tab: bool, pub hide_depr: bool, pub flt_case: bool, pub flt_regex: bool, pub flt_by: u16, pub re_find: bool, pub show_smoke: bool, pub group_rotate: bool, pub tiles: bool, pub tile_scale: usize, pub palette: bool, pub palette_sets: BTreeMap<String, Vec<(String, [u8; 4])>>, pub image_editor: String, pub speeds: [f32; 7], pub group_scale: bool, pub world_rot: bool, pub qs_cell: String, pub qs_cam: String, pub test_pos: String, pub lvl_each: bool, pub autoload: bool }

/// Резерв кладётся рядом с редактором, а если там нельзя писать — рядом с плагином. Возвращает папку резерва.
pub(super) fn backup_plugin(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let near_plugin = path.parent().map(|p| p.join("MFRCS_backup"));
    match backup_plugin_in(path, &exe_dir().join("MFRCS_backup")) {
        Ok(dir) => Ok(dir),
        Err(first) => match near_plugin {
            Some(dir) => backup_plugin_in(path, &dir).map_err(|second| std::io::Error::new(second.kind(), format!("{first}; {second}"))),
            None => Err(first),
        },
    }
}

fn backup_plugin_in(path: &std::path::Path, dir: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos()).unwrap_or(0);
    let name = path.file_name().ok_or(std::io::ErrorKind::InvalidInput)?.to_string_lossy();
    std::fs::create_dir_all(dir)?;
    mfrcs::fileio::backup(path, &dir.join(format!("{stamp}_{name}")))?;
    const BACKUP_KEEP: usize = 20;
    let suffix = name.to_lowercase();
    let mut backups: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|entry| {
        let filename = entry.file_name();
        let (stamp, name) = filename.to_str()?.split_once('_')?;
        (name.to_lowercase() == suffix).then_some((stamp.parse::<u128>().ok()?, entry.path()))
    }).collect();
    backups.sort_unstable();
    for (_, old) in backups.iter().take(backups.len().saturating_sub(BACKUP_KEEP)) {
        let _ = std::fs::remove_file(old);
    }
    Ok(dir.to_path_buf())
}

fn resource_search_title(missing: bool) -> &'static str {
    tl(if missing { "Find Meshes with Missing Textures…" } else { "Find Resource Usage…" })
}

pub fn exe_dir() -> std::path::PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|x| x.to_path_buf())).unwrap_or_else(|| std::path::PathBuf::from("."))
}
/// NifSkope.exe: путь из MFRCS.ini или стандартные места установки
/// Morrowind.exe / openmw.exe: путь из MFRCS.ini или стандартное место рядом с MFRCS.exe
pub fn find_game(custom: &str, openmw: bool) -> Option<std::path::PathBuf> {
    let c = std::path::PathBuf::from(custom.trim());
    if !custom.trim().is_empty() { return if c.is_file() { Some(c) } else { None }; }
    let d = exe_dir();
    let p = if openmw { d.join("OpenMW").join("openmw.exe") } else { d.join("Morrowind.exe") };
    if p.is_file() { Some(p) } else { None }
}

pub fn find_nifskope(custom: &str) -> Option<std::path::PathBuf> {
    let c = std::path::PathBuf::from(custom.trim());
    if !custom.trim().is_empty() && c.is_file() { return Some(c); }
    let mut roots: Vec<std::path::PathBuf> = vec![];
    for v in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "LOCALAPPDATA"] { if let Some(p) = std::env::var_os(v) { roots.push(p.into()); } }
    roots.push(exe_dir());
    for r in roots {
        for sub in ["NifTools\\NifSkope\\NifSkope.exe", "NifSkope\\NifSkope.exe", "Programs\\NifSkope\\NifSkope.exe", "NifSkope.exe", "Tools\\NifSkope\\NifSkope.exe"] {
            let p = r.join(sub);
            if p.is_file() { return Some(p); }
        }
    }
    None
}

#[cfg(test)]
thread_local! {
    /// тесты, которые проверяют сам файл настроек, пишут его в свой файл: параллельные тесты иначе перезаписывают общий MFRCS.ini
    pub(super) static TEST_INI: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

fn ini_path() -> std::path::PathBuf {
    #[cfg(test)]
    if let Some(path) = TEST_INI.with(|p| p.borrow().clone()) { return path; }
    exe_dir().join("MFRCS.ini")
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings { data_paths: Default::default(), fly_key: 9, sep_windows: false, dark: false, zoom: 1.0, enc: "auto".into(), quick: vec![], tab: 0, win_w: 1500.0, win_h: 900.0, cell_view: true, obj_win: true, render_win: true, toolbar: true, statusbar: true, sort_ids: true, ru: false, hover_preview: true, order: vec![], remember_windows: false, layout: super::mainwin::DEF_LAYOUT_PUB, nifskope: String::new(), game_exe: String::new(), openmw_exe: String::new(), pin_default: false, center_forms: false, shift_orbit: false, ext_radius: 1, snap_step: DEFAULT_SNAP_STEP, snap_deg: DEFAULT_SNAP_ANGLE, snap_axis: 0, snap_tilt: true, rot_cursor: true, sel_style: 0, limit512: false, move_cells: false, hl_mod: true, clear_flt_tab: false, hide_depr: false, flt_case: false, flt_regex: false, flt_by: 0x403, re_find: false, show_smoke: false, group_rotate: true, tiles: false, tile_scale: 0, palette: false, palette_sets: BTreeMap::new(), image_editor: String::new(), speeds: [1.; 7], group_scale: false, world_rot: true, qs_cell: String::new(), qs_cam: String::new(), test_pos: String::new(), lvl_each: false, autoload: true };
        if let Ok(t) = std::fs::read_to_string(ini_path()) {
            for l in t.lines() {
                if l.trim_start().starts_with(';') || l.trim_start().starts_with('#') { continue; }
                if let Some((k, v)) = l.split_once('=') {
                    match k.trim() {
                        "data_paths" => s.data_paths = serde_json::from_str(v.trim()).unwrap_or_default(),
                        "dark" => s.dark = v.trim() != "0",
                        "zoom" => s.zoom = v.trim().parse::<f32>().ok().filter(|n| n.is_finite()).unwrap_or(1.0).clamp(0.6, 2.5),
                        "encoding" => s.enc = v.trim().to_string(),
                        "quickstart" => s.quick = v.split('|').map(|x| x.to_string()).filter(|x| !x.is_empty()).collect(),
                        "tab" => s.tab = v.trim().parse().unwrap_or(0),
                        "win_w" => s.win_w = v.trim().parse().unwrap_or(1500.0),
                        "win_h" => s.win_h = v.trim().parse().unwrap_or(900.0),
                        "cell_view" => s.cell_view = v.trim() != "0",
                        "obj_win" => s.obj_win = v.trim() != "0",
                        "render_win" => s.render_win = v.trim() != "0",
                        "toolbar" => s.toolbar = v.trim() != "0",
                        "statusbar" => s.statusbar = v.trim() != "0",
                        "lang" => s.ru = v.trim() == "ru",
                        "hover_preview" => s.hover_preview = v.trim() == "1",
                        "pin_default" => s.pin_default = v.trim() == "1",
                        "center_forms" => s.center_forms = v.trim() == "1",
                        "shift_orbit" => s.shift_orbit = v.trim() == "1",
                        "fly_key" => {
                            if let Ok(key) = v.trim().parse::<u8>() {
                                if super::render::fly_keys().iter().any(|&(number, _)| number == key) { s.fly_key = key; }
                            }
                        }
                        "separate_windows" => s.sep_windows = v.trim() != "0",
                        "autoload" => s.autoload = v.trim() != "0",
                        "ext_radius" => s.ext_radius = v.trim().parse::<i32>().unwrap_or(1).clamp(0, 2),
                        "snap_step" => s.snap_step = v.trim().parse::<f32>().unwrap_or(DEFAULT_SNAP_STEP).clamp(1.0, 8192.0),
                        "snap_deg" => s.snap_deg = v.trim().parse::<f32>().unwrap_or(DEFAULT_SNAP_ANGLE).clamp(1.0, 180.0),
                        "snap_axis" => s.snap_axis = v.trim().parse::<u8>().unwrap_or(0).min(5),
                        "snap_tilt" => s.snap_tilt = v.trim() != "0",
                        "highlight_modified" => s.hl_mod = v.trim() != "0",
                        "clear_filter_on_tab" => s.clear_flt_tab = v.trim() == "1",
                        "hide_deprecated" => s.hide_depr = v.trim() == "1",
                        "filter_case" => s.flt_case = v.trim() == "1",
                        "filter_regex" => s.flt_regex = v.trim() == "1",
                        "filter_by" => s.flt_by = v.trim().parse::<u16>().unwrap_or(0x403) & 0x7FF,
                        "show_smoke" => s.show_smoke = v.trim() == "1",
                        "group_rotation" => s.group_rotate = v.trim() != "0",
                        "object_tiles" => s.tiles = v.trim() == "1",
                        "object_tile_scale" => s.tile_scale = v.trim().parse::<usize>().ok().filter(|&i| i < super::object_panel::TILE_SCALES.len()).unwrap_or(0),
                        "object_palette" => s.palette = v.trim() == "1",
                        "object_palette_sets" => s.palette_sets = serde_json::from_str(v).unwrap_or_default(),
                        "image_editor" => s.image_editor = v.trim().to_owned(),
                        "edit_speeds" => for (slot, item) in s.speeds.iter_mut().zip(v.split(',')) { if let Ok(n) = item.trim().parse::<f32>() { if n.is_finite() { *slot = n.clamp(0.1, 5.); } } },
                        "group_scaling" => s.group_scale = v.trim() == "1",
                        "world_rotation_axis" => s.world_rot = v.trim() != "0",
                        "quickstart_cell" => s.qs_cell = v.trim().to_string(),
                        "quickstart_camera" => s.qs_cam = v.trim().to_string(),
                        "test_position" => s.test_pos = v.trim().to_string(),
                        "find_regex" => s.re_find = v.trim() == "1",
                        "rot_cursor" => s.rot_cursor = v.trim() != "0",
                        "move_cells" => s.move_cells = v.trim() == "1",
                        "count_list_entries" => s.lvl_each = v.trim() == "1",
                        "limit512" => { s.limit512 = v.trim() == "1"; super::hlink::CHECK_LIMIT.store(s.limit512, std::sync::atomic::Ordering::Relaxed); }
                        "sel_style" => s.sel_style = v.trim().parse::<u8>().unwrap_or(0).min(2),
                        "nifskope" => s.nifskope = v.trim().to_string(),
                        "game_exe" => s.game_exe = v.trim().to_string(),
                        "openmw_exe" => s.openmw_exe = v.trim().to_string(),
                        "remember_windows" => s.remember_windows = v.trim() == "1",
                        "layout_obj" | "layout_render" | "layout_cell" => {
                            let p: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                            if p.len() == 4 && p[2] > 0.05 && p[3] > 0.05 {
                                let i = match k.trim() { "layout_obj" => 0, "layout_render" => 1, _ => 2 };
                                s.layout[i] = [p[0], p[1], p[2], p[3]];
                            }
                        }
                        "loadorder" => s.order = v.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(),
                        _ => {}
                    }
                }
            }
        }
        super::i18n::set_ru(s.ru);
        egui::color_picker::set_translator(super::i18n::color_tr);
        s
    }
    pub fn save(&self) { let _ = self.save_result(); }

    pub(super) fn save_result(&self) -> std::io::Result<()> {
        let lay = |i: usize| format!("{:.4},{:.4},{:.4},{:.4}", self.layout[i][0], self.layout[i][1], self.layout[i][2], self.layout[i][3]);
        let t = format!("; MFR Construction Set: настройки. Файл перезаписывается при выходе и при смене настроек, комментарии сохраняются.\n\
; Тема: 0 - светлая, 1 - тёмная\ndark={}\n\
; Масштаб интерфейса (1 = 100%)\nzoom={}\n\
; Кодировка текстов плагина: auto (определить сам), windows-1251, windows-1252 и т.д.\nencoding={}\n\
; Номер выбранной вкладки в Object Window (0 - Activator, дальше по порядку кнопок)\ntab={}\n\
; Размер главного окна в пикселях\nwin_w={}\nwin_h={}\n\
; Показывать окна: Cell View, Object Window, Render Window (1 - да, 0 - нет)\ncell_view={}\nobj_win={}\nrender_win={}\n\
; Показывать панель кнопок и строку состояния (1 - да, 0 - нет)\ntoolbar={}\nstatusbar={}\n\
; Язык интерфейса: en - English, ru - Русский\nlang={}\n\
; Превью модели при наведении курсора на объект (1 - включено, 0 - выключено). В превью клавиши Q и E поворачивают модель\nhover_preview={}\n\
; Порядок плагинов в окне Data Files (через |). Пусто - по дате изменения файла, как в оригинальном CS\nloadorder={}\n\
; Расположение окон Object Window / Render Window / Cell View. 0 - при каждом запуске как по умолчанию, 1 - запоминать, где вы их оставили\nremember_windows={}\n\
; Положение и размер окон (доли рабочего стола: x,y,ширина,высота), пишется само, если remember_windows=1\nlayout_obj={}\nlayout_render={}\nlayout_cell={}\n\
; Окна-формы открываются сразу закреплёнными поверх остальных (1 - да, 0 - нет)\npin_default={}\n\
; Новые формы открываются по центру (1 - да, 0 - каскадом)\ncenter_forms={}\n\
; Центрировать камеру при вращении с Shift (1 - да, 0 - нет)\nshift_orbit={}\n\
; Сколько ячеек загружать вокруг выбранной внешней ячейки в Render Window: 0 - только её, 1 - 8 соседних, 2 - по две ячейки с каждой стороны\next_radius={}\n\
; Шаг кнопки «Привязка к сетке» (единиц) и кнопки «Привязка к углу» (градусов) в Render Window\nsnap_step={}\nsnap_deg={}\n\
; Alt + перетаскивание: какая локальная ось объекта встает «от поверхности» (0 - +Z, объект стоит «на ногах»; 1 - +Y; 2 - +X; 3 - -Z; 4 - -Y; 5 - -X) и наклонять ли объект по поверхности (1 - да, 0 - только опускать на неё)\nsnap_axis={}\nsnap_tilt={}\n\
; Поворот ПКМ: 1 - в ту сторону, куда смещается курсор вокруг объекта (как в TES CS), 0 - влево/вправо по направлению движения мыши\nrot_cursor={}\n\
; Выделение в окне рендера: 0 - по умолчанию (синий контур у статиков, рамка-габарит у существ и NPC), 1 - синий контур у всех объектов, 2 - рамка-габарит с цветными рёбрами у всех\nsel_style={}\n\
; Путь к NifSkope.exe для кнопки «Открыть в NifSkope» (пусто - искать в Program Files)\nnifskope={}\n\
; Путь к Morrowind.exe для кнопки запуска игры (пусто - искать рядом с MFRCS.exe)\ngame_exe={}\n\
; Путь к openmw.exe (пусто - искать в папке OpenMW рядом с MFRCS.exe)\nopenmw_exe={}\n\
; Расстановка гиперссылок: не ставить ссылки, если реплика станет длиннее 512 символов (лимит редактора TES CS; в играх обоих движков длинный текст показывается, 1 - проверять, 0 - нет)\nlimit512={}\n\
; Перенос объекта между ячейками (Cell View, ПКМ по объекту). По умолчанию выключен: сейвы запоминают объект в старой ячейке, и после загрузки он оказывается в двух местах. 1 - включить\nmove_cells={}\n\
; Плагины, которые загружаются при запуске (через |), первым идёт активный\nquickstart={}\n\
; Object Window и Dialogue: подсветка записей активного плагина (зелёный - изменяет запись мастера, синий - новая запись; нетронутые записи мастеров без цвета). 1 - да, 0 - нет\nhighlight_modified={}\n\
; Object Window: очищать фильтр при смене вкладки, скрывать записи со словом deprecated в ID или имени (1 - да, 0 - нет)\nclear_filter_on_tab={}\nhide_deprecated={}\n\
; Фильтр Object Window: учитывать регистр, регулярные выражения (1 - да, 0 - нет) и по каким полям искать (битовая маска: 1 ID, 2 Name, 4 Script ID, 8 Enchantment ID, 16 Icon, 32 Model, 64 Book Text, 128 Faction, 256 Effect, 512 Training Skills, 1024 все колонки таблицы)\nfilter_case={}\nfilter_regex={}\nfilter_by={}\n\
; Text Finder: поиск и замена регулярными выражениями (1 - да, 0 - нет)\nfind_regex={}\n\
; Render Window: показывать дым, туман и другие частицы моделей (огонь и искры показываются всегда). 1 - да, 0 - нет (виден только каркас объекта)\nshow_smoke={}\n\
; Render Window, меню (клавиша Q): масштаб группы выбранных объектов вместе с их положением (1 - да), поворот вокруг мировой оси (1) или локальной оси объекта (0)\ngroup_scaling={}\nworld_rotation_axis={}\n\
; Render Window, «Save State to QuickStart»: ячейка (I|имя или E|x,y) и камера (x,y,z,yaw,pitch), открываются при запуске вместе с плагинами\nquickstart_cell={}\nquickstart_camera={}\n\
; Render Window: положение для проверки в игре (тип|ячейка|x,y,z|поворот Z), задаётся пунктами меню «Use ... position for testing»\ntest_position={}\n\
; Object Window, Count: 0 - список уровней считается один раз, сколько бы раз в нём ни стоял объект (по умолчанию), 1 - каждая запись в списке отдельно\ncount_list_entries={}\n\
; При запуске открывать файлы, с которыми работали в прошлый раз (quickstart): 1 - да (по умолчанию), 0 - нет, программа стартует пустой\nautoload={}\n\
; Object Window, Render Window, Cell View и формы - отдельные окна Windows, их можно унести на другой монитор (1 - да; 0 - все внутри главного окна, по умолчанию)\nseparate_windows={}\n", self.dark as u8, self.zoom, self.enc, self.tab, self.win_w, self.win_h, self.cell_view as u8, self.obj_win as u8, self.render_win as u8, self.toolbar as u8, self.statusbar as u8, if self.ru { "ru" } else { "en" }, self.hover_preview as u8, self.order.join("|"), self.remember_windows as u8, lay(0), lay(1), lay(2), self.pin_default as u8, self.center_forms as u8, self.shift_orbit as u8, self.ext_radius, self.snap_step, self.snap_deg, self.snap_axis, self.snap_tilt as u8, self.rot_cursor as u8, self.sel_style, self.nifskope, self.game_exe, self.openmw_exe, self.limit512 as u8, self.move_cells as u8, self.quick.join("|"), self.hl_mod as u8, self.clear_flt_tab as u8, self.hide_depr as u8, self.flt_case as u8, self.flt_regex as u8, self.flt_by, self.re_find as u8, self.show_smoke as u8, self.group_scale as u8, self.world_rot as u8, self.qs_cell, self.qs_cam, self.test_pos, self.lvl_each as u8, self.autoload as u8, self.sep_windows as u8);
        let palette_sets = serde_json::to_string(&self.palette_sets).expect("palette sets serialize as JSON");
        let t = format!("{t}object_palette_sets={palette_sets}\nimage_editor={}\n", self.image_editor);
        let t = format!("{t}group_rotation={}\nobject_tiles={}\nobject_tile_scale={}\nobject_palette={}\nedit_speeds={}\n", self.group_rotate as u8, self.tiles as u8, self.tile_scale, self.palette as u8, self.speeds.map(|v| v.to_string()).join(","));
        let paths = serde_json::to_string(&self.data_paths).expect("data paths serialize as JSON");
        let t = format!("{t}fly_key={}\ndata_paths={paths}\n", self.fly_key);
        mfrcs::fileio::atomic_write(&ini_path(), t.as_bytes(), None)
    }
}

/// диалог записи объекта (как в CS)
pub struct RecEd { pub file: usize, pub rec: usize, pub tag: [u8; 4], pub value: Value, pub orig: Value, pub is_new: bool, pub err: String, pub sub: usize, pub rd: Option<Box<super::refform::RefEd>> }

/// признак в RecEd.sub: запись пришла из окна-списка, а не из формы
pub const RENAME_LIST: usize = usize::MAX;

pub enum Kind {
    IdRename(Box<super::idrename::RenameWin>),
    InfoSwap(Box<super::infoswap::InfoSwap>),
    Rec(RecEd),
    CellI, CellE,
    Dialogue,
    Search,
    MeshFinder(super::meshfinder::MeshFinder),
    Land,
    Checks(bool),
    WorldCheck(Box<super::worldcheck::WorldCheck>),
    Compare,
    Sel(super::lists::SelWin),
    Globals(super::lists::GlobWin),
    Gmst(super::lists::GmstWin),
    Starts(super::lists::StartWin),
    Script(super::lists::ScriptWin),
    Prefs,
    DataPaths(super::datapaths::PathsDialog),
    DialogueComparison(super::dlgcmp::DialogueComparison),
    GoTo(String),
    Find(String),
    Info(Vec<String>),
    IconPreview(String),
    Ownership(Box<super::ownership::Ownership>),
    Transfer(Box<super::transfer::Transfer>),
    ActorPreview(Box<super::actor_preview::ActorPreview>),
    Msg(super::msgwin::MsgWin),
    Clean(tools::CleanWin),
    Use(super::usereport::UseRep),
    Sr(super::srwin::SrWin),
    SrPrev(super::srwin::SrPrev),
    PgDlg(super::pgedit::PgDlg),
    HlRep(super::hlink::HlRep),
    AiData(Box<super::aidata::AiEd>),
    Layers,
    Mj(super::convwin::MjWin),
    Merge(super::convwin::MgWin),
    RefNums(super::convwin::RnWin),
    EsmEsp(super::convwin::EpWin),
    RefSync(super::convwin::RsWin),
    ResourceLayout(Box<super::reslayout::LayoutWin>),
    ResourceCleanup(Box<super::rescleanup::CleanupWin>),
    PackZip(Box<super::packzip::PackWin>),
    UnusedRecords(Box<super::unusedrecs::UnusedWin>),
    InteriorGen(Box<super::intgen::GenWin>),
    DeletedRefs(Box<super::delrefs::DelWin>),
    ResourceDuplicates(Box<super::resdupes::DuplicateWin>),
    NifPaths(Box<super::nifpaths::NifPathsWin>),
    ResourceSearch(Box<super::resource_search::SearchWin>),
    UserGuide(usize),
}

impl Kind {
    fn has_pin(&self) -> bool {
        matches!(self, Kind::Rec(_) | Kind::Sel(_) | Kind::Globals(_) | Kind::Gmst(_) | Kind::Starts(_) | Kind::Script(_) | Kind::CellI | Kind::CellE | Kind::Dialogue | Kind::Land | Kind::Layers | Kind::Ownership(_) | Kind::ActorPreview(_))
    }
}

#[derive(Clone, PartialEq)]
pub enum Hov { Rec(usize, usize), Id(String) }

/// вид записи для колонки Type и значка в списках содержимого
#[derive(Clone, Copy)]
pub struct ItemKind { pub title: &'static str, pub tag: [u8; 4] }

/// предел номеров объектов плагина (22 бита, как в MWSE и CSSE)
pub const REF_LIMIT: u64 = 0x3FFFFF;

fn form_start_pos(center: bool, area: egui::Rect, size: [f32; 2], uid: u64) -> egui::Pos2 {
    if center {
        let size = egui::vec2(size[0], size[1] + 30.0).min(area.size());
        area.center() - size * 0.5
    } else {
        let offset = 40.0 * (uid % 8) as f32;
        egui::pos2(120.0 + offset, 80.0 + offset)
    }
}

pub struct Dlg { pub max: Option<egui::Rect>, pub uid: u64, pub title: String, pub open: bool, pub size: [f32; 2], pub kind: Kind, pub pinned: bool, pub pin_sent: bool, pub pos: Option<egui::Pos2>, pub emb_size: Option<egui::Vec2> }


pub struct CellEdit { pub file: usize, pub rec: usize, pub value: Value, pub dirty: bool, pub filter: String }

/// что за объект в правом списке Cell View: настоящий (владелец, номер) или стрелка DoorMarker с положением
#[derive(Clone, Debug)]
pub enum CvKey { Ref(String, u32), Marker([f32; 3]) }
#[derive(Clone, Debug)]
pub struct CvObj { pub id: String, pub ty: String, pub own: String, pub key: CvKey, pub hl: u8,
    /// объект мастера, удалённый активным плагином (виден при «Показывать удалённые объекты мастеров»)
    pub deleted: bool }

pub struct Undo { pub grp: u32, pub file: usize, pub rec: usize, pub snap: RecSnap }

pub struct RowData { pub fi: usize, pub ri: usize, pub cells: Vec<String>, pub hay: String, pub modified: bool, pub deleted: bool, pub fo: [String; 10], pub fl: [String; 10], pub light_off: Option<bool>, pub model_type: String }

/// поля, по которым можно фильтровать Object Window (порядок = биты flt_by); 10-й бит (1024) - все колонки таблицы
/// различные виды предметов списка уровней через ';' (вложенные списки раскрываются; неизвестный ID — "?")
fn leveled_kinds(entries: &[String], items: &HashMap<String, String>, lists: &HashMap<String, Vec<String>>) -> String {
    fn walk(entries: &[String], items: &HashMap<String, String>, lists: &HashMap<String, Vec<String>>, seen: &mut Vec<String>, out: &mut Vec<String>) {
        for id in entries {
            if let Some(kind) = items.get(id) {
                if !out.contains(kind) { out.push(kind.clone()); }
            } else if let Some(sub) = lists.get(id) {
                if seen.contains(id) || seen.len() > 32 { continue; }
                seen.push(id.clone());
                walk(sub, items, lists, seen, out);
                seen.pop();
            } else if !out.iter().any(|k| k == "?") {
                out.push("?".into());
            }
        }
    }
    let mut out = vec![];
    walk(entries, items, lists, &mut vec![], &mut out);
    out.join(";")
}

#[test]
fn leveled_kinds_open_nested_lists_and_mark_unknown_items() {
    let items: HashMap<String, String> = [("sword", "weapon|longblade"), ("axe", "weapon|axe"), ("ring", "jewelry|ring")]
        .into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let lists: HashMap<String, Vec<String>> = [("inner".to_string(), v(&["axe", "sword"])), ("loop".to_string(), v(&["loop", "ring"]))].into_iter().collect();
    assert_eq!(leveled_kinds(&v(&["sword", "sword"]), &items, &lists), "weapon|longblade");
    assert_eq!(leveled_kinds(&v(&["sword", "inner"]), &items, &lists), "weapon|longblade;weapon|axe");
    assert_eq!(leveled_kinds(&v(&["loop"]), &items, &lists), "jewelry|ring");
    assert_eq!(leveled_kinds(&v(&["ghost"]), &items, &lists), "?");
}

pub const FLT_FIELDS: [&str; 10] = ["ID", "Name", "Script ID", "Enchantment ID", "Icon Path", "Model Path", "Book Text", "Faction", "Effect", "Training Skills"];

fn row_fields(rec: &Rec, v: &Value, names: &Names) -> [String; 10] {
    let mut f: [String; 10] = Default::default();
    f[0] = rec.id.clone();
    f[1] = w::gs(v, "/name");
    f[2] = w::gs(v, "/script");
    f[3] = w::gs(v, "/enchanting");
    f[4] = w::gs(v, "/icon");
    f[5] = w::gs(v, "/mesh");
    if &rec.tag == b"BOOK" { f[6] = w::gs(v, "/text"); }
    f[7] = w::gs(v, "/faction");
    let mut ef: Vec<String> = vec![];
    let mut add = |e: &str| { if !e.is_empty() && e != "None" { ef.push(e.to_string()); let n = names.effect(e); if n != e { ef.push(n); } } };
    if let Some(a) = v.get("effects").and_then(|x| x.as_array()) { for e in a { add(e.get("magic_effect").and_then(|x| x.as_str()).unwrap_or("")); } }
    if let Some(a) = v.pointer("/data/effects").and_then(|x| x.as_array()) { for e in a { add(e.as_str().unwrap_or("")); } }
    f[8] = ef.join("\n");
    f
}


pub struct App {
    pub icons: super::icons::Icons,
    pub win_rects: [Option<[f32; 4]>; 3],
    pub at_list: Vec<(usize, usize)>,
    pub new_plugin: bool,
    pub layout_gen: u32,
    pub assets: super::assets::Assets,
    pub hover: Option<Hov>,
    pub kb_prev: Option<Hov>,
    /// перетаскиваемая из Object Window запись (ID, тип) и поступившие в формы сбросы (форма, путь списка, вид списка, ID)
    pub dnd: Option<(String, [u8; 4])>,
    /// остальные объекты, которые тащат вместе с dnd (выделено несколько строк в Object Window)
    pub tiles: super::object_panel::Tiles,
    pub palette_items: Vec<(String, [u8; 4])>,
    pub palette_target: Option<(egui::Rect, Option<egui::LayerId>)>,
    pub dnd_more: Vec<(String, [u8; 4])>,
    /// бросок в окно рендера из другого окна Windows: место в окне рендера и записи
    pub r3_drop: Option<(egui::Pos2, (String, [u8; 4]), Vec<(String, [u8; 4])>)>,
    /// окно рендера на экране и начало его окна Windows
    pub render_scr: Option<(egui::Rect, egui::Vec2)>,
    /// выделение нескольких строк в Object Window (Ctrl / Shift + щелчок): вкладка и записи
    pub msel: ([u8; 4], HashSet<(usize, usize)>),
    pub obj_range_anchor: Option<(usize, usize)>,
    pub obj_bulk: bool,
    pub drops: Vec<(u64, String, u8, String)>,
    pub hp_key: Option<Hov>,
    pub hp_since: std::time::Instant,
    pub hp_mesh: Option<Option<String>>,
    pub hp_yaw: i32,
    pub hp_tex: HashMap<String, Result<egui::TextureHandle, String>>,
    pub r3: super::render::R3,
    pub mgef_cost: HashMap<String, f64>,
    pub st: Settings,
    pub files: Vec<PluginFile>,
    pub active: Option<usize>,
    pub win: HashMap<(String, String), (usize, usize)>,
    /// ключи записей, которые есть больше чем в одном файле (запись активного плагина переопределяет мастер)
    pub override_base: HashMap<(usize, usize), (usize, usize)>,
    pub dup_keys: std::collections::HashSet<(String, String)>,
    pub flt_re: Option<(String, bool, Option<regex::Regex>)>,
    pub by_type: BTreeMap<[u8; 4], Vec<(usize, usize)>>,
    pub tabs: Vec<TabDef>,
    pub cur_tab: usize,
    pub(super) sr_options: [bool; 5],
    /// ID прошлой замены: окно открывается с ними снова
    pub(super) sr_last: Option<(String, String)>,
    /// Search & Replace: подключать к активному плагину мастера найденных объектов, которых в нём нет
    pub(super) sr_add_masters: bool,
    pub(super) resource_epoch: u64,
    pub sort: HashMap<[u8; 4], (usize, bool)>,
    pub rows: HashMap<[u8; 4], Vec<RowData>>,
    pub names: Names,
    pub counts: HashMap<String, u32>,
    /// часть Count от объектов в ячейках (её долго считать); к ней добавляются записи в списках уровней
    pub cell_counts: HashMap<String, u32>,
    pub ranks: HashMap<String, Vec<String>>,
    pub idcache: HashMap<String, Rc<Vec<String>>>,
    pub typecache: Option<Rc<HashMap<String, ItemKind>>>,
    pub ac: super::actor::ActorCache,
    pub own_tick: u32,
    pub menu_open: bool,
    pub mpath: Vec<usize>,
    /// подсказка кнопки панели в режиме отдельных окон: текст и с какого времени (окна-панели её не закрывают)
    pub tip_since: Option<(String, f64)>,
    pub manchor: Vec<egui::Pos2>,
    pub mrects: Vec<egui::Rect>,
    pub msize: HashMap<Vec<usize>, egui::Vec2>,
    pub mbar: egui::Rect,
    pub mkeys: [bool; 2],
    pub menu_holes: Vec<[i32; 4]>,
    pub bodycache: HashMap<(String, String, bool), Rc<Vec<String>>>,
    pub sel: Option<(usize, usize)>,
    pub filter: String,
    pub only_mod: bool,
    pub dlgs: Vec<Dlg>,
    pub pending: Vec<Dlg>,
    pub next_uid: u64,
    pub undo: Vec<Undo>,
    pub undo_group: u32,
    /// длина истории при последней проверке бюджета: правки идут и мимо push_undo
    pub undo_trimmed: usize,
    pub undo_next: u32,
    pub redo: Vec<Undo>,
    pub vocab: Vocab,
    pub vocab_done: std::collections::HashSet<String>,
    pub status: String,
    pub log: Vec<String>,
    pub data: Option<super::datawin::DataWin>,
    pub data_active: Option<usize>,
    pub cell: Option<CellEdit>,
    pub cell_e: Option<CellEdit>,
    pub cell_filter: String,
    pub cv_filter: String,
    pub cv_sel: Option<(usize, usize)>,
    pub cv_objs: Vec<CvObj>,
    pub cv_osel: Option<usize>,
    /// прокрутить списки Cell View к выбранной ячейке и объекту (после перехода из Use Report, свойств объекта и т. п.)
    pub cv_goto: bool,
    /// команда буфера для окна рендера из меню Edit: x вырезать, c копировать, v вставить, p вставить на место
    pub clip_req: Option<char>,
    /// какой список Cell View получает стрелки вверх/вниз: 0 левый, 1 правый
    pub cv_focus: u8,
    pub dup_warn: String,
    /// меню ПКМ «Add item» в окне рендера и точка нажатия ПКМ
    pub add_menu: Option<super::render::AddMenu>,
    pub rpress: Option<egui::Pos2>,
    pub cv_sort: Option<(usize, bool)>,
    pub cv_osort: Option<(usize, bool)>,
    pub cv_for: Option<(usize, usize)>,
    pub topic: Option<(usize, usize)>,
    pub topic_infos: Vec<(usize, usize)>,
    pub info_sel: Option<usize>,
    pub search_text: String,
    pub search_case: bool,
    pub search_active_only: bool,
    pub hits: Vec<Hit>,
    pub repl_text: String,
    pub cmp_file: Option<PluginFile>,
    pub cmp_rows: Vec<DiffRec>,
    pub cmp_sel: Option<usize>,
    pub cmp_lines: Vec<String>,
    pub max_ref: u64,
    /// наибольший номер объекта в файле на момент загрузки или сохранения: ниже него Undo номер не опускает (номера могли попасть в сейвы)
    pub max_ref_floor: u64,
    pub new_refs: u32,
    pub show_merge: bool,
    pub mj_show: bool,
    pub repl_job: Option<super::srwin::ReplJob>,
    pub hl_job: Option<super::hlink::HlJob>,
    pub defer_rebuild: bool,
    pub rebuild_pending: bool,
    pub rp: Option<super::regpaint::RegPaint>,
    pub mj_title: String,
    pub merge_in: Vec<String>,
    pub merge_out: String,
    pub merge_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub confirm_delete: Option<(usize, usize)>,
    pub move_req: Option<super::moveref::MoveReq>,
    pub show_about: bool,
    pub want_open: Option<([u8; 4], String)>,
    pub ai_apply: Vec<(u64, Value)>,
    pub show_launch: bool,
    pub show_hist: bool,
    pub launch_msg: String,
    pub quit_dialog: bool,
    pub move_warn: bool,
    pub cv_touched: std::collections::HashSet<(String, u32)>,
    /// смена ID подтверждена в окне: выполняется после кадра
    pub rename_go: Option<bool>,
    pub load_ask: Option<(Vec<String>, Option<String>)>,
    pub find: Option<super::findobj::FindSt>,
    pub allow_close: bool,
    pub names_dirty: bool,
    pub gen: u64,
    pub last_title: String,
    pub cv_rows: Vec<super::mainwin::CvRow>,
    pub cv_gen: u64,
    pub cv_refcache: HashMap<(usize, usize, usize), u32>,
    pub cv_split: f32,
    pub cv_only_mod: bool,
    pub dl: super::dialogue::DlState,
    /// состояния окон Dialogue (по uid окна); то окно, что сейчас рисуется, лежит в полях dl/topic/topic_infos/info_sel
    pub dl_views: HashMap<u64, super::dialogue::DlView>,
    pub dl_uid: u64,
    /// отложенные запросы к окнам (выполняются после отрисовки окон, когда список окон снова на месте): открыть скрипт, поднять окно
    pub script_req: Option<String>,
    pub raise_req: Vec<u64>,
    pub(super) sound_req: Option<(usize, usize)>,
    check_job: Option<super::pluginchecks::CheckJob>,
}

pub fn data_dir_pub() -> std::path::PathBuf { data_dir() }
fn data_dir() -> std::path::PathBuf {
    exe_dir().join("Data Files")
}



impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Vec<String>) -> App {
        let st = Settings::load();
        let mut app = App {
            st, files: vec![], active: None, win: HashMap::new(), override_base: HashMap::new(), dup_keys: Default::default(), flt_re: None, by_type: BTreeMap::new(), tabs: columns::tabs(), cur_tab: 0, sr_last: None, sr_options: [true, false, false, false, false], sr_add_masters: true, resource_epoch: 0, sort: HashMap::new(), rows: HashMap::new(),
            icons: Default::default(), win_rects: [None; 3], at_list: vec![], new_plugin: false, layout_gen: 0, assets: super::assets::Assets::new(exe_dir()), hover: None, kb_prev: None, dnd: None, tiles: Default::default(), palette_items: vec![], palette_target: None, dnd_more: vec![], r3_drop: None, render_scr: None, msel: ([0; 4], HashSet::new()), obj_range_anchor: None, obj_bulk: false, drops: vec![], hp_key: None, hp_since: std::time::Instant::now(), hp_mesh: None, hp_yaw: 0, hp_tex: HashMap::new(), r3: Default::default(), names: Names::default(), mgef_cost: HashMap::new(), counts: HashMap::new(), cell_counts: HashMap::new(), ranks: HashMap::new(), idcache: HashMap::new(), typecache: None, ac: Default::default(), own_tick: 0, menu_open: false, mpath: vec![], tip_since: None, manchor: vec![], mrects: vec![], msize: HashMap::new(), mbar: egui::Rect::NOTHING, mkeys: [false; 2], menu_holes: vec![], bodycache: HashMap::new(), sel: None, filter: String::new(), only_mod: false,
            dlgs: vec![], pending: vec![], next_uid: 1, undo: vec![], undo_group: 0, undo_trimmed: 0, undo_next: 1, redo: vec![], vocab: HashMap::new(), vocab_done: Default::default(), status: (if super::i18n::is_ru() { "Готово. File → Data Files…" } else { "Ready. File → Data Files…" }).into(), log: vec![],
            data: None, data_active: None, cell: None, cell_e: None, cell_filter: String::new(), cv_filter: String::new(), cv_sel: None, cv_objs: vec![], cv_osel: None, cv_goto: false, clip_req: None, cv_focus: 0, dup_warn: String::new(), add_menu: None, rpress: None, cv_sort: None, cv_osort: None, cv_for: None, topic: None, topic_infos: vec![], info_sel: None,
            search_text: String::new(), search_case: false, search_active_only: false, hits: vec![], repl_text: String::new(),
            cmp_file: None, cmp_rows: vec![], cmp_sel: None, cmp_lines: vec![], max_ref: 0, max_ref_floor: 0, new_refs: 0, show_merge: false, mj_show: false, repl_job: None, hl_job: None, defer_rebuild: false, rebuild_pending: false, rp: None, mj_title: String::new(), merge_in: vec![], merge_out: String::new(),
            merge_busy: Default::default(), confirm_delete: None, move_req: None, find: None, load_ask: None, move_warn: false, cv_touched: Default::default(), rename_go: None, show_about: false, want_open: None, ai_apply: vec![], show_launch: false, show_hist: false, launch_msg: String::new(), quit_dialog: false, allow_close: false, names_dirty: true, gen: 0, last_title: String::new(), cv_rows: vec![], cv_gen: 0, cv_refcache: HashMap::new(), cv_split: 0.5, cv_only_mod: false, dl: Default::default(), dl_views: HashMap::new(), dl_uid: 0, script_req: None, raise_req: vec![], sound_req: None, check_job: None,
        };
        app.cur_tab = app.st.tab.min(app.tabs.len() - 1);
        // The native integration must use this zoom when constructing its first RawInput.
        cc.egui_ctx.options_mut(|options| options.zoom_factor = app.st.zoom);
        app.apply_style(&cc.egui_ctx);
        let mut paths: Vec<String> = args.iter().filter(|a| !a.starts_with("--")).cloned().collect();
        let mut active: Option<String> = args.iter().position(|a| a == "--active").and_then(|i| args.get(i + 1).cloned());
        app.assets.paths = app.st.data_paths.clone();
        if paths.is_empty() && !app.st.quick.is_empty() && app.st.autoload {
            paths = app.st.quick.clone();
            // первым в списке идет активный файл; «-» значит, что активного не было (загружались только мастера)
            active = paths.first().cloned().filter(|p| p != "-");
            paths = paths[1..].to_vec();
        }
        // мастер (esm) никогда не бывает активным файлом: старые ini писали первым мастер, когда активного не было
        if active.as_deref().is_some_and(|p| p.to_lowercase().ends_with(".esm")) { if let Some(a) = active.take() { paths.insert(0, a); } }
        if let Some(a) = &active { paths.retain(|p| p != a); }
        if !paths.is_empty() || active.is_some() { app.load_files(paths, active); app.apply_quickstart(); }
        app
    }

    pub fn apply_style(&self, ctx: &egui::Context) {
        load_fonts(ctx);
        ctx.set_theme(if self.st.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(6.0, 3.0);
        style.spacing.button_padding = egui::vec2(6.0, 2.0);
        style.spacing.interact_size.y = 20.0;
        style.always_scroll_the_only_direction = false;
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.spacing.scroll.bar_width = 14.0;
        // ползунок тёмный (иначе он белый на белом из-за белых ячеек флажков)
        style.spacing.scroll.foreground_color = true;
        // мягкий серый ползунок: тёмный цвет с прозрачностью, чтобы не бил по глазам
        // «плавающий» режим egui нужен, чтобы работала прозрачность ползунка; ширина и место под полосу остаются постоянными
        style.spacing.scroll.floating = true;
        style.spacing.scroll.floating_width = 14.0;
        style.spacing.scroll.floating_allocated_width = 14.0;
        style.spacing.scroll.dormant_background_opacity = 1.0;
        style.spacing.scroll.active_background_opacity = 1.0;
        style.spacing.scroll.interact_background_opacity = 1.0;
        style.spacing.scroll.dormant_handle_opacity = 0.45;
        style.spacing.scroll.active_handle_opacity = 0.55;
        style.spacing.scroll.interact_handle_opacity = 0.7;
        style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));
        style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(13.5));
        style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
        style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(14.0));
        style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(13.0));
        if !self.st.dark {
            style.visuals.panel_fill = Color32::from_rgb(240, 240, 240);
            style.visuals.window_fill = Color32::from_rgb(240, 240, 240);
            style.visuals.extreme_bg_color = Color32::WHITE;
            style.visuals.faint_bg_color = Color32::from_rgb(246, 246, 246);
            style.visuals.selection.bg_fill = Color32::from_rgb(51, 153, 255);
            style.visuals.selection.stroke.color = Color32::WHITE;
            // ячейки флажков и переключателей белые, как в оригинале
            for w in [&mut style.visuals.widgets.inactive, &mut style.visuals.widgets.hovered, &mut style.visuals.widgets.active] { w.bg_fill = Color32::WHITE; }
        }
        {
            let sc = if self.st.dark { Color32::from_gray(115) } else { Color32::from_gray(150) };
            style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, sc);
            style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, if self.st.dark { Color32::from_gray(170) } else { Color32::from_gray(90) });
            style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, if self.st.dark { Color32::from_gray(200) } else { Color32::from_gray(60) });
        }
        // углы квадратные, как в оригинальных окнах Windows
        for w in [&mut style.visuals.widgets.noninteractive, &mut style.visuals.widgets.inactive, &mut style.visuals.widgets.hovered, &mut style.visuals.widgets.active, &mut style.visuals.widgets.open] { w.corner_radius = egui::CornerRadius::ZERO; }
        if !self.st.dark { style.visuals.widgets.inactive.weak_bg_fill = Color32::from_gray(225); style.visuals.widgets.hovered.weak_bg_fill = Color32::from_gray(232); style.visuals.widgets.active.weak_bg_fill = Color32::from_gray(210); }
        ctx.set_style(style);
    }
    pub fn log(&mut self, s: impl Into<String>) { let s = s.into(); self.status = s.clone(); self.log.push(s); if self.log.len() > 5000 { self.log.drain(..1000); } }

    // ---------- загрузка / сохранение ----------
    /// есть ли в активном плагине что-то несохранённое, включая правку реплики, которая ещё не перенесена в плагин
    pub fn has_unsaved(&self) -> bool {
        self.active.map_or(false, |a| self.files[a].modified_count() > 0) || self.dl.work.as_ref().map_or(false, |w| w.dirty) || self.dl_views.values().any(|v| v.dl.work.as_ref().map_or(false, |w| w.dirty))
            // ещё не записанные в плагин правки ландшафта и путевой сетки (Save записывает их сам)
            || !self.r3.land_dirty.is_empty() || !self.r3.pg_dirty.is_empty()
    }

    /// загрузка другого набора плагинов: при несохранённых правках сначала спрашиваем
    pub fn request_load(&mut self, mut paths: Vec<String>, mut active: Option<String>) {
        // мастер-файл не бывает активным: он загружается только для просмотра, править его можно после перевода в ESP
        if active.as_ref().is_some_and(|a| a.to_lowercase().ends_with(".esm")) {
            paths.push(active.take().unwrap_or_default());
            self.status = tl("A master file cannot be the active file. Convert it to ESP: File > ESP / ESM Converter.").into();
        }
        if self.has_unsaved() { self.load_ask = Some((paths, active)); } else { self.load_files(paths, active); }
    }

    pub fn load_ask_ui(&mut self, ctx: &egui::Context) {
        let Some((paths, active)) = self.load_ask.take() else { return };
        let ru = super::i18n::is_ru();
        let mut keep = true;
        let mut go = false;
        let title = if ru { "Несохранённые правки" } else { "Unsaved changes" };
        let sep = self.st.sep_windows;
        top_win(ctx, sep, "load_ask", title, egui::Window::new(title).id(egui::Id::new("load_ask")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]), 560.0, None, None, |ui| {
            ui.label(if ru { "В активном файле есть несохранённые правки. Перед загрузкой других плагинов сохранить их?" } else { "The active file has unsaved changes. Save them before loading other plugins?" });
            ui.horizontal(|ui| {
                if w::mbtn(ui, if ru { "Сохранить и загрузить" } else { "Save and load" }).clicked() { go = self.do_save(None); keep = !go; }
                if w::mbtn(ui, if ru { "Загрузить без сохранения" } else { "Load without saving" }).clicked() { go = true; keep = false; }
                if w::mbtn(ui, if ru { "Отмена" } else { "Cancel" }).clicked() { keep = false; }
            });
        });
        if go { self.dl_each(|a| a.dl.work = None); self.load_files(paths, active); } else if keep { self.load_ask = Some((paths, active)); }
    }

    pub fn load_files(&mut self, paths: Vec<String>, active: Option<String>) {
        let t = std::time::Instant::now();
        let enc = if self.st.enc == "auto" { None } else { Some(self.st.enc.clone()) };
        let mut files = vec![];
        let mut all: Vec<String> = paths;
        if let Some(a) = &active { all.push(a.clone()); }
        if all.is_empty() { return; }
        for p in &all {
            match PluginFile::open(p, enc.as_deref()) {
                Ok(f) => files.push(f),
                Err(e) => { self.log((if super::i18n::is_ru() { format!("Не открылось {p}: {e}") } else { format!("Could not open {p}: {e}") })); return; }
            }
        }
        let n = files.len();
        self.files = files;
        self.active = if active.is_some() { Some(n - 1) } else { None };
        // индексы (файл, запись) из старого набора плагинов недействительны: сбрасываем всё, что на них ссылается
        self.new_plugin = false;
        self.close_rec_dlgs(); self.undo.clear(); self.redo.clear(); self.cell = None; self.cell_e = None; self.topic = None; self.topic_infos.clear();
        for d in self.dlgs.iter_mut() { d.open = false; }
        self.pending.clear();
        self.sel = None; self.msel.1.clear(); self.obj_range_anchor = None; self.obj_bulk = false;
        self.cv_sel = None; self.cv_for = None; self.cv_objs.clear(); self.cv_rows.clear(); self.cv_refcache.clear(); self.cv_gen = 0;
        self.confirm_delete = None; self.info_sel = None; self.cmp_sel = None; self.cmp_file = None; self.cmp_lines.clear(); self.dl = Default::default(); self.dl_views.clear();
        self.hover = None; self.hp_key = None; self.hp_mesh = None;
        self.vocab.clear(); self.vocab_done.clear(); self.hits.clear(); self.cmp_rows.clear();
        // задачи и рендер тоже держат номера записей старого набора: без сброса рендер открыл бы чужую запись как ячейку, а задача писала бы не туда
        self.repl_job = None; self.hl_job = None; self.move_req = None; self.at_list.clear();
        if self.r3.land_edit { self.land_stop(false); }
        if self.r3.pg_edit { self.pg_stop(false); }
        self.r3.cell = None; self.r3.edit = None; self.r3.press = None; self.r3.menu = None; self.r3.boxsel = None; self.r3.reset_scene();
        self.rebuild();
        self.layers_load();
        self.names_dirty = true;
        self.recount_max_ref();
        let total: usize = self.files.iter().map(|f| f.recs.len()).sum();
        let names: Vec<String> = self.files.iter().map(|f| f.name()).collect();
        self.log((if super::i18n::is_ru() { format!("Загружено: {} ({} записей, кодировка {}) за {:.1} с", names.join(", "), total, self.files[0].enc.name(), t.elapsed().as_secs_f32()) } else { format!("Loaded: {} ({} records, encoding {}) in {:.1} s", names.join(", "), total, self.files[0].enc.name(), t.elapsed().as_secs_f32()) }));
        let mut q = vec![];
        q.push(match self.active { Some(a) => self.files[a].path.clone(), None => "-".to_string() });
        for (i, f) in self.files.iter().enumerate() { if Some(i) != self.active { q.push(f.path.clone()); } }
        self.st.quick = q;
        self.st.save();
    }

    pub fn rebuild(&mut self) {
        let mut win: HashMap<(String, String), (usize, usize)> = HashMap::new();
        let mut dup: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
        self.override_base.clear();
        for (fi, f) in self.files.iter().enumerate() {
            for (ri, r) in f.recs.iter().enumerate().skip(1) {
                if r.hidden { continue; }
                let k = key_of(r);
                if let Some(prev) = win.insert(k.clone(), (fi, ri)) {
                    if prev.0 != fi {
                        dup.insert(k);
                        if Some(fi) == self.active { self.override_base.insert((fi, ri), prev); }
                    }
                }
            }
        }
        let mut by: BTreeMap<[u8; 4], Vec<(usize, usize)>> = BTreeMap::new();
        for &(fi, ri) in win.values() { by.entry(self.files[fi].recs[ri].tag).or_default().push((fi, ri)); }
        for v in by.values_mut() {
            v.sort_by(|&(af, ar), &(bf, br)| {
                let a = &self.files[af].recs[ar];
                let b = &self.files[bf].recs[br];
                (a.id.to_lowercase(), a.extra.clone()).cmp(&(b.id.to_lowercase(), b.extra.clone()))
            });
        }
        self.win = win;
        self.dup_keys = dup;
        self.by_type = by;
        self.rows.clear();
        self.idcache.clear();
        self.typecache = None;
        self.ac = Default::default();
        self.bodycache.clear();
        self.gen += 1;
        // списки уровней могли измениться: их часть Count пересчитывается быстро
        if !self.cell_counts.is_empty() || !self.counts.is_empty() { self.recount_lists(); }
    }

    /// номер для новых объектов после загрузки или сохранения: максимум номеров файла и его MWSE_MAX_REF_INDEX
    pub fn recount_max_ref(&mut self) {
        self.max_ref = self.scan_max_ref();
        self.max_ref_floor = self.max_ref;
    }

    /// после Undo/Redo: добавленные и отменённые до сохранения объекты больше не держат свои номера,
    /// но номера, уже записанные в файл при последней загрузке или сохранении, не переиспользуются
    pub fn max_ref_after_restore(&mut self) {
        self.max_ref = self.scan_max_ref().max(self.max_ref_floor);
    }

    /// наибольший собственный номер FRMR в ячейках активного файла и значение его MWSE_MAX_REF_INDEX
    pub fn scan_max_ref(&self) -> u64 {
        let Some(a) = self.active else { return 0 };
        let f = &self.files[a];
        let mut max = 0u64;
        for (ri, r) in f.recs.iter().enumerate().skip(1) {
            if r.hidden { continue; }
            if &r.tag == b"GLOB" && r.id.eq_ignore_ascii_case("MWSE_MAX_REF_INDEX") {
                if let Ok(v) = f.record_json(ri) {
                    if v["value"]["type"] == "Long" {
                        if let Some(x) = v["value"]["data"].as_u64() { max = max.max(x); }
                    }
                }
            }
            if &r.tag == b"CELL" {
                let raw = f.raw(ri);
                let mut q = 16;
                while q + 8 <= raw.len() {
                    let l = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
                    if &raw[q..q + 4] == b"FRMR" && l == 4 && q + 12 <= raw.len() {
                        let v = u32::from_le_bytes(raw[q + 8..q + 12].try_into().unwrap());
                        if v >> 24 == 0 { max = max.max((v & 0xFFFFFF) as u64); }
                    }
                    q += 8 + l;
                }
            }
        }
        max
    }

    /// если загружены только мастера и активного файла нет, при первой правке заводим новый плагин, зависимый от всех загруженных файлов
    /// (как в оригинальном CS: сохранить его можно под любым именем)
    pub fn active_or_new(&mut self) -> Option<usize> {
        if let Some(a) = self.active { return Some(a); }
        if self.files.is_empty() { return None; }
        let mut subs: Vec<u8> = vec![];
        subs.extend_from_slice(b"HEDR"); subs.extend_from_slice(&300u32.to_le_bytes());
        subs.extend_from_slice(&1.3f32.to_le_bytes()); subs.extend_from_slice(&0u32.to_le_bytes());
        subs.extend_from_slice(&[0u8; 32]); subs.extend_from_slice(&[0u8; 256]); subs.extend_from_slice(&0u32.to_le_bytes());
        // имя мастера ищется игрой по байтам в кодировке плагина, не в UTF-8
        let enc = self.files[0].enc;
        let mut bad_name: Option<String> = None;
        for f in &self.files {
            let name = f.name();
            let (nb, _, bad) = enc.encode(&name);
            if bad { bad_name = Some(name.clone()); break; }
            subs.extend_from_slice(b"MAST"); subs.extend_from_slice(&(nb.len() as u32 + 1).to_le_bytes()); subs.extend_from_slice(&nb); subs.push(0);
            let size = std::fs::metadata(&f.path).map(|m| m.len()).unwrap_or(f.bytes.len() as u64);
            subs.extend_from_slice(b"DATA"); subs.extend_from_slice(&8u32.to_le_bytes()); subs.extend_from_slice(&size.to_le_bytes());
        }
        if let Some(n) = bad_name {
            self.log((if super::i18n::is_ru() { format!("Имя мастера {n} не записать в кодировке {}: новый плагин не создан", enc.name()) } else { format!("Master name {n} cannot be written in {}: new plugin not created", enc.name()) }));
            return None;
        }
        let mut bytes = Vec::with_capacity(subs.len() + 16);
        bytes.extend_from_slice(b"TES3"); bytes.extend_from_slice(&(subs.len() as u32).to_le_bytes()); bytes.extend_from_slice(&0u32.to_le_bytes()); bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&subs);
        let path = self.plugin_output_dir().join("NewPlugin.esp").to_string_lossy().to_string();
        match PluginFile::from_bytes(&path, bytes, Some(self.files[0].enc.name())) {
            Ok(nf) => {
                self.files.push(nf);
                self.active = Some(self.files.len() - 1);
                self.new_plugin = true;
                self.rebuild();
                self.recount_max_ref();
                self.log((if super::i18n::is_ru() { "Активного файла не было: создан новый плагин (сохранишь под любым именем, он зависит от загруженных файлов)" } else { "There was no active file: a new plugin was created (save it under any name; it depends on the loaded files)" }));
                self.active
            }
            Err(e) => { self.log((if super::i18n::is_ru() { format!("Не удалось создать новый плагин: {e}") } else { format!("Failed to create a new plugin: {e}") })); None }
        }
    }

    /// переносит незаконченные правки окон в активный плагин перед записью; None — сохранять сейчас нельзя (причина в журнале)
    pub(super) fn settle_edits(&mut self) -> Option<usize> {
        // правка реплики живёт в рабочей копии до смены строки: без этого она не попадала в файл
        let mut flushed = true;
        self.dl_each(|app| if app.dl.work.as_ref().map_or(false, |w| w.dirty) {
            if app.dl_flush() { app.dl_reload_work(); } else { flushed = false; }
        });
        if !flushed { return None; }
        let Some(a) = self.active else { self.log((if super::i18n::is_ru() { "Нет активного файла: открой через меню Файл, Данные…" } else { "No active file: open one via File → Data Files…" })); return None };
        // номера объектов выше 0x3FFFFF игра и MWSE не принимают: файл не сохраняется, ничего не перенумеровывается молча
        let over = self.refs_over_limit(a);
        if over > 0 { self.log(if super::i18n::is_ru() { format!("ОШИБКА: у {over} объектов номер больше предела {REF_LIMIT}. Файл не сохранен.") } else { format!("ERROR: {over} objects have a number above the limit {REF_LIMIT}. The file was not saved.") }); return None; }
        // идущая пакетная замена или расстановка ссылок держит номера записей: сохранять посреди неё нельзя
        if self.repl_job.is_some() || self.hl_job.is_some() { self.log(if super::i18n::is_ru() { "Сначала дождись окончания замены/расстановки ссылок" } else { "Wait for the replace/hyperlink job to finish first" }); return None; }
        // несохранённые правки ландшафта и путевой сетки пишем в плагин до сохранения, иначе после перечитывания файла они ушли бы не в те записи
        if self.r3.land_edit && !self.r3.land_dirty.is_empty() { self.land_stop(true); self.r3.land_edit = true; }
        if !self.r3.pg_dirty.is_empty() && self.r3.pg_drag.is_none() { let d = std::mem::take(&mut self.r3.pg_dirty); self.pg_commit(d); }
        if !self.r3.land_dirty.is_empty() || !self.r3.pg_dirty.is_empty() || self.r3.pg_drag.is_some() {
            self.log(if super::i18n::is_ru() { "Файл не сохранён: заверши правку сетки/ландшафта и исправь ошибки записи" } else { "File not saved: finish editing the grid/landscape and resolve write errors" });
            return None;
        }
        Some(a)
    }

    pub fn do_save(&mut self, as_path: Option<String>) -> bool {
        let Some(a) = self.settle_edits() else { return false };
        let mut as_path = as_path;
        if self.new_plugin && as_path.is_none() {
            // новый плагин без имени: спрашиваем, куда сохранить
            let dlg = rfd::FileDialog::new().set_title("Save plugin").set_directory(self.plugin_output_dir()).set_file_name("MyPlugin.esp").add_filter("Morrowind", &["esp", "esm"]);
            match dlg.save_file() { Some(p) => as_path = Some(p.to_string_lossy().to_string()), None => return false }
        }
        let was_new = self.new_plugin;
        let path = as_path.unwrap_or_else(|| self.files[a].path.clone());
        let target = std::path::Path::new(&path);
        let canonical = std::fs::canonicalize(target).ok();
        let matches_path = |source: &str| {
            if path.to_lowercase() == source.to_lowercase() { return true; }
            let Some(want) = &canonical else { return false };
            std::fs::canonicalize(source).is_ok_and(|p| p.to_string_lossy().to_lowercase() == want.to_string_lossy().to_lowercase())
        };
        if self.files.iter().enumerate().any(|(i, f)| i != a && matches_path(&f.path)) {
            self.log(tl("Save blocked: the destination is another loaded plugin."));
            return false;
        }
        if !was_new && matches_path(&self.files[a].path)
            && !mfrcs::fileio::has_contents(target, &self.files[a].bytes).unwrap_or(false)
        {
            self.log(tl("Save blocked: the plugin changed on disk. Use Save As to preserve your edits."));
            return false;
        }
        let mut backup_dir = None;
        if target.exists() {
            match backup_plugin(target) {
                Ok(dir) => backup_dir = Some(dir),
                Err(e) => {
                    self.log(if super::i18n::is_ru() { format!("Файл не сохранён: резервную копию нельзя сделать ни рядом с редактором, ни рядом с плагином ({e})") }
                        else { format!("File not saved: a backup copy can be made neither beside the editor nor beside the plugin ({e})") });
                    return false;
                }
            }
        }
        self.sync_max_ref();
        let cnt = self.files[a].modified_count();
        // номер записи в перечитанном файле k = старый номер ord[k] (новые записи встают за якорем, удалённые новые выпадают)
        let ord = self.files[a].order();
        match self.files[a].save(&path) {
            Ok(()) => {
                if was_new { self.new_plugin = false; }
                match PluginFile::open(&path, Some(self.files[a].enc.name())) {
                    Ok(nf) => {
                        let old_len = self.files[a].recs.len();
                        let ok = nf.recs.len() == ord.len();
                        self.files[a] = nf; self.cv_touched.clear(); self.undo.clear(); self.redo.clear(); self.close_rec_dlgs();
                        if !ok || ord.len() != old_len || ord.iter().enumerate().any(|(k, &o)| k != o) {
                            let mut map: Vec<Option<usize>> = vec![None; old_len];
                            if ok { for (k, &o) in ord.iter().enumerate() { if o < old_len { map[o] = Some(k); } } }
                            self.remap_recs(a, &map);
                        }
                        self.rebuild(); self.recount_max_ref();
                    }
                    Err(e) => {
                        self.log(if super::i18n::is_ru() { format!("Сохранено, но не перечитался: {e}") } else { format!("Saved, but could not be re-read: {e}") });
                        return false;
                    }

                }
                let bak = backup_dir.map_or_else(|| "—".to_string(), |d| d.display().to_string());
                self.log((if super::i18n::is_ru() { format!("Сохранено: {path} (изменено записей: {cnt}); резервная копия: {bak}") } else { format!("Saved: {path} (records changed: {cnt}); backup: {bak}") }));
                true
            }
            Err(e) => {
                self.log(if super::i18n::is_ru() { format!("ОШИБКА сохранения: {e}") } else { format!("SAVE ERROR: {e}") });
                false
            }
        }
    }

    /// после перечитывания файла `a` номера его записей сдвинулись: переводим все ссылки (файл, запись) по карте старый -> новый,
    /// а то, что перевести нельзя (запись выпала), сбрасываем; без этого окна и рендер правили бы чужие записи или падали
    pub fn remap_recs(&mut self, a: usize, map: &[Option<usize>]) {
        let m = |x: (usize, usize)| -> Option<(usize, usize)> { if x.0 != a { Some(x) } else { map.get(x.1).copied().flatten().map(|r| (a, r)) } };
        let mo = |x: Option<(usize, usize)>| x.and_then(|x| m(x));
        self.sel = mo(self.sel); self.cv_sel = mo(self.cv_sel); self.cv_for = mo(self.cv_for);
        self.confirm_delete = mo(self.confirm_delete);
        self.dl_each(|app| {
            let t0 = app.topic;
            app.topic = mo(app.topic);
            let n0 = app.topic_infos.len();
            app.topic_infos = app.topic_infos.iter().filter_map(|&x| m(x)).collect();
            if app.topic != t0.and_then(|x| m(x)) || app.topic_infos.len() != n0 { app.info_sel = None; }
            app.dl.topics = app.dl.topics.iter().filter_map(|&x| m(x)).collect();
            app.dl.topics_key = (u64::MAX, usize::MAX); app.dl.rows_key = (None, u64::MAX);
            if let Some(w) = app.dl.work.as_mut() { match m((w.f, w.r)) { Some((_, r)) => w.r = r, None => app.dl.work = None } }
        });
        self.at_list = self.at_list.iter().filter_map(|&x| m(x)).collect();
        self.cv_refcache.clear(); self.cv_rows.clear();
        self.hover = None; self.kb_prev = None; self.hp_key = None;
        for c in [&mut self.cell, &mut self.cell_e] {
            if let Some(ce) = c.as_mut() { match m((ce.file, ce.rec)) { Some((_, r)) => ce.rec = r, None => *c = None } }
        }
        self.hits = std::mem::take(&mut self.hits).into_iter().filter_map(|mut h| m((h.file, h.rec)).map(|(_, r)| { h.rec = r; h })).collect();
        for d in &mut self.cmp_rows { if let Some(x) = d.a { d.a = map.get(x).copied().flatten(); } }
        self.cmp_sel = None;
        // диалоги
        // рендер: ячейка перечитается по новому номеру
        if let Some(c) = self.r3.cell { self.r3.cell = m(c); if self.r3.cell.is_none() { self.r3.insts.clear(); self.r3.sel.clear(); } }
        self.r3.land_src = std::mem::take(&mut self.r3.land_src).into_iter().filter_map(|(g, x)| m(x).map(|x| (g, x))).collect();
        for p in &mut self.r3.pg { if let Some(x) = p.src { p.src = m(x); } }
        self.r3.reload = true;
        if let Some(mr) = self.move_req.as_mut() {
            mr.pick = mo(mr.pick);
            mr.cells = std::mem::take(&mut mr.cells).into_iter().filter_map(|(f, r, x, y)| m((f, r)).map(|(f, r)| (f, r, x, y))).collect();
            match m((mr.src.file, mr.src.rec)) { Some((_, r)) => mr.src.rec = r, None => self.move_req = None }
        }
        // окна списков и отчёты
        let ma = |x: usize| map.get(x).copied().flatten();
        for d in self.dlgs.iter_mut().chain(self.pending.iter_mut()) {
            match &mut d.kind {
                Kind::Sel(s) => { s.sel = mo(s.sel); s.gen = u64::MAX; }
                Kind::Globals(s) => { s.sel = mo(s.sel); s.gen = u64::MAX; }
                Kind::Gmst(s) => { s.sel = mo(s.sel); s.gen = u64::MAX; }
                Kind::Starts(s) => { s.sel = mo(s.sel); s.gen = u64::MAX; }
                Kind::Script(s) => { s.sel = mo(s.sel); s.gen = u64::MAX; if s.sel.is_none() { s.text.clear(); s.orig.clear(); } }
                Kind::Use(u) => { u.by = std::mem::take(&mut u.by).into_iter().filter_map(|mut b| m((b.file, b.rec)).map(|(_, r)| { b.rec = r; b })).collect(); u.sel_by = None; }
                Kind::Clean(c) => { c.items = std::mem::take(&mut c.items).into_iter().filter_map(|mut it| ma(it.rec).map(|r| { it.rec = r; it })).collect(); }
                _ => {}
            }
        }
    }

    /// следующий номер нового объекта плагина. Номер больше 0x3FFFFF (22 бита) игра и MWSE не принимают: тогда новых номеров нет, объект не создается
    pub fn next_ref(&mut self) -> Option<u64> {
        if self.max_ref >= REF_LIMIT {
            self.log(if super::i18n::is_ru() { format!("Номера объектов закончились (предел {REF_LIMIT}): новый объект не создан") } else { format!("Reference numbers are used up (limit {REF_LIMIT}): the new object was not created") });
            return None;
        }
        self.max_ref += 1;
        self.new_refs += 1;
        Some(self.max_ref)
    }

    /// номера объектов плагина выше предела 0x3FFFFF: такой файл не сохраняется
    pub fn refs_over_limit(&self, a: usize) -> usize {
        let f = &self.files[a];
        let mut n = 0;
        for (ri, r) in f.recs.iter().enumerate().skip(1) {
            if r.hidden || &r.tag != b"CELL" { continue; }
            for (t, d) in tools::subs_of(f.raw(ri)) { if t == b"FRMR" && d.len() == 4 { let v = u32::from_le_bytes(d.try_into().unwrap()); if v >> 24 == 0 && (v as u64) > REF_LIMIT { n += 1; } } }
        }
        n
    }

    /// MWSE_MAX_REF_INDEX в активном файле = максимум номеров объектов
    pub fn sync_max_ref(&mut self) {
        let Some(a) = self.active else { return };
        let f = &self.files[a];
        let idx = (1..f.recs.len()).find(|&i| !f.recs[i].hidden && &f.recs[i].tag == b"GLOB" && f.recs[i].id.eq_ignore_ascii_case("MWSE_MAX_REF_INDEX"));
        let Some(i) = idx else {
            // Store the reserve even when an existing plugin is saved without adding objects.
            if self.max_ref > 0 {
                if let Some(mut v) = template(b"GLOB") {
                    v["id"] = Value::String("MWSE_MAX_REF_INDEX".into());
                    v["value"] = serde_json::json!({"type": "Long", "data": self.max_ref});
                    if self.insert_value(*b"GLOB", v).is_ok() { self.log((if super::i18n::is_ru() { format!("Создана MWSE_MAX_REF_INDEX = {}", self.max_ref) } else { format!("Created MWSE_MAX_REF_INDEX = {}", self.max_ref) })); }
                }
            }
            return;
        };
        let Ok(mut v) = f.record_json(i) else { return };
        // чужая переменная с тем же именем, но не long: не перезаписываем, а предупреждаем
        let ty = v.get("value").and_then(|x| x.get("type")).and_then(|x| x.as_str()).unwrap_or("").to_string();
        if ty != "Long" {
            self.log(if super::i18n::is_ru() { format!("Предупреждение: MWSE_MAX_REF_INDEX в плагине имеет тип {ty}, а не long. Переменная не изменена: проверь, не чужая ли она") } else { format!("Warning: MWSE_MAX_REF_INDEX in the plugin is {ty}, not long. The variable was not changed: check whether it belongs to another mod") });
            return;
        }
        let cur = v.get("value").and_then(|x| x.get("data")).and_then(|x| x.as_f64()).unwrap_or(0.0) as u64;
        if self.max_ref > cur {
            v["value"]["data"] = serde_json::json!(self.max_ref);
            self.edit_commit(a, i, v);
        }
    }

    // ---------- правка записей ----------
    pub fn push_undo(&mut self, file: usize, rec: usize) {
        let snap = self.files[file].snap(rec);
        self.undo.push(Undo { grp: self.undo_group, file, rec, snap });
        self.redo.clear();
        self.trim_undo();
    }

    pub(super) fn trim_undo(&mut self) {
        // кроме числа ограничиваем и объём: правки в большой ячейке запоминают её целиком, 20000 таких снимков съели бы гигабайты.
        // проверяем раз в 256 шагов: пересчёт на каждом шаге делал массовые правки (ссылки, замена) квадратично медленными
        self.undo_trimmed = self.undo_trimmed.min(self.undo.len());
        if self.undo.len() < self.undo_trimmed + 256 { return; }
        const UNDO_BUDGET: usize = 400 << 20;
        let mut total = 0usize;
        let mut keep_from = self.undo.len().saturating_sub(20000);
        for (k, u) in self.undo.iter().enumerate().rev() {
            total += u.snap.new_bytes.as_ref().map_or(0, |b| b.len()) + 64;
            if total > UNDO_BUDGET { keep_from = keep_from.max(k + 1); break; }
        }
        // не режем группу пополам: иначе Undo откатил бы только часть одной операции
        while keep_from > 0 && keep_from < self.undo.len() && self.undo[keep_from].grp != 0 && self.undo[keep_from].grp == self.undo[keep_from - 1].grp { keep_from += 1; }
        // одна огромная текущая операция целиком больше бюджета: её не трогаем, убираем только то, что до неё
        if keep_from >= self.undo.len() {
            let g = self.undo.last().map_or(0, |u| u.grp);
            keep_from = self.undo.len() - 1;
            while g != 0 && keep_from > 0 && self.undo[keep_from - 1].grp == g { keep_from -= 1; }
        }
        if keep_from > 0 { self.undo.drain(..keep_from); }
        self.undo_trimmed = self.undo.len();
    }

    pub fn anchor_for(&self, file: usize, tag: &[u8; 4]) -> usize {
        let f = &self.files[file];
        let mut best = 0;
        if tag == b"DIAL" {
            // новая тема встаёт после последней реплики последней темы: иначе она перехватит реплики, идущие следом за её опорной записью
            for i in f.order() { let r = &f.recs[i]; if i > 0 && !r.hidden && (&r.tag == b"DIAL" || &r.tag == b"INFO") { best = i; } }
            if best != 0 { return best; }
        }
        for (i, r) in f.recs.iter().enumerate().skip(1) { if &r.tag == tag && !r.hidden { best = i; } }
        if best == 0 {
            // типа ещё нет в файле: после последней записи любого типа, идущего раньше в стандартном порядке
            const ORD: [&[u8; 4]; 45] = [b"GMST", b"GLOB", b"CLAS", b"FACT", b"RACE", b"SOUN", b"SNDG", b"SKIL", b"MGEF", b"SCPT", b"REGN", b"BSGN", b"LTEX", b"STAT", b"DOOR", b"MISC", b"WEAP", b"CONT", b"SPEL", b"CREA", b"BODY", b"LIGH", b"ENCH", b"NPC_", b"ARMO", b"CLOT", b"REPA", b"ACTI", b"APPA", b"LOCK", b"PROB", b"INGR", b"BOOK", b"ALCH", b"LEVI", b"LEVC", b"CELL", b"LAND", b"PGRD", b"SSCR", b"DIAL", b"INFO", b"----", b"----", b"----"];
            let me = ORD.iter().position(|t| *t == tag).unwrap_or(ORD.len());
            let mut bi = 0;
            for (i, r) in f.recs.iter().enumerate().skip(1) {
                if r.hidden { continue; }
                let p = ORD.iter().position(|t| **t == r.tag).unwrap_or(ORD.len());
                if p < me { bi = i; }
            }
            best = bi;
        }
        best
    }

    /// опорная запись для реплики из мастера: она должна стоять в активном файле под заголовком своей темы (DIAL), иначе движок отнесёт её к чужой теме.
    /// Если темы в активном файле ещё нет, туда копируется её заголовок
    pub fn info_anchor(&mut self, a: usize) -> usize {
        let Some((tf, tr)) = self.topic else { return self.anchor_for(a, b"INFO") };
        let tid = self.files[tf].recs[tr].id.clone();
        let find = |this: &Self| -> Option<usize> {
            let ord = this.files[a].order();
            let p = ord.iter().position(|&i| { let r = &this.files[a].recs[i]; &r.tag == b"DIAL" && !r.hidden && r.id == tid })?;
            let mut last = ord[p];
            for &i in &ord[p + 1..] { let r = &this.files[a].recs[i]; if &r.tag == b"DIAL" { break; } if &r.tag == b"INFO" && !r.hidden { last = i; } }
            Some(last)
        };
        if let Some(x) = find(self) { return x; }
        let Ok(v) = self.files[tf].record_json(tr) else { return self.anchor_for(a, b"INFO") };
        let anc = { let i = self.anchor_for(a, b"INFO"); if i != 0 { i } else { self.anchor_for(a, b"DIAL") } };
        match self.files[a].insert_new(anc, v) {
            Ok(n) => { self.undo.push(Undo { grp: self.undo_group, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } }); n }
            Err(_) => self.anchor_for(a, b"INFO"),
        }
    }

    /// записать правку: в активный файл (для записи из мастера создаётся копия-переопределение)
    pub fn edit_commit(&mut self, file: usize, rec: usize, mut v: Value) -> Option<(usize, usize)> {
        let Some(a) = self.active_or_new() else { self.log((if super::i18n::is_ru() { "Нет активного файла" } else { "No active file" })); return None };
        // как TES CS: в изменённом тексте (результат реплики, реплика, книга, скрипт) строки разделяются CRLF.
        // Поле ввода вставляет голый LF, а игра склеивает такие строки результата в одну («Expression Error»)
        {
            let tag = self.files.get(file).and_then(|f| f.recs.get(rec)).map(|r| r.tag).unwrap_or([0; 4]);
            let keys = tools::crlf_keys(&tag);
            if !keys.is_empty() {
                let old = ();
                for k in keys {
                    let _ = &old;
                    if let Some(Value::String(t)) = v.get_mut(*k) {
                        if t.contains('\n') { let n = t.replace("\r\n", "\n").replace('\n', "\r\n"); *t = n; }
                    }
                }
            }
        }
        if file == a {
            self.push_undo(file, rec);
            let before = { let r = &self.files[a].recs[rec]; (r.tag, r.id.clone(), r.extra.clone(), r.hidden) };
            match self.files[a].commit(rec, v) {
                Ok(()) => {
                    self.files[a].settle(rec);
                    // правка ссылок ячейки не меняет ни ключ записи, ни порядок списков: полная пересборка (около полусекунды) не нужна
                    let same_key = { let r = &self.files[a].recs[rec]; before.0 == r.tag && before.1 == r.id && before.2 == r.extra && before.3 == r.hidden };
                    if same_key && &before.0 == b"CELL" { self.rows.clear(); self.gen += 1; } else if self.defer_rebuild && same_key { self.rebuild_pending = true; } else { self.rebuild(); }
                    Some((a, rec))
                }
                Err(e) => { self.undo.pop(); self.log((if super::i18n::is_ru() { format!("Ошибка записи: {e}") } else { format!("Write error: {e}") })); None }
            }
        } else {
            let tag = self.files[file].recs[rec].tag;
            // уже есть переопределение этой записи в активном файле?
            let key = key_of(&self.files[file].recs[rec]);
            if let Some(&(wf, wr)) = self.win.get(&key) { if wf == a { return self.edit_commit(a, wr, v); } }
            let anchor = if &tag == b"INFO" { self.info_anchor(a) } else { self.anchor_for(a, &tag) };
            match self.files[a].insert_new(anchor, v) {
                Ok(n) => {
                    // переопределение записи мастера: перенять ее двоичные особенности (как CS, который копирует запись)
                    if !matches!(&tag, b"CELL" | b"LAND" | b"PGRD") { let orig = self.files[file].raw(rec).to_vec(); self.files[a].adopt_bin(n, &orig); }
                    self.undo.push(Undo { grp: self.undo_group, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } }); self.redo.clear(); self.trim_undo(); if self.defer_rebuild { self.rebuild_pending = true; } else { self.rebuild(); } Some((a, n)) }
                Err(e) => { self.log((if super::i18n::is_ru() { format!("Ошибка записи: {e}") } else { format!("Write error: {e}") })); None }
            }
        }
    }

    pub fn new_undo_group(&mut self) -> u32 { self.undo_next += 1; self.undo_next }
    /// откатывает последнюю правку; если она входила в группу (массовая правка), откатывает всю группу разом
    pub fn can_undo(&self) -> bool { if self.r3.land_edit { !self.r3.land_hist.is_empty() } else { !self.undo.is_empty() } }
    pub fn can_redo(&self) -> bool { if self.r3.land_edit { !self.r3.land_redo.is_empty() } else { !self.redo.is_empty() } }
    pub fn do_undo(&mut self) {
        if self.r3.land_edit { self.r3.land_undo(); return; }
        let Some(first) = self.undo.pop() else { return };
        let g = first.grp;
        let mut list = vec![first];
        if g != 0 { while self.undo.last().map_or(false, |x| x.grp == g) { list.push(self.undo.pop().unwrap()); } }
        for u in list {
            let cur = self.files[u.file].snap(u.rec);
            self.files[u.file].restore(u.rec, u.snap);
            self.redo.push(Undo { grp: u.grp, file: u.file, rec: u.rec, snap: cur });
        }
        self.after_restore();
    }
    pub fn do_redo(&mut self) {
        if self.r3.land_edit { self.r3.land_redo_step(); return; }
        let Some(first) = self.redo.pop() else { return };
        let g = first.grp;
        let mut list = vec![first];
        if g != 0 { while self.redo.last().map_or(false, |x| x.grp == g) { list.push(self.redo.pop().unwrap()); } }
        for u in list {
            let cur = self.files[u.file].snap(u.rec);
            self.files[u.file].restore(u.rec, u.snap);
            self.undo.push(Undo { grp: u.grp, file: u.file, rec: u.rec, snap: cur });
        }
        self.after_restore();
    }
    pub fn after_restore(&mut self) {
        self.rebuild(); self.recount_refs(); self.max_ref_after_restore(); self.rows.clear(); self.close_rec_dlgs(); self.cell = None; self.cell_e = None;
        self.dl_refresh_all();
        self.r3.reload = true;
        self.log((if super::i18n::is_ru() { "Отменено/повторено" } else { "Undone/redone" }));
    }


    pub fn unique_id(&self, base: &str) -> String {
        mfrcs::core::unique_copy_id(base, |cand| {
            let lc = cand.to_lowercase();
            self.win.keys().any(|k| k.1 == lc)
        })
    }

    pub fn duplicate(&mut self, file: usize, rec: usize) {
        let Some(a) = self.active_or_new() else { self.log((if super::i18n::is_ru() { "Нет активного файла" } else { "No active file" })); return };
        let Ok(mut v) = self.files[file].record_json(rec) else { return };
        let tag = self.files[file].recs[rec].tag;
        if matches!(&tag, b"CELL" | b"LAND" | b"PGRD" | b"INFO" | b"DIAL" | b"TES3") { self.log((if super::i18n::is_ru() { "Эту запись копировать так нельзя (ячейки/диалоги — отдельными кнопками)" } else { "This record cannot be copied this way (cells/dialogues have their own buttons)" })); return; }
        let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let nid = self.unique_id(&id);
        v["id"] = Value::String(nid.clone());
        v["flags"] = Value::String(String::new());
        let anchor = self.anchor_for(a, &tag);
        match self.files[a].insert_new(anchor, v) {
            Ok(n) => {
                self.undo.push(Undo { grp: self.undo_group, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } });
                self.redo.clear();
                self.rebuild();
                self.sel = Some((a, n));
                self.log((if super::i18n::is_ru() { format!("Создана копия «{nid}»") } else { format!("Created a copy «{nid}»") }));
                self.open_editor(a, n);
            }
            Err(e) => self.log((if super::i18n::is_ru() { format!("Ошибка: {e}") } else { format!("Error: {e}") })),
        }
    }

    pub fn undelete_rec(&mut self, file: usize, rec: usize) {
        let Ok(mut v) = self.files[file].record_json(rec) else { return };
        let fl = v.get("flags").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let nf: Vec<&str> = fl.split('|').map(|x| x.trim()).filter(|x| !x.is_empty() && *x != "DELETED").collect();
        v["flags"] = Value::String(nf.join(" | "));
        if self.edit_commit(file, rec, v).is_some() { self.dl_refresh_all(); self.log((if super::i18n::is_ru() { "Пометка удаления снята" } else { "Deletion mark removed" })); }
    }

    pub fn delete_rec(&mut self, file: usize, rec: usize) {
        let Some(a) = self.active_or_new() else { return };
        let Ok(mut v) = self.files[file].record_json(rec) else { return };
        let new = file == a && self.files[a].recs[rec].state == State::New;
        if new && &self.files[a].recs[rec].tag == b"DIAL" {
            // без заголовка темы её реплики достались бы соседней теме: новая тема уходит вместе с ними,
            // а у копии темы мастера заголовок остаётся и получает метку удаления
            let id = &self.files[a].recs[rec].id;
            let in_master = self.files[..a].iter().any(|f| f.recs.iter().any(|r| &r.tag == b"DIAL" && !r.hidden && &r.id == id));
            if !in_master { self.hard_delete_rec(a, rec); return; }
        } else if new {
            let grp = self.new_undo_group();
            let prev = std::mem::replace(&mut self.undo_group, grp);
            self.info_unlink(a, rec);
            self.push_undo(a, rec);
            self.files[a].recs[rec].hidden = true;
            self.undo_group = prev;
            self.rebuild();
            self.dl_refresh_all();
            self.log((if super::i18n::is_ru() { "Новая запись убрана" } else { "New record removed" }));
            return;
        }
        let fl = v.get("flags").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if !fl.contains("DELETED") { v["flags"] = Value::String(if fl.is_empty() { "DELETED".into() } else { format!("{fl} | DELETED") }); }
        if self.edit_commit(file, rec, v).is_some() { self.dl_refresh_all(); self.log((if super::i18n::is_ru() { "Запись помечена удалённой (как в CS)" } else { "Record marked as deleted (like in CS)" })); }
    }

}

impl App {
    pub fn clean_dialog(&mut self, ui: &mut egui::Ui, c: &mut tools::CleanWin) -> bool {
        let mut close = false;
        let Some(a) = self.active else { ui.label(tl("No active plugin.")); return false };
        // раскладка как у окон CS: поля по краям, список в белом утопленном поле, кнопки одного размера внизу справа
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(tl("Finds junk that TES CS leaves after re-saving a mod: copies of master records without changes, GMSTs equal to the master's, deleted records that have no master. Cells are not touched. Everything is removed in memory only; check the result, then Save (Ctrl+Z restores).")).weak()).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(format!("{}: {}", tl("Active plugin"), self.files[a].name()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if w::button_sz(ui, Some([110.0, 30.0]), true, tl("Scan")).clicked() { c.items = tools::find_junk(&self.files, a); c.scanned = true; c.msg.clear(); }
                });
            });
            ui.add_space(6.0);
            let mut cnt = [0usize; 6];
            for it in &c.items { cnt[it.cat] += 1; }
            ui.add_enabled_ui(c.scanned, |ui| { for k in 0..tools::CLEAN_CATS.len() { w::cbox(ui, &mut c.on[k], &format!("{} ({})", tl(tools::CLEAN_CATS[k]), cnt[k])); } });
            ui.add_space(6.0);
            let sel: Vec<usize> = c.items.iter().filter(|i| c.on[i.cat]).map(|i| i.rec).collect();
            let h = (ui.available_height() - 48.0).max(60.0);
            let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
            let dark = ui.visuals().dark_mode;
            ui.painter().rect_filled(area, 0.0, if dark { egui::Color32::from_gray(28) } else { egui::Color32::WHITE });
            let mut lu = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(3.0)).layout(egui::Layout::top_down(egui::Align::LEFT)));
            lu.set_clip_rect(area.shrink(1.0).intersect(ui.clip_rect()));
            egui::ScrollArea::vertical().id_salt("clean_list").auto_shrink([false, false]).max_height(area.height() - 6.0).show_rows(&mut lu, 17.0, c.items.len(), |ui, range| {
                for i in range { let it = &c.items[i]; ui.add(egui::Label::new(RichText::new(format!("[{}] {}", it.cat + 1, it.text)).color(if c.on[it.cat] { ui.visuals().text_color() } else { ui.visuals().weak_text_color() })).selectable(false)); }
            });
            w::bevel(ui.painter(), area, false, dark);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if !c.msg.is_empty() { ui.label(&c.msg); }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if w::button_sz(ui, Some([110.0, 30.0]), true, tl("Close")).clicked() { close = true; }
                    if w::button_sz(ui, Some([180.0, 30.0]), c.scanned && !sel.is_empty(), &format!("{} ({})", tl("Clean selected"), sel.len())).clicked() {
                        // постоянные заклинания не вырезаются, а исправляются: Duration и Spell Cost = 0
                        let fix: Vec<usize> = c.items.iter().filter(|i| c.on[i.cat] && (i.cat == 3 || i.cat == 4)).map(|i| i.rec).collect();
                        // исправления без пересборки списков после каждой записи: один rebuild ниже
                        let prev_defer = std::mem::replace(&mut self.defer_rebuild, true);
                        for &r in &fix {
                            let tag = self.files[a].recs[r].tag;
                            if let Some(nv) = self.files[a].record_json(r).ok().and_then(|v| if &tag == b"SPEL" { tools::spell_const_fix(&v) } else { tools::crlf_fix(&tag, &v) }) { self.edit_commit(a, r, nv); }
                        }
                        self.defer_rebuild = prev_defer;
                        // ссылки на пропавшие объекты мастера: новый номер плагина выше максимума (как Create New Reference в TES CS, но без захвата чужого номера)
                        let refix: Vec<usize> = c.items.iter().filter(|i| c.on[i.cat] && i.cat == 5).map(|i| i.rec).collect();
                        let mut renum = 0usize;
                        if !refix.is_empty() {
                            let dang = tools::dangling_refs(&self.files, a);
                            for &r in &refix {
                                let (Some(list), Ok(mut v)) = (dang.get(&r), self.files[a].record_json(r)) else { continue };
                                let mut ch = false;
                                if let Some(arr) = v.get_mut("references").and_then(|x| x.as_array_mut()) {
                                    for it in arr.iter_mut() {
                                        let k = (it.get("mast_index").and_then(|x| x.as_u64()).unwrap_or(0) as u32, it.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0) as u32);
                                        if k.0 == 0 || !list.contains(&k) || it.get("moved_cell").is_some() { continue; }
                                        let Some(n) = self.next_ref() else { break };
                                        it["mast_index"] = 0.into(); it["refr_index"] = n.into(); ch = true; renum += 1;
                                    }
                                }
                                if ch { self.edit_commit(a, r, v); }
                            }
                        }
                        let fix: Vec<usize> = fix.into_iter().chain(refix.into_iter()).collect();
                        let sel: Vec<usize> = sel.iter().copied().filter(|r| !fix.contains(r)).collect();
                        // тема, часть реплик которой остаётся, тоже остаётся
                        let cut: HashSet<usize> = sel.iter().copied().collect();
                        let sel: Vec<usize> = sel.into_iter().filter(|&r| &self.files[a].recs[r].tag != b"DIAL" || self.dial_children(a, r).iter().all(|i| cut.contains(i))).collect();
                        for &r in &sel { self.push_undo(a, r); self.files[a].recs[r].hidden = true; }
                        self.rebuild(); self.close_rec_dlgs(); self.dl_refresh_all(); self.cell = None; self.cell_e = None;
                        c.msg = format!("{}: {}, {}: {}", tl("Removed"), sel.len(), tl("Fixed"), fix.len());
                        if renum > 0 { self.log(if super::i18n::is_ru() { format!("Новые номера получили объекты, которых нет в мастере: {renum}") } else { format!("Objects missing from the master got new numbers: {renum}") }); }
                        self.log((if super::i18n::is_ru() { format!("Очистка плагина: вырезано записей {}", sel.len()) } else { format!("Plugin cleaning: records cut {}", sel.len()) }));
                        c.items.clear(); c.scanned = false;
                    }
                });
            });
        });
        close
    }

    /// реплики темы в активном файле (в порядке записи в файл)
    pub fn dial_children(&self, file: usize, rec: usize) -> Vec<usize> {
        let ord = self.files[file].order();
        let Some(p) = ord.iter().position(|&i| i == rec) else { return vec![] };
        ord[p + 1..].iter().copied().take_while(|&i| &self.files[file].recs[i].tag == b"INFO").collect()
    }

    pub(super) fn inherited_record(&self, f: usize, r: usize) -> Option<(usize, usize)> {
        if self.active != Some(f) || self.files[f].recs[r].hidden
            || ["morrowind.esm", "tribunal.esm", "bloodmoon.esm"].iter()
                .any(|name| self.files[f].name().eq_ignore_ascii_case(name))
        { return None; }
        let rec = &self.files[f].recs[r];
        if &rec.tag != b"INFO" { return self.override_base.get(&(f, r)).copied(); }

        let order = self.files[f].order();
        let pos = order.iter().position(|&i| i == r)?;
        let topic = order[..pos].iter().rev().map(|&i| &self.files[f].recs[i]).find(|x| &x.tag == b"DIAL")?;
        let topic_id = &topic.id;
        for (fi, master) in self.files[..f].iter().enumerate().rev() {
            let mut in_topic = false;
            for idx in master.order() {
                let entry = &master.recs[idx];
                if &entry.tag == b"DIAL" { in_topic = &entry.id == topic_id; }
                if in_topic && &entry.tag == b"INFO" && entry.id == rec.id { return Some((fi, idx)); }
            }
        }
        None
    }

    pub(super) fn revert_override(&mut self, f: usize, r: usize) -> bool {
        let Some((mf, mr)) = self.inherited_record(f, r) else { return false };
        let file = &self.files[f];
        let rec = &file.recs[r];
        // скрытые (уже откаченные или вырезанные) реплики тему не держат
        if &rec.tag == b"DIAL" && self.dial_children(f, r).iter().any(|&i| !file.recs[i].hidden) {
            // An ESP still needs a DIAL header to associate the remaining INFO records.
            if file.raw(r) == self.files[mf].raw(mr) { return false; }
            if file.enc == self.files[mf].enc {
                let raw = self.files[mf].raw(mr).to_vec();
                let mut master = self.files[mf].snap(mr);
                master.new_bytes = Some(raw);
                master.state = if rec.state == State::New { State::New } else { State::Modified };
                self.push_undo(f, r);
                self.files[f].restore(r, master);
                self.files[f].settle(r);
                self.rebuild();
            } else {
                let Ok(value) = self.files[mf].record_json(mr) else {
                    self.log(tl("Could not read the master record"));
                    return false;
                };
                if self.edit_commit(f, r, value).is_none() { return false; }
            }
        } else {
            let own_group = self.undo_group == 0;
            if own_group { self.undo_group = self.new_undo_group(); }
            // тема реплики (до скрытия: скрытые записи в порядок файла не входят)
            let topic = if &self.files[f].recs[r].tag == b"INFO" {
                let order = self.files[f].order();
                order.iter().position(|&i| i == r).and_then(|p| order[..p].iter().rev().copied().find(|&i| &self.files[f].recs[i].tag == b"DIAL"))
            } else { None };
            self.push_undo(f, r);
            self.files[f].recs[r].hidden = true;
            // откачена последняя реплика темы: копия темы без отличий от мастера тоже уходит, иначе тема осталась бы «изменённой» без единой реплики
            {
                if let Some(d) = topic {
                    let empty = !self.files[f].recs[d].hidden && self.dial_children(f, d).iter().all(|&i| self.files[f].recs[i].hidden);
                    let same = self.override_base.get(&(f, d)).is_some_and(|&(mf, mr)| self.files[f].raw(d) == self.files[mf].raw(mr)
                        || matches!((self.files[f].record_json(d), self.files[mf].record_json(mr)), (Ok(x), Ok(y)) if x == y));
                    if empty && same {
                        self.push_undo(f, d);
                        self.files[f].recs[d].hidden = true;
                    }
                }
            }
            if own_group { self.undo_group = 0; }
            self.rebuild();
        }
        let same_record = |d: &Dlg| matches!(&d.kind, Kind::Rec(e) if (e.file, e.rec) == (f, r));
        for d in self.dlgs.iter_mut().filter(|d| same_record(d)) { d.open = false; }
        self.pending.retain(|d| !same_record(d));
        self.dl_refresh_all();
        self.r3.reload = true;
        self.log(tl("Record restored from master"));
        true
    }

    /// жёсткое удаление: запись вырезается из активного плагина совсем (Ctrl+Z возвращает)
    pub fn hard_delete_rec(&mut self, file: usize, rec: usize) {
        let Some(a) = self.active_or_new() else { return };
        if file != a { self.log((if super::i18n::is_ru() { "Запись из мастера вырезать нельзя" } else { "A record from a master cannot be cut out" })); return; }
        let mut list = if &self.files[a].recs[rec].tag == b"DIAL" { self.dial_children(a, rec) } else { vec![] };
        list.push(rec);
        let n = list.len();
        let grp = self.new_undo_group();
        let prev = std::mem::replace(&mut self.undo_group, grp);
        if n == 1 { self.info_unlink(a, rec); }
        for i in list { self.push_undo(a, i); self.files[a].recs[i].hidden = true; }
        self.undo_group = prev;
        self.rebuild();
        self.close_rec_dlgs();
        self.dl_refresh_all();
        self.cell = None; self.cell_e = None;
        self.log(if n > 1 { (if super::i18n::is_ru() { format!("Вырезано из плагина: тема и {} реплик", n - 1) } else { format!("Cut from the plugin: the topic and {} responses", n - 1) }) } else { "Запись вырезана из плагина насовсем".to_string() });
    }
}

pub fn state_mark(f: &PluginFile, r: &Rec, active: bool) -> (&'static str, Color32) {
    if r.deleted() { return ("x", Color32::from_rgb(220, 90, 80)); }
    match r.state {
        State::New => ("+", Color32::from_rgb(110, 200, 120)),
        State::Modified => ("*", Color32::from_rgb(240, 170, 60)),
        _ => { let _ = f; if active { (".", Color32::from_rgb(120, 190, 130)) } else { (" ", Color32::GRAY) } }
    }
}
impl App {
    /// подсветка записи как в CSSE: 0 - без цвета (запись мастера не тронута), 1 - зелёный (плагин меняет запись мастера), 2 - синий (новая запись)
    pub fn hl_kind(&self, f: usize, r: usize) -> u8 {
        if !self.st.hl_mod || Some(f) != self.active || self.files.len() < 2 { return 0; }
        // если активен сам мастер (загружены одни оригинальные файлы), красить нечего
        if ["morrowind.esm", "tribunal.esm", "bloodmoon.esm"].iter().any(|n| self.files[f].name().eq_ignore_ascii_case(n)) { return 0; }
        let rec = &self.files[f].recs[r];
        if self.dup_keys.contains(&key_of(rec)) { 1 } else { 2 }
    }
    pub fn hl_color(kind: u8, dark: bool) -> Option<Color32> {
        match (kind, dark) {
            (1, false) => Some(Color32::from_rgb(200, 236, 200)),
            (2, false) => Some(Color32::from_rgb(200, 222, 250)),
            (1, true) => Some(Color32::from_rgb(40, 85, 45)),
            (2, true) => Some(Color32::from_rgb(40, 62, 110)),
            _ => None,
        }
    }

    pub fn cell_list(&self) -> Vec<(usize, usize)> {
        let mut v = self.by_type.get(b"CELL").cloned().unwrap_or_default();
        v.sort_by(|&(af, ar), &(bf, br)| {
            let a = &self.files[af].recs[ar];
            let b = &self.files[bf].recs[br];
            (!a.extra.is_empty(), a.id.to_lowercase(), a.extra.clone()).cmp(&(!b.extra.is_empty(), b.id.to_lowercase(), b.extra.clone()))
        });
        v
    }

    pub fn open_cell(&mut self, file: usize, rec: usize) {
        match self.files[file].record_json(rec) {
            Ok(v) => self.cell = Some(CellEdit { file, rec, value: v, dirty: false, filter: String::new() }),
            Err(e) => self.log((if super::i18n::is_ru() { format!("Не удалось прочитать ячейку: {e}") } else { format!("Failed to read the cell: {e}") })),
        }
    }

}

impl App {
    pub fn run_search(&mut self) {
        if self.search_text.is_empty() { return; }
        let scope = if self.search_active_only { self.active } else { None };
        let re = match tools::mk_re(&self.search_text, self.search_case, self.st.re_find) { Ok(r) => r, Err(e) => { self.log((if super::i18n::is_ru() { format!("Ошибка в регулярном выражении: {e}") } else { format!("Regular expression error: {e}") })); return; } };
        self.hits = tools::search(&self.files, &re, scope);
        self.log((if super::i18n::is_ru() { format!("Поиск «{}»: {} записей", self.search_text, self.hits.len()) } else { format!("Search «{}»: {} records", self.search_text, self.hits.len()) }));
    }

    pub fn run_replace(&mut self, everywhere: bool) {
        let Some(a) = self.active else { return };
        if self.repl_job.is_some() { return; }
        let Ok(re) = tools::mk_re(&self.search_text, self.search_case, self.st.re_find) else { return };
        // список поиска ограничен и может закончиться на мастерах: замена ищет заново по всему активному файлу
        let recs = tools::matching_recs(&self.files[a], &re);
        if recs.is_empty() { self.log(if super::i18n::is_ru() { "В активном плагине совпадений нет" } else { "No matches in the active plugin" }); return; }
        let grp = self.new_undo_group();
        self.repl_job = Some(super::srwin::ReplJob { recs, pos: 0, everywhere, subs: 0, changed: 0, re, to: self.repl_text.clone(), literal: !self.st.re_find, file: a, grp, long: vec![] });
    }

    pub fn tab_checks(&mut self, ctx: &egui::Context, dialogue: bool) {
        use super::worldcheck::CheckScope;
        egui::CentralPanel::default().frame(egui::Frame::central_panel(&ctx.style()).inner_margin(14)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12., 9.);
            ui.label(tl(if dialogue { "Finds dialogue topics that share an ID with a placed-object type." } else { "Checks records, placed references and resource paths." }));
            let scope_id = egui::Id::new(("file_check_scope", ctx.viewport_id(), dialogue));
            let title = if dialogue { "Dialogue Conflicts" } else { "Check All" };
            let report_id = scope_id.with("report");
            let issues_id = scope_id.with("issues");
            let hide_id = scope_id.with("filters");
            type Issues = std::sync::Arc<Vec<Issue>>;
            let mut hidden = ctx.data(|d| d.get_temp::<HashSet<&'static str>>(hide_id)).unwrap_or_default();
            let mut issues = ctx.data(|d| d.get_temp::<Issues>(issues_id)).unwrap_or_default();
            let run_id = scope_id.with("run");
            let default = if self.active.is_some() { CheckScope::Active } else { CheckScope::All };
            let scope = ctx.data(|d| d.get_temp::<CheckScope>(scope_id)).unwrap_or(default)
                .selector(ui, self.active);
            ctx.data_mut(|d| d.insert_temp(scope_id, scope));
            let run_key = (scope, self.active, self.gen);
            let active_only = if scope == CheckScope::Active { self.active } else { None };
            if ctx.data(|d| d.get_temp::<(CheckScope, Option<usize>, u64)>(run_id)) != Some(run_key) {
                issues = Issues::default();
                if !dialogue { self.check_job = None; }
                ctx.data_mut(|d| {
                    d.remove::<String>(report_id);
                    d.remove::<Issues>(issues_id);
                });
            }

            let mut finished = None;
            if !dialogue {
                if let Some(job) = &self.check_job {
                    match job.result.try_recv() {
                        Ok(rows) => finished = Some((rows, job.started)),
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            self.check_job = None;
                            self.log(tl("Could not complete Check All."));
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            ctx.request_repaint_after(std::time::Duration::from_millis(40));
                        }
                    }
                }
                if finished.is_some() { self.check_job = None; }
            }
            ui.horizontal_wrapped(|ui| {
                let running = !dialogue && self.check_job.is_some();
                if super::worldcheck::action_button(ui, !self.files.is_empty() && !running, "Start").clicked() {
                    if dialogue {
                        let started = std::time::Instant::now();
                        finished = Some((super::pluginchecks::dialogue_conflicts(&self.files, active_only), started));
                    } else {
                        match super::pluginchecks::CheckJob::start(self.files.clone(), &self.assets, active_only) {
                            Ok(job) => {
                                self.check_job = Some(job);
                                issues = Issues::default();
                                ctx.data_mut(|d| {
                                    d.insert_temp(run_id, run_key);
                                    d.remove::<String>(report_id);
                                    d.remove::<Issues>(issues_id);
                                });
                                ctx.request_repaint();
                            }
                            Err(error) => self.log(format!("{} {error}", tl("Could not complete Check All."))),
                        }
                    }
                }
                if let Some((rows, started)) = finished {
                    issues = Issues::new(rows);
                    let mut report = format!("MFRCS {VERSION} · {}\n{} {}\n{} {}\n\n",
                        tl(title), tl("Check scope:"), tl(scope.label()), tl("Results:"), issues.len());
                    if let Some(active) = active_only {
                        report.push_str(&format!("{} {}\n\n", tl("Source file:"), self.files[active].name()));
                    }
                    for issue in issues.iter() {
                        report.push_str(&format!("{} · {} · {}\n", self.files[issue.file].name(), issue.kind, issue.text));
                    }
                    ctx.data_mut(|d| {
                        d.insert_temp(report_id, report);
                        d.insert_temp(issues_id, issues.clone());
                        d.insert_temp(run_id, run_key);
                    });
                    self.log(if super::i18n::is_ru() {
                        format!("Проверка: найдено {} замечаний за {:.1} с", issues.len(), started.elapsed().as_secs_f32())
                    } else {
                        format!("Check: {} issues found in {:.1} s", issues.len(), started.elapsed().as_secs_f32())
                    });
                }
                let report = ctx.data(|d| d.get_temp::<String>(report_id));
                if super::worldcheck::action_button(ui, report.is_some(), "Save report").clicked() {
                    if let Some(note) = report.as_deref().and_then(|r| super::worldcheck::save_text_report(title, r)) {
                        self.log(note);
                    }
                }
            });
            if !dialogue {
                let percent = if let Some(job) = &self.check_job {
                    job.percent()
                } else if ctx.data(|d| d.get_temp::<String>(report_id)).is_some() {
                    100
                } else { 0 };
                super::worldcheck::progress_with_counter(ui, percent as f32 / 100., format!("{percent}%"), "100%");
            }
            ui.separator();
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for i in issues.iter() { *counts.entry(i.kind).or_default() += 1; }
            ui.horizontal_wrapped(|ui| {
                for (k, n) in &counts {
                    let mut on = !hidden.contains(k);
                    if ui.checkbox(&mut on, format!("{k}: {n}")).changed() { if on { hidden.remove(k); } else { hidden.insert(k); } }
                }
            });
            ctx.data_mut(|d| d.insert_temp(hide_id, hidden.clone()));
            let shown: Vec<&Issue> = issues.iter().filter(|issue| !hidden.contains(issue.kind)).collect();
            let mut open = None;
            let n = shown.len();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, 20.0, n, |ui, range| {
                for k in range {
                    let it = shown[k];
                    let label = if scope == CheckScope::All {
                        format!("{} · {}: {}", self.files[it.file].name(), it.kind, it.text)
                    } else {
                        format!("{}: {}", it.kind, it.text)
                    };
                    let resp = ui.selectable_label(false, label);
                    if resp.double_clicked() { open = Some((it.file, it.rec)); }
                }
            });
            if let Some((f, r)) = open {
                if self.files[f].recs[r].tag == *b"SOUN" {
                    self.sound_req = Some((f, r));
                } else {
                    self.open_editor(f, r);
                }
            }
        });
    }

    pub fn tab_compare(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if w::mbtn(ui, (if super::i18n::is_ru() { "Выбрать файл для сравнения…" } else { "Choose a file to compare…" })).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Morrowind", &["esm", "esp"]).pick_file() {
                        let enc = if self.st.enc == "auto" { None } else { Some(self.st.enc.clone()) };
                        match PluginFile::open(&p.to_string_lossy(), enc.as_deref()) {
                            Ok(f) => { self.cmp_file = Some(f); self.cmp_rows.clear(); self.cmp_lines.clear(); self.cmp_sel = None; }
                            Err(e) => self.log((if super::i18n::is_ru() { format!("Ошибка: {e}") } else { format!("Error: {e}") })),
                        }
                    }
                }
                let others: Vec<usize> = (0..self.files.len()).filter(|&i| Some(i) != self.active).collect();
                if !others.is_empty() {
                    ui.menu_button((if super::i18n::is_ru() { "или взять из загруженных" } else { "or take one of the loaded files" }), |ui| {
                        for i in others {
                            if ui.button(self.files[i].name()).clicked() {
                                let src = &self.files[i];
                                match PluginFile::from_bytes(&src.path, src.bytes.to_vec(), Some(src.enc.name())) {
                                    Ok(f) => { self.cmp_file = Some(f); self.cmp_rows.clear(); self.cmp_lines.clear(); self.cmp_sel = None; }
                                    Err(e) => self.log((if super::i18n::is_ru() { format!("Ошибка: {e}") } else { format!("Error: {e}") })),
                                }
                                ui.close_menu();
                            }
                        }
                    });
                }
                if let Some(c) = &self.cmp_file { ui.label((if super::i18n::is_ru() { format!("Старый файл: {}", c.name()) } else { format!("Old file: {}", c.name()) })); }
                if w::mbtn_en(ui, self.cmp_file.is_some() && self.active.is_some(), (if super::i18n::is_ru() { "Сравнить с активным (с учётом правок в памяти)" } else { "Compare with the active one (including unsaved edits)" })).clicked() {
                    let a = self.active.unwrap();
                    self.cmp_rows = tools::compare(self.cmp_file.as_ref().unwrap(), &self.files[a]);
                    self.cmp_sel = None; self.cmp_lines.clear();
                    self.log((if super::i18n::is_ru() { format!("Сравнение: {} различий", self.cmp_rows.len()) } else { format!("Comparison: {} differences", self.cmp_rows.len()) }));
                }
            });
            ui.separator();
            let mut cnt: BTreeMap<&str, usize> = BTreeMap::new();
            for r in &self.cmp_rows { *cnt.entry(r.kind).or_default() += 1; }
            ui.horizontal(|ui| { for (k, n) in &cnt { ui.label(format!("{k}: {n}")); ui.separator(); } });
            let mut pick = None;
            let n = self.cmp_rows.len();
            ui.columns(2, |cols| {
                egui::ScrollArea::vertical().id_salt("cmp_l").auto_shrink([false, false]).show_rows(&mut cols[0], 20.0, n, |ui, range| {
                    for i in range {
                        let r = &self.cmp_rows[i];
                        if ui.selectable_label(self.cmp_sel == Some(i), format!("{} {} {}", r.kind, r.tag, r.id)).clicked() { pick = Some(i); }
                    }
                });
                egui::ScrollArea::vertical().id_salt("cmp_r").auto_shrink([false, false]).show(&mut cols[1], |ui| {
                    for l in &self.cmp_lines { ui.label(RichText::new(l).monospace()); }
                });
            });
            if let Some(i) = pick {
                self.cmp_sel = Some(i);
                self.cmp_lines.clear();
                let r = &self.cmp_rows[i];
                if let (Some(ia), Some(ib), Some(c), Some(a)) = (r.a, r.b, self.cmp_file.as_ref(), self.active) {
                    if let (Ok(va), Ok(vb)) = (c.record_json(ia), self.files[a].record_json(ib)) { tools::json_diff(&va, &vb, "", &mut self.cmp_lines); }
                } else { self.cmp_lines.push((if super::i18n::is_ru() { format!("запись {}", r.kind) } else { format!("record {}", r.kind) })); }
            }
        });
    }
}

// ---------- вспомогательное: справочники, списки, строки таблиц ----------
impl App {
    pub fn open_find(&mut self, ctx: &egui::Context) {
        if self.files.is_empty() || self.focus_open_form(ctx, |kind| matches!(kind, Kind::Find(_))) { return; }
        ctx.data_mut(|d| d.remove::<bool>(egui::Id::new("find_focus_done")));
        let last = self.find.as_ref().map(|f| f.id.clone()).unwrap_or_default();
        self.open_dlg("Find Object", [490.0, 150.0], Kind::Find(last));
    }

    pub fn open_dlg(&mut self, title: impl Into<String>, size: [f32; 2], kind: Kind) {
        let uid = self.next_uid; self.next_uid += 1;
        // у форм записей и окон-списков над формой есть полоска «Закрепить»; для остальных окон она не нужна
        let has_pin = kind.has_pin();
        let size = if has_pin && !matches!(kind, Kind::Rec(_)) { [size[0], size[1] + super::dialogs::PIN_H] } else { size };
        let pinned = has_pin && self.st.pin_default;
        self.pending.push(Dlg { max: None, uid, title: title.into(), open: true, size, kind, pinned, pin_sent: false, pos: None, emb_size: None });
    }

    pub fn close_rec_dlgs(&mut self) {
        for d in self.dlgs.iter_mut() { if matches!(d.kind, Kind::Rec(_)) { d.open = false; } }
        self.pending.retain(|d| !matches!(d.kind, Kind::Rec(_)));
    }

    /// отсортированный список ID записей нужных типов (из победителей всех файлов)
    pub fn ids(&mut self, tags: &[&[u8; 4]]) -> Rc<Vec<String>> {
        let key: String = tags.iter().map(|t| String::from_utf8_lossy(&t[..]).to_string()).collect::<Vec<_>>().join("+");
        if let Some(v) = self.idcache.get(&key) { return v.clone(); }
        let mut out: Vec<String> = vec![];
        for t in tags {
            if let Some(l) = self.by_type.get(*t) {
                for &(f, r) in l { let rec = &self.files[f].recs[r]; if !rec.deleted() && !rec.id.is_empty() { out.push(rec.id.clone()); } }
            }
        }
        out.sort_by_key(|s| s.to_lowercase());
        out.dedup();
        let rc = Rc::new(out);
        self.idcache.insert(key, rc.clone());
        rc
    }

    /// части тела для списков голов и причёсок NPC: нужный part, раса и пол (если для расы ничего нет — все части этого типа)
    pub fn body_parts(&mut self, part: &str, race: &str, female: bool) -> Rc<Vec<String>> {
        let key = (part.to_string(), race.to_lowercase(), female);
        if let Some(v) = self.bodycache.get(&key) { return v.clone(); }
        let (mut exact, mut all): (Vec<String>, Vec<String>) = (vec![], vec![]);
        if let Some(l) = self.by_type.get(b"BODY") {
            for &(f, r) in l {
                let rec = &self.files[f].recs[r];
                if rec.deleted() { continue; }
                let Ok(v) = self.files[f].record_json(r) else { continue };
                let g = |p: &str| v.pointer(p).and_then(|x| x.as_str()).unwrap_or("").to_string();
                if g("/data/part") != part || g("/data/bodypart_type") != "Skin" { continue; }
                all.push(rec.id.clone());
                if g("/race").to_lowercase() == key.1 && g("/data/flags").contains("FEMALE") == female { exact.push(rec.id.clone()); }
            }
        }
        let mut out = if exact.is_empty() { all } else { exact };
        out.sort_by_key(|s| s.to_lowercase());
        out.dedup();
        let rc = Rc::new(out);
        self.bodycache.insert(key, rc.clone());
        rc
    }

    /// ID (в нижнем регистре) -> название типа записи: предметы, существа и списки уровней (для колонки Type в списках содержимого)
    pub fn item_types(&mut self) -> Rc<HashMap<String, ItemKind>> {
        if let Some(t) = &self.typecache { return t.clone(); }
        let mut m = HashMap::new();
        for t in super::dialogs::ITEM_TAGS.iter().copied().chain([b"CREA", b"LEVC", b"NPC_"]) {
            if let Some(l) = self.by_type.get(t) {
                for &(f, r) in l { let rec = &self.files[f].recs[r]; if !rec.deleted() { m.insert(rec.id.to_lowercase(), ItemKind { title: type_title(t), tag: *t }); } }
            }
        }
        let rc = Rc::new(m);
        self.typecache = Some(rc.clone());
        rc
    }

    /// названия (GMST), звания фракций, число ссылок на объекты в ячейках
    pub fn refresh_lookups(&mut self) {
        let mut names = Names::default();
        if let Some(l) = self.by_type.get(b"GMST") {
            for &(f, r) in l {
                let rec = &self.files[f].recs[r];
                if !(rec.id.starts_with("sAttribute") || rec.id.starts_with("sSkill") || rec.id.starts_with("sSpecialization") || rec.id.starts_with("sEffect") || rec.id.starts_with("sRange") || rec.id.starts_with("sType") || rec.id.starts_with("sItemCast")) { continue; }
                if let Ok(v) = self.files[f].record_json(r) {
                    if let Some(s) = v.pointer("/value/data").and_then(|x| x.as_str()) { names.gmst.insert(rec.id.to_lowercase(), s.to_string()); }
                }
            }
        }
        self.names = names;
        let mut mc = HashMap::new();
        if let Some(l) = self.by_type.get(b"MGEF") {
            for &(f, r) in l {
                if let Ok(v) = self.files[f].record_json(r) {
                    if let Some(e) = v.pointer("/effect_id").and_then(|x| x.as_str()) { mc.insert(e.to_string(), v.pointer("/data/base_cost").and_then(|x| x.as_f64()).unwrap_or(0.0)); }
                }
            }
        }
        self.mgef_cost = mc;
        let mut ranks = HashMap::new();
        if let Some(l) = self.by_type.get(b"FACT") {
            for &(f, r) in l {
                if let Ok(v) = self.files[f].record_json(r) {
                    let rn: Vec<String> = v.get("rank_names").and_then(|x| x.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
                    ranks.insert(self.files[f].recs[r].id.to_lowercase(), rn);
                }
            }
        }
        self.ranks = ranks;
        self.recount_refs();
        self.rows.clear();
        self.names_dirty = false;
    }

    /// быстрое изменение Count после добавления и удаления объектов (полный пересчет по всем ячейкам занимает около секунды)
    pub fn recount_delta(&mut self, d: &[(String, i32)]) {
        for (id, n) in d {
            for m in [&mut self.counts, &mut self.cell_counts] {
                let e = m.entry(id.clone()).or_insert(0);
                *e = (*e as i64 + *n as i64).max(0) as u32;
            }
        }
    }

    /// сколько раз каждый объект стоит в ячейках: ссылки всех загруженных файлов, переопределения
    /// одной и той же ссылки (владелец + номер) считаются один раз, удаленные не считаются
    pub fn recount_refs(&mut self) {
        let mut refs: HashMap<(String, String, u32), Option<String>> = HashMap::new();
        for f in &self.files {
            let (masters, own) = (super::render::masters_of(f), f.name().to_lowercase());
            for (ri, rec) in f.recs.iter().enumerate().skip(1) {
                if rec.hidden || &rec.tag != b"CELL" { continue; }
                let Some(key) = super::r3edit::rec_cell_key(f, ri) else { continue };
                let key = format!("{key:?}");
                let raw = f.raw(ri);
                let mut q = 16;
                let mut cur: Option<(String, u32, Option<String>, bool)> = None;
                let mut flush = |cur: &mut Option<(String, u32, Option<String>, bool)>| {
                    if let Some((ow, ix, id, del)) = cur.take() { refs.insert((key.clone(), ow, ix), if del { None } else { id }); }
                };
                while q + 8 <= raw.len() {
                    let len = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
                    let t = &raw[q..q + 4];
                    let d = &raw[(q + 8).min(raw.len())..(q + 8 + len).min(raw.len())];
                    if t == b"FRMR" && d.len() >= 4 {
                        flush(&mut cur);
                        let v = u32::from_le_bytes(d[..4].try_into().unwrap());
                        let m = (v >> 24) as usize;
                        let ow = if m == 0 { own.clone() } else { masters.get(m - 1).cloned().unwrap_or_default() };
                        cur = Some((ow, v & 0x00FF_FFFF, None, false));
                    } else if let Some(c) = cur.as_mut() {
                        if t == b"NAME" {
                            let b = match d.iter().position(|&x| x == 0) { Some(p) => &d[..p], None => d };
                            c.2 = Some(f.enc.decode_without_bom_handling(b).0.to_lowercase());
                        } else if t == b"DELE" { c.3 = true; }
                    }
                    q += 8 + len;
                }
                flush(&mut cur);
            }
        }
        let refs_n = refs.len();
        let mut counts: HashMap<String, u32> = HashMap::new();
        for (_, id) in refs { if let Some(id) = id { *counts.entry(id).or_default() += 1; } }
        self.cell_counts = counts;
        self.recount_lists();
    }

    /// Count как в TES CS: к объектам в ячейках добавляются списки уровней (предметы INAM, существа CNAM), сундуки
    /// и инвентари NPC и существ (NPCO). Список уровней по умолчанию даёт 1, сколько бы раз объект в нём ни стоял
    /// (настройка count_list_entries = 1 считает каждую запись); сундук и инвентарь дают 1 на запись.
    /// Считаются итоговые версии записей (последний файл побеждает), удалённые не считаются
    pub fn recount_lists(&mut self) {
        let mut counts = self.cell_counts.clone();
        let each = self.st.lvl_each;
        for (tag, sub, skip, lvl) in [(b"LEVI", b"INAM", 0usize, true), (b"LEVC", b"CNAM", 0, true), (b"CONT", b"NPCO", 4, false), (b"NPC_", b"NPCO", 4, false), (b"CREA", b"NPCO", 4, false)] {
            let Some(l) = self.by_type.get(tag) else { continue };
            for &(f, r) in l {
                let file = &self.files[f];
                if file.recs[r].hidden || file.recs[r].deleted() { continue; }
                let mut seen: Vec<String> = vec![];
                for (t, d) in super::tools::subs_of(file.raw(r)) {
                    if t != sub || d.len() <= skip { continue; }
                    let d = &d[skip..];
                    let b = match d.iter().position(|&x| x == 0) { Some(p) => &d[..p], None => d };
                    if b.is_empty() { continue; }
                    let id = file.enc.decode_without_bom_handling(b).0.to_lowercase();
                    if !(lvl && each) { if seen.contains(&id) { continue; } seen.push(id.clone()); }
                    *counts.entry(id).or_default() += 1;
                }
            }
        }
        self.counts = counts;
    }

    /// ID предметов (нижний регистр) из записей INAM списка уровней
    fn leveled_entries(file: &PluginFile, ri: usize) -> Vec<String> {
        super::tools::subs_of(file.raw(ri)).into_iter().filter(|(t, _)| *t == b"INAM").map(|(_, d)| {
            let d = match d.iter().position(|&x| x == 0) { Some(p) => &d[..p], None => d };
            file.enc.decode_without_bom_handling(d).0.to_lowercase()
        }).collect()
    }

    /// виды предметов-победителей и содержимое списков-победителей (для фильтра Leveled Item)
    fn leveled_item_kinds(&self) -> (HashMap<String, String>, HashMap<String, Vec<String>>) {
        let gmst = |name: &str| -> Option<f32> {
            let (f, r) = self.find_winner(b"GMST", name)?;
            let file = &self.files[f];
            super::tools::subs_of(file.raw(r)).into_iter().find_map(|(t, d)| match t {
                b"INTV" => d.get(..4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32),
                b"FLTV" => d.get(..4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                _ => None,
            })
        };
        let mut weights = super::model_sets::ArmorWeights::default();
        for (i, name) in super::model_sets::ARMOR_WEIGHT_GMSTS.iter().enumerate() {
            if let Some(x) = gmst(name) { weights.base[i] = x; }
        }
        if let Some(x) = gmst("fLightMaxMod") { weights.light = x; }
        if let Some(x) = gmst("fMedMaxMod") { weights.medium = x; }
        let mut items: HashMap<String, String> = HashMap::new();
        for tag in [b"WEAP", b"ARMO", b"CLOT", b"BOOK", b"ALCH", b"INGR", b"MISC", b"LOCK", b"PROB", b"REPA", b"APPA", b"LIGH"] {
            for &(f, r) in self.by_type.get(tag).map(|l| &l[..]).unwrap_or(&[]) {
                let rec = &self.files[f].recs[r];
                if rec.deleted() { continue; }
                let key = rec.id.to_lowercase();
                if items.contains_key(&key) { continue; }
                let subs = super::tools::subs_of(self.files[f].raw(r));
                if let Some(kind) = super::model_sets::item_kind(tag, &subs, &weights) { items.insert(key, kind); }
            }
        }
        let mut lists: HashMap<String, Vec<String>> = HashMap::new();
        for &(f, r) in self.by_type.get(b"LEVI").map(|l| &l[..]).unwrap_or(&[]) {
            let rec = &self.files[f].recs[r];
            if rec.deleted() { continue; }
            lists.entry(rec.id.to_lowercase()).or_insert_with(|| Self::leveled_entries(&self.files[f], r));
        }
        (items, lists)
    }

    pub fn ensure_rows(&mut self, tag: [u8; 4]) {
        if self.rows.contains_key(&tag) { return; }
        let Some(ti) = self.tabs.iter().position(|t| t.tag == tag) else { return };
        let list = self.by_type.get(&tag).cloned().unwrap_or_default();
        let cx = columns::RowCx { names: &self.names, counts: &self.counts, ranks: &self.ranks };
        let mut rows = Vec::with_capacity(list.len());
        let item_kinds = if &tag == b"LEVI" { Some(self.leveled_item_kinds()) } else { None };
        for (fi, ri) in list {
            let rec = &self.files[fi].recs[ri];
            let v = self.files[fi].record_json(ri).unwrap_or(Value::Null);
            let modified = rec.state != State::Clean;
            let cells = columns::full_row(&self.tabs[ti], rec, &v, &cx, modified);
            let hay = cells.join("\u{1}").to_lowercase();
            let fo = row_fields(rec, &v, &self.names);
            let fl = fo.clone().map(|s| s.to_lowercase());
            let light_off = if &tag == b"LIGH" {
                v.pointer("/data/flags").and_then(Value::as_str).map(|flags|
                    flags.contains("OFF_BY_DEFAULT") || flags.strip_prefix("0x")
                        .and_then(|s| u32::from_str_radix(s, 16).ok()).is_some_and(|bits| bits & 0x20 != 0))
            } else { None };
            let model_type = match &tag {
                b"ARMO" => w::gs(&v, "/data/armor_type"),
                b"WEAP" => w::gs(&v, "/data/weapon_type"),
                b"CLOT" => w::gs(&v, "/data/clothing_type"),
                b"SPEL" => w::gs(&v, "/data/spell_type"),
                b"ENCH" => w::gs(&v, "/data/enchant_type"),
                b"CREA" => w::gs(&v, "/data/creature_type"),
                b"BODY" => format!("{}|{}", w::gs(&v, "/data/bodypart_type"), w::gs(&v, "/data/part")),
                b"LEVI" => item_kinds.as_ref().map(|(items, lists)| {
                    let entries = Self::leveled_entries(&self.files[fi], ri);
                    leveled_kinds(&entries, items, lists)
                }).unwrap_or_default(),
                _ => String::new(),
            }.to_ascii_lowercase();
            rows.push(RowData { fi, ri, cells, hay, modified, deleted: rec.deleted(), fo, fl, light_off, model_type });
        }
        // учителя: три лучших навыка NPC с услугой обучения (для фильтра Training Skills)
        if &tag == b"NPC_" {
            let trainers: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| { let s = self.files[r.fi].record_json(r.ri).map(|v| w::gs(&v, "/ai_data/services")).unwrap_or_default(); let t = s.trim(); if let Some(h) = t.strip_prefix("0x") { u32::from_str_radix(h, 16).map_or(false, |m| m & 0x4000 != 0) } else { t.contains("OFFERS_TRAINING") } }).map(|(i, _)| i).collect();
            for i in trainers {
                let (fi, ri) = (rows[i].fi, rows[i].ri);
                let Ok(v) = self.files[fi].record_json(ri) else { continue };
                let sk: Option<Vec<i64>> = match v.pointer("/data/stats/skills").and_then(|x| x.as_array()) { Some(a) if a.len() == 27 => Some(a.iter().map(|x| x.as_i64().unwrap_or(0)).collect()), _ => self.actor_calc(&v).map(|c| c.skills.iter().map(|&x| x as i64).collect()) };
                if let Some(sk) = sk {
                    let mut ix: Vec<usize> = (0..27).collect();
                    ix.sort_by(|&a, &b| sk[b].cmp(&sk[a]).then(a.cmp(&b)));
                    let t: Vec<String> = ix.iter().take(3).flat_map(|&k| { let n = self.names.skill(lookups::SKILLS[k]); if n == lookups::SKILLS[k] { vec![n] } else { vec![lookups::SKILLS[k].to_string(), n] } }).collect();
                    rows[i].fo[9] = t.join("\n"); rows[i].fl[9] = rows[i].fo[9].to_lowercase();
                }
            }
        }
        if let Some(&(c, asc)) = self.sort.get(&tag) { sort_rows(&mut rows, c, asc); }
        self.rows.insert(tag, rows);
    }

    pub fn ensure_vocab(&mut self, typ: &str, tag: [u8; 4]) {
        if self.vocab_done.contains(typ) { return; }
        self.vocab_done.insert(typ.to_string());
        let Some(list) = self.by_type.get(&tag) else { return };
        let step = (list.len() / 600).max(1);
        let vals: Vec<Value> = list.iter().step_by(step).filter_map(|&(f, r)| self.files[f].record_json(r).ok()).collect();
        editor::collect_vocab(&vals, typ, &mut self.vocab);
    }

    /// окно Dialogue с фильтром по ID актёра (кнопка Dialogue в формах NPC и существ)
    pub fn open_dialogue_for(&mut self, ctx: &egui::Context, id: &str) {
        // окно с фильтром по этому NPC уже открыто — поднимаем его, иначе новое окно (их может быть несколько, как в TES CS)
        let have = self.dl_views.iter().find(|(_, v)| v.dl.filter_for.eq_ignore_ascii_case(id)).map(|(k, _)| *k);
        match have {
            Some(uid) => { for d in self.dlgs.iter_mut().chain(self.pending.iter_mut()) { if d.uid == uid { d.open = true; ctx.data_mut(|dt| dt.remove::<u8>(egui::Id::new(("raised", d.uid)))); } } }
            None => { self.open_dialogue_win(Some(id), None); }
        }
        ctx.request_repaint();
    }

    /// открыть запись в «ее» окне: скрипт — в редакторе скриптов, реплику и тему — в окне Dialogue, остальное — в форме объекта
    pub fn open_any(&mut self, file: usize, rec: usize) {
        match &self.files[file].recs[rec].tag {
            b"SCPT" => { let id = self.files[file].recs[rec].id.clone(); self.open_script_id(&id); }
            b"INFO" | b"DIAL" => {
                // уже открытое окно Dialogue переходит к записи, иначе открывается новое
                // вызов из самого окна Dialogue: переходим в нем же
                if self.dl_uid != 0 { self.dl_goto(file, rec); return; }
                match self.dl_views.keys().max().copied() {
                    Some(u) => { self.with_dl(u, |a| a.dl_goto(file, rec)); self.raise_req.push(u); }
                    None => { self.open_dialogue_win(None, Some((file, rec))); }
                }
            }
            _ => self.open_editor(file, rec),
        }
    }

    /// редактор скриптов, открытый на этом скрипте (пустой ID — просто редактор)
    pub fn open_script_id(&mut self, id: &str) { self.script_req = Some(id.to_string()); }
    pub(super) fn do_script_req(&mut self, ctx: &egui::Context) {
        let Some(id) = self.script_req.take() else { return };
        let id = id.as_str();
        self.open_scripts();
        let lc = id.to_lowercase();
        let loc = if lc.is_empty() { None } else { self.find_winner(b"SCPT", &lc) };
        let ru = super::i18n::is_ru();
        let mut msg = None;
        for d in self.pending.iter_mut().chain(self.dlgs.iter_mut()) {
            if let Kind::Script(sw) = &mut d.kind {
                d.open = true; ctx.data_mut(|dt| dt.remove::<u8>(egui::Id::new(("raised", d.uid))));
                let Some(l) = loc else { if !lc.is_empty() { msg = Some(if ru { format!("Скрипт «{id}» не найден") } else { format!("Script «{id}» not found") }); } break };
                if sw.sel == Some(l) { break; }
                if sw.text != sw.orig { sw.msgs = vec![(0, (if ru { "Есть несохранённые изменения: сохрани скрипт (Script, Save) или отмени правки, потом выбирай другой." } else { "There are unsaved changes: save the script (Script, Save) or revert, then pick another one." }).into())]; break; }
                sw.filter.clear();
                sw.sel = Some(l);
                sw.text = self.files[l.0].record_json(l.1).ok().map(|v| super::widgets::gs(&v, "/text").replace("\r\n", "\n").replace('\r', "\n")).unwrap_or_default();
                sw.orig = sw.text.clone();
                sw.msgs.clear(); sw.err_line = None;
                ctx.data_mut(|dt| dt.insert_temp(egui::Id::new(("scrtab", "goto_sel")), 4u8));
                break;
            }
        }
        if let Some(m) = msg { self.log(m); }
    }

    /// запись-победитель по типу и ID (без учёта регистра)
    pub fn find_winner(&self, tag: &[u8; 4], id: &str) -> Option<(usize, usize)> {
        let key = id.to_lowercase();
        self.by_type.get(tag)?.iter().copied().find(|&(f, r)| {
            let rec = &self.files[f].recs[r];
            !rec.deleted() && if tag == b"DIAL" { rec.id == id } else { rec.id.to_lowercase() == key }
        })
    }

    /// отладка: шаг цикла открытия форм; имя шага пишется в журнал MFRCS_R3LOG
    pub fn form_cycle(&mut self, ctx: &egui::Context, sec: f64) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static STEP: AtomicUsize = AtomicUsize::new(0);
        let t = ctx.input(|i| i.time);
        let key = egui::Id::new("form_cycle_t");
        let last: f64 = ctx.data(|d| d.get_temp(key)).unwrap_or(t);
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
        if ctx.data(|d| d.get_temp::<f64>(key)).is_some() && t - last < sec { return; }
        ctx.data_mut(|d| d.insert_temp(key, t));
        let n = STEP.fetch_add(1, Ordering::Relaxed);
        for d in self.dlgs.iter_mut() { d.open = false; }
        self.pending.clear();
        self.data = None;
        let tabs: Vec<[u8; 4]> = self.tabs.iter().map(|t| t.tag).collect();
        let lks = [super::lists::LK::Race, super::lists::LK::Class, super::lists::LK::Birthsign, super::lists::LK::Faction, super::lists::LK::Region, super::lists::LK::Skill, super::lists::LK::Mgef, super::lists::LK::Sound, super::lists::LK::SoundGen];
        let name: String;
        if n < tabs.len() {
            let tag = tabs[n];
            let pick = self.by_type.get(&tag).and_then(|l| l.iter().copied().find(|&(f, r)| !self.files[f].recs[r].deleted() && !self.files[f].recs[r].name.is_empty()).or(l.first().copied()));
            if let Some((f, r)) = pick { self.open_editor(f, r); }
            name = String::from_utf8_lossy(&tag).to_string();
        } else {
            let k = n - tabs.len();
            if k < lks.len() { self.open_sel(lks[k]); name = format!("{:?}", lks[k].title()); }
            else {
                let k = k - lks.len();
                name = match k {
                    0 => { self.open_globals(); "Globals".into() }
                    1 => { self.open_gmst(); "GMST".into() }
                    2 => { self.open_starts(); "Starts".into() }
                    3 => { self.open_scripts(); "Scripts".into() }
                    4 => { if let Some((f, r)) = self.cell_list().into_iter().find(|&(f, r)| self.files[f].recs[r].extra.is_empty()) { self.open_cell_window(f, r); } "CellI".into() }
                    5 => { if let Some((f, r)) = self.cell_list().into_iter().find(|&(f, r)| !self.files[f].recs[r].extra.is_empty()) { self.open_cell_window(f, r); } "CellE".into() }
                    6 => { self.open_dlg("Go To Cell", [400.0, 150.0], Kind::GoTo(String::new())); "GoTo".into() }
                    7 => { self.open_tool(Kind::Layers, "Layers", [250.0, 400.0]); "Layers".into() }
                    8 => { self.open_dlg("Preferences", [1320.0, 870.0], Kind::Prefs); "Prefs".into() }
                    9 => { self.open_sr(); "SR".into() }
                    10 => { self.open_tool(Kind::Search, "Text Finder", [900.0, 700.0]); "Search".into() }
                    11 => { { self.open_dialogue_win(None, None); }; "Dialogue".into() }
                    12 => { self.open_data_files(); "Data".into() }
                    13 => { self.open_tool(Kind::Clean(tools::CleanWin::new()), "Clean Plugin", [760.0, 560.0]); "Clean".into() }
                    14 => { self.open_mfrjson(); "Mj".into() }
                    15 => { self.open_refnums(); "RefNums".into() }
                    16 => { self.open_esmesp(); "EsmEsp".into() }
                    17 => { self.open_refsync(); "RefSync".into() }
                    _ => "end".into(),
                };
            }
        }
        super::render::r3log(&format!("FORM {n} {name}"));
    }

    pub fn open_editor(&mut self, file: usize, rec: usize) {
        // у скриптов, реплик и тем своих форм нет: они открываются в редакторе скриптов и в окне Dialogue
        if matches!(&self.files[file].recs[rec].tag, b"SCPT" | b"INFO" | b"DIAL") { self.open_any(file, rec); return; }
        // звуки, расы, классы, фракции правятся в окне со списком: оно откроется на этой записи
        if super::lists::LK::of(&self.files[file].recs[rec].tag).is_some() { self.sound_req = Some((file, rec)); return; }
        for d in self.dlgs.iter_mut().chain(self.pending.iter_mut()) {
            if let Kind::Rec(e) = &d.kind { if e.rd.is_none() && e.file == file && e.rec == rec { d.open = true; return; } }
        }
        let tag = self.files[file].recs[rec].tag;
        match self.files[file].record_json(rec) {
            Ok(v) => {
                let typ = v.get("type").and_then(|x| x.as_str()).unwrap_or("").to_string();
                self.ensure_vocab(&typ, tag);
                let r = &self.files[file].recs[rec];
                let title = format!("{} — {}", type_title(&tag), tools::label(r));
                let size = super::dialogs::dialog_size(&tag);
                self.open_dlg(title, size, Kind::Rec(RecEd { file, rec, tag, orig: v.clone(), value: v, is_new: false, err: String::new(), sub: 0, rd: None }));
            }
            Err(e) => self.log((if super::i18n::is_ru() { format!("Не удалось прочитать запись: {e}") } else { format!("Failed to read the record: {e}") })),
        }
    }

    pub fn new_object(&mut self, tag: [u8; 4]) {
        let Some(a) = self.active_or_new() else { self.log((if super::i18n::is_ru() { "Нет активного файла: File → Data Files…" } else { "No active file: File → Data Files…" })); return };
        let Some(mut v) = template(&tag) else { self.log((if super::i18n::is_ru() { "Для этого типа создание пока не поддерживается" } else { "Creating this type is not supported yet" })); return };
        v["id"] = Value::String(String::new());
        let _ = a;
        let typ = v.get("type").and_then(|x| x.as_str()).unwrap_or("").to_string();
        self.ensure_vocab(&typ, tag);
        let size = super::dialogs::dialog_size(&tag);
        self.open_dlg(format!("New {}", type_title(&tag)), size, Kind::Rec(RecEd { file: a, rec: 0, tag, orig: v.clone(), value: v, is_new: true, err: String::new(), sub: 0, rd: None }));
    }

    /// вставить новую запись в активный файл
    pub fn insert_value(&mut self, tag: [u8; 4], v: Value) -> Result<(usize, usize), String> {
        let a = self.active_or_new().ok_or((if super::i18n::is_ru() { "нет активного файла" } else { "no active file" }))?;
        let anchor = self.anchor_for(a, &tag);
        let n = self.files[a].insert_new(anchor, v)?;
        self.undo.push(Undo { grp: self.undo_group, file: a, rec: n, snap: { let mut s = self.files[a].snap(n); s.hidden = true; s } });
        self.redo.clear();
        self.rebuild();
        Ok((a, n))
    }

    /// такой же ID уже есть у объекта другого типа, темы или скрипта: в игре это даёт ошибки, CS молчит.
    /// Первый раз возвращает предупреждение, при повторе того же ID пропускает
    pub fn dup_other_type(&mut self, id: &str, tag: &[u8; 4]) -> Option<String> {
        let lc = id.to_lowercase();
        if self.dup_warn == lc { self.dup_warn.clear(); return None; }
        const T: [&[u8; 4]; 22] = [b"ACTI", b"ALCH", b"APPA", b"ARMO", b"BOOK", b"CLOT", b"CONT", b"CREA", b"DOOR", b"INGR", b"LEVC", b"LEVI", b"LIGH", b"LOCK", b"MISC", b"NPC_", b"PROB", b"REPA", b"STAT", b"WEAP", b"SCPT", b"DIAL"];
        for t in T.iter() {
            if *t == tag { continue; }
            if self.win.contains_key(&(String::from_utf8_lossy(&t[..]).to_string(), lc.clone())) {
                self.dup_warn = lc;
                return Some((if super::i18n::is_ru() { format!("ID «{id}» уже есть у другого типа ({}): в игре из-за этого бывают ошибки. Чтобы создать всё равно, повтори то же действие.", type_title(t)) } else { format!("ID «{id}» already exists for another type ({}): this can cause errors in the game. To create it anyway, repeat the same action.", type_title(t)) }));
            }
        }
        None
    }

    /// «Save» в диалоге записи: как в CS, смена ID = новая запись, оригинал не трогается
    pub fn save_rec(&mut self, e: &mut RecEd) -> bool {
        // невидимые символы из Word и пробелы по краям ломают ID (CS их пропускает)
        let id: String = w::gs(&e.value, "/id").chars().map(|c| if matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}') { ' ' } else { c }).filter(|c| !matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}' | '\r' | '\n' | '\t')).collect::<String>().trim().to_string();
        if w::gs(&e.value, "/id") != id && e.tag != *b"INFO" { w::set(&mut e.value, "/id", Value::String(id.clone())); }
        let name = w::gs(&e.value, "/name");
        let tag = e.tag;
        let id_exempt = matches!(&tag, b"INFO" | b"DIAL");
        let n = id.chars().count();
        if id.is_empty() && !id_exempt { e.err = (if super::i18n::is_ru() { "Введи ID" } else { "Enter an ID" }).into(); return false; }
        if n > 31 && !id_exempt && tag != *b"CELL" { e.err = (if super::i18n::is_ru() { format!("ID длиннее 31 символа ({n}) — сохранить нельзя.") } else { format!("ID is longer than 31 characters ({n}): cannot save.") }); return false; }
        let nn = name.chars().count();
        if nn > 31 && !matches!(&tag, b"BOOK" | b"INFO") { e.err = (if super::i18n::is_ru() { format!("Имя длиннее 31 символа ({nn}) — сохранить нельзя.") } else { format!("Name is longer than 31 characters ({nn}): cannot save.") }); return false; }
        e.err.clear();
        let key = (String::from_utf8_lossy(&tag).to_string(), id.to_lowercase());
        let orig_id = w::gs(&e.orig, "/id");
        let as_new = e.is_new || !orig_id.eq_ignore_ascii_case(&id);
        // как в TES CS: при смене ID спрашиваем, создать копию с новым ID или переименовать объект без копии
        if as_new && !e.is_new && !matches!(&tag, b"CELL" | b"INFO" | b"DIAL" | b"LAND" | b"PGRD" | b"TES3") && !self.win.contains_key(&key) && self.dup_other_type(&id, &tag).is_none() {
            let ru = super::i18n::is_ru();
            let ans = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Info)
                .set_title(if ru { "Создать новый объект?" } else { "Create New Object?" })
                .set_description(if ru { format!("Старый ID: {orig_id}\nНовый ID: {id}\nТы изменил ID объекта.\n\nСоздать новый объект?\nДа: создать копию с новым ID, старый объект остаётся.\nНет: изменить ID самого объекта везде, где он используется.") } else { format!("Old ID: {orig_id}\nNew ID: {id}\nYou have changed the object ID.\n\nCreate a new object?\nYes: create a copy with the new ID, the old object stays.\nNo: change the ID of the object itself everywhere it is used.") })
                .set_buttons(rfd::MessageButtons::YesNo).show();
            if matches!(ans, rfd::MessageDialogResult::No) {
                let from = if e.sub == RENAME_LIST { super::idrename::RenameFrom::List } else { super::idrename::RenameFrom::Form };
                return match self.ask_rename(tag, e.file, e.rec, &orig_id, e.value.clone(), from) {
                    Ok(true) => {
                        if let Some((f, r)) = self.sel { e.file = f; e.rec = r; if let Ok(v) = self.files[f].record_json(r) { e.orig = v.clone(); e.value = v; } }
                        true
                    }
                    Ok(false) => { e.err = super::idrename::wait_text().into(); false }
                    Err(x) => { e.err = x; false }
                };
            }
        }
        if as_new {
            if self.win.contains_key(&key) { e.err = (if super::i18n::is_ru() { format!("Объект «{id}» уже существует.") } else { format!("Object «{id}» already exists.") }); return false; }
            if let Some(m) = self.dup_other_type(&id, &tag) { e.err = m; return false; }
            let mut v = e.value.clone();
            v["flags"] = Value::String(String::new());
            let ins = self.insert_value(tag, v);
            match ins {
                Ok((f, r)) => { e.file = f; e.rec = r; e.is_new = false; self.sel = Some((f, r)); self.status = (if super::i18n::is_ru() { format!("Создан объект «{id}»") } else { format!("Object «{id}» created") }); }
                Err(x) => { e.err = x; return false; }
            }
        } else {
            match self.edit_commit(e.file, e.rec, e.value.clone()) {
                Some((f, r)) => { e.file = f; e.rec = r; self.status = (if super::i18n::is_ru() { "Запись изменена (в файл — при сохранении)".to_string() } else { "Record changed (written to the file on save)".to_string() }); }
                None => { e.err = self.status.clone(); return false; }
            }
        }
        if matches!(&tag, b"GMST" | b"FACT" | b"MGEF" | b"SKIL") { self.refresh_lookups(); }
        if let Ok(nv) = self.files[e.file].record_json(e.rec) { e.orig = nv.clone(); e.value = nv; }
        true
    }
}

pub fn type_title(tag: &[u8; 4]) -> &'static str {
    tl(match &tag[..] {
        b"ACTI" => "Activator", b"APPA" => "Apparatus", b"ARMO" => "Armor", b"BODY" => "Body Part", b"BOOK" => "Book / Scroll", b"CLOT" => "Clothing", b"CONT" => "Container",
        b"DOOR" => "Door", b"INGR" => "Ingredient", b"LIGH" => "Light", b"LOCK" => "Lockpick", b"MISC" => "Misc Item", b"PROB" => "Probe", b"REPA" => "Repair Item",
        b"STAT" => "Static", b"WEAP" => "Weapon", b"NPC_" => "NPC", b"CREA" => "Creature", b"LEVC" => "Leveled Creature", b"SPEL" => "Spellmaking", b"ENCH" => "Enchanting",
        b"ALCH" => "Alchemy", b"LEVI" => "Leveled Item", b"RACE" => "Race", b"CLAS" => "Class", b"BSGN" => "Birthsign", b"FACT" => "Faction", b"REGN" => "Region",
        b"SOUN" => "Sound", b"SNDG" => "Sound Gen", b"SKIL" => "Skill", b"MGEF" => "Magic Effect", b"GMST" => "Game Setting", b"GLOB" => "Global", b"SCPT" => "Script",
        b"DIAL" => "Dialogue Topic", b"INFO" => "Dialogue Info", b"CELL" => "Cell", b"LTEX" => "Landscape Texture", b"SSCR" => "Start Script", _ => "Record",
    })
}

pub fn sort_rows(rows: &mut [RowData], c: usize, asc: bool) {
    rows.sort_by(|a, b| {
        let (x, y) = (&a.cells[c], &b.cells[c]);
        let ord = match (x.parse::<f64>(), y.parse::<f64>()) {
            (Ok(p), Ok(q)) => p.partial_cmp(&q).unwrap_or(std::cmp::Ordering::Equal),
            _ => x.to_lowercase().cmp(&y.to_lowercase()),
        };
        if asc { ord } else { ord.reverse() }
    });
}

pub fn state_color(st: State, deleted: bool, dark: bool) -> Color32 {
    if deleted { return Color32::from_rgb(160, 60, 50); }
    match st {
        State::New => if dark { Color32::from_rgb(120, 220, 120) } else { Color32::from_rgb(20, 130, 40) },
        State::Modified => if dark { Color32::from_rgb(240, 180, 70) } else { Color32::from_rgb(190, 110, 0) },
        _ => if dark { Color32::from_gray(230) } else { Color32::BLACK },
    }
}

// ---------- главный цикл ----------
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        frame_limit();
        self.r3.smoke = self.st.show_smoke;
        self.autotest(ctx);
        // отладка: MFRCS_SHOW=TAG[:id] открывает первую запись типа (или с данным ID) один раз
        if let Ok(t) = std::env::var("MFRCS_SHOW") {
            use std::sync::atomic::{AtomicU32, Ordering};
            static SF: AtomicU32 = AtomicU32::new(0);
            if !self.files.is_empty() && SF.fetch_add(1, Ordering::Relaxed) == 20 {
                let (tg, id) = t.split_once(':').map(|(a, b)| (a.to_string(), Some(b.to_lowercase()))).unwrap_or((t.clone(), None));
                let a = self.active.unwrap_or(0);
                let pos = self.files[a].recs.iter().position(|r| r.tag[..] == *tg.as_bytes() && id.as_ref().map(|i| r.id.to_lowercase() == *i).unwrap_or(true));
                if let Some(ri) = pos { self.open_editor(a, ri); }
            }
            ctx.request_repaint();
        }
        if let Ok(t) = std::env::var("MFRCS_WIN") {
            use std::sync::atomic::{AtomicU32, Ordering};
            static SW: AtomicU32 = AtomicU32::new(0);
            if !self.files.is_empty() && SW.fetch_add(1, Ordering::Relaxed) == 20 {
                use super::lists::LK;
                let lk = match t.as_str() { "Class" => LK::Class, "Birthsign" => LK::Birthsign, "Faction" => LK::Faction, "Skill" => LK::Skill, "Mgef" => LK::Mgef, "Region" => LK::Region, _ => LK::Race };
                self.open_sel(lk);
            }
            ctx.request_repaint();
        }
        if self.names_dirty && !self.files.is_empty() { self.refresh_lookups(); }
        self.global_keys(ctx, true);
        self.find_track();

        if ctx.input(|i| i.viewport().close_requested()) {
            // выходим сразу и целиком: открытые отдельные окна форм не должны задерживать закрытие программы
            if self.allow_close || !self.has_unsaved() { self.st.save(); std::process::exit(0); }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.quit_dialog = true;
        }
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
            let zoom = ctx.zoom_factor();
            let (w, h) = (r.width() * zoom, r.height() * zoom);
            if (w - self.st.win_w).abs() > 2.0 || (h - self.st.win_h).abs() > 2.0 { self.st.win_w = w; self.st.win_h = h; }
        }
        self.quit_ui(ctx);
        self.load_ask_ui(ctx);
        self.move_warn_ui(ctx);
        self.menu(ctx);
        if self.st.toolbar { self.toolbar(ctx); }
        self.update_title(ctx);
        if self.st.statusbar { self.status_bar(ctx); }
        if self.st.tiles && (self.st.obj_win || self.st.palette) { self.tiles.poll(ctx, self.assets.game.clone(), self.assets.paths.clone()); }
        self.desktop(ctx);
        self.show_dialogs(ctx);
        self.windows(ctx);
        self.object_palette(ctx);
        self.tiles.dispatch();
        if !self.st.sep_windows { self.dnd_update(ctx); }
        if !self.st.sep_windows { self.hover_preview(ctx); }
        // отдельные окна принадлежат главному: остаются над ним, но их можно унести на другой монитор
        // открытое меню или выпадающий список главного окна должны быть поверх отдельных окон:
        // на это время окна отвязываются от главного, а после закрытия привязываются обратно
        // открытое меню или выпадающий список главного окна: в отдельных окнах под ним вырезается дыра,
        // чтобы меню было видно и нажималось, а сами окна оставались на месте
        let mut holes: Vec<[i32; 4]> = vec![];
        if self.st.sep_windows && (self.menu_open || ctx.memory(|m| m.any_popup_open())) {
            let ppp = ctx.pixels_per_point();
            if let Some(ir) = ctx.input(|i| i.viewport().inner_rect) {
                ctx.memory(|m| for l in m.layer_ids() {
                    if (l.order == egui::Order::Foreground || l.order == egui::Order::Tooltip) && m.areas().is_visible(&l) {
                        if let Some(r) = m.area_rect(l.id) {
                            let r = r.translate(ir.min.to_vec2()).expand(2.0);
                            holes.push([(r.min.x * ppp).floor() as i32, (r.min.y * ppp).floor() as i32, (r.max.x * ppp).ceil() as i32, (r.max.y * ppp).ceil() as i32]);
                        }
                    }
                });
            }
        }
        holes.sort();
        if holes != self.menu_holes { hole_dialogs(&holes); self.menu_holes = holes; if !self.menu_holes.is_empty() { ctx.request_repaint(); } }
        if self.st.sep_windows && self.menu_holes.is_empty() && self.own_tick % 15 == 0 { own_dialogs(); }
    }
}

impl App {
    pub fn quit_ui(&mut self, ctx: &egui::Context) {
        if !self.quit_dialog { return; }
        let title = if super::i18n::is_ru() { "Несохранённые правки" } else { "Unsaved changes" };
        let sep = self.st.sep_windows;
        top_win(ctx, sep, "quit", title, egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]), 560.0, None, None, |ui| {
            ui.label((if super::i18n::is_ru() { "В активном файле есть изменения, которые ещё не сохранены." } else { "The active file has changes that are not saved yet." }));
            ui.horizontal(|ui| {
                if w::mbtn(ui, (if super::i18n::is_ru() { "Сохранить и выйти" } else { "Save and exit" })).clicked() && self.do_save(None) { self.allow_close = true; self.quit_dialog = false; ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close); }
                if w::mbtn(ui, (if super::i18n::is_ru() { "Выйти без сохранения" } else { "Exit without saving" })).clicked() { self.allow_close = true; self.quit_dialog = false; ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close); }
                if w::mbtn(ui, (if super::i18n::is_ru() { "Отмена" } else { "Cancel" })).clicked() { self.quit_dialog = false; }
            });
        });
    }

    /// общие клавиши редактора (Ctrl+S, Ctrl+Z, Ctrl+Y, Ctrl+F, Ctrl+H, F3, F2, Ctrl+D): работают и в главном окне, и в отдельных окнах Object Window, Render Window и Cell View
    pub fn global_keys(&mut self, ctx: &egui::Context, allow_dup: bool) {
        if self.fly_viewport() == Some(ctx.viewport_id()) { return; }
        let (save, find, dup, replace) = ctx.input(|i| (
            i.modifiers.command && i.key_pressed(Key::S),
            i.modifiers.command && i.key_pressed(Key::F),
            i.modifiers.command && i.key_pressed(Key::D),
            i.modifiers.command && !i.modifiers.shift && !i.modifiers.alt && i.key_pressed(Key::H)));
        if save { self.do_save(None); }
        if ctx.memory(|m| m.focused().is_none()) {
            let history = ctx.input_mut(|input| {
                let mut actions = Vec::new();
                input.events.retain(|event| {
                    let egui::Event::Key { key, pressed: true, repeat, modifiers, .. } = event else { return true };
                    if !modifiers.command || !matches!(key, Key::Z | Key::Y) { return true; }
                    if !repeat { actions.push(*key == Key::Y || modifiers.shift); }
                    false
                });
                actions
            });
            for redo in history {
                if redo { self.do_redo(); } else { self.do_undo(); }
            }
        }
        if allow_dup && dup && !ctx.data(|d| d.get_temp::<bool>(egui::Id::new("r3_hover")).unwrap_or(false)) { if let Some((f, r)) = self.sel { self.duplicate(f, r); } }
        if find { self.open_find(ctx); }
        // Ctrl+H — Search & Replace; в поле ввода egui понимает Ctrl+H как Backspace, там клавишу не перехватываем
        if replace && !self.files.is_empty() && ctx.memory(|m| m.focused().is_none()) { self.open_sr(); }
        let (f3, f2) = ctx.input(|i| (i.key_pressed(Key::F3) && !i.modifiers.any(), i.key_pressed(Key::F2) && !i.modifiers.any()));
        if f3 { self.find_step(true); }
        if f2 { self.find_step(false); }
    }

    /// перетаскивание записи из Object Window в списки форм (контейнер, списки уровней, инвентарь и заклинания NPC / существ)
    pub fn dnd_update(&mut self, ctx: &egui::Context) {
        let Some((id, tag)) = self.dnd.clone() else { return };
        // курсор: обычная стрелка (не «четыре стрелки»), рядом с ней карточка с названием; значок «+» - сюда можно бросить, «⊘» - нельзя
        let reg_now: Vec<(u64, egui::Rect, String, u8)> = ctx.data(|d| d.get_temp(egui::Id::new("drop_registry"))).unwrap_or_default();
        let all: Vec<(String, [u8; 4])> = std::iter::once((id.clone(), tag)).chain(self.dnd_more.iter().cloned()).collect();
        let over = ctx.pointer_latest_pos().and_then(|p| reg_now.iter().find(|r| r.1.contains(p)).map(|r| all.iter().any(|(_, t)| super::dialogs::drop_allowed(r.3, t))));
        ctx.set_cursor_icon(match over { Some(false) => egui::CursorIcon::NotAllowed, _ => egui::CursorIcon::Default });
        if let Some(p) = ctx.pointer_latest_pos() {
            egui::Area::new(egui::Id::new("dnd_ghost")).order(egui::Order::Tooltip).fixed_pos(p + egui::vec2(16.0, 18.0)).interactable(false).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let badge = match over { Some(true) => "+  ", Some(false) => "\u{2298}  ", None => "" };
                    if all.len() > 1 { ui.label(format!("{}{} ({} {})", badge, id, if super::i18n::is_ru() { "и еще" } else { "and" }, all.len() - 1)); }
                    else { ui.label(format!("{}{} — {}", badge, id, type_title(&tag))); }
                });
            });
        }
        if ctx.input(|i| i.pointer.any_released()) {
            self.dnd = None;
            self.dnd_more.clear();
            // положение курсора на экране: при отпускании кнопки за пределами окна egui его уже не знает, берём у системы
            let ppp = ctx.pixels_per_point();
            let inner = ctx.input(|i| i.viewport().inner_rect);
            let pos = ctx.input(|i| i.pointer.latest_pos());
            let g = match cursor_screen() {
                Some((cx, cy)) => egui::pos2(cx / ppp, cy / ppp),
                None => { let (Some(inner), Some(pos)) = (inner, pos) else { return }; inner.min + pos.to_vec2() }
            };
            if std::env::var("MFRCS_DNDLOG").is_ok() { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("dnd.log") { let _ = writeln!(f, "release g={g:?} inner={inner:?} pos={pos:?} ppp={ppp}"); } }
            let reg: Vec<(u64, egui::Rect, String, u8)> = ctx.data(|d| d.get_temp(egui::Id::new("drop_registry"))).unwrap_or_default();
            // отдельные окна: окно рендера в своем окне Windows, бросок передается ему (формы поверх рендера важнее)
            if self.st.palette && self.palette_target.is_some_and(|(area, layer)| {
                area.contains(g) && layer.is_none_or(|expected| pos.and_then(|p| ctx.layer_id_at(p)) == Some(expected))
            }) {
                self.add_palette_items(all);
                ctx.request_repaint_of(egui::ViewportId::ROOT);
                return;
            }
            if self.st.sep_windows && !reg.iter().any(|r| r.1.contains(g)) {
                if let Some((rs, org)) = self.render_scr { if rs.contains(g) { self.r3_drop = Some((g - org, (id.clone(), tag), all[1..].to_vec())); ctx.request_repaint_of(egui::ViewportId::from_hash_of(("mfrcs_main", 1usize, self.layout_gen))); } }
            }
            for (uid, rc, path, kind) in reg {
                if !rc.contains(g) { continue; }
                for (id, tag) in &all {
                    if super::dialogs::drop_allowed(kind, tag) { self.drops.push((uid, path.clone(), kind, id.clone())); ctx.request_repaint_of(egui::ViewportId::from_hash_of(("mfrcs_dlg", uid))); }
                    else { self.log(format!("{}: {}", id, tl("this object type cannot be added to that list"))); }
                }
                break;
            }
        }
        ctx.request_repaint();
    }

    pub fn show_dialogs(&mut self, ctx: &egui::Context) {
        // раз в 15 кадров привязываем новые окна форм к главному (уже привязанные пропускаются)
        self.own_tick = self.own_tick.wrapping_add(1);
        // формы без «Закрепить» — обычные окна: выбор другого окна редактора поднимает его над формой, как в CS
        let _ = own_dialogs;
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("drop_registry"), Vec::<(u64, egui::Rect, String, u8)>::new()));
        let mut dlgs = std::mem::take(&mut self.dlgs);
        // верхняя из встроенных форм (Esc закрывает только её, даже если Object Window сверху)
        let top_form: Option<egui::Id> = {
            let wids: Vec<egui::Id> = dlgs.iter().filter(|d| !matches!(d.kind, Kind::Checks(_) | Kind::Compare)).map(|d| egui::Id::new(("emb", d.uid, matches!(d.kind, Kind::Land) && self.r3.ls.show_preview, ctx.data(|dt| dt.get_temp::<u32>(egui::Id::new(("lay_gen", d.uid)))).unwrap_or(0)))).collect();
            ctx.memory(|m| {
                let ls: Vec<egui::LayerId> = m.layer_ids().filter(|l| matches!(l.order, egui::Order::Middle | egui::Order::Foreground) && wids.contains(&l.id)).collect();
                ls.iter().rev().find(|l| l.order == egui::Order::Foreground).or(ls.last()).map(|l| l.id)
            })
        };
        let root_origin = ctx.input(|i| i.viewport().inner_rect).map(|r| r.min);
        let form_area = ctx.available_rect();
        // закреплённые формы рисуются последними и каждый кадр поднимаются наверх: то же самое окно, та же шапка, просто спереди
        let mut order: Vec<usize> = (0..dlgs.len()).collect();
        order.sort_by_key(|&i| dlgs[i].pinned);
        for i in order {
            let d = &mut dlgs[i];
            if d.pinned && !matches!(d.kind, Kind::Checks(_) | Kind::Compare) { let g: u32 = ctx.data(|dt| dt.get_temp(egui::Id::new(("lay_gen", d.uid)))).unwrap_or(0); ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, egui::Id::new(("emb", d.uid, matches!(d.kind, Kind::Land) && self.r3.ls.show_preview, g)))); }
            let vid = egui::ViewportId::from_hash_of(("mfrcs_dlg", d.uid));
            // отдельное окно формы, свернутое треугольником в узкую плашку (как встроенное окно egui)
            let col: Option<egui::Vec2> = ctx.data(|dt| dt.get_temp(egui::Id::new(("os_col", d.uid))));
            let strip = super::dialogs::PIN_H + 12.0;
            let mut builder = egui::ViewportBuilder::default().with_title(super::i18n::tld(&d.title)).with_inner_size(match col { Some(c) => [c.x, strip], None => d.emb_size.filter(|_| d.pinned).map(|v| [v.x, v.y]).unwrap_or(d.size) }).with_min_inner_size(if col.is_some() { [200.0, strip] } else if matches!(d.kind, Kind::Prefs) { [360.0, 260.0] } else if matches!(d.kind, Kind::Find(_)) { [300.0, 120.0] } else { [360.0, 220.0] }).with_resizable(true);
            // «закрепить» не двигает форму: окно ОС появляется там, где стояла встроенная
            if let Some(i) = app_icon() { builder = builder.with_icon(i); }
            // формы без «Закрепить» живут внутри главного окна и делят с Object Window / Render Window / Cell View один порядок наложения, как MDI в TES CS;
            // закреплённые — отдельные окна ОС поверх всего. Окна на панелях ctx (ячейки, поиск, проверки, сравнение) остаются отдельными
            let embed = !matches!(d.kind, Kind::Checks(_) | Kind::Compare) && !self.st.sep_windows;
            // отдельные окна: форма открывается там, где открылась бы внутри главного окна, дальше ее двигает пользователь
            if !embed {
                let pk = egui::Id::new(("npos", d.uid));
                let np: egui::Pos2 = ctx.data(|dt| dt.get_temp(pk)).unwrap_or_else(|| {
                    let pos = d.pos.unwrap_or_else(|| form_start_pos(self.st.center_forms, form_area, d.size, d.uid));
                    root_origin.unwrap_or(egui::Pos2::ZERO) + pos.to_vec2()
                });
                ctx.data_mut(|dt| dt.insert_temp(pk, np));
                if !matches!(d.kind, Kind::Checks(_) | Kind::Compare) { builder = builder.with_position(np); }
            }
            ctx.set_embed_viewports(embed);
            ctx.show_viewport_immediate(vid, builder, |ctx, class| {
                let emb = class == egui::ViewportClass::Embedded;
                if !emb { menu_note(ctx); }
                if !emb && ctx.input(|i| i.viewport().close_requested()) {
                    let mut dirty = false;
                    if let Kind::Rec(e) = &mut d.kind { if let Some(rd) = e.rd.as_mut() { if rd.dirty() { rd.ask_close = true; dirty = true; } } }
                    if dirty { ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose); } else { d.open = false; }
                }
                if !emb && (d.pinned != d.pin_sent) {
                    // «закрепить»: форма всегда поверх остальных окон
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if d.pinned { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
                    d.pin_sent = d.pinned;
                }
                if emb {
                    // Landscape Edit Settings: правая часть с текстурой открывается и закрывается кнопкой Show Preview, ширина окна меняется вместе с ней
                    let lp = matches!(d.kind, Kind::Land) && self.r3.ls.show_preview;
                    let lp_key = egui::Id::new(("land_prev", d.uid));
                    if matches!(d.kind, Kind::Land) {
                        let prev = ctx.data(|dt| dt.get_temp::<bool>(lp_key));
                        if prev.map_or(false, |p| p != lp) {
                            let h = d.emb_size.map(|v| v.y).unwrap_or(d.size[1]); d.emb_size = Some(egui::vec2(h * if lp { 1210.0 / 830.0 } else { 740.0 / 830.0 }, h));
                            // ширина формы меняется: прежний предел размера (с превью или без) больше не годится, окно заново подгоняется по форме
                            ctx.data_mut(|dt| { dt.remove::<egui::Vec2>(egui::Id::new(("lay_need", d.uid))); dt.remove::<bool>(egui::Id::new(("lay_sized", d.uid))); });
                        }
                        ctx.data_mut(|dt| dt.insert_temp(lp_key, lp));
                    }
                    // окно подгоняется под форму: при первом открытии — ровно по размеру, при котором шрифт читаем (без пустого места),
                    // и меньше этого размера его не сделать; если форма потом потребует больше (другая вкладка), окно подрастет
                    // окно никогда не больше экрана: на 1080p большие формы не уходят за нижний край
                    let scr = ctx.screen_rect();
                    let maxs = (scr.size() - egui::vec2(16.0, 70.0)).max(egui::vec2(300.0, 200.0));
                    let need: Option<egui::Vec2> = ctx.data(|dt| dt.get_temp::<egui::Vec2>(egui::Id::new(("lay_need", d.uid)))).map(|n| n.min(maxs));
                    let gen_key = egui::Id::new(("lay_gen", d.uid));
                    let mut gen: u32 = ctx.data(|dt| dt.get_temp(gen_key)).unwrap_or(0);
                    let mut recenter = false;
                    if let Some(n) = need {
                        let cur = d.emb_size.unwrap_or(egui::vec2(d.size[0], d.size[1]));
                        let sized = ctx.data(|dt| dt.get_temp::<bool>(egui::Id::new(("lay_sized", d.uid)))).unwrap_or(false);
                        if !sized || cur.x + 1.0 < n.x || cur.y + 1.0 < n.y {
                            let ns = if sized { cur.max(n) } else { n };
                            recenter = self.st.center_forms && gen == 0 && !sized;
                            d.emb_size = Some(ns);
                            d.size = [ns.x, ns.y];
                            gen += 1;
                            ctx.data_mut(|dt| { dt.insert_temp(gen_key, gen); dt.insert_temp(egui::Id::new(("lay_sized", d.uid)), true); });
                        }
                    }
                    let wid = egui::Id::new(("emb", d.uid, lp, gen));
                    let is_top = top_form.map(|t| t == wid).unwrap_or(true);
                    ctx.data_mut(|dt| dt.insert_temp(egui::Id::new("dlg_is_top"), is_top));
                    d.pin_sent = false;
                    let mut open = true;
                    let dsize = { let v = d.emb_size.map(|v| [v.x, v.y]).unwrap_or(d.size); [v[0].min(maxs.x), v[1].min(maxs.y)] };
                    let dpos = { let p = d.pos.filter(|_| !recenter).unwrap_or_else(|| form_start_pos(self.st.center_forms, form_area, dsize, d.uid)); egui::pos2(p.x.min(scr.right() - dsize[0] - 12.0).max(scr.left()), p.y.min(scr.bottom() - dsize[1] - 44.0).max(scr.top() + 24.0)) };
                    let ord = if matches!(d.kind, Kind::HlRep(_) | Kind::PgDlg(_) | Kind::AiData(_)) { egui::Order::Foreground } else { egui::Order::Middle };
                    let resp = egui::Window::new(super::i18n::tld(&d.title)).id(wid).order(ord).open(&mut open).default_size(dsize).default_pos(dpos).min_size({ let m: [f32; 2] = if matches!(d.kind, Kind::Prefs) { [360.0, 260.0] } else if matches!(d.kind, Kind::Find(_)) { [300.0, 120.0] } else if matches!(d.kind, Kind::Layers) { [180.0, 200.0] } else if matches!(d.kind, Kind::GoTo(_)) { [320.0, 140.0] } else { [360.0, 220.0] }; need.map_or(m, |n| [n.x.max(m[0]), n.y.max(m[1])]) }).resizable(true).constrain_to(super::mainwin::loose_area(ctx, egui::Id::new(("loosed", d.uid)), ctx.screen_rect()));
                    // окно Dialogue можно развернуть на всю рабочую область (кнопка рядом с крестиком, как в TES CS)
                    let can_max = matches!(d.kind, Kind::Dialogue);
                    let work_area = ctx.available_rect().shrink(2.0);
                    // fixed_rect задает положение окна и размер содержимого: рамка и заголовок (замер прошлого кадра) вычитаются
                    let chrome: egui::Vec2 = ctx.data(|dt| dt.get_temp(egui::Id::new(("chrome", d.uid)))).unwrap_or(egui::vec2(16.0, 52.0));
                    let resp = if can_max && d.max.is_some() { resp.fixed_rect(egui::Rect::from_min_size(work_area.min, (work_area.size() - chrome).max(egui::vec2(300.0, 200.0)))) } else { resp };
                    let mut geo_keep = can_max && d.max.is_some();
                    let ctop_key = egui::Id::new(("content_top", d.uid));
                    let resp = resp.show(ctx, |ui0| {
                        ctx.data_mut(|dt| dt.insert_temp(ctop_key, ui0.max_rect().top()));
                        ctx.data_mut(|dt| dt.insert_temp(egui::Id::new(("csize", d.uid)), ui0.max_rect().size()));
                        self.dlg_shell(ctx, ui0, d);
                    });
                    let expanded = egui::collapsing_header::CollapsingState::load(ctx, wid.with("collapsing"))
                        .is_none_or(|state| state.is_open() && state.openness(ctx) >= 1.0);
                    if let Some(r) = resp.as_ref().filter(|r| can_max && expanded && r.inner.is_some()) {
                        let outer = r.response.rect;
                        if let Some(cs) = ctx.data(|dt| dt.get_temp::<egui::Vec2>(egui::Id::new(("csize", d.uid)))) { ctx.data_mut(|dt| dt.insert_temp(egui::Id::new(("chrome", d.uid)), (outer.size() - cs).max(egui::Vec2::ZERO))); }
                        let ctop: f32 = ctx.data(|dt| dt.get_temp(ctop_key)).unwrap_or(outer.top() + 30.0);
                        let th = (ctop - outer.top() - 6.0).clamp(18.0, 60.0);
                        let bs = (th - 6.0).clamp(14.0, 26.0);
                        let c = egui::pos2(outer.right() - th * 1.75 - 4.0, outer.top() + th / 2.0 + 1.0);
                        let br = egui::Rect::from_center_size(c, egui::vec2(bs, bs));
                        let mut bu = egui::Ui::new(ctx.clone(), egui::Id::new(("maxbtn", d.uid)), egui::UiBuilder::new().layer_id(r.response.layer_id).max_rect(br));
                        let b = bu.interact(br, egui::Id::new(("maxbtn_i", d.uid)), egui::Sense::click());
                        let col = if b.hovered() { bu.visuals().strong_text_color() } else { bu.visuals().text_color() };
                        if b.hovered() { bu.painter().rect_filled(br, 2.0, bu.visuals().widgets.hovered.weak_bg_fill); }
                        let st = egui::Stroke::new(1.2, col);
                        let k = bs * 0.28;
                        if d.max.is_some() {
                            // «восстановить»: два квадрата со сдвигом
                            let a = egui::Rect::from_center_size(c + egui::vec2(-1.5, 1.5), egui::vec2(k * 2.0 - 2.0, k * 2.0 - 2.0));
                            let b2 = a.translate(egui::vec2(3.0, -3.0));
                            bu.painter().rect_stroke(b2, 0.0, st, egui::StrokeKind::Middle);
                            bu.painter().rect_filled(a, 0.0, bu.visuals().window_fill);
                            bu.painter().rect_stroke(a, 0.0, st, egui::StrokeKind::Middle);
                        } else {
                            bu.painter().rect_stroke(egui::Rect::from_center_size(c, egui::vec2(k * 2.0, k * 2.0)), 0.0, st, egui::StrokeKind::Middle);
                        }
                        let b = b.on_hover_text(if d.max.is_some() { tl("Restore") } else { tl("Maximize") });
                        if b.clicked() {
                            match d.max.take() {
                                Some(old) => {
                                    // прежние положение и размер; новое состояние окна, чтобы egui взял их как начальные
                                    d.pos = Some(old.min); d.emb_size = Some(old.size() - egui::vec2(0.0, 30.0)); d.size = [old.width(), old.height() - 30.0];
                                    ctx.data_mut(|dt| { let g: u32 = dt.get_temp(gen_key).unwrap_or(0); dt.insert_temp(gen_key, g + 1); });
                                    geo_keep = true;
                                }
                                None => { d.max = Some(outer); geo_keep = true; }
                            }
                            ctx.request_repaint();
                        }
                    }
                    if let Some(r) = &resp { ctx.data_mut(|dt| dt.insert_temp(egui::Id::new(("loosed", d.uid)), r.response.rect.size())); }
                    // только что открытая форма встает поверх остальных (первые кадры)
                    let rk = egui::Id::new(("raised", d.uid));
                    let cnt = ctx.data(|dt| dt.get_temp::<u8>(rk)).unwrap_or(0);
                    if cnt < 3 { ctx.move_to_top(egui::LayerId::new(ord, wid)); ctx.data_mut(|dt| dt.insert_temp(rk, cnt + 1)); ctx.request_repaint(); }
                    // свернутая форма (кнопка-треугольник в шапке) и форма во время анимации сворачивания запоминают только положение: размер остается развернутым, иначе форма «разворачивалась» обратно
                    if let Some(r) = resp { if !geo_keep { d.pos = Some(r.response.rect.min); if r.inner.is_some() && expanded { d.emb_size = Some(r.response.rect.size() - egui::vec2(0.0, 30.0)); } } }
                    if !open { if let Kind::Rec(e) = &mut d.kind { if let Some(rd) = e.rd.as_mut() { if rd.dirty() { rd.ask_close = true; open = true; } } } }
                    if !open { if let Kind::PgDlg(p) = &mut d.kind { if self.r3.pg_edit { if self.r3.pg_dirty.is_empty() { self.pg_stop(false); } else { p.ask = true; open = true; } } } }
                    if !open && matches!(d.kind, Kind::Dialogue) && !self.with_dl(d.uid, |app| app.dl_flush()) { open = true; }
                    d.open = open && d.open;
                    ctx.data_mut(|dt| dt.insert_temp(egui::Id::new("dlg_is_top"), true));
                } else if d.kind.has_pin() {
                    // закреплённая форма выглядит ровно как встроенная: тот же отступ, та же полоска «Закрепить»
                    let fill = ctx.style().visuals.window_fill;
                    egui::CentralPanel::default().frame(egui::Frame::none().fill(fill).inner_margin(egui::Margin::same(6))).show(ctx, |ui0| { self.dlg_shell(ctx, ui0, d); });
                } else {
                    self.draw_dlg(ctx, None, d);
                }
            });
        }
        ctx.set_embed_viewports(false);
        for d in dlgs.iter().filter(|d| !d.open) {
            if let Kind::AiData(ai) = &d.kind { self.clear_ai_travel(ai.parent); }
        }
        dlgs.retain(|d| d.open);
        if !dlgs.iter().any(|d| matches!(d.kind, Kind::Checks(false))) {
            self.check_job = None;
        }
        self.dlgs = dlgs;
        let mut p = std::mem::take(&mut self.pending);
        self.dlgs.append(&mut p);
        if !self.r3.ownership.is_empty() && !self.dlgs.iter().any(|d| d.open && matches!(d.kind, Kind::Ownership(_))) {
            self.r3.ownership.clear();
            ctx.request_repaint();
        }
        // отложенные запросы выполняются после кадра: без явной перерисовки окно появлялось только при следующем движении мыши
        if self.script_req.is_some() || !self.raise_req.is_empty() { ctx.request_repaint(); }
        self.do_script_req(ctx);
        if let Some(target) = self.sound_req.take() { self.show_sound_record(ctx, target); }
        for uid in std::mem::take(&mut self.raise_req) {
            let Some(d) = self.dlgs.iter_mut().find(|d| d.uid == uid) else { continue };
            d.open = true;
            if self.st.sep_windows || matches!(d.kind, Kind::Checks(_) | Kind::Compare) {
                let viewport = egui::ViewportId::from_hash_of(("mfrcs_dlg", uid));
                ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
            } else {
                ctx.data_mut(|dt| dt.remove::<u8>(egui::Id::new(("raised", uid))));
            }
        }
        // закрытые окна Dialogue: их состояния больше не нужны
        if !self.dl_views.is_empty() {
            let live: std::collections::HashSet<u64> = self.dlgs.iter().filter(|d| matches!(d.kind, Kind::Dialogue)).map(|d| d.uid).collect();
            self.dl_views.retain(|k, _| live.contains(k));
        }
    }

    /// общая оболочка формы: и во встроенном окне, и в закреплённом окне ОС содержимое строится одинаково
    fn dlg_shell(&mut self, ctx: &egui::Context, ui0: &mut egui::Ui, d: &mut Dlg) {
        // содержимое строго в границах окна: форма подгоняется под окно, а не окно под форму (иначе оно растёт каждый кадр)
        let avail = ui0.available_size();
        let (rc, _) = ui0.allocate_exact_size(avail, egui::Sense::hover());
        let mut cu = ui0.new_child(egui::UiBuilder::new().max_rect(rc).layout(egui::Layout::top_down(egui::Align::LEFT)));
        cu.set_clip_rect(rc.intersect(ui0.clip_rect()));
        let ui = &mut cu;
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        if d.kind.has_pin() {
            // в отдельном окне Windows нет заголовка egui с треугольником: треугольник сворачивания в плашку стоит слева в полоске «Закрепить»
            let os = ctx.viewport_id() != egui::ViewportId::ROOT;
            let colk = egui::Id::new(("os_col", d.uid));
            let collapsed = os && ctx.data(|dt| dt.get_temp::<egui::Vec2>(colk)).is_some();
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), super::dialogs::PIN_H), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(24.0);
                ui.checkbox(&mut d.pinned, RichText::new(tl("Pin")).small()).on_hover_text(tl("Keep this window on top of the others"));
                if os {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add_space(2.0);
                        let (_, r) = ui.allocate_exact_size(egui::vec2(super::dialogs::PIN_H, super::dialogs::PIN_H), egui::Sense::click());
                        egui::collapsing_header::paint_default_icon(ui, if collapsed { 0.0 } else { 1.0 }, &r);
                        if r.clicked() {
                            if collapsed {
                                if let Some(sv) = ctx.data(|dt| dt.get_temp::<egui::Vec2>(colk)) { d.size = [sv.x, sv.y]; if d.pinned { d.emb_size = Some(sv); } }
                                ctx.data_mut(|dt| dt.remove::<egui::Vec2>(colk));
                            } else if let Some(ir) = ctx.input(|i| i.viewport().inner_rect) {
                                ctx.data_mut(|dt| dt.insert_temp(colk, ir.size()));
                            }
                            ctx.request_repaint();
                        }
                    });
                }
            });
            if collapsed { return; }
        }
        super::dialogs::LAY_NEED.with(|c| c.set(None));
        self.draw_dlg(ctx, Some(ui), d);
        // самый маленький размер окна, при котором шрифт формы читаем: запоминается и становится пределом уменьшения окна
        if let Some((lay, need)) = super::dialogs::LAY_NEED.with(|c| c.take()) {
            let extra = (rc.size() - lay).max(egui::Vec2::ZERO);
            let want = (need + extra).ceil();
            ctx.data_mut(|dt| dt.insert_temp(egui::Id::new(("lay_need", d.uid)), want));
        }
    }

    pub fn draw_dlg(&mut self, ctx: &egui::Context, emb: Option<&mut egui::Ui>, d: &mut Dlg) {
        if matches!(d.kind, Kind::Checks(_) | Kind::WorldCheck(_))
            && (emb.is_none() || ctx.data(|data| data.get_temp::<bool>(egui::Id::new("dlg_is_top"))).unwrap_or(true))
            && !ctx.memory(|memory| memory.any_popup_open())
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            d.open = false;
            return;
        }
        // панельные окна рисуют сами; остальные — внутри CentralPanel
        let mut emb = emb;
        match &mut d.kind {
            Kind::Dialogue if emb.is_some() => {
                if let Some(ui) = emb {
                    self.with_dl(d.uid, |app| {
                        // Esc во время переименования темы отменяет только переименование
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape)) && app.dl.rename.is_none() && app.dl.new_topic.is_none() && ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new("dlg_is_top"))).unwrap_or(true) && !ui.memory(|m| m.any_popup_open());
                        if app.dialogue_ui(ui) || esc { d.open = !app.dl_flush(); }
                    });
                }
                return;
            }
            Kind::Dialogue => {
                let mut close = false;
                self.with_dl(d.uid, |app| {
                    egui::CentralPanel::default().frame(egui::Frame::none().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin::same(2))).show(ctx, |ui| { close = app.dialogue_ui(ui); });
                    if ctx.input(|i| i.viewport().close_requested()) && !app.dl_flush() { ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose); close = false; }
                });
                if close { d.open = false; }
                return;
            }
            Kind::Checks(dialogue) => { self.tab_checks(ctx, *dialogue); return; }
            Kind::Compare => { self.tab_compare(ctx); return; }
            _ => {}
        }
        let mut body = |this: &mut App, ui: &mut egui::Ui, d: &mut Dlg| {
            ui.push_id(d.uid, |ui| this.dlg_body(ui, d));
        };
        match emb {
            Some(ui) => body(self, ui, d),
            None => {
                // «Закрепить» живёт в собственной полоске над формой: отступ от краёв окна и ничего не перекрывает
                if d.kind.has_pin() {
                    egui::TopBottomPanel::top(egui::Id::new(("pinbar", d.uid))).exact_height(super::dialogs::PIN_H).show_separator_line(false)
                        .frame(egui::Frame::none().fill(ctx.style().visuals.panel_fill)).show(ctx, |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_space(24.0);
                                ui.checkbox(&mut d.pinned, RichText::new(tl("Pin")).small()).on_hover_text(tl("Keep this window on top of the others"));
                            });
                        });
                }
                egui::CentralPanel::default().show(ctx, |ui| body(self, ui, d));
            }
        }
    }

    pub fn dlg_body(&mut self, ui: &mut egui::Ui, d: &mut Dlg) {
        let mut close = false;
        match &mut d.kind {
            Kind::Rec(e) => {
                // Esc закрывает форму (если не открыт выпадающий список)
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new("dlg_is_top"))).unwrap_or(true) && !ui.memory(|m| m.any_popup_open()) && !ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new(("addform_open", d.uid)))).unwrap_or(false);
                ui.ctx().data_mut(|dt| dt.insert_temp(egui::Id::new("cur_dlg_uid"), d.uid));
                // сброшенные из Object Window записи
                if self.drops.iter().any(|x| x.0 == d.uid) {
                    let mine: Vec<_> = self.drops.iter().filter(|x| x.0 == d.uid).cloned().collect();
                    self.drops.retain(|x| x.0 != d.uid);
                    for (_, path, kind, id) in mine { super::dialogs::apply_drop(&mut e.value, &path, kind, &id); }
                    ui.ctx().data_mut(|dt| dt.insert_temp(egui::Id::new("cst_goto_last"), true));
                }
                if std::env::var("MFRCS_ESCLOG").is_ok() { let k = ui.input(|i| i.key_pressed(egui::Key::Escape)); let t = ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new("dlg_is_top"))); let po = ui.memory(|m| m.any_popup_open()); let af = ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new(("addform_open", d.uid)))); if k { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("esc.log") { let _ = writeln!(f, "esc key={k} top={t:?} popup={po} addform={af:?}"); } } }
                if esc && e.rd.as_ref().map_or(false, |r| r.dirty()) { if let Some(rd) = e.rd.as_mut() { rd.ask_close = true; } }
                let esc = esc && !e.rd.as_ref().map_or(false, |r| r.dirty() || r.ask_close);
                close = self.rec_dialog(ui, e) || esc;
                if let Some(t) = rec_title(self, e) { d.title = t; }
            }
            Kind::Sel(s) => {
                ui.ctx().data_mut(|dt| dt.insert_temp(egui::Id::new("cur_dlg_uid"), d.uid));
                // записи, сброшенные из Object Window в таблицы формы (заклинания расы и созвездия)
                if self.drops.iter().any(|x| x.0 == d.uid) {
                    let mine: Vec<_> = self.drops.iter().filter(|x| x.0 == d.uid).cloned().collect();
                    self.drops.retain(|x| x.0 != d.uid);
                    for (_, path, kind, id) in mine { super::dialogs::apply_drop(&mut s.value, &path, kind, &id); }
                }
                close = self.sel_dialog(ui, s) || (ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new("dlg_is_top"))).unwrap_or(true) && !ui.memory(|m| m.any_popup_open()) && !ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new(("addform_open", d.uid)))).unwrap_or(false));
            }
            Kind::Globals(g) => { close = self.globals_dialog(ui, g); }
            Kind::Gmst(g) => { close = self.gmst_dialog(ui, g); }
            Kind::Starts(s) => { close = self.starts_dialog(ui, s); }
            Kind::Script(s) => { close = self.script_dialog(ui, s); if !s.title.is_empty() { d.title = s.title.clone(); } }
            Kind::CellI | Kind::CellE => { let ext = matches!(d.kind, Kind::CellE); close = self.cell_window(ui, ext); }
            Kind::Prefs => {
                let zoom = self.st.zoom;
                close = self.prefs_dialog(ui);
                if !close && !self.st.sep_windows && self.st.zoom != zoom {
                    // Zoom recreates the desktop panels, which egui brings to the front.
                    self.raise_req.push(d.uid);
                }
            }
            Kind::UserGuide(page) => { close = user_guide(ui, page); }
            Kind::WorldCheck(check) => { close = self.world_check_dialog(ui, check); }
            Kind::Clean(c) => { close = self.clean_dialog(ui, c); }
            Kind::GoTo(t) => { close = self.goto_dialog(ui, t); }
            Kind::Find(t) => { close = self.find_dialog(ui, t); }
            Kind::ActorPreview(preview) => {
                ui.data_mut(|data| data.insert_temp(egui::Id::new("cur_dlg_uid"), d.uid));
                if let Some(id) = self.drops.iter().find(|(uid, _, kind, _)| *uid == d.uid && *kind == super::actor_preview::CREATURE_DROP)
                    .map(|(_, _, _, id)| id.clone())
                {
                    self.drops.retain(|(uid, _, _, _)| *uid != d.uid);
                    if let Some(mesh) = self.creature_preview_mesh(&id) { preview.select(id, mesh); }
                }
                preview.draw(ui, &self.assets.paths, self.resource_epoch);
            }
            Kind::Ownership(window) => { close = self.ownership_ui(ui, window); }
            Kind::Transfer(window) => { close = self.transfer_ui(ui, window); }
            Kind::IconPreview(path) => {
                ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                ui.label(path.as_str());
                let resolved = self.assets.resolve("Icons", path).ok();
                if let Some(texture) = resolved.and_then(|rel| self.assets.texture(ui.ctx(), "Icons", &rel)) {
                    let size = texture.size_vec2();
                    let key = ui.id().with("icon_zoom");
                    let mut zoom = ui.data(|d| d.get_temp::<u8>(key)).unwrap_or(1);
                    ui.horizontal(|ui| {
                        ui.label(format!("{} × {} px", size.x as u32, size.y as u32));
                        ui.selectable_value(&mut zoom, 1, "1×");
                        ui.selectable_value(&mut zoom, 2, "2×");
                        ui.selectable_value(&mut zoom, 0, tl("Fit to window"));
                    });
                    ui.data_mut(|d| d.insert_temp(key, zoom));
                    let available = (ui.available_size() - egui::vec2(4., 30.)).max(egui::Vec2::splat(1.));
                    let pixels = ui.ctx().pixels_per_point();
                    let fit = (available.x / size.x).min(available.y / size.y);
                    let scale = if zoom == 0 {
                        if fit * pixels >= 1. { (fit * pixels).floor() / pixels } else { fit }
                    } else {
                        f32::from(zoom) / pixels
                    };
                    egui::ScrollArea::both().max_height(available.y).show(ui, |ui| {
                        let (rect, _) = ui.allocate_exact_size(size * scale, egui::Sense::hover());
                        super::icons::paint_inventory_icon(ui.painter(), rect, texture.id());
                    });
                } else {
                    ui.label(tl("Icon file could not be opened"));
                }
                close = ui.button(tl("Close")).clicked();
            }
            Kind::Use(u) => { close = self.use_dialog(ui, u); }
            Kind::Sr(sw) => { close = self.sr_dialog(ui, sw); }
            Kind::SrPrev(p) => { close = self.sr_prev_dialog(ui, p); }
            Kind::IdRename(p) => { close = self.rename_dialog(ui, p); }
            Kind::InfoSwap(p) => { close = self.swap_dialog(ui, p); }
            Kind::PgDlg(pd) => { close = self.pg_dialog(ui, pd); }
            Kind::HlRep(hr) => { close = self.hl_dialog(ui, hr); }
            Kind::AiData(ai) => { close = self.ai_dialog(ui, ai); }
            Kind::Layers => { close = self.layers_dialog(ui); }
            Kind::Mj(m) => { close = self.mj_dialog(ui, m); }
            Kind::Merge(m) => { close = self.merge_dialog(ui, m); }
            Kind::RefNums(r) => { close = self.refnums_dialog(ui, r); }
            Kind::EsmEsp(e) => { close = self.esmesp_dialog(ui, e); }
            Kind::RefSync(r) => { close = self.refsync_dialog(ui, r); }
            Kind::ResourceLayout(w) => { close = self.layout_dialog(ui, w); }
            Kind::ResourceCleanup(w) => { close = self.cleanup_dialog(ui, w); }
            Kind::PackZip(w) => { close = self.pack_dialog(ui, w); }
            Kind::UnusedRecords(w) => { close = self.unused_dialog(ui, w); }
            Kind::InteriorGen(w) => { close = self.interior_dialog(ui, w); }
            Kind::DeletedRefs(w) => { close = self.deleted_dialog(ui, w); }
            Kind::ResourceDuplicates(w) => { close = self.duplicate_dialog(ui, w); }
            Kind::NifPaths(w) => { close = self.nif_paths_dialog(ui, w); }
            Kind::ResourceSearch(w) => { close = self.resource_search_dialog(ui, w); }
            Kind::DialogueComparison(report) => { close = self.dialogue_comparison_dialog(ui, report); }
            Kind::DataPaths(paths) => { close = self.data_paths_dialog(ui, paths); }
            Kind::Search => { close = self.finder_dialog(ui); }
            Kind::MeshFinder(finder) => { close = self.mesh_finder_dialog(ui, finder); }
            Kind::Land => { close = self.landset_dialog(ui); }
            Kind::Msg(m) => { close = self.msg_dialog(ui, m); }
            Kind::Info(lines) => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| { for l in lines.iter() { ui.label(l); } });
            }
            _ => {}
        }
        // Esc закрывает любую форму (не закрывает, пока открыт список или идёт ввод в поле)
        if matches!(d.kind, Kind::Globals(_) | Kind::Gmst(_) | Kind::Starts(_) | Kind::Prefs | Kind::Clean(_) | Kind::GoTo(_) | Kind::Find(_) | Kind::Info(_) | Kind::Msg(_) | Kind::Use(_) | Kind::Sr(_) | Kind::SrPrev(_) | Kind::IdRename(_) | Kind::InfoSwap(_) | Kind::Search | Kind::DataPaths(_) | Kind::DialogueComparison(_) | Kind::MeshFinder(_) | Kind::Land | Kind::HlRep(_) | Kind::AiData(_) | Kind::Mj(_) | Kind::Merge(_) | Kind::RefNums(_) | Kind::EsmEsp(_) | Kind::RefSync(_) | Kind::ResourceLayout(_) | Kind::UserGuide(_) | Kind::IconPreview(_) | Kind::ActorPreview(_) | Kind::Ownership(_) | Kind::Transfer(_))
            && ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.ctx().data(|dt| dt.get_temp::<bool>(egui::Id::new("dlg_is_top"))).unwrap_or(true) && !ui.memory(|m| m.any_popup_open()) { close = true; }
        if close { d.open = false; }
    }
}

fn user_guide(ui: &mut egui::Ui, page: &mut usize) -> bool {
    let guide = super::packed::guide(super::i18n::is_ru());
    let sections: Vec<_> = guide.split("\n# ").map(|s| s.trim_start_matches("# ").split_once('\n').unwrap_or((s, ""))).collect();
    *page = (*page).min(sections.len().saturating_sub(1));
    ui.spacing_mut().item_spacing = egui::vec2(8.0, 7.0);
    egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (i, (title, _)) in sections.iter().enumerate() {
                ui.selectable_value(page, i, title.trim());
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().id_salt(("user_guide", *page))
            .max_height((ui.available_height() - 42.0).max(30.0))
            .auto_shrink([false, false]).show(ui, |ui| {
                let (title, text) = sections[*page];
                ui.heading(title.trim());
                for line in text.lines().filter(|s| !s.trim().is_empty()) {
                    if let Some(title) = line.strip_prefix("## ") {
                        ui.add_space(5.0);
                        ui.strong(title);
                    } else {
                        ui.label(line);
                    }
                }
            });
        ui.button(tl("Close")).clicked()
    }).inner
}

fn w_gs(v: &Value, p: &str) -> String { v.pointer(p).and_then(|x| x.as_str()).unwrap_or("").to_string() }

fn rec_title(app: &App, e: &RecEd) -> Option<String> {
    if e.is_new { return None; }
    if e.rd.as_ref().map_or(false, |r| r.marker.is_some()) { return Some(format!("{} — DoorMarker", type_title(&e.tag))); }
    let r = app.files.get(e.file)?.recs.get(e.rec)?;
    Some(format!("{} — {}", type_title(&e.tag), tools::label(r)))
}

impl App {
    /// автопрогон для проверки вёрстки форм (MFRCS_AUTOTEST=файл отчёта): по очереди открывает первую запись каждого типа
    fn autotest(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static F: AtomicU32 = AtomicU32::new(0);
        if std::env::var("MFRCS_AUTOTEST").is_err() || self.files.is_empty() { return; }
        super::dialogs::LAYOUT_LOG.with(|c| c.set(true));
        ctx.request_repaint();
        let n = F.fetch_add(1, Ordering::Relaxed);
        if self.at_list.is_empty() {
            let a = self.active.unwrap_or(0);
            let mut seen = std::collections::BTreeSet::new();
            for (ri, r) in self.files[a].recs.iter().enumerate() { if seen.insert(r.tag) { self.at_list.push((a, ri)); } }
            if self.at_list.is_empty() { self.at_list.push((a, usize::MAX)); }
        }
        let step = (n / 14) as usize;
        let extra = 4;
        match n % 14 {
            1 => {
                self.dlgs.clear(); self.pending.clear(); self.data = None;
                if let Some(&(f, r)) = self.at_list.get(step) { if r != usize::MAX { self.open_editor(f, r); } }
                else {
                    match step - self.at_list.len() {
                        0 => self.open_sel(super::lists::LK::Mgef),
                        1 => self.open_sel(super::lists::LK::Sound),
                        2 => self.open_sel(super::lists::LK::SoundGen),
                        _ => self.open_data_files(),
                    }
                }
            }
            _ => {}
        }
        if step >= self.at_list.len() + extra { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
    }

    pub fn menu(&mut self, ctx: &egui::Context) {
        if !self.st.sep_windows {
            self.mpath.clear();
            let mut opened = false;
            egui::TopBottomPanel::top("menu").show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    let mut m = super::nmenu::M::egui(ui);
                    self.menu_items(ctx, &mut m);
                    opened = m.opened;
                });
            });
            self.menu_open = opened;
            return;
        }
        // отдельные окна: каждый уровень выпадающего меню - свое маленькое окно поверх всех окон,
        // нарисованное так же, как меню egui
        self.menu_open = false;
        // опрос клавиш и мыши каждый кадр (сбрасывает накопленные нажатия, пока меню закрыто)
        menu_note(ctx);
        let (mut press, mut esc, foreign) = menu_poll(&mut self.mkeys);
        press |= MENU_PRESS.swap(false, std::sync::atomic::Ordering::Relaxed);
        esc |= MENU_ESC.swap(false, std::sync::atomic::Ordering::Relaxed);
        let was_open = !self.mpath.is_empty();
        let ir = ctx.input(|i| i.viewport().inner_rect).unwrap_or(egui::Rect::ZERO);
        let org = ir.min.to_vec2();
        let mut bar = super::nmenu::Out::default();
        let mut bar_rect = egui::Rect::NOTHING;
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                let mut m = super::nmenu::M::bar(ui, self.mpath.first().copied());
                self.menu_items(ctx, &mut m);
                bar = m.out;
            });
            bar_rect = ui.min_rect();
        });
        self.mbar = bar_rect.translate(org);
        if let Some((i, r)) = bar.top_click {
            if self.mpath.first() == Some(&i) { self.mpath.clear(); } else { self.mpath = vec![i]; self.manchor = vec![r.left_bottom() + org]; }
        } else if let Some((i, r)) = bar.top_hover {
            if !self.mpath.is_empty() && self.mpath[0] != i { self.mpath = vec![i]; self.manchor = vec![r.left_bottom() + org]; }
        }
        if self.mpath.is_empty() { self.mrects.clear(); return; }
        if !was_open { press = false; esc = false; }
        // закрыть: клик мимо меню (в любом окне), Escape, переход в другую программу

        if foreign { self.mpath.clear(); }
        if esc { self.mpath.pop(); }
        if press {
            if let Some((x, y)) = cursor_screen() {
                let ppp = ctx.pixels_per_point();
                let p = egui::pos2(x / ppp, y / ppp);
                if !self.mbar.contains(p) && !self.mrects.iter().any(|r| r.contains(p)) { self.mpath.clear(); }
            }
        }
        if self.mpath.is_empty() { self.mrects.clear(); ctx.request_repaint(); return; }
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
        // окно меню точно по рамке меню (без прозрачных полей), углы скругляются областью окна
        const LT: f32 = 0.0;
        const RB: egui::Vec2 = egui::vec2(0.0, 0.0);
        let levels = self.mpath.len();
        self.manchor.truncate(levels);
        self.mrects.truncate(levels);
        let mut action: Option<(usize, Option<(usize, egui::Rect)>, bool, bool)> = None;
        for level in 0..levels {
            if level >= self.manchor.len() { break; }
            let path: Vec<usize> = self.mpath[..=level].to_vec();
            let anchor = self.manchor[level];
            // размер окна узнаем заранее: невидимая раскладка того же уровня в главном окне
            if !self.msize.contains_key(&path) {
                let mut sz = egui::Rect::NOTHING;
                let r = egui::Area::new(egui::Id::new(("mfrcs_menu_measure", &path))).fixed_pos(egui::pos2(-20000.0, -20000.0)).constrain(false)
                    .default_width(ctx.style().spacing.menu_width).interactable(false).show(ctx, |ui| {
                        ui.set_invisible();
                        super::nmenu::pop_frame(ui, |ui| {
                            let mut m = super::nmenu::M::pop(ui, &self.mpath, level);
                            self.menu_items(ctx, &mut m);
                        });
                    });
                sz = sz.union(r.response.rect);
                if sz.is_positive() { self.msize.insert(path.clone(), sz.size() + egui::vec2(LT, LT) + RB); }
            }
            let size = self.msize.get(&path).copied();
            let wpos = anchor - egui::vec2(LT, LT);
            let b = egui::ViewportBuilder::default().with_title("mfrcs_menu").with_decorations(false)
                .with_window_level(egui::WindowLevel::AlwaysOnTop).with_taskbar(false).with_resizable(false).with_active(false)
                .with_position(wpos).with_inner_size(size.unwrap_or(egui::vec2(200.0, 300.0)));
            let mut out = super::nmenu::Out::default();
            let mut area = egui::Rect::NOTHING;
            ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(("mfrcs_menu", level)), b, |vctx, _| {
                let r = egui::Area::new(egui::Id::new(("mfrcs_menu_area", &path))).fixed_pos(egui::pos2(LT, LT)).constrain(false)
                    .default_width(vctx.style().spacing.menu_width).order(egui::Order::Foreground).show(vctx, |ui| {
                        super::nmenu::pop_frame(ui, |ui| {
                            let mut m = super::nmenu::M::pop(ui, &self.mpath, level);
                            self.menu_items(vctx, &mut m);
                            out = m.out;
                        });
                    });
                area = r.response.rect;
            });
            let need = area.size() + egui::vec2(LT, LT) + RB;
            if area.is_positive() && size.map_or(true, |s| (s - need).length() > 0.5) { self.msize.insert(path.clone(), need); ctx.request_repaint(); }
            if area.is_positive() { self.mrects.resize(level + 1, egui::Rect::NOTHING); self.mrects[level] = area.translate(wpos.to_vec2()); }
            if out.close || out.sub_hover.is_some() || out.item_hover {
                action = Some((level, out.sub_hover.map(|(i, r)| (i, r.translate(wpos.to_vec2()))), out.close, out.item_hover));
            }
        }
        if let Some((level, sub, close, item)) = action {
            if close { self.mpath.clear(); }
            else if let Some((i, r)) = sub {
                if self.mpath.get(level + 1) != Some(&i) {
                    self.mpath.truncate(level + 1); self.mpath.push(i);
                    self.manchor.truncate(level + 1);
                    let m = ctx.style().spacing.menu_margin;
                    self.manchor.push(egui::pos2(r.right() + 2.0, r.top() - m.top as f32));
                }
            } else if item { self.mpath.truncate(level + 1); self.manchor.truncate(level + 1); }
            ctx.request_repaint();
        }
        let rad = ctx.style().visuals.menu_corner_radius.nw as f32 * ctx.pixels_per_point();
        menu_noactivate(rad.round() as i32);
    }

    /// подсказка поверх всех окон (режим отдельных окон): маленькое окно без рамки у кнопки
    fn float_tip(&mut self, ctx: &egui::Context, tip: Option<(String, Pos2)>) {
        let now = ctx.input(|i| i.time);
        let Some((t, at)) = tip else { self.tip_since = None; return };
        if self.tip_since.as_ref().is_none_or(|s| s.0 != t) { self.tip_since = Some((t.clone(), now)); }
        let since = self.tip_since.as_ref().map_or(now, |s| s.1);
        if now - since < 0.5 { ctx.request_repaint_after(std::time::Duration::from_millis(100)); return; }
        let Some(inner) = ctx.input(|i| i.viewport().inner_rect) else { return };
        let font = egui::TextStyle::Body.resolve(&ctx.style());
        let size = ctx.fonts(|f| f.layout_no_wrap(t.clone(), font, Color32::BLACK).size()) + Vec2::new(14.0, 10.0);
        let pos = inner.min + at.to_vec2() + Vec2::new(0.0, 4.0);
        // заголовок как у окон меню: им Windows не даёт фокус и не показывает на панели задач (menu_noactivate)
        let b = egui::ViewportBuilder::default().with_title("mfrcs_menu").with_decorations(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop).with_taskbar(false).with_resizable(false).with_active(false)
            .with_position(pos).with_inner_size(size);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("mfrcs_tip"), b, |vctx, _| {
            egui::CentralPanel::default().frame(egui::Frame::popup(&vctx.style()).inner_margin(egui::Margin::symmetric(6, 4))).show(vctx, |ui| { ui.label(&t); });
        });
        menu_noactivate(0);
    }

    fn menu_items(&mut self, ctx: &egui::Context, m: &mut super::nmenu::M) {
        m.sub(tl("File"), true, |m| {
            if m.item(tl("Data Files…"), true) { self.open_data_files(); }
            if m.item(tl("Open file…"), true) {
                if let Some(p) = rfd::FileDialog::new().add_filter("Morrowind", &["esm", "esp"]).pick_file() { self.request_load(vec![], Some(p.to_string_lossy().to_string())); }
            }
            if m.item(tl("Save              Ctrl+S"), self.active.is_some()) { self.do_save(None); }
            if m.item(tl("Save As…"), self.active.is_some()) {
                if let Some(p) = rfd::FileDialog::new().add_filter("Morrowind", &["esm", "esp"]).save_file() { self.do_save(Some(p.to_string_lossy().to_string())); }
            }
            if m.item(tl("Save as ZIP with Resources…"), self.active.is_some() && !self.new_plugin) { self.save_zip(); }
            if m.item(tl("Compare Plugins…"), true) { self.open_tool(Kind::Compare, "Compare Plugins", [1000.0, 650.0]); }
            if m.item(tl("Clean Plugin…"), self.active.is_some()) { self.open_tool(Kind::Clean(tools::CleanWin::new()), "Clean Plugin", [760.0, 560.0]); }
            m.sep();
            m.sub(tl("Functions"), true, |m| {
                if m.item(tl("ESP / ESM ↔ JSON…"), true) { self.open_mfrjson(); }
                if m.item(tl("ESP / ESM Converter…"), true) { self.open_esmesp(); }
                let mut tools: [(&str, bool, fn(&mut App)); 12] = [
                    (tl("Interior Generator (beta)"), !self.files.is_empty(), Self::open_interior_gen),
                    (tl("Merge Plugins…"), true, Self::open_merge),
                    (resource_search_title(true), true, |app| app.open_resource_search(true)),
                    (resource_search_title(false), true, |app| app.open_resource_search(false)),
                    (tl("Fix NIF Texture Paths…"), true, |app| {
                        app.open_tool(Kind::NifPaths(Box::default()), "Fix NIF Texture Paths…", [930., 690.]);
                    }),
                    (tl("Find Unused Resources…"), true, |app| {
                        app.open_tool(Kind::ResourceCleanup(Box::default()), "Find Unused Resources…", [960., 710.]);
                    }),
                    (tl("Deleted Master Objects…"), self.active.is_some(), |app| app.open_deleted_report(None)),
                    (tl("Find Unused Records…"), self.active.is_some(), |app| {
                        app.open_tool(Kind::UnusedRecords(Box::default()), "Find Unused Records…", [960., 710.]);
                    }),
                    (tl("Find Duplicate Resources…"), true, |app| {
                        app.open_tool(Kind::ResourceDuplicates(Box::default()), "Find Duplicate Resources…", [900., 650.]);
                    }),
                    (tl("Organize Resources…"), self.active.is_some() && !self.new_plugin, |app| {
                        app.open_tool(Kind::ResourceLayout(Box::default()), "Organize Resources…", [980., 730.]);
                    }),
                    (tl("Object Numbers for Merged MTB…"), true, Self::open_refnums),
                    (tl("Update Ref Indices…"), true, Self::open_refsync),
                ];
                tools.sort_by_cached_key(|(label, _, _)| label.to_lowercase());
                for (label, enabled, open) in tools {
                    if m.item(label, enabled) { open(self); }
                }
            });
            m.sep();
            if m.item(tl("Preferences…"), true) { self.open_tool(Kind::Prefs, "Preferences", [1320.0, 870.0]); }
            m.sep();
            let has_files = !self.files.is_empty();
            m.sub(tl("Import Data"), has_files, |m| {
                for it in super::expdata::MENU_IMPORT {
                    match it { None => m.sep(), Some((l, k)) => { if m.item(l, true) { self.import_one(*k); } } }
                }
            });
            m.sub(tl("Export Data"), has_files, |m| {
                let has_active = self.active.is_some();
                for it in super::expdata::MENU_EXPORT {
                    match it {
                        None => m.sep(),
                        Some((l, k)) => {
                            let n = super::i18n::tld(l);
                            m.sub(&n, true, |m| {
                                if m.item(&format!("{} {}", tl("All"), n), true) { self.export_one(*k, false); }
                                if m.item(&format!("{} {}", tl("New:"), n), has_active) { self.export_one(*k, true); }
                            });
                        }
                    }
                }
                m.sep();
                m.item(tl("Hint Guide"), false);
                if m.item(tl("Export All Data"), true) { self.export_all(false); }
                if m.item(tl("Export All New Data"), has_active) { self.export_all(true); }
            });
            if m.item(tl("Compare Dialogue Conditions"), has_files) { self.compare_dialogue_conditions(); }
            m.sep();
            if m.item(tl("Exit"), true) { ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close); }
        });
        m.sub(tl("Edit"), true, |m| {
            let loaded = !self.files.is_empty();
            if m.item(tl("Undo              Ctrl+Z"), loaded && self.can_undo()) { self.do_undo(); }
            if m.item(tl("Redo              Ctrl+Y"), loaded && self.can_redo()) { self.do_redo(); }
            m.sep();
            let has_sel = loaded && self.r3.cell.is_some() && !self.r3.sel.is_empty();
            let has_clip = loaded && self.r3.cell.is_some() && !self.r3.clip.is_empty();
            for (t, c, en) in [(tl("Cut Render   Ctrl+X"), 'x', has_sel), (tl("Copy Render   Ctrl+C"), 'c', has_sel), (tl("Paste Render   Ctrl+V"), 'v', has_clip), (tl("Paste in Place   Ctrl+Shift+V"), 'p', has_clip)] {
                if m.item(t, en) { self.clip_req = Some(c); self.st.render_win = true; ctx.request_repaint(); }
            }
            if m.item(tl("Copy for another plugin"), has_sel) { self.copy_for_plugin(); }
            if m.item(tl("Paste from another plugin"), self.active.is_some() && self.r3.cell.is_some())
                && !self.focus_open_form(ctx, |kind| matches!(kind, Kind::Transfer(_)))
            {
                self.open_plugin_paste();
            }
            let can_paste_record = self.active.is_some() && super::mainwin::object_record_in_clipboard();
            if m.item(tl("Paste object record"), can_paste_record) { self.paste_object_from_clipboard(); }
            if m.item(tl("Duplicate        Ctrl+D"), loaded && self.sel.is_some()) { if let Some((f, r)) = self.sel { self.duplicate(f, r); } }
            m.sep();
            if m.item(tl("Find…            Ctrl+F"), loaded) { self.open_find(ctx); }
            if m.item(tl("Find Next        F3"), loaded && self.find.is_some()) { self.find_step(true); }
            if m.item(tl("Find Prev         F2"), loaded && self.find.is_some()) { self.find_step(false); }
            if m.item(tl("Search & Replace…   Ctrl+H"), loaded) { self.open_sr(); }
            if m.item(tl("Text Finder…"), loaded) { self.open_tool(Kind::Search, "Text Finder", [900.0, 700.0]); }
            if m.item(tl("Mesh Finder…"), loaded) { self.open_tool(Kind::MeshFinder(Default::default()), "Mesh Finder", [700.0, 640.0]); }
        });
        m.sub(tl("View"), true, |m| {
            m.align_with_checks();
            if m.check(tl("Toolbar"), true, &mut self.st.toolbar) { self.st.save(); }
            if m.check(tl("Statusbar"), true, &mut self.st.statusbar) { self.st.save(); }
            let mut lw = self.dlgs.iter().chain(self.pending.iter()).any(|d| d.open && matches!(d.kind, Kind::Layers));
            if m.check(tl("Layers Window"), self.st.render_win, &mut lw) {
                if lw { self.open_tool(Kind::Layers, "Layers", [250.0, 400.0]); } else { for d in self.dlgs.iter_mut().chain(self.pending.iter_mut()) { if matches!(d.kind, Kind::Layers) { d.open = false; } } }
            }
            if m.check(tl("Object Window"), true, &mut self.st.obj_win) { self.st.save(); }
            if m.check(tl("Render Window"), true, &mut self.st.render_win) { self.st.save(); }
            if m.check(tl("Cell View Window"), true, &mut self.st.cell_view) { self.st.save(); }
            if m.check(tl("Object Palette"), true, &mut self.st.palette) { self.st.save(); }
            let mut tiles = self.st.tiles;
            if m.check(tl("Object Window: tiles"), true, &mut tiles) { self.set_object_tiles(tiles); }
            if m.check(tl("Model preview on hover"), !self.st.tiles, &mut self.st.hover_preview) { self.st.save(); }
            let mut sd = self.r3.show_deleted;
            if m.check(tl("Show deleted master objects"), self.active.is_some(), &mut sd) { self.set_show_deleted(sd); }
            if m.check(tl("Remember window layout"), true, &mut self.st.remember_windows) { self.st.save(); }
            if m.item(tl("Reset window layout"), true) { self.st.layout = super::mainwin::DEF_LAYOUT_PUB; self.layout_gen += 1; self.st.save(); }
            m.sep();
            let mut preview = self.dlgs.iter().chain(self.pending.iter()).any(|d| d.open && matches!(d.kind, Kind::ActorPreview(_)));
            if m.check(tl("Preview Window"), true, &mut preview) {
                if preview {
                    let actor = self.sel.and_then(|(f, r)| self.files.get(f)?.recs.get(r))
                        .filter(|record| &record.tag == b"CREA").map(|record| record.id.clone());
                    self.open_creature_preview(actor);
                } else {
                    for dlg in self.dlgs.iter_mut().chain(self.pending.iter_mut()).filter(|d| matches!(d.kind, Kind::ActorPreview(_))) {
                        dlg.open = false;
                    }
                }
            }
            m.sep();
            let rw = self.st.render_win;
            let fly_label = format!("{}   F{}", tl("Fly Mode"), self.st.fly_key);
            if m.item(&fly_label, rw && self.r3.cell.is_some() && !self.r3.pg_edit && !self.r3.land_edit) {
                self.r3.fly_requested = true;
                if self.st.sep_windows {
                    let render = egui::ViewportId::from_hash_of(("mfrcs_main", 1usize, self.layout_gen));
                    ctx.send_viewport_cmd_to(render, egui::ViewportCommand::Focus);
                }
                ctx.request_repaint();
            }
            m.check(tl("Markers   M"), rw, &mut self.r3.markers);
            if m.check(tl("Smoke and mist"), rw, &mut self.st.show_smoke) { self.st.save(); }
            m.check(tl("Collision   F4"), rw, &mut self.r3.coll);
            m.check(tl("Light Radius   L"), rw, &mut self.r3.lights);
            m.check(tl("Wireframe   W"), rw, &mut self.r3.wire);
            m.check(tl("Bright Light   A"), rw, &mut self.r3.bright);
            m.check(tl("Fog"), rw, &mut self.r3.fog_on);
            if m.item(tl("Isometric   C"), rw) { self.r3.view_cmd = Some('C'); }
            if m.item(tl("Top   T"), rw) { self.r3.view_cmd = Some('T'); }
            if m.item(tl("Step Animation   Print Screen / F8"), rw) { self.r3.step_animation = true; }
        });
        m.sub(tl("World"), true, |m| {
            if m.item(tl("Interior Cell…"), true) { self.open_tool(Kind::CellI, "Interior Cell", [1600.0, 780.0]); }
            if m.item(tl("Exterior Cell…"), true) { self.open_tool(Kind::CellE, "Exterior Cell", [1600.0, 700.0]); }
            if m.item(tl("Regions…"), true) { self.open_sel(super::lists::LK::Region); }
            if m.item(tl("Go To Cell"), true) { self.open_dlg("Go To Cell", [400.0, 150.0], Kind::GoTo(String::new())); }
            m.sep();
            m.sub(tl("World Testing"), true, |m| {
                let loaded = !self.files.is_empty();
                if m.item(tl("Check All"), loaded) { self.open_tool(Kind::Checks(false), "Check All", [900.0, 650.0]); }
                if m.item(tl("Dialogue Conflicts"), loaded) { self.open_tool(Kind::Checks(true), "Dialogue Conflicts", [900.0, 650.0]); }
                for check in super::worldcheck::Check::ALL {
                    if m.item(tl(check.title()), loaded) { self.open_world_check(check); }
                }
            });
            m.sep();
            if m.item(tl("Edit Cell Path Grid"), self.r3.cell.is_some())
                && !self.focus_open_form(ctx, |kind| matches!(kind, Kind::PgDlg(_)))
            {
                self.pg_start();
            }
            if m.item(tl("Landscape Editing   H"), true)
                && !self.focus_open_form(ctx, |kind| matches!(kind, Kind::Land))
            {
                self.land_start();
            }
        });
        m.sub(tl("Character"), true, |m| {
            if m.item(tl("Race…"), true) { self.open_sel(super::lists::LK::Race); }
            if m.item(tl("Skills…"), true) { self.open_sel(super::lists::LK::Skill); }
            if m.item(tl("Class…"), true) { self.open_sel(super::lists::LK::Class); }
            if m.item(tl("Birthsigns…"), true) { self.open_sel(super::lists::LK::Birthsign); }
            m.sep();
            for t in ["Male Base Animation…", "Male Base Animation (1st person)…", "Female Base Animation…", "Female Base Animation (1st person)…", "Khajiit/Argonian Base Animation…", "Khajiit/Argonian Base Animation (1st person)…", "Argonian Swim Base Animation…"] { m.item(tl(t), false); }
            m.sep();
            if m.item(tl("Faction…"), true) { self.open_sel(super::lists::LK::Faction); }
            m.sep();
            if m.item(tl("Dialogue…"), true) { self.open_dialogue_win(None, None); }
        });
        m.sub(tl("Gameplay"), true, |m| {
            if m.item(tl("Magic Effects"), true) { self.open_sel(super::lists::LK::Mgef); }
            m.sep();
            if m.item(tl("Settings…"), true) { self.open_gmst(); }
            m.sep();
            if m.item(tl("Edit Scripts…"), true) { self.open_scripts(); }
            if m.item(tl("Edit Start Scripts…"), true) { self.open_starts(); }
            if m.item(tl("Globals…"), true) { self.open_globals(); }
            m.sep();
            if m.item(tl("Sounds…"), true) { self.open_sel(super::lists::LK::Sound); }
            if m.item(tl("Sound Gen…"), true) { self.open_sel(super::lists::LK::SoundGen); }
        });
        m.sub(tl("Help"), true, |m| {
            let guide_label = if super::i18n::is_ru() { "Руководство\nпользователя…" } else { tl("User Guide…") };
            if m.item(guide_label, true) {
                self.open_tool(Kind::UserGuide(0), "User Guide", [980.0, 720.0]);
            }
            if m.item(tl("About"), true) { self.show_about = true; }
        });
    }

    pub(super) fn open_resource_search(&mut self, missing: bool) {
        let win = super::resource_search::SearchWin::new(missing);
        self.open_tool(Kind::ResourceSearch(Box::new(win)), resource_search_title(missing), [920., 660.]);
    }

    /// окно инструмента открываем один раз
    fn creature_preview_mesh(&self, id: &str) -> Option<String> {
        let (f, r) = self.find_winner(b"CREA", id)?;
        let value = self.files[f].record_json(r).ok()?;
        Some(super::widgets::gs(&value, "/mesh"))
    }

    pub(super) fn open_creature_preview(&mut self, actor: Option<String>) {
        let subject = actor.and_then(|id| self.creature_preview_mesh(&id).map(|mesh| (id, mesh)));
        if let Some(dlg) = self.dlgs.iter_mut().chain(self.pending.iter_mut()).find(|d| d.open && matches!(d.kind, Kind::ActorPreview(_))) {
            if let (Kind::ActorPreview(preview), Some((id, mesh))) = (&mut dlg.kind, subject) {
                preview.select(id, mesh);
            }
            return;
        }
        let mut preview = super::actor_preview::ActorPreview::default();
        if let Some((id, mesh)) = subject { preview.select(id, mesh); }
        self.open_dlg("Preview Window", [560., 545.], Kind::ActorPreview(Box::new(preview)));
    }

    fn focus_open_form(&mut self, ctx: &egui::Context, matches: impl Fn(&Kind) -> bool) -> bool {
        let Some(form) = self.dlgs.iter().chain(&self.pending).find(|d| d.open && matches(&d.kind)) else {
            return false;
        };
        self.raise_req.push(form.uid);
        ctx.request_repaint_of(egui::ViewportId::ROOT);
        true
    }

    pub fn open_tool(&mut self, kind: Kind, title: &str, size: [f32; 2]) {
        let same = |a: &Kind, b: &Kind| match (a, b) {
            (Kind::ResourceSearch(a), Kind::ResourceSearch(b)) => a.missing == b.missing,
            (Kind::Checks(a), Kind::Checks(b)) => a == b,
            (Kind::ResourceCleanup(a), Kind::ResourceCleanup(b)) => a.for_layout() == b.for_layout(),
            _ => std::mem::discriminant(a) == std::mem::discriminant(b),
        };
        if let Some(d) = self.dlgs.iter().chain(&self.pending).find(|d| d.open && same(&d.kind, &kind)) {
            self.raise_req.push(d.uid);
            return;
        }
        self.open_dlg(title, size, kind);
    }

    /// панель инструментов как в TES CS: 15 плоских кнопок со значками, группы разделены промежутком
    fn set_object_tiles(&mut self, tiles: bool) {
        self.st.tiles = tiles;
        if !tiles { self.tiles = Default::default(); }
        self.st.save();
    }

    pub fn toolbar(&mut self, ctx: &egui::Context) {
        self.icons.ensure(ctx);
        // (значок, подсказка, включена ли, группа: перед кнопкой промежуток)
        let has = self.active.is_some();
        // H включает и выключает правку ландшафта из любого окна, если не печатаешь в поле ввода
        if std::mem::take(&mut self.r3.land_key) { self.land_toggle(); }
        self.move_dialog(ctx);
        if self.r3.land_edit && !self.dlgs.iter().chain(self.pending.iter()).any(|d| matches!(d.kind, Kind::Land)) { self.land_stop(true); }
        let items: [(usize, &str, bool, bool); 18] = [
            (0, "Data Files", true, false), (1, "Save", has, false), (2, "Preferences", true, false),
            (3, "Undo", self.can_undo(), true), (4, "Redo", self.can_redo(), false),
            (5, "Snap to Grid", true, true), (6, "Snap to Angle", true, false),
            (7, "Landscape Editing   H", true, true), (8, "Edit Cell Path Grid", self.r3.cell.is_some(), false),
            (9, "Bright Light   A", true, true), (10, "Fog", true, false),
            (11, "Dialogue", true, true), (12, "Edit Scripts", true, false), (13, "Sounds", true, false),
            (14, "Launch Game", true, true), (15, "Object Window: tiles", true, true),
            (16, "Reload resources in memory", true, false),
            (17, "Show deleted master objects", has, true),
        ];
        let mut hit: Option<usize> = None;
        let mut tb_tip: Option<(String, Pos2)> = None;
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let (bw, bh, gap) = (27.0, 24.0, 9.0);
                for (k, (ic, tip, on, grp)) in items.iter().enumerate() {
                    if *grp { ui.add_space(gap); }
                    let (rc, resp) = ui.allocate_exact_size(Vec2::new(bw, bh), Sense::click());
                    let toggled = (k == 7 && self.r3.land_edit) || (k == 8 && self.r3.pg_edit) || (k == 9 && self.r3.bright) || (k == 10 && self.r3.fog_on) || (k == 5 && self.r3.snap_grid) || (k == 6 && self.r3.snap_angle) || (k == 15 && self.st.tiles) || (k == 17 && self.r3.show_deleted);
                    let down = *on && (resp.is_pointer_button_down_on() || toggled);
                    let p = ui.painter();
                    let dark = ui.visuals().dark_mode;
                    let face = if dark { Color32::from_gray(58) } else { Color32::from_gray(240) };
                    p.rect_filled(rc, 0.0, if *on && resp.hovered() && !down { if dark { Color32::from_gray(70) } else { Color32::from_gray(248) } } else { face });
                    let (hi, lo, lo2) = if down { (Color32::from_gray(90), Color32::WHITE, Color32::from_gray(150)) } else { (Color32::WHITE, Color32::from_gray(100), Color32::from_gray(170)) };
                    let (hi, lo, lo2) = if dark { (Color32::from_gray(95), Color32::from_gray(20), Color32::from_gray(35)) } else { (hi, lo, lo2) };
                    p.line_segment([rc.left_top(), rc.right_top()], Stroke::new(1.0, hi));
                    p.line_segment([rc.left_top(), rc.left_bottom()], Stroke::new(1.0, hi));
                    p.line_segment([Pos2::new(rc.min.x + 1.0, rc.max.y - 1.5), Pos2::new(rc.max.x - 1.0, rc.max.y - 1.5)], Stroke::new(1.0, lo2));
                    p.line_segment([Pos2::new(rc.max.x - 1.5, rc.min.y + 1.0), Pos2::new(rc.max.x - 1.5, rc.max.y - 1.0)], Stroke::new(1.0, lo2));
                    p.line_segment([Pos2::new(rc.min.x, rc.max.y - 0.5), Pos2::new(rc.max.x, rc.max.y - 0.5)], Stroke::new(1.0, lo));
                    p.line_segment([Pos2::new(rc.max.x - 0.5, rc.min.y), Pos2::new(rc.max.x - 0.5, rc.max.y)], Stroke::new(1.0, lo));
                    if k == 15 {
                        let c = rc.center() + Vec2::splat(if down { 1. } else { 0. });
                        let ink = if dark { Color32::from_gray(220) } else { Color32::from_gray(54) };
                        let top = if dark { Color32::from_gray(92) } else { Color32::from_gray(248) };
                        let side = if dark { Color32::from_gray(64) } else { Color32::from_gray(181) };
                        for (y, inner, outer, h) in [(-7., 4.8, 6.1, 4.4), (-0.8, 6.1, 8.0, 5.2)] {
                            for sign in [-1.0_f32, 1.0] {
                                let v = |x: f32, y: f32| c + Vec2::new(sign * x, y);
                                let mut face = vec![v(0.9, y), v(inner, y), v(outer, y + h), v(0.9, y + h)];
                                let mut edge = vec![v(0.9, y + h), v(outer, y + h), v(outer, y + h + 1.5), v(0.9, y + h + 1.5)];
                                if sign < 0. { face.reverse(); edge.reverse(); }
                                p.add(egui::Shape::convex_polygon(edge, side, Stroke::new(0.9, ink)));
                                p.add(egui::Shape::convex_polygon(face, top, Stroke::new(0.9, ink)));
                            }
                        }
                    } else if k == 16 {
                        let c = rc.center() + Vec2::splat(if down { 1. } else { 0. });
                        p.circle_filled(c, 8., Color32::from_rgb(44, 153, 191));
                        for start in [-2.65_f32, 0.49] {
                            let arc: Vec<_> = (0..=10).map(|i| c + Vec2::angled(start + i as f32 * 0.20) * 4.35).collect();
                            let tip = arc[10];
                            let tangent = Vec2::angled(start + 2.0 + std::f32::consts::FRAC_PI_2);
                            p.add(egui::Shape::line(arc, Stroke::new(1.65, Color32::WHITE)));
                            p.add(egui::Shape::convex_polygon(vec![
                                tip + tangent * 2.3,
                                tip - tangent * 0.9 + tangent.rot90() * 1.95,
                                tip - tangent * 0.9 - tangent.rot90() * 1.95,
                            ], Color32::WHITE, Stroke::NONE));
                        }
                    } else if k == 17 {
                        // серый полупрозрачный «призрак» объекта с пунктирным краем и зелёная стрелка возврата
                        let c = rc.center() + Vec2::splat(if down { 1. } else { 0. });
                        let alpha = if *on { 255 } else { 90 };
                        let body = Rect::from_center_size(c + Vec2::new(-2.0, 1.0), Vec2::new(12.0, 11.0));
                        p.rect_filled(body, 1.0, Color32::from_rgba_unmultiplied(150, 150, 158, alpha / 2));
                        let edge = Color32::from_rgba_unmultiplied(70, 70, 78, alpha);
                        let pts = [body.left_top(), body.right_top(), body.right_bottom(), body.left_bottom(), body.left_top()];
                        for w2 in pts.windows(2) {
                            let (a0, b0) = (w2[0], w2[1]);
                            let n = ((b0 - a0).length() / 2.0).floor() as i32;
                            for j in (0..n).step_by(2) { let t0 = j as f32 / n as f32; let t1 = (j + 1) as f32 / n as f32; p.line_segment([a0 + (b0 - a0) * t0, a0 + (b0 - a0) * t1], Stroke::new(1.0, edge)); }
                        }
                        let green = Color32::from_rgba_unmultiplied(40, 150, 60, alpha);
                        let ac = c + Vec2::new(4.5, -3.5);
                        let arc: Vec<_> = (0..=8).map(|i| ac + Vec2::angled(-0.4 + i as f32 * 0.42) * 3.6).collect();
                        let tip = arc[0];
                        p.add(egui::Shape::line(arc, Stroke::new(1.6, green)));
                        p.add(egui::Shape::convex_polygon(vec![tip + Vec2::new(-2.6, -1.4), tip + Vec2::new(2.2, -2.4), tip + Vec2::new(0.6, 2.4)], green, Stroke::NONE));
                    } else if let Some(t) = self.icons.tb.get(*ic) {
                        let off = if down { 1.0 } else { 0.0 };
                        let ir = super::icons::snap(ctx, Pos2::new(rc.center().x + off - 0.5, rc.center().y + off - 0.5));
                        let tint = if *on { Color32::WHITE } else { Color32::from_white_alpha(70) };
                        p.image(t.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
                    }
                    // в режиме отдельных окон подсказка — своим окном поверх всех: иначе её закрывает Object Window
                    let resp = if self.st.sep_windows { if resp.hovered() { tb_tip = Some((tl(tip).to_string(), rc.left_bottom())); } resp } else { resp.on_hover_text(tl(tip)) };
                    if *on && resp.clicked() { hit = Some(k); }
                    let _ = k;
                }
            });
            ui.add_space(2.0);
        });
        if self.st.sep_windows { self.float_tip(ctx, tb_tip); }
        match hit {
            Some(0) => self.open_data_files(),
            Some(1) => { self.do_save(None); },
            Some(2) => self.open_tool(Kind::Prefs, "Preferences", [1320.0, 870.0]),
            Some(3) => self.do_undo(),
            Some(4) => self.do_redo(),
            Some(5) => self.r3.snap_grid = !self.r3.snap_grid,
            Some(6) => self.r3.snap_angle = !self.r3.snap_angle,
            Some(7) => self.land_toggle(),
            Some(8) => { self.pg_toggle(); }
            Some(9) => self.r3.bright = !self.r3.bright,
            Some(10) => self.r3.fog_on = !self.r3.fog_on,
            Some(11) => { self.open_dialogue_win(None, None); },
            Some(12) => self.open_scripts(),
            Some(13) => self.open_sel(super::lists::LK::Sound),
            Some(14) => self.show_launch = true,
            Some(15) => { self.set_object_tiles(!self.st.tiles); ctx.request_repaint(); }
            Some(17) => { let on = !self.r3.show_deleted; self.set_show_deleted(on); ctx.request_repaint(); }
            Some(16) => {
                if self.r3.edit.is_some() || self.r3.pg_drag.is_some() || self.r3.land_stroke.is_some() {
                    self.log(tl("Finish the current drag before reloading resources."));
                } else {
                    self.refresh_resources();
                    self.log(tl("Resource caches refreshed."));
                    if let Some(mo2) = &self.assets.mo2 {
                        let text = format!("{} {} ({} {})", tl("Mod Organizer: mod folders of the profile are searched directly:"), mo2.profile, mo2.roots.len(), tl("folders"));
                        self.log(text);
                    }
                    ctx.request_repaint();
                }
            }
            _ => {}
        }
    }

    pub fn load_cv_objects(&mut self, (f, r): (usize, usize)) {
        self.cv_objs.clear();
        self.cv_osel = None;
        self.cv_for = Some((f, r));
        self.ensure_door_idx();
        let masters = super::render::masters_of(&self.files[f]);
        let own = self.files[f].name().to_lowercase();
        // как в TES CS звёздочка значит «объект из активного плагина поверх мастеров»; в объединённом плагине без мастеров так помечалось бы всё
        let has_masters = !masters.is_empty() && Some(f) == self.active;
        // как TES CS: объекты ячейки из всех загруженных файлов (мастера и плагины по порядку загрузки, поздний файл правит ранний);
        // при «Show modified only» остаются только объекты, добавленные или изменённые активным плагином
        let only = self.cv_only_mod;
        let ck = super::r3edit::rec_cell_key(&self.files[f], r);
        let mut group: Vec<(usize, usize)> = vec![];
        if let Some(k) = &ck {
            for (fi, file) in self.files.iter().enumerate() {
                for ri in 1..file.recs.len() {
                    if &file.recs[ri].tag == b"CELL" && !file.recs[ri].hidden && super::r3edit::rec_cell_key(file, ri).as_ref() == Some(k) { group.push((fi, ri)); }
                }
            }
        }
        if group.is_empty() { group.push((f, r)); }
        let item_tags: [&[u8; 4]; 22] = [b"STAT", b"DOOR", b"MISC", b"WEAP", b"CONT", b"CREA", b"LIGH", b"NPC_", b"ARMO", b"CLOT", b"REPA", b"ACTI", b"APPA", b"LOCK", b"PROB", b"INGR", b"BOOK", b"ALCH", b"LEVI", b"LEVC", b"SPEL", b"BODY"];
        let mut list: Vec<(CvObj, bool, bool, bool)> = vec![]; // объект, из активного плагина, удалён, удалён поверх более раннего файла
        let mut ix: HashMap<(String, u32), usize> = HashMap::new();
        for (fi, ri) in group {
            let fmasters = super::render::masters_of(&self.files[fi]);
            let fown = self.files[fi].name().to_lowercase();
            let Ok(v) = self.files[fi].record_json(ri) else { continue };
            let Some(refs) = v.get("references").and_then(|x| x.as_array()) else { continue };
            let from_active = Some(fi) == self.active;
            for it in refs.iter() {
                let id = it.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let lc = id.to_lowercase();
                let mut ty = String::new();
                for t in item_tags.iter() {
                    if self.win.contains_key(&(String::from_utf8_lossy(&t[..]).to_string(), lc.clone())) { ty = type_title(t).to_string(); break; }
                }
                let ownr = it.get("owner").and_then(|x| x.as_str()).map(|s| s.to_string()).or_else(|| it.get("owner_faction").and_then(|x| x.as_str()).map(|s| (if super::i18n::is_ru() { format!("{s} (фракция)") } else { format!("{s} (faction)") }))).unwrap_or_default();
                let mi = it.get("mast_index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                let owner = if mi == 0 { fown.clone() } else { fmasters.get(mi - 1).cloned().unwrap_or_default().to_lowercase() };
                let num = it.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                let deleted = it.get("deleted").is_some();
                let star = from_active && has_masters;
                // подсветка как в окне объектов: синий — новый объект плагина, зеленый — плагин меняет объект мастера
                let hl = if star && self.st.hl_mod { if mi == 0 { 2 } else { 1 } } else { 0 };
                let o = CvObj { id: if star { format!("{id} *") } else { id }, ty, own: ownr, key: CvKey::Ref(owner.clone(), num), hl, deleted: false };
                match ix.get(&(owner.clone(), num)) {
                    // удаление объекта, который был в более раннем файле: его можно показать и восстановить
                    Some(&i) => { let ghost = deleted && !list[i].2; let o = if ghost && o.ty.is_empty() { CvObj { ty: list[i].0.ty.clone(), ..o } } else { o }; list[i] = (o, from_active, deleted, ghost) }
                    None => { ix.insert((owner, num), list.len()); list.push((o, from_active, deleted, false)); }
                }
            }
        }
        let _ = (&masters, &own);
        let show_deleted = self.r3.show_deleted;
        for (mut o, mine, deleted, ghost) in list.into_iter().take(20000) {
            if deleted && !(show_deleted && mine && ghost) { continue; }
            o.deleted = deleted;
            if only && !mine { continue; }
            self.cv_objs.push(o);
        }
        // как TES CS: по стрелке DoorMarker на каждую дверь других ячеек, ведущую сюда
        if let Some(ck) = ck.filter(|_| !only) {
            for d in self.door_markers_of(&ck) {
                self.cv_objs.push(CvObj { id: "DoorMarker".to_string(), ty: type_title(b"STAT").to_string(), own: String::new(), key: CvKey::Marker(d.pos), hl: 0, deleted: false });
            }
        }
        self.sort_cv_objs();
    }

    /// объекты ячейки так, как их видит Cell View: из всех загруженных файлов, поздний файл правит ранний, без удалённых
    pub fn cell_clip_items(&self, f: usize, r: usize) -> Vec<super::render::ClipItem> {
        let Some(key) = super::r3edit::rec_cell_key(&self.files[f], r) else { return vec![] };
        let mut items: Vec<Option<super::render::ClipItem>> = vec![];
        let mut ix: HashMap<(String, u64), usize> = HashMap::new();
        for (fi, file) in self.files.iter().enumerate() {
            let masters = super::render::masters_of(file);
            let own = file.name().to_lowercase();
            for ri in 1..file.recs.len() {
                if &file.recs[ri].tag != b"CELL" || file.recs[ri].hidden || super::r3edit::rec_cell_key(file, ri).as_ref() != Some(&key) { continue; }
                let Ok(v) = file.record_json(ri) else { continue };
                let Some(refs) = v.get("references").and_then(|x| x.as_array()) else { continue };
                for it in refs {
                    let mi = it.get("mast_index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                    let owner = if mi == 0 { own.clone() } else { masters.get(mi - 1).cloned().unwrap_or_default().to_lowercase() };
                    let num = it.get("refr_index").and_then(|x| x.as_u64()).unwrap_or(0);
                    let v3 = |k: &str| -> [f32; 3] {
                        let a = it.get(k).and_then(|x| x.as_array());
                        std::array::from_fn(|i| a.and_then(|a| a.get(i)).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32)
                    };
                    let item = (it.get("deleted").is_none() && it.get("id").and_then(|x| x.as_str()).is_some_and(|s| !s.is_empty())).then(|| super::render::ClipItem {
                        template: it.clone(), pos: v3("translation"), rot: v3("rotation"),
                        sc: it.get("scale").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32, cell: Some(key.clone()),
                    });
                    match ix.get(&(owner.clone(), num)) {
                        Some(&i) => items[i] = item,
                        None => { ix.insert((owner, num), items.len()); items.push(item); }
                    }
                }
            }
        }
        items.into_iter().flatten().collect()
    }

    /// Cell View → «Скопировать содержимое ячейки»: все объекты в буфер окна рендера, вставка там же по Ctrl+V
    pub fn copy_cell_contents(&mut self, ctx: &egui::Context, f: usize, r: usize) {
        let items = self.cell_clip_items(f, r);
        if items.is_empty() { self.log(tl("The cell has no objects to copy")); return; }
        let n = items.len();
        ctx.copy_text(format!("MFRCS objects: {n}"));
        self.r3.clip = items;
        self.log(if super::i18n::is_ru() { format!("Скопировано объектов ячейки: {n}. Вставка в окне рендера: Ctrl+V под курсор, Ctrl+Shift+V без выделения на прежние координаты") }
            else { format!("Cell objects copied: {n}. Paste in the Render Window: Ctrl+V under the cursor, Ctrl+Shift+V with nothing selected at the original coordinates") });
    }
}

impl App {
    /// сортировка списка объектов правой части Cell View по выбранной колонке
    pub fn sort_cv_objs(&mut self) {
        let Some((c, asc)) = self.cv_osort else { return };
        let key = |o: &CvObj| -> String { match c { 0 => o.id.trim_end_matches(" *").to_lowercase(), 1 => o.ty.to_lowercase(), _ => o.own.to_lowercase() } };
        self.cv_objs.sort_by(|a, b| { let o = key(a).cmp(&key(b)); if asc { o } else { o.reverse() } });
    }
}

pub fn ref_count(raw: &[u8]) -> u32 {
    let mut q = 16;
    let mut n = 0;
    while q + 8 <= raw.len() {
        let l = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
        if &raw[q..q + 4] == b"FRMR" { n += 1; }
        q += 8 + l;
    }
    n
}
impl App {
    pub fn windows(&mut self, ctx: &egui::Context) {
        // ---- подтверждение удаления: отдельное окно поверх всех (иначе прячется за формами) ----
        if let Some((f, r)) = self.confirm_delete {
            let name = tools::label(&self.files[f].recs[r]);
            let can_hard = Some(f) == self.active;
            let is_del = self.files[f].recs[r].deleted();
            let overrides = can_hard && self.files.iter().enumerate().any(|(i, pf)| Some(i) != self.active && pf.recs.iter().any(|x| x.tag == self.files[f].recs[r].tag && x.id == self.files[f].recs[r].id && !x.hidden));
            let n_inf = if can_hard && &self.files[f].recs[r].tag == b"DIAL" { self.dial_children(f, r).len() } else { 0 };
            // копии в ячейках и строки списков, которые после удаления станут битыми ссылками (TES CS ругается на них при загрузке)
            let uses_id = egui::Id::new("confirm_delete_uses");
            let rec_id = self.files[f].recs[r].id.clone();
            let cached: Option<(usize, usize, usize, usize, bool)> = ctx.data(|d| d.get_temp(uses_id));
            let (n_refs, n_lists, mut drop_uses) = match cached {
                Some((cf, cr, a, b, on)) if (cf, cr) == (f, r) => (a, b, on),
                _ => {
                    let (a, b) = if is_del || matches!(&self.files[f].recs[r].tag, b"DIAL" | b"INFO" | b"CELL" | b"LAND" | b"PGRD" | b"TES3") { (0, 0) } else { let (x, y) = self.dangling_uses(&rec_id); (x.len(), y.len()) };
                    (a, b, true)
                }
            };
            let mut act = 0;
            let mut b = egui::ViewportBuilder::default().with_title(tl("Delete record?")).with_inner_size([560.0, if n_inf > 0 { 240.0 } else { 215.0 }]).with_resizable(false).with_always_on_top().with_minimize_button(false).with_maximize_button(false);
            if let Some(i) = app_icon() { b = b.with_icon(i); }
            if let Some(o) = ctx.input(|i| i.viewport().outer_rect) { let c = o.center(); b = b.with_position(egui::pos2(c.x - 280.0, c.y - 95.0)); }
            ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("mfrcs_confirm_delete"), b, |ctx, class| {
                if ctx.input(|i| i.viewport().close_requested()) { act = 3; }
                let mut body = |ui: &mut egui::Ui| {
                    ui.add_space(4.0);
                    ui.label(format!("«{name}»"));
                    ui.add_space(4.0);
                    ui.label(tl("Mark as deleted: the record stays in the plugin with the DELETED flag (as in CS)."));
                    ui.label(tl("Cut out: the record is removed from the plugin completely."));
                    if n_inf > 0 { ui.label(RichText::new(format!("{} {n_inf}", tl("Mark as deleted leaves the topic's responses in the plugin, Cut out removes them too:"))).color(Color32::from_rgb(200, 90, 60))); }
                    if !can_hard { ui.label(RichText::new(tl("The record belongs to a master file, cutting out is not possible.")).weak()); }
                    else if overrides { ui.label(RichText::new(tl("The plugin overrides a master record: after cutting out, the master version is shown again.")).weak()); }
                    if n_refs + n_lists > 0 {
                        ui.add_space(4.0);
                        ui.checkbox(&mut drop_uses, format!("{} {n_refs}, {} {n_lists}", tl("Also remove its placed copies in cells:"), tl("entries in leveled lists and inventories:")));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if is_del { if w::mbtn(ui, tl("Undelete")).clicked() { act = 4; } }
                        else if w::mbtn(ui, tl("Mark as deleted")).clicked() { act = 1; }
                        if w::mbtn_en(ui, can_hard, tl("Cut out of plugin")).clicked() { act = 2; }
                        if w::mbtn(ui, tl("Cancel")).clicked() { act = 3; }
                    });
                };
                if class == egui::ViewportClass::Embedded {
                    egui::Window::new(tl("Delete record?")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| body(ui));
                } else {
                    egui::CentralPanel::default().show(ctx, |ui| body(ui));
                }
            });
            ctx.data_mut(|d| d.insert_temp(uses_id, (f, r, n_refs, n_lists, drop_uses)));
            // после «вырезать» переопределения ID остаётся в мастере, и ссылки на него не битые
            if drop_uses && n_refs + n_lists > 0 && (act == 1 || (act == 2 && !overrides)) {
                if act == 1 { self.delete_rec(f, r); } else { self.hard_delete_rec(f, r); }
                let (a, b) = self.remove_dangling_uses(&rec_id);
                self.log(if super::i18n::is_ru() { format!("Удалено копий в ячейках: {a}, строк в списках и инвентарях: {b}") } else { format!("Removed placed copies: {a}, list and inventory entries: {b}") });
                act = 5;
            }
            if act != 0 { ctx.data_mut(|d| d.remove::<(usize, usize, usize, usize, bool)>(uses_id)); }
            match act {
                5 => { self.confirm_delete = None; }
                1 => { self.delete_rec(f, r); self.confirm_delete = None; }
                2 => { self.hard_delete_rec(f, r); self.confirm_delete = None; }
                3 => { self.confirm_delete = None; }
                4 => { self.undelete_rec(f, r); self.confirm_delete = None; }
                _ => {}
            }
        }

        // ---- выбор плагинов (Data Files) ----
        match self.data_window(ctx) {
            super::datawin::DataOut::Load(paths, active) => { self.data = None; self.request_load(paths, active); }
            super::datawin::DataOut::Cancel => { self.data = None; }
            super::datawin::DataOut::Keep => {}
        }

        self.region_paint_window(ctx);

        // ---- ход операции MFRJSON (преобразование, маркеры) ----
        self.rename_step();
        self.repl_step(ctx);
        self.hl_step(ctx);
        if self.mj_show {
            let mut open = true;
            let busy = self.merge_busy.load(std::sync::atomic::Ordering::Relaxed);
            let title = format!("MFRJSON: {}", self.mj_title);
            let sep = self.st.sep_windows;
            top_win(ctx, sep, "mj_job", &title.clone(), egui::Window::new(title).id(egui::Id::new("mj_job")).default_size([520.0, 300.0]), 520.0, Some(egui::vec2(560.0, 340.0)), Some(&mut open), |ui| {
                if busy { ui.add(egui::ProgressBar::new(mfrjson::PROGRESS.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0).show_percentage()); ctx.request_repaint_after(std::time::Duration::from_millis(200)); }
                else { ui.label(RichText::new((if super::i18n::is_ru() { "Готово" } else { "Done" })).strong()); }
                egui::ScrollArea::vertical().stick_to_bottom(true).max_height(240.0).show(ui, |ui| {
                    if let Ok(l) = mfrjson::LOG.lock() { for s in l.iter() { ui.label(RichText::new(s).monospace()); } }
                });
            });
            if !open { self.mj_show = false; }
        }


        if !self.files.is_empty() {
            use std::sync::atomic::{AtomicBool, Ordering};
            static D1: AtomicBool = AtomicBool::new(false);
            if std::env::var("MFRCS_OPENSR").is_ok() && !D1.swap(true, Ordering::Relaxed) { self.open_sr(); }
            if let Ok(v) = std::env::var("MFRCS_OPENTOOL") { static D2: AtomicBool = AtomicBool::new(false); if !D2.swap(true, Ordering::Relaxed) { match v.as_str() { "land" => { self.land_toggle(); } "starts" => { self.open_starts(); } "move" => { self.move_selftest(); } "prefs" => { self.open_dlg("Preferences", [1320.0, 870.0], Kind::Prefs); } "layers" => { self.open_tool(Kind::Layers, "Layers", [250.0, 400.0]); } "mj" => { self.open_mfrjson(); } "merge" => { self.open_merge(); } "refnums" => { self.open_refnums(); } x if x.starts_with("refsync") => { self.open_refsync(); if let Some((a, b)) = x.strip_prefix("refsync:").and_then(|v| v.split_once('|')) { for d in self.pending.iter_mut().chain(self.dlgs.iter_mut()) { if let Kind::RefSync(r) = &mut d.kind { r.set_paths(a, b); } } } } "data" => { self.open_data_files(); } x if x.starts_with("script:") => { self.open_scripts(); let id = x[7..].to_lowercase(); let loc = self.win.get(&("SCPT".to_string(), id.clone())).copied(); for d in self.pending.iter_mut().chain(self.dlgs.iter_mut()) { if let Kind::Script(sw) = &mut d.kind { sw.filter = id.clone(); if let Some(l) = loc { sw.sel = Some(l); sw.text = self.files[l.0].record_json(l.1).ok().map(|v| super::widgets::gs(&v, "/text").replace("\r\n", "\n")).unwrap_or_default(); sw.orig = sw.text.clone(); } } } } x if x.starts_with("esmesp") => { self.open_esmesp(); if let Some(p) = x.strip_prefix("esmesp:") { for d in self.pending.iter_mut().chain(self.dlgs.iter_mut()) { if let Kind::EsmEsp(e) = &mut d.kind { e.set_src(p); } } } } _ => { self.search_text = "the".into(); self.run_search(); self.open_tool(Kind::Search, "Text Finder", [900.0, 700.0]); } } } }
            static D2: AtomicBool = AtomicBool::new(false);
            if let Ok(spec) = std::env::var("MFRCS_SRPREV") { if !D2.swap(true, Ordering::Relaxed) { self.sr_selfprev(&spec); } }
            static D3: AtomicBool = AtomicBool::new(false);
            static D4: AtomicBool = AtomicBool::new(false);
            // проверка вида форм: по очереди открывает все формы и окна (MFRCS_FORMCYCLE=секунды)
            if let Ok(sec) = std::env::var("MFRCS_FORMCYCLE") { self.form_cycle(&ctx, sec.parse().unwrap_or(6.0)); }
            // проверка переименования темы: MFRCS_RENTEST=старое|новое|файл (сохраняет активный файл туда и выходит)
            static D5: AtomicBool = AtomicBool::new(false);
            if let Ok(spec) = std::env::var("MFRCS_RENTEST") { if self.active.is_some() && !self.files.is_empty() && !D5.swap(true, Ordering::Relaxed) {
                let spec = std::fs::read_to_string(&spec).unwrap_or(spec);
                let p: Vec<&str> = spec.trim().split('|').collect();
                if p.len() == 3 {
                    match self.win.get(&("DIAL".to_string(), p[0].to_string())).copied() {
                        Some((f, r)) => { self.dl_rename_topic(f, r, p[1]); if let Some(a) = self.active { let _ = self.files[a].save(p[2]); } }
                        None => self.log(format!("no topic {}; files {}", p[0], self.files.len())),
                    }
                    let _ = std::fs::write(format!("{}.log", p[2]), self.log.join("\n"));
                }
                std::process::exit(0);
            } }
            // проверка автоподбора заклинаний NPC: MFRCS_SPTEST=файл (список ID через запятую в файле.in), пишет файл и выходит
            if let Ok(out) = std::env::var("MFRCS_SPTEST") { if !D5.swap(true, Ordering::Relaxed) {
                let ids = std::fs::read_to_string(format!("{out}.in")).unwrap_or_default();
                let mut res = String::new();
                for id in ids.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()) {
                    let Some(&(f, r)) = self.win.get(&("NPC_".to_string(), id.to_lowercase())) else { res += &format!("{id}\t?\n"); continue };
                    let Ok(v) = self.files[f].record_json(r) else { continue };
                    let Some(c) = self.actor_calc(&v) else { res += &format!("{id}\tnocalc\n"); continue };
                    let sp = self.autocalc_npc_spells(&c.attrs, &c.skills, &w_gs(&v, "/race"));
                    res += &format!("{id}\t{}\n", sp.join("|").to_lowercase());
                }
                let _ = std::fs::write(&out, res);
                std::process::exit(0);
            } }
            if let Ok(spec) = std::env::var("MFRCS_IMPTEST") { if !D4.swap(true, Ordering::Relaxed) { if let Some((k, p)) = spec.split_once('|') { self.imp_selftest(k.parse().unwrap_or(0), std::path::Path::new(p)); } } }
            if let Ok(spec) = std::env::var("MFRCS_IMPFILE") { if !D3.swap(true, Ordering::Relaxed) { if let Some((k, p)) = spec.split_once('|') { self.import_path(k.parse().unwrap_or(0), std::path::Path::new(p)); } } }
        }
        if let Ok(spec) = std::env::var("MFRCS_SRTEST") {
            use std::sync::atomic::{AtomicBool, Ordering};
            static DONE: AtomicBool = AtomicBool::new(false);
            if self.active.is_some() && !DONE.swap(true, Ordering::Relaxed) { self.sr_selftest(&spec); }
        }
        if let Ok(dir) = std::env::var("MFRCS_EXPORT") {
            use std::sync::atomic::{AtomicBool, Ordering};
            static DONE: AtomicBool = AtomicBool::new(false);
            if self.active.is_some() && !DONE.swap(true, Ordering::Relaxed) { self.export_all_to(std::path::Path::new(&dir), false); self.export_all_to(std::path::Path::new(&dir), true); }
        }
        if let Ok(out) = std::env::var("MFRCS_CVTEST") {
            use std::sync::atomic::{AtomicBool, Ordering};
            static DONE: AtomicBool = AtomicBool::new(false);
            if let Some(a) = self.active { if !DONE.swap(true, Ordering::Relaxed) {
                let mut lines = vec![];
                let cells: Vec<(usize, usize)> = (1..self.files[a].recs.len()).filter(|&r| &self.files[a].recs[r].tag == b"CELL").map(|r| (a, r)).collect();
                for (f, r) in cells.into_iter().take(400) {
                    let keep = self.cv_only_mod;
                    self.cv_only_mod = false; self.load_cv_objects((f, r)); let all = self.cv_objs.len(); let stars = self.cv_objs.iter().filter(|o| o.id.ends_with(" *")).count(); let dm = self.cv_objs.iter().filter(|o| o.id == "DoorMarker").count();
                    self.cv_only_mod = true; self.load_cv_objects((f, r)); let only = self.cv_objs.len(); let dm2 = self.cv_objs.iter().filter(|o| o.id == "DoorMarker").count();
                    self.cv_only_mod = keep;
                    lines.push(format!("{}\tall={all}\tstars={stars}\tdm={dm}\tonly={only}\tdm_only={dm2}", self.files[f].recs[r].id));
                    if self.files[f].recs[r].id == "Mamshar-Disamus Camp" {
                        lines.push(format!("Modified NPCs: {:?}", self.cv_objs.iter()
                            .filter(|o| o.ty == type_title(b"NPC_")).map(|o| &o.id).collect::<Vec<_>>()));
                    }
                }
                let _ = std::fs::write(&out, lines.join("\n"));
            } }
        }
        if let Ok(name) = std::env::var("MFRCS_OPENCELL") {
            use std::sync::atomic::{AtomicBool, Ordering};
            static DONE: AtomicBool = AtomicBool::new(false);
            if !self.files.is_empty() && self.active.is_some() && !DONE.load(Ordering::Relaxed) {
                let nl = if let Some(h) = name.strip_prefix("hex:") { String::from_utf8_lossy(&(0..h.len() / 2).filter_map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()).collect::<Vec<u8>>()).to_lowercase() } else { name.to_lowercase() };
                let grid = name.strip_prefix("grid:").map(|g| g.to_string());
                if let Some((f, r)) = self.cell_list().into_iter().find(|&(f, r)| match &grid { Some(g) => self.files[f].recs[r].extra == *g, None => self.files[f].recs[r].id.to_lowercase().contains(&nl) }) { DONE.store(true, Ordering::Relaxed); self.r3_load_cell(f, r); }
            }
        }
        self.ai_apply_pending();
        if let Some((tag, id)) = self.want_open.take() { ctx.request_repaint(); if &tag == b"SCPT" { self.open_script_id(&id); } else if let Some((f, r)) = self.find_winner(&tag, &id) { self.open_any(f, r); } }
        // ---- о программе ----
        if self.show_about {
            let sep = self.st.sep_windows;
            let mut o = true;
            top_win(ctx, sep, "about", tl("About"), centered_help_window(ctx, tl("About"), "about_centered").collapsible(false).default_width(560.0), 560.0, None, Some(&mut o), |ui| {
                let history = super::packed::history(super::i18n::is_ru());
                if let Some(title) = history.lines().next().and_then(|line| line.strip_prefix("# ")) {
                    ui.heading(title);
                } else {
                    ui.heading(format!("MFR Construction Set {VERSION}"));
                }
                ui.add_space(6.0);
                ui.label((if super::i18n::is_ru() { "Редактор esm/esp Morrowind, изначально разрабатывался для сборки Morrowind [Fullrest Repack], но он подходит для любых плагинов и мастер-файлов esp/esm." } else { "An esm/esp editor for Morrowind, originally developed for the Morrowind [Fullrest Repack] build, but suitable for any esp/esm plugins and masters." }));
                ui.add_space(6.0);
                ui.label((if super::i18n::is_ru() { "Редактируемые плагины совместимы с оригинальным TES CS, при этом есть возможность развернуть любой плагин в формат JSON и обратно." } else { "Edited plugins stay compatible with the original TES CS, and any plugin can be expanded to JSON and back." }));
                ui.add_space(6.0);
                ui.label((if super::i18n::is_ru() { "Нетронутые записи сохраняются байт в байт. Номера существующих объектов (FRMR) сохраняются, новые выделяются выше зарезервированного максимума. Это уменьшает риск для сохранений, но изменения объектов и скриптов могут влиять на уже начатую игру." } else { "Untouched records are saved byte for byte. Existing object numbers (FRMR) are preserved and new numbers are allocated above the reserved maximum. This reduces save risks, but object and script changes may affect an existing playthrough." }));
                ui.add_space(6.0);
                ui.label((if super::i18n::is_ru() { "Авторы: aL & Claude & Codex" } else { "Authors: aL & Claude & Codex" }));
                ui.add_space(8.0);
                if w::mbtn(ui, tl("Version history")).clicked() { self.show_hist = true; }
            });
            if !o { self.show_about = false; }
        }
        if self.show_hist {
            let sep = self.st.sep_windows;
            top_win(ctx, sep, "hist", tl("Version history"), centered_help_window(ctx, tl("Version history"), "history_centered").order(egui::Order::Foreground).default_size([760.0, 560.0]).resizable(true), 760.0, Some(egui::vec2(780.0, 600.0)), Some(&mut self.show_hist), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(ui.available_height()).show(ui, |ui| { ui.label(RichText::new(super::packed::history(super::i18n::is_ru())).monospace()); });
            });
        }
        if self.show_launch {
            let mut close = false;
            let sep = self.st.sep_windows;
            top_win(ctx, sep, "launch", tl("Launch Game"), egui::Window::new(tl("Launch Game")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]), 520.0, None, None, |ui| {
                ui.label(tl("Which engine to launch?"));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    for (open, name) in [(false, "Morrowind (classic)"), (true, "OpenMW")] {
                        if w::button_sz(ui, Some([180.0, 30.0]), true, name).clicked() {
                            let path = if open { find_game(&self.st.openmw_exe, true) } else { find_game(&self.st.game_exe, false) };
                            match path {
                                Some(p) => {
                                    let mut c = std::process::Command::new(&p);
                                    if let Some(d) = p.parent() { c.current_dir(d); }
                                    match c.spawn() { Ok(_) => { self.launch_msg.clear(); close = true; } Err(e) => self.launch_msg = format!("{}: {e}", p.display()) }
                                }
                                None => self.launch_msg = (if open { tl("openmw.exe not found. Set its path in Preferences (Game launch).") } else { tl("Morrowind.exe not found. Set its path in Preferences (Game launch).") }).to_string(),
                            }
                        }
                    }
                    if w::button_sz(ui, Some([100.0, 30.0]), true, tl("Cancel")).clicked() { self.launch_msg.clear(); close = true; }
                });
                if !self.launch_msg.is_empty() { ui.add_space(6.0); ui.label(RichText::new(self.launch_msg.clone()).color(Color32::from_rgb(190, 30, 30))); }
            });
            if close { self.show_launch = false; }
        }
    }
}

/// шрифт как в TES CS (Tahoma / MS Sans Serif из Windows), если он есть; иначе остаётся встроенный
fn load_fonts(ctx: &egui::Context) {
    let done = egui::Id::new("fonts_set");
    if ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(done), true)) { return; }
    let mut fd = super::packed::fonts();
    let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    for name in ["tahoma.ttf", "micross.ttf", "TAHOMA.TTF"] {
        let p = std::path::Path::new(&win).join("Fonts").join(name);
        if let Ok(bytes) = std::fs::read(&p) {
            fd.font_data.insert("cs".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            fd.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "cs".into());
            break;
        }
    }
    ctx.set_fonts(fd);
}

/// Формы-окна становятся «дочерними по владению» главного окна (как диалоги в TES CS): без «Закрепить» они остаются поверх главного окна
/// (меню, Object Window, Render Window, Cell View), но уходят под другие программы; когда выбрано другое окно редактора, форма не прячется за него случайно.
#[cfg(windows)]
fn own_dialogs() {
    use std::ffi::c_void;
    type H = *mut c_void;
    #[link(name = "user32")] extern "system" {
        fn EnumThreadWindows(tid: u32, f: extern "system" fn(H, isize) -> i32, lp: isize) -> i32;
        fn GetWindowTextW(h: H, b: *mut u16, n: i32) -> i32;
        fn GetWindow(h: H, c: u32) -> H;
        fn IsWindowVisible(h: H) -> i32;
        fn SetWindowLongPtrW(h: H, i: i32, v: isize) -> isize;
        fn GetWindowLongPtrW(h: H, i: i32) -> isize;
        fn SetWindowPos(h: H, after: H, x: i32, y: i32, cx: i32, cy: i32, f: u32) -> i32;
    }
    #[link(name = "kernel32")] extern "system" { fn GetCurrentThreadId() -> u32; }
    struct St { main: H, others: Vec<H> }
    extern "system" fn cb(h: H, lp: isize) -> i32 {
        let st = unsafe { &mut *(lp as *mut St) };
        unsafe {
            if IsWindowVisible(h) == 0 || !GetWindow(h, 4).is_null() { return 1; }
            let mut b = [0u16; 64];
            let n = GetWindowTextW(h, b.as_mut_ptr(), 64).max(0) as usize;
            let t = String::from_utf16_lossy(&b[..n]);
            if t.starts_with("MFR Construction Set") { st.main = h; } else if !t.is_empty() && t != "mfrcs_menu" { st.others.push(h); }
        }
        1
    }
    let mut st = St { main: std::ptr::null_mut(), others: Vec::new() };
    unsafe {
        EnumThreadWindows(GetCurrentThreadId(), cb, &mut st as *mut St as isize);
        if st.main.is_null() { return; }
        // новое окно: привязывается к главному и один раз поднимается наверх (дальше порядок окон задает пользователь)
        for o in st.others { if GetWindowLongPtrW(o, -8) != st.main as isize { SetWindowLongPtrW(o, -8, st.main as isize); SetWindowPos(o, std::ptr::null_mut(), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010); } }
    }
}
#[cfg(not(windows))]
fn own_dialogs() {}

/// вырезать в окнах, привязанных к главному, дыры по прямоугольникам меню (экранные пиксели); пустой список убирает дыры
#[cfg(windows)]
fn hole_dialogs(holes: &[[i32; 4]]) {
    use std::ffi::c_void;
    type H = *mut c_void;
    #[repr(C)] struct R { l: i32, t: i32, r: i32, b: i32 }
    #[link(name = "user32")] extern "system" {
        fn EnumThreadWindows(tid: u32, f: extern "system" fn(H, isize) -> i32, lp: isize) -> i32;
        fn GetWindowTextW(h: H, b: *mut u16, n: i32) -> i32;
        fn GetWindowLongPtrW(h: H, i: i32) -> isize;
        fn GetWindowRect(h: H, r: *mut R) -> i32;
        fn SetWindowRgn(h: H, rgn: H, redraw: i32) -> i32;
    }
    #[link(name = "gdi32")] extern "system" {
        fn CreateRectRgn(l: i32, t: i32, r: i32, b: i32) -> H;
        fn CombineRgn(d: H, a: H, b: H, mode: i32) -> i32;
        fn DeleteObject(h: H) -> i32;
    }
    #[link(name = "kernel32")] extern "system" { fn GetCurrentThreadId() -> u32; }
    struct St { main: H, all: Vec<H> }
    extern "system" fn cb(h: H, lp: isize) -> i32 {
        let st = unsafe { &mut *(lp as *mut St) };
        let mut b = [0u16; 64];
        let n = unsafe { GetWindowTextW(h, b.as_mut_ptr(), 64) }.max(0) as usize;
        if String::from_utf16_lossy(&b[..n]).starts_with("MFR Construction Set") { st.main = h; }
        st.all.push(h);
        1
    }
    let mut st = St { main: std::ptr::null_mut(), all: Vec::new() };
    unsafe {
        EnumThreadWindows(GetCurrentThreadId(), cb, &mut st as *mut St as isize);
        if st.main.is_null() { return; }
        for &o in &st.all {
            if o == st.main || GetWindowLongPtrW(o, -8) != st.main as isize { continue; }
            let mut wr = R { l: 0, t: 0, r: 0, b: 0 };
            if GetWindowRect(o, &mut wr) == 0 { continue; }
            let cut: Vec<&[i32; 4]> = holes.iter().filter(|h| h[0] < wr.r && h[2] > wr.l && h[1] < wr.b && h[3] > wr.t).collect();
            if cut.is_empty() { SetWindowRgn(o, std::ptr::null_mut(), 1); continue; }
            let rgn = CreateRectRgn(0, 0, wr.r - wr.l, wr.b - wr.t);
            for h in cut {
                let hr = CreateRectRgn(h[0] - wr.l, h[1] - wr.t, h[2] - wr.l, h[3] - wr.t);
                CombineRgn(rgn, rgn, hr, 4);
                DeleteObject(hr);
            }
            SetWindowRgn(o, rgn, 1);
        }
    }
}
#[cfg(not(windows))]
fn hole_dialogs(_: &[[i32; 4]]) {}

/// один масштаб для всех окон (до того, как winit включит масштаб по каждому монитору)
#[cfg(windows)]
fn system_dpi_aware() {
    use std::ffi::c_void;
    #[link(name = "kernel32")] extern "system" {
        fn GetModuleHandleA(n: *const u8) -> *mut c_void;
        fn GetProcAddress(m: *mut c_void, n: *const u8) -> *mut c_void;
    }
    unsafe {
        let m = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if m.is_null() { return; }
        let f = GetProcAddress(m, b"SetProcessDpiAwarenessContext\0".as_ptr());
        if f.is_null() { return; }
        let f: extern "system" fn(isize) -> i32 = std::mem::transmute(f);
        f(-2); // DPI_AWARENESS_CONTEXT_SYSTEM_AWARE
    }
}

/// не больше ~144 кадров в секунду (вертикальная синхронизация выключена)
fn frame_limit() {
    use std::sync::Mutex;
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut l = LAST.lock().unwrap();
    if let Some(t) = *l {
        let min = std::time::Duration::from_micros(6900);
        let e = t.elapsed();
        if e < min { std::thread::sleep(min - e); }
    }
    *l = Some(std::time::Instant::now());
}

static MENU_PRESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MENU_ESC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// запомнить клик мыши и Escape в окне редактора (для закрытия открытого меню); вызывается в каждом окне
pub fn menu_note(ctx: &egui::Context) {
    let (p, e) = ctx.input(|i| (i.pointer.any_pressed(), i.key_pressed(egui::Key::Escape)));
    if p { MENU_PRESS.store(true, std::sync::atomic::Ordering::Relaxed); }
    if e { MENU_ESC.store(true, std::sync::atomic::Ordering::Relaxed); }
}

/// состояние для закрытия меню: (нажата кнопка мыши, нажат Escape, активна чужая программа)
#[cfg(windows)]
fn menu_poll(prev: &mut [bool; 2]) -> (bool, bool, bool) {
    use std::ffi::c_void;
    #[link(name = "user32")] extern "system" {
        fn GetAsyncKeyState(k: i32) -> i16;
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(h: *mut c_void, pid: *mut u32) -> u32;
    }
    #[link(name = "kernel32")] extern "system" { fn GetCurrentProcessId() -> u32; }
    unsafe {
        let down = |k| GetAsyncKeyState(k) as u16 & 0x8001 != 0;
        let m = down(0x01) || down(0x02) || down(0x04);
        let e = down(0x1B);
        let (pm, pe) = (prev[0], prev[1]);
        *prev = [m, e];
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        if !fg.is_null() { GetWindowThreadProcessId(fg, &mut pid); }
        (m && !pm, e && !pe, !fg.is_null() && pid != GetCurrentProcessId())
    }
}
#[cfg(not(windows))]
fn menu_poll(_: &mut [bool; 2]) -> (bool, bool, bool) { (false, false, false) }

/// окна меню не забирают фокус у главного окна (как меню Windows) и не попадают на панель задач
#[cfg(windows)]
fn menu_noactivate(rad: i32) {
    use std::ffi::c_void;
    type H = *mut c_void;
    #[link(name = "user32")] extern "system" {
        fn EnumThreadWindows(tid: u32, f: extern "system" fn(H, isize) -> i32, lp: isize) -> i32;
        fn GetWindowTextW(h: H, b: *mut u16, n: i32) -> i32;
        fn GetWindowLongPtrW(h: H, i: i32) -> isize;
        fn SetWindowLongPtrW(h: H, i: i32, v: isize) -> isize;
        fn GetClientRect(h: H, r: *mut [i32; 4]) -> i32;
        fn SetWindowRgn(h: H, rgn: H, redraw: i32) -> i32;
    }
    #[link(name = "gdi32")] extern "system" { fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> H; }
    #[link(name = "kernel32")] extern "system" { fn GetCurrentThreadId() -> u32; }
    static DONE: std::sync::Mutex<Vec<(isize, i32, i32, i32)>> = std::sync::Mutex::new(Vec::new());
    extern "system" fn cb(h: H, rad: isize) -> i32 {
        unsafe {
            let mut b = [0u16; 16];
            let n = GetWindowTextW(h, b.as_mut_ptr(), 16).max(0) as usize;
            if String::from_utf16_lossy(&b[..n]) == "mfrcs_menu" {
                let ex = GetWindowLongPtrW(h, -20);
                let want = ex | 0x0800_0000 | 0x80;
                if ex != want { SetWindowLongPtrW(h, -20, want); }
                // скругленные углы как у рамки меню egui
                let mut r = [0i32; 4];
                if GetClientRect(h, &mut r) != 0 && r[2] > 0 {
                    let key = (h as isize, r[2], r[3], rad as i32);
                    let mut d = DONE.lock().unwrap();
                    if !d.contains(&key) {
                        d.retain(|k| k.0 != key.0);
                        if d.len() > 64 { d.clear(); }
                        d.push(key);
                        let d2 = (rad as i32) * 2 + 1;
                        SetWindowRgn(h, CreateRoundRectRgn(0, 0, r[2] + 1, r[3] + 1, d2, d2), 1);
                    }
                }
            }
        }
        1
    }
    unsafe { EnumThreadWindows(GetCurrentThreadId(), cb, rad as isize); }
}
#[cfg(not(windows))]
fn menu_noactivate(_: i32) {}

#[cfg(windows)]
fn cursor_screen() -> Option<(f32, f32)> {
    #[repr(C)] struct Pt { x: i32, y: i32 }
    #[link(name = "user32")] extern "system" { fn GetCursorPos(p: *mut Pt) -> i32; }
    let mut p = Pt { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut p) } != 0 { Some((p.x as f32, p.y as f32)) } else { None }
}
#[cfg(not(windows))]
fn cursor_screen() -> Option<(f32, f32)> { None }



fn centered_help_window(ctx: &egui::Context, title: &str, key: &'static str) -> egui::Window<'static> {
    let pass = ctx.cumulative_pass_nr();
    let state_id = egui::Id::new(("help_window_last_seen", key));
    let reopening = ctx.data_mut(|data| {
        let last = data.get_temp::<u64>(state_id);
        data.insert_temp(state_id, pass);
        last.is_none_or(|last| pass.saturating_sub(last) > 1)
    });
    let center = ctx.screen_rect().center();
    let window = egui::Window::new(title.to_owned()).id(egui::Id::new(key))
        .pivot(egui::Align2::CENTER_CENTER).default_pos(center).constrain(true);
    if reopening { window.current_pos(center) } else { window }
}

/// Окно-вопрос или окно инструмента главного окна.
/// При отдельных окнах это свое окно ОС поверх всех (окно egui внутри главного уходило бы под отдельные окна),
/// иначе обычное окно egui `win`. size: Some - начальный размер (окно можно растягивать), None - по содержимому
/// (width - ширина, по которой переносится текст). open: Some - у окна есть крестик, закрытие сбрасывает флаг.
pub fn top_win<R>(ctx: &egui::Context, sep: bool, key: &str, title: &str, win: egui::Window, width: f32, size: Option<Vec2>, open: Option<&mut bool>, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    if !sep {
        let win = match open { Some(o) => win.open(o), None => win };
        return win.show(ctx, add).and_then(|r| r.inner);
    }
    let sid = egui::Id::new(("mfrcs_top_st", key));
    let nr = ctx.cumulative_pass_nr();
    // (размер, центр, проход последнего показа)
    let st: Option<(Vec2, egui::Pos2, u64)> = ctx.data(|d| d.get_temp(sid));
    let fresh = st.map_or(true, |s| s.2 + 2 < nr);
    let center = match st { Some(s) if !fresh => s.1, _ => ctx.input(|i| i.viewport().outer_rect).map_or(egui::pos2(640.0, 400.0), |o| o.center()) };
    let sz = match st { Some(s) if !fresh => s.0, _ => size.unwrap_or(egui::vec2(width + 16.0, 120.0)) };
    let closable = open.is_some();
    let mut b = egui::ViewportBuilder::default().with_title(title).with_inner_size(sz).with_position(center - sz / 2.0)
        .with_resizable(size.is_some()).with_always_on_top().with_minimize_button(false).with_maximize_button(false).with_close_button(closable);
    if let Some(i) = app_icon() { b = b.with_icon(i); }
    let mut win = Some(win);
    let mut add = Some(add);
    let mut out = None;
    let mut meas = None;
    let mut closed = false;
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(("mfrcs_top", key)), b, |vctx, class| {
        if class == egui::ViewportClass::Embedded {
            let (w, a) = (win.take().unwrap(), add.take().unwrap());
            let mut o = true;
            let w = if closable { w.open(&mut o) } else { w };
            out = w.show(vctx, a).and_then(|r| r.inner);
            if !o { closed = true; }
            return;
        }
        menu_note(vctx);
        if vctx.input(|i| i.viewport().close_requested()) && closable { closed = true; }
        let a = add.take().unwrap();
        egui::CentralPanel::default().show(vctx, |ui| {
            if size.is_none() {
                let r = ui.scope(|ui| { ui.set_max_width(width); a(ui) });
                meas = Some(r.response.rect.size());
                out = Some(r.inner);
            } else {
                out = Some(a(ui));
            }
        });
    });
    let nsz = meas.map_or(sz, |m| egui::vec2((m.x + 16.0).ceil(), (m.y + 16.0).ceil()));
    if nsz != sz { ctx.request_repaint(); }
    ctx.data_mut(|d| d.insert_temp(sid, (nsz, center, nr)));
    if closed { if let Some(o) = open { *o = false; } }
    out
}

