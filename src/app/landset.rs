//! Форма «Landscape Edit Settings» как в TES CS: высота (кисть), текстуры, цвет вершин
use super::dialogs::Lay;
use super::grid::{grid, GCell};
use super::i18n::{is_ru, tl};
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, Color32, Pos2, Rect, TextEdit, Ui, Vec2};
use mfrcs::core::*;

#[derive(Clone)]
pub struct LandSet {
    pub radius: f32, pub falloff: f32, pub flatten: bool, pub soften: bool, pub show_radius: bool,
    /// выбранная текстура: значение для VTEX (индекс LTEX + 1), 0 = «- NONE -»
    pub tex_val: u16, pub tex_id: String, pub show_preview: bool,
    pub c1: [u8; 3], pub c2: [u8; 3], pub edit_colors: bool, pub palette: [[u8; 3]; 16], pub strength: f32, pub blend: usize,
}
impl Default for LandSet {
    fn default() -> Self {
        LandSet { radius: 5.0, falloff: 75.0, flatten: false, soften: false, show_radius: true, tex_val: 0, tex_id: String::new(), show_preview: false,
            c1: [0, 0, 0], c2: [255, 255, 255], edit_colors: false, palette: [[0; 3]; 16], strength: 100.0, blend: 0 }
    }
}

pub const BLENDS: [&str; 7] = ["Mix", "Darken", "Lighten", "Multiply", "Screen", "Add", "Subtract"];

/// числовое поле: пока идёт ввод, строка хранится отдельно, чтобы не терять «1.» и пустое поле
fn numf(ui: &mut Ui, l: &Lay, x: f32, y: f32, wd: f32, h: f32, salt: &str, v: &mut f32, lo: f32, hi: f32, spin: bool) -> bool {
    let id = egui::Id::new(("landset_num", salt));
    let mut s: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| format!("{}", *v as i32));
    let mut ch = false;
    let r = l.at(ui, x, y, wd, h, |ui, rw| w::sunken(ui, TextEdit::singleline(&mut s).desired_width(rw).vertical_align(egui::Align::Center).min_size(Vec2::new(0.0, ui.spacing().interact_size.y))));
    if r.changed() { if let Ok(n) = s.trim().parse::<f32>() { *v = n.clamp(lo, hi); ch = true; } }
    let d = if spin { l.spin(ui, x + wd, y, 24.0, h, salt) } else { 0 };
    if d != 0 { *v = (*v + d as f32).clamp(lo, hi); ch = true; }
    if d != 0 || !r.has_focus() { s = format!("{}", *v as i32); }
    ui.data_mut(|dd| dd.insert_temp(id, s));
    ch
}

fn byte(ui: &mut Ui, l: &Lay, x: f32, y: f32, salt: &str, v: &mut u8) {
    let mut f = *v as f32;
    numf(ui, l, x, y, 45.0, 30.0, salt, &mut f, 0.0, 255.0, true);
    *v = f as u8;
}

/// текстуры ландшафта из всех плагинов: (ID, значение VTEX, файл, из активного плагина)
fn collect_textures(app: &App) -> Vec<(String, u16, String, bool)> {
    let mut out: Vec<(String, u16, String, bool)> = vec![];
    for (fi, f) in app.files.iter().enumerate() {
        for (ri, r) in f.recs.iter().enumerate().skip(1) {
            if &r.tag != b"LTEX" || r.hidden || r.deleted() { continue; }
            let (mut idx, mut name) = (0u32, String::new());
            for (t, d) in super::tools::subs_of(f.raw(ri)) {
                match t { b"INTV" if d.len() >= 4 => idx = u32::from_le_bytes([d[0], d[1], d[2], d[3]]), b"DATA" => name = String::from_utf8_lossy(&d[..d.iter().position(|&b| b == 0).unwrap_or(d.len())]).to_string(), _ => {} }
            }
            let val = (idx + 1) as u16;
            let mine = Some(fi) == app.active;
            // номера у каждого плагина свои, текстура определяется ID: одна строка на ID, побеждает более поздний плагин
            if let Some(e) = out.iter_mut().find(|e| e.0.eq_ignore_ascii_case(&r.id)) { *e = (r.id.clone(), val, name, mine); } else { out.push((r.id.clone(), val, name, mine)); }
        }
    }
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out
}

/// сколько загруженных ячеек ландшафта используют текстуру (по ID LTEX в нижнем регистре)
fn used_counts(app: &App) -> std::collections::HashMap<String, u32> {
    let mut m: std::collections::HashMap<String, u32> = Default::default();
    for (g, &(f, r)) in app.r3.land_src.iter() {
        let edited = app.r3.land_tex.get(g);
        let tiles: Vec<u16> = match edited {
            Some(t) => t.to_vec(),
            None => super::tools::subs_of(app.files[f].raw(r)).into_iter().find(|(t, _)| *t == b"VTEX").map(|(_, d)| (0..d.len() / 2).map(|i| u16::from_le_bytes([d[i * 2], d[i * 2 + 1]])).collect()).unwrap_or_default(),
        };
        let mut seen: Vec<u16> = tiles; seen.sort(); seen.dedup();
        let mut ids: Vec<String> = seen.into_iter().filter_map(|v| {
            let id = if edited.is_some() && app.r3.land_active.is_some() { app.r3.act_id(v).or_else(|| app.r3.ltex_id(f, v)) } else { app.r3.ltex_id(f, v) };
            id.map(|s| s.to_lowercase())
        }).collect();
        ids.sort(); ids.dedup();
        for id in ids { *m.entry(id).or_default() += 1; }
    }
    m
}

#[derive(Clone, Default)]
struct AddTex { open: bool, id: String, file: String, err: String }

impl App {
    pub fn landset_dialog(&mut self, ui: &mut Ui) -> bool {
        let l = Lay::begin(ui, [if self.r3.ls.show_preview { 1210.0 } else { 740.0 }, 830.0], 32.0);
        let ru = is_ru();
        let mut s: LandSet = self.r3.ls.clone();
        // --- Height ---
        l.group(ui, 17.0, 30.0, 698.0, 126.0, tl("Height"));
        l.lab(ui, 52.0, 68.0, if ru { "Радиус правки:" } else { "Edit Radius:" });
        numf(ui, &l, 172.0, 52.0, 120.0, 33.0, "rad", &mut s.radius, 1.0, 99.0, false);
        l.lab(ui, 52.0, 122.0, if ru { "Спад правки %:" } else { "Edit Falloff %:" });
        numf(ui, &l, 172.0, 106.0, 120.0, 33.0, "fall", &mut s.falloff, 0.0, 100.0, false);
        l.at(ui, 318.0, 54.0, 190.0, 30.0, |ui, _| { ui.add_enabled_ui(!s.edit_colors, |ui| { w::cbox(ui, &mut s.flatten, if ru { "Выровнять" } else { "Flatten Vertices" }); }); });
        l.at(ui, 500.0, 54.0, 200.0, 30.0, |ui, _| { ui.add_enabled_ui(!s.edit_colors, |ui| { w::cbox(ui, &mut s.soften, if ru { "Сгладить" } else { "Soften Vertices" }); }); });
        l.at(ui, 403.0, 108.0, 290.0, 30.0, |ui, _| { w::cbox(ui, &mut s.show_radius, if ru { "Показывать радиус" } else { "Show Edit Radius" }); });
        // --- Texture ---
        l.group(ui, 17.0, 176.0, 698.0, 277.0, tl("Texture"));
        let texs = collect_textures(self);
        let used = used_counts(self);
        let rc = l.r(33.0, 196.0, 667.0, 209.0);
        let rh = l.r(0.0, 0.0, 1.0, 1.0).height();
        let heads: Vec<String> = vec!["ID".into(), if ru { "Исп.".into() } else { "Used".to_string() }, if ru { "Файл".into() } else { "FileName".to_string() }];
        let cur = s.tex_val;
        let n = texs.len() + 1;
        let out = ui.scope_builder(egui::UiBuilder::new().max_rect(rc), |ui| {
            ui.data_mut(|d| d.insert_temp(egui::Id::new("landset_tex").with("hlines"), true));
            grid(ui, egui::Id::new("landset_tex"), Vec2::new(rc.width(), rc.height()), &heads, &[300.0, 70.0, 280.0], n, 24.0 * rh, 26.0 * rh, None,
                &|i| if i == 0 { cur == 0 } else { cur != 0 && texs[i - 1].0.eq_ignore_ascii_case(&s.tex_id) },
                &mut |i, c| {
                    if i == 0 { return GCell::new(match c { 0 => "- NONE -", 1 => "NA", _ => "- NONE -" }); }
                    let t = &texs[i - 1];
                    GCell::new(match c { 0 => format!("{}{}", t.0, if t.3 { " *" } else { "" }), 1 => used.get(&t.0.to_lowercase()).copied().unwrap_or(0).to_string(), _ => t.2.clone() })
                },
                &mut |_ui, _i| {})
        }).inner;
        l.bevel(ui, rc, false);
        if let Some(i) = out.click { if i == 0 { s.tex_val = 0; s.tex_id.clear(); } else { s.tex_val = texs[i - 1].1; s.tex_id = texs[i - 1].0.clone(); } }
        let mut add_st: AddTex = ui.data(|d| d.get_temp(egui::Id::new("landset_add"))).unwrap_or_default();
        if l.btn(ui, 61.0, 410.0, 139.0, 38.0, tl("Add Texture"), !self.files.is_empty()) { add_st = AddTex { open: true, ..Default::default() }; }
        l.labc(ui, 385.0, 430.0, if s.tex_val == 0 { "NONE" } else { &s.tex_id });
        if l.btn(ui, 558.0, 410.0, 137.0, 38.0, tl("Show Preview"), true) { s.show_preview = !s.show_preview; }
        // выбранная текстура справа
        // правая часть рисуется только при открытом превью (иначе ее край торчал из окна)
        let prc = l.r(735.0, 128.0, 452.0, 450.0);
        if self.r3.ls.show_preview {
            l.lab(ui, 735.0, 110.0, if ru { "Выбранная текстура:" } else { "Selected Texture:" });
            ui.painter().rect_filled(prc, 0.0, ui.visuals().extreme_bg_color);
            l.bevel(ui, prc, false);
        }
        if self.r3.ls.show_preview && s.tex_val != 0 {
            if let Some(t) = texs.iter().find(|t| t.0.eq_ignore_ascii_case(&s.tex_id)) {
                let ctx = ui.ctx().clone();
                if let Some(h) = self.assets.texture(&ctx, "Textures", &t.2) {
                    ui.painter().image(h.id(), prc.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
            }
        }
        // --- Vertex Color ---
        l.group(ui, 17.0, 464.0, 698.0, 342.0, tl("Vertex Color"));
        for (k, nm) in ["c1", "c2"].iter().enumerate() {
            let dx = k as f32 * 279.0;
            let c = if k == 0 { &mut s.c1 } else { &mut s.c2 };
            for (j, ch) in ["R", "G", "B"].iter().enumerate() {
                let y = 500.0 + j as f32 * 41.0;
                l.lab(ui, 40.0 + dx, y + 15.0, ch);
                byte(ui, &l, 63.0 + dx, y, &format!("{nm}{j}"), &mut c[j]);
            }
            let sw = l.r(166.0 + dx, 500.0, 98.0, 68.0);
            ui.painter().rect_filled(sw, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
            l.bevel(ui, sw, false);
            if l.btn(ui, 147.0 + dx, 583.0, 138.0, 38.0, if ru { "Выбрать цвет" } else { "Select Color" }, true) {
                ui.memory_mut(|m| m.toggle_popup(egui::Id::new(("landset_pick", k))));
            }
            let anchor = l.r(147.0 + dx, 583.0, 138.0, 38.0);
            let col = c;
            egui::popup::popup_below_widget(ui, egui::Id::new(("landset_pick", k)), &ui.interact(anchor, egui::Id::new(("landset_pa", k)), egui::Sense::hover()), egui::popup::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                let mut cc = Color32::from_rgb(col[0], col[1], col[2]);
                if egui::color_picker::color_picker_color32(ui, &mut cc, egui::color_picker::Alpha::Opaque) { *col = [cc.r(), cc.g(), cc.b()]; }
            });
        }
        l.at(ui, 588.0, 500.0, 120.0, 32.0, |ui, _| { w::cbox(ui, &mut s.edit_colors, if ru { "Правка цвета" } else { "Edit Colors" }); });
        // 16 ячеек палитры: щелчок берёт цвет в первый набор, Ctrl+щелчок записывает в ячейку первый цвет
        let ctrl = ui.input(|i| i.modifiers.command);
        for i in 0..16 {
            let (cx, cy) = (i % 8, i / 8);
            let xs = [98.0, 171.0, 245.0, 319.0, 391.0, 466.0, 539.0, 613.0];
            let rc = l.r(xs[cx] - 17.0, 643.0 + cy as f32 * 36.0, 34.0, 25.0);
            let col = s.palette[i];
            ui.painter().rect_filled(rc, 0.0, Color32::from_rgb(col[0], col[1], col[2]));
            l.bevel(ui, rc, false);
            let resp = ui.interact(rc, egui::Id::new(("landset_pal", i)), egui::Sense::click());
            // ЛКМ берёт цвет ячейки в первый набор, ПКМ во второй; с Ctrl цвет набора записывается в ячейку; двойной щелчок открывает выбор цвета ячейки
            if resp.double_clicked() { ui.memory_mut(|m| m.open_popup(egui::Id::new(("landset_palpick", i)))); }
            else if resp.clicked() { if ctrl { s.palette[i] = s.c1; } else { s.c1 = s.palette[i]; } }
            else if resp.secondary_clicked() { if ctrl { s.palette[i] = s.c2; } else { s.c2 = s.palette[i]; } }
            let pal = &mut s.palette[i];
            egui::popup::popup_below_widget(ui, egui::Id::new(("landset_palpick", i)), &resp, egui::popup::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                let mut cc = Color32::from_rgb(pal[0], pal[1], pal[2]);
                if egui::color_picker::color_picker_color32(ui, &mut cc, egui::color_picker::Alpha::Opaque) { *pal = [cc.r(), cc.g(), cc.b()]; }
            });
            resp.on_hover_text(if ru { "ЛКМ: взять цвет в первый набор, ПКМ: во второй. Ctrl + ЛКМ или ПКМ: записать в ячейку цвет первого или второго набора. Двойной щелчок: выбрать цвет ячейки" } else { "LMB: take the color into the first set, RMB: into the second. Ctrl + LMB or RMB: store the first or second color in the cell. Double-click: choose the cell color" });
        }
        l.lab(ui, 45.0, 734.0, if ru { "Сила, %:" } else { "Strength %:" });
        numf(ui, &l, 155.0, 718.0, 80.0, 32.0, "str", &mut s.strength, 0.0, 100.0, true);
        l.lab(ui, 286.0, 734.0, if ru { "Режим:" } else { "Blend Mode:" });
        let mut bm = s.blend;
        l.at(ui, 415.0, 718.0, 185.0, 32.0, |ui, wd| { w::combo_ui(ui, "landset_blend", wd, BLENDS[bm.min(6)], |ui| { for (i, m) in BLENDS.iter().enumerate() { if ui.selectable_label(bm == i, *m).clicked() { bm = i; } } }); });
        s.blend = bm;
        let off = l.btn(ui, 222.0, 768.0, 288.0, 36.0, if ru { "Выключить правку ландшафта" } else { "Turn Off Landscape Editing" }, true);
        // --- Land Texture (Add Texture) ---
        if add_st.open {
            let mut done = false;
            egui::Window::new(if ru { "Текстура ландшафта" } else { "Land Texture" }).id(egui::Id::new("landset_addwin")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                ui.set_min_width(300.0);
                ui.horizontal(|ui| { ui.label("ID"); w::edit(ui, &mut add_st.id, 240.0); });
                ui.add_space(4.0);
                if w::button_sz(ui, Some([300.0, 32.0]), true, if add_st.file.is_empty() { tl("Select Texture File") } else { &add_st.file }).clicked() {
                    let dir = super::ui::exe_dir().join("Data Files").join("Textures");
                    let mut dlg = rfd::FileDialog::new().add_filter("Texture", &["tga", "dds", "bmp"]);
                    if dir.is_dir() { dlg = dlg.set_directory(dir); }
                    if let Some(p) = dlg.pick_file() { add_st.file = p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(); }
                }
                if !add_st.err.is_empty() { ui.colored_label(w::RED, &add_st.err); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if w::mbtn(ui, "OK").clicked() {
                        if add_st.id.trim().is_empty() || add_st.file.is_empty() { add_st.err = (if ru { "Укажи ID и файл текстуры" } else { "Enter an ID and choose a texture file" }).to_string(); }
                        else if self.win.contains_key(&("LTEX".to_string(), add_st.id.trim().to_lowercase())) { add_st.err = (if ru { "Такой ID уже есть" } else { "This ID already exists" }).to_string(); }
                        else if let Some(mut v) = template(b"LTEX") {
                            // номер свободен в активном плагине (с учётом ещё не записанных копий LTEX); значение = индекс + 1
                            let next = self.r3.land_next_index(&self.files).unwrap_or_else(|| self.active.map(|a| self.files[a].recs.iter().enumerate().skip(1).filter(|(_, r)| &r.tag == b"LTEX" && !r.deleted()).filter_map(|(ri, _)| super::tools::subs_of(self.files[a].raw(ri)).into_iter().find(|(t, _)| *t == b"INTV").map(|(_, d)| d)).filter(|d| d.len() >= 4).map(|d| u32::from_le_bytes([d[0], d[1], d[2], d[3]]) + 1).max().unwrap_or(0)).unwrap_or(0));
                            v["id"] = add_st.id.trim().to_string().into();
                            v["index"] = serde_json::json!(next);
                            v["file_name"] = add_st.file.clone().into();
                            match self.insert_value(*b"LTEX", v) { Ok(_) => done = true, Err(e) => add_st.err = e }
                        }
                    }
                    if w::mbtn(ui, tl("Cancel")).clicked() { done = true; }
                });
            });
            if done { add_st.open = false; }
        }
        ui.data_mut(|d| d.insert_temp(egui::Id::new("landset_add"), add_st));
        self.r3.ls = s;
        if off { self.land_toggle(); }
        off
    }
}
