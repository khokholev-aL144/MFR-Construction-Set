//! A single-actor preview driven by the animation intervals carried in its assets.
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use eframe::egui::{self, Key, Rect, Sense, TextureHandle, TextureOptions, Ui, Vec2};

use super::animation::{self, AnimationGroup, PreviewAnimation};
use super::assets::Assets;
use super::i18n::tl;
use super::nifview;

pub(super) const CREATURE_DROP: u8 = 4;
const FPS: f32 = 15.;

#[derive(Clone, Copy, PartialEq)]
struct View {
    yaw: f32,
    pitch: f32,
    group: usize,
    time: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            yaw: 180.,
            pitch: 12.,
            group: 0,
            time: 0.,
        }
    }
}

enum Request {
    Load(String, View),
    Render(View),
}

struct ResultFrame {
    groups: Option<Vec<AnimationGroup>>,
    view: View,
    pixels: Option<Vec<u8>>,
}

struct Worker {
    tx: mpsc::SyncSender<(egui::ViewportId, Request)>,
    rx: mpsc::Receiver<ResultFrame>,
}

struct Asset {
    bytes: Vec<u8>,
    animation: Option<PreviewAnimation>,
}

impl Asset {
    fn render(&self, view: View, assets: &mut Assets) -> Option<Vec<u8>> {
        let pose = self
            .animation
            .as_ref()
            .and_then(|anim| anim.sample(view.group, view.time));
        let bytes = pose.as_deref().unwrap_or(&self.bytes);
        nifview::render_actor(bytes, view.yaw, view.pitch, &mut |path| {
            assets.rgba("Textures", path)
        })
        .ok()
    }
}

impl Worker {
    fn start(ctx: egui::Context, game: PathBuf, paths: super::assets::DataPaths) -> Option<Self> {
        let (tx, work) = mpsc::sync_channel(1);
        let (done, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("actor-preview".into())
            .spawn(move || {
                let mut assets = Assets::with_paths(game.clone(), paths.clone());
                let mut actor: Option<Asset> = None;
                while let Ok((viewport, request)) = work.recv() {
                    let result = match request {
                        Request::Load(path, view) => {
                            assets = Assets::with_paths(game.clone(), paths.clone());
                            actor = None;
                            let path = path.replace('/', "\\");
                            let path = if path
                                .get(..7)
                                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Meshes\\"))
                            {
                                &path[7..]
                            } else {
                                &path
                            };
                            let (directory, file) =
                                path.rsplit_once('\\').map_or(("", path), |(d, f)| (d, f));
                            let alternate = if directory.is_empty() {
                                format!("x{file}")
                            } else {
                                format!("{directory}\\x{file}")
                            };
                            let companion = animation::companion(&mut assets, path);
                            let candidates = if !file.starts_with(['x', 'X']) && companion.is_some()
                            {
                                [alternate.as_str(), path]
                            } else {
                                [path, alternate.as_str()]
                            };
                            let mut pixels = None;
                            for candidate in candidates {
                                let Some(bytes) = assets.read("Meshes", candidate) else {
                                    continue;
                                };
                                let Some(image) = nifview::render_actor(
                                    &bytes,
                                    view.yaw,
                                    view.pitch,
                                    &mut |path| assets.rgba("Textures", path),
                                )
                                .ok() else {
                                    continue;
                                };
                                let animation =
                                    PreviewAnimation::load(&bytes, companion.as_deref());
                                actor = Some(Asset { bytes, animation });
                                pixels = Some(image);
                                break;
                            }
                            let groups = actor
                                .as_ref()
                                .and_then(|a| a.animation.as_ref())
                                .map(|a| a.groups.clone())
                                .unwrap_or_default();
                            ResultFrame {
                                groups: Some(groups),
                                view,
                                pixels,
                            }
                        }
                        Request::Render(view) => ResultFrame {
                            groups: None,
                            view,
                            pixels: actor
                                .as_ref()
                                .and_then(|actor| actor.render(view, &mut assets)),
                        },
                    };
                    if done.send(result).is_err() {
                        break;
                    }
                    ctx.request_repaint_of(viewport);
                }
            })
            .ok()?;
        Some(Self { tx, rx })
    }
}

pub(super) struct ActorPreview {
    actor: Option<(String, String)>,
    load: bool,
    loading: bool,
    busy: bool,
    failed: bool,
    worker: Option<Worker>,
    paths: super::assets::DataPaths,
    resource_epoch: u64,
    groups: Vec<AnimationGroup>,
    view: View,
    rendered: Option<View>,
    image: Option<TextureHandle>,
    playing: bool,
    repeat: bool,
    last_tick: Option<f64>,
    seconds: f32,
    zoom: f32,
}

impl Default for ActorPreview {
    fn default() -> Self {
        Self {
            actor: None,
            load: false,
            loading: false,
            busy: false,
            failed: false,
            worker: None,
            paths: Default::default(),
            resource_epoch: 0,
            groups: vec![],
            view: View::default(),
            rendered: None,
            image: None,
            playing: false,
            repeat: true,
            last_tick: None,
            seconds: 0.,
            zoom: 1.,
        }
    }
}

impl ActorPreview {
    pub fn select(&mut self, actor: String, mesh: String) {
        if self
            .actor
            .as_ref()
            .is_some_and(|(id, path)| id == &actor && path == &mesh)
        {
            return;
        }
        self.actor = Some((actor, mesh));
        self.load = true;
        self.failed = false;
        self.playing = false;
        self.last_tick = None;
        self.groups.clear();
        self.view = View::default();
        self.seconds = 0.;
        self.zoom = 1.;
        self.rendered = None;
        self.image = None;
    }

    fn collect(&mut self, ui: &Ui) {
        let Some(worker) = &self.worker else { return };
        let frame = match worker.rx.try_recv() {
            Ok(frame) => frame,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.worker = None;
                self.busy = false;
                self.loading = false;
                self.failed = true;
                return;
            }
        };
        self.busy = false;
        self.loading = false;
        // A newer object was dropped while this frame was being produced.
        if self.load {
            return;
        }
        let initial = frame.groups.is_some();
        if let Some(groups) = frame.groups {
            self.groups = groups;
            self.view.group = self
                .groups
                .iter()
                .position(|group| group.name.eq_ignore_ascii_case("Idle"))
                .unwrap_or(0);
        }
        self.rendered = if initial && !self.groups.is_empty() {
            None
        } else {
            Some(frame.view)
        };
        if let Some(pixels) = frame.pixels {
            let image =
                egui::ColorImage::from_rgba_unmultiplied([nifview::PREVIEW_SIZE; 2], &pixels);
            if let Some(texture) = &mut self.image {
                texture.set(image, TextureOptions::LINEAR);
            } else {
                self.image = Some(ui.ctx().load_texture(
                    "creature-preview",
                    image,
                    TextureOptions::LINEAR,
                ));
            }
        } else {
            self.failed = true;
            self.playing = false;
        }
    }

    fn dispatch(&mut self, ui: &Ui) {
        if self.busy || self.failed {
            return;
        }
        let Some((_, path)) = &self.actor else { return };
        if self.worker.is_none() {
            self.worker = Worker::start(ui.ctx().clone(), super::ui::exe_dir(), self.paths.clone());
        }
        let Some(worker) = &self.worker else {
            self.failed = true;
            return;
        };
        if !self.load && self.rendered == Some(self.view) {
            return;
        }
        let request = if self.load {
            Request::Load(path.clone(), self.view)
        } else {
            Request::Render(self.view)
        };
        if worker
            .tx
            .try_send((ui.ctx().viewport_id(), request))
            .is_err()
        {
            self.failed = true;
            return;
        }
        self.busy = true;
        self.loading = std::mem::take(&mut self.load);
    }

    fn duration(&self) -> f32 {
        self.groups
            .get(self.view.group)
            .map_or(0., |group| group.stop - group.start)
    }

    fn controls(&mut self, ui: &mut Ui) {
        if let Some((id, model)) = &self.actor {
            ui.label(id).on_hover_text(model);
        }
        let mut group = self.view.group;
        let enabled = !self.groups.is_empty() && !self.failed;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    enabled,
                    egui::Button::new(if self.playing {
                        tl("Pause")
                    } else {
                        tl("Play")
                    }),
                )
                .clicked()
            {
                if !self.playing && self.seconds >= self.duration() {
                    self.seconds = 0.;
                }
                self.last_tick = None;
                self.playing = !self.playing;
            }
            if ui
                .add_enabled(enabled, egui::Button::new(tl("Rewind")))
                .clicked()
            {
                self.seconds = 0.;
            }
            ui.add_enabled_ui(enabled, |ui| {
                ui.checkbox(&mut self.repeat, tl("Loop"));
            });
            if ui.button(tl("Reset view")).clicked() {
                self.view.yaw = 180.;
                self.view.pitch = 12.;
                self.zoom = 1.;
            }
            if let Some(current) = self.groups.get(group) {
                egui::ComboBox::from_id_salt("animation_group")
                    .selected_text(tl_name(&current.name))
                    .show_ui(ui, |ui| {
                        for (i, group_info) in self.groups.iter().enumerate() {
                            ui.selectable_value(&mut group, i, tl_name(&group_info.name));
                        }
                    });
            }
        });
        if group != self.view.group {
            self.view.group = group;
            self.seconds = 0.;
            self.last_tick = None;
            self.playing = true;
        }
        let duration = self.duration();
        if duration > 0. {
            let moved = ui
                .add(egui::Slider::new(&mut self.seconds, 0.0..=duration).suffix(" s"))
                .changed();
            if moved {
                self.playing = false;
                self.last_tick = None;
            }
        } else if self.image.is_some() && !self.loading {
            ui.weak(tl("No animation groups found"));
        }
        let now = ui.input(|i| i.time);
        if self.playing && duration > 0. {
            if let Some(last) = self.last_tick.replace(now) {
                let next = self.seconds + (now - last).max(0.) as f32;
                self.seconds = if self.repeat {
                    next.rem_euclid(duration)
                } else {
                    next.min(duration)
                };
                if !self.repeat && self.seconds >= duration {
                    self.playing = false;
                }
            }
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f32(1. / FPS));
        }
        self.view.time = if self.playing {
            (self.seconds * FPS).floor() / FPS
        } else {
            self.seconds
        };
    }

    pub fn draw(&mut self, ui: &mut Ui, paths: &super::assets::DataPaths, epoch: u64) {
        if &self.paths != paths || self.resource_epoch != epoch {
            let actor = self.actor.take();
            *self = Self::default();
            self.paths = paths.clone();
            self.resource_epoch = epoch;
            if let Some((id, mesh)) = actor { self.select(id, mesh); }
        }
        ui.spacing_mut().item_spacing = egui::vec2(8., 6.);
        self.collect(ui);
        self.controls(ui);
        let (rect, response) = ui.allocate_exact_size(
            ui.available_size().max(Vec2::splat(1.)),
            Sense::click_and_drag(),
        );
        super::dialogs::reg_drop(ui, rect, "", CREATURE_DROP);
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        let pointer = if response.dragged() {
            ui.input(|i| i.pointer.delta())
        } else {
            Vec2::ZERO
        };
        let keys = if response.has_focus() || response.hovered() {
            ui.input(|i| {
                Vec2::new(
                    i.key_pressed(Key::ArrowRight) as i8 as f32
                        - i.key_pressed(Key::ArrowLeft) as i8 as f32,
                    i.key_pressed(Key::ArrowDown) as i8 as f32
                        - i.key_pressed(Key::ArrowUp) as i8 as f32,
                )
            })
        } else {
            Vec2::ZERO
        };
        self.view.yaw = (self.view.yaw + pointer.x * 0.65 + keys.x * 8.).rem_euclid(360.);
        self.view.pitch = (self.view.pitch + pointer.y * 0.65 + keys.y * 8.).clamp(-89., 89.);
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            self.zoom = (self.zoom * (scroll * 0.003).exp()).clamp(0.4, 3.);
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0., egui::Color32::from_rgb(73, 75, 82));
        if let Some(image) = &self.image {
            let size = rect.size().min_elem() * self.zoom;
            painter.image(
                image.id(),
                Rect::from_center_size(rect.center(), Vec2::splat(size)),
                Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1., 1.)),
                egui::Color32::WHITE,
            );
            response.on_hover_text(tl("Drag or use the arrow keys to rotate. Scroll to zoom."));
        } else {
            let hint = if self.failed {
                tl("Could not preview the creature model")
            } else if self.actor.is_some() {
                tl("Loading model…")
            } else {
                tl("Drag a creature here from Object Window")
            };
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                hint,
                egui::FontId::proportional(14.),
                egui::Color32::WHITE,
            );
        }
        self.dispatch(ui);
    }
}

fn tl_name(name: &str) -> &str {
    if name == "Animation" {
        tl("Animation")
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires MFR creature assets"]
    fn dusky_alit_animation_groups_and_orbit() {
        let game = PathBuf::from(std::env::var_os("MFRCS_AUDIT_GAME").unwrap());
        let worker = Worker::start(egui::Context::default(), game, Default::default()).unwrap();
        let draw = |request| {
            worker.tx.send((egui::ViewportId::ROOT, request)).unwrap();
            worker.rx.recv_timeout(Duration::from_secs(15)).unwrap()
        };

        let view = View::default();
        let initial = draw(Request::Load(r"r\duskyalit.nif".into(), view));
        assert!(initial.pixels.is_some());
        let groups = initial.groups.unwrap();
        let idle = groups
            .iter()
            .position(|group| group.name.eq_ignore_ascii_case("Idle"))
            .unwrap();
        let hit = groups
            .iter()
            .position(|group| group.name.eq_ignore_ascii_case("Hit1"))
            .unwrap();
        let hit_midpoint = (groups[hit].stop - groups[hit].start) * 0.5;
        let idle_frame = draw(Request::Render(View {
            group: idle,
            ..view
        }))
        .pixels
        .unwrap();
        let hit_frame = draw(Request::Render(View {
            group: hit,
            time: hit_midpoint,
            ..view
        }))
        .pixels
        .unwrap();
        let turned_frame = draw(Request::Render(View {
            group: hit,
            time: hit_midpoint,
            yaw: 235.,
            pitch: 25.,
            ..view
        }))
        .pixels
        .unwrap();
        assert_eq!(idle_frame.len(), nifview::PREVIEW_SIZE.pow(2) * 4);
        let hit_start = draw(Request::Render(View { group: hit, ..view }))
            .pixels
            .unwrap();
        assert!(
            idle_frame != hit_frame,
            "Idle and Hit1 should produce distinct poses"
        );
        assert!(
            hit_start != hit_frame,
            "Hit1 should deform the model as time advances"
        );
        assert!(
            hit_frame != turned_frame,
            "Orbit should change the rendered frame"
        );
    }
}
