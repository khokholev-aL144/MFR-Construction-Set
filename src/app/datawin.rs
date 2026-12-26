//! окно Data Files как в оригинальном CS: список плагинов с галочками, сведения о файле, активный файл;
//! порядок загрузки по умолчанию — по дате изменения, его можно менять вручную; отметка плагинов сразу пачкой
use super::dialogs::Lay;
use super::widgets as w;
use super::i18n::tl;
use super::ui::*;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use std::collections::BTreeSet;
use std::time::SystemTime;

/// сколько файлов можно подключить одновременно: номер мастера в ссылках на объекты занимает один байт
pub const MAX_PLUGINS: usize = 255;

#[derive(Clone)]
pub struct DataEntry {
    pub name: String, pub path: String, pub size: u64, pub mtime: SystemTime, pub created: Option<SystemTime>,
    pub masters: Vec<String>, pub esm: bool, pub load: bool, pub active: bool,
    pub author: String, pub summary: String, pub version: f32, pub records: u32,
}

impl DataEntry { fn esm_official(&self) -> bool { ["morrowind.esm","tribunal.esm","bloodmoon.esm","mfr.esm"].iter().any(|n| self.name.eq_ignore_ascii_case(n)) } }

pub struct DataWin { pub e: Vec<DataEntry>, pub sel: BTreeSet<usize>, pub anchor: Option<usize>, pub cur: Option<usize>, pub msg: String, pub details: bool, pub filter: String, pub scroll_y: f32, pub kb_scroll: Option<usize>, metadata: Option<MetadataEdit> }

struct MetadataEdit {
    path: String,
    author: String,
    summary: String,
    original_author: String,
    original_summary: String,
    baseline: [u8; 288],
    encoding: &'static encoding_rs::Encoding,
}

fn metadata_ranges(bytes: &[u8]) -> Result<std::ops::Range<usize>, String> {
    let end = mfrcs::core::header_count_offset(bytes)?;
    Ok(end - 288..end)
}

fn set_metadata_field(dst: &mut [u8], text: &str, enc: &'static encoding_rs::Encoding) -> Result<(), String> {
    let (bytes, _, errors) = enc.encode(text);
    if errors || text.contains('\0') {
        return Err(format!("{} ({})", tl("Text cannot be saved in the plugin encoding"), enc.name()));
    }
    if bytes.len() > dst.len() {
        return Err(format!("{} {}", tl("Maximum number of bytes:"), dst.len()));
    }
    dst.fill(0);
    dst[..bytes.len()].copy_from_slice(&bytes);
    Ok(())
}

pub enum DataOut { Keep, Cancel, Load(Vec<String>, Option<String>) }

fn read_header(path: &std::path::Path, enc: &'static encoding_rs::Encoding) -> (Vec<String>, String, String, f32, u32) {
    use std::io::Read;
    let mut head = vec![0u8; 8192];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    head.truncate(n);
    let (mut masters, mut author, mut summary, mut ver, mut recs) = (vec![], String::new(), String::new(), 0f32, 0u32);
    if n < 16 { return (masters, author, summary, ver, recs); }
    let cs = |b: &[u8]| -> String { let b = match b.iter().position(|&c| c == 0) { Some(p) => &b[..p], None => b }; enc.decode_without_bom_handling(b).0.to_string() };
    let end = 16 + u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize;
    if &head[..4] != b"TES3" { return (masters, author, summary, ver, recs); }
    head.truncate(end);
    let mut q = 16;
    while q + 8 <= head.len() {
        let l = u32::from_le_bytes(head[q + 4..q + 8].try_into().unwrap()) as usize;
        if q + 8 + l > head.len() { break; }
        let b = &head[q + 8..q + 8 + l];
        match &head[q..q + 4] {
            b"MAST" => masters.push(cs(b)),
            b"HEDR" if l >= 300 => {
                ver = f32::from_le_bytes(b[0..4].try_into().unwrap());
                author = cs(&b[8..40]);
                summary = cs(&b[40..296]).replace("\r\n", "\n");
                recs = u32::from_le_bytes(b[296..300].try_into().unwrap());
            }
            _ => {}
        }
        q += 8 + l;
    }
    (masters, author, summary, ver, recs)
}

/// m/d/yyyy, как в CS (по UTC)
pub fn fmt_date(t: SystemTime) -> String {
    let secs = t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let z = secs.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{m}/{d}/{y}")
}

fn fmt_size(n: u64) -> String { if n > 1 << 20 { format!("{:.1} MB", n as f64 / 1048576.0) } else { format!("{} KB", n / 1024) } }

fn default_cmp(a: &DataEntry, b: &DataEntry) -> std::cmp::Ordering {
    (!a.esm, a.mtime, a.name.to_lowercase()).cmp(&(!b.esm, b.mtime, b.name.to_lowercase()))
}

impl DataWin {
    /// `order` — порядок, сохранённый в ini (пусто = по дате); `loaded` — пути уже загруженных файлов, `active` — путь активного
    pub fn scan(roots: &[std::path::PathBuf], order: &[String], enc_label: &str, loaded: &[String], active: Option<&str>) -> DataWin {
        let enc = if enc_label == "auto" { encoding_rs::WINDOWS_1251 } else { encoding_rs::Encoding::for_label(enc_label.as_bytes()).unwrap_or(encoding_rs::WINDOWS_1251) };
        let mut by_name = std::collections::BTreeMap::new();
        for dir in roots {
            if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && !super::rescleanup::reparse(&m)) { continue; }
            let Ok(rd) = std::fs::read_dir(dir) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                if ext != "esm" && ext != "esp" { continue; }
                let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
                if !m.is_file() || super::rescleanup::reparse(&m) { continue; }
                let (masters, author, summary, version, records) = read_header(&p, enc);
                let ps = p.to_string_lossy().to_string();
                let fname = |o: &str| o.rsplit(|c| c == '/' || c == '\\').next().unwrap_or(o).to_lowercase();
                let me = fname(&ps);
                let same = |o: &str| fname(o) == me;
                by_name.insert(me.clone(), DataEntry { name: p.file_name().unwrap().to_string_lossy().to_string(), path: ps.clone(), size: m.len(), mtime: m.modified().unwrap_or(SystemTime::UNIX_EPOCH), created: m.created().ok(),
                    masters, esm: ext == "esm", load: loaded.iter().any(|l| same(l)), active: ext != "esm" && active.map(|a| same(a)).unwrap_or(false), author, summary, version, records });
            }
        }
        let mut v: Vec<_> = by_name.into_values().collect();
        v.sort_by(default_cmp);
        if !order.is_empty() {
            // сохранённый порядок: известные файлы по списку (внутри своей группы), новые — в конец группы по дате
            let pos = |n: &str| order.iter().position(|o| o.eq_ignore_ascii_case(n)).unwrap_or(usize::MAX);
            v.sort_by(|a, b| (!a.esm, pos(&a.name)).cmp(&(!b.esm, pos(&b.name))).then(default_cmp(a, b)));
        }
        // как в CS: при открытии ни одна строка не выделена, кнопки для выделенных строк недоступны
        DataWin { e: v, sel: BTreeSet::new(), anchor: None, cur: None, msg: String::new(), details: false, filter: String::new(), scroll_y: 0.0, kb_scroll: None, metadata: None }
    }

    pub fn names(&self) -> Vec<String> { self.e.iter().map(|e| e.name.clone()).collect() }
    pub fn is_default_order(&self) -> bool { let mut d = self.e.clone(); d.sort_by(default_cmp); d.iter().map(|e| &e.name).eq(self.e.iter().map(|e| &e.name)) }

    fn idx(&self, name: &str) -> Option<usize> { self.e.iter().position(|e| e.name.eq_ignore_ascii_case(name)) }

    /// включает/выключает файлы: при включении подтягиваются мастера, при выключении — зависящие от файла плагины
    pub fn set_checked(&mut self, which: &[usize], on: bool) {
        let mut work: Vec<usize> = which.to_vec();
        while let Some(i) = work.pop() {
            if self.e[i].load == on { continue; }
            self.e[i].load = on;
            if on {
                let ms = self.e[i].masters.clone();
                for m in ms { if let Some(j) = self.idx(&m) { work.push(j); } }
            } else {
                if self.e[i].active { self.e[i].active = false; }
                let nm = self.e[i].name.clone();
                for j in 0..self.e.len() { if self.e[j].load && self.e[j].masters.iter().any(|m| m.eq_ignore_ascii_case(&nm)) { work.push(j); } }
            }
        }
    }

    /// мастер должен стоять в списке раньше зависящего от него плагина
    fn order_problem(&self) -> Option<(String, String)> {
        for (i, e) in self.e.iter().enumerate() {
            for m in &e.masters { if let Some(j) = self.idx(m) { if j > i { return Some((e.name.clone(), self.e[j].name.clone())); } } }
        }
        None
    }

    fn move_sel(&mut self, up: bool) {
        let n = self.e.len();
        let mut sel = self.sel.clone();
        let order: Vec<usize> = if up { (0..n).collect() } else { (0..n).rev().collect() };
        for i in order {
            if !sel.contains(&i) { continue; }
            let j = if up { if i == 0 { continue } else { i - 1 } } else { if i + 1 >= n { continue } else { i + 1 } };
            if sel.contains(&j) || self.e[i].esm != self.e[j].esm { continue; }
            self.e.swap(i, j);
            if let Some((a, b)) = self.order_problem() {
                self.e.swap(i, j);
                self.msg = format!("{} «{a}» {} «{b}»", tl("Cannot move: plugin"), tl("must load after its master"));
                continue;
            }
            sel.remove(&i); sel.insert(j);
            if self.cur == Some(i) { self.cur = Some(j); }
            if self.anchor == Some(i) { self.anchor = Some(j); }
        }
        self.sel = sel;
    }

    fn toggle_all(&mut self) { if self.sel.len() == self.e.len() { self.sel.clear(); } else { self.sel = (0..self.e.len()).collect(); } }
    /// после «Даты мастеров»: перечитать даты файлов и сразу переставить мастера по новой дате, порядок плагинов не трогаем
    fn resort_masters(&mut self) {
        for e in self.e.iter_mut() {
            if let Ok(m) = std::fs::metadata(&e.path) { e.mtime = m.modified().unwrap_or(e.mtime); e.created = m.created().ok(); }
        }
        let cur = self.cur.and_then(|i| self.e.get(i)).map(|e| e.path.clone());
        let sel: Vec<String> = self.sel.iter().filter_map(|&i| self.e.get(i)).map(|e| e.path.clone()).collect();
        let (mut m, rest): (Vec<DataEntry>, Vec<DataEntry>) = std::mem::take(&mut self.e).into_iter().partition(|e| e.esm);
        m.sort_by(default_cmp);
        m.extend(rest);
        self.e = m;
        self.cur = cur.and_then(|p| self.e.iter().position(|e| e.path == p));
        self.sel = sel.iter().filter_map(|p| self.e.iter().position(|e| &e.path == p)).collect();
        self.anchor = self.cur;
    }
    fn reset_order(&mut self) { self.e.sort_by(default_cmp); self.sel.clear(); self.cur = None; self.anchor = None; }

    fn result(&self) -> Result<(Vec<String>, Option<String>), String> {
        let on: Vec<&DataEntry> = self.e.iter().filter(|e| e.load).collect();
        if on.is_empty() { return Err(super::rescleanup::tr("Выбери хотя бы один плагин или мастер-файл: без него редактору не с чем работать.", "Select at least one plugin or master file: the editor needs something to work with.").into()); }
        if on.len() > MAX_PLUGINS { return Err(format!("{} {MAX_PLUGINS}: {}", tl("Too many plugins, the maximum is"), on.len())); }
        let active = on.iter().find(|e| e.active).map(|e| e.path.clone());
        let paths = on.iter().filter(|e| !e.active).map(|e| e.path.clone()).collect();
        Ok((paths, active))
    }
}

#[repr(C)] #[derive(Default, Clone, Copy)]
struct SysTime { y: u16, mo: u16, dow: u16, d: u16, h: u16, mi: u16, s: u16, ms: u16 }
#[repr(C)] #[derive(Default, Clone, Copy)]
struct FileTime { lo: u32, hi: u32 }
extern "system" {
    fn GetLocalTime(st: *mut SysTime);
    fn TzSpecificLocalTimeToSystemTime(tz: *const u8, local: *const SysTime, utc: *mut SysTime) -> i32;
    fn SystemTimeToFileTime(st: *const SysTime, ft: *mut FileTime) -> i32;
}

/// нынешнее местное время в виде времени и даты для ZIP
pub(super) fn dos_now() -> (u16, u16) {
    let mut t = SysTime::default();
    unsafe { GetLocalTime(&mut t) };
    ((t.h << 11) | (t.mi << 5) | (t.s / 2), (t.y.clamp(1980, 2107) - 1980) << 9 | (t.mo.max(1) << 5) | t.d.max(1))
}

/// местное время (как его показывает Проводник) в SystemTime
fn local_to_system(y: u16, mo: u16, d: u16, h: u16, mi: u16, s: u16) -> Option<std::time::SystemTime> {
    let local = SysTime { y, mo, d, h, mi, s, ..Default::default() };
    let (mut utc, mut ft) = (SysTime::default(), FileTime::default());
    unsafe {
        if TzSpecificLocalTimeToSystemTime(std::ptr::null(), &local, &mut utc) == 0 { return None; }
        if SystemTimeToFileTime(&utc, &mut ft) == 0 { return None; }
    }
    let t = ((ft.hi as u64) << 32) | ft.lo as u64;
    let unix100 = t.checked_sub(116_444_736_000_000_000)?;
    Some(std::time::UNIX_EPOCH + std::time::Duration::from_nanos(unix100 * 100))
}

/// родные даты мастеров Morrowind (даты уточнил Антон, время везде 01:00 по местному времени)
const MASTER_DATES: [(&str, [u16; 6]); 8] = [
    ("Morrowind.esm", [2002, 6, 21, 1, 0, 0]),
    ("Tribunal.esm", [2003, 7, 15, 1, 0, 0]),
    ("Bloodmoon.esm", [2003, 7, 28, 1, 0, 0]),
    // дальше — необязательные: в каком порядке их ждут плагины, решил автор MFR
    ("Tamriel_Data.esm", [2012, 1, 1, 1, 0, 0]),
    ("Cyr_Main.esm", [2013, 2, 1, 1, 0, 0]),
    ("Sky_Main.esm", [2014, 3, 1, 1, 0, 0]),
    ("TR_Mainland.esm", [2015, 4, 1, 1, 0, 0]),
    ("MFR.esm", [2020, 5, 1, 1, 0, 0]),
];
/// сколько первых мастеров есть в любой полной игре: только об их отсутствии и сообщается
const GAME_MASTERS: usize = 3;

/// выставить мастерам даты создания и изменения; возвращает сообщение для строки состояния
fn set_master_dates(dir: &std::path::Path) -> String {
    use std::os::windows::fs::FileTimesExt;
    let ru = super::i18n::is_ru();
    let (mut ok, mut fail, mut missing) = (vec![], vec![], vec![]);
    for (i, (name, d)) in MASTER_DATES.iter().enumerate() {
        let p = dir.join(name);
        let short = name.trim_end_matches(".esm");
        if !p.exists() { if i < GAME_MASTERS { missing.push(short); } continue; }
        let Some(t) = local_to_system(d[0], d[1], d[2], d[3], d[4], d[5]) else { fail.push(short); continue };
        let r = std::fs::OpenOptions::new().write(true).open(&p).and_then(|f| f.set_times(std::fs::FileTimes::new().set_accessed(t).set_modified(t).set_created(t)));
        if r.is_ok() { ok.push(short); } else { fail.push(short); }
    }
    let mut out = String::new();
    for (names, text) in [(ok, if ru { "Даты выставлены" } else { "Dates set" }), (missing, if ru { "Не найдены" } else { "Not found" }), (fail, if ru { "Не удалось изменить" } else { "Could not change" })] {
        if !names.is_empty() { out += &format!("{}{text}: {}.", if out.is_empty() { "" } else { " " }, names.join(", ")); }
    }
    out
}

fn check_box(ui: &Ui, rc: Rect, on: bool, bold: bool) {
    let col = ui.visuals().text_color();
    ui.painter().rect_filled(rc, 0.0, ui.visuals().extreme_bg_color);
    ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, col), egui::StrokeKind::Inside);
    if on {
        let w = if bold { 2.2 } else { 1.6 };
        let r = rc.shrink(rc.width() * 0.18);
        ui.painter().line_segment([r.left_top(), r.right_bottom()], Stroke::new(w, col));
        ui.painter().line_segment([r.right_top(), r.left_bottom()], Stroke::new(w, col));
    }
}

impl App {
    pub fn open_data_files(&mut self) {
        let loaded: Vec<String> = self.files.iter().map(|f| f.path.clone()).collect();
        let active = self.active.map(|a| self.files[a].path.clone());
        self.data = Some(DataWin::scan(&self.assets.roots(), &self.st.order, &self.st.enc, &loaded, active.as_deref()));
    }

    /// рисует окно в собственном viewport (как остальные диалоги); результат применяет вызывающий
    pub fn data_window(&mut self, ctx: &egui::Context) -> DataOut {
        let Some(mut dw) = self.data.take() else { return DataOut::Keep };
        let mut out = DataOut::Keep;
        let vid = egui::ViewportId::from_hash_of("mfrcs_datafiles");
        let mut builder = egui::ViewportBuilder::default().with_title(tl("Data Files")).with_inner_size([1020.0, 696.0]).with_min_inner_size([760.0, 440.0]).with_resizable(true);
        if let Some(i) = super::ui::app_icon() { builder = builder.with_icon(i); }
        let sep = self.st.sep_windows;
        if sep {
            // отдельные окна: Data Files - свое окно ОС, как формы (можно унести на другой монитор, не уходит под Object Window)
            let pid = egui::Id::new("data_pos");
            let pos: egui::Pos2 = match ctx.data(|d| d.get_temp(pid)) {
                Some(p) => p,
                None => { let p = ctx.input(|i| i.viewport().outer_rect).map_or(egui::pos2(40.0, 40.0), |o| egui::pos2((o.center().x - 510.0).max(o.min.x), (o.center().y - 348.0).max(o.min.y))); ctx.data_mut(|d| d.insert_temp(pid, p)); p }
            };
            builder = builder.with_position(pos);
        } else {
            // окно живёт внутри главного, как остальные формы: один порядок наложения с Object Window, Render Window и формами
            ctx.set_embed_viewports(true);
        }
        let mut dw_slot = Some(dw);
        ctx.show_viewport_immediate(vid, builder, |ctx, class| {
            let mut dw = dw_slot.take().unwrap();
            if sep && class != egui::ViewportClass::Embedded { super::ui::menu_note(ctx); }
            if ctx.input(|i| i.viewport().close_requested()) { out = DataOut::Cancel; }
            if class == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new(tl("Data Files")).id(egui::Id::new("emb_data_files")).default_pos([30.0, 40.0]).open(&mut open).default_size([1020.0, 736.0]).min_size([760.0, 440.0]).resizable(true).show(ctx, |ui| { self.data_ui(ui, &mut dw, &mut out); });
                if !open { out = DataOut::Cancel; }
            } else {
                egui::CentralPanel::default().show(ctx, |ui| { self.data_ui(ui, &mut dw, &mut out); });
            }
            dw_slot = Some(dw);
        });
        if !sep { ctx.set_embed_viewports(false); }
        dw = dw_slot.take().unwrap();
        if !matches!(out, DataOut::Keep) { ctx.data_mut(|d| d.remove::<egui::Pos2>(egui::Id::new("data_pos"))); }
        // задача MFRJSON закончилась (например, JSON -> плагин): новый файл сразу появляется в списке
        let busy = self.merge_busy.load(std::sync::atomic::Ordering::Relaxed);
        let was: bool = ctx.data(|d| d.get_temp(egui::Id::new("data_mj_busy"))).unwrap_or(false);
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("data_mj_busy"), busy));
        if was && !busy { dw = Self::data_rescan(dw, &self.st.enc, &self.assets.roots()); }
        match out {
            DataOut::Keep => { self.data = Some(dw); DataOut::Keep }
            DataOut::Cancel => DataOut::Cancel,
            DataOut::Load(..) => {
                // порядок запоминаем (пусто = по дате)
                self.st.order = if dw.is_default_order() { vec![] } else { dw.names() };
                self.st.save();
                std::mem::replace(&mut out, DataOut::Keep)
            }
        }
    }

    /// перечитать папку Data Files, сохранив порядок, галочки, выделение и активный файл
    fn data_rescan(old: DataWin, enc: &str, roots: &[std::path::PathBuf]) -> DataWin {
        let loaded: Vec<String> = old.e.iter().filter(|e| e.load).map(|e| e.path.clone()).collect();
        let active = old.e.iter().find(|e| e.active).map(|e| e.path.clone());
        let sel_names: Vec<String> = old.sel.iter().filter_map(|&i| old.e.get(i).map(|e| e.name.clone())).collect();
        let cur_name = old.cur.and_then(|c| old.e.get(c)).map(|e| e.name.clone());
        let mut nd = DataWin::scan(roots, &old.names(), enc, &loaded, active.as_deref());
        let find = |nd: &DataWin, n: &str| nd.e.iter().position(|e| e.name.eq_ignore_ascii_case(n));
        nd.sel = sel_names.iter().filter_map(|n| find(&nd, n)).collect();
        nd.cur = cur_name.as_deref().and_then(|n| find(&nd, n)).or(nd.cur);
        nd.anchor = nd.cur;
        nd.details = old.details; nd.filter = old.filter; nd.msg = old.msg;
        nd
    }

    fn save_metadata(&mut self, edit: &MetadataEdit) -> Result<(), String> {
        let path = std::path::Path::new(&edit.path);
        let baseline = std::fs::read(path).map_err(|e| e.to_string())?;
        let range = metadata_ranges(&baseline)?;
        if baseline[range.clone()] != edit.baseline { return Err(tl("The plugin changed on disk. Reopen it and try again.").into()); }
        let canonical = path.canonicalize().map_err(|e| e.to_string())?;
        let loaded = self.files.iter_mut().find(|f| std::path::Path::new(&f.path).canonicalize().is_ok_and(|p| p == canonical));
        if loaded.as_ref().is_some_and(|f| *f.bytes != baseline) {
            return Err(tl("The plugin changed on disk. Reopen it and try again.").into());
        }
        let mut fields = edit.baseline;
        if edit.author != edit.original_author { set_metadata_field(&mut fields[..32], &edit.author, edit.encoding)?; }
        if edit.summary != edit.original_summary {
            let summary = edit.summary.replace("\r\n", "\n").replace('\n', "\r\n");
            set_metadata_field(&mut fields[32..], &summary, edit.encoding)?;
        }
        if fields == edit.baseline { return Ok(()); }
        let date = path.metadata().and_then(|m| m.modified()).map_err(|e| e.to_string())?;
        if !mfrcs::fileio::has_contents(path, &baseline).map_err(|e| e.to_string())? {
            return Err(tl("The plugin changed on disk. Reopen it and try again.").into());
        }
        backup_plugin(path).map_err(|e| e.to_string())?;
        let mut revised = baseline;
        revised[range.clone()].copy_from_slice(&fields);
        mfrcs::fileio::atomic_write(path, &revised, Some(date)).map_err(|e| e.to_string())?;
        if let Some(f) = loaded { std::sync::Arc::make_mut(&mut f.bytes)[range].copy_from_slice(&fields); }
        Ok(())
    }

    fn data_ui(&mut self, ui: &mut Ui, dw: &mut DataWin, out: &mut DataOut) {
        const BASE: [f32; 2] = [1140.0, 778.0];
        let l = Lay::begin(ui, BASE, 28.0);
        let fnt = FontId::proportional(l.sz_font());
        let n = dw.e.len();
        let cur_e = dw.cur.and_then(|c| dw.e.get(c)).cloned();
        if dw.metadata.as_ref().is_some_and(|edit| !cur_e.as_ref().is_some_and(|entry| entry.path == edit.path)) {
            dw.metadata = None;
        }
        // ---- список файлов ----
        l.lab(ui, 8.0, 14.0, tl("TES Files"));
        l.at(ui, 120.0, 2.0, 388.0, 26.0, |ui, rw| { ui.add_sized([rw, 24.0], egui::TextEdit::singleline(&mut dw.filter).hint_text(tl("Filter by name"))); });
        let flt = dw.filter.trim().to_lowercase();
        let vis: Vec<usize> = (0..n).filter(|&i| flt.is_empty() || dw.e[i].name.to_lowercase().contains(&flt)).collect();
        let (lx, ly, lw, lh) = (8.0, 30.0, 500.0, 660.0);
        let head_h = 26.0;
        let list_rc = l.r(lx, ly, lw, lh);
        ui.painter().rect_filled(list_rc, 0.0, ui.visuals().extreme_bg_color);
        let hd = l.r(lx, ly, lw, head_h);
        ui.painter().rect_filled(hd, 0.0, ui.visuals().panel_fill);
        let sx = l.r(lx + 300.0, ly, 1.0, head_h).min.x;
        ui.painter().text(Pos2::new(l.r(lx + 28.0, 0.0, 1.0, 1.0).min.x, hd.center().y), Align2::LEFT_CENTER, tl("TES3 File"), fnt.clone(), ui.visuals().text_color());
        ui.painter().text(Pos2::new(sx + 8.0, hd.center().y), Align2::LEFT_CENTER, tl("Status"), fnt.clone(), ui.visuals().text_color());
        ui.painter().line_segment([Pos2::new(sx, hd.min.y + 2.0), Pos2::new(sx, hd.max.y - 2.0)], Stroke::new(1.0, Color32::from_gray(150)));
        ui.painter().rect_stroke(list_rc, 0.0, Stroke::new(1.0, Color32::from_gray(130)), egui::StrokeKind::Inside);
        let body = Rect::from_min_max(Pos2::new(list_rc.min.x, hd.max.y), list_rc.max);
        let row_h = l.r(0.0, 0.0, 1.0, 26.0).height();
        let mods = ui.input(|i| i.modifiers);
        let mut toggle: Option<usize> = None;
        let mut click: Option<usize> = None;
        let mut dbl: Option<usize> = None;
        let mut active_dbl = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            // без запаса на обрезку: последняя строка не выходит за рамку списка
            ui.visuals_mut().clip_rect_margin = 0.0;
            let mut sa = egui::ScrollArea::vertical().id_salt("data_list").auto_shrink([false, false]);
            // стрелки двигают выделение: прокручиваем, только если строка вышла за край списка
            if let Some(vi) = dw.kb_scroll.take() {
                let (top, bot) = (vi as f32 * row_h, (vi as f32 + 1.0) * row_h);
                if top < dw.scroll_y { sa = sa.vertical_scroll_offset(top); } else if bot > dw.scroll_y + body.height() { sa = sa.vertical_scroll_offset(bot - body.height()); }
            }
            let sout = sa.show_rows(ui, row_h, vis.len(), |ui, range| {
                for vi in range {
                    let i = vis[vi];
                    let e = &dw.e[i];
                    let (rc, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
                    let resp = resp.on_hover_text(&e.path);
                    if dw.sel.contains(&i) { ui.painter().rect_filled(rc, 0.0, ui.visuals().selection.bg_fill); }
                    let tc = if dw.sel.contains(&i) { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
                    let cb = Rect::from_center_size(Pos2::new(rc.min.x + row_h * 0.6, rc.center().y), Vec2::splat(row_h * 0.55));
                    check_box(ui, cb, e.load, e.active);
                    // длинное имя обрезается многоточием перед столбцом Status (целиком оно в подсказке)
                    let nx = rc.min.x + row_h * 1.1;
                    let mut job = egui::text::LayoutJob::single_section(e.name.clone(), egui::TextFormat::simple(fnt.clone(), tc));
                    job.wrap = egui::text::TextWrapping::truncate_at_width((sx - 8.0 - nx).max(10.0));
                    let gal = ui.fonts(|f| f.layout_job(job));
                    ui.painter().galley(Pos2::new(nx, rc.center().y - gal.size().y / 2.0), gal, tc);
                    let st = if e.active { tl("Active File") } else if e.esm { tl("Master File") } else { tl("Plugin File") };
                    ui.painter().text(Pos2::new(sx + 8.0, rc.center().y), Align2::LEFT_CENTER, st, fnt.clone(), tc);
                    if resp.clicked() {
                        let p = resp.interact_pointer_pos().unwrap_or(rc.center());
                        if cb.expand(row_h * 0.25).contains(p) { toggle = Some(i); } else { click = Some(i); }
                    }
                    if resp.double_clicked_by(egui::PointerButton::Primary) { dbl = Some(i); }
                    if resp.double_clicked_by(egui::PointerButton::Secondary) { active_dbl = Some(i); }
                }
            });
            dw.scroll_y = sout.state.offset.y;
        });
        if let Some(i) = toggle {
            // галочка у выделенной строки действует на все выделенные
            let on = !dw.e[i].load;
            let targets: Vec<usize> = if dw.sel.contains(&i) { dw.sel.iter().copied().collect() } else { vec![i] };
            dw.set_checked(&targets, on);
            if !dw.sel.contains(&i) { dw.sel = [i].into(); dw.anchor = Some(i); }
            dw.cur = Some(i);
        } else if let Some(i) = click {
            if mods.shift { let a = dw.anchor.unwrap_or(i); let (x, y) = (a.min(i), a.max(i)); if !mods.command { dw.sel.clear(); } for &k in &vis { if k >= x && k <= y { dw.sel.insert(k); } } }
            else if mods.command { if !dw.sel.remove(&i) { dw.sel.insert(i); } dw.anchor = Some(i); }
            else { dw.sel = [i].into(); dw.anchor = Some(i); }
            dw.cur = Some(i);
        }
        if let Some(i) = dbl { dw.set_checked(&[i], true); }
        if let Some(i) = active_dbl.filter(|&i| !dw.e[i].esm) {
            let on = !dw.e[i].active;
            for e in &mut dw.e { e.active = false; }
            if on { dw.set_checked(&[i], true); dw.e[i].active = true; }
            dw.sel = [i].into(); dw.cur = Some(i); dw.anchor = Some(i);
        }
        // клавиши: пробел — переключить выделенные, Ctrl+A — выделить все, Alt+вверх/вниз — переместить
        let (space, all, up, down) = ui.input(|i| (i.key_pressed(egui::Key::Space), i.modifiers.command && i.key_pressed(egui::Key::A), i.modifiers.alt && i.key_pressed(egui::Key::ArrowUp), i.modifiers.alt && i.key_pressed(egui::Key::ArrowDown)));
        // пробел и Ctrl+A в поле фильтра или описания — это ввод текста, а не команда списку
        let typing = ui.ctx().wants_keyboard_input();
        let (space, all) = (space && !typing, all && !typing);
        if space && !dw.sel.is_empty() { let first = *dw.sel.iter().next().unwrap(); let on = !dw.e[first].load; let t: Vec<usize> = dw.sel.iter().copied().collect(); dw.set_checked(&t, on); }
        // Ctrl+A и кнопка «Select all» работают как переключатель: если выделено всё, повторное нажатие снимает выделение
        if all { dw.toggle_all(); }
        // стрелки вверх и вниз (без Alt) переходят по видимым строкам, с Shift расширяют выделение
        let (kup, kdown, shift) = ui.input(|i| (!i.modifiers.alt && i.key_pressed(egui::Key::ArrowUp), !i.modifiers.alt && i.key_pressed(egui::Key::ArrowDown), i.modifiers.shift));
        if (kup || kdown) && !vis.is_empty() && !ui.ctx().wants_keyboard_input() {
            let pos = dw.cur.and_then(|c| vis.iter().position(|&v| v == c));
            let np = match (pos, kdown) { (None, true) => 0, (None, false) => vis.len() - 1, (Some(p), true) => (p + 1).min(vis.len() - 1), (Some(p), false) => p.saturating_sub(1) };
            let ni = vis[np];
            if shift { let a = dw.anchor.unwrap_or(ni); let (x, y) = (a.min(ni), a.max(ni)); dw.sel.clear(); for &k in &vis { if k >= x && k <= y { dw.sel.insert(k); } } }
            else { dw.sel = [ni].into(); dw.anchor = Some(ni); }
            dw.cur = Some(ni);
            dw.kb_scroll = Some(np);
        }
        if up { dw.move_sel(true); }
        if down { dw.move_sel(false); }

        // ---- правая часть: сведения о файле ----
        let rx = 528.0;
        l.lab(ui, rx, 14.0, tl("Created By"));
        l.at(ui, rx, 28.0, 360.0, 28.0, |ui, _| {
            let mut shown = cur_e.as_ref().map(|e| e.author.clone()).unwrap_or_default();
            let editable = dw.metadata.is_some();
            let value = dw.metadata.as_mut().map_or(&mut shown, |e| &mut e.author);
            ui.add(egui::TextEdit::singleline(value).interactive(editable).desired_width(f32::INFINITY));
        });
        l.lab(ui, rx, 74.0, tl("Summary"));
        l.atv(ui, rx, 88.0, 360.0, 153.0, |ui, _| {
            let mut shown = cur_e.as_ref().map(|e| e.summary.clone()).unwrap_or_default();
            let editable = dw.metadata.is_some();
            let value = dw.metadata.as_mut().map_or(&mut shown, |e| &mut e.summary);
            egui::ScrollArea::vertical().id_salt("data_summary").show(ui, |ui| { ui.add(egui::TextEdit::multiline(value).interactive(editable).desired_width(f32::INFINITY).desired_rows(7)); });
        });
        if dw.metadata.is_some() {
            if l.btn(ui, rx, 248., 175., 28., tl("Save metadata"), true) {
                let edit = dw.metadata.as_ref().unwrap();
                match self.save_metadata(edit) {
                    Ok(()) => {
                        let entry = dw.e.iter_mut().find(|entry| entry.path == edit.path).unwrap();
                        entry.author.clone_from(&edit.author);
                        entry.summary.clone_from(&edit.summary);
                        dw.metadata = None;
                        dw.msg = tl("Plugin metadata saved").into();
                    }
                    Err(err) => dw.msg = err,
                }
            }
            if l.btn(ui, rx + 185., 248., 175., 28., tl("Cancel"), true) { dw.metadata = None; }
        } else if l.btn(ui, rx, 248., 360., 28., tl("Edit author and description"), cur_e.is_some()) {
            if let Some(entry) = &cur_e {
                let hint = (self.st.enc != "auto").then_some(self.st.enc.as_str());
                match mfrcs::core::PluginFile::open(&entry.path, hint).and_then(|f| {
                    let baseline: [u8; 288] = f.bytes[metadata_ranges(&f.bytes)?].try_into().unwrap();
                    let decode = |bytes: &[u8]| f.enc.decode_without_bom_handling(bytes.split(|&b| b == 0).next().unwrap_or_default()).0.into_owned();
                    let author = decode(&baseline[..32]);
                    let summary = decode(&baseline[32..]).replace("\r\n", "\n");
                    Ok(MetadataEdit { path: entry.path.clone(), original_author: author.clone(), original_summary: summary.clone(), author, summary, baseline, encoding: f.enc })
                }) {
                    Ok(edit) => dw.metadata = Some(edit),
                    Err(err) => dw.msg = err,
                }
            }
        }
        l.lab(ui, rx, 296.0, tl("Created On:"));
        l.lab(ui, rx + 90.0, 296.0, &cur_e.as_ref().and_then(|e| e.created).map(fmt_date).unwrap_or_default());
        l.lab(ui, rx, 322.0, tl("Last Modified:"));
        l.lab(ui, rx + 90.0, 322.0, &cur_e.as_ref().map(|e| fmt_date(e.mtime)).unwrap_or_default());
        l.lab(ui, rx + 240.0, 296.0, tl("File Version:"));
        l.lab(ui, rx + 352.0, 296.0, &cur_e.as_ref().map(|e| format!("{:.2}", e.version)).unwrap_or_default());
        l.lab(ui, rx + 240.0, 322.0, tl("Current:"));
        l.lab(ui, rx + 352.0, 322.0, "1.30");
        // родительские мастера
        l.lab(ui, 908.0, 14.0, tl("Parent Masters"));
        let pm = l.r(908.0, 28.0, 224.0, 250.0);
        ui.painter().rect_filled(pm, 0.0, ui.visuals().extreme_bg_color);
        ui.painter().rect_stroke(pm, 0.0, Stroke::new(1.0, Color32::from_gray(130)), egui::StrokeKind::Inside);
        if let Some(e) = &cur_e {
            for (k, m) in e.masters.iter().enumerate() {
                let present = dw.e.iter().any(|x| x.name.eq_ignore_ascii_case(m));
                let col = if present { ui.visuals().text_color() } else { Color32::from_rgb(200, 40, 40) };
                ui.painter().with_clip_rect(pm).text(Pos2::new(pm.min.x + 6.0, pm.min.y + 4.0 + k as f32 * row_h), Align2::LEFT_TOP, m, fnt.clone(), col);
            }
        }
        // ---- порядок загрузки и массовые операции (наше дополнение) ----
        // MWSE_MAX_REF_INDEX выбранного файла (читается один раз на файл и запоминается)
        l.lab(ui, rx, 348.0, tl("Max object number:"));
        let refs = cur_e.as_ref().map(|e| {
            let key = egui::Id::new(("mjref", e.path.clone()));
            if let Some(t) = ui.data(|d| d.get_temp::<String>(key)) { t } else {
                let t = match mfrjson::max_ref_index(&e.path) { Some(n) => format!("MWSE_MAX_REF_INDEX = {n}"), None => tl("not stored in file").to_string() };
                ui.data_mut(|d| d.insert_temp(key, t.clone())); t
            }
        }).unwrap_or_default();
        l.lab(ui, rx + 172.0, 348.0, &refs);
        // ---- порядок загрузки ----
        let gy = 384.0;
        let bw = 190.0;
        let col = |k: f32| rx + 8.0 + k * (bw + 6.0);
        // правая колонка доходит до правого края группы (отступ 8 px, как слева), без пустого места
        let bw3 = rx + 604.0 - 8.0 - col(2.0);
        l.group(ui, rx, gy, 604.0, 100.0, tl("Load order"));
        if l.btn(ui, col(0.0), gy + 22.0, 2.0 * bw + 6.0, 30.0, tl("Move up (Alt+Up)"), !dw.sel.is_empty()) { dw.move_sel(true); }
        if l.btn(ui, col(0.0), gy + 60.0, 2.0 * bw + 6.0, 30.0, tl("Move down (Alt+Down)"), !dw.sel.is_empty()) { dw.move_sel(false); }
        if l.btn(ui, col(2.0), gy + 22.0, bw3, 30.0, tl("Order by date"), true) { dw.reset_order(); dw.msg.clear(); }
        if l.btn(ui, col(2.0), gy + 60.0, bw3, 30.0, tl("Master dates"), true) { dw.msg = set_master_dates(&super::ui::data_dir_pub()); dw.resort_masters(); }
        // ---- галочки (что загружать) и выделение строк ----
        let cy = 500.0;
        l.group(ui, rx, cy, 604.0, 138.0, tl("Checks and selection"));
        if l.btn(ui, col(0.0), cy + 22.0, bw, 30.0, tl("Enable All"), dw.e.iter().any(|e| !e.load)) { let t: Vec<usize> = (0..dw.e.len()).collect(); dw.set_checked(&t, true); dw.msg.clear(); }
        if l.btn(ui, col(1.0), cy + 22.0, bw, 30.0, tl("Uncheck all"), dw.e.iter().any(|e| e.load)) { for e in dw.e.iter_mut() { e.load = false; e.active = false; } dw.msg.clear(); }
        if l.btn(ui, col(0.0), cy + 60.0, bw, 30.0, tl("Check selected"), !dw.sel.is_empty()) { let t: Vec<usize> = dw.sel.iter().copied().collect(); dw.set_checked(&t, true); }
        if l.btn(ui, col(1.0), cy + 60.0, bw, 30.0, tl("Uncheck selected"), !dw.sel.is_empty()) { let t: Vec<usize> = dw.sel.iter().copied().collect(); dw.set_checked(&t, false); }
        if l.btn(ui, col(2.0), cy + 22.0, bw3, 68.0, tl("Select all (Ctrl+A)"), true) { dw.toggle_all(); }
        l.atv(ui, rx + 8.0, cy + 98.0, 588.0, 36.0, |ui, _| { ui.label(RichText::new(tl("MFRJSON, object numbers for the merged MTB and the ESM / ESP converter are in the File menu.")).weak()); });
        let on_cnt = dw.e.iter().filter(|e| e.load).count();
        // редактор применяет активный плагин поверх всех, даже стоящих ниже в порядке загрузки
        let wins = if super::i18n::is_ru() { "Активный плагин в редакторе перекрывает все остальные." } else { "In the editor the active plugin overrides all others." };
        let info = if dw.msg.is_empty() { format!("{}: {on_cnt} / {n}.  {}  {wins}", tl("Checked"), tl("Ctrl/Shift+click selects several rows, Space toggles them")) } else { dw.msg.clone() };
        l.atv(ui, 8.0, 700.0, 1120.0, 24.0, |ui, _| { ui.label(RichText::new(info).weak()); });
        // ---- нижние кнопки ----
        let by = 736.0;
        let can_act = dw.cur.is_some_and(|c| !dw.e[c].esm);
        let cur_esm = dw.cur.is_some_and(|c| dw.e[c].esm);
        if l.btn(ui, 8.0, by, 240.0, 34.0, tl("Set as Active File"), can_act) {
            if let Some(c) = dw.cur { for e in dw.e.iter_mut() { e.active = false; } dw.set_checked(&[c], true); dw.e[c].active = true; }
        }
        l.btn(ui, 258.0, by, 250.0, 34.0, tl("Merge to Masters"), false);
        if cur_esm { ui.interact(l.r(8.0, by, 240.0, 34.0), egui::Id::new("act_esm_tip"), Sense::hover()).on_hover_text(tl("A master file cannot be the active file. Convert it to ESP: File > ESP / ESM Converter.")); }
        if l.btn(ui, rx, by, 150.0, 34.0, tl("Details..."), dw.cur.is_some()) { dw.details = true; }
        if l.btn(ui, 842.0, by, 130.0, 34.0, tl("OK"), true) {
            match dw.result() { Ok((p, a)) => *out = DataOut::Load(p, a), Err(m) => {
                rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title(tl("Data Files")).set_description(&m).set_buttons(rfd::MessageButtons::Ok).show();
                dw.msg = m;
            } }
        }
        if l.btn(ui, 996.0, by, 132.0, 34.0, tl("Cancel"), true) { *out = DataOut::Cancel; }
        ui.allocate_rect(l.r(0.0, 0.0, BASE[0], BASE[1]), Sense::hover());
        l.finish("DataFiles");
        if dw.details {
            if let Some(e) = &cur_e {
                let mut open = true;
                egui::Window::new(tl("Details...")).open(&mut open).collapsible(false).default_width(420.0).show(ui.ctx(), |ui| {
                    ui.label(RichText::new(&e.name).strong());
                    ui.label(&e.path);
                    ui.label(format!("{}: {}   {}: {}   {}: {:.2}", tl("Size"), fmt_size(e.size), tl("Records"), e.records, tl("File Version:"), e.version));
                    ui.separator();
                    ui.label(tl("Parent Masters"));
                    for m in &e.masters {
                        match dw.e.iter().find(|x| x.name.eq_ignore_ascii_case(m)) {
                            Some(x) => { ui.label(format!("{m}  ({})", fmt_size(x.size))); }
                            None => { ui.colored_label(Color32::from_rgb(200, 40, 40), format!("{m}  — {}", tl("not found in Data Files"))); }
                        }
                    }
                    if e.masters.is_empty() { ui.label(RichText::new("—").weak()); }
                });
                if !open { dw.details = false; }
            } else { dw.details = false; }
        }
    }
}

impl App {
    /// запускает задачу mfrjson в отдельном потоке; ход работы показывает окно MFRJSON
    pub fn mj_run(&mut self, ctx: &egui::Context, title: &str, popup: bool, job: impl FnOnce() + Send + 'static) {
        if self.merge_busy.load(std::sync::atomic::Ordering::Relaxed) { return; }
        mfrjson::LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();
        mfrjson::PROGRESS.store(0, std::sync::atomic::Ordering::Relaxed);
        self.mj_title = title.to_string();
        if popup { self.mj_show = true; }
        let flag = self.merge_busy.clone();
        flag.store(true, std::sync::atomic::Ordering::Relaxed);
        let c = ctx.clone();
        let worker = std::thread::Builder::new().stack_size(256 << 20).spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            if let Err(err) = r {
                let reason = err.downcast_ref::<String>().map(String::as_str)
                    .or_else(|| err.downcast_ref::<&str>().copied()).unwrap_or("unknown error");
                mfrjson::log!("{}: {reason}", if super::i18n::is_ru() { "ОШИБКА" } else { "ERROR" });
            }
            flag.store(false, std::sync::atomic::Ordering::Relaxed);
            c.request_repaint();
        });
        if let Err(err) = worker {
            self.merge_busy.store(false, std::sync::atomic::Ordering::Relaxed);
            mfrjson::log!("{}: {err}", if super::i18n::is_ru() { "ОШИБКА запуска задачи" } else { "ERROR starting the job" });
        }
    }

    pub fn mj_fix_markers(&mut self, ctx: &egui::Context, path: &str, popup: bool) {
        let p = path.to_string();
        self.mj_run(ctx, (if super::i18n::is_ru() { "Маркеры CS" } else { "CS markers" }), popup, move || {
            match mfrjson::fix_markers(&p) { Ok(l) => mfrjson::log!("{l}"), Err(e) => mfrjson::log!("{}: {e}", if super::i18n::is_ru() { "ОШИБКА" } else { "ERROR" }) }
        });
    }
}

impl App {
    /// пересчёт номеров объектов Tribunal/Bloodmoon в плагинах; ход и итог — в окне MFRJSON
    pub fn mj_refmap(&mut self, ctx: &egui::Context, to_merged: bool, files: Vec<String>, popup: bool) {
        let ru = super::i18n::is_ru();
        let dd = super::ui::data_dir_pub();
        let sz = |n: &str| std::fs::metadata(dd.join(n)).map(|m| m.len()).unwrap_or(0);
        let (mw, tb) = (sz("Morrowind.esm"), [sz("Tribunal.esm"), sz("Bloodmoon.esm")]);
        let title = if to_merged { if ru { "Номера: слитый МТБ+MFR" } else { "Numbers: merged MTB+MFR" } } else { if ru { "Номера: оригинальные МТБ" } else { "Numbers: original MTB" } };
        self.mj_run(ctx, title, popup, move || {
            let dir = if to_merged { super::refmap::Dir::ToMerged } else { super::refmap::Dir::ToOriginal };
            let (mut ch, mut lands) = (0, 0);
            for f in &files {
                match super::refmap::convert_file(std::path::Path::new(f), dir, mw, tb) {
                    Ok(Some(r)) => {
                        ch += 1;
                        if ru { mfrjson::log!("{f}: переписано номеров {}, удалено объектов {}, ссылок на другие мастера не тронуто {}", r.remapped, r.removed, r.untouched_other); }
                        else { mfrjson::log!("{f}: renumbered {}, removed {}, references to other masters untouched {}", r.remapped, r.removed, r.untouched_other); }
                        lands += r.land;
                    }
                    Ok(None) => { if ru { mfrjson::log!("{f}: менять нечего"); } else { mfrjson::log!("{f}: nothing to change"); } }
                    Err(e) => mfrjson::log!("{}: {f}: {e}", if ru { "ОШИБКА" } else { "ERROR" }),
                }
            }
            if ru { mfrjson::log!("Готово. Изменено файлов: {ch} из {}. Копии: <имя>.bak, дата файла сохранена.", files.len()); if lands > 0 { mfrjson::log!("Внимание: в плагинах есть записи LAND ({lands}); индексы текстур ландшафта не пересчитываются."); } }
            else { mfrjson::log!("Done. Files changed: {ch} of {}. Backups: <name>.bak, file date kept.", files.len()); if lands > 0 { mfrjson::log!("Note: plugins contain LAND records ({lands}); landscape texture indices are not converted."); } }
        });
    }
}

#[cfg(test)]
#[test]
fn changing_author_and_description_only_changes_hedr_text() {
    use std::{fs, time::{SystemTime, UNIX_EPOCH}};
    use mfrcs::core::PluginFile;

    let name = format!("mfrcs-metadata-{}-{}.esm", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos());
    let path = std::env::temp_dir().join(name);
    let mut bytes = b"TES3".to_vec();
    bytes.extend(308u32.to_le_bytes());
    bytes.extend([0; 8]);
    bytes.extend(b"HEDR");
    bytes.extend(300u32.to_le_bytes());
    bytes.extend(1.3f32.to_le_bytes());
    bytes.extend([0; 296]);
    let filename = path.to_string_lossy().into_owned();
    let mut plugin = PluginFile::from_bytes(&filename, bytes, Some("windows-1251")).unwrap();
    plugin.insert_new(0, serde_json::json!({
        "type": "Activator", "id": "test", "name": "Верстак", "flags": "", "mesh": "", "script":""
    })).unwrap();
    let bytes = plugin.to_bytes();
    fs::write(&path, &bytes).unwrap();
    let date = path.metadata().unwrap().modified().unwrap();

    let ctx = eframe::CreationContext::_new_kittest(egui::Context::default());
    let mut app = App::new(&ctx, vec![]);
    app.files = vec![PluginFile::from_bytes(&filename, bytes.clone(), None).unwrap()];
    app.active = Some(0);
    let range = metadata_ranges(&bytes).unwrap();
    app.save_metadata(&MetadataEdit {
        path: filename, author: "Автор".into(), summary: "Один\nДва".into(),
        original_author: String::new(), original_summary: String::new(),
        baseline: bytes[range.clone()].try_into().unwrap(), encoding: encoding_rs::WINDOWS_1251,
    }).unwrap();

    let changed = fs::read(&path).unwrap();
    assert_ne!(changed[range.clone()], bytes[range.clone()]);
    assert_eq!(changed[..range.start], bytes[..range.start]);
    assert_eq!(changed[range.end..], bytes[range.end..]);
    assert_eq!(path.metadata().unwrap().modified().unwrap(), date);
    assert_eq!(*app.files[0].bytes, changed);
    let (_, author, summary, _, _) = read_header(&path, encoding_rs::WINDOWS_1251);
    assert_eq!(author, "Автор");
    assert_eq!(summary, "Один\nДва");
    fs::remove_file(path).unwrap();
}

#[cfg(test)]
#[test]
fn ok_without_checked_files_asks_to_select_one() {
    let entry = |load| DataEntry { name: "a.esm".into(), path: "a.esm".into(), size: 0, masters: vec![], esm: true, load, active: false, mtime: std::time::UNIX_EPOCH, created: None,
        author: String::new(), summary: String::new(), version: 1.3, records: 0 };
    let win = |load| DataWin { e: vec![entry(load)], sel: BTreeSet::new(), anchor: None, cur: None, msg: String::new(), details: false, filter: String::new(), scroll_y: 0., kb_scroll: None, metadata: None };
    assert!(win(false).result().is_err());
    assert_eq!(win(true).result(), Ok((vec!["a.esm".into()], None)));

    let ctx = eframe::CreationContext::_new_kittest(egui::Context::default());
    let mut app = App::new(&ctx, vec![]);
    app.load_files(vec![], None);
    assert!(app.files.is_empty());
}

#[cfg(test)]
#[test]
fn master_dates_follow_the_fixed_order_and_skip_absent_optional_masters() {
    let dir = std::env::temp_dir().join(format!("mfrcs-master-dates-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["Morrowind.esm", "Bloodmoon.esm", "MFR.esm", "TR_Mainland.esm", "Tamriel_Data.esm", "Cyr_Main.esm", "Other.esm"] { std::fs::write(dir.join(name), b"x").unwrap(); }
    let date = |name: &str| std::fs::metadata(dir.join(name)).unwrap().modified().unwrap();
    let other = date("Other.esm");
    let text = set_master_dates(&dir);
    for (name, d) in MASTER_DATES.iter().filter(|(name, _)| dir.join(name).exists()) { assert_eq!(Some(date(name)), local_to_system(d[0], d[1], d[2], d[3], d[4], d[5]), "{name}"); }
    let order: Vec<_> = MASTER_DATES.iter().map(|(name, _)| dir.join(name)).filter(|p| p.exists()).map(|p| std::fs::metadata(p).unwrap().modified().unwrap()).collect();
    assert_eq!(order.len(), 6);
    assert!(order.is_sorted() && other == date("Other.esm"));
    assert!(text.contains("Tribunal") && !text.contains("Sky_Main"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
