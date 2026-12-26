use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
};
use eframe::egui::{self, Ui};
use mfrcs::core::PluginFile;

use super::{
    assets::{archive_paths, inspect_archive},
    rescleanup::{book_images, record_asset_kind, relative, reparse, tr, walk, AUDIO, DIRS, IMAGES, MODELS},
    reslayout::nif_fields,
    ui::{exe_dir, App},
};

const TEXTURE: usize = 2;
const MAX_NIF_BYTES: u64 = 256 << 20;

#[derive(Clone)]
enum Search {
    Missing,
    Where { kind: usize, path: String },
}

#[derive(Default)]
struct Report {
    results: BTreeSet<String>,
    issues: BTreeSet<String>,
}

enum Event {
    Progress(usize, f32),
    Done(Report),
}

type ModelKey = String;

#[derive(Default)]
struct SoundIndex {
    ids: HashSet<String>,
    references: HashMap<String, BTreeSet<String>>,
}

fn sound_id_source(tag: &[u8; 4], field: &[u8; 4], bytes: &[u8]) -> bool {
    match (tag, field) {
        (b"DOOR", b"SNAM" | b"ANAM") | (b"LIGH" | b"SNDG", b"SNAM") |
        (b"MGEF", b"CSND" | b"BSND" | b"HSND" | b"ASND") => true,
        (b"REGN", b"SNAM") => bytes.len() >= 32,
        _ => false,
    }
}

fn resource_path(kind: usize, input: &str) -> String {
    let normalized = input.trim_matches(['\0', '"', ' ']).replace('/', "\\").to_lowercase();
    let prefix = format!("{}\\", DIRS[kind].to_ascii_lowercase());
    if let Some(path) = normalized.strip_prefix(&prefix) { return path.to_owned(); }
    if let Some((_, path)) = normalized.split_once(&format!("\\{prefix}")) { return path.to_owned(); }
    normalized.trim_start_matches(".\\").to_owned()
}

fn texture_candidates(path: &str) -> impl Iterator<Item = String> + '_ {
    let file = path.rsplit('\\').next().unwrap_or(path);
    let extension = |s: &str, ext| {
        let (stem, suffix) = s.rsplit_once('.')?;
        (!stem.is_empty() && !stem.ends_with('\\') && !suffix.contains('\\')).then(|| format!("{stem}.{ext}"))
    };
    extension(path, "dds").into_iter()
        .chain(std::iter::once(path.to_owned()))
        .chain(extension(path, "tga"))
        .chain(extension(path, "bmp"))
        .chain(extension(file, "dds"))
        .chain(std::iter::once(file.to_owned()))
        .chain(extension(file, "tga"))
}

fn texture_of(name: &str) -> String {
    if name.to_lowercase().replace('/', "\\").contains("bookart\\") {
        format!("bookart\\{}", resource_path(3, name))
    } else { resource_path(TEXTURE, name) }
}

/// текстуры меша, которых не найдёт ни игра, ни TES CS
pub(super) fn missing_textures(bytes: &[u8], assets: &mut super::assets::Assets, seen: &mut HashMap<String, bool>) -> Vec<String> {
    let mut lost = Vec::new();
    for (_, _, name) in nif_fields(bytes).unwrap_or_default() {
        let tex = texture_of(&name);
        let found = *seen.entry(tex.clone()).or_insert_with(|| texture_candidates(&tex).any(|path| match path.strip_prefix("bookart\\") {
            Some(art) => assets.exists("BookArt", art),
            None => assets.exists("Textures", &path),
        }));
        if !found && !lost.contains(&name) { lost.push(name); }
    }
    lost
}

fn same_asset(kind: usize, wanted: &str, candidate: &str) -> bool {
    let found = resource_path(kind, candidate);
    if let Some(path) = wanted.strip_prefix(".\\") { return found == path; }
    (if wanted.contains('\\') { found.as_str() } else { found.rsplit('\\').next().unwrap_or("") }) == wanted
}

fn report_model(
    input: &mut dyn Read, path: &str, shown: &str, search: &Search,
    textures: &HashSet<String>, users: &mut HashSet<ModelKey>, report: &mut Report,
) {
    let mut bytes = Vec::new();
    let outcome = input.take(MAX_NIF_BYTES + 1).read_to_end(&mut bytes)
        .map_err(|e| e.to_string()).and_then(|len| {
            if len as u64 > MAX_NIF_BYTES { return Err("NIF exceeds 256 MiB scan limit".into()); }
            if bytes.is_empty() { return Ok(Vec::new()); }
            nif_fields(&bytes)
        });
    match outcome {
        Ok(fields) => {
            for (_, _, name) in fields {
                let tex = texture_of(&name);
                match search {
                    Search::Missing if !texture_candidates(&tex).any(|candidate| textures.contains(&candidate)) => {
                        report.results.insert(format!("{shown}  →  {name}"));
                    }
                    Search::Where { kind: TEXTURE, path: wanted } if same_asset(TEXTURE, wanted, &name)
                        || texture_candidates(&tex).find(|p| textures.contains(p))
                            .is_some_and(|resolved| same_asset(TEXTURE, wanted, &resolved)) => {
                        report.results.insert(format!("{shown}  →  {name}"));
                        users.insert(path.to_owned());
                    }
                    _ => {}
                }
            }
        }
        Err(err) => { report.issues.insert(format!("{shown}: {err}")); }
    }
}

fn report_plugin(path: &Path, kind: usize, wanted: &str, users: &HashSet<ModelKey>, sounds: &mut SoundIndex, report: &mut Report) {
    let file = match PluginFile::open(&path.to_string_lossy(), None) {
        Ok(file) => file,
        Err(err) => { report.issues.insert(format!("{}: {err}", path.display())); return; }
    };
    let mut topic = String::new();
    let plugin = path.file_name().unwrap_or_default().to_string_lossy();
    for (index, record) in file.recs.iter().enumerate() {
        if &record.tag == b"DIAL" { topic.clone_from(&record.id); }
        if record.deleted() { continue; }
        let raw = file.raw(index);
        let hit = |hit_path: &str, field: &[u8; 4]| {
            let field = String::from_utf8_lossy(field);
            if &record.tag == b"INFO" {
                format!("{plugin}  ·  {topic} / INFO {}  ·  {field}  →  {hit_path}", record.id)
            } else {
                format!("{plugin}  ·  {} {}  ·  {field}  →  {hit_path}", String::from_utf8_lossy(&record.tag), record.id)
            }
        };
        for (tag, bytes) in super::render::subs(raw) {
            if let Some(field_kind) = record_asset_kind(&record.tag, &tag) {
                if field_kind == kind || field_kind == 0 && kind == TEXTURE {
                    let value = super::render::text(file.enc, bytes);
                    if (field_kind == kind && same_asset(kind, wanted, &value))
                        || (field_kind == 0 && users.contains(&resource_path(0, &value))) {
                        report.results.insert(hit(&value, &tag));
                        if kind == 4 && &record.tag == b"SOUN" {
                            sounds.ids.insert(record.id.to_lowercase());
                        }
                    }
                }
            }
            if kind == 4 && sound_id_source(&record.tag, &tag, bytes) {
                let bytes = if &record.tag == b"REGN" { &bytes[..32] } else { bytes };
                let id = super::render::text(file.enc, bytes);
                sounds.references.entry(id.to_lowercase()).or_default().insert(hit(&id, &tag));
            }
            if [TEXTURE, 3].contains(&kind) && &record.tag == b"BOOK" && &tag == b"TEXT" {
                for src in book_images(&super::render::text(file.enc, bytes)) {
                    if same_asset(kind, wanted, &src) { report.results.insert(hit(&src, &tag)); }
                }
            }
            if matches!(&tag, b"SCTX" | b"SCDT") && !wanted.is_empty() {
                let value = super::render::text(file.enc, bytes);
                let quoted = value.split('"').skip(1).step_by(2);
                for item in quoted.filter(|item| same_asset(kind, wanted, item)) {
                    report.results.insert(hit(item, &tag));
                }
            }
        }
    }
}

fn progress(tx: &Sender<Event>, stage: usize, index: usize, len: usize) {
    if index == len || index % 64 == 0 {
        let _ = tx.send(Event::Progress(stage, if index == len { 1. } else { index as f32 / len as f32 }));
    }
}

fn has_ext(p: &Path, exts: &[&str]) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| exts.iter().any(|v| e.eq_ignore_ascii_case(v)))
}

#[cfg(test)]
fn scan(game: &Path, search: &Search, tx: &Sender<Event>) -> Report {
    scan_paths(game, &Default::default(), search, tx)
}

fn scan_paths(game: &Path, paths: &super::assets::DataPaths, search: &Search, tx: &Sender<Event>) -> Report {
    let mut out = Report::default();
    let check_models = matches!(search, Search::Missing | Search::Where { kind: TEXTURE, .. });
    let mut issues = Vec::new();
    let roots = paths.roots(game);
    let mut models = std::collections::BTreeMap::new();
    let mut plugins = BTreeSet::new();
    let archives = if check_models { paths.archive_files(&roots) } else { Vec::new() };
    let mut textures = HashSet::new();
    for base in roots {
        if fs::symlink_metadata(&base).is_ok_and(|m| reparse(&m)) {
            issues.push(format!("{}: junction / link", base.display()));
            continue;
        }
        match fs::read_dir(&base) {
            Ok(entries) => for entry in entries {
                match entry {
                    Ok(entry) => {
                        let path = entry.path();
                        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && !reparse(&m)) { continue; }
                        if matches!(search, Search::Where { .. }) && has_ext(&path, &["esm", "esp", "omwaddon", "omwgame"]) { plugins.insert(path); }

                    }
                    Err(err) => issues.push(format!("{}: {err}", base.display())),
                }
            },
            Err(err) => issues.push(format!("{}: {err}", base.display())),
        }
        if check_models {
            let mesh_root = base.join("Meshes");
            if mesh_root.is_dir() { walk(&mesh_root, |file, _| {
                if has_ext(&file, &["nif"]) { models.insert(resource_path(0, &relative(&mesh_root, &file)), file); }
            }, &mut issues); }
            for (dir, prefix) in [("Textures", ""), ("BookArt", "bookart\\")] {
                let root = base.join(dir);
                if root.is_dir() { walk(&root, |file, _| {
                    textures.insert(format!("{prefix}{}", relative(&root, &file).to_lowercase()));
                }, &mut issues); }
            }
        }
    }
    let mut archived_models = std::collections::HashMap::new();
    for path in &archives {
        match archive_paths(path) {
            Ok(names) => for name in names {
                if name.starts_with("meshes\\") && name.ends_with(".nif") {
                    archived_models.insert(resource_path(0, &name), path.clone());
                }
                if let Some(rel) = name.strip_prefix("textures\\") { textures.insert(rel.to_owned()); }
                else if name.starts_with("bookart\\") { textures.insert(name); }
            },
            Err(e) => issues.push(format!("{}: {e}", path.display())),
        }
    }
    out.issues.extend(issues);
    progress(tx, 0, 1, 1);

    let mut users = HashSet::new();
    let total = models.len() + archives.len();
    let mut index = 0;
    archived_models.retain(|name, _| !models.contains_key(name));
    for (model, path) in models {
        let shown = path.display().to_string();
        match fs::File::open(&path) {
            Ok(mut data) => report_model(&mut data, &model, &shown, search, &textures, &mut users, &mut out),
            Err(err) => { out.issues.insert(format!("{shown}: {err}")); }
        }
        index += 1;
        progress(tx, 1, index, total);
    }
    for path in archives {
        if let Err(e) = inspect_archive(&path, |name, data| {
            if name.starts_with("meshes\\") && name.ends_with(".nif") {
                let model = resource_path(0, name);
                if archived_models.get(&model) != Some(&path) { return Ok(()); }
                let shown = format!("{} :: {name}", path.display());
                report_model(data, &model, &shown, search, &textures, &mut users, &mut out);
            }
            Ok(())
        }) { out.issues.insert(format!("{}: {e}", path.display())); }
        index += 1;
        progress(tx, 1, index, total);
    }
    progress(tx, 1, total, total);
    if let Search::Where { kind, path } = search {
        let mut sounds = SoundIndex::default();
        let len = plugins.len();
        for (i, plugin) in plugins.into_iter().enumerate() {
            report_plugin(&plugin, *kind, path, &users, &mut sounds, &mut out);
            progress(tx, 2, i + 1, len);
        }
        for id in sounds.ids {
            if let Some(rows) = sounds.references.remove(&id) { out.results.extend(rows); }
        }
    }
    progress(tx, 2, 1, 1);
    out
}

#[derive(Default)]
struct Catalog {
    names: [HashSet<String>; DIRS.len()],
    paths: [HashSet<String>; DIRS.len()],
    roots: Vec<PathBuf>,
}

impl Catalog {
    fn build(game: &Path, paths: &super::assets::DataPaths) -> Self {
        let mut issues = Vec::new();
        let roots = paths.roots(game);
        let archives = paths.archive_files(&roots);
        let mut catalog = Self { roots: roots.clone(), ..Self::default() };
        for base in roots {
            if fs::symlink_metadata(&base).is_ok_and(|m| reparse(&m)) { continue; }
            for (kind, dir) in DIRS.iter().enumerate() {
                let root = base.join(dir);
                if root.is_dir() {
                    walk(&root, |file, _| catalog.insert(kind, relative(&root, &file)), &mut issues);
                }
            }
        }
        for path in archives {
            {
                if let Ok(names) = archive_paths(&path) {
                    for name in names {
                        let Some((dir, rel)) = name.split_once('\\') else { continue };
                        if let Some(kind) = DIRS.iter().position(|d| d.eq_ignore_ascii_case(dir)) {
                            catalog.insert(kind, rel.to_owned());
                        }
                    }
                }
            }
        }
        catalog
    }

    fn insert(&mut self, kind: usize, path: String) {
        let exts = match kind { 0 => MODELS, 4 => AUDIO, _ => IMAGES };
        if !has_ext(Path::new(&path), exts) { return; }
        let path = path.replace('/', "\\").to_lowercase();
        if let Some(name) = path.rsplit('\\').next() { self.names[kind].insert(name.to_owned()); }
        self.paths[kind].insert(path);
    }

    fn query(&self, kind: usize, input: &str) -> Option<String> {
        let input = input.trim().trim_matches('"').replace('/', "\\");
        if input.is_empty() || input.contains('\0') || input.split('\\').any(|part| part == "..") { return None; }
        let wanted = if Path::new(&input).is_absolute() {
            let input = input.to_lowercase();
            let input = input.strip_prefix(r"\\?\").unwrap_or(&input);
            self.roots.iter().find_map(|base| {
                let root = format!("{}\\", base.join(DIRS[kind]).to_string_lossy().replace('/', "\\").to_lowercase());
                let root = root.strip_prefix(r"\\?\").unwrap_or(&root);
                input.strip_prefix(root).map(str::to_owned)
            })?
        } else {
            if input.contains(':') || input.starts_with('\\') { return None; }
            let path = input.to_lowercase();
            let prefix = format!("{}\\", DIRS[kind].to_ascii_lowercase());
            let path = path.trim_start_matches(".\\");
            if let Some(relative) = path.strip_prefix(&prefix) {
                return self.paths[kind].contains(relative).then(|| format!(".\\{relative}"));
            }
            if !path.contains('\\') {
                return self.names[kind].contains(path).then(|| path.to_owned());
            }
            path.to_owned()
        };
        self.paths[kind].contains(&wanted).then(|| {
            if wanted.contains('\\') { wanted } else { format!(".\\{wanted}") }
        })
    }
}

pub struct SearchWin {
    pub missing: bool,
    paths: super::assets::DataPaths,
    resource_epoch: u64,
    kind: usize,
    path: String,
    rx: Option<Receiver<Event>>,
    catalog: Option<Catalog>,
    catalog_rx: Option<Receiver<Catalog>>,
    catalog_started: bool,
    report_width: Option<(egui::FontId, f32, f32)>,
    progress: [f32; 3],
    lines: Vec<String>,
    done: bool,
    notice: String,
}

impl SearchWin {
    pub fn new(missing: bool) -> Self {
        Self { missing, paths: Default::default(), resource_epoch: 0, kind: 0, path: String::new(), rx: None, catalog: None, catalog_rx: None, catalog_started: false, report_width: None, progress: [0.; 3], lines: Vec::new(), done: false, notice: String::new() }
    }

    fn poll_catalog(&mut self, game: &Path, paths: &super::assets::DataPaths, ctx: &egui::Context) {
        if self.missing { return; }
        if !self.catalog_started {
            self.catalog_started = true;
            let game = game.to_owned();
            let paths = paths.clone();
            let context = ctx.clone();
            let (tx, rx) = mpsc::channel();
            match std::thread::Builder::new().name("resource-catalog".into()).spawn(move || {
                if tx.send(Catalog::build(&game, &paths)).is_ok() { context.request_repaint(); }
            }) {
                Ok(_) => self.catalog_rx = Some(rx),
                Err(err) => self.notice = err.to_string(),
            }
        }
        let Some(rx) = &self.catalog_rx else { return };
        match rx.try_recv() {
            Ok(catalog) => { self.catalog = Some(catalog); self.catalog_rx = None; }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(80)),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.catalog_rx = None;
                self.notice = tr("Не удалось прочитать список ресурсов.", "Could not read the resource catalog.").into();
            }
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        loop {
            match rx.try_recv() {
                Ok(Event::Progress(stage, progress)) => self.progress[stage] = progress,
                Ok(Event::Done(report)) => {
                    self.lines = vec![format!("{} {}", tr("Найдено:", "Matches:"), report.results.len()), String::new()];
                    self.lines.extend(report.results);
                    self.report_width = None;
                    if !report.issues.is_empty() {
                        self.lines.push(String::new());
                        self.lines.push(tr("Замечания проверки:", "Scan issues:").into());
                        self.lines.extend(report.issues);
                    }
                    self.rx = None;
                    self.done = true;
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(std::time::Duration::from_millis(80)); return; }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.notice = tr("Проверка прервана.", "The scan was interrupted.").into();
                    return;
                }
            }
        }
    }
}

impl App {
    pub(super) fn resource_search_dialog(&mut self, ui: &mut Ui, window: &mut SearchWin) -> bool {
        if window.paths != self.assets.paths || window.resource_epoch != self.resource_epoch {
            let path = std::mem::take(&mut window.path);
            let kind = window.kind;
            *window = SearchWin::new(window.missing);
            window.paths = self.assets.paths.clone();
            window.resource_epoch = self.resource_epoch;
            window.kind = kind;
            window.path = path;
        }
        window.poll(ui.ctx());
        window.poll_catalog(&self.assets.game, &self.assets.paths, ui.ctx());
        let busy = window.rx.is_some();
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(9., 8.);
            ui.heading(if window.missing { tr("Модели с отсутствующими текстурами", "Meshes with Missing Textures") }
                else { tr("Где используется ресурс", "Find Resource Usage") });
            ui.label(if window.missing {
                tr("Ищет ссылки на отсутствующие текстуры в NIF, включая модели и текстуры в BSA.",
                   "Finds missing texture references in NIFs, including meshes and textures in BSA archives.")
            } else {
                tr("Укажи имя файла или путь относительно папки выбранного типа. Проверяются все найденные плагины.",
                   "Enter a filename or a path relative to the selected resource folder. Searches all discovered plugins.")
            });
            ui.weak(tr("В больших сборках проверка может занять несколько минут и временно повысить нагрузку на процессор.",
                       "On large installations the scan may take several minutes and temporarily increase CPU usage."));
            if !window.missing {
                ui.add_enabled_ui(!busy, |ui| ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("resource_search_kind").selected_text(DIRS[window.kind]).show_ui(ui, |ui| {
                        for (i, dir) in DIRS.into_iter().enumerate() { ui.selectable_value(&mut window.kind, i, dir); }
                    });
                    let invalid = !window.path.trim().is_empty()
                        && window.catalog.as_ref().is_some_and(|index| index.query(window.kind, &window.path).is_none());
                    let mut field = egui::TextEdit::singleline(&mut window.path).desired_width(380.);
                    if invalid { field = field.text_color(ui.visuals().error_fg_color); }
                    if ui.add(field).changed() { ui.ctx().request_repaint(); }
                    if ui.button(tr("Выбрать файл…", "Browse…")).clicked() {
                        let kind = DIRS[window.kind];
                        let dir = self.assets.browse_dir(kind);
                        let mut dialog = rfd::FileDialog::new();
                        if let Some(dir) = dir { dialog = dialog.set_directory(dir); }
                        if let Some(file) = dialog.pick_file() {
                            if let Some(path) = self.assets.relative_file(kind, &file) {
                                window.path = path;
                            } else {
                                window.notice = tr("Файл находится вне подключённых папок данных.", "The file is outside the configured data directories.").into();
                            }
                        }
                    }
                }));
            }
            let search = if window.missing { Some(Search::Missing) } else {
                window.catalog.as_ref().and_then(|index| index.query(window.kind, &window.path))
                    .map(|path| Search::Where { kind: window.kind, path })
            };
            let scan_button = ui.add_enabled(!busy && search.is_some(),
                egui::Button::new(tr("Проверить Data Files", "Scan Data Files")));
            let scan_button = if window.catalog_rx.is_some() {
                scan_button.on_disabled_hover_text(tr("Составляется список ресурсов…", "Indexing resources…"))
            } else if !window.missing && search.is_none() {
                scan_button.on_disabled_hover_text(tr("Укажи существующий файл выбранного типа.", "Enter an existing resource of the selected type."))
            } else { scan_button };
            if let Some(search) = search.filter(|_| scan_button.clicked()) {
                let game = self.assets.game.clone();
                let paths = self.assets.paths.clone();
                let (tx, rx) = mpsc::channel();
                window.lines.clear();
                window.report_width = None;
                window.notice.clear();
                window.done = false;
                window.progress = [0.; 3];
                match std::thread::Builder::new().name("resource-search".into()).spawn(move || {
                    let report = scan_paths(&game, &paths, &search, &tx);
                    let _ = tx.send(Event::Done(report));
                }) {
                    Ok(_) => { window.rx = Some(rx); ui.ctx().request_repaint(); }
                    Err(err) => window.notice = err.to_string(),
                }
            }
            for (index, label) in [tr("Файлы и архивы", "Files and archives"), tr("Модели", "Meshes"), tr("Плагины", "Plugins")].into_iter().enumerate() {
                if window.missing && index == 2 { continue; }
                ui.horizontal(|ui| {
                    ui.add_sized([118., 18.], egui::Label::new(label));
                    ui.add(egui::ProgressBar::new(window.progress[index]).desired_width((ui.available_width() - 56.).max(30.)).desired_height(9.));
                    ui.label(format!("{:.0}%", window.progress[index] * 100.));
                });
            }
            egui::Frame::new().fill(ui.visuals().extreme_bg_color)
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke).inner_margin(7).show(ui, |ui| {
                    let height = (ui.available_height() - 64.).max(48.);
                    ui.set_min_size(egui::vec2(ui.available_width(), height));
                    if window.lines.is_empty() { ui.weak(tr("Запусти проверку, чтобы увидеть список.", "Run the scan to see the list.")); }
                    else {
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let dpi = ui.ctx().pixels_per_point();
                        let width = match &window.report_width {
                            Some((known_font, known_dpi, width)) if *known_font == font && *known_dpi == dpi => *width,
                            _ => {
                                let width = ui.fonts(|fonts| window.lines.iter().map(|line| {
                                    fonts.layout_no_wrap(line.clone(), font.clone(), egui::Color32::WHITE).size().x
                                }).fold(0., f32::max));
                                window.report_width = Some((font, dpi, width));
                                width
                            }
                        };
                        let row_height = ui.text_style_height(&egui::TextStyle::Body).max(18.);
                        egui::ScrollArea::both().max_height(height).auto_shrink([false; 2])
                            .show_rows(ui, row_height, window.lines.len(), |ui, rows| {
                                ui.set_min_width(width);
                                for row in rows { ui.add(egui::Label::new(&window.lines[row]).extend().selectable(true)); }
                            });
                    }
                });
            if !window.notice.is_empty() { ui.label(&window.notice); }
            ui.horizontal(|ui| {
                if ui.add_enabled(window.done && !busy, egui::Button::new(tr("Сохранить в TXT", "Save to TXT"))).clicked() {
                    let path = exe_dir().join(if window.missing { "MFRCS_missing_textures.txt" } else { "MFRCS_resource_usage.txt" });
                    let report = window.lines.join("\n") + "\n";
                    window.notice = mfrcs::fileio::atomic_write(&path, report.as_bytes(), None)
                        .map_or_else(|e| e.to_string(), |_| path.display().to_string());
                }
                ui.add_enabled(!busy, egui::Button::new(tr("Закрыть", "Close"))).clicked()
            }).inner
        }).inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(tag: &[u8; 4], bytes: &[u8], record: bool) -> Vec<u8> {
        let mut out = tag.to_vec();
        out.extend((bytes.len() as u32).to_le_bytes());
        if record { out.extend([0; 8]); }
        out.extend(bytes);
        out
    }

    #[test]
    fn catalog_validates_the_resource_type_and_distinguishes_paths_from_names() {
        let mut index = Catalog::default();
        index.insert(0, "Oblivion/Chest.NIF".into());
        index.insert(0, "chest.txt".into());
        index.insert(1, "chest.dds".into());
        assert_eq!(index.query(0, "CHEST.NIF").as_deref(), Some("chest.nif"));
        assert_eq!(index.query(0, "Meshes/Oblivion/Chest.NIF").as_deref(), Some(r".\oblivion\chest.nif"));
        assert!(index.query(0, "Meshes/chest.nif").is_none());
        assert!(index.query(0, "../Oblivion/Chest.NIF").is_none());
        assert!(index.query(0, "wrong/Chest.NIF").is_none());
        assert!(index.query(0, "chest.txt").is_none());
        assert!(index.query(0, "chest.dds").is_none());
        assert_eq!(index.query(1, "Icons/chest.dds").as_deref(), Some(r".\chest.dds"));
        assert!(!same_asset(1, r".\chest.dds", r"folder\chest.dds"));
    }

    #[test]
    fn links_resources_across_plugins_and_resolves_dds_for_a_nif() {
        use super::super::reslayout::rewrite_nif;
        let dir = std::env::temp_dir().join(format!("mfrcs-resource-search-{}", std::process::id()));
        let root = dir.join("Data Files");
        fs::create_dir_all(root.join("Meshes")).unwrap();
        fs::create_dir_all(root.join("Textures/bg1")).unwrap();
        let (tx, _rx) = mpsc::channel();

        let fixture = include_bytes!("../../tests/fixtures/xkwama_egg_bomb_from_git.nif").to_vec();
        let fields = nif_fields(&fixture).unwrap();
        let mesh = rewrite_nif(fixture, fields, |_| Ok(Some("bg1/gold.tga".into()))).unwrap();
        fs::write(root.join("Meshes/test.nif"), mesh).unwrap();
        let external = dir.join("other-game/Data Files");
        fs::create_dir_all(external.join("Textures/bg1")).unwrap();
        fs::write(external.join("Textures/bg1/gold.dds"), b"outside the editor data directory").unwrap();
        fs::write(dir.join("openmw.cfg"), format!("data=\"{}\"", external.display())).unwrap();
        let missing = scan(&dir, &Search::Missing, &tx);
        assert!(missing.results.iter().any(|row| row.contains("bg1/gold.tga")));
        // «Test Models» ищет текстуры так же; игра берёт текстуру и из корня Textures
        let mesh = fs::read(root.join("Meshes/test.nif")).unwrap();
        let lost = || missing_textures(&mesh, &mut super::super::assets::Assets::new(dir.clone()), &mut HashMap::new());
        assert_eq!(lost(), ["bg1/gold.tga"]);
        fs::write(root.join("Textures/gold.dds"), b"fixture").unwrap();
        assert!(lost().is_empty());
        fs::remove_file(root.join("Textures/gold.dds")).unwrap();
        fs::write(root.join("Textures/bg1/gold.dds"), b"fixture").unwrap();
        assert!(lost().is_empty());
        assert!(scan(&dir, &Search::Missing, &tx).results.is_empty());

        let header = chunk(b"TES3", &chunk(b"HEDR", &[0; 300], false), true);
        let plug = |records: Vec<Vec<u8>>| [header.clone(), records.concat()].concat();
        let object = |tag, id: &[u8], fields: Vec<Vec<u8>>|
            chunk(tag, &[chunk(b"NAME", id, false), fields.concat()].concat(), true);
        fs::write(root.join("Master.esm"), plug(vec![
            object(b"SOUN", b"door sound\0", vec![chunk(b"FNAM", b"test.wav\0", false)]),
        ])).unwrap();
        fs::write(root.join("Objects.esp"), plug(vec![
            object(b"DOOR", b"door_test\0", vec![chunk(b"MODL", b"test.nif\0", false), chunk(b"SNAM", b"door sound\0", false)]),
            object(b"BOOK", b"book_test\0", vec![chunk(b"ITEX", b"my/test.dds\0", false), chunk(b"TEXT", br#"<IMG WIDTH="30" SRC="folder\art.dds">"#, false)]),
        ])).unwrap();
        let look = |kind, path: &str| scan(&dir, &Search::Where { kind, path: path.into() }, &tx).results;
        assert!(look(0, "test.nif").iter().any(|row| row.contains("DOOR door_test")));
        assert!(look(1, "my\\test.dds").iter().any(|row| row.contains("BOOK book_test")));
        assert!(look(3, "folder\\art.dds").iter().any(|row| row.contains("BOOK book_test")));
        assert!(look(2, "bg1\\gold.dds").iter().any(|row| row.contains("DOOR door_test")));
        let sounds = look(4, "test.wav");
        assert!(sounds.iter().any(|row| row.contains("Master.esm")));
        assert!(sounds.iter().any(|row| row.contains("DOOR door_test")));

        fs::remove_file(root.join("Textures/bg1/gold.dds")).unwrap();
        let fixture = include_bytes!("../../tests/fixtures/xkwama_egg_bomb_from_git.nif").to_vec();
        let fields = nif_fields(&fixture).unwrap();
        let mesh = rewrite_nif(fixture, fields, |_| Ok(Some(r"TeXtUrEs\BG1\GOLD.DDS".into()))).unwrap();
        fs::write(root.join("Meshes/test.nif"), mesh).unwrap();
        fs::write(root.join("Textures/GoLd.TgA"), b"fixture").unwrap();
        assert!(scan(&dir, &Search::Missing, &tx).results.is_empty());
        fs::remove_file(root.join("Textures/GoLd.TgA")).unwrap();
        assert!(scan(&dir, &Search::Missing, &tx).results.iter().any(|row| row.contains("GOLD.DDS")));

        let archived_path = b"TeXtUrEs\\BG1\\GoLd.TgA\0";
        let mut archive = 256u32.to_le_bytes().to_vec();
        for value in [12 + archived_path.len() as u32, 1, 1, 0, 0] {
            archive.extend(value.to_le_bytes());
        }
        archive.extend(archived_path);
        archive.extend([0; 9]); // hash table and one byte of texture data
        fs::write(root.join("test.bsa"), archive).unwrap();
        assert!(scan(&dir, &Search::Missing, &tx).results.is_empty());
        assert_eq!(Catalog::build(&dir, &Default::default()).query(TEXTURE, "bg1/Gold.TGA").as_deref(), Some(r"bg1\gold.tga"));
        fs::remove_file(root.join("test.bsa")).unwrap();

        fs::remove_file(root.join("Meshes/test.nif")).unwrap();
        fs::remove_file(root.join("Objects.esp")).unwrap();
        fs::remove_file(root.join("Master.esm")).unwrap();
        fs::remove_file(dir.join("openmw.cfg")).unwrap();
        fs::remove_file(external.join("Textures/bg1/gold.dds")).unwrap();
        for path in ["Textures/bg1", "Textures", ""] { fs::remove_dir(external.join(path)).unwrap(); }
        fs::remove_dir(dir.join("other-game")).unwrap();
        for path in ["Textures/bg1", "Textures", "Meshes", ""] { fs::remove_dir(root.join(path)).unwrap(); }
        fs::remove_dir(dir).unwrap();
    }
}
