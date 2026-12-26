//! Путевая сетка в окне рендера: показ и правка (кнопка «Edit Cell Path Grid»).
//! Точки экстерьера хранятся от угла ячейки, интерьера - в мировых координатах; запись PGRD правится в активном плагине.
use super::r3math::*;
use super::render::R3;
use super::ui::App;
use eframe::egui::{self, Pos2, Rect};
use mfrcs::pgrid::PGrid;

pub type PgSel = ((i32, i32), u32);

/// форма «Path Grid» (как в TES CS): состояние полей
pub struct PgDlg {
    pub gran: u16,
    pub keep: bool,
    pub ask: bool,
    last_search: Option<PointSearch>,
    find_note: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PointSearch { Isolated, Underwater, BelowTerrain }

pub struct PgDrag { pub orig: Vec<((i32, i32), u32, V3)>, pub z0: f32, pub grab: V3, pub mouse0: Pos2, pub changed: bool, pub hxy: [f32; 2], pub zoff: f32, pub zm0: Option<f32> }

pub struct PgIn<'a> {
    pub lp: bool, pub add_point: bool, pub lr: bool, pub b_pri: bool, pub ptr: Pos2, pub ray: Option<(V3, V3)>, pub ray_any: Option<(V3, V3)>,
    pub zdown: bool, pub ctrl: bool, pub presses: &'a [egui::Key], pub keys_ok: bool, pub vp: M4, pub rect: Rect,
}

impl R3 {
    pub fn pg_find(&self, g: (i32, i32)) -> Option<usize> { self.pg.iter().position(|x| x.grid == g) }

    pub(super) fn pg_screen(vp: &M4, rect: Rect, p: V3) -> Option<(Pos2, f32)> {
        let mut c = [0f32; 4];
        for r in 0..4 { c[r] = vp[r] * p[0] + vp[4 + r] * p[1] + vp[8 + r] * p[2] + vp[12 + r]; }
        if c[3] <= 0.0 { return None; }
        Some((Pos2::new(rect.min.x + (c[0] / c[3] * 0.5 + 0.5) * rect.width(), rect.min.y + (0.5 - c[1] / c[3] * 0.5) * rect.height()), c[3]))
    }

    fn pg_pick(&self, vp: &M4, rect: Rect, ptr: Pos2) -> Option<PgSel> {
        let mut best: Option<(f32, PgSel)> = None;
        for g in &self.pg {
            for i in 0..g.pts.len() {
                let Some((s, depth)) = Self::pg_screen(vp, rect, lift(g.world(i), PG_PYR * 0.4)) else { continue };
                let d = (s - ptr).length();
                if d > 18.0 { continue; }
                // ближайший к курсору, при равенстве - ближний к камере
                let score = d + depth * 0.0005;
                if best.map_or(true, |b| score < b.0) { best = Some((score, (g.grid, i as u32))); }
            }
        }
        best.map(|b| b.1)
    }

    fn pg_world(&self, s: PgSel) -> Option<V3> { let g = self.pg.get(self.pg_find(s.0)?)?; if (s.1 as usize) < g.pts.len() { Some(g.world(s.1 as usize)) } else { None } }

    fn pg_insert_point(&mut self, o: V3, d: V3) -> Option<(i32, i32)> {
        let t = self.first_hit(o, d).or_else(|| {
            // If there is no surface under the mouse, use the mean height of the existing grid.
            let (mut sum, mut count) = (0.0, 0usize);
            for grid in &self.pg {
                for point in &grid.pts {
                    sum += point[2] as f32;
                    count += 1;
                }
            }
            if count == 0 || d[2].abs() < 1e-4 { return None; }
            let t = (sum / count as f32 - o[2]) / d[2];
            (t > 0.0).then_some(t)
        })?;
        let w = add(o, mul(d, t));
        let g = if self.ext {
            ((w[0] / 8192.0).floor() as i32, (w[1] / 8192.0).floor() as i32)
        } else { (0, 0) };
        let k = match self.pg_find(g) {
            Some(k) => k,
            None => {
                let name = if self.ext { self.pg_names.get(&g).cloned().unwrap_or_default() } else { self.title.clone() };
                self.pg.push(PGrid::new(self.ext, g, &name));
                self.pg.len() - 1
            }
        };
        let n = self.pg[k].add_point(w);
        self.pg_sel = vec![(g, n as u32)];
        Some(g)
    }

    fn pg_focus_point(&mut self, search: PointSearch, next: bool, water: Option<f32>, land: Option<&[f32]>) -> Option<(usize, usize, usize)> {
        let coords = if self.ext { self.grid } else { (0, 0) };
        let grid = self.pg.get(self.pg_find(coords)?)?;
        let candidates: Vec<usize> = match search {
            PointSearch::Isolated => grid.connected_points().into_iter().enumerate()
                .filter_map(|(i, linked)| (!linked).then_some(i)).collect(),
            PointSearch::Underwater => grid.pts.iter().enumerate().filter_map(|(i, &[x, y, z])| {
                let ground = land.and_then(|h| ground_height(h, x, y));
                point_is_underwater(z, water, ground, grid.ext).then_some(i)
            }).collect(),
            PointSearch::BelowTerrain if grid.ext => {
                let connected = grid.connected_points();
                grid.pts.iter().enumerate().filter_map(|(i, &[x, y, z])| {
                    let ground = land.and_then(|h| ground_height(h, x, y));
                    (connected[i] && !point_is_underwater(z, water, ground, true)
                        && raise_to_ground(z, ground).is_some()).then_some(i)
                }).collect()
            }
            PointSearch::BelowTerrain => Vec::new(),
        };
        let last = self.pg_sel.first().filter(|s| next && s.0 == coords);
        let cursor = last.and_then(|s| candidates.iter().position(|&i| i == s.1 as usize))
            .map_or(0, |i| (i + 1) % candidates.len());
        let index = *candidates.get(cursor)?;
        let target = lift(grid.world(index), PG_LIFT + PG_PYR * 0.4);
        self.pg_drag = None;
        self.pg_sel = vec![(coords, index as u32)];
        if search == PointSearch::BelowTerrain {
            let [x, y, _] = grid.pts[index];
            let surface = land.and_then(|h| ground_height(h, x, y)).unwrap_or(target[2]);
            self.cam.pitch = -std::f32::consts::FRAC_PI_2;
            self.cam.pos = [target[0], target[1], surface.max(target[2]) + 420.0];
        } else {
            self.cam.pos = sub(target, mul(self.cam.fwd(), 420.0));
        }
        self.rot_pivot = None;
        self.hover_stale = true;
        self.fit_cam = None;
        Some((index, cursor + 1, candidates.len()))
    }

    /// ввод в режиме правки сетки; возвращает сетки, которые нужно записать в плагин
    pub fn pg_input(&mut self, i: &PgIn) -> Vec<(i32, i32)> {
        let mut changed: Vec<(i32, i32)> = vec![];
        let pressed = |k: egui::Key| i.presses.contains(&k);
        if i.keys_ok {
            if pressed(egui::Key::Escape) {
                if !self.pg_sel.is_empty() { self.pg_sel.clear(); self.pg_drag = None; }
                else if self.pg_dirty.is_empty() { self.pg_edit = false; self.pg_drag = None; }
                return changed;
            }
            if pressed(egui::Key::Delete) && !self.pg_sel.is_empty() {
                // перетаскивание держит номера удаляемых точек
                self.pg_drag = None;
                let mut sel = std::mem::take(&mut self.pg_sel);
                sel.sort_by(|a, b| b.1.cmp(&a.1));
                for (g, idx) in sel { if let Some(k) = self.pg_find(g) { self.pg[k].remove_point(idx as usize); if !changed.contains(&g) { changed.push(g); } } }
            }
            if pressed(egui::Key::K) && self.pg_sel.len() >= 2 {
                let last = self.pg_sel[0];
                for s in self.pg_sel.clone() {
                    if s == last || s.0 != last.0 { continue; }
                    if let Some(k) = self.pg_find(last.0) { self.pg[k].toggle_edge(s.1, last.1); if !changed.contains(&last.0) { changed.push(last.0); } }
                }
            }
        }
        if i.add_point {
            if self.pg_pick(&i.vp, i.rect, i.ptr).is_none() {
                if let Some(grid) = i.ray_any.and_then(|(o, d)| self.pg_insert_point(o, d)) {
                    changed.push(grid);
                }
            }
        } else if i.lp {
            if let Some((o, d)) = i.ray {
                match self.pg_pick(&i.vp, i.rect, i.ptr) {
                    Some(s) => {
                        if i.ctrl {
                            // как в TES CS: главная точка - выбранная простым щелчком; Ctrl + щелчок по другой точке соединяет или разрывает связь с главной
                            if self.pg_sel.is_empty() { self.pg_sel = vec![s]; }
                            else {
                                let main = self.pg_sel[0];
                                if s != main && s.0 == main.0 {
                                    if let Some(k) = self.pg_find(main.0) { self.pg[k].toggle_edge(main.1, s.1); if !changed.contains(&main.0) { changed.push(main.0); } }
                                    if !self.pg_sel.contains(&s) { self.pg_sel.push(s); }
                                }
                            }
                            self.pg_drag = None;
                        } else {
                            if !self.pg_sel.contains(&s) { self.pg_sel = vec![s]; }
                            if let Some(w) = self.pg_world(s) {
                                // плоскость переноса: высота нажатой точки
                                let t = if d[2].abs() > 1e-4 { (w[2] - o[2]) / d[2] } else { 1000.0 };
                                let grab = add(o, mul(d, t.max(1.0)));
                                let orig = self.pg_sel.iter().filter_map(|s| self.pg_world(*s).map(|w| (s.0, s.1, w))).collect();
                                self.pg_drag = Some(PgDrag { orig, z0: w[2], grab, mouse0: i.ptr, changed: false, hxy: [0.0; 2], zoff: 0.0, zm0: None });
                            }
                        }
                    }
                    None => {
                        if !i.ctrl { self.pg_sel.clear(); }
                    }
                }
            }
        }
        if i.b_pri {
            let (sh, ray) = (i.zdown, i.ray_any);
            if let Some(dr) = self.pg_drag.as_mut() {
                if (i.ptr - dr.mouse0).length() > 3.0 || dr.changed {
                    let k = self.hover_dist.clamp(150.0, 9000.0) / 600.0;
                    // Z: поднимаем точку, сохраняя уже сделанный сдвиг по горизонтали; при отпускании Z высота остаётся
                    let delta = if sh {
                        let m0 = *dr.zm0.get_or_insert(i.ptr.y);
                        [dr.hxy[0], dr.hxy[1], dr.zoff + (m0 - i.ptr.y) * k]
                    } else {
                        if let Some(m0) = dr.zm0.take() { dr.zoff += (m0 - i.ptr.y) * k; }
                        if let Some((o, d)) = ray {
                            let t = if d[2].abs() > 1e-4 { (dr.z0 - o[2]) / d[2] } else { -1.0 };
                            if t > 0.0 { let h = add(o, mul(d, t)); dr.hxy = [h[0] - dr.grab[0], h[1] - dr.grab[1]]; }
                        }
                        [dr.hxy[0], dr.hxy[1], dr.zoff]
                    };
                    dr.changed = true;
                    let moves: Vec<((i32, i32), u32, V3)> = dr.orig.iter().map(|(g, n, w)| (*g, *n, add(*w, delta))).collect();
                    for (g, n, w) in moves { if let Some(k) = self.pg_find(g) { if (n as usize) < self.pg[k].pts.len() { self.pg[k].set_world(n as usize, w); } } }
                }
            }
        }
        if i.lr {
            if let Some(dr) = self.pg_drag.take() {
                if dr.changed { for (g, _, _) in dr.orig { if !changed.contains(&g) { changed.push(g); } } }
            }
        }
        changed
    }

    /// сетка как в TES CS: синие пирамиды-маркеры, связи двойными линиями (видна ширина прохода существа), выбранные точки в зелёной рамке; всё чуть приподнято над полом
    pub fn pg_lines(&self, depth: &mut Vec<super::r3gl::LineV>, tris: &mut Vec<super::r3gl::LineV>, top: &mut Vec<super::r3gl::LineV>) {
        let mut seg = |v: &mut Vec<super::r3gl::LineV>, a: V3, b: V3, c: [f32; 4]| { v.push(super::r3gl::LineV { p: a, c }); v.push(super::r3gl::LineV { p: b, c }); };
        for g in &self.pg {
            for &(a, b) in &g.edges {
                if (a as usize) >= g.pts.len() || (b as usize) >= g.pts.len() { continue; }
                let (pa, pb) = (lift(g.world(a as usize), PG_LIFT), lift(g.world(b as usize), PG_LIFT));
                let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
                let l = (dx * dx + dy * dy).sqrt();
                let (nx, ny) = if l > 1e-3 { (-dy / l * PG_LINE, dx / l * PG_LINE) } else { (PG_LINE, 0.0) };
                for sgn in [-1.0f32, 1.0] {
                    seg(depth, [pa[0] + nx * sgn, pa[1] + ny * sgn, pa[2]], [pb[0] + nx * sgn, pb[1] + ny * sgn, pb[2]], [1.0, 1.0, 0.0, 1.0]);
                }
            }
            for i in 0..g.pts.len() {
                let p = lift(g.world(i), PG_LIFT);
                let h = PG_PYR * 0.5;
                let (c0, c1, c2, c3) = ([p[0] - h, p[1] - h, p[2]], [p[0] + h, p[1] - h, p[2]], [p[0] + h, p[1] + h, p[2]], [p[0] - h, p[1] + h, p[2]]);
                let apex = [p[0], p[1], p[2] + PG_PYR];
                let blue = [0.0, 0.0, 1.0, 1.0];
                for (a, b) in [(c0, c1), (c1, c2), (c2, c3), (c3, c0)] {
                    for q in [a, b, apex] { tris.push(super::r3gl::LineV { p: q, c: blue }); }
                }
                if self.pg_sel.contains(&(g.grid, i as u32)) {
                    let r = h + 8.0;
                    let q = [[p[0] - r, p[1] - r, p[2]], [p[0] + r, p[1] - r, p[2]], [p[0] + r, p[1] + r, p[2]], [p[0] - r, p[1] + r, p[2]]];
                    for k in 0..4 { seg(top, q[k], q[(k + 1) % 4], [0.0, 0.95, 0.0, 1.0]); }
                    seg(top, p, apex, [0.0, 0.95, 0.0, 1.0]);
                }
            }
        }
    }
}

/// высота подъёма сетки над точкой, размер пирамиды и половина расстояния между линиями связи (единицы мира)
const PG_LIFT: f32 = 6.0;
const PG_PYR: f32 = 52.0;
const PG_LINE: f32 = 5.0;
fn lift(p: V3, h: f32) -> V3 { [p[0], p[1], p[2] + h] }

pub(super) fn ground_height(h: &[f32], x: i32, y: i32) -> Option<f32> {
    if h.len() < 65 * 65 || !(0..=8192).contains(&x) || !(0..=8192).contains(&y) {
        return None;
    }
    let (ix, iy) = ((x as usize / 128).min(63), (y as usize / 128).min(63));
    let (dx, dy) = (x as f32 / 128.0 - ix as f32, y as f32 / 128.0 - iy as f32);
    let at = iy * 65 + ix;
    let [a, b, c, d] = [h[at], h[at + 1], h[at + 65], h[at + 66]];
    let z = if dy <= dx {
        a + dx * (b - a) + dy * (d - b)
    } else {
        a + dy * (c - a) + dx * (d - c)
    };
    z.is_finite().then_some(z)
}

pub(super) fn raise_to_ground(z: i32, ground: Option<f32>) -> Option<i32> {
    // The marker base is drawn PG_LIFT units above the stored waypoint.
    ground.filter(|&height| z as f32 + PG_LIFT < height).map(|height| height.ceil() as i32)
}

pub(super) fn point_is_underwater(z: i32, water: Option<f32>, ground: Option<f32>, exterior: bool) -> bool {
    water.is_some_and(|w| (z as f32) < w && (!exterior || ground.is_some_and(|height| height < w)))
}

impl App {
    /// записать изменённые сетки в активный плагин (каждая - одна запись PGRD, один шаг отмены)
    pub fn pg_commit(&mut self, grids: Vec<(i32, i32)>) {
        let mut failed = false;
        for g in grids {
            let Some(k) = self.r3.pg_find(g) else { continue };
            let pg = self.r3.pg[k].clone();
            if let Err(e) = pg.validate() {
                self.log(e);
                if !self.r3.pg_dirty.contains(&g) { self.r3.pg_dirty.push(g); }
                failed = true;
                continue;
            }
            let base = pg.src.and_then(|(f, r)| self.files.get(f).and_then(|x| x.record_json(r).ok()));
            let v = pg.to_json(base.as_ref());
            let res = match pg.src { Some((f, r)) => self.edit_commit(f, r, v).map(|_| ()), None => self.insert_value(*b"PGRD", v).map(|_| ()).map_err(|e| self.log((if super::i18n::is_ru() { format!("Ошибка записи сетки: {e}") } else { format!("Failed to write the grid: {e}") }))).ok() };
            if res.is_none() {
                self.log((if super::i18n::is_ru() { "Сетка путей не записана" } else { "Path grid not written" }));
                if !self.r3.pg_dirty.contains(&g) { self.r3.pg_dirty.push(g); }
                failed = true;
            }
        }
        self.r3.pg_error = failed;
        self.r3.reload = !failed;
    }
}

impl App {
    /// включить правку сетки: открывается форма Path Grid, правки копятся в рабочей копии до Save
    pub fn pg_start(&mut self) {
        if self.r3.cell.is_none() || self.r3.pg_edit { return; }
        self.r3.pg_edit = true;
        self.r3.pg_error = false;
        self.r3.sel.clear(); self.r3.pg_sel.clear(); self.r3.pg_drag = None; self.r3.pg_dirty.clear();
        let gran = self.r3.pg.first().map(|g| g.gran).filter(|g| *g > 0).unwrap_or(if self.r3.ext { 1024 } else { 256 });
        let title = format!("Path Grid - {}", self.r3.title);
        self.open_tool(super::ui::Kind::PgDlg(PgDlg { gran, keep: false, ask: false, last_search: None, find_note: String::new() }), &title, [500.0, 236.0]);
    }

    /// выйти из режима; save = записать правки в активный плагин, иначе вернуть сетку из файлов
    pub fn pg_stop(&mut self, save: bool) {
        let dirty = std::mem::take(&mut self.r3.pg_dirty);
        if save && !dirty.is_empty() { self.pg_commit(dirty); }
        else if !dirty.is_empty() { self.r3.reload = true; }
        if !self.r3.pg_dirty.is_empty() { return; }
        self.r3.pg_edit = false; self.r3.pg_sel.clear(); self.r3.pg_drag = None;
        self.r3.pg_error = false;
    }

    /// переключатель на панели инструментов
    pub fn pg_toggle(&mut self) {
        if !self.r3.pg_edit { self.pg_start(); }
        else if self.r3.pg_dirty.is_empty() { self.pg_stop(false); }
        else { self.log(if super::i18n::is_ru() { "Путевая сетка изменена: закончи кнопкой Save или Cancel в форме Path Grid" } else { "The path grid was changed: finish with Save or Cancel in the Path Grid form" }); }
    }

    pub fn pg_dialog(&mut self, ui: &mut egui::Ui, s: &mut PgDlg) -> bool {
        use super::dialogs::Lay;
        use super::widgets as w;
        let l = Lay::begin(ui, [500.0, 236.0], 30.0);
        if !self.r3.pg_edit { return true; }
        // каждая завершённая правка сразу пишется в активный плагин: это один шаг Undo, плагин получает звёздочку
        if !self.r3.pg_dirty.is_empty() && !self.files.is_empty() && self.r3.pg_drag.is_none() && !self.r3.pg_error {
            let dirty = std::mem::take(&mut self.r3.pg_dirty);
            let grp = if dirty.len() > 1 { self.new_undo_group() } else { 0 };
            self.undo_group = grp;
            self.pg_commit(dirty);
            self.undo_group = 0;
        }
        if l.btn(ui, 28.0, 14.0, 204.0, 34.0, "Generate Default Grid", !self.files.is_empty()) {
            let g = self.r3.pg_generate(s.gran, s.keep);
            for k in g { if !self.r3.pg_dirty.contains(&k) { self.r3.pg_dirty.push(k); } }
        }
        l.at(ui, 36.0, 62.0, 200.0, 28.0, |ui, _| { w::cbox(ui, &mut s.keep, "Save User Points"); });
        l.lab(ui, 255.0, 46.0, "Granularity:");
        l.at(ui, 362.0, 30.0, 108.0, 32.0, |ui, rw| {
            w::combo_ui(ui, "pg_gran", rw, &s.gran.to_string(), |ui| {
                for v in [32u16, 64, 128, 256, 512, 1024, 2048, 4096] { if ui.selectable_label(s.gran == v, v.to_string()).clicked() { s.gran = v; } }
            });
        });
        let isolated = l.btn(ui, 28.0, 101.0, 140.0, 32.0, "Find Isolated Point", true);
        let underwater = l.btn(ui, 180.0, 101.0, 140.0, 32.0, "Find Below Water", true);
        let terrain = l.btn(ui, 332.0, 101.0, 140.0, 32.0, "Find Below Terrain", self.r3.ext);
        let search = if isolated { Some(PointSearch::Isolated) }
            else if underwater { Some(PointSearch::Underwater) }
            else if terrain { Some(PointSearch::BelowTerrain) }
            else { None };
        if let Some(search) = search {
            use super::i18n::tl;
            let water = self.r3.path_water_level();
            let decoded = (search != PointSearch::Isolated && self.r3.ext).then(|| {
                self.r3.land_src.get(&self.r3.grid)
                    .and_then(|&(f, r)| super::landedit::decode_heights(self.files[f].raw(r)))
            }).flatten();
            let edited = self.r3.land_over.get(&self.r3.grid).filter(|_| self.r3.ext).cloned();
            let land = edited.as_deref().or(decoded.as_deref());
            s.find_note = match self.r3.pg_focus_point(search, s.last_search == Some(search), water, land) {
                Some((index, at, total)) => format!("{} #{index} ({at}/{total})", tl("Point")),
                None => tl(match search {
                    PointSearch::Isolated => "No isolated points.",
                    PointSearch::Underwater => "No points below water level.",
                    PointSearch::BelowTerrain if land.is_none() => "No terrain data for this cell.",
                    PointSearch::BelowTerrain => "No points to raise to the terrain.",
                }).to_string(),
            };
            s.last_search = Some(search);
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            if self.st.sep_windows {
                ui.ctx().request_repaint_of(egui::ViewportId::from_hash_of(("mfrcs_main", 1usize, self.layout_gen)));
            }
        }
        if !s.find_note.is_empty() {
            l.labc_fit(ui, 250.0, 154.0, &s.find_note, 440.0);
        }
        let mut close = false;
        if l.btn(ui, 193.0, 179.0, 114.0, 36.0, "Close", true) { self.pg_stop(!self.files.is_empty()); close = !self.r3.pg_edit; }
        // закрытие крестиком: при несохранённых правках спрашиваем, при чистой сетке просто выходим из режима
        if s.ask {
            let mut choice = 0;
            let rc = ui.max_rect();
            egui::Area::new(egui::Id::new(("pgask", ui.id()))).order(egui::Order::Foreground).fixed_pos(egui::Pos2::new(rc.center().x - 170.0, rc.center().y - 50.0)).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.label(super::i18n::tl("The path grid was changed. Save the changes or discard them?"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if super::widgets::button_sz(ui, Some([96.0, 26.0]), !self.files.is_empty(), super::i18n::tl("Save")).clicked() { choice = 1; }
                        if super::widgets::button_sz(ui, Some([96.0, 26.0]), true, super::i18n::tl("Discard")).clicked() { choice = 2; }
                        if super::widgets::button_sz(ui, Some([110.0, 26.0]), true, super::i18n::tl("Keep editing")).clicked() { choice = 3; }
                    });
                });
            });
            match choice { 1 => { self.pg_stop(true); close = !self.r3.pg_edit; } 2 => { self.pg_stop(false); close = true; } 3 => s.ask = false, _ => {} }
        }
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{audit_tests, render::{Camera, PickData}};
    use egui::{Event, Key, Modifiers, PointerButton, RawInput, Vec2};
    use serde_json::json;

    const GRID: (i32, i32) = (0, 0);

    fn pointer(x: f32, y: f32) -> PgIn<'static> {
        PgIn {
            lp: false, add_point: false, lr: false, b_pri: false,
            ptr: Pos2::new(x, y), ray: Some(([0.0, 0.0, 100.0], [0.0, 0.0, -1.0])),
            ray_any: Some(([0.0, 0.0, 100.0], [0.0, 0.0, -1.0])),
            zdown: false, ctrl: false, presses: &[], keys_ok: true,
            vp: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.],
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(100., 100.)),
        }
    }

    #[test]
    fn path_grid_edit_tools_link_unlink_move_delete_and_deselect() {
        let mut r = R3::default();
        r.pg_edit = true;
        let mut grid = PGrid::new(false, GRID, "Fixture");
        grid.add_point([0., 0., 0.]);
        grid.add_point([1., 0., 0.]);
        r.pg.push(grid);
        r.pg_input(&PgIn { lp: true, ..pointer(50., 50.) });
        assert_eq!(r.pg_sel, vec![(GRID, 0)]);
        r.pg_input(&PgIn { lr: true, ..pointer(50., 50.) });

        let click_link = PgIn { lp: true, ctrl: true, ..pointer(100., 50.) };
        assert_eq!(r.pg_input(&click_link), vec![GRID]);
        assert!(r.pg[0].edges.contains(&(0, 1)));
        assert_eq!(r.pg_input(&click_link), vec![GRID]);
        assert!(r.pg[0].edges.is_empty());
        assert_eq!(r.pg_input(&PgIn { presses: &[Key::K], ..pointer(100., 50.) }), vec![GRID]);
        assert!(r.pg[0].edges.contains(&(0, 1)));
        r.pg_input(&PgIn { presses: &[Key::Escape], ..pointer(100., 50.) });
        assert!(r.pg_sel.is_empty() && r.pg_edit);

        r.pg_input(&PgIn { lp: true, ..pointer(50., 50.) });
        r.pg_input(&PgIn {
            b_pri: true, ray_any: Some(([12., 3., 100.], [0., 0., -1.])), ..pointer(60., 55.)
        });
        assert_eq!(r.pg[0].pts[0], [12, 3, 0]);
        r.pg_input(&PgIn { b_pri: true, zdown: true, ..pointer(60., 44.) });
        r.pg_input(&PgIn { b_pri: true, zdown: true, ..pointer(60., 28.) });
        assert!(r.pg[0].pts[0][2] > 0);
        assert_eq!(r.pg_input(&PgIn { lr: true, ..pointer(60., 28.) }), vec![GRID]);
        assert_eq!(r.pg_input(&PgIn { presses: &[Key::Delete], ..pointer(60., 28.) }), vec![GRID]);
        assert_eq!(r.pg[0].pts, vec![[1, 0, 0]]);
        assert!(r.pg[0].edges.is_empty());
        r.pg_input(&PgIn { presses: &[Key::Escape], ..pointer(60., 28.) });
        assert!(!r.pg_edit);
    }

    #[test]
    fn path_grid_search_selects_and_wraps_each_kind_independently() {
        let mut r = R3::default();
        let mut grid = PGrid::new(false, GRID, "Fixture");
        for point in [[0., 0., 62.], [1., 0., 100.], [0., 1., 79.], [1., 1., 200.]] {
            grid.add_point(point);
        }
        grid.toggle_edge(0, 1);
        r.pg.push(grid);
        assert_eq!(r.pg_focus_point(PointSearch::Isolated, false, Some(100.), None), Some((2, 1, 2)));
        let pos = r.cam.pos;
        assert_eq!(r.pg_focus_point(PointSearch::Isolated, true, Some(100.), None), Some((3, 2, 2)));
        assert_ne!(r.cam.pos, pos);
        assert_eq!(r.pg_focus_point(PointSearch::Isolated, true, Some(100.), None), Some((2, 1, 2)));
        assert_eq!(r.pg_focus_point(PointSearch::Underwater, false, Some(100.), None), Some((0, 1, 2)));
        assert_eq!(r.pg_focus_point(PointSearch::Underwater, true, Some(100.), None), Some((2, 2, 2)));
        assert_eq!(r.pg_focus_point(PointSearch::Underwater, true, Some(100.), None), Some((0, 1, 2)));
        assert_eq!(r.pg_focus_point(PointSearch::Underwater, true, None, None), None);
        r.pg[0].toggle_edge(2, 3);
        assert_eq!(r.pg_focus_point(PointSearch::Isolated, false, Some(100.), None), None);
        assert_eq!(r.pg_sel, vec![(GRID, 0)]);
        assert!(point_is_underwater(-10, Some(0.), Some(-40.), true));
        assert!(!point_is_underwater(-10, Some(0.), Some(30.), true));
    }

    #[test]
    fn terrain_search_cycles_only_points_the_scan_would_raise() {
        let mut r = R3::default();
        r.ext = true;
        let mut grid = PGrid::new(true, GRID, "Fixture");
        for point in [[0., 0., 62.], [1., 0., 97.], [0., 1., 79.], [1., 1., 200.], [2., 2., 5.]] {
            grid.add_point(point);
        }
        grid.toggle_edge(0, 1);
        grid.toggle_edge(2, 3);
        r.pg.push(grid);
        let terrain = vec![100.; 65 * 65];
        let search = |r: &mut R3, next| {
            r.pg_focus_point(PointSearch::BelowTerrain, next, Some(0.), Some(&terrain))
        };
        assert_eq!(search(&mut r, false), Some((0, 1, 2)));
        assert!(r.cam.pos[2] > 100.);
        assert_eq!(search(&mut r, true), Some((2, 2, 2)));
        assert_eq!(search(&mut r, true), Some((0, 1, 2)));
        assert_eq!(r.pg[0].pts[0][2], 62);
        r.pg[0] = PGrid::new(false, GRID, "Interior");
        r.ext = false;
        assert_eq!(search(&mut r, false), None);
    }

    #[test]
    fn path_grid_generation_can_preserve_manually_placed_points() {
        let mut r = R3::default();
        r.ext = true;
        r.land_tris.push(PickData { parts: vec![(
            vec![[0.,0.,0.], [8192.,0.,0.], [8192.,8192.,0.], [0.,8192.,0.]],
            vec![0,1,2,0,2,3], true
        )] });
        let mut grid = PGrid::new(true, GRID, "");
        grid.add_point([12., 12., 0.]);
        grid.add_point([28., 12., 0.]);
        grid.toggle_edge(0, 1);
        r.pg.push(grid);
        assert_eq!(r.pg_generate(4096, true), vec![GRID]);
        assert_eq!(&r.pg[0].pts[..2], &[[12, 12, 0], [28, 12, 0]]);
        assert!(r.pg[0].edges.contains(&(0, 1)));
        assert!(r.pg[0].auto.iter().any(|a| *a != 0));
        assert_eq!(r.pg_generate(4096, false), vec![GRID]);
        assert!(r.pg[0].auto.iter().all(|a| *a != 0));
        assert!(!r.pg[0].pts.contains(&[12, 12, 0]));
    }

    #[test]
    fn render_window_right_click_adds_and_undoes_a_point_without_drag_additions() {
        let mut app = audit_tests::app();
        app.st.sep_windows = false;
        let cell = app.insert_value(*b"CELL", json!({
            "type": "Cell", "flags": "", "name": "Path grid mouse",
            "data": {"flags": "IS_INTERIOR", "grid": [0, 0]}, "references": []
        })).unwrap();
        let mut grid = PGrid::new(false, GRID, "Path grid mouse");
        grid.add_point([0., 0., 0.]);
        let record = app.insert_value(*b"PGRD", grid.to_json(None)).unwrap();
        app.r3_load_cell(cell.0, cell.1);
        app.pg_start();
        app.r3.fit_cam = None;
        app.r3.cam = Camera { pos: [0., -300., 260.], yaw: 0., pitch: -0.65 };
        let ctx = egui::Context::default();
        let size = Vec2::new(900.0, 600.0);
        let mut time = 0.0;
        let mut frame = |app: &mut App, events| {
            time += 0.07;
            let _ = ctx.run(RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(time), events, ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| app.render_window(ui));
            });
        };
        let button = |pos, button, pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        frame(&mut app, vec![]);
        let a = Pos2::new(605., 303.);
        let b = Pos2::new(700., 303.);
        frame(&mut app, vec![Event::PointerMoved(a), button(a, PointerButton::Secondary, true)]);
        frame(&mut app, vec![Event::PointerMoved(b)]);
        frame(&mut app, vec![button(b, PointerButton::Secondary, false)]);
        assert_eq!(app.r3.pg[0].pts.len(), 1);
        frame(&mut app, vec![Event::PointerMoved(a), button(a, PointerButton::Secondary, true)]);
        frame(&mut app, vec![button(a, PointerButton::Secondary, false)]);
        assert_eq!(app.r3.pg[0].pts.len(), 2);
        assert_eq!(app.r3.pg_sel, vec![(GRID, 1)]);
        assert!(app.add_menu.is_none());
        let dirty = std::mem::take(&mut app.r3.pg_dirty);
        app.pg_commit(dirty);
        let saved = (app.files[record.0].record_json(record.1).unwrap())["points"].as_array().unwrap().len();
        assert_eq!(saved, 2);
        app.do_undo();
        frame(&mut app, vec![]);
        assert_eq!(app.r3.pg[0].pts.len(), 1);
        assert!(app.r3.pg_sel.is_empty());
        app.do_redo();
        frame(&mut app, vec![]);
        assert_eq!(app.r3.pg[0].pts.len(), 2);

        let c = Pos2::new(620., 400.);
        for pressed in [true, false, true, false] {
            frame(&mut app, vec![Event::PointerMoved(c), button(c, PointerButton::Primary, pressed)]);
        }
        assert_eq!(app.r3.pg[0].pts.len(), 3);
    }
    #[test]
    #[ignore = "requires the local tester ESP"]
    fn scuttling_void_has_seven_connected_points_below_water() {
        let mut app = audit_tests::app();
        let file = mfrcs::core::PluginFile::open(
            "../../../Data Files/EDIT_The Doors of Oblivion 1.4_RUS.esp", Some("windows-1251")
        ).unwrap();
        app.files = vec![file];
        app.active = Some(0);
        app.rebuild();
        let cell = app.find_winner(b"CELL", "Oblivion, Scuttling Void").unwrap();
        app.r3_load_cell(cell.0, cell.1);
        assert_eq!(app.r3.path_water_level(), Some(100.));
        assert_eq!(app.r3.pg[0].pts.len(), 84);
        assert_eq!(app.r3.pg[0].components(), 1);
        assert_eq!(app.r3.pg_focus_point(PointSearch::Isolated, false, Some(100.), None), None);
        for at in 0..8 {
            let index = 77 + at % 7;
            assert_eq!(app.r3.pg_focus_point(PointSearch::Underwater, at > 0, Some(100.), None),
                Some((index, at % 7 + 1, 7)));
        }
    }

}
