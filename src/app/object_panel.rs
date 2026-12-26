use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, TextureHandle, Ui, Vec2};

use super::{grid, i18n::tl, ui::App};

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
enum TileModel {
    Mesh(String, u8),
    Portrait(Portrait),
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct Portrait {
    head: String,
    hair: Option<String>,
    skeleton: &'static str,
}

impl Portrait {
    pub fn of(files: &[mfrcs::core::PluginFile], win: &HashMap<(String, String), (usize, usize)>, file: usize, record: usize) -> Option<Self> {
        use super::render::{le_u32, subs, text};
        let f = &files[file];
        let mut head = String::new();
        let mut hair = String::new();
        let mut race = String::new();
        let mut female = false;
        for (tag, bytes) in subs(f.raw(record)) {
            match &tag {
                b"BNAM" => head = text(f.enc, bytes),
                b"KNAM" => hair = text(f.enc, bytes),
                b"RNAM" => race = text(f.enc, bytes).to_lowercase(),
                b"FLAG" => female = le_u32(bytes, 0) & 1 != 0,
                _ => {}
            }
        }
        let model = |id: &str| {
            let &(file, record) = win.get(&("BODY".into(), id.to_lowercase()))?;
            let file = &files[file];
            if file.recs[record].deleted() { return None; }
            subs(file.raw(record)).into_iter().find_map(|(tag, bytes)| {
                if &tag != b"MODL" { return None; }
                let path = text(file.enc, bytes).replace('/', "\\").to_lowercase();
                (!path.trim().is_empty()).then_some(path)
            })
        };
        let skeleton = if race.contains("khajiit") || race.contains("argonian") {
            "base_animkna.nif"
        } else if female {
            "base_anim_female.nif"
        } else {
            "base_anim.nif"
        };
        Some(Self { head: model(&head)?, hair: model(&hair), skeleton })
    }

    fn render(
        &self,
        assets: &mut super::assets::Assets,
        skeletons: &mut HashMap<&'static str, Option<super::nifview::Skel>>,
        yaw: f32,
    ) -> Option<Vec<u8>> {
        let skeleton = skeletons.entry(self.skeleton).or_insert_with(|| {
            assets.read("Meshes", self.skeleton)
                .and_then(|bytes| super::nifview::skeleton(&bytes).ok())
                .or_else(|| assets.read("Meshes", "base_anim.nif").and_then(|bytes| super::nifview::skeleton(&bytes).ok()))
        }).as_ref()?;
        let head = assets.read("Meshes", &self.head)?;
        let mut parts = super::nifview::extract_on(&head, skeleton, "Head").ok()?;
        if let Some(bytes) = self.hair.as_deref().and_then(|path| assets.read("Meshes", path)) {
            if let Ok(hair) = super::nifview::extract_on(&bytes, skeleton, "Head") { parts.extend(hair); }
        }
        super::nifview::portrait_render(parts, yaw, &mut |image| assets.rgba("Textures", image)).ok()
    }
}

type View = (TileModel, i32);
// больше числа плиток, видимых сразу в двух панелях на 1440p+: иначе видимые вытесняли друг друга и рисовались по кругу.
// Миниатюра 256×256 RGBA — 256 КБ, предел — около 128 МБ
const CACHE_LIMIT: usize = 512;
const QUEUE_LIMIT: usize = 12;
pub(super) const TILE_SCALES: [(&str, f32); 4] = [("1×", 1.), ("1.5×", 1.5), ("2×", 2.), ("3×", 3.)];
type Thumbnail = (View, Option<Vec<u8>>);

#[derive(Default)]
struct Work {
    waiting: VecDeque<View>,
    // Includes finished work until the UI receives it, so results use the same budget as queued work.
    submitted: HashSet<View>,
    closed: bool,
}

impl Work {
    fn refresh(&mut self, panes: &[Vec<View>; 2]) {
        self.waiting.clear();
        let limit = QUEUE_LIMIT.min((QUEUE_LIMIT + 1).saturating_sub(self.submitted.len()));
        for index in 0..panes[0].len().max(panes[1].len()) {
            for pane in panes {
                if self.waiting.len() == limit { return; }
                if let Some(view) = pane.get(index) {
                    if !self.submitted.contains(view) && !self.waiting.contains(view) {
                        self.waiting.push_back(view.clone());
                    }
                }
            }
        }
    }

    fn take_next(&mut self) -> Option<View> {
        let view = self.waiting.pop_front()?;
        self.submitted.insert(view.clone());
        Some(view)
    }
}

struct Worker {
    work: Arc<(Mutex<Work>, Condvar)>,
    results: Receiver<Thumbnail>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let (state, ready) = &*self.work;
        let mut work = state.lock().unwrap_or_else(|e| e.into_inner());
        work.closed = true;
        work.waiting.clear();
        ready.notify_one();
    }
}

#[derive(Default)]
pub struct Tiles {
    worker: Option<Worker>,
    failed: bool,
    requests: [Vec<View>; 2],
    images: HashMap<View, Option<TextureHandle>>,
    order: VecDeque<View>,
}

impl Tiles {
    pub(super) fn poll(&mut self, ctx: &egui::Context, game: PathBuf, paths: super::assets::DataPaths) {
        if self.worker.is_none() && !self.failed {
            let work = Arc::new((Mutex::new(Work::default()), Condvar::new()));
            let inbox = Arc::clone(&work);
            let (ready, results) = mpsc::channel();
            let context = ctx.clone();
            match std::thread::Builder::new().name("object-thumbnails".into()).spawn(move || {
                let mut assets = super::assets::Assets::with_paths(game, paths);
                let mut skeletons = HashMap::new();
                let (state, changed) = &*inbox;
                loop {
                    let key = {
                        let work = state.lock().unwrap_or_else(|e| e.into_inner());
                        let mut work = changed.wait_while(work, |w| !w.closed && w.waiting.is_empty())
                            .unwrap_or_else(|e| e.into_inner());
                        if work.closed { break; }
                        work.take_next().expect("worker has queued work")
                    };
                    let yaw = key.1 as f32 * 45.;
                    let pixels = match &key.0 {
                        TileModel::Mesh(path, pitch) => model_preview(&mut assets, path, yaw, *pitch),
                        TileModel::Portrait(portrait) => portrait.render(&mut assets, &mut skeletons, yaw),
                    };
                    if ready.send((key, pixels)).is_err() { break; }
                    context.request_repaint_of(egui::ViewportId::ROOT);
                }
            }) {
                Ok(_) => self.worker = Some(Worker { work, results }),
                Err(_) => self.failed = true,
            }
        }
        let Some(worker) = &self.worker else { return };
        for (key, output) in worker.results.try_iter() {
            worker.work.0.lock().unwrap_or_else(|e| e.into_inner()).submitted.remove(&key);
            if self.order.len() == CACHE_LIMIT {
                if let Some(old) = self.order.pop_front() { self.images.remove(&old); }
            }
            let texture = output.map(|pixels| {
                let size = super::nifview::SIZE;
                let image = egui::ColorImage::from_rgba_unmultiplied([size, size], &pixels);
                ctx.load_texture(format!("object/{:?}#{}", key.0, key.1), image, egui::TextureOptions::LINEAR)
            });
            self.order.push_back(key.clone());
            self.images.insert(key, texture);
        }
    }

    pub(super) fn dispatch(&mut self) {
        if let Some(worker) = &self.worker {
            let (state, ready) = &*worker.work;
            let mut work = state.lock().unwrap_or_else(|e| e.into_inner());
            work.refresh(&self.requests);
            if !work.waiting.is_empty() { ready.notify_one(); }
        }
        self.requests.iter_mut().for_each(Vec::clear);
    }

    fn image(&mut self, model: &TileModel, yaw: i32, default_yaw: i32, pane: Option<bool>) -> Option<&TextureHandle> {
        let key = (model.clone(), yaw);
        if let Some(palette) = pane.filter(|_| !self.images.contains_key(&key)) {
            let requests = &mut self.requests[usize::from(palette)];
            if requests.len() < QUEUE_LIMIT + 1 && !requests.contains(&key) {
                requests.push(key.clone());
            }
        }
        self.images.get(&key).or_else(|| {
            if yaw == default_yaw { None } else { self.images.get(&(model.clone(), default_yaw)) }
        }).and_then(Option::as_ref)
    }
}

/// значки для плиток без видимой модели (свои рисунки, 256x256 с прозрачностью)
const TILE_ICONS: [(&str, &[u8]); 5] = [
    ("light", include_bytes!("../../assets/tileicons/tile_light.png")),
    ("fire", include_bytes!("../../assets/tileicons/tile_fire.png")),
    ("magic", include_bytes!("../../assets/tileicons/tile_magic.png")),
    ("smoke", include_bytes!("../../assets/tileicons/tile_smoke.png")),
    ("missing", include_bytes!("../../assets/tileicons/tile_missing.png")),
];

/// значок на том же фоне, что и рендер модели
pub(super) fn icon_preview(kind: &str) -> Option<Vec<u8>> {
    let bytes = TILE_ICONS.iter().find(|icon| icon.0 == kind)?.1;
    let size = super::nifview::SIZE;
    let mut image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.to_rgba8();
    if image.width() as usize != size || image.height() as usize != size {
        image = image::imageops::resize(&image, size as u32, size as u32, image::imageops::FilterType::Triangle);
    }
    let mut out = vec![0u8; size * size * 4];
    for y in 0..size {
        let bg = (62.0 + 26.0 * (1.0 - y as f32 / size as f32)) / 255.0;
        let back = [bg, bg, (bg * 1.1).min(1.0)];
        for x in 0..size {
            let px = image.get_pixel(x as u32, y as u32).0;
            let alpha = f32::from(px[3]) / 255.0;
            let o = (y * size + x) * 4;
            for k in 0..3 {
                out[o + k] = ((f32::from(px[k]) / 255.0 * alpha + back[k] * (1.0 - alpha)) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            out[o + 3] = 255;
        }
    }
    Some(out)
}

/// в рендере есть что-то кроме фона (частицы и прозрачная геометрия дают пустой кадр)
fn has_visible_pixels(pixels: &[u8]) -> bool {
    let size = super::nifview::SIZE;
    let mut changed = 0;
    for (i, px) in pixels.chunks_exact(4).enumerate() {
        let bg = 62.0 + 26.0 * (1.0 - (i / size) as f32 / size as f32);
        let back = [bg, bg, (bg * 1.1).min(255.0)];
        if (0..3).any(|k| (f32::from(px[k]) - back[k]).abs() > 10.0) {
            changed += 1;
            if changed > size * size / 2000 { return true; }
        }
    }
    false
}

/// у анимированных моделей геометрия бывает только в x-версии (r\xKwama Warior.nif)
fn x_model(path: &str) -> Option<String> {
    let (dir, file) = path.rsplit_once('\\').map_or(("", path), |(d, f)| (d, f));
    if file.is_empty() || file.starts_with(['x', 'X']) { return None; }
    Some(if dir.is_empty() { format!("x{file}") } else { format!("{dir}\\x{file}") })
}

/// какой значок показать вместо модели, которую не видно
pub(super) fn icon_for_model(path: &str, nif: Option<&[u8]>) -> &'static str {
    let name = path.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&["fire", "flame", "torch", "lava", "ember", "brazier", "candle", "burn"]) { return "fire"; }
    if has(&["smoke", "mist", "steam", "fog", "dust", "cloud", "vapor", "geyser"]) { return "smoke"; }
    let particles = nif.and_then(|bytes| super::nifview::extract(bytes, false).ok())
        .is_some_and(|parts| parts.iter().any(|part| part.bill));
    if particles || name.starts_with("e\\") || has(&["\\e\\", "vfx", "magic", "spell", "glow"]) { return "magic"; }
    "missing"
}

/// рендер модели для плитки и всплывающего предпросмотра; "?значок" — сразу значок.
/// Пустой кадр — попытка x-версии модели, затем тематический значок
pub(super) fn model_preview(assets: &mut super::assets::Assets, path: &str, yaw: f32, pitch: u8) -> Option<Vec<u8>> {
    if let Some(kind) = path.strip_prefix('?') { return icon_preview(kind); }
    fn render(assets: &mut super::assets::Assets, nif: &[u8], yaw: f32, pitch: u8) -> Option<Vec<u8>> {
        super::nifview::tile_render(nif, yaw, pitch, &mut |image| assets.rgba("Textures", image)).ok()
            .filter(|pixels| has_visible_pixels(pixels))
    }
    let nif = assets.read("Meshes", path);
    if let Some(pixels) = nif.as_deref().and_then(|bytes| render(assets, bytes, yaw, pitch)) { return Some(pixels); }
    if let Some(x) = x_model(path) {
        if let Some(pixels) = assets.read("Meshes", &x).and_then(|bytes| render(assets, &bytes, yaw, pitch)) { return Some(pixels); }
    }
    icon_preview(icon_for_model(path, nif.as_deref()))
}

pub(super) struct Tile {
    pub id: String,
    pub name: String,
    pub script: String,
    pub mesh: String,
    pub default_yaw: i32,
    pub pitch: u8,
    pub portrait: Option<Portrait>,
    pub fallback_icon: Option<egui::TextureId>,
    /// значок вместо модели, если у записи нет модели (свет без меша)
    pub empty_icon: Option<&'static str>,
    pub selected: bool,
    pub category: Option<(&'static str, Option<egui::TextureId>)>,
}

pub(super) fn tile_grid(
    ui: &mut Ui, key: egui::Id, size: Vec2, count: usize, scale: f32, thumbs: &mut Tiles,
    palette: bool, mut item: impl FnMut(usize) -> Tile, id_at: impl Fn(usize) -> String,
    mut details: impl FnMut(&mut Ui, usize), menu: &mut impl FnMut(&mut Ui, usize),
) -> grid::GridOut {
    let mut out = grid::GridOut::default();
    let spacing = ui.spacing().item_spacing;
    let columns = (size.x / (132. * scale)).floor().max(1.) as usize;
    let width = ((size.x - 16. + spacing.x) / columns as f32 - spacing.x).clamp(1., 166. * scale);
    let preview_size = (104. * scale).min((width - 8.).max(1.));
    let line = ui.text_style_height(&egui::TextStyle::Small);
    let text_rows = if palette { 3. } else { 2. };
    let row_height = preview_size + line * text_rows + 13.;
    let rows = count.div_ceil(columns);
    let rotation_key = key.with("rotation");
    let mut rotation = ui.data(|d| d.get_temp::<(String, String, i32)>(rotation_key));
    let mut rotated = false;
    let goto = ui.data_mut(|d| d.remove_temp::<usize>(key.with("tile_goto")));
    let area = egui::ScrollArea::vertical().id_salt(key).auto_shrink([false; 2]).max_height(size.y);
    let body = area.show_rows(ui, row_height, rows, |ui, visible| {
        let origin = ui.next_widget_position();
        if let Some(index) = goto.filter(|&i| i < count) {
            let delta = (index / columns) as f32 - visible.start as f32;
            ui.scroll_to_rect(Rect::from_min_size(origin + Vec2::new(0., delta * (row_height + spacing.y)), Vec2::new(width, row_height)), None);
        }
        for row in visible {
            ui.horizontal(|ui| {
                for i in row * columns..((row + 1) * columns).min(count) {
                    let Tile { id, name, script, mesh, default_yaw, pitch, portrait, selected, category, fallback_icon, empty_icon } = item(i);
                    let has_portrait = portrait.is_some();
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, row_height), Sense::click_and_drag());
                    let mut yaw = rotation.as_ref().filter(|(record, model, _)| record == &id && model == &mesh).map_or(default_yaw, |(_, _, yaw)| *yaw);
                    if response.hovered() && (!mesh.is_empty() || has_portrait) && !ui.ctx().wants_keyboard_input() {
                        let step = ui.input_mut(|input| {
                            let e = input.consume_key(egui::Modifiers::NONE, egui::Key::E);
                            let q = input.consume_key(egui::Modifiers::NONE, egui::Key::Q);
                            i32::from(e) - i32::from(q)
                        });
                        if step != 0 {
                            yaw = (yaw + step).rem_euclid(8);
                            let view = (id.clone(), mesh.clone(), yaw);
                            ui.data_mut(|d| d.insert_temp(rotation_key, view.clone()));
                            rotation = Some(view);
                            rotated = true;
                        }
                    }
                    let painter = ui.painter().with_clip_rect(rect);
                    let tint = if selected { ui.visuals().selection.bg_fill } else { ui.visuals().faint_bg_color };
                    painter.rect_filled(rect.shrink(1.), 4., tint);
                    let pane = ui.is_rect_visible(rect).then_some(palette);
                    let model = portrait.map(TileModel::Portrait).or_else(|| {
                        let path = mesh.replace('/', "\\").to_lowercase();
                        let path = path.strip_prefix("meshes\\").unwrap_or(&path);
                        if path.is_empty() { empty_icon.map(|icon| TileModel::Mesh(format!("?{icon}"), pitch)) }
                        else { Some(TileModel::Mesh(path.to_owned(), pitch)) }
                    });
                    if let Some(texture) = model.as_ref().and_then(|model| thumbs.image(model, yaw, default_yaw, pane)) {
                        let preview = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 3. + preview_size * 0.5), Vec2::splat(preview_size));
                        painter.image(texture.id(), preview, Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)), Color32::WHITE);
                    } else if pane.is_some() {
                        if let Some(icon) = fallback_icon {
                            let center = Pos2::new(rect.center().x, rect.top() + 3. + preview_size * 0.5);
                            let size = (preview_size * 0.46).min(64.);
                            painter.circle_filled(center, size * 0.68, ui.visuals().widgets.inactive.weak_bg_fill);
                            painter.image(icon, Rect::from_center_size(center, Vec2::splat(size)),
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)), Color32::WHITE);
                        }
                    }
                    let text = if selected { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
                    let font = egui::TextStyle::Small.resolve(ui.style());
                    let mut job = egui::text::LayoutJob::simple(id.clone(), font.clone(), text, (rect.width() - 8.).max(1.));
                    job.wrap.max_rows = 2;
                    job.halign = egui::Align::Center;
                    let label = painter.layout_job(job);
                    let label_y = rect.top() + preview_size + 5.;
                    painter.galley(Pos2::new(rect.center().x, label_y), label, text);
                    if let Some((title, icon)) = category {
                        let y = label_y + line * 2. + 3.;
                        let label = painter.layout_no_wrap(title.to_owned(), font, text);
                        let icon_width = if icon.is_some() { line + 3. } else { 0. };
                        let left = rect.center().x - (label.size().x + icon_width) * 0.5;
                        if let Some(icon) = icon {
                            painter.image(icon, Rect::from_min_size(Pos2::new(left, y), Vec2::splat(line)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)), Color32::WHITE);
                        }
                        painter.galley(Pos2::new(left + icon_width, y), label, text);
                    }
                    if response.hovered() && !ui.input(|input| input.pointer.any_down()) {
                        let ctx = ui.ctx();
                        let time = ui.input(|input| input.time);
                        let hover_key = key.with("tile_hover");
                        let pass = ctx.cumulative_pass_nr();
                        let start = ui.data_mut(|data| {
                            let previous = data.get_temp::<(egui::Id, f64, u64)>(hover_key);
                            let start = previous.filter(|(widget, _, last)| *widget == response.id && pass.saturating_sub(*last) <= 1)
                                .map_or(time, |(_, start, _)| start);
                            data.insert_temp(hover_key, (response.id, start, pass));
                            start
                        });
                        let delay = ui.style().interaction.tooltip_delay as f64;
                        if time - start < delay {
                            ctx.request_repaint_after(std::time::Duration::from_secs_f64(delay - (time - start)));
                        } else if let Some(pointer) = ctx.pointer_hover_pos() {
                            egui::Area::new(key.with("tile_tooltip")).order(egui::Order::Tooltip)
                                .interactable(false).fixed_pos(pointer + Vec2::new(16., 22.)).show(ctx, |ui| {
                                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                                        ui.set_max_width(ui.spacing().tooltip_width);
                                        ui.strong(&id);
                                        for (label, value) in [(tl("Name"), &name), (tl("Script"), &script), (tl("Model"), &mesh)] {
                                            if !value.trim().is_empty() { ui.label(format!("{label}: {value}")); }
                                        }
                                        details(ui, i);
                                        if !mesh.is_empty() || has_portrait {
                                            ui.weak(super::rescleanup::tr("Q / E — повернуть модель", "Q / E — rotate model"));
                                        }
                                    });
                                });
                        }
                    }
                    if response.clicked() || response.secondary_clicked() {
                        grid::activate_list(ui, key);
                        out.click = Some(i);
                    }
                    if response.double_clicked() { out.dbl = Some(i); }
                    if response.drag_started_by(egui::PointerButton::Primary) { out.drag = Some(i); }
                    response.context_menu(|ui| menu(ui, i));
                }
            });
        }
    });
    if grid::list_active(ui, key, body.inner_rect) && !rotated {
        if let Some(index) = grid::prefix_target(ui, key, count, id_at) {
            out.click = Some(index);
            out.key = true;
            ui.data_mut(|d| d.insert_temp(key.with("tile_goto"), index));
            ui.ctx().request_repaint();
        }
    }
    out
}

impl App {
    pub(super) fn add_palette_items(&mut self, entries: impl IntoIterator<Item=(String, [u8; 4])>) {
        for (id, tag) in entries {
            if !self.palette_items.iter().any(|(existing, t)| *t == tag && existing.eq_ignore_ascii_case(&id)) {
                self.palette_items.push((id, tag));
            }
        }
    }

    fn palette_sets_ui(&mut self, ui: &mut Ui) {
        let name_id = ui.id().with("palette_set_name");
        let mut name = ui.data(|d| d.get_temp::<String>(name_id)).unwrap_or_default();
        let delete_id = name_id.with("delete");
        let mut pending_delete = ui.data(|d| d.get_temp::<String>(delete_id));
        let context_id = name_id.with("context");
        let mut context_set = ui.data(|d| d.get_temp::<String>(context_id));
        let mut ask_delete = None;
        let mut load = None;
        let mut save = false;
        let sets = egui::ComboBox::from_id_salt("palette_sets")
            .selected_text(tl("Palette sets"))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                for set in self.st.palette_sets.keys() {
                    ui.horizontal(|ui| {
                        let row = ui.selectable_label(context_set.as_ref() == Some(set), set);
                        if row.clicked() {
                            load = Some(set.clone());
                        }
                        if row.secondary_clicked() {
                            context_set = Some(set.clone());
                        }
                        if context_set.as_ref() == Some(set) && ui.button(tl("Delete set…")).clicked() {
                            ask_delete = Some(set.clone());
                        }
                    });
                }
                if !self.st.palette_sets.is_empty() { ui.separator(); }
                ui.add(egui::TextEdit::singleline(&mut name).hint_text(tl("Set name")));
                let can_save = !name.trim().is_empty() && !self.palette_items.is_empty();
                let label = if self.st.palette_sets.contains_key(name.trim()) { "Update set" } else { "Save set" };
                if ui.add_enabled(can_save, egui::Button::new(tl(label))).clicked() {
                    save = true;
                }
            });
        if load.is_some() || save || ask_delete.is_some() {
            ui.memory_mut(|memory| memory.close_popup());
            context_set = None;
        } else if sets.inner.is_none() {
            context_set = None;
        }
        if let Some(set) = load {
            self.palette_items = self.st.palette_sets[&set].clone();
            let unavailable = self.palette_items.iter().filter(|(id, tag)| {
                let key = (String::from_utf8_lossy(tag).into_owned(), id.to_lowercase());
                self.win.get(&key).is_none_or(|&(f, r)| self.files[f].recs[r].deleted())
            }).count();
            name = set;
            self.log(format!("{} {}. {} {}", tl("Palette set loaded:"), name, tl("Unavailable records:"), unavailable));
            ui.data_mut(|d| {
                d.remove::<(String, [u8; 4])>(egui::Id::new("palette_tiles").with("selected"));
            });
        }
        if save {
            name = name.trim().to_owned();
            self.st.palette_sets.insert(name.clone(), self.palette_items.clone());
            self.st.save();
            self.log(format!("{} {}", tl("Palette set saved:"), name));
        }
        if let Some(set) = pending_delete.as_deref() {
            let modal = egui::Modal::new(delete_id).show(ui.ctx(), |ui| {
                ui.set_max_width(360.);
                ui.label(tl("Delete this saved palette set?"));
                ui.label(egui::RichText::new(set).strong());
                ui.horizontal(|ui| {
                    let cancel = ui.button(tl("Cancel")).clicked();
                    let delete = ui.button(tl("Delete")).clicked();
                    (cancel, delete)
                }).inner
            });
            let (cancel, delete) = modal.inner;
            if delete {
                if let Some(entries) = self.st.palette_sets.remove(set) {
                    match self.st.save_result() {
                        Ok(()) => {
                            if name.trim() == set { name.clear(); }
                            self.log(format!("{} {set}", tl("Palette set deleted:")));
                        }
                        Err(err) => {
                            self.st.palette_sets.insert(set.to_owned(), entries);
                            self.log(format!("{} {err}", tl("Could not delete palette set:")));
                        }
                    }
                }
            }
            if cancel || delete || modal.should_close() { pending_delete = None; }
        }
        if ask_delete.is_some() {
            pending_delete = ask_delete;
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| {
            if let Some(set) = context_set { d.insert_temp(context_id, set); }
            else { d.remove::<String>(context_id); }
            if let Some(set) = pending_delete { d.insert_temp(delete_id, set); }
            else { d.remove::<String>(delete_id); }
            d.insert_temp(name_id, name);
        });
    }

    fn palette_contents(&mut self, ui: &mut Ui) {
        self.palette_sets_ui(ui);
        ui.add(egui::Label::new(tl("Drag records here from Object Window, then drag them into Render Window.")).wrap());
        self.icons.ensure(ui.ctx());
        let mut open = None;
        let mut remove = None;
        let mut drag = None;
        let category = |tag: &[u8; 4]| {
            let title = tl(super::ui::type_title(tag));
            let icon = self.tabs.iter().position(|tab| &tab.tag == tag)
                .and_then(|i| self.icons.tab.get(i)).map(TextureHandle::id);
            (title, icon)
        };
        let location = |id: &str, tag: &[u8; 4]| {
            self.win.get(&(String::from_utf8_lossy(tag).into_owned(), id.to_lowercase())).copied()
                .filter(|&(f, r)| !self.files[f].recs[r].deleted())
        };
        let mut menu = |ui: &mut Ui, index| {
            if ui.button(tl("Remove from object palette")).clicked() {
                remove = Some(index);
                ui.close_menu();
            }
        };
        if self.st.tiles {
            let key = egui::Id::new("palette_tiles");
            let selected_key = key.with("selected");
            let selected = ui.data(|d| d.get_temp::<(String, [u8; 4])>(selected_key));
            let entries = &self.palette_items;
            let out = tile_grid(ui, key, ui.available_size(), entries.len(), TILE_SCALES[self.st.tile_scale].1, &mut self.tiles, true, |index| {
                let (id, tag) = &entries[index];
                let record = location(id, tag).and_then(|(f, r)| self.files[f].record_json(r).ok());
                let field = |key| record.as_ref().and_then(|v| v.get(key)).and_then(serde_json::Value::as_str).unwrap_or("").to_owned();
                Tile {
                    id: id.clone(), name: field("name"), script: field("script"), mesh: field("mesh"),
                    default_yaw: if matches!(tag, b"CREA" | b"NPC_") { 4 } else { 0 },
                    pitch: if tag == b"WEAP" { 30 } else { 12 },
                    portrait: location(id, tag).filter(|_| tag == b"NPC_").and_then(|(file, record)| Portrait::of(&self.files, &self.win, file, record)),
                    selected: selected.as_ref() == Some(&entries[index]), category: Some(category(tag)), fallback_icon: category(tag).1,
                    empty_icon: (tag == b"LIGH").then_some("light"),
                }
            }, |i| entries[i].0.clone(), |ui, i| {
                let (id, tag) = &entries[i];
                if let Some((f, r)) = location(id, tag) {
                    if let (Some(tab), Ok(value)) = (self.tabs.iter().find(|tab| &tab.tag == tag), self.files[f].record_json(r)) {
                        let cx = super::columns::RowCx { names: &self.names, counts: &self.counts, ranks: &self.ranks };
                        let rec = &self.files[f].recs[r];
                        let cells = super::columns::full_row(tab, rec, &value, &cx, Some(f) == self.active);
                        super::columns::tile_details(ui, tab, &cells, Some(&value));
                    }
                } else {
                    ui.weak(tl("Record unavailable"));
                }
            }, &mut menu);
            if let Some(i) = out.click { ui.data_mut(|d| d.insert_temp(selected_key, entries[i].clone())); }
            if let Some(i) = out.dbl { open = location(&entries[i].0, &entries[i].1); }
            if let Some(i) = out.drag.filter(|&i| location(&entries[i].0, &entries[i].1).is_some()) { drag = Some(entries[i].clone()); }
        } else {
            egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                for (index, (id, tag)) in self.palette_items.iter().enumerate() {
                    let loc = location(id, tag);
                    let (title, icon) = category(tag);
                    let label = format!("{id}  —  {title}");
                    let button = match icon {
                        Some(icon) => egui::Button::image_and_text((icon, Vec2::splat(16.)), label),
                        None => egui::Button::new(label),
                    };
                    let r = ui.add_enabled(loc.is_some(), button.sense(Sense::click_and_drag()).min_size(Vec2::new(ui.available_width(), 22.)));
                    if r.double_clicked() { open = loc; }
                    if r.drag_started_by(egui::PointerButton::Primary) { drag = Some((id.clone(), *tag)); }
                    r.context_menu(|ui| menu(ui, index));
                }
            });
        }
        if let Some(index) = remove { self.palette_items.remove(index); }
        if let Some((f, r)) = open { self.open_editor(f, r); }
        if let Some(entry) = drag { self.dnd = Some(entry); self.dnd_more.clear(); }
    }

    fn palette_body(&mut self, ui: &mut Ui, pinned: &mut bool) {
        let pin_row = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(pin_row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.checkbox(pinned, egui::RichText::new(tl("Pin")).small())
                .on_hover_text(tl("Keep this window on top of the others"));
        });
        self.palette_contents(ui);
    }

    pub(super) fn object_palette(&mut self, ctx: &egui::Context) {
        self.palette_target = None;
        if !self.st.palette { return; }
        let id = egui::Id::new("object_palette");
        let pin_id = id.with("pin");
        let mut pinned = ctx.data(|data| data.get_temp::<bool>(pin_id)).unwrap_or(self.st.pin_default);
        let was_pinned = pinned;
        let embedded = |app: &mut Self, ctx: &egui::Context, pinned: &mut bool| {
            let result = egui::Window::new(tl("Object Palette")).id(id)
                .default_size([330., 340.]).min_size([200., 120.]).show(ctx, |ui| app.palette_body(ui, pinned));
            app.palette_target = result.and_then(|r| {
                let layer = r.response.layer_id;
                if *pinned { ctx.move_to_top(layer); }
                ctx.input(|i| i.viewport().inner_rect)
                    .map(|win| (r.response.rect.translate(win.min.to_vec2()), Some(layer)))
            });
        };
        if self.st.sep_windows {
            let viewport = egui::ViewportId::from_hash_of("object_palette");
            let level = if pinned { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
            let builder = egui::ViewportBuilder::default().with_title(tl("Object Palette"))
                .with_inner_size([340., 360.]).with_min_inner_size([200., 120.]).with_close_button(false).with_window_level(level);
            ctx.show_viewport_immediate(viewport, builder, |child, class| {
                if class == egui::ViewportClass::Embedded {
                    embedded(self, child, &mut pinned);
                } else {
                    if child.input(|i| i.viewport().close_requested()) {
                        child.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    }
                    self.palette_target = child.input(|i| i.viewport().inner_rect).map(|rect| (rect, None));
                    egui::CentralPanel::default().show(child, |ui| self.palette_body(ui, &mut pinned));
                }
                if child.input(|i| i.pointer.primary_down() || i.pointer.any_released()) { self.dnd_update(child); }
            });
        } else {
            embedded(self, ctx, &mut pinned);
        }
        if was_pinned != pinned {
            ctx.data_mut(|data| data.insert_temp(pin_id, pinned));
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires installed MFR assets"]
    fn npc_tiles_render_head_and_hair() {
        let game = PathBuf::from("../../..");
        let mut app = super::super::audit_tests::app();
        let master = game.join("Data Files/Morrowind.esm");
        app.files = vec![mfrcs::core::PluginFile::open(master.to_str().unwrap(), Some("windows-1251")).unwrap()];
        app.active = None;
        app.rebuild();
        let mut assets = super::super::assets::Assets::new(game);
        let mut skeletons = HashMap::new();
        for id in ["arrille", "abanji"] {
            let (file, record) = app.find_winner(b"NPC_", id).unwrap();
            let portrait = Portrait::of(&app.files, &app.win, file, record).unwrap();
            assert!(portrait.hair.is_some(), "{id}");
            let preview = portrait.render(&mut assets, &mut skeletons, 180.).unwrap();
            let head = Portrait { hair: None, ..portrait };
            assert_ne!(head.render(&mut assets, &mut skeletons, 180.).unwrap(), preview, "{id}");
            if let Some(dir) = std::env::var_os("MFRCS_PORTRAIT_DIR") {
                let size = super::super::nifview::SIZE as u32;
                image::save_buffer(PathBuf::from(dir).join(format!("{id}.png")), &preview, size, size, image::ColorType::Rgba8).unwrap();
            }
        }
    }

    #[test]
    fn replaces_offscreen_work_and_respects_the_submission_budget() {
        let v = |i: usize| (TileModel::Mesh(format!("model_{i}.nif"), 12), 0);
        let mut work = Work::default();
        work.refresh(&[(0..QUEUE_LIMIT).map(v).collect(), vec![]]);
        assert_eq!(work.waiting.len(), QUEUE_LIMIT);
        assert_eq!(work.take_next(), Some(v(0)));

        work.refresh(&[vec![v(50), v(51), v(52)], vec![v(60), v(50)]]);
        assert_eq!(work.waiting.iter().cloned().collect::<Vec<_>>(), vec![v(50), v(60), v(51), v(52)]);
        assert!(work.submitted.contains(&v(0)));
        assert_eq!(work.take_next(), Some(v(50)));
        work.refresh(&[(50..90).map(v).collect(), vec![]]);
        assert_eq!(work.waiting.len() + work.submitted.len(), QUEUE_LIMIT + 1);
        assert!(!work.waiting.contains(&v(50)));
        work.refresh(&[vec![], vec![]]);
        assert!(work.waiting.is_empty());
        assert_eq!(work.submitted.len(), 2);
    }

    #[test]
    fn tile_keeps_both_id_lines_visible_and_rotates_under_the_pointer() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app::packed::fonts());
        ctx.style_mut(|style| {
            style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(14.));
            style.interaction.tooltip_delay = 0.;
        });
        let key = egui::Id::new("audit_tiles");
        let mut thumbs = Tiles::default();
        let id = "adamantium_pauldron_right";
        let path = "sample.nif";
        let draw = |ctx: &egui::Context, thumbs: &mut Tiles, events| {
            ctx.run(egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(310., 390.))),
                events, ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    tile_grid(ui, key, ui.available_size(), 2, 1., thumbs, false, |_| Tile {
                        id: id.into(), name: "Test armor".into(), script: "TestScript".into(), mesh: path.into(), default_yaw: 0, pitch: 12, portrait: None, selected: false, category: None, fallback_icon: None, empty_icon: None,
                    }, |_| id.into(), |ui, _| { ui.label("Health: 200"); }, &mut |_, _| {});
                });
            })
        };
        let out = draw(&ctx, &mut thumbs, vec![]);
        let label = out.shapes.iter().find_map(|shape| match &shape.shape {
            egui::epaint::Shape::Text(text) if text.galley.text() == id => Some((shape.clip_rect, text)),
            _ => None,
        }).expect("tile label");
        assert_eq!(label.1.galley.rows.len(), 2);
        assert!(label.1.pos.y + label.1.galley.size().y < label.0.bottom());

        let pointer = egui::Event::PointerMoved(Pos2::new(32., 42.));
        let _ = draw(&ctx, &mut thumbs, vec![pointer]);
        for _ in 0..4 { let _ = draw(&ctx, &mut thumbs, vec![]); }
        let tooltip = draw(&ctx, &mut thumbs, vec![]);
        for value in ["Test armor", "TestScript", path, "Health: 200"] {
            assert!(tooltip.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::epaint::Shape::Text(text) if text.galley.text().contains(value))), "missing {value}");
        }
        let _ = draw(&ctx, &mut thumbs, vec![egui::Event::Key {
            key: egui::Key::E, physical_key: Some(egui::Key::E), pressed: true, repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(ctx.data(|d| d.get_temp::<(String, String, i32)>(key.with("rotation"))), Some((id.into(), path.into(), 1)));
    }
}

#[cfg(test)]
#[test]
fn invisible_models_get_x_model_or_a_themed_icon() {
    let size = super::nifview::SIZE;
    let fire = icon_preview("fire").unwrap();
    assert_eq!(fire.len(), size * size * 4);
    assert!(has_visible_pixels(&fire));
    for kind in ["light", "magic", "smoke", "missing"] { assert!(icon_preview(kind).is_some_and(|px| has_visible_pixels(&px)), "{kind}"); }
    // пустой кадр = только фон
    let mut empty = vec![0u8; size * size * 4];
    for (i, px) in empty.chunks_exact_mut(4).enumerate() {
        let bg = 62.0 + 26.0 * (1.0 - (i / size) as f32 / size as f32);
        px.copy_from_slice(&[bg as u8, bg as u8, (bg * 1.1).min(255.0) as u8, 255]);
    }
    assert!(!has_visible_pixels(&empty));
    assert_eq!(x_model("r\\kwama warior.nif").as_deref(), Some("r\\xkwama warior.nif"));
    assert_eq!(x_model("r\\xkwama warior.nif"), None);
    assert_eq!(icon_for_model("l\\light_fire.nif", None), "fire");
    assert_eq!(icon_for_model("mfr\\e\\geyserwater.nif", None), "smoke");
    assert_eq!(icon_for_model("e\\magic_cast_levitate.nif", None), "magic");
    assert_eq!(icon_for_model("mfr\\m\\grinder.nif", None), "missing");
}
