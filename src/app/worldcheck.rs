use super::assets::Assets;
use super::i18n::tl;
use super::r3edit::{rec_cell_key, CellKey};
use super::render::{le_u32, masters_of, subs, text, world_test_refs, Focus, MState};
use super::ui::{App, Kind};
use eframe::egui::{self, Ui};
use mfrcs::pgrid::PGrid;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

type Record = (usize, usize);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum CheckScope {
    #[default]
    All,
    Active,
}

impl CheckScope {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "All loaded files",
            Self::Active => "Active file only",
        }
    }

    fn includes(self, file: usize, active: Option<usize>) -> bool {
        self == Self::All || active == Some(file)
    }

    pub(super) fn selector(self, ui: &mut Ui, active: Option<usize>) -> Self {
        let mut scope = if active.is_some() { self } else { Self::All };
        ui.horizontal_wrapped(|ui| {
            ui.label(tl("Check scope:"));
            ui.radio_value(&mut scope, Self::All, tl(Self::All.label()));
            ui.add_enabled_ui(active.is_some(), |ui| {
                ui.radio_value(&mut scope, Self::Active, tl(Self::Active.label()));
            });
        });
        scope
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Check {
    Models,
    Doors,
    Interiors,
    North,
    Land,
    PathGrids,
    Cells,
    InteriorCells,
}

impl Check {
    pub(super) const ALL: [Self; 8] = [
        Self::Models,
        Self::Doors,
        Self::Interiors,
        Self::North,
        Self::Land,
        Self::PathGrids,
        Self::Cells,
        Self::InteriorCells,
    ];
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Models => "Test Models",
            Self::Doors => "Non-teleporting Doors",
            Self::Interiors => "Non-teleporting Interiors",
            Self::North => "Non-north Interiors",
            Self::Land => "Test All Land",
            Self::PathGrids => "Test / Fix All PathGrids",
            Self::Cells => "Test All Cells",
            Self::InteriorCells => "Test Interior Cells",
        }
    }

    fn scope(self) -> &'static str {
        match self {
            Self::Models => "Loads referenced meshes and checks for renderable geometry and missing textures.",
            Self::Doors => "Lists exterior doors without a teleport destination.",
            Self::Interiors => {
                "Lists interiors with no incoming or outgoing teleport to a different cell."
            }
            Self::North => "Lists interiors without a placed NorthMarker.",
            Self::Land => "Compares heights along shared exterior terrain borders.",
            Self::PathGrids => "Checks path grid connectivity and previews point repairs.",
            Self::Cells => "Loads every cell in Render Window and redraws it from several angles.",
            Self::InteriorCells => {
                "Loads interior cells in Render Window and redraws them from several angles."
            }
        }
    }

    fn cells(self) -> bool {
        matches!(self, Self::Cells | Self::InteriorCells)
    }
}

struct Row {
    subject: String,
    detail: String,
    cell: Option<Record>,
    object: Option<Record>,
    instance: Option<(String, u32)>,
}
struct Repair {
    record: Record,
    value: Value,
}
struct Cell {
    location: Record,
    key: CellKey,
    name: String,
    group: Vec<Record>,
}

pub struct WorldCheck {
    mode: Check,
    scope: CheckScope,
    generation: u64,
    active: Option<usize>,
    records: Vec<Record>,
    cells: Vec<Cell>,
    interior_targets: Vec<usize>,
    cell_map: HashMap<CellKey, Record>,
    origins: Vec<(String, Vec<String>)>,
    land: HashMap<(i32, i32), Record>,
    doors: HashSet<String>,
    bases: HashSet<String>,
    links: HashSet<CellKey>,
    model_results: HashMap<String, Option<String>>,
    textures: HashMap<String, bool>,
    assets: Option<Assets>,
    rows: Vec<Row>,
    repairs: Vec<Repair>,
    at: usize,
    started: bool,
    ran: bool,
    playing: bool,
    camera_pass: u8,
    changed_note: String,
    files: Vec<String>,
    report_note: String,
    point_notes: Vec<(String, Vec<String>)>,
}

fn xy(s: &str) -> Option<(i32, i32)> {
    let (a, b) = s.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn seam(a: &[f32], b: &[f32], east: bool) -> f32 {
    (0..65)
        .map(|p| {
            if east {
                (a[p * 65 + 64] - b[p * 65]).abs()
            } else {
                (a[64 * 65 + p] - b[p]).abs()
            }
        })
        .fold(0.0, f32::max)
}

impl WorldCheck {
    fn idle(app: &App, mode: Check, scope: CheckScope) -> Self {
        Self {
            mode,
            scope,
            generation: app.gen,
            active: app.active,
            records: Vec::new(),
            cells: Vec::new(),
            interior_targets: Vec::new(),
            cell_map: HashMap::new(),
            origins: Vec::new(),
            land: HashMap::new(),
            doors: HashSet::new(),
            bases: HashSet::new(),
            links: HashSet::new(),
            model_results: HashMap::new(),
            textures: HashMap::new(),
            assets: None,
            rows: Vec::new(),
            repairs: Vec::new(),
            at: 0,
            started: false,
            ran: false,
            playing: false,
            camera_pass: 0,
            changed_note: String::new(),
            files: Vec::new(),
            report_note: String::new(),
            point_notes: Vec::new(),
        }
    }

    fn new(app: &App, mode: Check, scope: CheckScope) -> Self {
        let winners = |tag: &[u8; 4]| {
            app.by_type
                .get(tag)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&(f, r)| !app.files[f].recs[r].deleted())
        };
        let land: HashMap<_, _> = winners(b"LAND")
            .filter_map(|(f, r)| Some((xy(&app.files[f].recs[r].extra)?, (f, r))))
            .collect();
        let mut cells = Vec::new();
        if matches!(mode, Check::Doors | Check::Interiors | Check::North) || mode.cells() {
            cells = app
                .cell_groups()
                .into_iter()
                .filter_map(|(key, group)| {
                    let location = *group.last()?;
                    if app.files[location.0].recs[location.1].deleted() {
                        return None;
                    }
                    if mode == Check::North || mode == Check::InteriorCells {
                        if !matches!(key, CellKey::Int(_)) {
                            return None;
                        }
                    }
                    if mode != Check::Interiors
                        && !group.iter().any(|&(f, r)| {
                            scope.includes(f, app.active) && !app.files[f].recs[r].deleted()
                        })
                    {
                        return None;
                    }
                    let rec = &app.files[location.0].recs[location.1];
                    let name = match &key {
                        CellKey::Int(_) => rec.id.clone(),
                        CellKey::Ext(grid) => {
                            let name = if rec.id.is_empty() {
                                app.cell_title(location.0, location.1)
                            } else {
                                rec.id.clone()
                            };
                            format!("{name} ({})", grid.replace(',', ", "))
                        }
                    };
                    Some(Cell {
                        location,
                        key,
                        name,
                        group,
                    })
                })
                .collect();
            cells.sort_by_cached_key(|c| c.name.to_lowercase());
        }
        let cell_map = if matches!(mode, Check::PathGrids | Check::Land) {
            winners(b"CELL")
                .filter_map(|(f, r)| Some((rec_cell_key(&app.files[f], r)?, (f, r))))
                .collect()
        } else {
            cells.iter().map(|c| (c.key.clone(), c.location)).collect()
        };
        let interior_targets = if mode == Check::Interiors {
            cells
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    matches!(c.key, CellKey::Int(_))
                        && c.group.iter().any(|&(f, r)| {
                            scope.includes(f, app.active) && !app.files[f].recs[r].deleted()
                        })
                })
                .map(|(i, _)| i)
                .collect()
        } else {
            Vec::new()
        };
        let mut records: Vec<Record> = match mode {
            Check::Land => land.values().copied().collect(),
            Check::PathGrids => winners(b"PGRD").collect(),
            Check::Models => app
                .by_type
                .iter()
                .filter(|(tag, _)| {
                    !matches!(
                        *tag,
                        b"CELL" | b"LAND" | b"PGRD" | b"INFO" | b"DIAL" | b"SCPT"
                    )
                })
                .flat_map(|(_, records)| records.iter().copied())
                .filter(|&(f, r)| !app.files[f].recs[r].deleted())
                .collect(),
            _ => Vec::new(),
        };
        records.retain(|&(f, _)| scope.includes(f, app.active));
        records.sort_unstable();
        let doors = winners(b"DOOR")
            .map(|(f, r)| app.files[f].recs[r].id.to_lowercase())
            .collect();
        let bases = if mode.cells() {
            app.win
                .keys()
                .filter(|(kind, _)| {
                    matches!(
                        kind.as_str(),
                        "STAT"
                            | "DOOR"
                            | "ACTI"
                            | "CONT"
                            | "CREA"
                            | "NPC_"
                            | "LIGH"
                            | "MISC"
                            | "WEAP"
                            | "ARMO"
                            | "CLOT"
                            | "BOOK"
                            | "INGR"
                            | "ALCH"
                            | "APPA"
                            | "LOCK"
                            | "PROB"
                            | "REPA"
                            | "LEVI"
                            | "LEVC"
                    )
                })
                .map(|(_, id)| id.clone())
                .collect()
        } else {
            HashSet::new()
        };
        let origins = app
            .files
            .iter()
            .map(|f| (f.name().to_lowercase(), masters_of(f)))
            .collect();
        Self {
            records,
            cells,
            interior_targets,
            cell_map,
            origins,
            land,
            doors,
            bases,
            assets: (mode == Check::Models).then(|| Assets::with_paths(app.assets.game.clone(), app.assets.paths.clone())),
            started: true,
            ran: true,
            files: app.files.iter().map(|f| f.name()).collect(),
            ..Self::idle(app, mode, scope)
        }
    }

    fn total(&self) -> usize {
        match self.mode {
            Check::Models | Check::Land | Check::PathGrids => self.records.len(),
            Check::Interiors => self.cells.len() + self.interior_targets.len(),
            _ => self.cells.len(),
        }
    }

    fn check_record(&mut self, app: &App, (f, r): Record) {
        let file = &app.files[f];
        let rec = &file.recs[r];
        if self.mode == Check::Models {
            let Some((_, raw)) = subs(file.raw(r))
                .into_iter()
                .find(|(tag, _)| tag == b"MODL")
            else {
                return;
            };
            let mesh = text(file.enc, raw);
            if mesh.trim().is_empty() {
                return;
            }
            let assets = self.assets.as_mut().unwrap();
            let textures = &mut self.textures;
            let reason = self
                .model_results
                .entry(mesh.to_lowercase())
                .or_insert_with(|| {
                    let Some(bytes) = assets.read("Meshes", &mesh) else {
                        return Some(tl("Model file not found").to_string());
                    };
                    match super::nifview::extract(&bytes, true) {
                        Err(e) => Some(e),
                        Ok(parts) if parts.is_empty() => {
                            Some(tl("Model has no renderable geometry").to_string())
                        }
                        _ => {
                            let lost = super::resource_search::missing_textures(&bytes, assets, textures);
                            (!lost.is_empty()).then(|| format!("{} {}", tl("Textures not found:"), lost.join(", ")))
                        }
                    }
                });
            if let Some(reason) = reason {
                self.rows.push(Row {
                    subject: rec.id.clone(),
                    detail: format!("{mesh} · {reason}"),
                    cell: None,
                    object: Some((f, r)),
                    instance: None,
                });
            }
        } else if self.mode == Check::Land {
            let Some((x, y)) = xy(&rec.extra) else { return };
            let cell = self.cell_map.get(&CellKey::Ext(rec.extra.clone())).copied();
            if let Some(a) = super::landedit::decode_heights(file.raw(r))
                .filter(|h| h.iter().all(|v| v.is_finite()))
            {
                for (other, east, forward) in [
                    (x.checked_add(1).map(|x| (x, y)), true, true),
                    (y.checked_add(1).map(|y| (x, y)), false, true),
                    (x.checked_sub(1).map(|x| (x, y)), true, false),
                    (y.checked_sub(1).map(|y| (x, y)), false, false),
                ] {
                    let Some((nx, ny)) = other else { continue };
                    let Some(&(of, or)) = self.land.get(&(nx, ny)) else {
                        continue;
                    };
                    // A backward edge is needed when its other cell is outside the chosen scope.
                    if !forward && self.scope.includes(of, self.active) {
                        continue;
                    }
                    let Some(b) = super::landedit::decode_heights(app.files[of].raw(or))
                        .filter(|h| h.iter().all(|v| v.is_finite()))
                    else {
                        continue;
                    };
                    let delta = if forward {
                        seam(&a, &b, east)
                    } else {
                        seam(&b, &a, east)
                    };
                    if delta > 0.01 {
                        self.rows.push(Row {
                            subject: format!("({x}, {y}) ↔ ({nx}, {ny})"),
                            detail: format!("{} · Δ {delta:.2}", tl("Uneven terrain border")),
                            cell,
                            object: None,
                            instance: None,
                        });
                    }
                }
            } else if subs(file.raw(r)).iter().any(|(tag, _)| tag == b"VHGT") {
                self.rows.push(Row {
                    subject: format!("({x}, {y})"),
                    detail: tl("Invalid terrain heights").to_string(),
                    cell,
                    object: None,
                    instance: None,
                });
            }
        } else {
            self.check_pathgrid(app, (f, r));
        }
    }

    fn check_pathgrid(&mut self, app: &App, (f, r): Record) {
        let file = &app.files[f];
        let rec = &file.recs[r];
        let interior = CellKey::Int(rec.id.to_lowercase());
        let origin = CellKey::Ext("0,0".to_string());
        let ext = xy(&rec.extra).or_else(|| {
            if self.cell_map.contains_key(&interior) {
                return None;
            }
            let &(f, r) = self.cell_map.get(&origin)?;
            (app.files[f].recs[r].id.eq_ignore_ascii_case(&rec.id)).then_some((0, 0))
        });
        let key = ext.map_or(interior, |(x, y)| CellKey::Ext(format!("{x},{y}")));
        let cell = self.cell_map.get(&key).copied();
        let subject = ext.map_or_else(|| rec.id.clone(), |(x, y)| format!("{} ({x}, {y})", rec.id));
        let raw = subs(file.raw(r));
        let points = raw
            .iter()
            .find(|(t, _)| t == b"PGRP")
            .map_or(&[][..], |(_, d)| *d);
        let edges = raw
            .iter()
            .find(|(t, _)| t == b"PGRC")
            .map_or(&[][..], |(_, d)| *d);
        let data = raw
            .iter()
            .find(|(t, _)| t == b"DATA")
            .map_or(&[][..], |(_, d)| *d);
        let parsed = file
            .record_json(r)
            .ok()
            .and_then(|v| PGrid::from_json(&v, ext.is_some(), Some((f, r))).map(|g| (v, g)));
        let Some((base, mut pg)) =
            parsed.filter(|(_, pg)| valid_pathgrid_bytes(data, points, edges, pg.edges.len()))
        else {
            self.rows.push(Row {
                subject,
                detail: tl("Invalid path grid data").to_string(),
                cell,
                object: None,
                instance: None,
            });
            return;
        };

        let land = ext
            .and_then(|g| self.land.get(&g))
            .and_then(|&(f, r)| super::landedit::decode_heights(app.files[f].raw(r)));
        let water = if ext.is_some() {
            Some(0.0)
        } else {
            cell.and_then(|(f, r)| {
                let file = &app.files[f];
                let header: Vec<_> = subs(file.raw(r))
                    .into_iter()
                    .take_while(|(t, _)| t != b"FRMR" && t != b"MVRF")
                    .collect();
                let flags = header
                    .iter()
                    .find(|(t, _)| t == b"DATA")
                    .map_or(0, |(_, d)| le_u32(d, 0));
                if flags & 2 == 0 {
                    return None;
                }
                header
                    .iter()
                    .find(|(t, d)| t == b"WHGT" && d.len() >= 4)
                    .map(|(_, d)| f32::from_bits(le_u32(d, 0)))
                    .filter(|h| h.is_finite())
            })
        };
        let connected = pg.connected_points();
        let mut remove = Vec::new();
        let mut isolated_count = 0;
        let mut underwater_count = 0;
        let mut raised = 0;
        let mut dupes = 0;
        let mut positions = HashMap::new();
        let mut notes = Vec::new();
        for (i, p) in pg.pts.iter_mut().enumerate() {
            let [x, y, z] = *p;
            if let Some(first) = positions.insert(*p, i) {
                dupes += 1;
                notes.push(format!(
                    "#{i} ({x}, {y}, {z}) · {} #{first}",
                    tl("Same position as point")
                ));
            }
            let ground = land
                .as_ref()
                .and_then(|h| super::pgedit::ground_height(h, p[0], p[1]));
            let underwater = super::pgedit::point_is_underwater(p[2], water, ground, ext.is_some());
            let isolated = !connected[i];
            isolated_count += usize::from(isolated);
            underwater_count += usize::from(underwater);
            if underwater || isolated {
                remove.push(i);
                let reason = match (isolated, underwater) {
                    (true, true) => tl("Unconnected point below water"),
                    (false, true) => tl("Underwater point"),
                    _ => tl("Unconnected point"),
                };
                notes.push(format!("#{i} ({x}, {y}, {z}) · {reason}"));
            } else if let Some(ground_z) = super::pgedit::raise_to_ground(z, ground) {
                p[2] = ground_z;
                notes.push(format!(
                    "#{i} ({x}, {y}, {z}) · {} {}",
                    tl("Raise to Z"),
                    p[2]
                ));
                raised += 1;
            }
        }
        if !remove.is_empty() || raised != 0 {
            let removed = remove.len();
            for i in remove.into_iter().rev() {
                pg.remove_point(i);
            }
            self.rows.push(Row {
                subject: subject.clone(),
                detail: format!(
                    "{} {removed} ({} {isolated_count}, {} {underwater_count}) · {} {raised}",
                    tl("Points to remove:"),
                    tl("Isolated:"),
                    tl("Below water:"),
                    tl("Points to raise:")
                ),
                cell,
                object: None,
                instance: None,
            });
            if pg.validate().is_ok() {
                self.repairs.push(Repair {
                    record: (f, r),
                    value: pg.to_json(Some(&base)),
                });
            }
        }
        if !notes.is_empty() {
            self.point_notes.push((subject.clone(), notes));
        }
        if dupes != 0 {
            self.rows.push(Row {
                subject,
                detail: format!("{} {dupes}", tl("Coincident path grid points:")),
                cell,
                object: None,
                instance: None,
            });
        }
    }

    fn check_cell(&mut self, app: &App) {
        if self.mode == Check::Interiors && self.at >= self.cells.len() {
            let index = self.interior_targets[self.at - self.cells.len()];
            let cell = &self.cells[index];
            if matches!(cell.key, CellKey::Int(_)) && !self.links.contains(&cell.key) {
                self.rows.push(Row {
                    subject: cell.name.clone(),
                    detail: tl("No teleport link to another cell").to_string(),
                    cell: Some(cell.location),
                    object: None,
                    instance: None,
                });
            }
            return;
        }
        let cell = &self.cells[self.at];
        let refs = world_test_refs(&app.files, &cell.group, &self.origins);
        let mut north = false;
        for r in refs {
            let id = r.id.to_lowercase();
            north |= id == "northmarker";
            let in_scope = self.scope.includes(r.file, self.active);
            if self.mode.cells() && in_scope && !self.bases.contains(&id) && !id.is_empty() {
                self.rows.push(Row {
                    subject: cell.name.clone(),
                    detail: format!("{} {} [#{:06X}]", tl("Missing base object:"), r.id, r.num),
                    cell: Some(cell.location),
                    object: None,
                    instance: None,
                });
            }
            if !self.doors.contains(&id) {
                continue;
            }
            if self.mode == Check::Doors
                && in_scope
                && matches!(cell.key, CellKey::Ext(_))
                && r.door_destination.is_none()
            {
                self.rows.push(Row {
                    subject: cell.name.clone(),
                    detail: format!("{} [#{:06X}]", r.id, r.num),
                    cell: Some(cell.location),
                    object: None,
                    instance: Some((r.owner.clone(), r.num)),
                });
            }
            if self.mode == Check::Interiors {
                let Some((position, destination)) = r.door_destination else {
                    continue;
                };
                if !position.iter().all(|n| n.is_finite()) {
                    continue;
                }
                let target = if destination.is_empty() {
                    let x = (position[0] / 8192.0).floor() as i32;
                    let y = (position[1] / 8192.0).floor() as i32;
                    CellKey::Ext(format!("{x},{y}"))
                } else {
                    CellKey::Int(destination.to_lowercase())
                };
                if target != cell.key
                    && (matches!(target, CellKey::Ext(_)) || self.cell_map.contains_key(&target))
                {
                    self.links.insert(cell.key.clone());
                    self.links.insert(target);
                }
            }
        }
        if self.mode == Check::North && !north {
            self.rows.push(Row {
                subject: cell.name.clone(),
                detail: tl("No NorthMarker").to_string(),
                cell: Some(cell.location),
                object: None,
                instance: None,
            });
        }
    }
}

fn valid_pathgrid_bytes(data: &[u8], points: &[u8], edges: &[u8], undirected_edges: usize) -> bool {
    if data.len() < 12 || points.len() % 16 != 0 || edges.len() % 4 != 0 {
        return false;
    }
    let count = points.len() / 16;
    if count != u16::from_le_bytes([data[10], data[11]]) as usize {
        return false;
    }
    let mut at = 0;
    let mut directed = HashSet::new();
    for (from, point) in points.chunks_exact(16).enumerate() {
        for _ in 0..point[13] {
            if at + 4 > edges.len() {
                return false;
            }
            let to = le_u32(edges, at) as usize;
            if to >= count || from == to || !directed.insert((from, to)) {
                return false;
            }
            at += 4;
        }
    }
    at == edges.len()
        && directed.len() == undirected_edges * 2
        && directed.iter().all(|&(a, b)| directed.contains(&(b, a)))
}

pub(super) fn action_button(ui: &mut Ui, enabled: bool, label: &'static str) -> egui::Response {
    super::widgets::button_sz(ui, Some([130., 28.]), enabled, tl(label))
}

fn world_progress(ui: &mut Ui, current: usize, total: usize) {
    let fraction = if total == 0 {
        1.0
    } else {
        current as f32 / total as f32
    };
    progress_with_counter(ui, fraction, format!("{current} / {total}"), &format!("{total} / {total}"));
}

pub(super) fn progress_with_counter(ui: &mut Ui, fraction: f32, counter: String, widest: &str) {
    ui.horizontal(|ui| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let counter_width = ui.fonts(|fonts| {
            fonts
                .layout_no_wrap(widest.to_owned(), font, ui.visuals().text_color())
                .size()
                .x
                .ceil()
                + 2.0
        });
        let width = (ui.available_width() - counter_width - ui.spacing().item_spacing.x).max(1.0);
        ui.add(
            egui::ProgressBar::new(fraction)
                .desired_width(width)
                .desired_height(9.0),
        );
        ui.add_sized(
            [counter_width, ui.text_style_height(&egui::TextStyle::Body)],
            egui::Label::new(counter).halign(egui::Align::RIGHT),
        );
    });
}

impl App {
    pub(super) fn open_world_check(&mut self, mode: Check) {
        if self
            .dlgs
            .iter()
            .chain(&self.pending)
            .any(|d| matches!(&d.kind, Kind::WorldCheck(_)))
        {
            return;
        }
        let check = WorldCheck::idle(self, mode, CheckScope::All);
        self.open_dlg(
            mode.title(),
            [820.0, 540.0],
            Kind::WorldCheck(Box::new(check)),
        );
    }

    fn open_world_result(&mut self, ctx: &egui::Context, row: &Row) {
        if let Some((f, r)) = row.cell {
            if let Some((owner, number)) = &row.instance {
                if let Some(key) = rec_cell_key(&self.files[f], r) {
                    self.goto_object(&key, Focus::Obj(owner.clone(), *number));
                }
            } else {
                self.r3_load_cell(f, r);
            }
            self.focus_render_window(ctx);
        } else if let Some((f, r)) = row.object {
            let id = &self.files[f].recs[r].id;
            if let Some((key, owner, number)) = self.first_placed_id(id) {
                self.goto_object(&key, Focus::Obj(owner, number));
                self.focus_render_window(ctx);
            } else {
                self.open_editor(f, r);
            }
        }
    }

    pub(super) fn world_check_dialog(&mut self, ui: &mut Ui, check: &mut WorldCheck) -> bool {
        let mut navigate = None;
        let mut apply_repairs = false;
        let mut save_report = false;
        let close = egui::Frame::new()
            .inner_margin(12)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 9.0);
                ui.label(tl(check.mode.scope()));
                let scope = check.scope.selector(ui, self.active);
                if scope != check.scope {
                    *check = WorldCheck::idle(self, check.mode, scope);
                }
                let mut stale = self.gen != check.generation || self.active != check.active;
                if check.mode.cells() && !self.st.render_win {
                    ui.label(tl("Open Render Window to start the test."));
                }
                ui.horizontal_wrapped(|ui| {
                    if stale || !check.started_or_playing() {
                        let can_start = !self.files.is_empty()
                            && (!check.mode.cells()
                                || (self.st.render_win && !self.r3.pg_edit && !self.r3.land_edit));
                        if action_button(ui, can_start, "Start").clicked() {
                            *check = WorldCheck::new(self, check.mode, scope);
                            stale = false;
                        }
                    } else if action_button(ui, true, "Stop").clicked() {
                        check.started = false;
                        check.playing = false;
                    }
                    ui.label(format!("{} {}", tl("Results:"), check.rows.len()));
                });
                let total = check.total();

                world_progress(ui, check.at, total);
                if stale {
                    ui.label(tl(
                        "Loaded data changed. Start the check again to refresh the results.",
                    ));
                }
                if !check.changed_note.is_empty() {
                    ui.label(&check.changed_note);
                }
                if !check.report_note.is_empty() {
                    ui.label(&check.report_note);
                }
                if check.mode == Check::PathGrids && !check.repairs.is_empty() && check.at == total
                {
                    let can_apply =
                        !stale && self.active.is_some() && !self.r3.pg_edit && !self.r3.land_edit;
                    apply_repairs = ui
                        .add_enabled(
                            can_apply,
                            egui::Button::new(format!(
                                "{} ({})",
                                tl("Apply listed path grid repairs"),
                                check.repairs.len()
                            )),
                        )
                        .clicked();
                }

                let frame = egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                    .inner_margin(8);
                let footer_height = 28.;
                let height = (ui.available_height()
                    - frame.total_margin().sum().y
                    - 2. * ui.spacing().item_spacing.y
                    - footer_height)
                    .max(0.0);
                frame.show(ui, |ui| {
                    ui.set_min_size(egui::vec2(ui.available_width(), height));
                    if check.rows.is_empty() {
                        let message = if !check.ran {
                            "Start the check to see results."
                        } else if check.at >= total {
                            "No findings."
                        } else if check.started {
                            "Checking…"
                        } else {
                            "No findings so far."
                        };
                        ui.weak(tl(message));
                        return;
                    }
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let row_height = ui.text_style_height(&egui::TextStyle::Body).max(19.0);
                    egui::ScrollArea::vertical()
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show_rows(ui, row_height, check.rows.len(), |ui, range| {
                            for i in range {
                                let row = &check.rows[i];
                                let line = format!("{} · {}", row.subject, row.detail);
                                let link = !stale
                                    && !check.started_or_playing()
                                    && (row.cell.is_some() || row.object.is_some());
                                let sense = if link {
                                    egui::Sense::click()
                                } else {
                                    egui::Sense::hover()
                                };
                                let response = ui.add_sized(
                                    [ui.available_width(), row_height],
                                    egui::Label::new(&line)
                                        .truncate()
                                        .selectable(false)
                                        .sense(sense),
                                );
                                if response.double_clicked() {
                                    navigate = Some(i);
                                }
                                if link {
                                    response.on_hover_cursor(egui::CursorIcon::PointingHand);
                                }
                            }
                        });
                });

                ui.horizontal(|ui| {
                    save_report = action_button(ui, check.ran, "Save report").clicked();
                    action_button(ui, true, "Close").clicked()
                })
                .inner
            })
            .inner;
        let stale = self.gen != check.generation || self.active != check.active;
        let total = check.total();
        if apply_repairs {
            let mut fixed = 0;
            let planned = check.repairs.len();
            let group = self.new_undo_group();
            let previous_group = std::mem::replace(&mut self.undo_group, group);
            let defer = std::mem::replace(&mut self.defer_rebuild, true);
            for repair in check.repairs.drain(..) {
                if self
                    .edit_commit(repair.record.0, repair.record.1, repair.value)
                    .is_some()
                {
                    fixed += 1;
                }
            }
            self.undo_group = previous_group;
            self.defer_rebuild = defer;
            if !defer && std::mem::take(&mut self.rebuild_pending) {
                self.rebuild();
            }
            check.generation = self.gen;
            check.changed_note = format!(
                "{} {fixed} / {planned}",
                tl("Path grids updated in the active plugin:")
            );
        }
        if save_report {
            if let Some(note) = save_text_report(check.mode.title(), &check.report_text(stale)) {
                check.report_note = note;
            }
        }
        if let Some(i) = navigate {
            self.open_world_result(ui.ctx(), &check.rows[i]);
        }
        if close || stale || !check.started || check.at >= total {
            return close;
        }

        if check.mode.cells() {
            if !self.st.render_win || self.r3.land_edit || self.r3.pg_edit {
                check.started = false;
                return false;
            }
            let cell = &check.cells[check.at];
            if !check.playing {
                let (f, r) = cell.location;
                self.r3_load_cell(f, r);
                check.playing = true;
                check.camera_pass = 0;
            } else if self.r3.cell != Some(cell.location) {
                check.started = false;
            } else if !self.r3.loading {
                if check.camera_pass < 4 {
                    self.r3.cam.yaw += std::f32::consts::FRAC_PI_2;
                    check.camera_pass += 1;
                } else {
                    let subject = cell.name.clone();
                    let mut shown = HashSet::new();
                    for &index in &self.r3.cell_objects {
                        let inst = &self.r3.insts[index];
                        let model = &self.r3.models[inst.model];
                        if !check.scope.includes(inst.file, self.active)
                            || model.st != MState::Failed
                            || model.path.is_empty()
                            || model.marker
                            || !shown.insert(inst.model)
                        {
                            continue;
                        }
                        check.rows.push(Row {
                            subject: subject.clone(),
                            detail: format!(
                                "{} {} [#{:06X}] · {}",
                                tl("Model failed to load:"),
                                inst.id,
                                inst.num,
                                model.path
                            ),
                            cell: Some(cell.location),
                            object: None,
                            instance: Some((inst.owner.clone(), inst.num)),
                        });
                    }
                    check.check_cell(self);
                    check.at += 1;
                    check.playing = false;
                }
            }
        } else {
            let deadline = Instant::now() + Duration::from_millis(8);
            while check.at < total && Instant::now() < deadline {
                if let Some(&rec) = check.records.get(check.at) {
                    check.check_record(self, rec);
                } else {
                    check.check_cell(self);
                }
                check.at += 1;
            }
        }
        ui.ctx().request_repaint();
        if self.st.sep_windows && check.mode.cells() {
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            ui.ctx().request_repaint_of(egui::ViewportId::from_hash_of((
                "mfrcs_main",
                1usize,
                self.layout_gen,
            )));
        }
        false
    }
}

impl WorldCheck {
    fn started_or_playing(&self) -> bool {
        self.started && self.at < self.total()
    }

    fn report_text(&self, stale: bool) -> String {
        let total = self.total();
        let status = if self.at >= total {
            tl("Check complete")
        } else {
            tl("Partial report")
        };
        let mut report = format!(
            "MFRCS {} · {}\n{}\n\n{status} · {} / {total}\n",
            super::ui::VERSION,
            tl(self.mode.title()),
            tl(self.mode.scope()),
            self.at
        );
        let _ = writeln!(report, "{} {}", tl("Check scope:"), tl(self.scope.label()));
        if stale {
            let _ = writeln!(
                report,
                "{}",
                tl("Loaded data changed after the check started.")
            );
        }
        if self.mode == Check::Interiors {
            let scanned = self.at.min(self.cells.len());
            let checked = self.at.saturating_sub(self.cells.len());
            let _ = writeln!(
                report,
                "{} {scanned} · {} {checked}",
                tl("Cells scanned for links:"),
                tl("Cells checked for isolation:")
            );
        }
        let _ = writeln!(report, "\n{}", tl("Loaded files"));
        for (index, file) in self.files.iter().enumerate() {
            let marker = if Some(index) == self.active {
                tl(" (active plugin)")
            } else {
                ""
            };
            let _ = writeln!(report, "  {file}{marker}");
        }
        if self.mode == Check::Models {
            let _ = writeln!(
                report,
                "\n{} {}",
                tl("Unique mesh paths checked:"),
                self.model_results.len()
            );
        }
        let _ = writeln!(report, "\n{} {}", tl("Results:"), self.rows.len());
        for (i, row) in self.rows.iter().enumerate() {
            let source = row
                .object
                .or(row.cell)
                .and_then(|(file, _)| self.files.get(file));
            let _ = writeln!(report, "{}. {} · {}", i + 1, row.subject, row.detail);
            if let Some(source) = source {
                let _ = writeln!(report, "   {} {source}", tl("Source file:"));
            }
        }
        if self.mode == Check::PathGrids {
            if !self.point_notes.is_empty() {
                let _ = writeln!(report, "\n{}", tl("Path grid point details"));
                for (subject, notes) in &self.point_notes {
                    let _ = writeln!(report, "  {subject}");
                    for note in notes {
                        let _ = writeln!(report, "    {note}");
                    }
                }
            }
            if self.changed_note.is_empty() {
                let _ = writeln!(
                    report,
                    "\n{} {}",
                    tl("Path grid repairs awaiting application:"),
                    self.repairs.len()
                );
            } else {
                let _ = writeln!(report, "\n{}", self.changed_note);
            }
        }
        report
    }
}

pub(super) fn save_text_report(title: &str, report: &str) -> Option<String> {
    // рядом с редактором, как отчёты остальных функций; прежний отчёт с тем же названием заменяется
    let name: String = title.trim_end_matches('…').chars().map(|c| if "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    let path = super::ui::exe_dir().join(format!("MFRCS - {name}.txt"));
    let report = report.replace('\n', "\r\n");
    Some(match mfrcs::fileio::atomic_write(&path, report.as_bytes(), None) {
        Ok(_) => format!("{} {}", tl("Report saved:"), path.display()),
        Err(error) => format!("{} {error}", tl("Could not save report:")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::audit_tests;

    #[test]
    fn pathgrid_scan_previews_only_valid_grid_repairs() {
        let mut app = audit_tests::app();
        let mut grid = PGrid::new(false, (0, 0), "Audit interior");
        grid.pts = vec![[0, 0, 0], [1, 0, 0], [2, 0, 0]];
        grid.edges.insert((0, 1));
        app.insert_value(*b"PGRD", grid.to_json(None)).unwrap();
        let mut check = WorldCheck::new(&app, Check::PathGrids, CheckScope::All);
        assert_eq!(check.total(), 1);
        let rec = check.records[0];
        let before = app.files[rec.0].raw(rec.1).to_owned();
        check.check_record(&app, rec);
        assert_eq!(
            check.repairs.len(),
            1,
            "{:?}",
            check.rows.first().map(|r| &r.detail)
        );
        assert_eq!(
            check.repairs[0].value["points"].as_array().unwrap().len(),
            2
        );
        assert_eq!(app.files[rec.0].raw(rec.1), before);
        let report = check.report_text(false);
        assert!(
            report.contains("Audit interior")
                && report.contains("#2 (2, 0, 0)")
                && report.contains("audit.esp")
        );
        check.at = check.total();
        assert_ne!(report, check.report_text(false));
        let mut one_way = vec![0; 32];
        one_way[13] = 1;
        let mut header = [0; 12];
        header[10] = 2;
        assert!(!valid_pathgrid_bytes(
            &header,
            &one_way,
            &1u32.to_le_bytes(),
            1
        ));
    }

    fn dialog_frame(
        app: &mut App,
        check: &mut WorldCheck,
        ctx: &egui::Context,
        size: egui::Vec2,
        time: f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        app.world_check_dialog(ui, check);
                    });
            },
        )
    }

    fn text_rect(out: &egui::FullOutput, needle: &str) -> egui::Rect {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == needle => {
                    let r = t.galley.rect.translate(t.pos.to_vec2());
                    assert!(
                        s.clip_rect.expand(1.0).contains_rect(r),
                        "clipped text: {needle}"
                    );
                    Some(r)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text: {needle}"))
    }

    #[test]
    fn world_check_keeps_counter_outside_the_bar_and_controls_below_the_list() {
        let mut app = audit_tests::app();
        for zoom in [1.0, 1.25] {
            let ctx = egui::Context::default();
            ctx.options_mut(|options| options.zoom_factor = zoom);
            app.apply_style(&ctx);
            for mode in Check::ALL {
                let mut check = WorldCheck::new(&app, mode, CheckScope::All);
                check.rows.push(Row {
                    subject: "Audit result".into(),
                    detail: "No mesh".into(),
                    cell: None,
                    object: None,
                    instance: None,
                });
                check.at = check.total();
                let size = egui::vec2(460.0, 340.0) / zoom;
                let out = dialog_frame(&mut app, &mut check, &ctx, size, 1.0, vec![]);
                let counter = text_rect(&out, &format!("{} / {}", check.at, check.total()));
                let bar = out
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if (r.rect.height() - 9.0).abs() < 1.0
                                && r.rect.width() > size.x * 0.5 =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .expect("full-width progress bar");
                let result = text_rect(&out, "Audit result · No mesh");
                let save = text_rect(&out, tl("Save report"));
                let close = text_rect(&out, tl("Close"));
                assert!(bar.right() + 6.0 < counter.left());
                assert!(counter.right() < size.x - 8.0);
                assert!(bar.bottom() < result.top());
                assert!(result.bottom() + 10.0 < save.top());
                assert!(save.right() + 6.0 < close.left());
                assert!(close.bottom() < size.y - 7.0);
            }
        }
    }

    #[test]
    fn opening_each_world_check_waits_for_start_and_accepts_empty_results() {
        let mut app = audit_tests::app();
        app.st.render_win = true;
        let size = egui::vec2(680., 420.);
        for mode in Check::ALL {
            let ctx = egui::Context::default();
            let mut check = WorldCheck::idle(&app, mode, CheckScope::All);
            let out = dialog_frame(&mut app, &mut check, &ctx, size, 1.0, vec![]);
            assert!(!check.ran);
            assert_eq!(check.at, 0);
            let pos = text_rect(&out, tl("Start")).center();
            for (i, pressed) in [true, false].into_iter().enumerate() {
                dialog_frame(&mut app, &mut check, &ctx, size, 1.1 + i as f64 * 0.1, vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
            assert!(check.ran, "{}", mode.title());
            assert_eq!(check.at, check.total());
        }
    }

    #[test]
    fn world_check_double_click_targets_the_clicked_door_instance() {
        let mut app = audit_tests::app();
        app.st.sep_windows = false;
        let mut door = mfrcs::core::template(b"DOOR").unwrap();
        door["id"] = serde_json::json!("audit_door");
        app.insert_value(*b"DOOR", door).unwrap();
        let refs: Vec<_> = [31, 32]
            .into_iter()
            .map(|number| {
                serde_json::json!({
                    "id": "audit_door", "mast_index": 0, "refr_index": number, "temporary": false,
                    "translation": [8500.0, 100.0, 30.0], "rotation": [0.0, 0.0, 0.0]
                })
            })
            .collect();
        let (f, r) = app
            .insert_value(
                *b"CELL",
                serde_json::json!({
                    "type": "Cell", "flags": "", "name": "Audit exterior",
                    "data": {"flags": "", "grid": [1, 0]}, "references": refs
                }),
            )
            .unwrap();
        let mut check = WorldCheck::new(&app, Check::Doors, CheckScope::All);
        check.check_cell(&app);
        check.at = check.total();
        assert_eq!(check.rows.len(), 2);
        let ctx = egui::Context::default();
        let size = egui::vec2(560.0, 395.0);
        let out = dialog_frame(&mut app, &mut check, &ctx, size, 1.0, vec![]);
        let pos = text_rect(&out, "Audit exterior (1, 0) · audit_door [#000020]").center();
        for (i, pressed) in [true, false, true, false].into_iter().enumerate() {
            dialog_frame(
                &mut app,
                &mut check,
                &ctx,
                size,
                1.05 + i as f64 * 0.05,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert_eq!(app.r3.cell, Some((f, r)));
        assert!(matches!(&app.r3.focus, Some(Focus::Obj(owner, 32)) if owner == "audit.esp"));
    }

    #[test]
    fn active_world_scope_keeps_incoming_teleports_from_loaded_masters() {
        use mfrcs::core::{template, PluginFile};
        use serde_json::json;

        let mut app = audit_tests::app();
        let seed = app.files[0].to_bytes();
        let mut master = PluginFile::from_bytes("scope.esm", seed, Some("windows-1252")).unwrap();
        let mut active =
            PluginFile::from_bytes("scope.esp", master.to_bytes(), Some("windows-1252")).unwrap();
        let mut door = template(b"DOOR").unwrap();
        door["id"] = json!("master_scope_door");
        master.insert_new(0, door).unwrap();
        let exterior_record = |refs| {
            json!({"type": "Cell", "flags": "", "name": "Scope outside",
            "data": {"flags": "", "grid": [1, 0]}, "references": refs})
        };
        let reference = |number, destination| {
            json!({"id": "master_scope_door",
            "mast_index": 0, "refr_index": number, "temporary": false,
            "translation": [8500.0, 100.0, 0.0], "rotation": [0.0, 0.0, 0.0],
            "destination": destination})
        };
        let interior_record = |name| {
            json!({"type": "Cell", "flags": "", "name": name,
            "data": {"flags": "IS_INTERIOR", "grid": [0, 0]}, "references": []})
        };
        let target = json!({"translation": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0], "cell": "Active linked"});
        master
            .insert_new(
                0,
                exterior_record(vec![reference(31, target), reference(32, Value::Null)]),
            )
            .unwrap();
        master
            .insert_new(0, interior_record("Master isolated"))
            .unwrap();
        active
            .insert_new(0, exterior_record(vec![reference(33, Value::Null)]))
            .unwrap();
        active
            .insert_new(0, interior_record("Active linked"))
            .unwrap();
        active
            .insert_new(0, interior_record("Active isolated"))
            .unwrap();
        app.files = vec![master, active];
        app.active = Some(1);
        app.rebuild();
        let run = |mode, scope| {
            let mut check = WorldCheck::new(&app, mode, scope);
            while check.at < check.total() {
                check.check_cell(&app);
                check.at += 1;
            }
            check
        };

        let doors = run(Check::Doors, CheckScope::Active);
        assert_eq!(doors.rows.len(), 1);
        assert_eq!(doors.rows[0].instance.as_ref().map(|(_, n)| *n), Some(33));
        assert_eq!(run(Check::Doors, CheckScope::All).rows.len(), 2);

        let interiors = run(Check::Interiors, CheckScope::Active);
        assert_eq!(
            interiors
                .rows
                .iter()
                .map(|r| r.subject.as_str())
                .collect::<Vec<_>>(),
            ["Active isolated"]
        );
        assert!(interiors
            .report_text(false)
            .contains(tl(CheckScope::Active.label())));
        let all = run(Check::Interiors, CheckScope::All);
        assert_eq!(
            all.rows
                .iter()
                .map(|r| r.subject.as_str())
                .collect::<Vec<_>>(),
            ["Active isolated", "Master isolated"]
        );
    }

    #[test]
    fn record_scope_filters_model_checks_and_check_all() {
        use mfrcs::core::{template, PluginFile};
        use serde_json::json;
        let mut app = audit_tests::app();
        let seed = app.files[0].to_bytes();
        let stat = |id| {
            let mut v = template(b"STAT").unwrap();
            v["id"] = json!(id);
            v["mesh"] = json!("scope_test_missing.nif");
            v
        };
        let mut master = PluginFile::from_bytes("records.esm", seed, Some("windows-1252")).unwrap();
        let mut active =
            PluginFile::from_bytes("records.esp", master.to_bytes(), Some("windows-1252")).unwrap();
        master
            .insert_new(0, stat("scope_master_long_id_for_check_all_01"))
            .unwrap();
        active
            .insert_new(0, stat("scope_active_long_id_for_check_all_02"))
            .unwrap();
        app.files = vec![master, active];
        app.active = Some(1);
        app.rebuild();
        let all = WorldCheck::new(&app, Check::Models, CheckScope::All);
        let one = WorldCheck::new(&app, Check::Models, CheckScope::Active);
        assert!(all
            .records
            .iter()
            .any(|&(f, r)| f == 0 && app.files[f].recs[r].tag == *b"STAT"));
        assert!(!one.records.is_empty() && one.records.iter().all(|&(f, _)| f == 1));

        let all = super::super::tools::run_checks(&app.files, None);
        let one = super::super::tools::run_checks(&app.files, app.active);
        assert!(all.iter().any(|issue| issue.file == 0));
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].file, 1);
    }

    #[test]
    fn scope_active_is_unavailable_without_an_active_plugin() {
        let ctx = egui::Context::default();
        let mut scope = CheckScope::Active;
        let mut frame = |active, events| {
            ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .show(ctx, |ui| scope = scope.selector(ui, active));
                },
            )
        };
        let out = frame(None, vec![]);
        let pos = text_rect(&out, tl(CheckScope::Active.label())).center();
        for pressed in [true, false] {
            frame(
                None,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert_eq!(scope, CheckScope::All);
    }

    #[test]
    fn terrain_border_is_checked_on_the_correct_edges() {
        let mut a = vec![0.0; 65 * 65];
        let b = a.clone();
        a[17 * 65 + 64] = 8.0;
        assert_eq!(seam(&a, &b, true), 8.0);
        assert_eq!(seam(&a, &b, false), 0.0);
    }
}
