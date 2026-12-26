//! главное окно как в TES CS: Object Window, Render Window и Cell View — независимые окна внутри «рабочего стола»
use super::i18n::{tl, tld};
use super::grid::GCell;
use super::ui::*;
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, TextEdit, Ui, UiBuilder, Vec2};
use mfrcs::core::*;
use std::collections::HashSet;

pub const DEF_LAYOUT_PUB: [[f32; 4]; 3] = [[0.0039, 0.0037, 0.4974, 0.9902], [0.5045, 0.0026, 0.4906, 0.5399], [0.5044, 0.5472, 0.4906, 0.4451]];

pub struct CvRow { pub f: usize, pub r: usize, pub name: String, pub grid: String, pub refs: u32, pub path: bool, pub mine: bool, pub lname: String, pub modified: bool, pub hl: u8 }

fn dec(enc: &'static encoding_rs::Encoding, b: &[u8]) -> String {
    let b = match b.iter().position(|&c| c == 0) { Some(p) => &b[..p], None => b };
    enc.decode_without_bom_handling(b).0.to_string()
}

/// название региона из подзаписи RGNN ячейки
pub(super) fn cell_region(f: &PluginFile, r: usize) -> String {
    let raw = f.raw(r);
    let mut q = 16;
    while q + 8 <= raw.len() {
        let l = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
        if &raw[q..q + 4] == b"FRMR" { break; }
        if &raw[q..q + 4] == b"RGNN" && q + 8 + l <= raw.len() { return dec(f.enc, &raw[q + 8..q + 8 + l]); }
        q += 8 + l;
    }
    String::new()
}

/// ряд кнопок-вкладок, растянутых на всю ширину, как у вкладок Object Window в CS
pub fn tab_buttons(ui: &mut Ui, labels: &[String], cur: usize) -> Option<usize> {
    let font = FontId::proportional(13.0);
    let gap = 4.0;
    let h = 24.0;
    let widths: Vec<f32> = labels.iter().map(|t| ui.fonts(|f| f.layout_no_wrap(t.clone(), font.clone(), Color32::BLACK).size().x) + 22.0).collect();
    let avail = ui.available_width();
    let mut rows: Vec<Vec<usize>> = vec![vec![]];
    let mut used = 0.0;
    for (i, w) in widths.iter().enumerate() {
        let need = if rows.last().unwrap().is_empty() { *w } else { used + gap + *w };
        if need > avail && !rows.last().unwrap().is_empty() { rows.push(vec![i]); used = *w; } else { rows.last_mut().unwrap().push(i); used = need; }
    }
    let mut clicked = None;
    for row in rows {
        let sum: f32 = row.iter().map(|&i| widths[i]).sum::<f32>() + gap * (row.len() as f32 - 1.0);
        let extra = ((avail - sum) / row.len() as f32).max(0.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::hover());
        let mut x = rect.min.x;
        for &i in &row {
            let w = widths[i] + extra;
            let rc = Rect::from_min_size(Pos2::new(x, rect.min.y), Vec2::new(w, h));
            let resp = ui.interact(rc, ui.id().with(("tabbtn", i)), Sense::click());
            let sel = cur == i;
            let dark = ui.visuals().dark_mode;
            let fill = if sel { if dark { Color32::from_gray(70) } else { Color32::WHITE } } else if resp.hovered() { if dark { Color32::from_gray(60) } else { Color32::from_gray(232) } } else if dark { Color32::from_gray(50) } else { Color32::from_gray(225) };
            ui.painter().rect_filled(rc, 1.0, fill);
            ui.painter().rect_stroke(rc, 1.0, Stroke::new(1.0, if sel { Color32::from_gray(90) } else { Color32::from_gray(150) }), egui::StrokeKind::Inside);
            ui.painter().text(rc.center(), Align2::CENTER_CENTER, &labels[i], font.clone(), ui.visuals().text_color());
            if resp.clicked() { clicked = Some(i); }
            x += w + gap;
        }
        ui.add_space(-ui.spacing().item_spacing.y + 2.0);
    }
    clicked
}

/// область, в которой можно двигать окно: за край экрана можно вынести почти всё окно, на виду остаётся полоска 80 px (и заголовок не уходит выше верха)
pub fn loose_area(ctx: &egui::Context, key: egui::Id, area: Rect) -> Rect {
    let sz = ctx.data(|d| d.get_temp::<Vec2>(key)).unwrap_or(area.size());
    let keep = 80.0;
    Rect::from_min_max(Pos2::new(area.min.x - (sz.x - keep).max(0.0), area.min.y), Pos2::new(area.max.x + (sz.x - keep).max(0.0), area.max.y + (sz.y - 40.0).max(0.0)))
}

pub(super) fn desktop_window_id(ctx: &egui::Context, panel: usize, layout: u32) -> egui::Id {
    let epoch = ctx.data(|d| d.get_temp::<u32>(egui::Id::new("desktop_zoom_epoch"))).unwrap_or_default();
    egui::Id::new(("desktop_panel", panel, layout, epoch))
}

/// полоса заголовка окна (по ней окно перетаскивается)
fn title_bar(rect: Rect) -> Rect {
    Rect::from_min_size(rect.min, Vec2::new(rect.width(), 28.0))
}

/// уголок растяжения в левом нижнем углу окна, как правый у egui: тянуть за левый нижний угол можно и так,
/// уголок только показывает, что окно растягивается в обе стороны и с этой стороны
fn left_resize_grip(ctx: &egui::Context, id: egui::Id, rect: Rect) {
    let visuals = ctx.style().visuals.clone();
    let stroke = visuals.window_stroke;
    let radius = visuals.window_corner_radius.sw as f32;
    let offset = ((2.0_f32.sqrt() * (1.0 + radius) - radius) * 45.0_f32.to_radians().cos()).max(2.0);
    let size = visuals.resize_corner_size;
    let fill = rect.shrink(stroke.width);
    let corner = Rect::from_min_size(Pos2::new(fill.left() + offset, fill.bottom() - offset - size), Vec2::splat(size));
    let near = ctx.pointer_latest_pos().is_some_and(|p| corner.expand(4.0).contains(p) && ctx.layer_id_at(p).is_some_and(|l| l.id == id));
    let color = if near && ctx.input(|i| i.pointer.primary_down()) { visuals.widgets.active.fg_stroke.color } else if near { visuals.widgets.hovered.fg_stroke.color } else { stroke.color };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, id));
    let ppp = ctx.pixels_per_point();
    let cp = Pos2::new((corner.left() * ppp).round() / ppp, (corner.bottom() * ppp).round() / ppp);
    let mut w = 2.0;
    while w <= size {
        painter.line_segment([Pos2::new(cp.x + w, cp.y), Pos2::new(cp.x, cp.y - w)], Stroke::new(1.0, color));
        w += 4.0;
    }
}

fn desktop_window(
    ctx: &egui::Context, title: &str, panel: usize, layout: u32, area: Rect,
    position: Pos2, size: Vec2, minimum: Vec2, contents: impl FnOnce(&mut Ui),
) -> Option<Rect> {
    let id = desktop_window_id(ctx, panel, layout);
    let mut content_size = Vec2::ZERO;
    // окно двигается только за заголовок: щелчки между кнопками, по подписям и спискам его не сдвигают.
    // movable(false) нельзя: egui тогда не даёт тянуть левый и верхний край (и углы с ними), поэтому
    // окно остаётся подвижным, а сдвиг от перетаскивания не за заголовок гасится встречным сдвигом
    let (title_id, rect_id) = (id.with("title_drag"), id.with("last_rect"));
    let last: Option<Rect> = ctx.data(|d| d.get_temp(rect_id));
    let (pressed, pointer, delta) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.press_origin().or(i.pointer.interact_pos()), i.pointer.delta()));
    let mut on_title = ctx.data(|d| d.get_temp::<bool>(title_id)).unwrap_or(false);
    if pressed {
        on_title = matches!((pointer, last), (Some(p), Some(rect)) if title_bar(rect).contains(p));
        ctx.data_mut(|d| d.insert_temp(title_id, on_title));
    }
    let mut window = egui::Window::new(title).id(id);
    if let (false, Some(rect)) = (on_title, last) {
        if ctx.dragged_id() == Some(id.with("move")) { window = window.current_pos(rect.min - delta); }
    }
    let r = window
        .default_pos(position).default_size(size)
        .min_size(minimum.min(size)).max_size((area.size() - Vec2::new(12.0, 34.0)).max(size))
        .collapsible(false).constrain_to(loose_area(ctx, id, area))
        .show(ctx, |ui| {
            content_size = ui.available_size();
            contents(ui);
        })?;
    left_resize_grip(ctx, id, r.response.rect);
    ctx.data_mut(|d| {
        d.insert_temp(rect_id, r.response.rect);
        d.insert_temp(id, r.response.rect.size());
        if r.inner.is_some() {
            d.insert_temp(egui::Id::new(("desktop_frame", panel)), (r.response.rect.size() - content_size).clamp(Vec2::ZERO, Vec2::new(32.0, 64.0)));
        }
    });
    Some(r.response.rect)
}

impl App {

    pub fn update_title(&mut self, ctx: &egui::Context) {
        let t = match self.active {
            Some(a) => format!("MFR Construction Set {} - [{}]{}", super::ui::VERSION, self.files[a].name(), if self.has_unsaved() { " *" } else { "" }),
            None => format!("MFR Construction Set {}", super::ui::VERSION),
        };
        if t != self.last_title { ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone())); self.last_title = t; }
    }

    pub fn status_bar(&mut self, ctx: &egui::Context) {
        let stats = self.r3.cell_stats_text();
        egui::TopBottomPanel::bottom("status").exact_height(22.0).show(ctx, |ui| {
            let rect = ui.max_rect();
            let w = rect.width();
            let sel = self.sel.map(|(f, r)| self.files[f].recs[r].id.clone()).unwrap_or_default();
            let info = match self.active {
                Some(a) => format!("v{} • {}: {} • MAX_REF: {}", super::ui::VERSION, tl("Modified"), self.files[a].modified_count(), self.max_ref),
                None => format!("MFRCS v{}", super::ui::VERSION),
            };
            let cuts = [0.0, 0.17, 0.33, 0.70, 1.0];
            let third = stats.as_ref().unwrap_or(&sel);
            let texts = [tl("Camera").to_string(), info, third.clone(), tld(&self.status)];
            for i in 0..4 {
                let rc = Rect::from_min_max(Pos2::new(rect.min.x + w * cuts[i] + 1.0, rect.min.y + 1.0), Pos2::new(rect.min.x + w * cuts[i + 1] - 1.0, rect.max.y - 1.0));
                ui.painter().rect_stroke(rc, 0.0, Stroke::new(1.0, Color32::from_gray(160)), egui::StrokeKind::Inside);
                let c = ui.painter().with_clip_rect(rc.shrink(2.0));
                c.text(Pos2::new(rc.min.x + 4.0, rc.center().y), Align2::LEFT_CENTER, &texts[i], FontId::proportional(13.0), ui.visuals().text_color());
                if i == 2 && !third.is_empty() {
                    let detail = if stats.is_some() && !sel.is_empty() { format!("{third}\n{}: {sel}", tl("Selected")) } else { third.clone() };
                    ui.interact(rc, ui.id().with("cell_stats"), Sense::hover()).on_hover_text(detail);
                }
            }
        });
    }

    /// положение окон по умолчанию (доли рабочего стола: x, y, ширина, высота) — как у Антона на экране
    /// рабочий стол с тремя независимыми окнами
    pub fn desktop(&mut self, ctx: &egui::Context) {
        let zoom = ctx.zoom_factor();
        let zoom_changed = ctx.data_mut(|data| {
            let key = egui::Id::new("desktop_zoom");
            let previous = data.get_temp::<f32>(key).unwrap_or(zoom);
            data.insert_temp(key, zoom);
            if previous != zoom {
                let epoch = egui::Id::new("desktop_zoom_epoch");
                let generation = data.get_temp::<u32>(epoch).unwrap_or_default();
                data.insert_temp(epoch, generation.wrapping_add(1));
            }
            previous != zoom
        });
        let render = if self.st.sep_windows {
            egui::ViewportId::from_hash_of(("mfrcs_main", 1usize, self.layout_gen))
        } else {
            ctx.viewport_id()
        };
        if self.fly_viewport().is_some_and(|owner| !self.st.render_win || owner != render) {
            self.stop_fly(ctx);
        }
        if !self.st.render_win { self.r3.fly_requested = false; }
        let bg = if self.st.dark { Color32::from_gray(60) } else { Color32::from_rgb(171, 171, 171) };
        egui::CentralPanel::default().frame(egui::Frame::none().fill(bg)).show(ctx, |ui| {
            let area = ui.max_rect();
            let mut lay = if self.st.remember_windows { self.st.layout } else { DEF_LAYOUT_PUB };
            if !self.st.sep_windows && zoom_changed {
                for (i, rect) in self.win_rects.iter().enumerate() {
                    if let Some(rect) = rect { lay[i] = *rect; }
                }
            }
            let pos = |i: usize| Pos2::new(area.min.x + area.width() * lay[i][0], area.min.y + area.height() * lay[i][1]);
            let size = |i: usize| {
                let frame = ctx.data(|d| d.get_temp::<Vec2>(egui::Id::new(("desktop_frame", i)))).unwrap_or(Vec2::new(14.0, 48.0));
                let min = Vec2::new(80.0, 60.0);
                let free = area.max - pos(i).max(area.min) - Vec2::splat(3.0);
                let target = area.size() * Vec2::new(lay[i][2], lay[i][3]);
                (target.min(free) - frame).max(min)
            };
            let mut seen: [Option<[f32; 4]>; 3] = [None; 3];
            let frac = |r: Rect| [(r.min.x - area.min.x) / area.width(), (r.min.y - area.min.y) / area.height(), r.width() / area.width(), r.height() / area.height()];
            if self.st.sep_windows {
                // отдельные окна Windows, как в TES CS: их можно унести на другой монитор; положение запоминается долями главного окна
                let origin = ctx.input(|i| i.viewport().inner_rect).map(|r| r.min.to_vec2()).unwrap_or(Vec2::ZERO);
                let sarea = area.translate(origin);
                let sfrac = |r: Rect| [(r.min.x - sarea.min.x) / sarea.width(), (r.min.y - sarea.min.y) / sarea.height(), r.width() / sarea.width(), r.height() / sarea.height()];
                let titles = [tl("Object Window"), tl("Render Window"), tl("Cell View")];
                for i in 0..3 {
                    let on = match i { 0 => self.st.obj_win, 1 => self.st.render_win, _ => self.st.cell_view };
                    if !on { continue; }
                    // начальные положение и размер берутся один раз: дальше окно двигает пользователь
                    let key = egui::Id::new(("sep_geo", i, self.layout_gen));
                    let geo: Rect = ctx.data(|d| d.get_temp(key)).unwrap_or_else(|| Rect::from_min_size(pos(i) + origin, size(i) + Vec2::new(0.0, 22.0)));
                    ctx.data_mut(|d| d.insert_temp(key, geo));
                    let vid = egui::ViewportId::from_hash_of(("mfrcs_main", i, self.layout_gen));
                    let mut b = egui::ViewportBuilder::default().with_title(titles[i]).with_position(geo.min).with_inner_size(geo.size()).with_min_inner_size(if i == 1 { [200.0, 120.0] } else { [360.0, 200.0] }).with_minimize_button(true).with_maximize_button(true).with_close_button(false);
                    if let Some(ic) = super::ui::app_icon() { b = b.with_icon(ic); }
                    let mut fr: Option<[f32; 4]> = None;
                    ctx.show_viewport_immediate(vid, b, |vctx, class| {
                        if class != egui::ViewportClass::Embedded && vctx.input(|i| i.viewport().close_requested()) {
                            vctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                        }
                        super::ui::menu_note(vctx);
                        self.global_keys(vctx, i != 1);
                        egui::CentralPanel::default().frame(egui::Frame::none().fill(vctx.style().visuals.panel_fill).inner_margin(egui::Margin::same(3))).show(vctx, |ui| match i { 0 => self.object_window(ui), 1 => self.render_window(ui), _ => self.cell_view(ui) });
                        if i == 0 { self.dnd_update(vctx); self.hover_preview(vctx); }
                        if let Some(r) = vctx.input(|i| i.viewport().inner_rect) { fr = Some(sfrac(r)); }
                    });
                    seen[i] = fr;
                }
                if self.st.remember_windows && !ctx.input(|i| i.pointer.any_down()) {
                    let mut ch = false;
                    for i in 0..3 { if let Some(f) = seen[i] { if (0..4).any(|k| (f[k] - self.st.layout[i][k]).abs() > 0.002) { self.st.layout[i] = f; ch = true; } } }
                    if ch { self.st.save(); }
                }
                self.win_rects = [None; 3];
                return;
            }
            if self.st.obj_win {
                seen[0] = desktop_window(ctx, tl("Object Window"), 0, self.layout_gen, area, pos(0), size(0), Vec2::new(360.0, 200.0), |ui| self.object_window(ui)).map(frac);
            }
            if self.st.render_win {
                seen[1] = desktop_window(ctx, tl("Render Window"), 1, self.layout_gen, area, pos(1), size(1), Vec2::new(200.0, 120.0), |ui| self.render_window(ui)).map(frac);
            }
            if self.st.cell_view {
                seen[2] = desktop_window(ctx, tl("Cell View"), 2, self.layout_gen, area, pos(2), size(2), Vec2::new(360.0, 200.0), |ui| self.cell_view(ui)).map(frac);
            }
            // запоминаем расположение (только когда кнопка мыши отпущена, чтобы не писать ini при каждом движении)
            if self.st.remember_windows && !ctx.input(|i| i.pointer.any_down()) {
                let mut ch = false;
                for i in 0..3 {
                    if let Some(f) = seen[i] { if (0..4).any(|k| (f[k] - self.st.layout[i][k]).abs() > 0.002) { self.st.layout[i] = f; ch = true; } }
                }
                if ch { self.st.save(); }
            }
            self.win_rects = seen;
        });
    }

    /// маленькое окно с рендером модели под курсором (настройка включается в View)
    pub fn hover_preview(&mut self, ctx: &egui::Context) {
        let cur = self.hover.take();
        if ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_pressed()) { self.kb_prev = None; }
        // выбор стрелками: предпросмотр следует за выбранной строкой, пока мышь не двигается
        let cur = if self.kb_prev.is_some() { self.kb_prev.clone() } else { cur };
        if !self.st.hover_preview || self.st.tiles { return; }
        let busy = ctx.input(|i| i.pointer.any_down()) || super::grid::menu_open(ctx);
        let Some(h) = cur.filter(|_| !busy) else { self.hp_key = None; return };
        if self.hp_key.as_ref() != Some(&h) { self.hp_key = Some(h.clone()); self.hp_since = std::time::Instant::now(); self.hp_mesh = None; }
        if self.hp_since.elapsed() < std::time::Duration::from_millis(350) { ctx.request_repaint_after(std::time::Duration::from_millis(100)); return; }
        if self.hp_mesh.is_none() {
            let rec = match &h {
                Hov::Rec(f, r) => Some((*f, *r)),
                Hov::Id(id) => {
                    let lc = id.to_lowercase();
                    ["STAT", "DOOR", "MISC", "WEAP", "CONT", "CREA", "LIGH", "ARMO", "CLOT", "REPA", "ACTI", "APPA", "LOCK", "PROB", "INGR", "BOOK", "ALCH"].iter().find_map(|t| self.win.get(&(t.to_string(), lc.clone())).copied())
                }
            };
            let mesh = rec.and_then(|(f, r)| self.files[f].record_json(r).ok()).and_then(|v| v.get("mesh").and_then(|m| m.as_str()).map(|s| s.to_string())).filter(|s| !s.trim().is_empty());
            self.hp_mesh = Some(mesh);
        }
        let Some(Some(mesh)) = self.hp_mesh.clone() else { return };
        // Q / E поворачивают модель вокруг вертикали
        let rot = ctx.input(|i| (i.key_pressed(egui::Key::E) as i32) - (i.key_pressed(egui::Key::Q) as i32));
        if rot != 0 { self.hp_yaw = (self.hp_yaw + rot).rem_euclid(8); }
        let key = format!("{}#{}", mesh.to_lowercase(), self.hp_yaw);
        if !self.hp_tex.contains_key(&key) {
            if self.hp_tex.len() > 80 { self.hp_tex.clear(); }
            let mut rel = mesh.replace('/', "\\");
            if rel.to_lowercase().starts_with("meshes\\") { rel = rel[7..].to_string(); }
            // как в плитках: пустая модель — x-версия или тематический значок
            let rel = rel.to_lowercase();
            let res = super::object_panel::model_preview(&mut self.assets, &rel, self.hp_yaw as f32 * 45.0, 12).map(|px| {
                let n = super::nifview::SIZE;
                ctx.load_texture(format!("prev/{key}"), egui::ColorImage::from_rgba_unmultiplied([n, n], &px), egui::TextureOptions::LINEAR)
            }).ok_or_else(|| format!("{}: {}", tl("model not found"), mesh));
            self.hp_tex.insert(key.clone(), res);
        }
        let scr = ctx.screen_rect();
        let mut pos = ctx.pointer_hover_pos().unwrap_or(scr.center()) + Vec2::new(26.0, 14.0);
        let (pw, ph) = (284.0, 308.0);
        if pos.x + pw > scr.max.x { pos.x = (pos.x - 52.0 - pw).max(scr.min.x); }
        if pos.y + ph > scr.max.y { pos.y = (scr.max.y - ph).max(scr.min.y); }
        let res = self.hp_tex.get(&key).unwrap();
        egui::Area::new(egui::Id::new("hover_prev")).order(egui::Order::Tooltip).fixed_pos(pos).interactable(false).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                match res {
                    Ok(t) => { ui.add(egui::Image::new((t.id(), Vec2::splat(super::nifview::SIZE as f32)))); }
                    Err(e) => { ui.label(e.as_str()); }
                }
                ui.label(RichText::new(format!("{mesh}   [Q/E] {}", tl("rotate"))).small().weak());
            });
        });
    }

    // ---------- Object Window ----------
    fn copy_object_record(&mut self, file: usize, record: usize) {
        let source = &self.files[file];
        let raw = source.raw(record);
        if raw.len() > OBJECT_COPY_LIMIT || source.recs[record].deleted() { return; }
        let packet = ObjectClipboard { encoding: source.enc.name().into(), raw: raw.to_vec() };
        match serde_json::to_string(&packet).map_err(|e| e.to_string()).and_then(|data| {
            arboard::Clipboard::new().and_then(|mut clip| clip.set_text(format!("{OBJECT_COPY_PREFIX}{data}")))
                .map_err(|e| e.to_string())
        }) {
            Ok(()) => self.log(tl("Object record copied.")),
            Err(error) => self.log(error),
        }
    }

    pub(super) fn paste_object_from_clipboard(&mut self) {
        match arboard::Clipboard::new().and_then(|mut clip| clip.get_text()) {
            Ok(text) => self.paste_object_text(&text),
            Err(error) => self.log(error.to_string()),
        }
    }

    fn paste_object_text(&mut self, text: &str) {
        match self.import_object_record(text) {
            Ok(id) => self.log(format!("{} {id}", tl("Object record pasted."))),
            Err(error) => self.log(error),
        }
    }

    fn import_object_record(&mut self, text: &str) -> Result<String, String> {
        let bad = || tl("Clipboard does not contain an MFRCS object record.").to_string();
        let file = self.active.ok_or_else(|| tl("A valid active plugin is required to paste a record.").to_string())?;
        let (raw, encoding, tag, id) = decode_object_record(text).ok_or_else(bad)?;
        let tab = self.tabs.iter().position(|t| t.tag == tag).ok_or_else(bad)?;
        let key = id.to_lowercase();
        let placeable = super::render::PLACEABLE;
        if self.win.keys().any(|(ty, name)| name == &key && (
            ty.as_bytes() == tag || placeable.contains(&&tag) && placeable.iter().any(|t| t.as_slice() == ty.as_bytes())
        )) {
            return Err(format!("{} {id}", tl("An object record with this ID already exists.")));
        }
        let anchor = self.anchor_for(file, &tag);
        let rec = self.files[file].insert_transferred(anchor, raw, encoding)?;
        let mut snap = self.files[file].snap(rec);
        snap.hidden = true;
        self.undo.push(super::ui::Undo { grp: 0, file, rec, snap });
        self.trim_undo();
        self.redo.clear();
        self.rebuild();
        self.cur_tab = tab;
        self.st.tab = tab;
        self.filter.clear();
        self.msel.1.clear();
        self.obj_bulk = false;
        self.sel = Some((file, rec));
        self.obj_range_anchor = self.sel;
        Ok(id)
    }

    pub fn object_window(&mut self, ui: &mut Ui) {
        let labels: Vec<String> = self.tabs.iter().map(|t| tld(t.label)).collect();
        if let Some(i) = tab_buttons(ui, &labels, self.cur_tab) {
            self.cur_tab = i;
            self.st.tab = i;
            if self.st.clear_flt_tab { self.filter.clear(); }
            self.st.save();
            self.sel = None;
            self.msel.1.clear();
            self.obj_range_anchor = None;
            self.obj_bulk = false;
        }
        ui.add_space(2.0);
        self.icons.ensure(ui.ctx());
        let ti = self.cur_tab;
        let tag = self.tabs[ti].tag;
        self.ensure_rows(tag);
        let mut model_filter = super::model_sets::ModelFilter::default();
        let has_model_sets = super::model_sets::supported(&tag);
        let static_group = if self.st.tiles || &tag == b"STAT" || has_model_sets {
            let old_scale = self.st.tile_scale;
            let group = ui.horizontal(|ui| {
                if self.st.tiles {
                    let scales = super::object_panel::TILE_SCALES;
                    ui.label(super::rescleanup::tr("Масштаб плиток", "Tile size"));
                    egui::ComboBox::from_id_salt("object_tile_scale").width(55.)
                        .selected_text(scales[old_scale].0).show_ui(ui, |ui| {
                            for (i, (label, _)) in scales.iter().enumerate() {
                                ui.selectable_value(&mut self.st.tile_scale, i, *label);
                            }
                        });
                }
                if self.st.tiles && (&tag == b"STAT" || has_model_sets) { ui.add_space(8.); }
                if &tag == b"STAT" {
                    static_group_controls(ui, self.rows.get(&tag).map(|r| &r[..]).unwrap_or(&[]), self.gen)
                } else {
                    if has_model_sets { model_filter = super::model_sets::ModelFilter::controls(ui, tag, self.rows.get(&tag).map(|r| &r[..]).unwrap_or(&[]), self.gen); }
                    (0, 0)
                }
            }).inner;
            if old_scale != self.st.tile_scale { self.st.save(); }
            group
        } else {
            (0, 0)
        };
        let dark = self.st.dark;
        let bottom_h = 22.0 + 2.0 + ui.spacing().item_spacing.y * 2.0 + 1.0;
        let table_h = (ui.available_height() - bottom_h).max(60.0);
        let flt = self.filter.to_lowercase();
        if self.st.flt_regex && !self.filter.is_empty() {
            let stale = !matches!(&self.flt_re, Some((t, c, _)) if *t == self.filter && *c == self.st.flt_case);
            if stale { self.flt_re = Some((self.filter.clone(), self.st.flt_case, super::tools::mk_re(&self.filter, self.st.flt_case, true).ok())); }
        }
        let flt_bad = self.st.flt_regex && !self.filter.is_empty() && matches!(&self.flt_re, Some((_, _, None)));
        let act_only = self.only_mod;
        let mut open: Option<(usize, usize)> = None;
        let mut menu_act: Option<(char, usize, usize)> = None;
        let mut paste_text = None;
        let mut paste_menu = false;
        let mut new_obj = false;
        let mut sort_click: Option<usize> = None;
        let mut drag: Option<(String, [u8; 4])> = None;
        let mut select: Option<(usize, usize)> = None;
        let mut drag_more: Vec<(String, [u8; 4])> = vec![];
        {
            let rows = self.rows.get(&tag).map(|r| &r[..]).unwrap_or(&[]);
            let (fby, fcase, hide_dep) = (self.st.flt_by, self.st.flt_case, self.st.hide_depr);
            let fraw = self.filter.clone();
            let re: Option<&regex::Regex> = if !fraw.is_empty() && self.st.flt_regex { self.flt_re.as_ref().and_then(|(_, _, r)| r.as_ref()) } else { None };
            let matches = |rd: &super::ui::RowData| -> bool {
                if fraw.is_empty() { return true; }
                if self.st.flt_regex {
                    let Some(re) = re else { return false };
                    (fby & 1024 != 0 && rd.cells.iter().any(|c| re.is_match(c))) || (0..10).any(|b| fby >> b & 1 != 0 && re.is_match(&rd.fo[b]))
                } else if fcase {
                    (fby & 1024 != 0 && rd.cells.iter().any(|c| c.contains(&fraw))) || (0..10).any(|b| fby >> b & 1 != 0 && rd.fo[b].contains(&fraw))
                } else {
                    (fby & 1024 != 0 && rd.hay.contains(&flt)) || (0..10).any(|b| fby >> b & 1 != 0 && rd.fl[b].contains(&flt))
                }
            };
            let view: Vec<usize> = (0..rows.len()).filter(|&i| {
                let row = &rows[i];
                (!act_only || Some(row.fi) == self.active)
                    && !(hide_dep && (row.fl[0].contains("deprecated") || row.fl[1].contains("deprecated")))
                    && matches_static_group(static_group, &row.fl[0], &row.fl[5])
                    && model_filter.matches(&tag, row)
                    && matches(row)
            }).collect();
            let (hl_on, act, dup) = (self.st.hl_mod && self.files.len() > 1, self.active, &self.dup_keys);
            let cols = &self.tabs[ti].cols;
            let sel = self.sel;
            // несколько выделенных строк (Ctrl / Shift + щелчок) — только на своей вкладке
            if self.msel.0 != tag { self.msel = (tag, HashSet::new()); }
            let msel = &self.msel.1;
            let sort = self.sort.get(&tag).copied();
            let heads: Vec<String> = cols.iter().map(|c| tld(c.name)).collect();
            let defaults: Vec<f32> = cols.iter().map(|c| c.w).collect();
            let size = Vec2::new(ui.available_width(), table_h);
            let files = &self.files;
            let tab_icon = self.icons.tab.get(ti).map(|t| t.id());
            let grid_id = egui::Id::new(("obj_grid", ti));
            ui.data_mut(|d| d.insert_temp(grid_id.with("white_body"), true));
            ui.data_mut(|d| d.insert_temp(grid_id.with("object_prefix"), true));
            let mut menu = |ui: &mut Ui, i: usize| {
                let rd = &rows[view[i]];
                let can_revert = act == Some(rd.fi) && self.override_base.contains_key(&(rd.fi, rd.ri))
                    && !["morrowind.esm", "tribunal.esm", "bloodmoon.esm"].iter()
                        .any(|name| files[rd.fi].name().eq_ignore_ascii_case(name));
                let can_paste = act.is_some() && object_record_in_clipboard();
                obj_context(ui, files, rd.fi, rd.ri, can_revert, can_paste, &mut menu_act, &mut new_obj);
            };
            let out = if self.st.tiles {
                super::object_panel::tile_grid(ui, grid_id, size, view.len(), super::object_panel::TILE_SCALES[self.st.tile_scale].1, &mut self.tiles, false, |i| {
                    let rd = &rows[view[i]];
                    let key = (rd.fi, rd.ri);
                    super::object_panel::Tile {
                        id: rd.fo[0].clone(), name: rd.fo[1].clone(), script: rd.fo[2].clone(), mesh: rd.fo[5].clone(), category: None,
                        default_yaw: if matches!(&tag, b"CREA" | b"NPC_") { 4 } else { 0 },
                        pitch: if &tag == b"WEAP" { 30 } else { 12 },
                        portrait: (&tag == b"NPC_").then(|| super::object_panel::Portrait::of(files, &self.win, rd.fi, rd.ri)).flatten(),
                        fallback_icon: matches!(&tag, b"NPC_" | b"LEVC" | b"SPEL" | b"ENCH" | b"LEVI").then_some(tab_icon).flatten(),
                        empty_icon: (&tag == b"LIGH").then_some("light"),
                        selected: if msel.is_empty() { sel == Some(key) } else { msel.contains(&key) },
                    }
                }, |i| rows[view[i]].fo[0].clone(), |ui, i| {
                    let row = &rows[view[i]];
                    let value = files[row.fi].record_json(row.ri).ok();
                    super::columns::tile_details(ui, &self.tabs[ti], &row.cells, value.as_ref());
                }, &mut menu)
            } else { super::grid::grid(ui, grid_id, size, &heads, &defaults, view.len(), 17.0, 20.0, sort,
                &|i| { let rd = &rows[view[i]]; if msel.is_empty() { sel == Some((rd.fi, rd.ri)) } else { msel.contains(&(rd.fi, rd.ri)) } },
                &mut |i, c| {
                    let rd = &rows[view[i]];
                    let mut g = super::grid::GCell::new(rd.cells.get(c).cloned().unwrap_or_default());
                    if c == 0 { g.color = Some(state_color(files[rd.fi].recs[rd.ri].state, rd.deleted, dark)); g.strike = rd.deleted; g.icon = tab_icon; }
                    if hl_on && Some(rd.fi) == act { g.bg = Self::hl_color(if dup.contains(&key_of(&files[rd.fi].recs[rd.ri])) { 1 } else { 2 }, dark); }
                    g
                },
                &mut menu) };
            let row_key = |i: usize| {
                let rd = &rows[view[i]];
                (rd.fi, rd.ri)
            };
            if let Some(i) = out.click {
                let me = row_key(i);
                let (mods, right) = ui.input(|x| (x.modifiers, x.pointer.button_released(egui::PointerButton::Secondary)));
                if right {
                    if !self.msel.1.contains(&me) {
                        self.msel.1.clear();
                        self.obj_range_anchor = Some(me);
                    }
                } else if out.key {
                    self.kb_prev = Some(Hov::Rec(me.0, me.1));
                    self.msel.1.clear();
                    self.obj_range_anchor = Some(me);
                } else if mods.shift {
                    let anchor = self.obj_range_anchor.or(sel);
                    let a = (0..view.len()).find(|&k| Some(row_key(k)) == anchor).unwrap_or(i);
                    if !mods.command { self.msel.1.clear(); }
                    self.msel.1.extend((a.min(i)..=a.max(i)).map(row_key));
                    self.obj_range_anchor = Some(row_key(a));
                } else if mods.command {
                    if self.msel.1.is_empty() {
                        if let Some(s) = sel.filter(|s| (0..view.len()).any(|k| row_key(k) == *s)) {
                            self.msel.1.insert(s);
                        }
                    }
                    if self.msel.1.remove(&me) {
                        self.sel = None;
                        select = (0..view.len()).map(row_key).find(|k| self.msel.1.contains(k));
                    } else {
                        self.msel.1.insert(me);
                        select = Some(me);
                    }
                    self.obj_range_anchor = Some(me);
                } else {
                    self.msel.1.clear();
                    self.obj_range_anchor = Some(me);
                }
                if right || out.key || !mods.command || mods.shift { select = Some(me); }
            }
            if let Some(i) = out.dbl { let rd = &rows[view[i]]; open = Some((rd.fi, rd.ri)); }
            if let Some(i) = out.drag {
                let rd = &rows[view[i]];
                let me = (rd.fi, rd.ri);
                if self.msel.1.len() > 1 && self.msel.1.contains(&me) {
                    // тащим все выделенные строки: первой идёт та, за которую взяли, остальные — в порядке списка
                    let others: Vec<(String, [u8; 4])> = view.iter().map(|&k| (rows[k].fi, rows[k].ri)).filter(|x| *x != me && self.msel.1.contains(x)).map(|(f, r)| (files[f].recs[r].id.clone(), tag)).collect();
                    drag_more = others;
                } else { self.msel.1.clear(); self.obj_range_anchor = Some(me); select = Some(me); }
                drag = Some((files[rd.fi].recs[rd.ri].id.clone(), tag));
            }
            if let Some(c) = out.sort { sort_click = Some(c); }
            if let Some(i) = out.hover { let rd = &rows[view[i]]; self.hover = Some(Hov::Rec(rd.fi, rd.ri)); }
            let grid_active = ui.data(|d| d.get_temp::<u64>(super::grid::active_id())) == Some(grid_id.value());
            if ui.input(|i| i.focused) && !ui.ctx().wants_keyboard_input()
                && (grid_active || !self.r3.kb_active && ui.rect_contains_pointer(ui.max_rect()))
            {
                ui.input_mut(|input| input.events.retain(|event| match event {
                    egui::Event::Copy if sel.is_some() => {
                        if let Some((f, r)) = sel { menu_act = Some(('c', f, r)); }
                        false
                    }
                    egui::Event::Paste(text) if text.starts_with(OBJECT_COPY_PREFIX) => {
                        paste_text = Some(text.clone());
                        false
                    }
                    _ => true,
                }));
            }
            let all_key = !ui.ctx().wants_keyboard_input()
                && ui.data(|d| d.get_temp::<u64>(egui::Id::new("grid_active"))) == Some(grid_id.value())
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A));
            let mut select_all = all_key;
            let mut clear_filter = false;
            let mut filter_changed = false;
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(tl("Show modified only")).selected(self.only_mod).min_size(Vec2::new(110.0, 22.0))).clicked() {
                    self.only_mod = !self.only_mod;
                    filter_changed = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = if self.obj_bulk { tl("Clear filter") } else { tl("Select results") };
                    let enabled = self.obj_bulk || !view.is_empty();
                    if ui.add_enabled(enabled, egui::Button::new(label).selected(self.obj_bulk))
                        .on_hover_text(tl("Select visible results. Shift+click selects a range, Ctrl+click toggles a row, and Ctrl+A selects all visible rows in the list.")).clicked()
                    {
                        if self.obj_bulk { clear_filter = true; }
                        else { select_all = true; self.obj_bulk = true; }
                    }
                    if ui.add_enabled(!self.filter.is_empty(), egui::Button::new("×").min_size(Vec2::splat(20.0)))
                        .on_hover_text(tl("Clear filter")).clicked() { clear_filter = true; }
                    let label = tl("Filter:");
                    let label_width = ui.painter().layout_no_wrap(label.into(), egui::TextStyle::Body.resolve(ui.style()), ui.visuals().text_color()).size().x;
                    let w = (ui.available_width() - label_width - ui.spacing().item_spacing.x).max(28.0);
                    filter_changed |= ui.add_sized([w, 20.0], TextEdit::singleline(&mut self.filter).id(egui::Id::new("obj_filter")).text_color(if flt_bad { Color32::from_rgb(210, 40, 40) } else { ui.visuals().text_color() })).changed();
                    ui.label(label);
                });
            });
            if clear_filter { self.filter.clear(); }
            if clear_filter || filter_changed {
                self.obj_bulk = false;
                self.msel.1.clear();
                self.obj_range_anchor = None;
                self.sel = None;
                select = None;
            } else if select_all && !view.is_empty() {
                self.msel.1 = (0..view.len()).map(row_key).collect();
                select = Some(row_key(0));
                self.obj_range_anchor = select;
            }
        }
        // окно не должно «съедать» высоту: занимаем всё оставшееся место
        let rest = ui.available_height();
        if rest > 0.0 { ui.allocate_space(Vec2::new(0.0, rest)); }
        if let Some(s) = select { self.sel = Some(s); }
        if drag.is_some() { self.dnd = drag; self.dnd_more = drag_more; }
        if let Some(c) = sort_click {
            let asc = !matches!(self.sort.get(&tag), Some(&(sc, a)) if sc == c && a);
            self.sort.insert(tag, (c, asc));
            if let Some(rows) = self.rows.get_mut(&tag) { sort_rows(rows, c, asc); }
        }
        if let Some((f, r)) = open { self.open_editor(f, r); }
        if new_obj { self.new_object(tag); }
        if let Some(text) = paste_text { self.paste_object_text(&text); }
        if let Some((c, f, r)) = menu_act {
            match c { 'c' => self.copy_object_record(f, r), 'P' => paste_menu = true, 'e' => self.open_editor(f, r), 'i' => self.open_use_report(f, r), 'd' => self.duplicate(f, r), 'v' => self.open_creature_preview(Some(self.files[f].recs[r].id.clone())),
            'r' => {
                if self.revert_override(f, r) {
                    self.sel = self.win.get(&key_of(&self.files[f].recs[r])).copied();
                    self.msel.1.clear();
                    self.obj_range_anchor = self.sel;
                    self.obj_bulk = false;
                }
            }, 'p' => { let record = &self.files[f].recs[r]; self.add_palette_items([(record.id.clone(), record.tag)]); self.st.palette = true; self.st.save(); }, _ => self.confirm_delete = Some((f, r)) }
        }
        if paste_menu { self.paste_object_from_clipboard(); }
    }

    /// имя безымянной внешней ячейки: отображаемое имя её региона (FNAM записи REGN), как в TES CS; без REGN - ID региона
    pub(super) fn cell_title(&self, f: usize, r: usize) -> String {
        let id = cell_region(&self.files[f], r);
        if !id.is_empty() {
            if let Some(&(rf, rr)) = self.win.get(&("REGN".to_string(), id.to_lowercase())) {
                let n = self.files[rf].recs[rr].name.clone();
                if !n.is_empty() { return n; }
            }
        }
        // нет региона или у региона нет имени: как в TES CS и игре, берётся GMST sDefaultCellname («Пустоши»)
        if let Some(&(gf, gr)) = self.win.get(&("GMST".to_string(), "sdefaultcellname".to_string())) {
            let t = super::tools::subs_of(self.files[gf].raw(gr)).into_iter().find(|(t, _)| *t == b"STRV").map(|(_, d)| dec(self.files[gf].enc, d).trim_end_matches('\0').to_string()).unwrap_or_default();
            if !t.is_empty() { return t; }
        }
        if id.is_empty() { (if super::i18n::is_ru() { "Пустоши" } else { "Wilderness" }).to_string() } else { id }
    }

    // ---------- Cell View ----------
    pub(super) fn ensure_cv_rows(&mut self) {
        if self.cv_gen == self.gen && !self.cv_rows.is_empty() { return; }
        self.cv_gen = self.gen;
        let pg: HashSet<String> = self.by_type.get(b"PGRD").map(|v| v.iter().map(|&(f, r)| { let rec = &self.files[f].recs[r]; if rec.extra.is_empty() { rec.id.to_lowercase() } else { rec.extra.clone() } }).collect()).unwrap_or_default();
        let mut rows = vec![];
        self.ensure_door_idx();
        let groups = self.cell_groups();
        for (f, r) in self.cell_list() {
            let Some(k) = super::r3edit::rec_cell_key(&self.files[f], r) else { continue };
            let rec = &self.files[f].recs[r];
            let exterior = !rec.extra.is_empty();
            let raw = self.files[f].raw(r);
            let key = (f, r, raw.len());
            let refs = match groups.get(&k) {
                Some(g) if g.len() > 1 => { let sig = g.iter().fold(g.len(), |a, &(gf, gr)| a.wrapping_mul(31).wrapping_add(self.files[gf].raw(gr).len())); *self.cv_refcache.entry((f, r, sig)).or_insert_with(|| super::render::cell_ref_total(&self.files, g)) }
                _ => *self.cv_refcache.entry(key).or_insert_with(|| ref_count(raw)),
            };
            let name = if rec.id.is_empty() && exterior { self.cell_title(f, r) } else { rec.id.clone() };
            let grid = if exterior { rec.extra.replace(',', ", ") } else { "Interior".to_string() };
            let mine = Some(f) == self.active;
            let has_path = pg.contains(&if exterior { rec.extra.clone() } else { rec.id.to_lowercase() });
            rows.push(CvRow { f, r, lname: name.to_lowercase(), name, grid, refs, path: has_path, mine, modified: mine && rec.state != State::Clean, hl: self.hl_kind(f, r) });
        }
        rows.sort_by(|a, b| (&a.lname, &a.grid).cmp(&(&b.lname, &b.grid)));
        if let Ok(p) = std::env::var("MFRCS_DUMPCV") { let t: String = rows.iter().map(|r| format!("{}\t{}\t{}\n", r.name, r.grid, r.refs)).collect(); let _ = std::fs::write(p, t); }
        self.cv_rows = rows;
        // правый список (объекты выбранной ячейки) тоже перечитываем: ID объектов могли измениться, объекты добавились или удалились
        if let Some(p) = self.cv_sel.filter(|&(f, r)| f < self.files.len() && r < self.files[f].recs.len()) {
            let osel = self.cv_osel;
            self.load_cv_objects(p);
            self.cv_osel = osel.filter(|&i| i < self.cv_objs.len());
        }
    }

    pub fn cell_view(&mut self, ui: &mut Ui) {
        self.ensure_cv_rows();
        let flt = self.cv_filter.to_lowercase();
        let only = self.cv_only_mod;
        let mut view: Vec<usize> = (0..self.cv_rows.len()).filter(|&i| {
            let r = &self.cv_rows[i];
            (!only || r.mine) && (flt.is_empty() || r.lname.contains(&flt) || r.grid.contains(&flt))
        }).collect();
        if let Some((c, asc)) = self.cv_sort {
            let rows = &self.cv_rows;
            view.sort_by(|&a, &b| {
                let (x, y) = (&rows[a], &rows[b]);
                let o = match c { 0 => x.lname.cmp(&y.lname), 1 => x.grid.to_lowercase().cmp(&y.grid.to_lowercase()), 2 => x.refs.cmp(&y.refs), _ => x.path.cmp(&y.path) };
                if asc { o } else { o.reverse() }
            });
        }
        let area = ui.available_rect_before_wrap();
        let bottom_h = 30.0;
        let gap = 10.0;
        let lw = ((area.width() - gap) * self.cv_split.clamp(0.15, 0.85)).floor();
        let left = Rect::from_min_size(area.min, Vec2::new(lw, area.height()));
        let right = Rect::from_min_max(Pos2::new(area.min.x + lw + gap, area.min.y), area.max);
        // разделитель
        let sp = Rect::from_min_max(Pos2::new(left.max.x, area.min.y), Pos2::new(right.min.x, area.max.y));
        let sresp = ui.interact(sp, egui::Id::new("cv_split"), Sense::drag());
        if sresp.hovered() || sresp.dragged() { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal); }
        if sresp.dragged() { self.cv_split = ((self.cv_split * (area.width() - gap)) + sresp.drag_delta().x) / (area.width() - gap); }

        let mut pick: Option<(usize, usize)> = None;
        let mut open: Option<(usize, usize)> = None;
        let mut only_toggle = false;
        let mut sort_left: Option<usize> = None;
        let mut sort_right: Option<usize> = None;
        // правая кнопка по ячейке: 'n' — скопировать название, 'c' — скопировать все объекты для Ctrl+V в окне рендера
        let mut cell_menu: Option<(char, usize, usize)> = None;
        ui.scope_builder(UiBuilder::new().max_rect(left).layout(Layout::top_down(Align::LEFT)), |ui| {
            ui.set_clip_rect(left.intersect(ui.clip_rect()));
            let th = (left.height() - bottom_h).max(60.0);
            let heads: Vec<String> = ["Cell Name", "Grid", "Ref Count", "Path"].iter().map(|t| tl(t).to_string()).collect();
            let cvrows = &self.cv_rows;
            let has_masters = self.active.map_or(false, |a| !super::render::masters_of(&self.files[a]).is_empty());
            let dark_now = self.st.dark;
            let has_active = self.active.is_some();
            let cvsel = self.cv_sel;
            let own_cell = |f: usize, r: usize| self.own_cell(f, r).is_some();
            if self.cv_goto {
                if let Some(ni) = view.iter().position(|&i| Some((cvrows[i].f, cvrows[i].r)) == cvsel) { ui.data_mut(|dt| dt.insert_temp(egui::Id::new("cv_grid1").with("goto"), ni)); }
                if let Some(oi) = self.cv_osel { ui.data_mut(|dt| dt.insert_temp(egui::Id::new("cv_grid2").with("goto"), oi)); }
            }
            let grid_id = egui::Id::new("cv_grid1");
            ui.data_mut(|d| d.insert_temp(grid_id.with("white_body"), true));
            let out = super::grid::grid(ui, grid_id, Vec2::new(left.width(), th), &heads, &[230.0, 120.0, 80.0, 60.0], view.len(), 17.0, 20.0, self.cv_sort,
                &|i| { let cr = &cvrows[view[i]]; cvsel == Some((cr.f, cr.r)) },
                &mut |i, c| {
                    let cr = &cvrows[view[i]];
                    let mut g = GCell::new(match c { 0 => cr.name.clone(), 1 => format!("{}{}", cr.grid, if cr.mine && has_masters { " *" } else { "" }), 2 => cr.refs.to_string(), _ => (if cr.path { "Y" } else { "N" }).to_string() });
                    if cr.modified { g.color = Some(super::ui::state_color(State::Modified, false, dark_now)); }
                    g.bg = Self::hl_color(cr.hl, dark_now);
                    g
                },
                &mut |ui, i| {
                    let Some(cr) = view.get(i).map(|&k| &cvrows[k]) else { return };
                    if ui.button(tl("Copy cell name")).clicked() { cell_menu = Some(('n', cr.f, cr.r)); ui.close_menu(); }
                    if ui.button(tl("Copy cell contents")).on_hover_text(tl("All objects of the cell go to the Render Window clipboard: Ctrl+V pastes them under the cursor, Ctrl+Shift+V with nothing selected keeps their original coordinates.")).clicked() {
                        cell_menu = Some(('c', cr.f, cr.r)); ui.close_menu();
                    }
                    if ui.add_enabled(has_active, egui::Button::new(tl("Deleted objects of this cell…"))).clicked() { cell_menu = Some(('d', cr.f, cr.r)); ui.close_menu(); }
                    // удалить можно только локацию, которую добавил активный плагин (не локацию мастера)
                    if ui.add_enabled(own_cell(cr.f, cr.r), egui::Button::new(tl("Delete cell"))).on_disabled_hover_text(tl("Only a cell added by the active plugin can be deleted; master cells cannot.")).clicked() { cell_menu = Some(('x', cr.f, cr.r)); ui.close_menu(); }
                });
            if let Some(c) = out.sort { sort_left = Some(c); }
            if let Some(i) = out.click { let cr = &cvrows[view[i]]; pick = Some((cr.f, cr.r)); }
            if let Some(i) = out.dbl { let cr = &cvrows[view[i]]; open = Some((cr.f, cr.r)); }
            ui.add_space(2.0);
            if ui.add(egui::Button::new(tl("Show modified only")).selected(only).min_size(Vec2::new(140.0, 22.0))).clicked() { only_toggle = true; }
        });
        self.cv_goto = false;
        if only_toggle { self.cv_only_mod = !self.cv_only_mod; if let Some(p) = self.cv_sel { self.load_cv_objects(p); } }
        if let Some(c) = sort_left { self.cv_sort = Some(match self.cv_sort { Some((sc, a)) if sc == c => (c, !a), _ => (c, true) }); }
        if let Some(p) = pick { self.cv_sel = Some(p); self.load_cv_objects(p); }
        if let Some((f, r)) = open { self.r3_load_cell(f, r); }
        match cell_menu {
            Some(('n', f, r)) => {
                let name = self.cv_rows.iter().find(|c| c.f == f && c.r == r).map(|c| c.name.clone()).unwrap_or_else(|| self.files[f].recs[r].id.clone());
                ui.ctx().copy_text(name);
            }
            Some(('d', f, r)) => {
                let title = self.cv_rows.iter().find(|c| c.f == f && c.r == r).map(|c| c.name.clone()).unwrap_or_else(|| self.cell_title(f, r));
                if let Some(k) = super::r3edit::rec_cell_key(&self.files[f], r) { self.open_deleted_report(Some((k, title))); }
            }
            Some(('x', f, r)) => { self.delete_own_cell(f, r); }
            Some((_, f, r)) => self.copy_cell_contents(ui.ctx(), f, r),
            None => {}
        }

        // правая часть: заголовок, объекты, фильтр
        let title = match self.cv_sel {
            Some((f, r)) => {
                let rec = &self.files[f].recs[r];
                let nm = self.cv_rows.iter().find(|c| c.f == f && c.r == r).map(|c| c.name.clone()).unwrap_or_else(|| rec.id.clone());
                if rec.extra.is_empty() { format!("{nm} {}", tl("Objects")) } else { format!("{nm} ({}) {}", rec.extra.replace(',', ", "), tl("Objects")) }
            }
            None => tl("Objects").to_string(),
        };
        let objs = &self.cv_objs;
        let mut flt_cells = std::mem::take(&mut self.cv_filter);
        let mut cv_hover: Option<String> = None;
        let (mut obj_click, mut obj_dbl): (Option<usize>, Option<usize>) = (None, None);
        let mut move_obj: Option<usize> = None;
        let mut restore_obj: Option<(String, u32)> = None;
        let mut ownership = None;
        let move_on = self.st.move_cells;
        let touched = self.cv_touched.clone();
        let dark_now = self.st.dark;
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::top_down(Align::LEFT)), |ui| {
            ui.set_clip_rect(right.intersect(ui.clip_rect()));
            ui.vertical_centered(|ui| { ui.label(title); });
            let th = (right.height() - bottom_h - 24.0).max(60.0);
            let heads: Vec<String> = ["Object ID", "Type", "Ownership"].iter().map(|t| tl(t).to_string()).collect();
            let osel = self.cv_osel;
            let grid_id = egui::Id::new("cv_grid2");
            ui.data_mut(|d| d.insert_temp(grid_id.with("white_body"), true));
            let o2 = super::grid::grid(ui, grid_id, Vec2::new(right.width(), th), &heads, &[260.0, 110.0, 130.0], objs.len(), 17.0, 20.0, self.cv_osort,
                &|i| osel == Some(i), &mut |i, c| { let o = &objs[i]; let mut g = GCell::new(match c { 0 => o.id.clone(), 1 => o.ty.clone(), _ => o.own.clone() }); if let CvKey::Ref(ow, n) = &o.key { if touched.contains(&(ow.to_lowercase(), *n)) { g.color = Some(super::ui::state_color(State::Modified, false, dark_now)); } } g.bg = Self::hl_color(o.hl, dark_now); if o.deleted { g.strike = true; g.color = Some(egui::Color32::GRAY); } g },
                &mut |ui, i| {
                    if objs[i].deleted {
                        if let CvKey::Ref(owner, num) = &objs[i].key { ui.set_min_width(160.0); if ui.add(egui::Button::new(tl("Restore")).wrap_mode(egui::TextWrapMode::Extend)).clicked() { restore_obj = Some((owner.clone(), *num)); ui.close_menu(); } }
                        return;
                    }
                    if let CvKey::Ref(owner, num) = &objs[i].key {
                        if objs[i].ty == super::ui::type_title(b"NPC_") {
                            if ui.add(egui::Button::new(tl("Ownership")).wrap_mode(egui::TextWrapMode::Extend)).clicked() {
                                ownership = Some((objs[i].id.trim_end_matches(" *").to_owned(), owner.clone(), *num));
                                ui.close_menu();
                            }
                        }
                    }
                    if let (CvKey::Ref(..), true) = (&objs[i].key, move_on) { if ui.button(if super::i18n::is_ru() { "Перенести в ячейку…" } else { "Move to cell…" }).clicked() { move_obj = Some(i); ui.close_menu(); } }
                });
            if let Some(c) = o2.sort { sort_right = Some(c); }
            if let Some(i) = o2.hover { cv_hover = Some(objs[i].id.trim_end_matches(" *").to_string()); }
            obj_click = o2.click;
            obj_dbl = o2.dbl;
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled(!flt_cells.is_empty(), egui::Button::new("×").min_size(Vec2::splat(20.0)))
                        .on_hover_text(tl("Clear filter")).clicked() { flt_cells.clear(); }
                    let label = tl("Filter cells:");
                    let label_width = ui.painter().layout_no_wrap(label.into(), egui::TextStyle::Body.resolve(ui.style()), ui.visuals().text_color()).size().x;
                    let w = (ui.available_width() - label_width - ui.spacing().item_spacing.x - 8.0).max(36.0);
                    ui.add_sized([w, 20.0], TextEdit::singleline(&mut flt_cells));
                    ui.label(label);
                });
            });
        });
        self.cv_filter = flt_cells;
        if let Some((id, owner, num)) = ownership { self.open_cell_npc_ownership(id, owner, num); }
        if let (Some((owner, num)), Some((f, r))) = (restore_obj, self.cv_for) {
            if let Some(ar) = super::r3edit::rec_cell_key(&self.files[f], r).and_then(|k| self.active_cell_rec(&k)) { self.restore_deleted(&[(owner, num, ar)]); }
        }
        if let (Some(i), Some((f, r))) = (move_obj, self.cv_for) {
            if let Some(o) = self.cv_objs.get(i).cloned() { if let CvKey::Ref(owner, num) = o.key { self.start_move(super::r3edit::RefSrc { owner, num, file: f, rec: r }, o.id.trim_end_matches(" *").to_string()); } }
        }
        if let Some(c) = sort_right { self.cv_osort = Some(match self.cv_osort { Some((sc, a)) if sc == c => (c, !a), _ => (c, true) }); self.sort_cv_objs(); }
        if let Some(i) = obj_click { self.cv_osel = Some(i); }
        if let Some(i) = obj_dbl { self.cv_osel = Some(i); self.cv_show_object(i); }
        if let Some(id) = cv_hover { self.hover = Some(Hov::Id(id)); }
        // стрелки вверх/вниз двигают выбор в том списке, куда последним кликнули; списки независимы
        let ptr = ui.input(|i| i.pointer.hover_pos());
        if ui.input(|i| i.pointer.any_pressed()) {
            if let Some(p) = ptr { if left.contains(p) { self.cv_focus = 0; } else if right.contains(p) { self.cv_focus = 1; } }
        }
        let busy = ui.ctx().wants_keyboard_input();
        if !busy && ptr.map_or(false, |p| area.contains(p)) {
            let d: i32 = ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) { 1 } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) { -1 } else { 0 }
            });
            if d != 0 {
                if self.cv_focus == 0 {
                    let cur = view.iter().position(|&i| Some((self.cv_rows[i].f, self.cv_rows[i].r)) == self.cv_sel);
                    let n = view.len() as i32;
                    if n > 0 {
                        let ni = match cur { Some(c) => (c as i32 + d).clamp(0, n - 1), None => 0 } as usize;
                        let cr = &self.cv_rows[view[ni]];
                        let p = (cr.f, cr.r);
                        self.cv_sel = Some(p);
                        self.load_cv_objects(p);
                        ui.data_mut(|dt| dt.insert_temp(egui::Id::new("cv_grid1").with("goto"), ni));
                    }
                } else {
                    let n = self.cv_objs.len() as i32;
                    if n > 0 {
                        let ni = match self.cv_osel { Some(c) => (c as i32 + d).clamp(0, n - 1), None => 0 } as usize;
                        self.cv_osel = Some(ni);
                        ui.data_mut(|dt| dt.insert_temp(egui::Id::new("cv_grid2").with("goto"), ni));
                    }
                }
            }
        }
        ui.allocate_rect(area, Sense::hover());
    }
}

// Наборы статиков: правила по началу ID или имени файла модели. Набор не хранит списка ID и каждый раз
// фильтрует то, что есть в загруженных файлах, поэтому любая версия мастера (Morrowind/MFR с OAAB, Tamriel Data)
// показывает ровно своё содержимое, а набор без моделей в загруженных файлах в списке не появляется.
// Правило: (шаблон, область). '*' в шаблоне — одно слово без '_' (культура в ID Tamriel Data: t_*_cave).
// Область: 0 — любая, 1 — экстерьеры, 2 — интерьеры, 3 — по слову _x_ / _i_ в ID (как у Tamriel Data).
type StaticRule = (&'static str, u8);
const STATIC_GROUPS: &[(&str, &[StaticRule])] = &[
    ("All statics", &[]),
    ("Hlaalu", &[("ex_hlaalu_", 1), ("in_hlaalu_", 2), ("ab_ex_hla", 1), ("ab_in_hla", 2), ("t_de_sethla_", 3)]),
    ("Redoran", &[("ex_redoran_", 1), ("ex_r_", 1), ("ex_redwall", 1), ("in_redoran_", 2), ("in_r_", 2), ("ab_ex_red", 1), ("ab_in_red", 2), ("t_de_setred_", 3)]),
    ("Telvanni", &[("ex_t_", 1), ("ex_telv_", 1), ("ex_telvanni_", 1), ("ab_ex_tel", 1), ("in_t_", 2), ("ab_in_tel", 2), ("t_de_settelv", 3)]),
    ("Vivec", &[("ex_vivec_", 1), ("ex_v_", 1), ("in_vivec_", 2), ("in_v_", 2), ("ex_gg_", 1), ("sky_xre_ds_portcullis", 1)]),
    ("Velothi", &[("ex_velothi", 1), ("in_velothi", 2), ("ab_ex_vel", 1), ("ab_in_vel", 2), ("t_de_setveloth_", 3)]),
    ("Mournhold", &[("ex_mh_", 1), ("in_mh_", 2), ("in_om_", 2), ("t_de_setmh_", 3), ("t_de_setom", 3)]),
    ("Indoril", &[("t_de_setind_", 3)]),
    ("Dres", &[("t_de_setdres", 3)]),
    ("Necrom", &[("t_de_setnecrom_", 3)]),
    ("Common buildings", &[("ex_common_", 1), ("ex_de_", 1), ("ab_ex_de", 1), ("ab_ex_com", 1), ("in_c_", 2), ("in_common_", 2), ("ab_in_de", 2), ("ab_in_com", 2), ("t_de_set_", 3), ("t_de_setharbo", 3), ("t_de_setruin_", 3)]),
    ("Ashlander", &[("ex_ashl_", 1), ("ab_ex_ashl", 1), ("in_ashl_", 2), ("ab_in_ashl", 2)]),
    ("Imperial", &[("ex_imp_", 1), ("in_imp_", 2), ("in_impsmall_", 2), ("in_impbig_", 2), ("ab_ex_imp", 1), ("ab_in_imp", 2), ("bm_colony", 1), ("ab_ex_colony", 1), ("t_imp_setmw_", 3), ("t_imp_legionmw_", 3), ("t_imp_setchapelmw_", 3)]),
    ("Cyrodiil", &[("t_imp_setgc", 3), ("t_imp_setkva", 3), ("t_imp_setanv_", 3), ("t_imp_setstr_", 3), ("t_imp_setchapel_", 3), ("t_imp_legioncyr_", 3), ("t_imp_setcolfor", 3), ("t_imp_dngruincyr", 3), ("t_cyr_", 3)]),
    ("Nord", &[("ex_nord_", 1), ("ex_s_", 1), ("bm_ex_", 1), ("in_nord_", 2), ("ab_ex_nord", 1), ("ab_in_nord", 2), ("t_nor_set", 3), ("t_imp_dngruinsky", 3), ("t_imp_setsky_", 3), ("t_imp_setnord", 3), ("t_imp_legionsky_", 3)]),
    ("Dwemer", &[("ex_dwrv_", 1), ("ex_dwemer_", 1), ("in_dwrv_", 2), ("in_dwemer_", 2), ("in_dwe_", 2), ("ab_ex_dwrv", 1), ("ab_in_dwrv", 2), ("t_dwe_", 3)]),
    ("Daedric", &[("ex_dae_", 1), ("ex_daedric_", 1), ("in_dae_", 2), ("ab_ex_dae", 1), ("ab_in_dae", 2), ("t_dae_", 3)]),
    ("Strongholds", &[("ex_strong_", 1), ("ex_stronghold_", 1), ("ex_strongruin", 1), ("in_strong_", 2), ("in_stronghold_", 2), ("in_strongruin", 2), ("ab_ex_str", 1), ("ab_in_str", 2), ("t_de_dngstrong", 3)]),
    ("Ayleid", &[("t_ayl_", 3)]),
    ("Breton", &[("t_bre_", 3)]),
    ("Redguard", &[("t_rga_", 3)]),
    ("Orc", &[("t_orc_", 3)]),
    ("Direnni", &[("t_he_dngdirenni", 3)]),
    ("Tombs and crypts", &[("ab_in_comcry", 2), ("ab_ex_comcry", 1), ("ex_bm_tomb", 1), ("in_bm_tomb", 2), ("bm_tomb", 2),
        ("t_*_dngcrypt", 3), ("t_imp_dngcolbarrow", 3), ("t_nor_dngbarrow", 3), ("t_ned_dngcairn", 3)]),
    ("Sewers", &[("in_sewer", 2), ("in_m_sewer", 2), ("ab_in_sewer", 2), ("t_imp_dngsewers", 3)]),
    ("Caves", &[("ex_cave_", 1), ("in_mudcave", 2), ("in_mud_", 2), ("in_lavacave", 2), ("in_lava_", 2), ("in_moldcave", 2), ("in_mold_", 2),
        ("in_pycave", 2), ("in_py_", 2), ("in_bonecave", 2), ("in_bone_", 2), ("in_bmcave", 2), ("in_bm_cave", 2), ("bm_ic_", 2), ("bm_ic", 2),
        ("in_cavern", 2), ("in_dreugh_", 2), ("ab_in_mv", 2), ("ab_in_cave", 2), ("oaab_in_cave", 2), ("ab_ex_cave", 1), ("ab_in_lava", 2), ("ab_in_bone", 2), ("t_*_cave", 2), ("t_glb_dngdreu", 3)]),
    ("Mines", &[("ab_in_mine", 2), ("ab_in_kwama", 2), ("t_com_setmine", 3)]),
    ("Sotha Sil", &[("in_sotha", 2)]),
    ("Furniture", &[("furn_", 0), ("ab_furn", 0), ("oaab_furn", 0), ("g_furn", 0), ("t_*_furn", 0)]),
    ("Plants and trees", &[("flora_", 0), ("ab_flora", 0), ("t_*_flora", 0)]),
    ("Rocks and terrain", &[("terrain_", 0), ("ab_terr", 0), ("t_*_terr", 0)]),
];

/// начало текста по шаблону с одним '*' (слово без '_')
fn starts_with_pattern(text: &str, pattern: &str) -> bool {
    match pattern.split_once('*') {
        None => text.starts_with(pattern),
        Some((head, tail)) => text.strip_prefix(head).is_some_and(|rest| {
            let word = rest.find('_').unwrap_or(rest.len());
            word > 0 && rest[word..].starts_with(tail)
        }),
    }
}

/// ID и модель (в нижнем регистре) подходят набору; area: 0 — все, 1 — экстерьеры, 2 — интерьеры
fn matches_static_group((group, area): (usize, usize), id: &str, mesh: &str) -> bool {
    if group == 0 { return true; }
    let Some((_, rules)) = STATIC_GROUPS.get(group) else { return true };
    let basename = mesh.rsplit(['\\', '/']).next().unwrap_or_default();
    rules.iter().any(|&(pattern, rule_area)| {
        if !(starts_with_pattern(id, pattern) || starts_with_pattern(basename, pattern)) { return false; }
        let kind = match rule_area {
            3 => if id.contains("_x_") { 1 } else if id.contains("_i_") { 2 } else { 0 },
            n => n,
        };
        area == 0 || kind == 0 || kind as usize == area
    })
}

/// число статиков в каждом наборе (для списка: пустые наборы не показываются)
fn static_group_counts(rows: &[super::ui::RowData]) -> Vec<usize> {
    let mut counts = vec![0; STATIC_GROUPS.len()];
    counts[0] = rows.len();
    for row in rows {
        for (g, count) in counts.iter_mut().enumerate().skip(1) {
            if matches_static_group((g, 0), &row.fl[0], &row.fl[5]) { *count += 1; }
        }
    }
    counts
}

#[cfg(test)]
#[test]
fn static_set_matches_ids_and_model_paths_and_obeys_area_selection() {
    let g = |name: &str| STATIC_GROUPS.iter().position(|s| s.0 == name).unwrap();
    let (hla, caves, furn, tombs) = (g("Hlaalu"), g("Caves"), g("Furniture"), g("Tombs and crypts"));
    assert!(matches_static_group((hla, 1), "ex_hlaalu_bridge_01", ""));
    assert!(!matches_static_group((hla, 2), "ex_hlaalu_bridge_01", ""));
    assert!(matches_static_group((hla, 2), "custom_corridor", "mfr\\i\\in_hlaalu_hall_3way.nif"));
    assert!(!matches_static_group((hla, 0), "ex_hlaaluish", "ex_imp_wall_01.nif"));
    assert!(matches_static_group((caves, 2), "in_bonecave2_corner", ""));
    // Tamriel Data: область по слову _x_ / _i_, культура — любым словом
    assert!(matches_static_group((hla, 1), "t_de_sethla_x_wall_01", ""));
    assert!(!matches_static_group((hla, 2), "t_de_sethla_x_wall_01", ""));
    assert!(matches_static_group((hla, 2), "t_de_sethla_i_hall_01", ""));
    assert!(matches_static_group((caves, 2), "t_sky_cavere_i_wall_01", ""));
    assert!(!matches_static_group((caves, 0), "t__cave_01", ""));
    assert!(matches_static_group((furn, 1), "t_de_furn_rug_01", ""));
    assert!(matches_static_group((furn, 2), "ab_furn_shelf_01", ""));
    assert!(matches_static_group((tombs, 2), "t_rga_dngcrypt_i_wall_01", ""));
    // Red Mountain расформирован: ex_gg_ и портикулис — к Вивеку, ex_redwall — к Редорану
    assert!(!STATIC_GROUPS.iter().any(|s| s.0 == "Red Mountain"));
    assert!(matches_static_group((g("Vivec"), 1), "ex_gg_fence_01", ""));
    assert!(matches_static_group((g("Vivec"), 1), "sky_xre_ds_portcullis", ""));
    assert!(matches_static_group((g("Redoran"), 1), "ex_redwall_b_01", ""));
    // строка области есть только у наборов с разными областями в правилах
    assert!(STATIC_GROUPS[furn].1.iter().all(|r| r.1 == 0));
    assert!(STATIC_GROUPS[hla].1.iter().any(|r| r.1 != 0));
    assert!(!matches_static_group((g("Telvanni"), 0), "t_de_sethla_x_wall_01", ""));
}

fn static_group_controls(ui: &mut Ui, rows: &[super::ui::RowData], gen: u64) -> (usize, usize) {
    let id = ui.id().with("static_group");
    let (mut group, mut area) = ui.data(|d| d.get_temp::<(usize, usize)>(id)).unwrap_or_default();
    if group >= STATIC_GROUPS.len() { group = 0; }
    // счёт по наборам пересчитывается только при смене загруженных данных
    let counts_id = id.with("counts");
    let stamp = (gen, rows.as_ptr() as usize, rows.len());
    let counts = match ui.data(|d| d.get_temp::<((u64, usize, usize), std::sync::Arc<Vec<usize>>)>(counts_id)) {
        Some((st, c)) if st == stamp => c,
        _ => {
            let c = std::sync::Arc::new(static_group_counts(rows));
            ui.data_mut(|d| d.insert_temp(counts_id, (stamp, c.clone())));
            c
        }
    };
    let label = |i: usize| format!("{} ({})", tl(STATIC_GROUPS[i].0), counts[i]);
    ui.label(tl("Static set"));
    egui::ComboBox::from_id_salt("static_group_choice").selected_text(label(group)).height(480.).show_ui(ui, |ui| {
        for i in 0..STATIC_GROUPS.len() {
            // наборы без моделей в загруженных файлах не показываются
            if i == 0 || counts[i] > 0 || i == group { ui.selectable_value(&mut group, i, label(i)); }
        }
    });
    // строка «Все / Экстерьеры / Интерьеры» только у наборов, где правила различают область
    let has_area = STATIC_GROUPS[group].1.iter().any(|&(_, a)| a != 0);
    if has_area {
        let areas = ["All", "Exteriors", "Interiors"];
        // число статиков набора в каждой области (пересчёт при смене набора или данных)
        let area_id = id.with("area_counts");
        let area_counts = match ui.data(|d| d.get_temp::<((u64, usize, usize), usize, [usize; 3])>(area_id)) {
            Some((st, g, c)) if st == stamp && g == group => c,
            _ => {
                let c = [0, 1, 2].map(|a| rows.iter().filter(|row| matches_static_group((group, a), &row.fl[0], &row.fl[5])).count());
                ui.data_mut(|d| d.insert_temp(area_id, (stamp, group, c)));
                c
            }
        };
        let area_label = |i: usize| format!("{} ({})", tl(areas[i]), area_counts[i]);
        egui::ComboBox::from_id_salt("static_area").selected_text(area_label(area)).show_ui(ui, |ui| {
            for i in 0..areas.len() {
                ui.selectable_value(&mut area, i, area_label(i));
            }
        });
    }
    ui.data_mut(|d| d.insert_temp(id, (group, area)));
    (group, if has_area { area } else { 0 })
}

const OBJECT_COPY_PREFIX: &str = "MFRCS-OBJECT/1\n";
const OBJECT_COPY_LIMIT: usize = 8 * 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
struct ObjectClipboard {
    encoding: String,
    raw: Vec<u8>,
}

fn decode_object_record(text: &str) -> Option<(Vec<u8>, &'static encoding_rs::Encoding, [u8; 4], String)> {
    let data = text.strip_prefix(OBJECT_COPY_PREFIX).filter(|s| s.len() <= OBJECT_COPY_LIMIT * 4 + 128)?;
    let packet: ObjectClipboard = serde_json::from_str(data).ok()?;
    let raw = packet.raw;
    if !(16..=OBJECT_COPY_LIMIT).contains(&raw.len())
        || u32::from_le_bytes(raw[4..8].try_into().ok()?) as usize != raw.len() - 16
        || mfrcs::core::read_state(&raw) & 0x20 != 0
    {
        return None;
    }
    let encoding = encoding_rs::Encoding::for_label(packet.encoding.as_bytes())?;
    let tag = raw[..4].try_into().ok()?;
    if !super::columns::tabs().iter().any(|tab| tab.tag == tag) { return None; }
    let (id, _, _) = mfrcs::core::scan_key(&tag, &raw, encoding);
    (!id.is_empty()).then_some((raw, encoding, tag, id))
}

pub(super) fn object_record_in_clipboard() -> bool {
    arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text())
        .is_ok_and(|text| decode_object_record(&text).is_some())
}

fn obj_context(ui: &mut Ui, files: &[mfrcs::core::PluginFile], file: usize, record: usize,
               can_revert: bool, can_paste: bool, action: &mut Option<(char, usize, usize)>, new_object: &mut bool) {
    if ui.button(tl("New")).clicked() { *new_object = true; ui.close_menu(); }
    let entries = [("Edit", 'e'), ("Use Info", 'i'), ("Duplicate", 'd'), ("Delete", 'x'), ("Add to object palette", 'p')];
    for (label, kind) in entries {
        if ui.button(tl(label)).clicked() { *action = Some((kind, file, record)); ui.close_menu(); }
    }
    if &files[file].recs[record].tag == b"CREA" && ui.button(tl("Open in Preview Window")).clicked() {
        *action = Some(('v', file, record));
        ui.close_menu();
    }
    if can_revert && ui.button(tl("Revert to master")).clicked() {
        *action = Some(('r', file, record));
        ui.close_menu();
    }
    ui.separator();
    if ui.button(tl("Copy object record")).clicked() {
        *action = Some(('c', file, record));
        ui.close_menu();
    }
    if ui.add_enabled(can_paste, egui::Button::new(tl("Paste object record"))).clicked() {
        *action = Some(('P', file, record));
        ui.close_menu();
    }
    if ui.button(tl("Copy ID")).clicked() { ui.ctx().copy_text(files[file].recs[record].id.clone()); ui.close_menu(); }
}


#[cfg(test)]
mod clipboard_tests {
    use super::*;
    use mfrcs::core::PluginFile;

    #[test]
    fn object_record_menu_rejects_plain_ids_and_render_clipboard_text() {
        for text in ["", "AB_dri_GuarMilk", "MFRCS objects: 4", "MFRCS-OBJECT/1\n{}"] {
            assert!(decode_object_record(text).is_none());
        }
    }

    #[test]
    fn base_record_transfer_preserves_fields_tab_and_undo() {
        let mut source = crate::app::audit_tests::app();
        let mut value = mfrcs::core::template(b"MISC").unwrap();
        value["id"] = "copy_test_item".into();
        value["name"] = "Памятная монета".into();
        value["mesh"] = r"m\coin.nif".into();
        value["icon"] = r"m\coin.dds".into();
        value["data"]["value"] = 27.into();
        let src = source.files[0].insert_new(0, value).unwrap();
        let record = source.files[0].record_json(src).unwrap();
        let bytes = source.files[0].raw(src).to_vec();
        let packet = ObjectClipboard { encoding: "windows-1251".into(), raw: bytes.clone() };
        let text = format!("{OBJECT_COPY_PREFIX}{}", serde_json::to_string(&packet).unwrap());

        let mut receiver = crate::app::audit_tests::app();
        receiver.cur_tab = receiver.tabs.iter().position(|t| t.tag == *b"STAT").unwrap();
        assert_eq!(receiver.import_object_record(&text).unwrap(), "copy_test_item");
        assert_eq!(receiver.tabs[receiver.cur_tab].tag, *b"MISC");
        let (file, rec) = receiver.sel.unwrap();
        assert_eq!(receiver.files[file].raw(rec), bytes);
        assert!(receiver.import_object_record(&text).is_err());
        receiver.do_undo();
        assert!(receiver.files[file].recs[rec].hidden);
        receiver.do_redo();
        assert!(!receiver.files[file].recs[rec].hidden);
        let saved = PluginFile::from_bytes("reopened.esp", receiver.files[file].to_bytes(), Some("windows-1251")).unwrap();
        let reopened = saved.recs.iter().position(|r| r.id == "copy_test_item").unwrap();
        assert_eq!(saved.record_json(reopened).unwrap(), record);
        receiver.active = None;
        assert!(receiver.import_object_record(&text).is_err());
    }
}

#[cfg(test)]
mod window_drag_tests {
    use super::*;
    use eframe::egui::{Event, Modifiers, PointerButton};

    fn frame(ctx: &egui::Context, events: Vec<Event>) -> Rect {
        let mut out = Rect::NOTHING;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 1000.0));
        let _ = ctx.run(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
            out = desktop_window(ctx, "Test", 1, 0, screen, Pos2::new(300.0, 200.0), Vec2::new(600.0, 400.0), Vec2::new(200.0, 150.0), |ui| { ui.label("text"); ui.allocate_space(ui.available_size()); }).unwrap();
        });
        out
    }

    fn drag(ctx: &egui::Context, from: Pos2, by: Vec2) -> Rect {
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(ctx, vec![Event::PointerMoved(from)]);
        frame(ctx, vec![button(from, true)]);
        for k in 1..=5 { frame(ctx, vec![Event::PointerMoved(from + by * (k as f32 / 5.0))]); }
        frame(ctx, vec![button(from + by, false)]);
        frame(ctx, vec![]);
        frame(ctx, vec![])
    }

    #[test]
    fn window_moves_by_title_only_and_resizes_from_every_corner() {
        let ctx = egui::Context::default();
        for _ in 0..3 { frame(&ctx, vec![]); }
        let r0 = frame(&ctx, vec![]);
        // перетаскивание за пустое место окна его не двигает
        let r1 = drag(&ctx, r0.center() + Vec2::new(0.0, 60.0), Vec2::new(80.0, 50.0));
        assert!((r1.min - r0.min).length() < 1.0, "body drag moved the window: {r0:?} -> {r1:?}");
        // за заголовок двигает
        let r2 = drag(&ctx, r1.min + Vec2::new(150.0, 12.0), Vec2::new(80.0, 50.0));
        assert!((r2.min - r1.min - Vec2::new(80.0, 50.0)).length() < 2.0, "title drag: {r1:?} -> {r2:?}");
        // левый нижний угол растягивает сразу в обе стороны
        let r3 = drag(&ctx, Pos2::new(r2.left() + 1.0, r2.bottom() - 1.0), Vec2::new(-60.0, 40.0));
        assert!((r3.width() - r2.width() - 60.0).abs() < 2.0 && (r3.height() - r2.height() - 40.0).abs() < 2.0, "left-bottom corner: {r2:?} -> {r3:?}");
        assert!((r3.right() - r2.right()).abs() < 1.0 && (r3.top() - r2.top()).abs() < 1.0);
        // левый верхний угол тоже
        let r4 = drag(&ctx, Pos2::new(r3.left() + 1.0, r3.top() + 1.0), Vec2::new(-30.0, -20.0));
        assert!((r4.width() - r3.width() - 30.0).abs() < 2.0 && (r4.height() - r3.height() - 20.0).abs() < 2.0, "left-top corner: {r3:?} -> {r4:?}");
    }
}
