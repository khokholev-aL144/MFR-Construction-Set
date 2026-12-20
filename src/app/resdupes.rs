//! Byte-for-byte duplicate detection for loose resources.
use super::{rescleanup::{DIRS, reparse, relative, tr, walk}, ui::{App, exe_dir}};
use eframe::egui::{self, Ui};
use std::{
    collections::{BTreeMap, hash_map::DefaultHasher},
    fs::{self, File},
    hash::Hasher,
    io::{self, Read},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, SystemTime},
};

const CHUNK: usize = 64 * 1024;

struct Entry {
    path: PathBuf,
    modified: Option<SystemTime>,
}

impl Entry {
    fn open(&self, len: u64) -> io::Result<File> {
        // Allow other readers, but prevent writes and renames while the handle is open.
        let file = fs::OpenOptions::new().read(true).share_mode(1).open(&self.path)?;
        let metadata = file.metadata()?;
        if metadata.len() != len || metadata.modified().ok() != self.modified {
            return Err(io::Error::other("File changed during scan"));
        }
        Ok(file)
    }
}

fn content_hash(entry: &Entry, len: u64, buffer: &mut [u8]) -> io::Result<u64> {
    let mut file = entry.open(len)?;
    let mut hash = DefaultHasher::new();
    let mut remaining = len;
    while remaining > 0 {
        let count = remaining.min(buffer.len() as u64) as usize;
        let chunk = &mut buffer[..count];
        file.read_exact(chunk)?;
        hash.write(chunk);
        remaining -= count as u64;
    }
    Ok(hash.finish())
}

fn equal(left: &Entry, right: &Entry, len: u64, a: &mut [u8], b: &mut [u8]) -> io::Result<bool> {
    let (mut left, mut right) = (left.open(len)?, right.open(len)?);
    let mut remaining = len;
    while remaining > 0 {
        let count = remaining.min(a.len() as u64) as usize;
        left.read_exact(&mut a[..count])?;
        right.read_exact(&mut b[..count])?;
        if a[..count] != b[..count] {
            return Ok(false);
        }
        remaining -= count as u64;
    }
    Ok(true)
}

struct Group {
    len: u64,
    paths: Vec<String>,
}

#[derive(Default)]
struct Scan {
    files: usize,
    groups: Vec<Group>,
    issues: Vec<String>,
}

fn scan(root: &Path, progress: impl Fn(f32)) -> io::Result<Scan> {
    if super::rescleanup::reparse(&fs::symlink_metadata(root)?) {
        return Err(io::Error::other(format!("{}: junction / link", root.display())));
    }
    let root = root.canonicalize()?;
    let mut out = Scan::default();
    let mut sizes = BTreeMap::<u64, Vec<Entry>>::new();
    for dir in DIRS {
        let folder = root.join(dir);
        match fs::symlink_metadata(&folder) {
            Ok(meta) if meta.is_dir() && !reparse(&meta) => {
                walk(&folder, |path, meta| {
                    out.files += 1;
                    sizes.entry(meta.len()).or_default().push(Entry { path, modified: meta.modified().ok() });
                }, &mut out.issues);
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => (),
            Err(err) => out.issues.push(format!("{}: {err}", folder.display())),
            _ => out.issues.push(format!("{}: junction / link or invalid folder", folder.display())),
        }
    }

    let total = sizes.values().filter(|entries| entries.len() > 1).map(Vec::len).sum::<usize>();
    let mut done = 0;
    let (mut a, mut b) = (vec![0; CHUNK], vec![0; CHUNK]);
    progress(0.);
    for (len, entries) in sizes.into_iter().filter(|(_, entries)| entries.len() > 1) {
        let mut hashes = BTreeMap::<u64, Vec<Vec<Entry>>>::new();
        for entry in entries {
            let path = entry.path.clone();
            let result = (|| -> io::Result<()> {
                let hash = content_hash(&entry, len, &mut a)?;
                let groups = hashes.entry(hash).or_default();
                for group in groups.iter_mut() {
                    // A digest match only selects candidates for byte comparison.
                    if equal(&group[0], &entry, len, &mut a, &mut b)? {
                        group.push(entry);
                        return Ok(());
                    }
                }
                groups.push(vec![entry]);
                Ok(())
            })();
            if let Err(err) = result {
                out.issues.push(format!("{}: {err}", path.display()));
            }
            done += 1;
            if done % 128 == 0 {
                progress(done as f32 / total as f32);
            }
        }
        for group in hashes.into_values().flatten().filter(|group| group.len() > 1) {
            let mut paths: Vec<_> = group.iter().map(|entry| relative(&root, &entry.path)).collect();
            paths.sort_unstable();
            out.groups.push(Group { len, paths });
        }
    }
    out.groups.sort_unstable_by(|a, b| a.paths.cmp(&b.paths));
    out.issues.sort();
    progress(1.);
    Ok(out)
}

fn format_report(out: &Scan, ru: bool) -> String {
    use std::fmt::Write as _;
    let mut body = String::new();
    let line = |ru_text, en_text| if ru { ru_text } else { en_text };
    writeln!(body, "{} | {} {} | {} {}\n",
        line("MFRCS — проверка на дубли", "MFRCS — duplicate resource scan"),
        line("Файлов:", "Files:"), out.files, line("Групп:", "Groups:"), out.groups.len()).unwrap();
    for (index, group) in out.groups.iter().enumerate() {
        writeln!(body, "[{}] {} {}", index + 1, group.len, line("байт", "bytes")).unwrap();
        for path in &group.paths {
            writeln!(body, "  {path}").unwrap();
        }
        body.push('\n');
    }
    if !out.issues.is_empty() {
        writeln!(body, "{}", line("Замечания", "Scan issues")).unwrap();
        for issue in &out.issues {
            writeln!(body, "{issue}").unwrap();
        }
    }
    body
}

fn report_lines(out: &Scan, ru: bool) -> Vec<String> {
    format_report(out, ru).lines().map(str::to_owned).collect()
}

fn save_report(lines: &[String], dir: &Path) -> io::Result<PathBuf> {
    let path = dir.join("MFRCS_duplicate_resources.txt");
    let body = lines.join("\n") + "\n";
    mfrcs::fileio::atomic_write(&path, body.as_bytes(), None)?;
    Ok(path)
}

enum Message {
    Progress(f32),
    Finished(io::Result<Vec<String>>),
}

#[derive(Default)]
pub struct DuplicateWin {
    rx: Option<mpsc::Receiver<Message>>,
    progress: Option<f32>,
    result: Option<Vec<String>>,
    notice: String,
}

impl DuplicateWin {
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx {
            loop {
                let result = match rx.try_recv() {
                    Ok(Message::Progress(p)) => { self.progress = Some(p); continue; }
                    Ok(Message::Finished(result)) => result,
                    Err(mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint_after(Duration::from_millis(80));
                        break;
                    }
                    Err(_) => Err(io::Error::other(tr("Проверка прервана", "Scan interrupted"))),
                };
                self.rx = None;
                match result {
                    Ok(lines) => self.result = Some(lines),
                    Err(err) => self.notice = err.to_string(),
                }
                break;
            }
        }
    }
}

impl App {
    pub(super) fn duplicate_dialog(&mut self, ui: &mut Ui, w: &mut DuplicateWin) -> bool {
        w.poll(ui.ctx());
        ui.spacing_mut().item_spacing = egui::vec2(10., 7.);
        ui.spacing_mut().button_padding = egui::vec2(12., 5.);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            ui.heading(tr("Проверка на дубли", "Find Duplicate Resources"));
            ui.label(tr("Сравнивает содержимое файлов в BookArt, Icons, Meshes, Textures и Sound.",
                "Compares the contents of files in BookArt, Icons, Meshes, Textures and Sound."));
            ui.weak(tr("В больших сборках проверка может занять несколько минут и временно повысить нагрузку на процессор.",
                "On large installations the scan may take several minutes and temporarily increase CPU usage."));
            let busy = w.rx.is_some();
            if ui.add_enabled(!busy, egui::Button::new(tr("Проверить Data Files", "Scan Data Files"))).clicked() {
                let root = self.assets.game.join("Data Files");
                let ru = super::i18n::is_ru();
                let (tx, rx) = mpsc::channel();
                *w = DuplicateWin { rx: Some(rx), ..Default::default() };
                std::thread::spawn(move || {
                    let result = scan(&root, |p| { let _ = tx.send(Message::Progress(p)); })
                        .map(|out| report_lines(&out, ru));
                    let _ = tx.send(Message::Finished(result));
                });
                ui.ctx().request_repaint();
            }
            if let Some(progress) = w.progress {
                ui.horizontal(|ui| {
                    ui.label(tr("Сравнение файлов", "Compare files"));
                    ui.add(egui::ProgressBar::new(progress).desired_width((ui.available_width() - 65.).max(30.)).desired_height(9.).corner_radius(2));
                    ui.label(format!("{:.0}%", progress * 100.));
                });
            } else if busy {
                ui.label(tr("Сбор списка файлов…", "Listing files…"));
            }
            ui.separator();
            super::widgets::report_panel(ui, |ui| {
                let scroll = egui::ScrollArea::both().id_salt("duplicate_report")
                    .max_height((ui.available_height() - if w.notice.is_empty() { 45. } else { 75. }).max(55.))
                    .auto_shrink([false, false]);
                if let Some(lines) = &w.result {
                    let rows = ui.text_style_height(&egui::TextStyle::Monospace);
                    scroll.show_rows(ui, rows, lines.len(), |ui, range| {
                        for i in range {
                            ui.add(egui::Label::new(egui::RichText::new(
                                if lines[i].is_empty() { " " } else { &lines[i] }
                            ).monospace()).wrap_mode(egui::TextWrapMode::Extend));
                        }
                    });
                } else {
                    scroll.show(ui, |ui| { ui.label(tr("Запусти проверку, чтобы увидеть отчёт.", "Run the scan to see the report.")); });
                }
            });
            ui.separator();
            if !w.notice.is_empty() {
                ui.add(egui::Label::new(&w.notice).truncate()).on_hover_text(&w.notice);
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy && w.result.is_some(), egui::Button::new(tr("Сохранить в TXT", "Save to TXT"))).clicked() {
                    w.notice = save_report(w.result.as_ref().unwrap(), &exe_dir())
                        .map_or_else(|err| err.to_string(), |path| path.display().to_string());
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
    fn groups_exact_bytes_across_categories_and_reports_all_paths() {
        let root = std::env::temp_dir().join(format!("mfrcs-duplicates-{}", std::process::id()));
        let mut fixture = vec![7; CHUNK + 1];
        for path in [r"Icons\a.dds", r"Icons\b.tga", r"Textures\c.dds"] {
            fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            fs::write(root.join(path), &fixture).unwrap();
        }
        fixture[CHUNK] = 8;
        fs::write(root.join(r"Textures\d.dds"), &fixture).unwrap();
        let scan = scan(&root, |_| {}).unwrap();
        assert_eq!(scan.files, 4);
        assert!(scan.issues.is_empty());
        assert_eq!(scan.groups.len(), 1);
        assert_eq!(scan.groups[0].paths, [r"Icons\a.dds", r"Icons\b.tga", r"Textures\c.dds"]);
        let report = save_report(&report_lines(&scan, false), &root).unwrap();
        let text = fs::read_to_string(&report).unwrap();
        assert_eq!(text, format_report(&scan, false));
        assert!(scan.groups[0].paths.iter().all(|p| text.contains(p)));
        assert!(!text.contains(r"Textures\d.dds"));
        fs::remove_file(report).unwrap();
        for path in [r"Icons\a.dds", r"Icons\b.tga", r"Textures\c.dds", r"Textures\d.dds"] {
            fs::remove_file(root.join(path)).unwrap();
        }
        fs::remove_dir(root.join("Icons")).unwrap();
        fs::remove_dir(root.join("Textures")).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    #[ignore = "requires the installed MFR Data Files"]
    fn duplicates_real_data_files_read_only() {
        let game = PathBuf::from(std::env::var_os("MFRCS_TEST_GAME").unwrap());
        let started = std::time::Instant::now();
        let out = scan(&game.join("Data Files"), |_| {}).unwrap();
        assert!(out.files > 1_000 && !out.groups.is_empty());
        let files = out.groups.iter().map(|g| g.paths.len()).sum::<usize>();
        let report = save_report(&report_lines(&out, true), &game).unwrap();
        eprintln!("{:?}: {} files, {} groups, {files} matching paths, {} issues: {}",
            started.elapsed(), out.files, out.groups.len(), out.issues.len(), report.display());
    }
}
