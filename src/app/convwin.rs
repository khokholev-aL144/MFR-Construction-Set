//! Формы меню File: MFRJSON (плагин <-> JSON, слияние, маркеры CS), номера объектов Tribunal/Bloodmoon
//! для слитого МТБ+MFR и обратно, конвертер ESM <-> ESP (как Mod Prepare). Раньше первые две жили в Data Files.

use super::i18n::is_ru;
use super::modprep::{self, Links};
use super::ui::App;
use super::widgets as w;
use eframe::egui::{self, Color32, RichText, Sense, TextEdit, Ui, Vec2};
use mfrcs::refsync::{Conflict, Decisions, ReferenceInfo, Review};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn t<'a>(ru: &'a str, en: &'a str) -> &'a str { if is_ru() { ru } else { en } }

const BTN: [f32; 2] = [150.0, 30.0];
const LW: f32 = 120.0;

/// строка «подпись — утопленное поле — кнопка»; (поле изменено, кнопка нажата)
/// подпись слева у поля, выровнена по левому краю
fn lab(ui: &mut Ui, lw: f32, text: &str) {
    ui.allocate_ui_with_layout(Vec2::new(lw, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.set_min_size(Vec2::new(lw, 28.0)); ui.label(text); });
}

fn path_row(ui: &mut Ui, label: &str, s: &mut String, btn: &str, enabled: bool) -> (bool, bool) { path_row_lw(ui, LW, label, s, btn, enabled) }

fn path_row_lw(ui: &mut Ui, lw: f32, label: &str, s: &mut String, btn: &str, enabled: bool) -> (bool, bool) {
    let mut out = (false, false);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        lab(ui, lw, label);
        // TextEdit с полями занимает на 9 px больше desired_width: кнопка встаёт вровень с правым краем формы
        let fw = (ui.available_width() - BTN[0] - 8.0 - 9.0).max(120.0);
        ui.add_enabled_ui(enabled, |ui| {
            out.0 = w::sunken(ui, TextEdit::singleline(s).desired_width(fw).vertical_align(egui::Align::Center).min_size(Vec2::new(0.0, 28.0))).changed();
            out.1 = w::button_sz(ui, Some(BTN), true, btn).clicked();
        });
    });
    out
}

/// выпадающий список значений по индексу
fn pick(ui: &mut Ui, salt: &str, wd: f32, opts: &[&str], cur: &mut usize) {
    let shown = opts.get(*cur).copied().unwrap_or("");
    w::combo_ui(ui, salt, wd, shown, |ui| { for (i, o) in opts.iter().enumerate() { if ui.selectable_label(*cur == i, *o).clicked() { *cur = i; } } });
}

/// белое утопленное поле со строками журнала mfrjson
fn log_box(ui: &mut Ui, h: f32, salt: &str, show_log: bool) {
    let (rc, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h.max(40.0)), Sense::hover());
    let dark = ui.visuals().dark_mode;
    ui.painter().rect_filled(rc, 0.0, if dark { Color32::from_gray(28) } else { Color32::WHITE });
    let mut lu = ui.new_child(egui::UiBuilder::new().max_rect(rc.shrink(4.0)).layout(egui::Layout::top_down(egui::Align::LEFT)));
    lu.set_clip_rect(rc.shrink(1.0).intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).stick_to_bottom(true).max_height(rc.height() - 8.0).show(&mut lu, |ui| {
        if show_log { if let Ok(l) = mfrjson::LOG.lock() { for s in l.iter() { ui.label(RichText::new(s).monospace()); } } }
    });
    w::bevel(ui.painter(), rc, false, dark);
}

/// полоса хода как в MFRJSON.exe: зелёная во время работы, синяя по окончании, красная при ошибке
fn bar(ui: &mut Ui, state: u8, permille: u32) {
    let (rc, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    let dark = ui.visuals().dark_mode;
    ui.painter().rect_filled(rc, 0.0, if dark { Color32::from_gray(50) } else { Color32::from_gray(220) });
    let k = if state == 1 { permille.min(1000) as f32 / 1000.0 } else if state >= 2 { 1.0 } else { 0.0 };
    let col = match state { 1 => Color32::from_rgb(37, 176, 6), 2 => Color32::from_rgb(0, 120, 215), _ => Color32::from_rgb(200, 40, 40) };
    if k > 0.0 { ui.painter().rect_filled(egui::Rect::from_min_size(rc.min, Vec2::new(rc.width() * k, rc.height())), 0.0, col); }
    w::bevel(ui.painter(), rc, false, dark);
}

/// кнопки справа внизу; возвращает индекс нажатой
fn right_buttons(ui: &mut Ui, status: &str, btns: &[(&str, bool, f32)]) -> Option<usize> {
    let mut hit = None;
    ui.horizontal(|ui| {
        ui.label(status);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (i, (lb, en, wd)) in btns.iter().enumerate().rev() { if w::button_sz(ui, Some([*wd, BTN[1]]), *en, lb).clicked() { hit = Some(i); } }
        });
    });
    hit
}

fn last_failed() -> bool {
    mfrjson::LOG.lock().map(|l| l.iter().rev().take(3).any(|s| s.starts_with("ОШИБКА") || s.starts_with("ERROR") || s.contains("ОШИБКА:") || s.contains("ERROR:"))).unwrap_or(false)
}

fn data_dir() -> PathBuf { super::ui::data_dir_pub() }

// ---------------------------------------------------------------- MFRJSON
pub struct MjWin {
    pub inp: String,
    pub out: String,
    enc: usize,
    ftype: usize,
    fdate: usize,
    info: Option<Result<Vec<String>, String>>,
    info_for: String,
    an: Arc<Mutex<Option<Result<Vec<String>, String>>>>,
    /// 0 — ждёт, 1 — идёт, 2 — готово, 3 — ошибка
    state: u8,
    mine: bool,
    /// результат уже есть: ждём ответа «Заменить / Отмена»
    ask: bool,
}
impl MjWin { pub fn new() -> Self { MjWin { inp: String::new(), out: String::new(), enc: 0, ftype: 0, fdate: 1, info: None, info_for: String::new(), an: Arc::new(Mutex::new(None)), state: 0, mine: false, ask: false } } }

const ENC: [&str; 5] = ["auto", "windows-1251", "windows-1252", "windows-1250", "utf-8"];

fn is_json(s: &str) -> bool { s.to_lowercase().ends_with(".json") }

// ---------------------------------------------------------------- слияние плагинов (окно как в MFRJSON.exe)
const MERGE_TYPES: [&str; 2] = ["ESP", "ESM"];
const MERGE_EXTENSIONS: [&str; 2] = ["esp", "esm"];
pub struct MgWin { priority: [Option<String>; 2], files: Vec<(String, String)>, sel: Option<usize>, out: String, ftype: usize, tr: String, bm: String, state: u8, mine: bool }
impl MgWin { pub fn new() -> Self { MgWin { priority: [None, None], files: vec![], sel: None, out: String::new(), ftype: 0, tr: String::new(), bm: String::new(), state: 0, mine: false } } }

/// правило MFRJSON.exe: Morrowind, Tribunal, Bloodmoon первыми, MFR / EDIT_MFR последними, остальные между ними
fn load_rank(p: &str) -> u32 {
    let n = Path::new(p).file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    if n == "morrowind" { 0 } else if n == "tribunal" { 1 } else if n == "bloodmoon" { 2 } else if n.starts_with("mfr") || n.starts_with("edit_mfr") { 9 } else { 5 }
}

impl MgWin {
    fn add_files(&mut self, new: Vec<String>) {
        let mut new = new;
        new.sort_by_key(|p| (load_rank(p), Path::new(p).file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default()));
        for p in new {
            if !self.files.iter().any(|x| x.0.eq_ignore_ascii_case(&p)) {
                let n = mfrjson::max_ref_index(&p).map(|n| n.to_string()).unwrap_or_else(|| t("нет", "none").into());
                self.files.push((p, n));
            }
        }
        self.files.sort_by_key(|p| load_rank(&p.0)); // сортировка устойчивая: ручной порядок внутри группы сохраняется
        self.sel = None;
        if self.out.is_empty() { if let Some(last) = self.files.last() { self.out = Path::new(&last.0).with_file_name("MERGED").with_extension(MERGE_EXTENSIONS[self.ftype]).to_string_lossy().to_string(); } }
    }
    fn move_sel(&mut self, d: i32) {
        if let Some(i) = self.sel {
            let j = i as i32 + d;
            if j < 0 || j as usize >= self.files.len() { return; }
            self.files.swap(i, j as usize);
            self.sel = Some(j as usize);
        }
    }
}

// ---------------------------------------------------------------- номера объектов
pub struct RnWin { files: Vec<(String, String, bool)>, scanned: bool, ask: u8, state: u8, mine: bool }
impl RnWin { pub fn new() -> Self { RnWin { files: vec![], scanned: false, ask: 0, state: 0, mine: false } } }

// ---------------------------------------------------------------- реф-индексы из старой версии плагина
pub struct RsWin {
    old: String,
    new: String,
    decisions: Decisions,
    stamp: Option<(u64, u64)>,
    /// для каких путей посчитан план
    for_: (String, String),
    res: Arc<Mutex<Option<Result<RsReview, String>>>>,
    plan: Option<Result<Review, String>>,
    busy: bool,
    ask: bool,
    msg: Option<(bool, String)>,
}
impl RsWin { pub fn set_paths(&mut self, a: &str, b: &str) { self.old = a.into(); self.new = b.into(); }
    pub fn new() -> Self {
        Self {
            old: String::new(), new: String::new(), decisions: Decisions::new(), stamp: None,
            for_: Default::default(), res: Arc::new(Mutex::new(None)), plan: None,
            busy: false, ask: false, msg: None,
        }
    }
}

struct RsReview {
    result: Review,
    stamp: (u64, u64),
}

fn refsync_stamp(old: &[u8], new: &[u8]) -> (u64, u64) {
    fn fingerprint(bytes: &[u8]) -> u64 {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut hash);
        hash.finish()
    }
    (fingerprint(old), fingerprint(new))
}

fn refsync_ref_label(reference: &ReferenceInfo) -> String {
    let pos = reference.pos.map(|[x, y, z]| format!("({x:.1}, {y:.1}, {z:.1})"))
        .unwrap_or_else(|| t("без координат", "no coordinates").into());
    format!("№{} · {} · {pos}", reference.number, reference.cell)
}

fn refsync_conflicts(ui: &mut Ui, conflicts: &[Conflict], decisions: &mut Decisions) {
    let remaining = conflicts.iter().filter(|row| !decisions.contains_key(&row.reference.number)).count();
    ui.label(if is_ru() {
        format!("Спорные объекты: {}. Осталось выбрать: {}.", fmt_n(conflicts.len()), fmt_n(remaining))
    } else { format!("Disputed objects: {}. Still to decide: {}.", fmt_n(conflicts.len()), fmt_n(remaining)) });
    ui.label(t("Выбери прежний экземпляр или отметь объект как новый. Затем нажми «Пересчитать».",
        "Select the old instance or mark the object as new. Then press Recalculate."));

    let mut taken: HashSet<u32> = decisions.values().flatten().copied().collect();
    let left_width = (ui.available_width() * 0.44).max(220.0);
    let right_width = (ui.available_width() - left_width - 20.0).max(240.0);
    ui.horizontal(|ui| {
        ui.add_sized([left_width, 20.0], egui::Label::new(RichText::new(t("Новый файл", "New file")).strong()));
        ui.label(RichText::new(t("Соответствие в старом файле", "Match in the old file")).strong());
    });
    egui::ScrollArea::vertical().id_salt("rs_conflicts").max_height(286.0).show_rows(ui, 31.0, conflicts.len(), |ui, rows| {
        for row in &conflicts[rows] {
            let number = row.reference.number;
            let before = decisions.get(&number).copied();
            let mut selected = before;
            let selected_label = match before {
                None => t("Выбрать…", "Choose…").to_string(),
                Some(None) => t("Это новый объект", "This is a new object").to_string(),
                Some(Some(n)) => row.candidates.iter().find(|r| r.number == n)
                    .map(|r| refsync_ref_label(r)).unwrap_or_else(|| format!("№{n}")),
            };
            let title = format!("{} · {}", row.reference.id, refsync_ref_label(&row.reference));
            ui.horizontal(|ui| {
                ui.add_sized([left_width, 30.0], egui::Label::new(&title).truncate()).on_hover_text(&title);
                egui::ComboBox::from_id_salt(("rs_conflict", number)).width(right_width)
                    .selected_text(selected_label).show_ui(ui, |ui| {
                        ui.selectable_value(&mut selected, None, t("Оставить нерешённым", "Leave unresolved"));
                        ui.selectable_value(&mut selected, Some(None), t("Это новый объект", "This is a new object"));
                        for candidate in row.candidates.iter() {
                            let value = Some(Some(candidate.number));
                            let available = before == value || !taken.contains(&candidate.number);
                            ui.add_enabled_ui(available, |ui| {
                                ui.selectable_value(&mut selected, value, refsync_ref_label(candidate));
                            });
                        }
                    });
            });
            if selected != before {
                if let Some(Some(n)) = before { taken.remove(&n); }
                if let Some(decision) = selected {
                    if let Some(n) = decision { taken.insert(n); }
                    decisions.insert(number, decision);
                } else {
                    decisions.remove(&number);
                }
            }
        }
    });
}

#[cfg(test)]
mod refsync_form_tests {
    use super::*;

    fn text_position(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
        fn find(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
            match shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
                _ => None,
            }
        }
        output.shapes.iter().find_map(|shape| find(&shape.shape, label)).unwrap_or_else(|| panic!("missing label {label}"))
    }

    #[test]
    fn conflict_choice_is_editable_in_the_form() {
        let ctx = egui::Context::default();
        let reference = |number| ReferenceInfo {
            number, id: "crate".into(), cell: "Balmora".into(), pos: Some([10.0, 0.0, 0.0]),
        };
        let conflicts = [Conflict {
            reference: reference(99),
            candidates: Arc::from([Arc::new(reference(10))]),
        }];
        let mut decisions = Decisions::new();
        let mut frame = |events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(820.0, 700.0))),
                events, ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| refsync_conflicts(ui, &conflicts, &mut decisions));
            })
        };
        let click = |pos| {
            let button = |pressed| egui::Event::PointerButton {
                pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
            };
            vec![egui::Event::PointerMoved(pos), button(true), button(false)]
        };
        frame(vec![]);
        let choose = text_position(&frame(vec![]), t("Выбрать…", "Choose…"));
        frame(click(choose));
        let new = text_position(&frame(vec![]), t("Это новый объект", "This is a new object"));
        frame(click(new));
        assert_eq!(decisions.get(&99), Some(&None));
    }
}

// ---------------------------------------------------------------- ESM <-> ESP
pub struct EpWin {
    src: String,
    head: Option<Result<modprep::Head, String>>,
    head_for: String,
    to_esm: bool,
    keep: Vec<bool>,
    links: Links,
    keep_date: bool,
    out: String,
    out_auto: bool,
    ask: bool,
    msg: String,
    ok: Option<bool>,
    job: Option<std::sync::mpsc::Receiver<Result<modprep::Report, String>>>,
    progress: Arc<std::sync::atomic::AtomicU32>,
}
impl EpWin { pub fn set_src(&mut self, p: &str) { self.src = p.to_string(); }
    pub fn new() -> Self { EpWin { src: String::new(), head: None, head_for: String::new(), to_esm: false, keep: vec![], links: Links::Keep, keep_date: true, out: String::new(), out_auto: true, ask: false, msg: String::new(), ok: None, job: None, progress: Default::default() } } }

fn plugin_dialog(title: &str) -> rfd::FileDialog { rfd::FileDialog::new().set_title(title).set_directory(data_dir()) }

impl App {
    /// пункты меню File
    pub fn open_mfrjson(&mut self) { self.open_tool(super::ui::Kind::Mj(MjWin::new()), "MFRJSON", [820.0, 600.0]); }
    pub fn open_refnums(&mut self) { self.open_tool(super::ui::Kind::RefNums(RnWin::new()), "Object Numbers for Merged MTB", [760.0, 620.0]); }
    pub fn open_merge(&mut self) { self.open_tool(super::ui::Kind::Merge(MgWin::new()), "Merge Plugins", [820.0, 780.0]); }
    pub fn open_refsync(&mut self) { self.open_tool(super::ui::Kind::RefSync(RsWin::new()), "Update Ref Indices", [820.0, 700.0]); }
    pub fn open_esmesp(&mut self) { self.open_tool(super::ui::Kind::EsmEsp(EpWin::new()), "ESP / ESM Converter", [780.0, 680.0]); }

    pub fn mj_dialog(&mut self, ui: &mut Ui, m: &mut MjWin) -> bool {
        let mut close = false;
        let busy = self.merge_busy.load(std::sync::atomic::Ordering::Relaxed);
        if m.state == 1 && m.mine && !busy { m.state = if last_failed() { 3 } else { 2 }; m.mine = false; }
        if let Some(r) = m.an.lock().ok().and_then(|mut g| g.take()) { m.info = Some(r); }
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new(t("TES3 ESM / ESP <-> JSON, автоопределение кодировки. Тот же движок, что в MFRJSON.exe.", "TES3 ESM / ESP <-> JSON, encoding detected automatically. Same engine as MFRJSON.exe.")).weak());
            ui.add_space(6.0);
            let (ch, browse) = path_row(ui, t("Исходный файл:", "Source file:"), &mut m.inp, t("Обзор...", "Browse..."), m.state != 1);
            if browse {
                if let Some(p) = plugin_dialog("MFRJSON").add_filter("Morrowind / JSON", &["esm", "esp", "json"]).pick_file() { m.inp = p.to_string_lossy().to_string(); }
            }
            if (ch || browse) && !m.inp.is_empty() {
                let p = Path::new(&m.inp);
                m.out = if is_json(&m.inp) { p.with_extension("esp") } else { p.with_extension("json") }.to_string_lossy().to_string();
            }
            let (_, save) = path_row(ui, t("Результат:", "Result:"), &mut m.out, t("Сохранить...", "Save..."), m.state != 1);
            if save {
                let json_in = is_json(&m.inp);
                let mut d = rfd::FileDialog::new().set_title("MFRJSON");
                d = if json_in { d.add_filter("Morrowind", &["esp", "esm"]) } else { d.add_filter("JSON", &["json"]) };
                let cur = PathBuf::from(&m.out);
                if let Some(dir) = cur.parent().filter(|d| d.is_dir()) { d = d.set_directory(dir); } else { d = d.set_directory(data_dir()); }
                if let Some(n) = cur.file_name() { d = d.set_file_name(n.to_string_lossy().to_string()); }
                if let Some(p) = d.save_file() { m.out = p.to_string_lossy().to_string(); }
            }
            // разбор исходного файла в фоне (как в MFRJSON.exe)
            if m.inp != m.info_for {
                m.info_for = m.inp.clone();
                m.info = None;
                m.state = 0;
                m.an = Arc::new(Mutex::new(None));
                if Path::new(&m.inp).is_file() {
                    let (res, path, c) = (m.an.clone(), m.inp.clone(), ui.ctx().clone());
                    std::thread::spawn(move || { let r = std::panic::catch_unwind(|| mfrjson::inspect(&path)).unwrap_or_else(|_| Err("не удалось прочитать файл".into())); if let Ok(mut g) = res.lock() { *g = Some(r); } c.request_repaint(); });
                }
            }
            ui.add_space(4.0);
            let json_in = is_json(&m.inp);
            let enc_l = [t("Авто (рекомендуется)", "Auto (recommended)"), t("Windows-1251 (кириллица)", "Windows-1251 (Cyrillic)"), t("Windows-1252 (латиница)", "Windows-1252 (Latin)"), "Windows-1250", "UTF-8"];
            let ft_l = [t("Из заголовка JSON", "From JSON header"), "ESP", "ESM"];
            let fd_l = [t("Восстановить из JSON", "Restore from JSON"), t("Текущая", "Current")];
            ui.horizontal(|ui| { lab(ui, LW, t("Кодировка:", "Encoding:")); pick(ui, "mj_enc", 240.0, &enc_l, &mut m.enc); });
            ui.add_enabled_ui(json_in && !busy, |ui| ui.horizontal(|ui| {
                lab(ui, LW, t("Тип плагина:", "Plugin type:"));
                pick(ui, "mj_ft", 200.0, &ft_l, &mut m.ftype);
                ui.add_space(16.0);
                ui.label(t("Дата файла:", "File date:"));
                pick(ui, "mj_fd", 200.0, &fd_l, &mut m.fdate);
            }));
            ui.add_space(6.0);
            w::group(ui, "", |ui| {
                ui.set_width(ui.available_width());
                match &m.info {
                    Some(Ok(lines)) => { for l in lines { ui.label(l); } }
                    Some(Err(e)) => { ui.colored_label(w::RED, format!("{}: {e}", t("Файл не подходит", "Unsuitable file"))); }
                    None => { ui.label(RichText::new(if m.inp.is_empty() { t("Выбери файл esm, esp или json", "Choose an esm, esp or json file") } else { t("Анализ файла...", "Analysing the file...") }).weak()); }
                }
            });
            ui.add_space(6.0);
            bar(ui, m.state, mfrjson::PROGRESS.load(std::sync::atomic::Ordering::Relaxed));
            if busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
            ui.add_space(6.0);
            let lh = ui.available_height() - BTN[1] - 14.0;
            log_box(ui, lh, "mj_log", m.state != 0);
            ui.add_space(8.0);
            let ready = matches!(m.info, Some(Ok(_))) && !m.out.is_empty() && !busy;
            let mk_need = !json_in && matches!(m.info, Some(Ok(_))) && {
                let key = egui::Id::new(("mk_need", m.inp.as_str()));
                if let Some(b) = ui.data(|d| d.get_temp::<bool>(key)) { b } else { let b = mfrjson::markers_needed(&m.inp); ui.data_mut(|d| d.insert_temp(key, b)); b }
            };
            let status = match m.state { 1 => t("Идёт работа...", "Working..."), 2 => t("Готово", "Done"), 3 => t("Ошибка", "Error"), _ => if ready { t("Готово к работе", "Ready") } else { "" } };
            let hit = right_buttons(ui, status, &[(t("Маркеры CS", "CS markers"), mk_need && !busy && !m.ask, BTN[0]), (t("Конвертировать", "Convert"), ready && !m.ask, BTN[0]), (t("Закрыть", "Close"), true, 110.0)]);
            match hit {
                Some(0) => { let p = m.inp.clone(); self.mj_fix_markers(ui.ctx(), &p, false); m.state = 1; m.mine = true; ui.data_mut(|d| d.remove::<bool>(egui::Id::new(("mk_need", m.inp.as_str())))); }
                // результат уже есть: сначала спросить, заменять ли его
                Some(1) if Path::new(&m.out).exists() => m.ask = true,
                Some(1) => self.mj_start(ui.ctx(), m),
                Some(2) => close = true,
                _ => {}
            }
        });
        if m.ask {
            let mut res = 0;
            egui::Window::new(t("Файл уже есть", "File exists")).id(egui::Id::new("mj_replace_ask")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                ui.label(format!("{}\n{}", m.out, t("Такой файл уже есть в папке. Заменить его?", "This file already exists in the folder. Replace it?")));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if w::button_sz(ui, Some([110.0, 30.0]), true, t("Заменить", "Replace")).clicked() { res = 1; }
                    if w::button_sz(ui, Some([110.0, 30.0]), true, t("Отмена", "Cancel")).clicked() { res = 2; }
                });
            });
            if res > 0 { m.ask = false; if res == 1 { self.mj_start(ui.ctx(), m); } }
        }
        close
    }

    /// запуск MFRJSON в фоне по полям окна
    fn mj_start(&mut self, ctx: &egui::Context, m: &mut MjWin) {
        let json_in = is_json(&m.inp);
        let (a, b) = (m.inp.clone(), m.out.clone());
        let enc = ENC[m.enc.min(4)].to_string();
        let ft = ["original", "esp", "esm"][m.ftype.min(2)].to_string();
        let fd = ["original", "now"][m.fdate.min(1)].to_string();
        let title = if json_in { t("JSON в плагин", "JSON to plugin") } else { t("Плагин в JSON", "Plugin to JSON") };
        self.mj_run(ctx, title, false, move || {
            if is_json(&a) { mfrjson::to_plugin(&[String::new(), "to-plugin".into(), a, b, "--encoding".into(), enc, "--file-type".into(), ft, "--file-date".into(), fd]); }
            else { mfrjson::to_json(&[String::new(), "to-json".into(), a, b, "--encoding".into(), enc]); }
        });
        m.state = 1; m.mine = true;
    }

    pub fn refnums_dialog(&mut self, ui: &mut Ui, r: &mut RnWin) -> bool {
        let mut close = false;
        let busy = self.merge_busy.load(std::sync::atomic::Ordering::Relaxed);
        if r.state == 1 && r.mine && !busy { r.state = if last_failed() { 3 } else { 2 }; r.mine = false; }
        if !r.scanned {
            r.scanned = true;
            let mut v: Vec<(String, String, bool)> = vec![];
            if let Ok(rd) = std::fs::read_dir(data_dir()) {
                for e in rd.flatten() {
                    let p = e.path();
                    let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if ext != "esp" && ext != "esm" { continue; }
                    let n = p.file_name().unwrap().to_string_lossy().to_string();
                    if ["morrowind.esm", "tribunal.esm", "bloodmoon.esm", "mfr.esm"].iter().any(|o| n.eq_ignore_ascii_case(o)) { continue; }
                    v.push((n, p.to_string_lossy().to_string(), false));
                }
            }
            v.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
            r.files = v;
        }
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add(egui::Label::new(RichText::new(t("Переписывает номера объектов в плагинах, которые меняют ячейки Tribunal/Bloodmoon: для слитого Morrowind.esm (МТБ+MFR) и обратно, для оригинальных Tribunal.esm / Bloodmoon.esm. Рядом остаётся копия <имя>.bak, дата файла не меняется. Объекты, которых нет ни в одном мастере, убираются из плагина.", "Rewrites object numbers in plugins that change Tribunal/Bloodmoon cells: for the merged Morrowind.esm (MTB+MFR) and back, for the original Tribunal.esm / Bloodmoon.esm. A <name>.bak copy is kept, the file date stays. Objects that exist in no master are removed from the plugin.")).weak()).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("Плагины из Data Files:", "Plugins from Data Files:")).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if w::button_sz(ui, Some([130.0, 26.0]), !busy, t("Добавить файл...", "Add file...")).clicked() {
                        if let Some(v) = plugin_dialog("ESP").add_filter("Morrowind", &["esp", "esm"]).pick_files() {
                            for p in v { let s = p.to_string_lossy().to_string(); if !r.files.iter().any(|f| f.1 == s) { r.files.push((p.file_name().unwrap().to_string_lossy().to_string(), s, true)); } }
                        }
                    }
                    if w::button_sz(ui, Some([110.0, 26.0]), true, t("Снять все", "Uncheck all")).clicked() { for f in r.files.iter_mut() { f.2 = false; } }
                    if w::button_sz(ui, Some([110.0, 26.0]), true, t("Отметить все", "Check all")).clicked() { for f in r.files.iter_mut() { f.2 = true; } }
                });
            });
            ui.add_space(4.0);
            let lh = (ui.available_height() * 0.5).max(120.0);
            let (rc, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), lh), Sense::hover());
            let dark = ui.visuals().dark_mode;
            ui.painter().rect_filled(rc, 0.0, if dark { Color32::from_gray(28) } else { Color32::WHITE });
            let mut lu = ui.new_child(egui::UiBuilder::new().max_rect(rc.shrink(4.0)).layout(egui::Layout::top_down(egui::Align::LEFT)));
            lu.set_clip_rect(rc.shrink(1.0).intersect(ui.clip_rect()));
            egui::ScrollArea::vertical().id_salt("rn_list").auto_shrink([false, false]).max_height(rc.height() - 8.0).show(&mut lu, |ui| {
                for f in r.files.iter_mut() { w::cbox(ui, &mut f.2, &f.0); }
                if r.files.is_empty() { ui.label(RichText::new(t("В Data Files нет плагинов", "No plugins in Data Files")).weak()); }
            });
            w::bevel(ui.painter(), rc, false, dark);
            ui.add_space(6.0);
            bar(ui, r.state, mfrjson::PROGRESS.load(std::sync::atomic::Ordering::Relaxed));
            if busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
            ui.add_space(6.0);
            let lh2 = ui.available_height() - BTN[1] - 14.0;
            log_box(ui, lh2, "rn_log", true);
            ui.add_space(8.0);
            let n = r.files.iter().filter(|f| f.2).count();
            let status = format!("{}: {n}", t("Отмечено", "Checked"));
            let hit = right_buttons(ui, &status, &[(t("Для слитого МТБ+MFR", "For merged MTB+MFR"), n > 0 && !busy, 210.0), (t("Для оригинальных МТБ", "For original MTB"), n > 0 && !busy, 210.0), (t("Закрыть", "Close"), true, 110.0)]);
            match hit { Some(0) => r.ask = 1, Some(1) => r.ask = 2, Some(2) => close = true, _ => {} }
        });
        if r.ask > 0 {
            let targets: Vec<(String, String)> = r.files.iter().filter(|f| f.2).map(|f| (f.0.clone(), f.1.clone())).collect();
            let mut res = 0;
            egui::Window::new(t("Переписать номера объектов?", "Rewrite object numbers?")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                ui.label(if r.ask == 1 { t("Объекты Tribunal/Bloodmoon получат номера слитого Morrowind.esm (МТБ+MFR):", "Tribunal/Bloodmoon objects will get the numbers of the merged Morrowind.esm (MTB+MFR):") } else { t("Объекты получат номера оригинальных Tribunal.esm / Bloodmoon.esm:", "Objects will get the numbers of the original Tribunal.esm / Bloodmoon.esm:") });
                for (n, _) in targets.iter().take(12) { ui.label(format!("   {n}")); }
                if targets.len() > 12 { ui.label(format!("   … +{}", targets.len() - 12)); }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if w::button_sz(ui, Some([130.0, 30.0]), true, t("Переписать", "Rewrite")).clicked() { res = 1; }
                    if w::button_sz(ui, Some([110.0, 30.0]), true, t("Отмена", "Cancel")).clicked() { res = 2; }
                });
            });
            if res > 0 {
                let to_merged = r.ask == 1;
                r.ask = 0;
                if res == 1 { self.mj_refmap(ui.ctx(), to_merged, targets.into_iter().map(|t| t.1).collect(), false); r.state = 1; r.mine = true; }
            }
        }
        close
    }

    pub fn merge_dialog(&mut self, ui: &mut Ui, m: &mut MgWin) -> bool {
        let busy = self.merge_busy.load(std::sync::atomic::Ordering::Relaxed);
        if m.state == 1 && m.mine && !busy { m.state = if last_failed() { 3 } else { 2 }; m.mine = false; }
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(t("Порядок загрузки сверху вниз. Мастера ставь перед зависимыми плагинами.", "Load order runs from top to bottom. Put masters before dependent plugins."));
            ui.add_space(6.0);
            // список файлов и кнопки справа
            ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                let lw = ui.available_width() - BTN[0] - 5.0;
                let (rc, _) = ui.allocate_exact_size(Vec2::new(lw, 200.0), Sense::hover());
                let dark = ui.visuals().dark_mode;
                ui.painter().rect_filled(rc, 0.0, if dark { Color32::from_gray(28) } else { Color32::WHITE });
                let mut lu = ui.new_child(egui::UiBuilder::new().max_rect(rc.shrink(4.0)).layout(egui::Layout::top_down(egui::Align::LEFT)));
                lu.set_clip_rect(rc.shrink(1.0).intersect(ui.clip_rect()));
                egui::ScrollArea::both().id_salt("mg_list").auto_shrink([false, false]).max_height(rc.height() - 8.0).show(&mut lu, |ui| {
                    for (i, (p, n)) in m.files.iter().enumerate() {
                        let txt = format!("{}.  {}    [MAX_REF_INDEX: {}]", i + 1, p, n);
                        if ui.add_enabled(!busy, egui::SelectableLabel::new(m.sel == Some(i), txt)).clicked() { m.sel = Some(i); }
                    }
                });
                w::bevel(ui.painter(), rc, false, dark);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if w::button_sz(ui, Some(BTN), !busy, t("Добавить...", "Add...")).clicked() {
                        if let Some(v) = plugin_dialog(t("Выбери плагины", "Choose plugins")).add_filter(t("TES3 и JSON", "TES3 and JSON"), &["esm", "esp", "omwaddon", "json"]).pick_files() {
                            m.add_files(v.into_iter().map(|p| p.to_string_lossy().to_string()).collect());
                        }
                    }
                    if w::button_sz(ui, Some(BTN), !busy && m.sel.is_some_and(|i| i > 0), t("Выше", "Up")).clicked() { m.move_sel(-1); }
                    if w::button_sz(ui, Some(BTN), !busy && m.sel.is_some_and(|i| i + 1 < m.files.len()), t("Ниже", "Down")).clicked() { m.move_sel(1); }
                    if w::button_sz(ui, Some(BTN), !busy && m.sel.is_some(), t("Убрать", "Remove")).clicked() {
                        if let Some(i) = m.sel.take() {
                            let path = m.files.remove(i).0;
                            for selected in &mut m.priority {
                                if selected.as_ref() == Some(&path) { *selected = None; }
                            }
                        }
                    }
                });
            });
            ui.add_space(10.0);
            let lw = 170.0;
            ui.add_enabled_ui(!busy, |ui| {
                for (i, (label, default)) in [
                    (t("Реф-индексы:", "Reference indices:"), t("По списку (верхний сохраняет номера)", "List order (earliest keeps numbers)")),
                    (t("Совпадающие ID:", "Duplicate IDs:"), t("По списку (нижний побеждает)", "List order (latest wins)")),
                ].into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        lab(ui, lw, label);
                        let display = |path: &str| Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
                        let selected = m.priority[i].as_deref().map_or_else(|| default.to_owned(), display);
                        egui::ComboBox::from_id_salt(("merge_priority", i)).selected_text(selected).show_ui(ui, |ui| {
                            ui.selectable_value(&mut m.priority[i], None, default);
                            for (path, _) in &m.files {
                                ui.selectable_value(&mut m.priority[i], Some(path.clone()), display(path)).on_hover_text(path);
                            }
                        });
                    });
                }
            });
            let (_, save) = path_row_lw(ui, lw, t("Результат:", "Result:"), &mut m.out, t("Сохранить...", "Save..."), !busy);
            if save {
                let mut d = rfd::FileDialog::new().set_title(t("Сохранить как", "Save as"))
                    .add_filter(MERGE_TYPES[m.ftype], &[MERGE_EXTENSIONS[m.ftype]]);
                let cur = PathBuf::from(&m.out);
                if let Some(dir) = cur.parent().filter(|d| d.is_dir()) { d = d.set_directory(dir); } else { d = d.set_directory(data_dir()); }
                if let Some(n) = cur.file_name() { d = d.set_file_name(n.to_string_lossy().to_string()); }
                if let Some(p) = d.save_file() { m.out = p.to_string_lossy().to_string(); }
            }
            ui.add_enabled_ui(!busy, |ui| ui.horizontal(|ui| {
                lab(ui, lw, t("Тип плагина:", "Plugin type:"));
                let old = m.ftype;
                pick(ui, "mg_ft", 120.0, &MERGE_TYPES, &mut m.ftype);
                if old != m.ftype && !m.out.trim().is_empty() {
                    m.out = Path::new(m.out.trim()).with_extension(MERGE_EXTENSIONS[m.ftype]).to_string_lossy().into_owned();
                }
            }));
            ui.add_space(4.0);
            for (k, lb) in [(0, t("Tribunal (оригинал):", "Tribunal (original):")), (1, t("Bloodmoon (оригинал):", "Bloodmoon (original):"))] {
                let s = if k == 0 { &mut m.tr } else { &mut m.bm };
                let (_, pk) = path_row_lw(ui, lw, lb, s, t("Выбрать...", "Choose..."), !busy);
                if pk { if let Some(p) = plugin_dialog(t("Выбери оригинал", "Choose the original")).add_filter(t("TES3 и JSON", "TES3 and JSON"), &["esm", "esp", "json"]).pick_file() { *s = p.to_string_lossy().to_string(); } }
            }
            ui.add(egui::Label::new(RichText::new(t("Оригиналы нужны, только если в список добавлены плагины со ссылками на объекты Tribunal/Bloodmoon (для перевода их номеров). Иначе оставь пустым.", "The originals are needed only if the list contains plugins referring to Tribunal/Bloodmoon objects (to translate their numbers). Otherwise leave empty.")).weak()).wrap());
            ui.add_space(8.0);
            bar(ui, m.state, mfrjson::PROGRESS.load(std::sync::atomic::Ordering::Relaxed));
            if busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
            ui.add_space(8.0);
            let ready = !busy && !m.files.is_empty() && !m.out.trim().is_empty();
            let status = match m.state { 1 => t("Слияние...", "Merging..."), 2 => t("Готово", "Done"), 3 => t("Ошибка", "Error"), _ => if m.files.is_empty() { t("Добавь один или больше файлов (esm/esp/json)", "Add one or more files (esm/esp/json)") } else { "" } };
            if right_buttons(ui, status, &[(t("Объединить", "Merge"), ready, BTN[0])]) == Some(0) {
                let mut args: Vec<String> = vec!["mfrjson".into(), "merge".into(), m.out.trim().to_string()];
                args.extend(m.files.iter().map(|f| f.0.clone()));
                for (flag, selected) in ["--ref-priority", "--id-priority"].into_iter().zip(&m.priority) {
                    if let Some(index) = m.files.iter().position(|f| Some(&f.0) == selected.as_ref()) {
                        args.extend([flag.into(), (index + 1).to_string()]);
                    }
                }
                args.extend(["--file-type".into(), MERGE_EXTENSIONS[m.ftype].into(), "--file-date".into(), "now".into()]);
                for (key, v) in [("--tribunal", &m.tr), ("--bloodmoon", &m.bm)] { let v = v.trim(); if !v.is_empty() { args.push(key.into()); args.push(v.into()); } }
                self.mj_run(ui.ctx(), t("Слияние плагинов", "Merge Plugins"), false,
                    move || mfrjson::merge::merge(&args));
                m.state = 1;
                m.mine = true;
            }
            ui.add_space(8.0);
            let lh = ui.available_height() - 4.0;
            log_box(ui, lh, "mg_log", true);
        });
        false
    }

    pub fn esmesp_dialog(&mut self, ui: &mut Ui, e: &mut EpWin) -> bool {
        if let Some(job) = &e.job {
            let result = match job.try_recv() {
                Ok(result) => Some(result),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err(t("Задача прервана", "Conversion worker stopped").into())),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                e.job = None;
                self.ep_result(e, result);
            }
        }
        let busy = e.job.is_some();
        let mut close = false;
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add(egui::Label::new(RichText::new(t("Как Mod Prepare: меняет тип файла в заголовке TES3 (мастер ESM или плагин ESP), убирает из заголовка снятые мастера и по желанию меняет символы гиперссылок в репликах. Остальные записи копируются байт в байт. Мастер-файл нельзя сделать активным: чтобы править его, переведи в ESP, а после правки обратно в ESM.", "Like Mod Prepare: sets the file type in the TES3 header (ESM master or ESP plugin), removes unchecked masters from the header and optionally swaps hyperlink symbols in dialogue. All other records are copied byte for byte. A master file cannot be the active file: convert it to ESP to edit it, then back to ESM.")).weak()).wrap());
            ui.add_space(8.0);
            let (ch, browse) = path_row(ui, t("Исходный файл:", "Source file:"), &mut e.src, t("Обзор...", "Browse..."), !busy);
            if browse { if let Some(p) = plugin_dialog("ESM / ESP").add_filter("Morrowind", &["esm", "esp"]).pick_file() { e.src = p.to_string_lossy().to_string(); } }
            if (ch || browse) || e.src != e.head_for {
                e.head_for = e.src.clone();
                e.msg.clear(); e.ok = None;
                e.head = if Path::new(&e.src).is_file() { Some(modprep::read(Path::new(&e.src))) } else { None };
                if let Some(Ok(h)) = &e.head { e.to_esm = h.file_type != modprep::ESM; e.keep = vec![true; h.masters.len()]; e.links = Links::Keep; e.out_auto = true; }
            }
            let previous_type = e.to_esm;
            let ext = if e.to_esm { "esm" } else { "esp" };
            if e.out_auto && !e.src.is_empty() { e.out = Path::new(&e.src).with_extension(ext).to_string_lossy().to_string(); }
            match &e.head {
                Some(Ok(h)) => {
                    let kind = match h.file_type { modprep::ESM => t("мастер-файл (ESM)", "master file (ESM)"), 0 => t("плагин (ESP)", "plugin (ESP)"), 32 => t("сохранение (ESS)", "saved game (ESS)"), _ => "?" };
                    ui.label(format!("{}: {kind}, {}: {}", t("Сейчас", "Now"), t("записей", "records"), h.records));
                }
                Some(Err(er)) => { ui.colored_label(w::RED, er.as_str()); }
                None => { ui.label(RichText::new(t("Выбери файл esm или esp", "Choose an esm or esp file")).weak()); }
            }
            ui.add_space(6.0);
            let have = matches!(e.head, Some(Ok(_)));
            ui.add_enabled_ui(have && !busy, |ui| {
                ui.columns(2, |c| {
                    w::group(&mut c[0], t("Сделать файл", "Make the file"), |ui| {
                        ui.set_width(ui.available_width());
                        if ui.radio(!e.to_esm, t("Плагин ESP (для правки)", "Plugin ESP (to edit)")).clicked() { e.to_esm = false; }
                        if ui.radio(e.to_esm, t("Мастер ESM (для игры и как мастер)", "Master ESM (for the game, as a master)")).clicked() { e.to_esm = true; }
                    });
                    let (ng, ne) = match &e.head { Some(Ok(h)) => (h.info_game, h.info_edit), _ => (0, 0) };
                    w::group(&mut c[1], t("Гиперссылки в репликах", "Hyperlinks in dialogue"), |ui| {
                        ui.set_width(ui.available_width());
                        if ui.radio(e.links == Links::Keep, t("Не менять", "Keep as is")).clicked() { e.links = Links::Keep; }
                        if ui.radio(e.links == Links::ToEdit, format!("{} ({ng})", t("@ # заменить на { } (для редактора)", "@ # to { } (for the editor)"))).clicked() { e.links = Links::ToEdit; }
                        if ui.radio(e.links == Links::ToGame, format!("{} ({ne})", t("{ } заменить на @ # (для игры)", "{ } to @ # (for the game)"))).clicked() { e.links = Links::ToGame; }
                    });
                });
                ui.add_space(6.0);
                w::group(ui, t("Мастер-файлы в заголовке (сними галочку, чтобы отвязать)", "Masters in the header (uncheck to unbind)"), |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(Ok(h)) = &e.head {
                        if h.masters.is_empty() { ui.label(RichText::new(t("Мастеров нет", "No masters")).weak()); }
                        egui::ScrollArea::vertical().id_salt("ep_masters").max_height(150.0).show(ui, |ui| {
                            for (i, (n, sz)) in h.masters.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    if let Some(k) = e.keep.get_mut(i) { w::cbox(ui, k, n); }
                                    ui.label(RichText::new(format!("   {} {sz}, {} {}", t("размер", "size"), t("ссылок на объекты", "object references"), h.refs_to.get(i).copied().unwrap_or(0))).weak());
                                });
                            }
                        });
                        let off: usize = e.keep.iter().enumerate().filter(|(_, k)| !**k).map(|(i, _)| h.refs_to.get(i).copied().unwrap_or(0)).sum();
                        let first_off = e.keep.iter().position(|k| !*k);
                        let shifted: usize = first_off.map_or(0, |f| h.refs_to.iter().enumerate().filter(|(i, _)| *i > f && e.keep.get(*i).copied().unwrap_or(true)).map(|(_, n)| *n).sum());
                        if off + shifted > 0 {
                            ui.colored_label(w::RED, format!("{} {off}. {} {shifted}.", t("Как и Mod Prepare, программа только чистит заголовок. Ссылок на снятые мастера:", "Like Mod Prepare, only the header is cleaned. References to removed masters:"), t("Ссылок на мастера ниже снятого (их номер мастера сдвинется):", "References to masters below a removed one (their master number shifts):")));
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ui.add_enabled_ui(!busy, |ui| {
                w::cbox(ui, &mut e.keep_date, t("Сохранить дату исходного файла (порядок загрузки по дате не сбивается)", "Keep the source file date (date load order stays)"));
            });
            let ext = if e.to_esm { "esm" } else { "esp" };
            if previous_type != e.to_esm && !e.out.is_empty() {
                e.out = Path::new(&e.out).with_extension(ext).to_string_lossy().into_owned();
            }
            ui.add_space(4.0);
            let (och, save) = path_row(ui, t("Результат:", "Result:"), &mut e.out, t("Сохранить как...", "Save as..."), have && !busy);
            if och { e.out_auto = false; }
            if save {
                let mut d = rfd::FileDialog::new().add_filter("Morrowind", &[ext]);
                let cur = PathBuf::from(&e.out);
                if let Some(dir) = cur.parent().filter(|d| d.is_dir()) { d = d.set_directory(dir); }
                if let Some(n) = cur.file_name() { d = d.set_file_name(n.to_string_lossy().to_string()); }
                if let Some(p) = d.save_file() { e.out = p.to_string_lossy().to_string(); e.out_auto = false; }
            }
            ui.add_space(4.0);
            let state = if busy { 1 } else { match e.ok { Some(true) => 2, Some(false) => 3, None => 0 } };
            bar(ui, state, e.progress.load(std::sync::atomic::Ordering::Relaxed));
            if busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(50)); }
            if !e.msg.is_empty() { ui.add_space(4.0); ui.colored_label(if e.ok == Some(false) { w::RED } else { ui.visuals().text_color() }, e.msg.as_str()); }
            ui.add_space(ui.available_height() - BTN[1] - 6.0);
            let same = !e.out.is_empty() && Path::new(&e.out) == Path::new(&e.src);
            let status = if busy { t("Идёт работа...", "Working...") } else if same { t("Результат заменит исходный файл (копия .bak останется)", "The result replaces the source (a .bak copy is kept)") } else { "" };
            match right_buttons(ui, status, &[(t("Конвертировать", "Convert"), have && !busy && !e.out.is_empty(), BTN[0]), (t("Закрыть", "Close"), !busy, 110.0)]) {
                Some(0) => { if Path::new(&e.out).exists() && !same { e.ask = true; } else { self.ep_run(ui.ctx(), e); } }
                Some(1) => close = true,
                _ => {}
            }
        });
        if e.ask {
            let mut res = 0;
            egui::Window::new(t("Файл уже есть", "File exists")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                ui.label(format!("{}\n{}", e.out, t("Заменить его?", "Replace it?")));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if w::button_sz(ui, Some([110.0, 30.0]), true, t("Заменить", "Replace")).clicked() { res = 1; }
                    if w::button_sz(ui, Some([110.0, 30.0]), true, t("Отмена", "Cancel")).clicked() { res = 2; }
                });
            });
            if res > 0 { e.ask = false; if res == 1 { self.ep_run(ui.ctx(), e); } }
        }
        close
    }

    fn ep_run(&mut self, ctx: &egui::Context, e: &mut EpWin) {
        let loaded = self.files.iter().any(|f| Path::new(&f.path) == Path::new(&e.out));
        if loaded { e.ok = Some(false); e.msg = t("Этот файл сейчас загружен в редактор. Загрузи другой набор в Data Files и повтори.", "This file is loaded in the editor now. Load another set in Data Files and try again.").into(); return; }
        let ft = if e.to_esm { modprep::ESM } else { modprep::ESP };
        let (src, dst, keep, links, keep_date) = (e.src.clone(), e.out.clone(), e.keep.clone(), e.links, e.keep_date);
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = e.progress.clone();
        let ctx = ctx.clone();
        progress.store(0, std::sync::atomic::Ordering::Relaxed);
        e.ok = None;
        e.msg.clear();
        let worker = std::thread::Builder::new().spawn(move || {
            let result = modprep::process_with_progress(Path::new(&src), Path::new(&dst), ft, &keep, links, keep_date,
                |value| progress.store(value, std::sync::atomic::Ordering::Relaxed));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        match worker {
            Ok(_) => e.job = Some(rx),
            Err(error) => self.ep_result(e, Err(error.to_string())),
        }
    }

    fn ep_result(&mut self, e: &mut EpWin, result: Result<modprep::Report, String>) {
        match result {
            Ok(r) => {
                e.ok = Some(true);
                let kind = if e.to_esm { "ESM" } else { "ESP" };
                e.msg = if is_ru() { format!("Готово: {} ({kind}). Отвязано мастеров: {}, исправлено реплик: {}.", r.out, r.masters_removed, r.info_fixed) } else { format!("Done: {} ({kind}). Masters removed: {}, dialogue lines changed: {}.", r.out, r.masters_removed, r.info_fixed) };
                self.log(e.msg.clone());
            }
            Err(er) => { e.ok = Some(false); e.msg = format!("{}: {er}", t("Ошибка", "Error")); }
        }
    }
}

fn fmt_n(n: usize) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(' '); } o.push(c); }
    o
}

impl App {
    /// перенос реф-индексов (номеров объектов) из старой версии плагина в новую, чтобы сейвы со старой версии не ломались
    pub fn refsync_dialog(&mut self, ui: &mut Ui, r: &mut RsWin) -> bool {
        let mut close = false;
        if let Some(res) = r.res.lock().ok().and_then(|mut g| g.take()) {
            r.busy = false;
            r.plan = Some(match res {
                Ok(review) => {
                    r.stamp = Some(review.stamp);
                    Ok(review.result)
                }
                Err(e) => {
                    r.decisions.clear();
                    r.stamp = None;
                    Err(e)
                }
            });
        }
        if r.busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add(egui::Label::new(RichText::new(t(
                "Сейв помнит объекты плагина по их номерам (реф-индексам). Если новую версию плагина сохранили в старом CS и номера сбились, сейв со старой версии ломается. Здесь объекты новой версии сверяются со старой (ячейка, ID, место): совпавшие получают старые номера, новый контент получает номера выше всех старых. Меняются только номера, всё остальное в файле остаётся байт в байт. Новая версия перезаписывается на месте, рядом остаётся копия <имя>.bak, дата файла не меняется. Если у объекта несколько кандидатов или обнаружен возможный перенос за пределы ячейки, редактор покажет конфликт и не запишет файл.",
                "A save remembers a plugin's objects by their numbers (ref indices). If a new version of a plugin was saved in the old CS and the numbers changed, saves from the old version break. Here the objects of the new version are compared with the old one (cell, ID, place): matching objects get their old numbers, new content gets numbers above all old ones. Only the numbers change, everything else in the file stays byte for byte. The new version is overwritten in place, a <name>.bak copy is kept, the file date stays. If an object has multiple candidates or might have moved to another cell, the editor shows the conflict and blocks writing.")).weak()).wrap());
            ui.add_space(8.0);
            let lw = 130.0;
            let (c1, b1) = path_row_lw(ui, lw, t("Старая версия:", "Old version:"), &mut r.old, t("Обзор...", "Browse..."), !r.busy);
            if b1 { if let Some(p) = plugin_dialog(t("Старая версия плагина", "Old version of the plugin")).add_filter("Morrowind", &["esm", "esp"]).pick_file() { r.old = p.to_string_lossy().to_string(); } }
            let (c2, b2) = path_row_lw(ui, lw, t("Новая версия:", "New version:"), &mut r.new, t("Обзор...", "Browse..."), !r.busy);
            if b2 { if let Some(p) = plugin_dialog(t("Новая версия плагина", "New version of the plugin")).add_filter("Morrowind", &["esm", "esp"]).pick_file() { r.new = p.to_string_lossy().to_string(); } }
            let inputs = (r.old.clone(), r.new.clone());
            if (c1 || b1 || c2 || b2) && inputs != r.for_ {
                r.plan = None;
                r.msg = None;
                r.stamp = None;
                r.decisions.clear();
            }
            ui.add_space(6.0);
            let (po, pn) = (PathBuf::from(&r.old), PathBuf::from(&r.new));
            let same_file = po.is_file() && pn.is_file() && std::fs::canonicalize(&po).ok() == std::fs::canonicalize(&pn).ok();
            let loaded = pn.is_file() && self.files.iter().any(|f| std::fs::canonicalize(&f.path).ok() == std::fs::canonicalize(&pn).ok());
            let fname = |p: &Path| p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            w::group(ui, "", |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(300.0);
                if r.busy { ui.label(t("Сверяю объекты...", "Comparing objects...")); ui.spinner(); return; }
                if same_file { ui.colored_label(w::RED, t("Выбран один и тот же файл. Нужны две разные версии плагина.", "The same file is selected twice. Two different versions of the plugin are needed.")); return; }
                if !r.decisions.is_empty() && w::mbtn(ui, t("Сбросить решения", "Reset choices")).clicked() {
                    r.decisions.clear();
                    r.stamp = None;
                    r.plan = None;
                    r.msg = None;
                }
                match &r.plan {
                    None => { ui.label(RichText::new(t("Выбери старую и новую версию плагина и нажми «Проверить». Сначала ничего не записывается: покажу, сколько номеров изменится.", "Choose the old and the new version of the plugin and press «Check». Nothing is written at first: you will see how many numbers change.")).weak()); }
                    Some(Err(e)) => { ui.colored_label(w::RED, format!("{}: {e}", t("Ошибка", "Error"))); }
                    Some(Ok(Review::Conflicts(conflicts))) => refsync_conflicts(ui, conflicts, &mut r.decisions),
                    Some(Ok(Review::Ready(p))) => {
                        let s = &p.st;
                        let ru = is_ru();
                        let line = |ui: &mut Ui, a: String| { ui.label(a); };
                        if s.numbering_only {
                            ui.label(t("Записи ячеек совпали по содержимому и порядку. Номера восстановлены по порядку записей.", "Cell records match in content and order. Numbers were matched by record order."));
                        }
                        if s.manual > 0 {
                            ui.label(if ru { format!("Решений по спорным объектам: {}", fmt_n(s.manual)) } else { format!("Disputed objects resolved: {}", fmt_n(s.manual)) });
                        }
                        if !fname(&po).eq_ignore_ascii_case(&fname(&pn)) {
                            ui.label(RichText::new(if ru { format!("Имена файлов разные ({} и {}). Это нормально, если версию переименовали, но проверь, что это один и тот же мод.", fname(&po), fname(&pn)) } else { format!("The file names differ ({} and {}). That is fine if the version was renamed, but check that it is the same mod.", fname(&po), fname(&pn)) }).color(Color32::from_rgb(190, 120, 0)));
                        }
                        if s.gone * 2 > s.old_refs { ui.label(RichText::new(if ru { format!("В новой версии нет {} из {} объектов старой. Проверь, что выбраны именно старая и новая версии одного мода.", fmt_n(s.gone), fmt_n(s.old_refs)) } else { format!("{} of {} objects of the old version are missing in the new one. Check that these really are the old and new versions of one mod.", fmt_n(s.gone), fmt_n(s.old_refs)) }).color(Color32::from_rgb(190, 120, 0))); }
                        line(ui, if ru { format!("Старая версия: своих объектов в ячейках {}, наибольший номер {}{}", fmt_n(s.old_refs), s.old_max, s.old_glob.map(|g| format!(", MWSE_MAX_REF_INDEX = {g}")).unwrap_or_default()) } else { format!("Old version: {} own objects in cells, highest number {}{}", fmt_n(s.old_refs), s.old_max, s.old_glob.map(|g| format!(", MWSE_MAX_REF_INDEX = {g}")).unwrap_or_default()) });
                        line(ui, if ru { format!("Новая версия: своих объектов в ячейках {}", fmt_n(s.new_refs)) } else { format!("New version: {} own objects in cells", fmt_n(s.new_refs)) });
                        ui.add_space(4.0);
                        line(ui, if ru { format!("Найдены в старой версии: {} (на том же месте {}, перемещены {})", fmt_n(s.exact + s.moved), fmt_n(s.exact), fmt_n(s.moved)) } else { format!("Found in the old version: {} (same place {}, moved {})", fmt_n(s.exact + s.moved), fmt_n(s.exact), fmt_n(s.moved)) });
                        line(ui, if ru { format!("  из них получают старый номер: {}, номер уже был правильный: {}", fmt_n(s.exact + s.moved - s.same), fmt_n(s.same)) } else { format!("  of them get the old number: {}, number was already right: {}", fmt_n(s.exact + s.moved - s.same), fmt_n(s.same)) });
                        if s.added > 0 {
                            line(ui, if ru { format!("Новый контент (нет в старой версии): {}, номера {}–{}{}", fmt_n(s.added), s.first, s.last, if s.added_kept > 0 { format!(" (у {} номер уже подходил и не меняется)", fmt_n(s.added_kept)) } else { String::new() }) } else { format!("New content (not in the old version): {}, numbers {}–{}{}", fmt_n(s.added), s.first, s.last, if s.added_kept > 0 { format!(" ({} already had a suitable number and keep it)", fmt_n(s.added_kept)) } else { String::new() }) });
                        } else { line(ui, t("Нового контента нет.", "No new content.").into()); }
                        if s.gone > 0 { line(ui, if ru { format!("Есть в старой версии, нет в новой: {}. Их номера больше никому не выдаются.", fmt_n(s.gone)) } else { format!("In the old version but not in the new one: {}. Their numbers are not given to anything else.", fmt_n(s.gone)) }); }
                        if s.mvrf > 0 { line(ui, if ru { format!("Перенесённых между ячейками объектов (MVRF) поправлено: {}", fmt_n(s.mvrf)) } else { format!("Objects moved between cells (MVRF) fixed: {}", fmt_n(s.mvrf)) }); }
                        if s.master_refs > 0 { line(ui, if ru { format!("Правки объектов мастер-файлов: {} (их номера принадлежат мастерам и не трогаются)", fmt_n(s.master_refs as usize)) } else { format!("Edits of master file objects: {} (their numbers belong to the masters and are not touched)", fmt_n(s.master_refs as usize)) }); }
                        match s.glob { Some((a, b)) => line(ui, format!("MWSE_MAX_REF_INDEX: {} -> {}", a as u32, b)), None => line(ui, t("MWSE_MAX_REF_INDEX в новой версии нет, не добавляется.", "The new version has no MWSE_MAX_REF_INDEX, it is not added.").into()) }
                        ui.add_space(6.0);
                        if p.changed { ui.label(RichText::new(if ru { format!("Изменится номеров: {}", fmt_n(s.changed())) } else { format!("Numbers to change: {}", fmt_n(s.changed())) }).strong()); }
                        else { ui.label(RichText::new(t("Номера уже совпадают со старой версией, менять нечего.", "The numbers already match the old version, nothing to change.")).strong()); }
                        ui.add_space(4.0);
                        ui.label(RichText::new(t("Плагины, сделанные под новую версию и правящие её объекты, после обновления надо проверить: они ссылаются на прежние номера новой версии.", "Plugins made for the new version that edit its objects need checking after the update: they refer to the previous numbers of the new version.")).weak());
                    }
                }
                if loaded { ui.add_space(4.0); ui.colored_label(w::RED, t("Новая версия сейчас загружена в редакторе. Чтобы её перезаписать, загрузи в Data Files другие файлы.", "The new version is loaded in the editor now. To overwrite it, load other files in Data Files.")); }
                if let Some((ok, m)) = &r.msg { ui.add_space(6.0); if *ok { ui.colored_label(Color32::from_rgb(20, 130, 40), m); } else { ui.colored_label(w::RED, m); } }
            });
            ui.add_space(8.0);
            let files_ok = po.is_file() && pn.is_file() && !same_file;
            let can_write = matches!(&r.plan, Some(Ok(Review::Ready(p))) if p.changed) && !r.busy && !loaded && r.for_ == inputs;
            let check_label = if matches!(&r.plan, Some(Ok(Review::Conflicts(_)))) {
                t("Пересчитать", "Recalculate")
            } else { t("Проверить", "Check") };
            let hit = right_buttons(ui, "", &[(check_label, files_ok && !r.busy, BTN[0]), (t("Обновить реф-индексы", "Update ref indices"), can_write, 200.0), (t("Закрыть", "Close"), true, 110.0)]);
            match hit {
                Some(0) => {
                    r.busy = true; r.plan = None; r.msg = None; r.for_ = inputs;
                    let (a, b) = r.for_.clone();
                    let (decisions, reviewed_stamp) = (r.decisions.clone(), r.stamp);
                    let (res, c) = (r.res.clone(), ui.ctx().clone());
                    std::thread::spawn(move || {
                        let out = std::panic::catch_unwind(|| -> Result<RsReview, String> {
                            let o = std::fs::read(&a).map_err(|e| format!("{a}: {e}"))?;
                            let n = std::fs::read(&b).map_err(|e| format!("{b}: {e}"))?;
                            let stamp = refsync_stamp(&o, &n);
                            if !decisions.is_empty() && reviewed_stamp != Some(stamp) {
                                return Err(t("Файлы изменились. Решения сброшены. Проверь файлы заново.", "The files changed. Choices were cleared. Check the files again.").into());
                            }
                            Ok(RsReview { result: mfrcs::refsync::review(&o, &n, &decisions)?, stamp })
                        }).unwrap_or_else(|_| Err("сбой при сверке".into()));
                        if let Ok(mut g) = res.lock() { *g = Some(out); }
                        c.request_repaint();
                    });
                }
                Some(1) => r.ask = true,
                Some(2) => close = true,
                _ => {}
            }
        });
        if r.ask {
            let n = match &r.plan { Some(Ok(Review::Ready(p))) => p.st.changed(), _ => 0 };
            let name = Path::new(&r.new).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            let mut go = None;
            egui::Modal::new(egui::Id::new("rs_ask")).show(ui.ctx(), |ui| {
                ui.set_max_width(460.0);
                ui.label(if is_ru() { format!("Перезаписать {name}? Изменится номеров: {}. Рядом останется копия .bak.", fmt_n(n)) } else { format!("Overwrite {name}? Numbers to change: {}. A .bak copy is kept.", fmt_n(n)) });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if w::mbtn(ui, t("Обновить", "Update")).clicked() { go = Some(true); }
                    if w::mbtn(ui, t("Отмена", "Cancel")).clicked() { go = Some(false); }
                });
            });
            if let Some(g) = go {
                r.ask = false;
                if g {
                    // Confirm only the plan actually shown in the preview.
                    let res = (|| -> Result<(PathBuf, usize), String> {
                        let stale = || t("Нужна повторная проверка файлов перед записью.", "Check the files again before writing.").to_string();
                        let Some(Ok(Review::Ready(reviewed))) = &r.plan else { return Err(stale()); };
                        if r.for_ != (r.old.clone(), r.new.clone()) || !reviewed.changed { return Err(stale()); }
                        let old_path = std::fs::canonicalize(&r.old).map_err(|e| e.to_string())?;
                        let new_path = std::fs::canonicalize(&r.new).map_err(|e| e.to_string())?;
                        if old_path == new_path || self.files.iter().any(|f| std::fs::canonicalize(&f.path).ok().as_ref() == Some(&new_path)) {
                            return Err(stale());
                        }
                        let o = std::fs::read(old_path).map_err(|e| e.to_string())?;
                        let nb = std::fs::read(&new_path).map_err(|e| e.to_string())?;
                        if r.stamp != Some(refsync_stamp(&o, &nb)) { return Err(stale()); }
                        let Review::Ready(p) = mfrcs::refsync::review(&o, &nb, &r.decisions)? else { return Err(stale()); };
                        if !p.changed || p.st != reviewed.st || p.out != reviewed.out { return Err(stale()); }
                        let c = p.st.changed();
                        let bak = mfrcs::refsync::write(&new_path, &nb, &p.out)?;
                        Ok((bak, c))
                    })();
                    match res {
                        Ok((bak, c)) => {
                            let b = bak.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                            let m = if is_ru() { format!("Готово: в {name} изменено номеров {}. Прежний файл сохранён как {b}.", fmt_n(c)) } else { format!("Done: {} numbers changed in {name}. The previous file is kept as {b}.", fmt_n(c)) };
                            self.log(m.clone());
                            r.msg = Some((true, m));
                            r.plan = None; r.for_ = Default::default();
                            r.decisions.clear();
                            r.stamp = None;
                        }
                        Err(e) => { r.msg = Some((false, format!("{}: {e}", t("Не записано", "Not written")))); }
                    }
                }
            }
        }
        close
    }
}


