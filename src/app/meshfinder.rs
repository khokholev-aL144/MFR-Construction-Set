use super::i18n::tl;
use super::r3edit::CellKey;
use super::render::{masters_of, world_test_refs, Focus, RefE};
use super::ui::App;
use super::widgets as w;
use eframe::egui::{self, TextEdit, Ui};
use std::collections::HashMap;

#[derive(Default)]
pub struct MeshFinder {
    location: String,
    model: String,
    coordinates: [String; 3],
    message: Option<(String, bool)>,
    /// все ячейки загруженных файлов для выпадающего списка и поколение данных, по которому он построен
    cells: Vec<String>,
    cells_gen: Option<u64>,
    /// отчёты бета-комментариев (BetaComment.txt игры, openmw.log), какой показан, какие уже просмотрены
    reports: Vec<Report>,
    current: Option<usize>,
    seen: Vec<bool>,
    source: String,
    /// примечание к найденному отчёта (тест: что искалось не там, где сказано)
    note: String,
}

/// отчёт бета-комментария: где и что стоит, с заметкой игрока
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub time: String,
    /// файл, из которого объект (если игра его называет)
    pub plugin: String,
    pub id: String,
    pub cell: String,
    pub grid: Option<(i32, i32)>,
    pub xyz: Option<[f32; 3]>,
    pub refnum: Option<u32>,
    pub model: String,
    pub note: String,
}

impl Report {
    /// ячейка в виде, который понимает поиск: экстерьер с сеткой — «Имя (x,y)»
    fn location(&self) -> String {
        match self.grid { Some((x, y)) => format!("{} ({x},{y})", self.cell), None => self.cell.clone() }
    }
}

/// BetaComment.txt оригинальной игры (Code Patch): строки через табуляцию —
/// дата, плагин, дата плагина, пользователь, ID, ячейка, X, Y, Z, "заметка"; текст в cp1251
pub fn parse_beta_comment(bytes: &[u8]) -> Vec<Report> {
    let text = match std::str::from_utf8(bytes) { Ok(s) => s.to_string(), Err(_) => encoding_rs::WINDOWS_1251.decode(bytes).0.into_owned() };
    let mut out = vec![];
    for line in text.lines() {
        let f: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
        if f.len() < 9 || f[4].trim().is_empty() { continue; }
        let num = |s: &str| s.trim().replace(',', ".").parse::<f32>().ok();
        let xyz = match (num(f[6]), num(f[7]), num(f[8])) { (Some(x), Some(y), Some(z)) => Some([x, y, z]), _ => None };
        let cell = f[5].trim();
        let grid = cell.rsplit_once('(').and_then(|(_, t)| t.strip_suffix(')')).and_then(|g| g.split_once(',')).and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)));
        let name = if grid.is_some() { cell.rsplit_once('(').map_or(cell, |c| c.0).trim() } else { cell };
        let note = f.get(9..).map(|r| r.join(" ")).unwrap_or_default();
        out.push(Report { time: f[0].trim().into(), plugin: f[1].trim().into(), id: f[4].trim().into(), cell: name.into(), grid, xyz, refnum: None, model: String::new(),
            note: note.trim().trim_matches('"').trim().into() });
    }
    out
}

/// openmw.log: команда BetaComment пишет блок строк «Report time: … / RefID: … / Cell: … / Grid: … /
/// Coordinates: … / Model: … / Notes: …»
pub fn parse_openmw_log(text: &str) -> Vec<Report> {
    let mut out: Vec<Report> = vec![];
    let mut cur: Option<Report> = None;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        // у строк журнала есть метка «[16:03:31.847 W] »; отчёт BetaComment пишется строками с W
        let (tagged, level, body) = match line.strip_prefix('[').and_then(|r| r.split_once("] ")).filter(|(t, _)| t.starts_with(|c: char| c.is_ascii_digit())) {
            Some((t, b)) => (true, t.rsplit(' ').next().unwrap_or(""), b),
            None => match line.strip_prefix('[').and_then(|r| r.strip_suffix(']')).filter(|t| t.starts_with(|c: char| c.is_ascii_digit())) {
                Some(t) => (true, t.rsplit(' ').next().unwrap_or(""), ""),
                None => (false, "", line),
            },
        };
        if let Some(t) = body.strip_prefix("Report time:") {
            if let Some(r) = cur.take() { if !r.id.is_empty() { out.push(r); } }
            cur = Some(Report { time: t.trim().into(), ..Default::default() });
            continue;
        }
        // отчёт кончается пустой строкой или записью журнала другого уровня
        if cur.is_some() && ((tagged && level != "W") || body.trim().is_empty()) {
            if let Some(r) = cur.take() { if !r.id.is_empty() { out.push(r); } }
            continue;
        }
        let Some(r) = cur.as_mut() else { continue };
        let Some((key, val)) = body.split_once(':') else { continue };
        let val = val.trim();
        match key.trim() {
            "Content file" => r.plugin = val.split_once('[').and_then(|(_, t)| t.strip_suffix(']')).filter(|n| *n != "None").unwrap_or("").into(),
            "RefNum" => r.refnum = val.parse().ok(),
            "RefID" => r.id = val.trim_matches('"').into(),
            "Cell" => r.cell = val.into(),
            "Grid" => { let g: Vec<i32> = val.split_whitespace().filter_map(|s| s.parse().ok()).collect(); if g.len() == 2 { r.grid = Some((g[0], g[1])); } }
            "Coordinates" => { let c: Vec<f32> = val.split_whitespace().filter_map(|s| s.parse().ok()).collect(); if c.len() == 3 { r.xyz = Some([c[0], c[1], c[2]]); } }
            "Model" => r.model = val.into(),
            "Notes" => { if !r.note.is_empty() { r.note.push_str("; "); } r.note.push_str(val); }
            _ => {}
        }
    }
    if let Some(r) = cur.take() { if !r.id.is_empty() { out.push(r); } }
    out
}

/// где обычно лежат отчёты: BetaComment.txt — рядом с редактором (и с игрой), openmw.log — в «Мои документы\My Games\OpenMW»
fn report_files(game: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut v = vec![];
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) { v.push(dir.join("BetaComment.txt")); }
    v.push(game.join("BetaComment.txt"));
    if let Some(home) = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from) {
        for docs in [home.join("Documents"), home.join("OneDrive").join("Documents"), home.join("OneDrive").join("Документы"), home.join("Мои документы")] {
            v.push(docs.join("My Games").join("OpenMW").join("openmw.log"));
        }
    }
    v.dedup();
    v
}

/// одинаковые отчёты (тот же файл, прочитанный дважды) оставляются один раз, порядок сохраняется
fn unique_reports(all: Vec<Report>) -> Vec<Report> {
    let mut seen = std::collections::HashSet::new();
    all.into_iter().filter(|r| seen.insert(format!("{}\u{1}{}\u{1}{}\u{1}{:?}\u{1}{}", r.time, r.id, r.cell, r.xyz, r.note))).collect()
}

fn read_reports(path: &std::path::Path) -> Result<Vec<Report>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let log = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("log")) || bytes.windows(12).any(|w| w == b"Report time:");
    Ok(if log { parse_openmw_log(&String::from_utf8_lossy(&bytes)) } else { parse_beta_comment(&bytes) })
}

/// подпись ячейки в списке: интерьер по имени, экстерьер «Имя (x,y)» — поиск понимает оба вида
fn cell_choice(name: &str, grid: &str, interior: bool) -> String {
    if interior { name.to_string() } else { format!("{name} ({})", grid.replace(' ', "")) }
}

fn exterior_grid(location: &str) -> Option<String> {
    let grid = if let Some((_, tail)) = location.rsplit_once('(') {
        tail.strip_suffix(')')?
    } else {
        location
    };
    let (x, y) = grid.split_once(',')?;
    Some(format!("{},{}", x.trim().parse::<i32>().ok()?, y.trim().parse::<i32>().ok()?))
}

fn coordinates(fields: &[String; 3]) -> Option<[f32; 3]> {
    let mut result = [0.0f32; 3];
    for (out, field) in result.iter_mut().zip(fields) {
        *out = field.trim().replace(',', ".").parse().ok()?;
        if !out.is_finite() { return None; }
    }
    Some(result)
}

fn nif_path(path: &str) -> String {
    let path = path.trim().replace('/', "\\").to_lowercase();
    path.strip_prefix("meshes\\").unwrap_or(&path).to_string()
}

fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| (f64::from(x) - f64::from(y)).powi(2)).sum()
}

impl App {
    /// поиск по отчёту: сначала в названной ячейке; если её нет или объекта в ней нет — по всем ячейкам
    /// (экстерьер — по сетке из координат), с примечанием, где он нашёлся
    fn find_report_mesh(&self, location: &str, model: &str, xyz: [f32; 3]) -> Result<(CellKey, RefE, f64, Option<&'static str>), &'static str> {
        let first = if location.trim().is_empty() { Err("Cell not found") } else { self.find_placed_mesh(location, model, xyz) };
        let err = match first { Ok((k, r, d)) => return Ok((k, r, d, None)), Err(e) => e };
        let groups = self.cell_groups();
        let (gx, gy) = ((xyz[0] / 8192.0).floor() as i32, (xyz[1] / 8192.0).floor() as i32);
        let mut keys: Vec<CellKey> = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| CellKey::Ext(format!("{},{}", gx + dx, gy + dy)))).filter(|k| groups.contains_key(k)).collect();
        keys.extend(groups.keys().filter(|k| matches!(k, CellKey::Int(_))).cloned());
        let (_, best) = self.search_cells(&groups, keys, model, xyz);
        match best {
            // координаты отчёта совпадают с объектом (до 2 клеток): это он, просто ячейка названа иначе
            Some((k, r, d)) if d.sqrt() <= 256.0 => Ok((k, r, d, Some(if err == "Cell not found" { "The cell from the report was not found; the object was found by its coordinates in another cell." } else { "The object is not in the cell from the report; it was found by its coordinates in another cell." }))),
            _ => Err(err),
        }
    }

    fn search_cells(&self, groups: &HashMap<CellKey, Vec<(usize, usize)>>, keys: Vec<CellKey>, model: &str, xyz: [f32; 3]) -> (bool, Option<(CellKey, RefE, f64)>) {
        let origins = self.files.iter().map(|f| (f.name().to_lowercase(), masters_of(f))).collect::<Vec<_>>();
        let mut found_cell = false;
        let mut best: Option<(CellKey, RefE, f64)> = None;
        let model_id = model.to_lowercase();
        let model_path = nif_path(model);
        let search_path = model_path.ends_with(".nif");
        let mut match_cache = HashMap::new();
        for key in keys {
            if self.r3_cell_winner(&key).is_none() { continue; }
            let Some(group) = groups.get(&key) else { continue };
            found_cell = true;
            for reference in world_test_refs(&self.files, group, &origins) {
                let id = reference.id.to_lowercase();
                let matches = *match_cache.entry(id.clone()).or_insert_with(|| {
                    if id != model_id && !search_path { return false; }
                    self.r3_base_info(&id).is_some_and(|base| id == model_id || base.model.is_some_and(|path| {
                        let path = nif_path(&path);
                        path == model_path || !model_path.contains('\\') && path.rsplit('\\').next() == Some(&model_path)
                    }))
                });
                if !matches || !reference.pos.iter().all(|n| n.is_finite()) { continue; }
                let distance = distance_squared(reference.pos, xyz);
                if best.as_ref().is_none_or(|(_, previous, d)| {
                    (distance, &reference.owner, reference.num) < (*d, &previous.owner, previous.num)
                }) {
                    best = Some((key.clone(), reference, distance));
                }
            }
        }
        (found_cell, best)
    }

    fn find_placed_mesh(
        &self, location: &str, model: &str, xyz: [f32; 3],
    ) -> Result<(CellKey, RefE, f64), &'static str> {
        let groups = self.cell_groups();
        let loc = location.to_lowercase();
        let interior = CellKey::Int(loc.clone());
        let keys = if groups.contains_key(&interior) {
            vec![interior]
        } else if let Some(grid) = exterior_grid(&loc) {
            vec![CellKey::Ext(grid)]
        } else {
            groups.iter().filter_map(|(key, group)| {
                let CellKey::Ext(_) = key else { return None };
                let &(f, r) = group.last()?;
                let record = &self.files[f].recs[r];
                let name = if record.id.is_empty() { self.cell_title(f, r) } else { record.id.clone() };
                (name.to_lowercase() == loc).then(|| key.clone())
            }).collect()
        };
        let (found_cell, best) = self.search_cells(&groups, keys, model, xyz);
        best.ok_or(if found_cell { "No matching placed object in this location." } else { "Cell not found" })
    }

    /// поиск по полям окна; если ячейка из отчёта не нашлась или объекта в ней нет — по координатам в других ячейках
    fn mesh_finder_search(&mut self, ui: &Ui, finder: &mut MeshFinder) {
        let location = finder.location.trim();
        let model = finder.model.trim();
        let result = if model.is_empty() || location.is_empty() && finder.note.is_empty() && finder.current.is_none() {
            Err("Enter a cell and an object ID or NIF path.")
        } else if let Some(xyz) = coordinates(&finder.coordinates) {
            self.find_report_mesh(location, model, xyz)
        } else {
            Err("Enter valid X, Y and Z coordinates.")
        };
        finder.message = Some(match result {
            Ok((key, reference, distance, warn)) => {
                let [x, y, z] = reference.pos;
                let mut summary = format!(
                    "{} · {} · ({x:.3}, {y:.3}, {z:.3})\n{}: {:.3}",
                    self.cell_display(&key), reference.id, tl("Distance from entered coordinates"), distance.sqrt()
                );
                if !finder.note.is_empty() { summary = format!("{}: {}\n{summary}", tl("Note"), finder.note); }
                if let Some(w) = warn { summary = format!("{}\n{summary}", tl(w)); }
                self.goto_object(&key, Focus::Obj(reference.owner, reference.num));
                self.focus_render_window(ui.ctx());
                (summary, warn.is_some())
            }
            Err(error) => {
                let mut m = tl(error).to_string();
                if !finder.note.is_empty() { m = format!("{m}\n{}: {}", tl("Note"), finder.note); }
                (m, true)
            }
        });
    }

    pub(super) fn mesh_finder_dialog(&mut self, ui: &mut Ui, finder: &mut MeshFinder) -> bool {
        let mut close = false;
        egui::Frame::NONE.inner_margin(14.0).show(ui, |ui| {
            let width = ui.available_width();
            let mut changed = false;
            if finder.cells_gen != Some(self.gen) {
                self.ensure_cv_rows();
                let mut cells: Vec<String> = self.cv_rows.iter()
                    .map(|row| cell_choice(&row.name, &row.grid, self.files[row.f].recs[row.r].extra.is_empty()))
                    .collect();
                cells.sort_by_key(|c| c.to_lowercase());
                cells.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
                finder.cells = cells;
                finder.cells_gen = Some(self.gen);
            }
            // отчёты бета-комментариев: из игры (BetaComment.txt) и из OpenMW (openmw.log), по очереди
            let mut pick: Option<usize> = None;
            ui.spacing_mut().button_padding = egui::vec2(10.0, 4.0);
            let group_width = width - 8.0;
            ui.group(|ui| {
            ui.set_width(group_width - 12.0);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            ui.strong(tl("Beta comment reports:").trim_end_matches(':'));
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                let files = report_files(&self.assets.game);
                if ui.button(tl("Load BetaComment.txt and openmw.log")).clicked() {
                    let mut all = vec![];
                    let mut used = vec![];
                    // «Документы» и «Мои документы» бывают одной папкой: один файл читается один раз
                    let mut real = std::collections::HashSet::new();
                    for p in files.iter().filter(|p| p.is_file()) {
                        if !real.insert(p.canonicalize().unwrap_or_else(|_| p.clone())) { continue; }
                        if let Ok(r) = read_reports(p) { if !r.is_empty() { used.push(format!("{} ({})", p.display(), r.len())); all.extend(r); } }
                    }
                    all = unique_reports(all);
                    finder.source = if used.is_empty() { tl("No reports found next to the editor or in Documents\\My Games\\OpenMW.").to_string() } else { used.join("; ") };
                    finder.seen = vec![false; all.len()];
                    finder.reports = all;
                    finder.current = None;
                    if !finder.reports.is_empty() { pick = Some(0); }
                }
                if ui.button(tl("Open report file…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("BetaComment / openmw.log", &["txt", "log"]).pick_file() {
                        match read_reports(&p) {
                            Ok(r) => {
                                finder.source = format!("{} ({})", p.display(), r.len());
                                finder.seen = vec![false; r.len()];
                                finder.reports = r;
                                finder.current = None;
                                if !finder.reports.is_empty() { pick = Some(0); }
                            }
                            Err(e) => finder.source = e,
                        }
                    }
                }
            });
            if !finder.source.is_empty() { ui.label(egui::RichText::new(&finder.source).weak()); }
            if !finder.reports.is_empty() {
                let n = finder.reports.len();
                ui.add_space(2.0);
                egui::Frame::NONE.fill(ui.visuals().extreme_bg_color).stroke(ui.visuals().widgets.noninteractive.bg_stroke).inner_margin(6.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("mf_reports").max_height(150.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for (i, r) in finder.reports.iter().enumerate() {
                        let mark = if finder.seen.get(i).copied().unwrap_or(false) { "✔" } else { "•" };
                        let text = format!("{mark} {}. {} · {} · {}", i + 1, r.location(), r.id, if r.note.is_empty() { "—" } else { &r.note });
                        // строка во всю ширину, текст слева в одну строку (длинный обрезается, полностью — в подсказке)
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::click());
                        let selected = finder.current == Some(i);
                        let vis = ui.style().interact_selectable(&resp, selected);
                        if selected || resp.hovered() { ui.painter().rect_filled(rect, 2.0, vis.weak_bg_fill); }
                        let galley = egui::WidgetText::from(text.as_str()).into_galley(ui, Some(egui::TextWrapMode::Truncate), rect.width() - 12.0, egui::TextStyle::Body);
                        ui.painter().galley(egui::pos2(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0), galley, vis.text_color());
                        if resp.on_hover_text(format!("{text}\n{}  {}", r.time, r.plugin)).clicked() { pick = Some(i); }
                    }
                });
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let cur = finder.current;
                    if ui.add_enabled(cur.is_some_and(|c| c > 0), egui::Button::new(tl("◀ Previous report"))).clicked() { pick = cur.map(|c| c - 1); }
                    if ui.add_enabled(cur.is_none_or(|c| c + 1 < n), egui::Button::new(tl("Next report ▶"))).clicked() { pick = Some(cur.map_or(0, |c| c + 1)); }
                    let left = finder.seen.iter().filter(|s| !**s).count();
                    ui.add_space(8.0);
                    ui.label(format!("{} {} / {n}; {} {left}", tl("Report"), cur.map_or(0, |c| c + 1), tl("not viewed:")));
                });
            }
            });
            ui.add_space(14.0);
            if let Some(i) = pick.filter(|&i| i < finder.reports.len()) {
                let r = finder.reports[i].clone();
                finder.current = Some(i);
                if let Some(s) = finder.seen.get_mut(i) { *s = true; }
                finder.location = r.location();
                finder.model = r.id.clone();
                finder.coordinates = match r.xyz { Some(c) => c.map(|v| format!("{v}")), None => Default::default() };
                finder.note = r.note.clone();
                self.mesh_finder_search(ui, finder);
            }
            // ячейку можно вписать или выбрать из списка всех ячеек; в списке есть свой фильтр по названию
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(tl("Cell name or exterior grid"));
            changed |= w::id_combo_input(ui, &mut finder.location, &finder.cells, width - 8.0, "mesh_finder_cell", None);
            ui.add_space(10.0);
            ui.label(tl("Object ID or NIF path"));
            changed |= w::sunken(ui, TextEdit::singleline(&mut finder.model).desired_width(width - 8.0)).changed();
            ui.add_space(10.0);
            ui.label(tl("World coordinates"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let axis_width = ((width - 100.0) / 3.0).max(38.0);
                for (axis, coordinate) in ["X", "Y", "Z"].into_iter().zip(&mut finder.coordinates) {
                    ui.label(axis);
                    changed |= w::sunken(ui, TextEdit::singleline(coordinate).desired_width(axis_width)).changed();
                    if axis != "Z" { ui.add_space(5.0); }
                }
            });
            if changed { finder.message = None; }
            ui.add_space(16.0);
            let mut search = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                search = ui.button(tl("Show in Render Window")).clicked();
                close = ui.button(tl("Close")).clicked();
            });
            if search { finder.note.clear(); self.mesh_finder_search(ui, finder); }
            if let Some((message, error)) = &finder.message {
                ui.add_space(14.0);
                egui::Frame::NONE.fill(ui.visuals().faint_bg_color).stroke(ui.visuals().widgets.noninteractive.bg_stroke).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.set_width(group_width - 20.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if *error { ui.colored_label(ui.visuals().error_fg_color, message); }
                    else { ui.label(message); }
                });
            }
        });
        close
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// MFRCS_OMW_LOG=путь — разбор настоящего openmw.log
    #[test]
    #[ignore]
    fn reads_real_openmw_log() {
        let Some(p) = std::env::var_os("MFRCS_OMW_LOG") else { return };
        let r = read_reports(std::path::Path::new(&p)).unwrap();
        for x in &r { println!("{} | {} | {:?} | {}", x.location(), x.id, x.xyz, x.note); }
        assert!(!r.is_empty());
    }

    #[test]
    fn reads_beta_comment_lines_of_both_engines() {
        let mut bytes = b"12/15/2026 (16:02)\t\t\tVladik\tbs_tome_oghma_infinium\tOblivion, Apocrypha\t6188\t8569\t451\t\"".to_vec();
        bytes.extend(encoding_rs::WINDOWS_1251.encode("пример для нового конструктора").0.iter());
        bytes.extend(b"\"\t\r\n12/15/2026 (16:05)\tMFR.esm\t\tVladik\tex_hut\tMaar Gan (-3,12)\t-19824\t99870,5\t2047\t\"hole\"\t\r\n\r\n");
        let r = parse_beta_comment(&bytes);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].id, "bs_tome_oghma_infinium");
        assert_eq!(r[0].location(), "Oblivion, Apocrypha");
        assert_eq!(r[0].xyz, Some([6188., 8569., 451.]));
        assert_eq!(r[0].note, "пример для нового конструктора");
        assert_eq!((r[1].plugin.as_str(), r[1].location().as_str(), r[1].xyz), ("MFR.esm", "Maar Gan (-3,12)", Some([-19824., 99870.5, 2047.])));

        let log = "[16:10:01.123 I] Loading cell\n[16:10:02.000 W] \nReport time: 2026.12.15 13:10:02 UTC\nContent file: 1 [MFR.esm]\nRefNum: 5321\nRefID: \"ex_hut\"\nMemory address: 0x1\nCell: Maar Gan\nGrid: -3 12\nCoordinates: -19824 99870 2047\nModel: meshes\\x\\ex_hut.nif\n  (archive)\nScript: [None]\nNotes: hole in wall\n[16:11:00.000 I] next\nReport time: x\nContent file: [None]\nRefID: bs_book\nCell: Vivec, Arena\nCoordinates: 1 2 3\n";
        let r = parse_openmw_log(log);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].id.as_str(), r[0].plugin.as_str(), r[0].refnum), ("ex_hut", "MFR.esm", Some(5321)));
        assert_eq!(r[0].location(), "Maar Gan (-3,12)");
        assert_eq!(r[0].model, "meshes\\x\\ex_hut.nif");
        assert_eq!(r[0].note, "hole in wall");
        assert_eq!((r[1].plugin.as_str(), r[1].location().as_str(), r[1].xyz), ("", "Vivec, Arena", Some([1., 2., 3.])));

        // настоящий openmw.log 0.52: у каждой строки отчёта метка времени с уровнем W
        let log = "[16:03:20.754 I] Playing \"music/explore/mx_explore_4.mp3\"\r\n[16:03:31.847 W] \r\n[16:03:31.847 W] Report time: 2026.12.15 13:03:31 UTC\r\n[16:03:31.847 W] Content file: 1 [Morrowind.esm]\r\n[16:03:31.847 W] RefNum: 331661\r\n[16:03:31.847 W] RefID: \"com_basket_arille's\"\r\n[16:03:31.847 W] Memory address: 0000023D5241AED0\r\n[16:03:31.847 W] Cell: Seyda Neen, Arrille's Tradehouse\r\n[16:03:31.847 W] Coordinates: 82.079 -143.233 174.183\r\n[16:03:31.847 W] Model: meshes/o/contain_com_basket_01.nif\r\n[16:03:31.847 W] (DIR: E:\\Data Files)\r\n[16:03:31.847 W] Bound textures: \r\n[16:03:31.847 W]     diffuseMap: textures/tx_straw_woven.dds\r\n[16:03:31.847 W] Notes: пример для нового конструктора\r\n[16:03:31.847 W] \r\n[16:03:35.419 W] \r\n[16:03:35.419 W] Report time: 2026.12.15 13:03:35 UTC\r\n[16:03:35.419 W] RefID: \"misc_com_redware_pitcher\"\r\n[16:03:35.419 W] Cell: Seyda Neen, Arrille's Tradehouse\r\n[16:03:35.419 W] Coordinates: 81.7583 -373.27 198.418\r\n[16:03:35.419 W] Notes: пример3\r\n[16:03:42.230 I] Saving shader settings file\r\n";
        let r = parse_openmw_log(log);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].id.as_str(), r[0].plugin.as_str(), r[0].refnum, r[0].location().as_str()), ("com_basket_arille's", "Morrowind.esm", Some(331661), "Seyda Neen, Arrille's Tradehouse"));
        assert_eq!((r[0].xyz, r[0].model.as_str(), r[0].note.as_str()), (Some([82.079, -143.233, 174.183]), "meshes/o/contain_com_basket_01.nif", "пример для нового конструктора"));
        assert_eq!((r[1].id.as_str(), r[1].note.as_str()), ("misc_com_redware_pitcher", "пример3"));
        let twice: Vec<Report> = r.iter().chain(r.iter()).cloned().collect();
        assert_eq!(unique_reports(twice), r);
    }

    #[test]
    fn finds_nearest_instance_in_three_dimensions_and_accepts_report_grid() {
        let mut app = super::super::audit_tests::app();
        app.insert_value(*b"STAT", json!({
            "type": "Static", "flags": "", "id": "redoran_hut", "mesh": "r\\hut.nif"
        })).unwrap();
        let reference = |number, z| json!({
            "id": "redoran_hut", "mast_index": 0, "refr_index": number, "temporary": false,
            "translation": [-19824., 99870., z], "rotation": [0., 0., 0.],
        });
        let (file, record) = app.insert_value(*b"CELL", json!({
            "type": "Cell", "flags": "", "name": "Maar Gan", "data": {"flags": "", "grid": [-3, 12]},
            "references": [reference(1, 2000.), reference(2, 2047.), reference(3, 2150.)]
        })).unwrap();
        for model in ["REDORAN_HUT", "Meshes/r/hut.nif"] {
            let (cell, result, distance) = app.find_placed_mesh("Maar Gan (-3,12)", model, [-19824., 99870., 2047.]).unwrap();
            assert_eq!(cell, CellKey::Ext("-3,12".into()));
            assert_eq!(result.num, 2);
            assert_eq!(distance, 0.0);
            app.goto_object(&cell, Focus::Obj(result.owner, result.num));
            assert_eq!(app.cv_sel, Some((file, record)));
            assert!(matches!(app.r3.focus, Some(Focus::Obj(_, 2))));
        }
        assert!(app.find_placed_mesh("Maar Gan", "different_hut", [-19824., 99870., 2047.]).is_err());
        // the cell list offers every loaded cell in a form the search accepts
        app.insert_value(*b"CELL", json!({
            "type": "Cell", "flags": "", "name": "Balmora, Guild of Mages", "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
            "references": []
        })).unwrap();
        let mut finder = MeshFinder::default();
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| { app.mesh_finder_dialog(ui, &mut finder); });
        });
        assert_eq!(finder.cells, vec!["Balmora, Guild of Mages".to_string(), "Maar Gan (-3,12)".to_string()]);
        assert_eq!(cell_choice("Maar Gan", "-3, 12", false), "Maar Gan (-3,12)");
        let (cell, ..) = app.find_placed_mesh(&finder.cells[1], "redoran_hut", [0.; 3]).unwrap();
        assert_eq!(cell, CellKey::Ext("-3,12".into()));
        assert_eq!(coordinates(&["-2,5".into(), "0".into(), "1.25".into()]), Some([-2.5, 0., 1.25]));
        assert!(coordinates(&["NaN".into(), "0".into(), "1".into()]).is_none());
        // неверное имя ячейки или его нет: объект ищется по координатам, ответ предупреждает
        for wrong in ["Nowhere", "", "Balmora, Guild of Mages"] {
            let (cell, r, _, warn) = app.find_report_mesh(wrong, "redoran_hut", [-19824., 99870., 2047.]).unwrap();
            assert_eq!((cell, r.num), (CellKey::Ext("-3,12".into()), 2));
            assert!(warn.is_some());
        }
        assert!(app.find_report_mesh("Maar Gan (-3,12)", "redoran_hut", [-19824., 99870., 2047.]).unwrap().3.is_none());
        assert!(app.find_report_mesh("Nowhere", "redoran_hut", [0., 0., 0.]).is_err());
    }
}

