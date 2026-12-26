//! «Сохранить в ZIP с ресурсами»: плагин и файлы, на которые ссылаются его записи, в одном архиве.
//! Файлы самой игры не берутся, исходный плагин и папки данных не меняются.
use super::{assets::{Assets, DataPaths}, rescleanup::{self, tr}, reslayout, ui::App};
use eframe::egui::{self, Ui};
use mfrcs::core::{PluginFile, State};
use std::{collections::{BTreeMap, BTreeSet, HashSet}, fs, io::Write, path::PathBuf, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc}};

const DIRS: [&str; 7] = ["Meshes", "Textures", "Icons", "BookArt", "Sound", "Music", "Video"];
const MESHES: usize = 0;
const TEXTURES: usize = 1;
const ICONS: usize = 2;
const BOOKART: usize = 3;
const SOUND: usize = 4;
const MUSIC: usize = 5;
const VIDEO: usize = 6;

/// путь внутри папки данных; None — пустой или ведёт за её пределы
fn clean(path: &str) -> Option<String> {
    let path = path.trim_matches(['\0', ' ', '"', '\t']).replace('/', "\\");
    let parts: Vec<&str> = path.split('\\').filter(|p| !p.is_empty() && *p != ".").collect();
    if parts.is_empty() || parts.contains(&"..") || path.contains(':') { return None; }
    Some(parts.join("\\"))
}

/// путь относительно своей папки: в записях встречаются и «Icons\a\b.dds», и «a\b.dds»
fn within(dir: &str, path: &str) -> Option<String> {
    let path = clean(path)?;
    Some(match path.split_once('\\') { Some((first, rest)) if first.eq_ignore_ascii_case(dir) => rest.to_owned(), _ => path })
}

fn candidates(dir: usize, rel: &str) -> Vec<String> {
    let stem = |s: &str| s.rsplit_once('.').filter(|(stem, ext)| !stem.is_empty() && !ext.contains('\\')).map(|(stem, _)| stem.to_owned());
    let mut out = vec![];
    let with = |s: &str, exts: &[&str], out: &mut Vec<String>| if let Some(stem) = stem(s) { out.extend(exts.iter().map(|e| format!("{stem}.{e}"))); };
    match dir {
        // порядок игры: сначала DDS, потом путь как записан, потом другие форматы
        TEXTURES | ICONS | BOOKART => {
            with(rel, &["dds"], &mut out);
            out.push(rel.to_owned());
            with(rel, &["tga", "bmp"], &mut out);
            if dir == TEXTURES { if let Some((_, file)) = rel.rsplit_once('\\') {
                with(file, &["dds"], &mut out);
                out.push(file.to_owned());
                with(file, &["tga"], &mut out);
            } }
        }
        SOUND => { out.push(rel.to_owned()); with(rel, &["mp3", "wav"], &mut out); }
        _ => out.push(rel.to_owned()),
    }
    let mut seen = HashSet::new();
    out.retain(|p| seen.insert(p.to_lowercase()));
    out
}

/// звуки, музыка и ролики, названные прямо в тексте скрипта
fn script_files(text: &str) -> Vec<(usize, String)> {
    let mut out = vec![];
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("");
        let lower = line.to_lowercase();
        for (i, part) in line.split('"').enumerate() {
            let words: Vec<&str> = if i % 2 == 1 { vec![part] } else { part.split([' ', '\t', ',']).collect() };
            for word in words {
                let Some(path) = clean(word) else { continue };
                let ext = path.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
                match ext.as_str() {
                    "bik" => out.push((VIDEO, path)),
                    "wav" | "mp3" => out.push((if lower.contains("streammusic") { MUSIC } else { SOUND }, path)),
                    _ => {}
                }
            }
        }
    }
    out
}

struct Catalog(HashSet<&'static str>);
impl Catalog {
    fn new() -> Self { Self(reslayout::vanilla_paths().lines().chain(rescleanup::extra_vanilla_paths().lines()).collect()) }
    fn has(&self, dir: usize, rel: &str) -> bool {
        let rel = rel.to_lowercase();
        match dir {
            MUSIC => rel.starts_with(r"explore\mx_explore_") || rel.starts_with(r"battle\mw battle") || matches!(rel.as_str(), r"special\morrowind title.mp3" | r"special\mw_triumph.mp3" | r"special\mw_death.mp3"),
            VIDEO => ["mw_", "bm_", "bethesda logo"].iter().any(|p| rel.starts_with(p)),
            _ => self.0.contains(format!("{}\\{rel}", DIRS[dir].to_lowercase()).as_str()),
        }
    }
}

struct Item { dir: usize, rel: String, size: u64 }
#[derive(Default)]
struct Set { items: Vec<Item>, missing: BTreeSet<String>, vanilla: BTreeSet<String>, issues: BTreeSet<String> }

/// что плагин называет сам: (папка, путь, запись)
fn named(file: &PluginFile) -> Vec<(usize, String, String)> {
    let mut out = vec![];
    for (i, rec) in file.recs.iter().enumerate() {
        if rec.deleted() || rec.state == State::Deleted || matches!(&rec.tag, b"TES3" | b"CELL" | b"LAND" | b"PGRD") { continue; }
        let owner = format!("{} {}", String::from_utf8_lossy(&rec.tag), rec.id);
        for (tag, data) in super::render::subs(file.raw(i)) {
            let dir = match (&rec.tag, &tag) {
                (b"SCPT", b"SCTX") | (b"INFO", b"BNAM") => {
                    out.extend(script_files(&super::render::text(file.enc, data)).into_iter().map(|(dir, path)| (dir, path, owner.clone())));
                    continue;
                }
                (b"BOOK", b"TEXT") => {
                    out.extend(rescleanup::book_images(&super::render::text(file.enc, data)).into_iter().map(|path| (BOOKART, path, owner.clone())));
                    continue;
                }
                (b"REGN" | b"LIGH", b"BNAM" | b"TEXT") => continue,
                _ => match rescleanup::record_asset_kind(&rec.tag, &tag) { Some(0) => MESHES, Some(1) => ICONS, Some(2) => TEXTURES, Some(4) => SOUND, _ => continue },
            };
            let path = super::render::text(file.enc, data);
            if let Some(rel) = within(DIRS[dir], &path) { out.push((dir, rel, owner.clone())); }
        }
    }
    out
}

/// Прерывание: окно закрыли или нажали «Остановить».
struct Stop;

struct Collector<'a> { assets: &'a mut Assets, vanilla: Catalog, seen: HashSet<(usize, String)>, taken: HashSet<(usize, String)>, folders: BTreeMap<String, String>, set: Set }
impl Collector<'_> {
    fn add(&mut self, dir: usize, rel: &str, owner: &str) -> Option<String> {
        if !self.seen.insert((dir, rel.to_lowercase())) { return None; }
        let list = candidates(dir, rel);
        let Some(found) = list.iter().find(|c| self.assets.exists(DIRS[dir], c)).cloned() else {
            // картинка книги бывает и в Textures
            if dir == BOOKART && candidates(TEXTURES, rel).iter().any(|c| self.assets.exists(DIRS[TEXTURES], c)) { return self.add(TEXTURES, rel, owner); }
            if list.iter().any(|c| self.vanilla.has(dir, c)) { self.set.vanilla.insert(format!("{}\\{rel}", DIRS[dir])); }
            else { self.set.missing.insert(format!("{}\\{rel}  —  {owner}", DIRS[dir])); }
            return None;
        };
        self.take(dir, &found).then_some(found)
    }
    /// кладёт в набор найденный файл; false — это файл самой игры или он уже взят
    fn take(&mut self, dir: usize, rel: &str) -> bool {
        if self.vanilla.has(dir, rel) { self.set.vanilla.insert(format!("{}\\{rel}", DIRS[dir])); return false; }
        if !self.taken.insert((dir, rel.to_lowercase())) { return false; }
        let size = self.assets.loose(DIRS[dir], rel).and_then(|p| fs::metadata(p).ok()).map_or(65_536, |m| m.len());
        // одна папка в архиве пишется одинаково, даже если в записях она то «MFR\x», то «mfr\X»
        let mut key = DIRS[dir].to_lowercase();
        let parts: Vec<&str> = rel.split('\\').collect();
        let mut out = String::new();
        for folder in &parts[..parts.len() - 1] {
            key = format!("{key}\\{}", folder.to_lowercase());
            out += self.folders.entry(key.clone()).or_insert_with(|| (*folder).to_owned());
            out.push('\\');
        }
        out += parts[parts.len() - 1];
        self.set.items.push(Item { dir, rel: out, size });
        true
    }
}

fn collect(file: &PluginFile, assets: &mut Assets, mut progress: impl FnMut(f32) -> Result<(), Stop>) -> Result<Set, Stop> {
    let mut c = Collector { assets, vanilla: Catalog::new(), seen: HashSet::new(), taken: HashSet::new(), folders: BTreeMap::new(), set: Set::default() };
    let names = named(file);
    let total = names.len().max(1);
    for (i, (dir, path, owner)) in names.iter().enumerate() {
        if i % 16 == 0 { progress(i as f32 / total as f32)?; }
        let Some(rel) = within(DIRS[*dir], path) else { continue };
        let Some(found) = c.add(*dir, &rel, owner) else { continue };
        if *dir == TEXTURES { companions(&mut c, &found); }
        if *dir != MESHES { continue; }
        // анимация (kf) и x-версия лежат рядом с моделью
        let mut models = vec![found.clone()];
        for near in reslayout::family(&found).into_iter().skip(1) {
            if c.assets.exists(DIRS[MESHES], &near) && c.take(MESHES, &near) { models.push(near); }
        }
        for model in models.into_iter().filter(|m| m.to_lowercase().ends_with(".nif")) {
            let Some(bytes) = c.assets.read(DIRS[MESHES], &model) else { continue };
            let fields = match reslayout::nif_fields(&bytes) { Ok(f) => f, Err(e) => { c.set.issues.insert(format!("Meshes\\{model}: {e}")); continue; } };
            for (_, _, texture) in fields {
                let lower = texture.to_lowercase().replace('/', "\\");
                let (dir, rel) = if let Some(at) = lower.find("bookart\\") { (BOOKART, texture.get(at + 8..).and_then(clean)) }
                    else { (TEXTURES, reslayout::texture_rel(&texture).ok()) };
                let Some(rel) = rel else { c.set.issues.insert(format!("Meshes\\{model}: {texture}")); continue };
                if let Some(found) = c.add(dir, &rel, &format!("Meshes\\{model}")) { if dir == TEXTURES { companions(&mut c, &found); } }
            }
        }
    }
    progress(1.0)?;
    let mut set = c.set;
    set.items.sort_by_cached_key(|i| (i.dir, i.rel.to_lowercase()));
    Ok(set)
}

/// карты нормалей и блеска OpenMW: их находят по имени, в моделях они не названы
fn companions(c: &mut Collector, rel: &str) {
    let Some((stem, ext)) = rel.rsplit_once('.') else { return };
    for tail in ["_n", "_nh", "_spec", "_diffusespec"] {
        let near = format!("{stem}{tail}.{ext}");
        if c.assets.exists(DIRS[TEXTURES], &near) { c.take(TEXTURES, &near); }
    }
}

/// ZIP без сторонних библиотек: имена в UTF-8, сжатие deflate
struct Zip<W: Write> { out: W, at: u64, central: Vec<u8>, count: usize, stamp: (u16, u16) }
impl<W: Write> Zip<W> {
    fn new(out: W, stamp: (u16, u16)) -> Self { Self { out, at: 0, central: vec![], count: 0, stamp } }
    fn add(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        let limit = || tr("Архив получается больше 4 ГБ или в нём больше 65 тысяч файлов: в обычный ZIP столько не помещается.", "The archive exceeds 4 GB or 65 thousand files, which a regular ZIP cannot hold.").to_string();
        let name = name.replace('\\', "/");
        let mut crc = flate2::Crc::new();
        crc.update(data);
        let mut enc = flate2::write::DeflateEncoder::new(Vec::with_capacity(data.len() / 2 + 64), flate2::Compression::new(6));
        enc.write_all(data).map_err(|e| e.to_string())?;
        let packed = enc.finish().map_err(|e| e.to_string())?;
        let (method, body): (u16, &[u8]) = if packed.len() < data.len() { (8, &packed) } else { (0, data) };
        let end = self.at + 30 + name.len() as u64 + body.len() as u64;
        // запас на оглавление: 46 байт и имя на файл
        if end + self.central.len() as u64 + 46 + name.len() as u64 + 22 > u32::MAX as u64 || data.len() as u64 > u32::MAX as u64 || self.count >= 65_534 { return Err(limit()); }
        let mut common = vec![];
        for v in [20u16, 0x800, method, self.stamp.0, self.stamp.1] { common.extend(v.to_le_bytes()); }
        for v in [crc.sum(), body.len() as u32, data.len() as u32] { common.extend(v.to_le_bytes()); }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());
        let mut put = |b: &[u8]| self.out.write_all(b).map_err(|e| e.to_string());
        put(b"PK\x03\x04")?; put(&common)?; put(name.as_bytes())?; put(body)?;
        self.central.extend(b"PK\x01\x02");
        self.central.extend(20u16.to_le_bytes());
        self.central.extend(&common);
        self.central.extend([0u8; 10]); // комментарий, диск, признаки
        self.central.extend((self.at as u32).to_le_bytes());
        self.central.extend(name.as_bytes());
        self.at = end;
        self.count += 1;
        Ok(())
    }
    fn finish(mut self) -> Result<W, String> {
        let mut tail = b"PK\x05\x06\0\0\0\0".to_vec();
        for _ in 0..2 { tail.extend((self.count as u16).to_le_bytes()); }
        tail.extend((self.central.len() as u32).to_le_bytes());
        tail.extend((self.at as u32).to_le_bytes());
        tail.extend(0u16.to_le_bytes());
        self.out.write_all(&self.central).and_then(|()| self.out.write_all(&tail)).and_then(|()| self.out.flush()).map_err(|e| e.to_string())?;
        Ok(self.out)
    }
}

struct Report { files: [usize; 7], sizes: [u64; 7], plugin: u64, zip: u64, missing: Vec<String>, vanilla: Vec<String>, issues: Vec<String>, masters: Vec<String> }
struct Job { name: String, enc: &'static str, bytes: Vec<u8>, target: PathBuf, game: PathBuf, paths: DataPaths, masters: Vec<String> }
enum Event { Progress(usize, f32), Done(Result<Box<Report>, Option<String>>) }

/// доля сбора списка в общей полосе; остальное — упаковка по объёму файлов
const SCAN_PART: f32 = 0.15;

fn build(job: Job, mut progress: impl FnMut(usize, f32) -> Result<(), Stop>) -> Result<Report, Option<String>> {
    let file = PluginFile::from_bytes(&job.name, job.bytes.clone(), Some(job.enc)).map_err(Some)?;
    let mut assets = Assets::with_paths(job.game.clone(), job.paths.clone());
    let mut set = collect(&file, &mut assets, |p| progress(0, p * SCAN_PART)).map_err(|_| None)?;
    drop(file);
    // пишется во временный файл рядом: прежний архив с тем же именем остаётся цел, пока новый не готов
    let mut part = job.target.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let fail = |e: String| Some(format!("{}: {e}", job.target.display()));
    let mut report = Report { files: [0; 7], sizes: [0; 7], plugin: job.bytes.len() as u64, zip: 0, missing: vec![], vanilla: vec![], issues: vec![], masters: job.masters.clone() };
    let result = (|| {
        let mut zip = Zip::new(std::io::BufWriter::new(fs::File::create(&part).map_err(|e| fail(e.to_string()))?), super::datawin::dos_now());
        let total = (set.items.iter().map(|i| i.size + 4096).sum::<u64>() + job.bytes.len() as u64).max(1);
        progress(1, SCAN_PART).map_err(|_| None)?;
        zip.add(&job.name, &job.bytes).map_err(fail)?;
        let mut done = job.bytes.len() as u64;
        for item in &set.items {
            progress(1, SCAN_PART + (1.0 - SCAN_PART) * (done as f64 / total as f64) as f32).map_err(|_| None)?;
            done += item.size + 4096;
            let Some(data) = assets.read(DIRS[item.dir], &item.rel) else { set.issues.insert(format!("{}\\{}: {}", DIRS[item.dir], item.rel, tr("не читается", "cannot be read"))); continue };
            zip.add(&format!("{}\\{}", DIRS[item.dir], item.rel), &data).map_err(fail)?;
            report.files[item.dir] += 1;
            report.sizes[item.dir] += data.len() as u64;
        }
        report.zip = zip.at + zip.central.len() as u64 + 22;
        let out = zip.finish().map_err(fail)?.into_inner().map_err(|e| fail(e.to_string()))?;
        out.sync_all().map_err(|e| fail(e.to_string()))?;
        drop(out);
        progress(1, 1.0).map_err(|_| None)?;
        fs::rename(&part, &job.target).map_err(|e| fail(e.to_string()))
    })();
    if let Err(e) = result { let _ = fs::remove_file(&part); return Err(e); }
    report.missing = set.missing.into_iter().collect();
    report.vanilla = set.vanilla.into_iter().collect();
    report.issues = set.issues.into_iter().collect();
    Ok(report)
}

fn size_text(bytes: u64) -> String {
    let (n, unit) = if bytes >= 1 << 30 { (bytes as f64 / f64::from(1 << 30), tr("ГБ", "GB")) } else if bytes >= 1 << 20 { (bytes as f64 / f64::from(1 << 20), tr("МБ", "MB")) } else { (bytes as f64 / 1024., tr("КБ", "KB")) };
    let text = format!("{n:.1} {unit}");
    if super::i18n::is_ru() { text.replace('.', ",") } else { text }
}

pub struct PackWin {
    name: String, target: PathBuf, rx: Option<mpsc::Receiver<Event>>, stop: Arc<AtomicBool>, stage: usize, progress: f32,
    result: Option<Result<Arc<Report>, Option<String>>>, tab: usize,
}
impl Drop for PackWin { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); } }
impl PackWin {
    pub(super) fn busy(&self) -> bool { self.rx.is_some() }
    fn start(job: Job) -> Self {
        let (name, target) = (job.name.clone(), job.target.clone());
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let halted = stop.clone();
        std::thread::spawn(move || {
            let mut last = (9, -1.0f32);
            let done = build(job, |stage, p| {
                if halted.load(Ordering::Relaxed) { return Err(Stop); }
                if stage == last.0 && p < last.1 + 0.002 && p < 1.0 { return Ok(()); }
                last = (stage, p);
                tx.send(Event::Progress(stage, p)).map_err(|_| Stop)
            });
            let _ = tx.send(Event::Done(done.map(Box::new)));
        });
        Self { name, target, rx: Some(rx), stop, stage: 0, progress: 0., result: None, tab: 0 }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        while let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Event::Progress(stage, p)) => { self.stage = stage; self.progress = p; }
                Ok(Event::Done(r)) => { self.rx = None; self.result = Some(r.map(|r| Arc::new(*r))); }
                Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(std::time::Duration::from_millis(60)); return; }
                Err(_) => { self.rx = None; self.result = Some(Err(Some(tr("Сборка прервана.", "Packing was interrupted.").into()))); }
            }
        }
    }
}

impl App {
    /// меню «Файл»: спросить место и собрать архив из текущего состояния активного плагина
    pub(super) fn save_zip(&mut self) {
        // идущая сборка одна; окно с итогом прошлой уступает место новой
        if let Some(d) = self.dlgs.iter_mut().chain(&mut self.pending).find(|d| d.open && matches!(d.kind, super::ui::Kind::PackZip(_))) {
            if matches!(&d.kind, super::ui::Kind::PackZip(w) if w.busy()) { let uid = d.uid; self.raise_req.push(uid); return; }
            d.open = false;
        }
        let Some(a) = self.settle_edits() else { return };
        let path = PathBuf::from(&self.files[a].path);
        let stem = path.file_stem().map_or_else(|| "Plugin".into(), |s| s.to_string_lossy().into_owned());
        let Some(mut target) = rfd::FileDialog::new().set_title(tr("Сохранить в ZIP с ресурсами", "Save as ZIP with Resources"))
            .set_file_name(format!("{stem}.zip")).add_filter("ZIP", &["zip"]).save_file() else { return };
        if !target.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) { let mut t = target.into_os_string(); t.push(".zip"); target = t.into(); }
        self.sync_max_ref();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let file = &self.files[a];
        let job = Job { name, enc: file.enc.name(), bytes: file.to_bytes(), target, game: self.assets.game.clone(), paths: self.assets.paths.clone(), masters: masters(file) };
        self.open_tool(super::ui::Kind::PackZip(Box::new(PackWin::start(job))), "Save as ZIP with Resources…", [760., 620.]);
    }

    pub(super) fn pack_dialog(&mut self, ui: &mut Ui, w: &mut PackWin) -> bool {
        w.poll(ui.ctx());
        ui.spacing_mut().item_spacing = egui::vec2(10., 8.);
        ui.spacing_mut().button_padding = egui::vec2(12., 5.);
        let mut close = false;
        egui::Frame::new().inner_margin(14).show(ui, |ui| {
            ui.heading(tr("Плагин с ресурсами в ZIP", "Plugin and Resources in a ZIP"));
            ui.weak(tr("В архив входят плагин и файлы, на которые ссылаются его записи. Файлы самой игры не добавляются.", "The archive holds the plugin and the files its records refer to. Files of the game itself are not added."));
            ui.add_space(6.);
            egui::Grid::new("pack_head").num_columns(2).spacing([16., 6.]).show(ui, |ui| {
                ui.label(tr("Плагин:", "Plugin:")); ui.strong(&w.name); ui.end_row();
                let path = w.target.display().to_string();
                ui.label(tr("Архив:", "Archive:")); ui.add(egui::Label::new(&path).truncate()).on_hover_text(&path); ui.end_row();
            });
            ui.add_space(8.);
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.;
                ui.strong(match &w.result {
                    None if w.stage == 0 => tr("Поиск файлов плагина", "Finding the plugin's files"),
                    None => tr("Сборка архива", "Building the archive"),
                    Some(Ok(_)) => tr("Архив готов", "The archive is ready"),
                    Some(Err(None)) => tr("Сборка остановлена, архив не создан", "Packing stopped, no archive was created"),
                    Some(Err(Some(_))) => tr("Архив не создан", "No archive was created"),
                });
                ui.horizontal(|ui| {
                    let percent = 52.;
                    let width = (ui.available_width() - percent - ui.spacing().item_spacing.x).max(60.);
                    ui.add(egui::ProgressBar::new(w.progress).desired_width(width).desired_height(12.).corner_radius(3));
                    ui.allocate_ui_with_layout(egui::vec2(percent, ui.spacing().interact_size.y), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.strong(format!("{:.0} %", (w.progress * 100.).floor()));
                    });
                });
            });
            if let Some(Err(Some(e))) = &w.result { ui.add_space(4.); ui.colored_label(ui.visuals().error_fg_color, e); }
            if let Some(Ok(r)) = w.result.clone() {
                ui.add_space(8.);
                egui::Grid::new("pack_sum").num_columns(3).spacing([28., 5.]).show(ui, |ui| {
                    ui.weak(tr("Папка", "Folder")); ui.weak(tr("Файлов", "Files")); ui.weak(tr("Размер", "Size")); ui.end_row();
                    ui.label(&w.name); ui.label("1"); ui.label(size_text(r.plugin)); ui.end_row();
                    for i in (0..DIRS.len()).filter(|&i| r.files[i] > 0) {
                        ui.label(DIRS[i]); ui.label(r.files[i].to_string()); ui.label(size_text(r.sizes[i])); ui.end_row();
                    }
                    ui.strong(tr("Архив", "Archive")); ui.strong((r.files.iter().sum::<usize>() + 1).to_string()); ui.strong(size_text(r.zip)); ui.end_row();
                });
                if !r.masters.is_empty() { ui.add_space(4.); ui.add(egui::Label::new(format!("{} {}", tr("Плагину нужны мастер-файлы:", "The plugin needs these masters:"), r.masters.join(", "))).wrap()); }
                ui.add_space(8.);
                ui.horizontal_wrapped(|ui| {
                    for (i, (name, n)) in [(tr("Не найдены", "Not found"), r.missing.len()), (tr("Файлы игры, не добавлены", "Game files, not added"), r.vanilla.len()), (tr("Замечания", "Issues"), r.issues.len())].into_iter().enumerate() {
                        ui.selectable_value(&mut w.tab, i, format!("{name} ({n})"));
                    }
                });
                let height = (ui.available_height() - 66.).max(60.);
                super::widgets::report_panel(ui, |ui| {
                    let list = [&r.missing, &r.vanilla, &r.issues][w.tab.min(2)];
                    egui::ScrollArea::vertical().id_salt(("pack_list", w.tab)).max_height(height).min_scrolled_height(height).auto_shrink([false, false])
                        .show_rows(ui, ui.text_style_height(&egui::TextStyle::Body) + 4., list.len().max(1), |ui, range| for i in range {
                            let text = list.get(i).map_or(tr("Список пуст.", "Nothing to list."), String::as_str);
                            ui.add(egui::Label::new(text).truncate()).on_hover_text(text);
                        });
                });
            }
            ui.add_space(8.);
            ui.horizontal(|ui| {
                if w.busy() {
                    if ui.button(tr("Остановить", "Stop")).clicked() { w.stop.store(true, Ordering::Relaxed); }
                } else {
                    if matches!(w.result, Some(Ok(_))) && ui.button(tr("Показать в папке", "Show in Folder")).clicked() { super::dialogs::show_file(&w.target); }
                    close = ui.button(tr("Закрыть", "Close")).clicked();
                }
            });
        });
        close
    }
}

fn masters(file: &PluginFile) -> Vec<String> {
    if file.recs.is_empty() { return vec![]; }
    super::render::subs(file.raw(0)).into_iter().filter(|(t, _)| t == b"MAST").map(|(_, d)| super::render::text(file.enc, d)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// читает архив по оглавлению: имя и содержимое, со сверкой контрольной суммы
    fn unzip(z: &[u8]) -> BTreeMap<String, Vec<u8>> {
        let u16_at = |p: usize| u16::from_le_bytes(z[p..p + 2].try_into().unwrap()) as usize;
        let u32_at = |p: usize| u32::from_le_bytes(z[p..p + 4].try_into().unwrap()) as usize;
        let end = z.len() - 22;
        assert_eq!(&z[end..end + 4], b"PK\x05\x06");
        let (count, mut p) = (u16_at(end + 10), u32_at(end + 16));
        let mut out = BTreeMap::new();
        for _ in 0..count {
            assert_eq!(&z[p..p + 4], b"PK\x01\x02");
            let (method, crc, packed, size, name, at) = (u16_at(p + 10), u32_at(p + 16), u32_at(p + 20), u32_at(p + 24), u16_at(p + 28), u32_at(p + 42));
            let title = String::from_utf8(z[p + 46..p + 46 + name].to_vec()).unwrap();
            assert_eq!(&z[at + 30..at + 30 + name], title.as_bytes());
            let body = &z[at + 30 + name..at + 30 + name + packed];
            let mut data = vec![];
            if method == 8 { flate2::read::DeflateDecoder::new(body).read_to_end(&mut data).unwrap(); } else { data.extend(body); }
            let mut sum = flate2::Crc::new();
            sum.update(&data);
            assert_eq!((data.len(), sum.sum() as usize), (size, crc));
            assert!(out.insert(title, data).is_none());
            p += 46 + name;
        }
        assert_eq!(p, end);
        out
    }

    #[test]
    fn plugin_and_its_own_files_are_packed_and_game_files_are_not() {
        struct Temp(PathBuf);
        impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
        let temp = Temp(std::env::temp_dir().join(format!("mfrcs-packzip-{}", std::process::id())));
        let root = temp.0.join("Data Files");
        let put = |rel: &str, data: &[u8]| { let p = root.join(rel); fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, data).unwrap(); };
        let fixture = include_bytes!("../../tests/fixtures/xkwama_egg_bomb_from_git.nif").to_vec();
        let fields = reslayout::nif_fields(&fixture).unwrap();
        let mesh = reslayout::rewrite_nif(fixture, fields, |_| Ok(Some("Textures/Mod/Gold.tga".into()))).unwrap();
        put(r"Meshes\Mod\Hut.nif", &mesh);
        put(r"Meshes\Mod\xHut.kf", b"KF");
        put(r"Textures\Mod\Gold.dds", b"GOLD");
        put(r"Textures\Mod\Gold_n.dds", b"NORMAL");
        put(r"Textures\Mod\stranger.dds", b"not used");
        put(r"Icons\mod\sub\book.dds", b"ICON");
        put(r"BookArt\mod\page.tga", b"PAGE");
        put(r"Sound\mod\bell.wav", &[7; 5000]);
        put(r"Sound\mod\voice.mp3", b"VOICE");
        put(r"Video\intro_mod.bik", b"BIK");
        let vanilla = reslayout::vanilla_paths().lines().find_map(|l| l.strip_prefix("meshes\\").filter(|l| l.ends_with(".nif"))).unwrap();
        put(&format!(r"Meshes\{vanilla}"), b"game file");

        let chunk = |tag: &[u8], body: &[u8]| [tag, &(body.len() as u32).to_le_bytes(), body].concat();
        let rec = |tag: &[u8], flags: u32, subs: Vec<Vec<u8>>| { let body = subs.concat(); [tag, &(body.len() as u32).to_le_bytes(), &[0; 4], &flags.to_le_bytes(), &body].concat() };
        let object = |tag: &[u8], id: &str, field: &[u8], path: &str| rec(tag, 0, vec![chunk(b"NAME", format!("{id}\0").as_bytes()), chunk(field, format!("{path}\0").as_bytes())]);
        let mut hedr = 1.3f32.to_le_bytes().to_vec(); hedr.resize(300, 0);
        let mut schd = b"zz_script".to_vec(); schd.resize(52, 0);
        let bytes = [
            rec(b"TES3", 0, vec![chunk(b"HEDR", &hedr), chunk(b"MAST", b"Morrowind.esm\0"), chunk(b"DATA", &[0; 8])]),
            object(b"STAT", "zz_hut", b"MODL", r"mod\hut.nif"),
            object(b"STAT", "zz_hut2", b"MODL", r"MOD\HUT.NIF"),
            object(b"STAT", "zz_game", b"MODL", vanilla),
            object(b"STAT", "zz_lost", b"MODL", r"mod\lost.nif"),
            object(b"STAT", "zz_out", b"MODL", r"..\..\secret.nif"),
            rec(b"BOOK", 0, vec![chunk(b"NAME", b"zz_book\0"), chunk(b"ITEX", b"mod\\sub\\book.tga\0"), chunk(b"TEXT", b"<IMG SRC=\"mod\\page.tga\" WIDTH=\"10\">")]),
            object(b"SOUN", "zz_bell", b"FNAM", r"mod\bell.wav"),
            rec(b"SCPT", 0, vec![chunk(b"SCHD", &schd), chunk(b"SCTX", b"begin zz_script\r\nSay \"mod\\voice.wav\", \"text\"\r\n; Say \"mod\\commented.wav\"\r\nPlayBink \"intro_mod.bik\" 1\r\nend\r\n")]),
        ].concat();
        let target = temp.0.join("mod.zip");
        let job = |bytes: Vec<u8>| Job { name: "Мой мод.esp".into(), enc: "windows-1251", bytes, target: target.clone(), game: temp.0.clone(), paths: DataPaths::default(), masters: vec!["Morrowind.esm".into()] };
        let mut last = 0.;
        let report = build(job(bytes.clone()), |_, p| { assert!(p >= last && p <= 1.0); last = p; Ok(()) }).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(last, 1.0);
        let raw = fs::read(&target).unwrap();
        assert_eq!(raw.len() as u64, report.zip);
        let files = unzip(&raw);
        let names: Vec<String> = files.keys().map(|k| k.to_lowercase()).collect();
        assert_eq!(names, ["bookart/mod/page.tga", "icons/mod/sub/book.dds", "meshes/mod/hut.nif", "meshes/mod/xhut.kf", "sound/mod/bell.wav", "sound/mod/voice.mp3",
            "textures/mod/gold.dds", "textures/mod/gold_n.dds", "video/intro_mod.bik", "мой мод.esp"]);
        assert!(files["Мой мод.esp"] == bytes);
        assert_eq!(report.files, [2, 2, 1, 1, 2, 0, 1]);
        assert_eq!(report.missing.len(), 1, "{:?}", report.missing);
        assert!(report.missing[0].contains(r"mod\lost.nif") && report.missing[0].contains("zz_lost"));
        assert!(report.vanilla.iter().any(|v| v.ends_with(vanilla)), "{:?}", report.vanilla);
        assert!(report.issues.is_empty(), "{:?}", report.issues);

        // остановка не трогает прежний архив и не оставляет временного файла
        assert!(matches!(build(job(bytes), |stage, _| if stage == 1 { Err(Stop) } else { Ok(()) }), Err(None)));
        assert!(fs::read(&target).unwrap() == raw);
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 2);
    }
}
