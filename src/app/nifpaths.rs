use super::{rescleanup::{reparse, tr, walk}, reslayout::{nif_fields, rewrite_nif, texture_rel}, ui::{App, exe_dir}};
use eframe::egui::{self, Ui};
use std::{collections::hash_map::DefaultHasher, fs, hash::{Hash, Hasher}, path::{Path, PathBuf}, sync::{Arc, mpsc}, time::{Duration, SystemTime}};

fn needs_prefix(path: &str) -> bool {
    !matches!(path.get(..9), Some(prefix) if prefix.eq_ignore_ascii_case("Textures\\") || prefix.eq_ignore_ascii_case("Textures/"))
}

fn is_tga(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("tga"))
}

#[derive(Clone, Copy)]
enum PrefixMode { All, Subfolders }

fn replacement(path: &str, mode: PrefixMode) -> Result<Option<String>, String> {
    let prefix = needs_prefix(path) && (matches!(mode, PrefixMode::All) || path.contains(['/', '\\']));
    let tga = is_tga(path);
    if !prefix && !tga { return Ok(None); }
    let mut new = if prefix { format!("Textures\\{}", texture_rel(path)?) } else { path.to_owned() };
    if tga {
        new.truncate(new.len() - 4);
        new.push_str(".dds");
    }
    Ok(Some(new))
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    hash.finish()
}

struct Entry {
    path: PathBuf,
    fingerprint: u64,
    missing_prefix: usize,
    subfolder_prefix: usize,
    tga: usize,
}

#[derive(Default)]
struct Scan {
    files: usize,
    entries: Vec<Entry>,
    issues: Vec<String>,
}

fn progress(tx: &mpsc::Sender<Event>, done: usize, total: usize) {
    if done == total || done % 64 == 0 {
        let _ = tx.send(Event::Progress(if total == 0 { 1. } else { done as f32 / total as f32 }));
    }
}

fn mesh_root(root: &Path) -> Result<PathBuf, String> {
    let meta = fs::symlink_metadata(root).map_err(|e| format!("{}: {e}", root.display()))?;
    if !meta.is_dir() || reparse(&meta) { return Err(format!("Invalid mesh directory: {}", root.display())); }
    root.canonicalize().map_err(|e| e.to_string())
}

fn inspect(path: &Path, rel: &Path) -> Result<Option<Entry>, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let mut missing_prefix = 0;
    let mut subfolder_prefix = 0;
    let mut tga = 0;
    for (_, _, field) in nif_fields(&bytes)? {
        if replacement(&field, PrefixMode::All)?.is_some() {
            missing_prefix += usize::from(needs_prefix(&field));
            subfolder_prefix += usize::from(needs_prefix(&field) && field.contains(['/', '\\']));
            tga += usize::from(is_tga(&field));
        }
    }
    Ok((missing_prefix > 0 || tga > 0).then(|| Entry {
        path: rel.to_owned(), fingerprint: fingerprint(&bytes), missing_prefix, subfolder_prefix, tga,
    }))
}

fn scan(root: &Path, tx: &mpsc::Sender<Event>) -> Result<Scan, String> {
    let root = mesh_root(root)?;
    let mut out = Scan::default();
    let mut paths = Vec::new();
    walk(&root, |p, _| {
        if p.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("nif")) {
            paths.push(p);
        }
    }, &mut out.issues);
    paths.sort_unstable();
    out.files = paths.len();
    for (i, path) in paths.into_iter().enumerate() {
        let rel = path.strip_prefix(&root).unwrap();
        match inspect(&path, rel) {
            Ok(Some(entry)) => out.entries.push(entry),
            Ok(None) => (),
            Err(e) => out.issues.push(format!("{}: {e}", rel.display())),
        }
        progress(tx, i + 1, out.files);
    }
    progress(tx, out.files, out.files);
    Ok(out)
}

#[derive(Default)]
struct Applied {
    backup: PathBuf,
    fixed: usize,
    issues: Vec<String>,
}

fn fix_entry(root: &Path, backup: &Path, entry: &Entry, mode: PrefixMode) -> Result<(), String> {
    let mut source = root.to_owned();
    for part in entry.path.components() {
        if !matches!(part, std::path::Component::Normal(_)) { return Err("Invalid mesh path".into()); }
        source.push(part);
        if reparse(&fs::symlink_metadata(&source).map_err(|e| e.to_string())?) {
            return Err("Junction / link".into());
        }
    }
    let meta = source.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || !source.canonicalize().is_ok_and(|p| p.starts_with(root)) {
        return Err("Invalid mesh path".into());
    }
    let bytes = fs::read(&source).map_err(|e| e.to_string())?;
    if fingerprint(&bytes) != entry.fingerprint {
        return Err(tr("Файл изменился после проверки", "File changed after the scan").into());
    }
    let fields = nif_fields(&bytes)?;
    let updated = rewrite_nif(bytes.clone(), fields, |path| replacement(path, mode))?;
    let original = backup.join(&entry.path);
    fs::create_dir_all(original.parent().unwrap()).map_err(|e| e.to_string())?;
    mfrcs::fileio::atomic_write(&original, &bytes, meta.modified().ok()).map_err(|e| e.to_string())?;
    mfrcs::fileio::atomic_write(&source, &updated, None).map_err(|e| e.to_string())
}

fn apply(root: &Path, dest: &Path, entries: &[Entry], mode: PrefixMode, tx: &mpsc::Sender<Event>) -> Result<Applied, String> {
    let root = mesh_root(root)?;
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let mut out = Applied { backup: dest.join(format!("MFRCS_nif_paths_backup_{stamp}")), ..Applied::default() };
    fs::create_dir(&out.backup).map_err(|e| e.to_string())?;
    for (i, entry) in entries.iter().enumerate() {
        if matches!(mode, PrefixMode::Subfolders) && entry.subfolder_prefix == 0 && entry.tga == 0 { continue; }
        match fix_entry(&root, &out.backup, entry, mode) {
            Ok(()) => out.fixed += 1,
            Err(e) => out.issues.push(format!("{}: {e}", entry.path.display())),
        }
        progress(tx, i + 1, entries.len());
    }
    progress(tx, entries.len(), entries.len());
    Ok(out)
}

fn report(scan: &Scan) -> Vec<String> {
    let mut lines = vec![format!("{} {} · {} {}", tr("Моделей проверено:", "Meshes checked:"), scan.files,
        tr("К исправлению:", "To fix:"), scan.entries.len()), String::new()];
    for e in &scan.entries {
        lines.push(format!("{}  [{} {} · {} {} · .tga: {}]", e.path.display(),
            tr("без Textures/:", "missing Textures/:"), e.missing_prefix,
            tr("в подпапках:", "in subfolders:"), e.subfolder_prefix, e.tga));
    }
    if !scan.issues.is_empty() {
        lines.extend([String::new(), tr("Замечания проверки", "Scan issues").into()]);
        lines.extend(scan.issues.iter().cloned());
    }
    lines
}

enum Event { Progress(f32), Scanned(Result<Scan, String>), Applied(Result<Applied, String>) }

#[derive(Default)]
pub struct NifPathsWin {
    rx: Option<mpsc::Receiver<Event>>,
    scan: Option<Arc<Scan>>,
    done: bool,
    fixing: bool,
    value: Option<f32>,
    lines: Vec<String>,
    notice: String,
}

impl NifPathsWin {
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        loop {
            match rx.try_recv() {
                Ok(Event::Progress(v)) => { self.value = Some(v); continue }
                Ok(Event::Scanned(Ok(scan))) => {
                    self.lines = report(&scan);
                    self.scan = Some(Arc::new(scan));
                }
                Ok(Event::Applied(Ok(result))) => {
                    self.done = true;
                    self.notice = format!("{} {} / {} · {} {}", tr("Готово. Исправлено:", "Done. Fixed:"),
                        result.fixed, self.scan.as_ref().unwrap().entries.len(), tr("Ошибок:", "Errors:"), result.issues.len());
                    self.lines.extend([String::new(), self.notice.clone(),
                        format!("{} {}", tr("Резерв:", "Backup:"), result.backup.display())]);
                    self.lines.extend(result.issues);
                }
                Ok(Event::Scanned(Err(e)) | Event::Applied(Err(e))) => self.notice = e,
                Err(mpsc::TryRecvError::Disconnected) => self.notice = tr("Операция прервана", "Operation interrupted").into(),
                Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(Duration::from_millis(80)); return; }
            }
            self.rx = None;
            break;
        }
    }
}

impl App {
    pub(super) fn nif_paths_dialog(&mut self, ui: &mut Ui, w: &mut NifPathsWin) -> bool {
        w.poll(ui.ctx());
        let busy = w.rx.is_some();
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10., 7.);
            ui.heading(tr("Пути текстур в моделях NIF", "NIF Texture Paths"));
            ui.label(tr("Проверяет .nif в Data Files\\Meshes. Добавляет Textures/ и заменяет .tga на .dds в ссылках.",
                "Checks .nif files in Data Files\\Meshes. Adds Textures/ and replaces .tga with .dds in texture references."));
            ui.weak(tr("В больших сборках проверка может занять несколько минут и временно повысить нагрузку на процессор.",
                "On large installations the scan may take several minutes and temporarily increase CPU usage."));
            if ui.add_enabled(!busy, egui::Button::new(tr("Проверить модели", "Scan meshes"))).clicked() {
                *w = NifPathsWin::default();
                let root = self.assets.game.join("Data Files").join("Meshes");
                let (tx, rx) = mpsc::channel();
                w.rx = Some(rx);
                std::thread::spawn(move || { let _ = tx.send(Event::Scanned(scan(&root, &tx))); });
                ui.ctx().request_repaint();
            }
            if busy || w.value.is_some() {
                ui.horizontal(|ui| {
                    ui.label(if w.fixing { tr("Исправление", "Fix paths") } else { tr("Проверка моделей", "Scan meshes") });
                    let v = w.value.unwrap_or(0.);
                    ui.add(egui::ProgressBar::new(v).desired_width((ui.available_width() - 65.).max(30.)).desired_height(9.).corner_radius(2));
                    ui.label(format!("{:.0}%", v * 100.));
                });
            }
            ui.separator();
            super::widgets::report_panel(ui, |ui| {
                let scroll = egui::ScrollArea::both().id_salt("nif_paths")
                    .max_height((ui.available_height() - 75.).max(55.)).auto_shrink([false, false]);
                if w.lines.is_empty() {
                    scroll.show(ui, |ui| { ui.label(tr("Запусти проверку, чтобы увидеть список.", "Run the scan to see the list.")); });
                } else {
                    let height = ui.text_style_height(&egui::TextStyle::Monospace);
                    scroll.show_rows(ui, height, w.lines.len(), |ui, range| {
                        for i in range {
                            let line = if w.lines[i].is_empty() { " " } else { &w.lines[i] };
                            ui.add(egui::Label::new(egui::RichText::new(line).monospace()).wrap_mode(egui::TextWrapMode::Extend));
                        }
                    });
                }
            });
            ui.separator();
            if !w.notice.is_empty() { ui.label(&w.notice); }
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy && w.scan.is_some(), egui::Button::new(tr("Сохранить в TXT", "Save to TXT"))).clicked() {
                    let path = exe_dir().join("MFRCS_nif_texture_paths.txt");
                    let body = w.lines.join("\n") + "\n";
                    w.notice = mfrcs::fileio::atomic_write(&path, body.as_bytes(), None)
                        .map_or_else(|err| err.to_string(), |()| path.display().to_string());
                }
                let can_fix = !busy && !w.done && w.scan.as_ref().is_some_and(|s| !s.entries.is_empty());
                let all = ui.add_enabled(can_fix, egui::Button::new(tr("Префикс для всех", "Prefix all paths"))).clicked();
                let has_subfolders = w.scan.as_ref().is_some_and(|s| s.entries.iter().any(|e| e.subfolder_prefix > 0 || e.tga > 0));
                let subfolders = ui.add_enabled(can_fix && has_subfolders,
                    egui::Button::new(tr("Префикс только для подпапок", "Prefix subfolders only"))).clicked();
                if all || subfolders {
                    let mode = if all { PrefixMode::All } else { PrefixMode::Subfolders };
                    let plan = w.scan.as_ref().unwrap().clone();
                    let root = self.assets.game.join("Data Files").join("Meshes");
                    let dest = exe_dir();
                    let (tx, rx) = mpsc::channel();
                    w.rx = Some(rx);
                    w.fixing = true;
                    w.value = Some(0.);
                    w.notice.clear();
                    std::thread::spawn(move || { let _ = tx.send(Event::Applied(apply(&root, &dest, &plan.entries, mode, &tx))); });
                    ui.ctx().request_repaint();
                }
                ui.add_enabled(!busy, egui::Button::new(tr("Закрыть", "Close"))).clicked()
            }).inner
        }).inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_only_subfolder_paths_and_changes_all_tga_extensions() {
        assert_eq!(replacement("textures2.TGA", PrefixMode::Subfolders).unwrap().as_deref(), Some("textures2.dds"));
        assert_eq!(replacement("textures2.dds", PrefixMode::Subfolders).unwrap(), None);
        assert_eq!(replacement("bg1/textures1.dds", PrefixMode::Subfolders).unwrap().as_deref(), Some(r"Textures\bg1\textures1.dds"));
        assert_eq!(replacement("Textures/bg1/tex.tga", PrefixMode::Subfolders).unwrap().as_deref(), Some("Textures/bg1/tex.dds"));
    }

    #[test]
    fn rewrites_external_fields_with_length_updates() {
        let fixture = include_bytes!("../../tests/fixtures/xkwama_egg_bomb_from_git.nif").to_vec();
        let mut seed_fields = nif_fields(&fixture).unwrap();
        seed_fields.truncate(1);
        let original = rewrite_nif(fixture, seed_fields, |_| Ok(Some("test.TGA".into()))).unwrap();
        let fields = nif_fields(&original).unwrap();
        let expected: Vec<String> = fields.iter().map(|(_, _, p)| replacement(p, PrefixMode::All).unwrap().unwrap_or_else(|| p.clone())).collect();
        let updated = rewrite_nif(original.clone(), fields, |p| replacement(p, PrefixMode::All)).unwrap();
        let after = nif_fields(&updated).unwrap();
        assert!(original != updated, "the mesh should contain a longer texture path");
        assert_eq!(after.iter().map(|f| &f.2).collect::<Vec<_>>(), expected.iter().collect::<Vec<_>>());
        assert!(after.iter().all(|(_, _, p)| !needs_prefix(p) && !is_tga(p)));
        assert_eq!(rewrite_nif(updated.clone(), after, |p| replacement(p, PrefixMode::All)).unwrap(), updated);
        assert_eq!(replacement("tEXtures/sub/aaa.TGA", PrefixMode::All).unwrap().as_deref(), Some("tEXtures/sub/aaa.dds"));
        assert_eq!(replacement(r"C:\mod\Data Files\Textures\a\tex.tga", PrefixMode::All).unwrap().as_deref(), Some(r"Textures\a\tex.dds"));
    }

    #[test]
    #[ignore = "requires installed chitin_mace.nif"]
    fn fixes_chitin_mace_in_test_copy() {
        let game = PathBuf::from(std::env::var_os("MFRCS_TEST_GAME").unwrap());
        let folder = game.join(format!("Manual/docs/mfrcs/audit/results/nif-paths-copy-{}", std::process::id()));
        let root = folder.join("Meshes");
        fs::create_dir_all(&root).unwrap();
        let path = root.join("chitin_mace.nif");
        let original = fs::read(game.join(r"Data Files\Meshes\MFR\w\chitin_mace.nif")).unwrap();
        fs::write(&path, &original).unwrap();
        let (tx, _rx) = mpsc::channel();
        let scan_result = scan(&root, &tx).unwrap();
        assert_eq!(scan_result.entries.len(), 1);
        let result = apply(&root, &folder, &scan_result.entries, PrefixMode::All, &tx).unwrap();
        assert_eq!(result.fixed, 1, "{:?}", result.issues);
        assert_eq!(fs::read(result.backup.join("chitin_mace.nif")).unwrap(), original);
        let bytes = fs::read(path).unwrap();
        let fields = nif_fields(&bytes).unwrap();
        assert!(fields.iter().any(|(_, _, name)| name == r"Textures\tx_w_chitinclub_00.dds"));
        assert!(fields.iter().all(|(_, _, name)| !needs_prefix(name) && !is_tga(name)));
        assert!(scan(&root, &tx).unwrap().entries.is_empty());
    }
}
