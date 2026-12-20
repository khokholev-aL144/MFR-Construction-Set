#![windows_subsystem = "windows"]
#[cfg(not(windows))]
fn main() { eprintln!("MFRJSON GUI is Windows-only"); }
#[cfg(windows)]
mod win {

use mfrjson::{LOG, PROGRESS};
use native_windows_gui as nwg;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

const ENCODINGS: &[(&str, &str)] = &[
    ("Авто (рекомендуется)", "auto"),
    ("Windows-1251 (кириллица)", "windows-1251"),
    ("Windows-1252 (латиница)", "windows-1252"),
    ("Windows-1250", "windows-1250"),
    ("UTF-8", "utf-8"),
];
const BAR_W: u32 = 730;
const BAR_H: u32 = 22;
const TYPES: &[&str] = &["Из заголовка JSON", "ESP", "ESM"];
const DATES: &[&str] = &["Восстановить из JSON", "Текущая"];

struct Ui {
    window: nwg::Window,
    input: nwg::TextInput,
    output: nwg::TextInput,
    browse: nwg::Button,
    save: nwg::Button,
    enc: nwg::ComboBox<&'static str>,
    ftype: nwg::ComboBox<&'static str>,
    fdate: nwg::ComboBox<&'static str>,
    info_date: nwg::Label,
    dir: nwg::Label,
    info_file: nwg::Label,
    icon: nwg::Icon,
    bar_bg: nwg::Label,
    fill_green: nwg::Label,
    fill_blue: nwg::Label,
    fill_red: nwg::Label,
    bar_state: RefCell<u8>, // 0 green, 1 blue, 2 red
    settle: RefCell<u8>,
    status: nwg::Label,
    go: nwg::Button,
    merge_btn: nwg::Button,
    markers_btn: nwg::Button,
    log: nwg::TextBox,
    timer: nwg::Timer,
    open_dlg: nwg::FileDialog,
    save_dlg: nwg::FileDialog,
    result: Arc<Mutex<Option<Result<(), String>>>>,
    running: RefCell<bool>,
    shown_log: RefCell<usize>,
    analysis: Arc<Mutex<Option<Result<Vec<String>, String>>>>,
    analyzing: RefCell<bool>,
    ready: RefCell<bool>,
    last: RefCell<String>,
}

fn is_json(s: &str) -> bool { s.to_lowercase().ends_with(".json") }

impl Ui {
    fn refresh(&self) {
        let inp = self.input.text();
        let json = is_json(&inp);
        self.ftype.set_enabled(json);
        self.fdate.set_enabled(json);
        let running = *self.running.borrow();
        let ready = *self.ready.borrow() && !*self.analyzing.borrow();
        self.go.set_enabled(!running && ready && !inp.is_empty() && !self.output.text().is_empty());
        self.browse.set_enabled(!running);
        self.save.set_enabled(!running);
    }

    fn set_input(&self, p: &str) {
        *self.last.borrow_mut() = p.to_string();
        self.input.set_text(p);
        let out = if is_json(p) { Path::new(p).with_extension("esp") } else { Path::new(p).with_extension("json") };
        self.output.set_text(&out.to_string_lossy());
        *self.ready.borrow_mut() = false;
        *self.analyzing.borrow_mut() = true;
        self.info_date.set_text("Дата исходного файла: —");
        self.dir.set_text("Направление: —");
        self.info_file.set_text("Файл: анализ...");
        self.status.set_text("Анализ файла...");
        self.refresh();
        let res = self.analysis.clone();
        let path = p.to_string();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(|| mfrjson::inspect(&path)).unwrap_or_else(|_| Err("не удалось прочитать файл".into()));
            *res.lock().unwrap() = Some(r);
        });
    }

    fn start(&self) {
        let inp = self.input.text();
        let out = self.output.text();
        let enc = ENCODINGS[self.enc.selection().unwrap_or(0)].1.to_string();
        let mut args: Vec<String> = vec!["mfrjson".into()];
        if is_json(&inp) {
            let ft = ["original", "esp", "esm"][self.ftype.selection().unwrap_or(0)];
            let fd = ["original", "now"][self.fdate.selection().unwrap_or(0)];
            args.extend(["to-plugin".into(), inp, out, "--encoding".into(), enc, "--file-type".into(), ft.into(), "--file-date".into(), fd.into()]);
        } else {
            args.extend(["to-json".into(), inp, out, "--encoding".into(), enc]);
        }
        PROGRESS.store(0, Ordering::Relaxed);
        self.set_bar(0, 0);
        if let Ok(mut l) = LOG.lock() { l.clear(); }
        *self.shown_log.borrow_mut() = 0;
        self.log.set_text("");
        *self.running.borrow_mut() = true;
        self.status.set_text("Конвертация...");
        self.refresh();
        let res = self.result.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(|| {
                if args[1] == "to-plugin" { mfrjson::to_plugin(&args) } else { mfrjson::to_json(&args) }
            });
            let out = match r {
                Ok(()) => Ok(()),
                Err(e) => Err(e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "неизвестная ошибка".into())),
            };
            *res.lock().unwrap() = Some(out);
        });
    }

    fn set_bar(&self, permille: u32, state: u8) {
        let w = (BAR_W as u64 * permille.min(1000) as u64 / 1000) as u32;
        *self.bar_state.borrow_mut() = state;
        // the grey remainder sits to the right of the fill (no overlapping labels)
        if w >= BAR_W { self.bar_bg.set_visible(false); } else { self.bar_bg.set_position(15 + w as i32, 278); self.bar_bg.set_size(BAR_W - w, BAR_H); self.bar_bg.set_visible(true); }
        for (i, f) in [&self.fill_green, &self.fill_blue, &self.fill_red].into_iter().enumerate() {
            if i as u8 == state && w > 0 { f.set_size(w, BAR_H); f.set_visible(true); } else { f.set_visible(false); }
        }
    }

    fn tick(&self) {
        if let Some(r) = self.analysis.lock().unwrap().take() {
            *self.analyzing.borrow_mut() = false;
            match r {
                Ok(lines) => {
                    self.info_date.set_text(&lines[0]);
                    self.dir.set_text(&lines[1]);
                    self.info_file.set_text(&lines[2]);
                    *self.ready.borrow_mut() = true;
                    self.status.set_text("Готово к работе");
                }
                Err(e) => {
                    self.info_date.set_text("Дата исходного файла: —");
                    self.dir.set_text("Направление: —");
                    self.info_file.set_text(&format!("Файл: ошибка • {e}"));
                    self.status.set_text("Файл не подходит");
                }
            }
            self.refresh();
        }
        if *self.running.borrow() { self.set_bar(PROGRESS.load(Ordering::Relaxed), 0); }
        else if *self.settle.borrow() > 0 {
            // repaint the final colour on a few later ticks (a single show/hide in one tick may not repaint)
            *self.settle.borrow_mut() -= 1;
            let st = *self.bar_state.borrow();
            self.set_bar(1000, st);
        }
        if *self.running.borrow() { if let Ok(l) = LOG.lock() {
            let mut n = self.shown_log.borrow_mut();
            if l.len() > *n {
                let mut t = self.log.text();
                for line in &l[*n..] { t.push_str(line); t.push_str("\r\n"); }
                self.log.set_text(&t);
                *n = l.len();
            }
        } }
        if let Some(r) = self.result.lock().unwrap().take() {
            *self.running.borrow_mut() = false;
            match r {
                Ok(()) => {
                    // fill to the very end (bypassing the themed bar's slow animation) and turn blue
                    self.set_bar(1000, 1);
                    *self.settle.borrow_mut() = 6;
                    self.status.set_text("Готово");
                }
                Err(e) => { self.set_bar(1000, 2); *self.settle.borrow_mut() = 6; self.status.set_text("Ошибка"); self.log.set_text(&format!("{}ОШИБКА: {}\r\n", self.log.text(), e)); }
            }
            self.refresh();
        }
    }
}

struct MUi {
    _labels: Vec<nwg::Label>,
    win: nwg::Window,
    list: nwg::ListBox<String>,
    add: nwg::Button,
    up: nwg::Button,
    down: nwg::Button,
    rem: nwg::Button,
    out: nwg::TextInput,
    save: nwg::Button,
    ftype: nwg::ComboBox<&'static str>,
    tr_in: nwg::TextInput,
    tr_btn: nwg::Button,
    bm_in: nwg::TextInput,
    bm_btn: nwg::Button,
    orig_dlg: nwg::FileDialog,
    bar_bg: nwg::Label,
    fill: [nwg::Label; 3],
    settle: RefCell<u8>,
    bar_state: RefCell<u8>,
    status: nwg::Label,
    go: nwg::Button,
    log: nwg::ListBox<String>,
    timer: nwg::Timer,
    add_dlg: nwg::FileDialog,
    save_dlg: nwg::FileDialog,
    files: RefCell<Vec<String>>,
    result: Arc<Mutex<Option<Result<(), String>>>>,
    running: RefCell<bool>,
    shown_log: RefCell<usize>,
}

fn wrap(s: &str, w: usize) -> Vec<String> {
    let ch: Vec<char> = s.chars().collect();
    if ch.is_empty() { return vec![String::new()]; }
    ch.chunks(w).map(|c| c.iter().collect()).collect()
}

fn load_rank(p: &str) -> (u32, String) {
    let n = Path::new(p).file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    let r = if n == "morrowind" { 0 } else if n == "tribunal" { 1 } else if n == "bloodmoon" { 2 } else if n.starts_with("mfr") || n.starts_with("edit_mfr") { 9 } else { 5 };
    (r, n)
}

impl MUi {
    fn show_list(&self) {
        let f = self.files.borrow();
        self.list.clear();
        for (i, p) in f.iter().enumerate() {
            let n = mfrjson::max_ref_index(p).map(|n| n.to_string()).unwrap_or("нет".into());
            self.list.push(format!("{}.  {}    [MAX_REF_INDEX: {}]", i + 1, p, n));
        }
    }
    fn refresh(&self) {
        let running = *self.running.borrow();
        let n = self.files.borrow().len();
        self.go.set_enabled(!running && n >= 1 && !self.out.text().is_empty());
        for b in [&self.add, &self.up, &self.down, &self.rem, &self.save, &self.tr_btn, &self.bm_btn] { b.set_enabled(!running); }
    }
    fn set_bar(&self, permille: u32, state: u8) {
        const W: u32 = 730;
        let w = (W as u64 * permille.min(1000) as u64 / 1000) as u32;
        *self.bar_state.borrow_mut() = state;
        if w >= W { self.bar_bg.set_visible(false); } else { self.bar_bg.set_position(15 + w as i32, 330); self.bar_bg.set_size(W - w, 22); self.bar_bg.set_visible(true); }
        for (i, f) in self.fill.iter().enumerate() { if i as u8 == state && w > 0 { f.set_size(w, 22); f.set_visible(true); } else { f.set_visible(false); } }
    }
    fn add_files(&self, new: Vec<String>) {
        {
            let mut f = self.files.borrow_mut();
            let mut new = new;
            new.sort_by_key(|p| load_rank(p));
            for p in new { if !f.iter().any(|x| x.eq_ignore_ascii_case(&p)) { f.push(p); } }
            f.sort_by_key(|p| load_rank(p).0); // stable: keeps the manual order inside a group
        }
        self.show_list();
        if self.out.text().is_empty() {
            if let Some(last) = self.files.borrow().last() { self.out.set_text(&Path::new(last).with_file_name("MERGED.esm").to_string_lossy()); }
        }
        self.refresh();
    }
    fn move_sel(&self, d: i32) {
        if let Some(i) = self.list.selection() {
            let j = i as i32 + d;
            if j < 0 || j as usize >= self.files.borrow().len() { return; }
            self.files.borrow_mut().swap(i, j as usize);
            self.show_list();
            self.list.set_selection(Some(j as usize));
        }
    }
    fn start(&self) {
        let out = self.out.text();
        let files = self.files.borrow().clone();
        let ft = ["esm", "esp"][self.ftype.selection().unwrap_or(0)];
        let mut args: Vec<String> = vec!["mfrjson".into(), "merge".into(), out];
        args.extend(files);
        args.extend(["--file-type".into(), ft.into(), "--file-date".into(), "now".into()]);
        for (key, t) in [("--tribunal", self.tr_in.text()), ("--bloodmoon", self.bm_in.text())] {
            let t = t.trim().to_string();
            if !t.is_empty() { args.push(key.into()); args.push(t); }
        }
        PROGRESS.store(0, Ordering::Relaxed);
        self.set_bar(0, 0);
        if let Ok(mut l) = LOG.lock() { l.clear(); }
        *self.shown_log.borrow_mut() = 0;
        self.log.clear();
        *self.running.borrow_mut() = true;
        self.status.set_text("Слияние...");
        self.refresh();
        let res = self.result.clone();
        std::thread::Builder::new().stack_size(256 << 20).spawn(move || {
            let r = std::panic::catch_unwind(|| mfrjson::merge::merge(&args));
            let out = match r {
                Ok(()) => Ok(()),
                Err(e) => Err(e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "неизвестная ошибка".into())),
            };
            *res.lock().unwrap() = Some(out);
        }).unwrap();
    }
    fn tick(&self) {
        if *self.running.borrow() { self.set_bar(PROGRESS.load(Ordering::Relaxed), 0); }
        else if *self.settle.borrow() > 0 { *self.settle.borrow_mut() -= 1; let st = *self.bar_state.borrow(); self.set_bar(1000, st); }
        if let Some(r) = self.result.lock().unwrap().take() {
            *self.running.borrow_mut() = false;
            match r {
                Ok(()) => { self.set_bar(1000, 1); *self.settle.borrow_mut() = 6; self.status.set_text("Готово"); }
                Err(e) => { self.set_bar(1000, 2); *self.settle.borrow_mut() = 6; self.status.set_text("Ошибка"); for chunk in wrap(&format!("ОШИБКА: {}", e), 78) { self.log.push(chunk); } }
            } self.refresh();
        }
        if let Ok(l) = LOG.lock() {
            let mut n = self.shown_log.borrow_mut();
            if l.len() > *n {
                for line in &l[*n..] { for chunk in wrap(line, 78) { self.log.push(chunk); } }
                *n = l.len();
                let c = self.log.len();
                if c > 0 { self.log.set_selection(Some(c - 1)); }
            }
        }
    }
}

fn build_merge(icon: &nwg::Icon) -> Rc<MUi> {
    let mut win: nwg::Window = Default::default();
    nwg::Window::builder().size((760, 700)).position((330, 100)).title("MFRJSON — слияние плагинов в один").flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::MINIMIZE_BOX).icon(Some(icon)).build(&mut win).unwrap();
    let mut l0 = Default::default();
    nwg::Label::builder().text("Порядок загрузки сверху вниз: следующий файл побеждает при конфликте. MFR — последним.").position((15, 10)).size((730, 22)).parent(&win).build(&mut l0).unwrap();
    let mut list = Default::default();
    nwg::ListBox::builder().position((15, 38)).size((620, 190)).parent(&win).build(&mut list).unwrap();
    let mut add = Default::default();
    nwg::Button::builder().text("Добавить...").position((645, 38)).size((100, 28)).parent(&win).build(&mut add).unwrap();
    let mut up = Default::default();
    nwg::Button::builder().text("Выше").position((645, 76)).size((100, 28)).parent(&win).build(&mut up).unwrap();
    let mut down = Default::default();
    nwg::Button::builder().text("Ниже").position((645, 114)).size((100, 28)).parent(&win).build(&mut down).unwrap();
    let mut rem = Default::default();
    nwg::Button::builder().text("Убрать").position((645, 152)).size((100, 28)).parent(&win).build(&mut rem).unwrap();
    let mut l1 = Default::default();
    nwg::Label::builder().text("Результат:").position((15, 244)).size((100, 22)).parent(&win).build(&mut l1).unwrap();
    let mut out = Default::default();
    nwg::TextInput::builder().position((15, 270)).size((620, 26)).parent(&win).build(&mut out).unwrap();
    let mut save = Default::default();
    nwg::Button::builder().text("Сохранить...").position((645, 269)).size((100, 28)).parent(&win).build(&mut save).unwrap();
    let mut l2 = Default::default();
    nwg::Label::builder().text("Тип плагина:").position((15, 304)).size((110, 22)).parent(&win).build(&mut l2).unwrap();
    let mut ftype = Default::default();
    nwg::ComboBox::builder().collection(vec!["ESM", "ESP"]).selected_index(Some(0)).position((130, 300)).size((120, 28)).parent(&win).build(&mut ftype).unwrap();
    let mut l3 = Default::default();
    nwg::Label::builder().text("Tribunal (оригинал):").position((15, 342)).size((170, 22)).parent(&win).build(&mut l3).unwrap();
    let mut tr_in = Default::default();
    nwg::TextInput::builder().position((190, 338)).size((445, 26)).parent(&win).build(&mut tr_in).unwrap();
    let mut tr_btn = Default::default();
    nwg::Button::builder().text("Выбрать...").position((645, 337)).size((100, 28)).parent(&win).build(&mut tr_btn).unwrap();
    let mut l4 = Default::default();
    nwg::Label::builder().text("Bloodmoon (оригинал):").position((15, 376)).size((170, 22)).parent(&win).build(&mut l4).unwrap();
    let mut bm_in = Default::default();
    nwg::TextInput::builder().position((190, 372)).size((445, 26)).parent(&win).build(&mut bm_in).unwrap();
    let mut bm_btn = Default::default();
    nwg::Button::builder().text("Выбрать...").position((645, 371)).size((100, 28)).parent(&win).build(&mut bm_btn).unwrap();
    let mut l5 = Default::default();
    nwg::Label::builder().text("Оригиналы нужны, только если в список добавлены плагины со ссылками на объекты Tribunal/Bloodmoon (для перевода их номеров). Иначе оставь пустым.").position((15, 402)).size((730, 40)).parent(&win).build(&mut l5).unwrap();
    let mut bar_bg = Default::default();
    nwg::Label::builder().text("").position((15, 452)).size((730, 22)).background_color(Some([220, 220, 220])).parent(&win).build(&mut bar_bg).unwrap();
    let mk = |c: [u8; 3]| { let mut l = Default::default(); nwg::Label::builder().text("").position((15, 452)).size((1, 22)).background_color(Some(c)).flags(nwg::LabelFlags::NONE).parent(&win).build(&mut l).unwrap(); l };
    let fill = [mk([37, 176, 6]), mk([0, 120, 215]), mk([200, 40, 40])];
    for f in &fill { f.set_visible(false); }
    let mut status = Default::default();
    nwg::Label::builder().text("Добавь один или больше файлов (esm/esp/json)").position((15, 486)).size((560, 22)).parent(&win).build(&mut status).unwrap();
    let mut go = Default::default();
    nwg::Button::builder().text("Объединить").position((595, 482)).size((150, 30)).parent(&win).build(&mut go).unwrap();
    let mut log = Default::default();
    nwg::ListBox::builder().position((15, 524)).size((730, 160)).parent(&win).build(&mut log).unwrap();
    let mut timer = Default::default();
    nwg::Timer::builder().parent(&win).interval(150).stopped(false).build(&mut timer).unwrap();
    let mut add_dlg = Default::default();
    nwg::FileDialog::builder().title("Выбери плагины").action(nwg::FileDialogAction::Open).multiselect(true).filters("TES3 и JSON(*.esm;*.esp;*.omwaddon;*.json)|Все файлы(*.*)").build(&mut add_dlg).unwrap();
    let mut orig_dlg = Default::default();
    nwg::FileDialog::builder().title("Выбери оригинал").action(nwg::FileDialogAction::Open).filters("TES3 и JSON(*.esm;*.esp;*.json)|Все файлы(*.*)").build(&mut orig_dlg).unwrap();
    let mut save_dlg = Default::default();
    nwg::FileDialog::builder().title("Сохранить как").action(nwg::FileDialogAction::Save).filters("Все файлы(*.*)").build(&mut save_dlg).unwrap();
    let ui = Rc::new(MUi { _labels: vec![l0, l1, l2, l3, l4, l5], win, list, add, up, down, rem, out, save, ftype, tr_in, tr_btn, bm_in, bm_btn, orig_dlg, bar_bg, fill, settle: RefCell::new(0), bar_state: RefCell::new(0), status, go, log, timer, add_dlg, save_dlg, files: RefCell::new(vec![]), result: Arc::new(Mutex::new(None)), running: RefCell::new(false), shown_log: RefCell::new(0) });
    ui.refresh();
    let u = ui.clone();
    let h = nwg::full_bind_event_handler(&ui.win.handle, move |evt, evt_data, handle| {
        use nwg::Event as E;
        match evt {
            E::OnWindowClose => { if let nwg::EventData::OnWindowClose(d) = evt_data { d.close(false); } u.win.set_visible(false); }
            E::OnTimerTick => u.tick(),
            E::OnTextInput => u.refresh(),
            E::OnButtonClick => {
                if handle == u.add.handle {
                    if u.add_dlg.run(Some(&u.win)) {
                        if let Ok(items) = u.add_dlg.get_selected_items() { u.add_files(items.into_iter().map(|x| x.to_string_lossy().to_string()).collect()); }
                    }
                } else if handle == u.rem.handle {
                    if let Some(i) = u.list.selection() { u.files.borrow_mut().remove(i); u.show_list(); u.refresh(); }
                } else if handle == u.up.handle { u.move_sel(-1); }
                else if handle == u.down.handle { u.move_sel(1); }
                else if handle == u.save.handle {
                    if u.save_dlg.run(Some(&u.win)) { if let Ok(p) = u.save_dlg.get_selected_item() { u.out.set_text(&p.to_string_lossy()); u.refresh(); } }
                } else if handle == u.tr_btn.handle || handle == u.bm_btn.handle {
                    if u.orig_dlg.run(Some(&u.win)) {
                        if let Ok(p) = u.orig_dlg.get_selected_item() { if handle == u.tr_btn.handle { u.tr_in.set_text(&p.to_string_lossy()); } else { u.bm_in.set_text(&p.to_string_lossy()); } }
                    }
                } else if handle == u.go.handle { u.start(); }
            }
            _ => {}
        }
    });
    std::mem::forget(h);
    ui
}

pub fn main() {
    std::panic::set_hook(Box::new(|info| {
        let msg = info.payload().downcast_ref::<String>().cloned().or_else(|| info.payload().downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        if let Ok(mut l) = LOG.lock() { l.push(format!("ОШИБКА: {msg}")); }
    }));
    nwg::init().expect("не удалось инициализировать окно");
    nwg::enable_visual_styles();
    let mut font = nwg::Font::default();
    nwg::Font::builder().family("Segoe UI").size(18).build(&mut font).ok();
    let _ = nwg::Font::set_global_default(Some(font));

    let mut icon = Default::default();
    if let Ok(embed) = nwg::EmbedResource::load(None) {
        nwg::Icon::builder().source_embed(Some(&embed)).source_embed_id(1).build(&mut icon).ok();
    }
    let mut window: nwg::Window = Default::default();
    nwg::Window::builder().size((760, 590)).position((300, 150)).title("MFRJSON 0.2.6 — TES3 ESM/ESP ↔ JSON").flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::VISIBLE | nwg::WindowFlags::MINIMIZE_BOX).ex_flags(0x10).icon(Some(&icon)).build(&mut window).unwrap();

    let mut lbl = Default::default();
    nwg::Label::builder().text("TES3 ESM / ESP ↔ JSON • автоопределение кодировки").position((15, 10)).size((730, 22)).parent(&window).build(&mut lbl).unwrap();

    let mut input = Default::default();
    nwg::TextInput::builder().position((15, 42)).size((620, 26)).parent(&window).build(&mut input).unwrap();
    let mut browse = Default::default();
    nwg::Button::builder().text("Обзор...").position((645, 41)).size((100, 28)).parent(&window).build(&mut browse).unwrap();
    let mut output = Default::default();
    nwg::TextInput::builder().position((15, 78)).size((620, 26)).parent(&window).build(&mut output).unwrap();
    let mut save = Default::default();
    nwg::Button::builder().text("Сохранить...").position((645, 77)).size((100, 28)).parent(&window).build(&mut save).unwrap();

    let mut l1 = Default::default();
    nwg::Label::builder().text("Кодировка:").position((15, 120)).size((100, 22)).parent(&window).build(&mut l1).unwrap();
    let mut enc = Default::default();
    nwg::ComboBox::builder().collection(ENCODINGS.iter().map(|x| x.0).collect()).selected_index(Some(0)).position((130, 116)).size((220, 28)).parent(&window).build(&mut enc).unwrap();

    let mut l2 = Default::default();
    nwg::Label::builder().text("Тип плагина:").position((15, 155)).size((110, 22)).parent(&window).build(&mut l2).unwrap();
    let mut ftype = Default::default();
    nwg::ComboBox::builder().collection(TYPES.to_vec()).selected_index(Some(0)).position((130, 151)).size((190, 28)).parent(&window).build(&mut ftype).unwrap();
    let mut l3 = Default::default();
    nwg::Label::builder().text("Дата файла:").position((335, 155)).size((105, 22)).parent(&window).build(&mut l3).unwrap();
    let mut fdate = Default::default();
    nwg::ComboBox::builder().collection(DATES.to_vec()).selected_index(Some(0)).position((445, 151)).size((220, 28)).parent(&window).build(&mut fdate).unwrap();

    let mut info_date = Default::default();
    nwg::Label::builder().text("Дата исходного файла: —").position((15, 192)).size((730, 22)).parent(&window).build(&mut info_date).unwrap();
    let mut dir = Default::default();
    nwg::Label::builder().text("Направление: —").position((15, 218)).size((730, 22)).parent(&window).build(&mut dir).unwrap();
    let mut info_file = Default::default();
    nwg::Label::builder().text("Файл: —").position((15, 244)).size((730, 22)).parent(&window).build(&mut info_file).unwrap();
    let mut bar_bg = Default::default();
    nwg::Label::builder().text("").position((15, 278)).size((BAR_W as i32, BAR_H as i32)).background_color(Some([220, 220, 220])).parent(&window).build(&mut bar_bg).unwrap();
    let mut fill_green = Default::default();
    nwg::Label::builder().text("").position((15, 278)).size((1, BAR_H as i32)).background_color(Some([37, 176, 6])).flags(nwg::LabelFlags::NONE).parent(&window).build(&mut fill_green).unwrap();
    let mut fill_blue = Default::default();
    nwg::Label::builder().text("").position((15, 278)).size((1, BAR_H as i32)).background_color(Some([0, 120, 215])).flags(nwg::LabelFlags::NONE).parent(&window).build(&mut fill_blue).unwrap();
    let mut fill_red = Default::default();
    nwg::Label::builder().text("").position((15, 278)).size((1, BAR_H as i32)).background_color(Some([200, 40, 40])).flags(nwg::LabelFlags::NONE).parent(&window).build(&mut fill_red).unwrap();
    fill_green.set_visible(false);
    fill_blue.set_visible(false);
    fill_red.set_visible(false);
    let mut status = Default::default();
    nwg::Label::builder().text("Готово к работе").position((15, 312)).size((250, 22)).parent(&window).build(&mut status).unwrap();
    let mut go = Default::default();
    nwg::Button::builder().text("Конвертировать").position((595, 308)).size((150, 30)).parent(&window).build(&mut go).unwrap();
    let mut merge_btn = Default::default();
    nwg::Button::builder().text("Слияние...").position((435, 308)).size((150, 30)).parent(&window).build(&mut merge_btn).unwrap();
    let mut markers_btn = Default::default();
    nwg::Button::builder().text("Маркеры...").position((275, 308)).size((150, 30)).parent(&window).build(&mut markers_btn).unwrap();
    let mut log = Default::default();
    nwg::TextBox::builder().flags(nwg::TextBoxFlags::VISIBLE | nwg::TextBoxFlags::VSCROLL | nwg::TextBoxFlags::TAB_STOP).position((15, 350)).size((730, 200)).readonly(true).parent(&window).build(&mut log).unwrap();

    let mut timer = Default::default();
    nwg::Timer::builder().parent(&window).interval(150).stopped(false).build(&mut timer).unwrap();
    let mut open_dlg = Default::default();
    nwg::FileDialog::builder().title("Выбери файл").action(nwg::FileDialogAction::Open).filters("TES3 и JSON(*.esm;*.esp;*.omwaddon;*.json)|Все файлы(*.*)").build(&mut open_dlg).unwrap();
    let mut save_dlg = Default::default();
    nwg::FileDialog::builder().title("Сохранить как").action(nwg::FileDialogAction::Save).filters("Все файлы(*.*)").build(&mut save_dlg).unwrap();

    let ui = Rc::new(Ui { window, input, output, browse, save, enc, ftype, fdate, info_date, dir, info_file, icon, bar_bg, fill_green, fill_blue, fill_red, bar_state: RefCell::new(0), settle: RefCell::new(0), status, go, merge_btn, markers_btn, log, timer, open_dlg, save_dlg, result: Arc::new(Mutex::new(None)), running: RefCell::new(false), shown_log: RefCell::new(0), analysis: Arc::new(Mutex::new(None)), analyzing: RefCell::new(false), ready: RefCell::new(false), last: RefCell::new(String::new()) });
    ui.refresh();
    let mui = build_merge(&ui.icon);
    // MFRJSON.exe <file> pre-fills the input (drag a file onto the exe); --run starts at once
    let cli: Vec<String> = std::env::args().skip(1).collect();
    let merge_mode = cli.iter().any(|x| x == "--merge");
    let files: Vec<String> = cli.iter().filter(|x| !x.starts_with("--")).cloned().collect();
    if merge_mode {
        mui.add_files(files.clone());
        mui.win.set_visible(true);
        mui.win.invalidate();
    } else if let Some(f) = files.first() { ui.set_input(f); }
    if cli.iter().any(|x| x == "--run") { ui.start(); }

    let ui2 = ui.clone();
    let mui = mui.clone();
    let handler = nwg::full_bind_event_handler(&ui.window.handle, move |evt, evt_data, handle| {
        use nwg::Event as E;
        match evt {
            E::OnWindowClose => nwg::stop_thread_dispatch(),
            E::OnTimerTick => ui2.tick(),
            E::OnFileDrop => {
                if let nwg::EventData::OnFileDrop(d) = evt_data {
                    if let Some(f) = d.files().first() { if !*ui2.running.borrow() { ui2.set_input(f); } }
                }
            }
            E::OnTextInput => {
                if handle == ui2.input.handle {
                    let t = ui2.input.text();
                    if t != *ui2.last.borrow() && Path::new(&t).is_file() && !*ui2.running.borrow() { ui2.set_input(&t); }
                    else if t != *ui2.last.borrow() { *ui2.ready.borrow_mut() = false; ui2.refresh(); }
                } else { ui2.refresh(); }
            }
            E::OnButtonClick => {
                if handle == ui2.browse.handle {
                    if ui2.open_dlg.run(Some(&ui2.window)) {
                        if let Ok(p) = ui2.open_dlg.get_selected_item() { ui2.set_input(&p.to_string_lossy()); }
                    }
                } else if handle == ui2.save.handle {
                    if ui2.save_dlg.run(Some(&ui2.window)) {
                        if let Ok(p) = ui2.save_dlg.get_selected_item() { ui2.output.set_text(&p.to_string_lossy()); ui2.refresh(); }
                    }
                } else if handle == ui2.go.handle {
                    ui2.start();
                } else if handle == ui2.markers_btn.handle {
                    if ui2.open_dlg.run(Some(&ui2.window)) {
                        if let Ok(p) = ui2.open_dlg.get_selected_item() {
                            let p = p.to_string_lossy().to_string();
                            let r = std::panic::catch_unwind(|| mfrjson::fix_markers(&p)).unwrap_or_else(|_| Err("не удалось обработать файл".into()));
                            match r {
                                Ok(m) => { nwg::modal_info_message(&ui2.window, "Маркеры", &m); }
                                Err(e) => { nwg::modal_error_message(&ui2.window, "Маркеры", &e); }
                            }
                        }
                    }
                } else if handle == ui2.merge_btn.handle {
                    mui.win.set_visible(true);
                    mui.win.invalidate();
                    mui.win.set_focus();
                }
            }
            _ => {}
        }
    });
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
}

}
#[cfg(windows)]
fn main() { win::main() }
