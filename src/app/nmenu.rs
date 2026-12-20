//! Главное меню. Одно описание пунктов (App::menu_items), три способа обхода:
//! Egui - обычное меню egui внутри главного окна (окна внутри главного);
//! Bar - строка меню (только кнопки верхнего уровня);
//! Pop - один уровень выпадающего меню, нарисованный в своем маленьком окне поверх всех окон
//! (при отдельных окнах, чтобы их окна не перекрывали меню). Выглядит так же, как меню egui.
use eframe::egui::{self, Align, Align2, Color32, Layout, Rect, Sense, Stroke, TextStyle, TextWrapMode, Vec2, WidgetText};

#[derive(Default)]
pub struct Out {
    /// нажата кнопка верхнего уровня (индекс, прямоугольник)
    pub top_click: Option<(usize, Rect)>,
    /// мышь над кнопкой верхнего уровня
    pub top_hover: Option<(usize, Rect)>,
    /// мышь над подменю этого уровня (индекс, прямоугольник)
    pub sub_hover: Option<(usize, Rect)>,
    /// мышь над обычным пунктом этого уровня
    pub item_hover: bool,
    /// пункт выбран - меню закрывается
    pub close: bool,
}

enum Mode<'a> {
    Egui(&'a mut egui::Ui),
    Bar { ui: &'a mut egui::Ui, open: Option<usize>, n: usize },
    Pop { ui: &'a mut egui::Ui, path: Vec<usize>, level: usize, depth: usize, cnt: [usize; 8] },
}

pub struct M<'a> { mode: Mode<'a>, check_column: bool, pub opened: bool, pub out: Out }

pub fn menu_style(style: &mut egui::Style) {
    style.spacing.button_padding = egui::vec2(2.0, 0.0);
    style.visuals.widgets.active.bg_stroke = Stroke::NONE;
    style.visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    style.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    style.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
}

impl<'a> M<'a> {
    pub fn egui(ui: &'a mut egui::Ui) -> Self { M { mode: Mode::Egui(ui), check_column: false, opened: false, out: Out::default() } }
    pub fn bar(ui: &'a mut egui::Ui, open: Option<usize>) -> Self { M { mode: Mode::Bar { ui, open, n: 0 }, check_column: false, opened: false, out: Out::default() } }
    /// path: открытая цепочка (path[0] - меню верхнего уровня), level: какой уровень рисуем (0..path.len())
    pub fn pop(ui: &'a mut egui::Ui, path: &[usize], level: usize) -> Self {
        M { mode: Mode::Pop { ui, path: path.to_vec(), level, depth: 0, cnt: [0; 8] }, check_column: false, opened: false, out: Out::default() }
    }

    pub fn align_with_checks(&mut self) { self.check_column = true; }

    /// обычный пункт; true - пункт выбран
    pub fn item(&mut self, label: &str, en: bool) -> bool {
        match &mut self.mode {
            Mode::Egui(ui) => { let c = ui.add_enabled(en, egui::Button::new(item_text(ui, label, self.check_column)).wrap_mode(TextWrapMode::Extend)).clicked(); if c { ui.close_menu(); } c }
            Mode::Bar { .. } => false,
            Mode::Pop { ui, level, depth, .. } => {
                if *depth != *level + 1 { return false; }
                let r = ui.add_enabled(en, egui::Button::new(item_text(ui, label, self.check_column)).wrap_mode(TextWrapMode::Extend));
                if r.hovered() { self.out.item_hover = true; }
                let c = r.clicked();
                if c { self.out.close = true; }
                c
            }
        }
    }
    /// пункт с галочкой; true - значение переключено
    pub fn check(&mut self, label: &str, en: bool, v: &mut bool) -> bool {
        match &mut self.mode {
            Mode::Egui(ui) => ui.add_enabled(en, egui::Checkbox::new(v, no_dots(label))).changed(),
            Mode::Bar { .. } => false,
            Mode::Pop { ui, level, depth, .. } => {
                if *depth != *level + 1 { return false; }
                let r = ui.add_enabled(en, egui::Checkbox::new(v, no_dots(label)));
                if r.hovered() { self.out.item_hover = true; }
                r.changed()
            }
        }
    }
    pub fn sep(&mut self) {
        match &mut self.mode {
            Mode::Egui(ui) => { ui.separator(); }
            Mode::Pop { ui, level, depth, .. } if *depth == *level + 1 => { ui.separator(); }
            _ => {}
        }
    }
    /// подменю (и меню верхнего уровня)
    pub fn sub(&mut self, label: &str, en: bool, f: impl FnOnce(&mut M)) {
        let mut opened = false;
        match &mut self.mode {
            Mode::Egui(ui) => {
                let label = item_text(ui, label, self.check_column);
                ui.add_enabled_ui(en, |ui| ui.menu_button(label, |ui| { opened = true; let mut m = M::egui(ui); f(&mut m); }));
            }
            Mode::Bar { ui, open, n } => {
                let i = *n; *n += 1;
                let mut b = egui::Button::new(label);
                if *open == Some(i) { b = b.fill(ui.visuals().widgets.open.weak_bg_fill).stroke(ui.visuals().widgets.open.bg_stroke); }
                let r = ui.add_enabled(en, b);
                if r.clicked() { self.out.top_click = Some((i, r.rect)); }
                if r.hovered() { self.out.top_hover = Some((i, r.rect)); }
            }
            Mode::Pop { ui, path, level, depth, cnt } => {
                let d = *depth;
                let i = cnt[d]; cnt[d] += 1;
                if d <= *level {
                    // идем вглубь по открытой цепочке
                    if path.get(d) == Some(&i) {
                        *depth += 1;
                        if *depth < 8 { cnt[*depth] = 0; }
                        let parent_column = std::mem::take(&mut self.check_column);
                        f(self);
                        self.check_column = parent_column;
                        if let Mode::Pop { depth, .. } = &mut self.mode { *depth -= 1; }
                    }
                } else if d == *level + 1 {
                    let is_open = path.get(d) == Some(&i);
                    let text = item_text(ui, label, self.check_column);
                    let r = ui.add_enabled_ui(en, |ui| sub_button(ui, text, is_open)).inner;
                    if en && r.hovered() { self.out.sub_hover = Some((i, r.rect)); }
                }
            }
        }
        if opened { self.opened = true; }
    }
}

/// пункты меню без троеточия в конце названия (просьба Эла, 3.5.0): «Найти…   Ctrl+F» → «Найти   Ctrl+F»
pub fn no_dots(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut rest = label;
    while let Some(p) = rest.find(|c| c == '…' || c == '.') {
        let (head, tail) = rest.split_at(p);
        out.push_str(head);
        let dots = if tail.starts_with('…') { '…'.len_utf8() } else if tail.starts_with("...") { 3 } else { 1 };
        let after = &tail[dots..];
        let is_dots = dots > 1 && after.chars().next().is_none_or(char::is_whitespace);
        if !is_dots { out.push_str(&tail[..dots]); }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn item_text(ui: &egui::Ui, label: &str, check_column: bool) -> WidgetText {
    let label = &no_dots(label);
    if !check_column { return label.into(); }
    let spacing = ui.spacing();
    let indent = (spacing.icon_width + spacing.icon_spacing - spacing.button_padding.x).max(0.0);
    let mut job = egui::text::LayoutJob::default();
    job.append(label, indent, egui::TextFormat {
        font_id: TextStyle::Button.resolve(ui.style()),
        color: Color32::PLACEHOLDER,
        ..Default::default()
    });
    job.into()
}

/// кнопка подменю как в egui: текст слева, стрелка справа, подсвечена пока подменю открыто
fn sub_button(ui: &mut egui::Ui, label: WidgetText, is_open: bool) -> egui::Response {
    let gap = ui.spacing().item_spacing.x;
    let pad = ui.spacing().button_padding;
    let avail = ui.available_width() - 2.0 * pad.x;
    let text = label.into_galley(ui, Some(TextWrapMode::Wrap), avail, TextStyle::Button);
    let icon = WidgetText::from("⏵").into_galley(ui, Some(TextWrapMode::Wrap), avail - text.size().x, TextStyle::Button);
    let mut size = Vec2::new(text.size().x + gap + icon.size().x, text.size().y.max(icon.size().y)) + 2.0 * pad;
    size.y = size.y.max(ui.spacing().interact_size.y);
    let (rect, resp) = ui.allocate_at_least(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let v = if is_open && !resp.hovered() { &ui.visuals().widgets.open } else { ui.style().interact(&resp) };
        let tp = Align2::LEFT_CENTER.align_size_within_rect(text.size(), rect.shrink2(pad)).min;
        let ip = Align2::RIGHT_CENTER.align_size_within_rect(icon.size(), rect.shrink2(pad)).min;
        if ui.visuals().button_frame { ui.painter().rect_filled(rect.expand(v.expansion), v.corner_radius, v.weak_bg_fill); }
        let c = v.text_color();
        ui.painter().galley(tp, text, c);
        ui.painter().galley(ip, icon, c);
    }
    resp
}

/// содержимое окна одного уровня меню: как menu_popup в egui (рамка меню, ширина, раскладка)
pub fn pop_frame(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    menu_style(ui.style_mut());
    egui::Frame::menu(ui.style()).show(ui, |ui| {
        ui.with_layout(Layout::top_down_justified(Align::LEFT), add);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_menu_labels_keep_only_intended_line_breaks() {
        let ctx = egui::Context::default();
        for separate in [false, true] {
            let frame = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let rect = Rect::from_min_size(ui.cursor().min, egui::vec2(80., 180.));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        pop_frame(ui, |ui| {
                            let draw = |m: &mut M| {
                                m.item("Правка ландшафта   H", true);
                                m.item("Руководство\nпользователя…", true);
                            };
                            if separate { M::pop(ui, &[0], 0).sub("World", true, draw); }
                            else { draw(&mut M::egui(ui)); }
                        });
                    });
                });
            });
            for (prefix, rows) in [("Правка", 1), ("Руководство", 2)] {
                assert!(frame.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                    if t.galley.text().starts_with(prefix) && t.galley.rows.len() == rows)), "{prefix}");
            }
        }
    }

    #[test]
    fn menu_rows_use_the_expected_text_column() {
        for zoom in [1.0, 1.25] {
            for (separate, check_column) in [(false, false), (true, false), (false, true), (true, true)] {
                let ctx = egui::Context::default();
                ctx.options_mut(|options| options.zoom_factor = zoom);
                let mut checked = true;
                let output = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        pop_frame(ui, |ui| {
                            let mut draw = |m: &mut M| {
                                if check_column {
                                    m.align_with_checks();
                                    m.check("Reference", true, &mut checked);
                                    m.item("Command", true);
                                    m.item("Disabled command", false);
                                } else {
                                    m.item("Reference", true);
                                    m.item("Edit Cell Path Grid", false);
                                    m.item("Landscape Editing   H", true);
                                }
                                if separate { m.sub("Submenu", true, |_| {}); }
                            };
                            if separate {
                                M::pop(ui, &[0], 0).sub("World", true, draw);
                            } else {
                                draw(&mut M::egui(ui));
                            }
                        });
                    });
                });
                let text_x = |label: &str| {
                    fn find(shape: &egui::Shape, label: &str) -> Option<f32> {
                        match shape {
                            egui::Shape::Text(t) if t.galley.text() == label => {
                                Some(t.pos.x + t.galley.rows.first()?.glyphs.first()?.pos.x)
                            }
                            egui::Shape::Vec(children) => children.iter().find_map(|s| find(s, label)),
                            _ => None,
                        }
                    }
                    output.shapes.iter().find_map(|s| find(&s.shape, label))
                        .unwrap_or_else(|| panic!("missing menu label {label}"))
                };
                let expected = text_x("Reference");
                let labels = if check_column { ["Command", "Disabled command"] }
                    else { ["Edit Cell Path Grid", "Landscape Editing   H"] };
                for label in labels {
                    assert!((text_x(label) - expected).abs() <= 0.8, "{label}");
                }
                if separate { assert!((text_x("Submenu") - expected).abs() <= 0.8); }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn menu_labels_drop_trailing_dots_only() {
    assert_eq!(no_dots("Find…          Ctrl+F"), "Find          Ctrl+F");
    assert_eq!(no_dots("Удалённые объекты мастеров…"), "Удалённые объекты мастеров");
    assert_eq!(no_dots("ESP / ESM ↔ JSON..."), "ESP / ESM ↔ JSON");
    assert_eq!(no_dots("v1.2 file.esp"), "v1.2 file.esp");
    assert_eq!(no_dots("Data Files"), "Data Files");
}
