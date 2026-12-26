//! таблица с фиксированной шапкой, изменяемой шириной колонок и одним скроллом (вертикальный + горизонтальный) по краям области
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, TextStyle, Ui, Vec2};

pub struct GCell { pub text: String, pub color: Option<Color32>, pub strike: bool, pub icon: Option<egui::TextureId>, pub bg: Option<Color32>,
    /// сколько последних байт текста видно всегда: в узком столбце сокращается то, что перед ними
    pub tail: usize }
impl GCell { pub fn new(t: impl Into<String>) -> GCell { GCell { text: t.into(), color: None, strike: false, icon: None, bg: None, tail: 0 } } }

#[derive(Default)]
pub struct GridOut { pub drag: Option<usize>, pub click: Option<usize>, pub dbl: Option<usize>, pub sort: Option<usize>, pub hover: Option<usize>, pub key: bool }

/// текст ячейки по ширине столбца: лишнее заменяется многоточием, последние `tail` байт остаются
fn fit_tail(ui: &Ui, text: &str, tail: usize, font: &FontId, w: f32) -> String {
    if tail == 0 || tail >= text.len() { return fit(ui, text, font, w); }
    let width = |s: &str| ui.fonts(|f| f.layout_no_wrap(s.to_string(), font.clone(), Color32::BLACK).size().x);
    let (head, end) = text.split_at(text.len() - tail);
    if width(text) <= w { return text.to_string(); }
    let left = w - width(end);
    if left < 24.0 { return fit(ui, text, font, w); }
    fit(ui, head, font, left) + end
}

fn fit(ui: &Ui, text: &str, font: &FontId, w: f32) -> String {
    if text.is_empty() || w <= 6.0 { return String::new(); }
    let full = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font.clone(), Color32::BLACK).size().x);
    if full <= w { return text.to_string(); }
    let n = text.chars().count().max(1);
    let k = (((w - 10.0) / (full / n as f32)).floor() as usize).min(n).max(1);
    let mut s: String = text.chars().take(k.saturating_sub(1)).collect();
    s.push('…');
    s
}

/// контекстное меню таблицы видно в этом кадре: предпросмотр при наведении на это время прячется, чтобы не закрывать меню
pub fn mark_menu_open(ctx: &egui::Context) { let n = ctx.cumulative_pass_nr(); ctx.data_mut(|d| d.insert_temp(egui::Id::new("grid_menu_open"), n)); }
/// меню было на экране в этом или прошлом кадре
pub fn menu_open(ctx: &egui::Context) -> bool { let n = ctx.cumulative_pass_nr(); ctx.data(|d| d.get_temp::<u64>(egui::Id::new("grid_menu_open"))).is_some_and(|m| m + 1 >= n) }

fn row_at_pos(body: Rect, row_h: f32, n: usize) -> impl Fn(Pos2) -> Option<usize> { move |p: Pos2| { let r = ((p.y - body.min.y) / row_h).floor(); if r >= 0.0 && (r as usize) < n { Some(r as usize) } else { None } } }

pub fn active_id() -> egui::Id { egui::Id::new("grid_active") }

pub fn activate_list(ui: &Ui, id: egui::Id) {
    ui.data_mut(|d| { d.insert_temp(active_id(), id.value()); d.remove_temp::<(f64, String)>(id.with("prefix")); });
}

pub fn list_active(ui: &Ui, id: egui::Id, rect: Rect) -> bool {
    let mut active = ui.data(|d| d.get_temp::<u64>(active_id())) == Some(id.value());
    if active && ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|pos| !rect.contains(pos))) {
        ui.data_mut(|d| d.remove_temp::<u64>(active_id()));
        active = false;
    }
    active && !ui.ctx().wants_keyboard_input() && !ui.memory(|m| m.any_popup_open())
}

pub fn typed_letter(ui: &Ui) -> Option<char> {
    ui.input(|i| {
        if i.modifiers.command || i.modifiers.ctrl || i.modifiers.alt { return None; }
        i.events.iter().rev().find_map(|event| match event {
            egui::Event::Text(s) => {
                let mut chars = s.chars();
                chars.next().filter(|c| chars.next().is_none() && c.is_alphabetic())
            }
            _ => None,
        })
    })
}

pub fn letter_target(n: usize, selected: Option<usize>, letter: char, mut label: impl FnMut(usize) -> String) -> Option<usize> {
    let letter = letter.to_lowercase().next()?;
    let matches = |i, label: &mut dyn FnMut(usize) -> String| {
        label(i).trim_start_matches(|c: char| !c.is_alphanumeric())
            .chars().next().and_then(|c| c.to_lowercase().next()) == Some(letter)
    };
    let start = selected.filter(|&i| i < n && matches(i, &mut label)).map_or(0, |i| i + 1);
    (start..n).chain(0..start).find(|&i| matches(i, &mut label))
}

pub(super) fn prefix_target(ui: &Ui, id: egui::Id, n: usize, label: impl FnMut(usize) -> String) -> Option<usize> {
    prefix_target_from(ui, id, n, || None, label)
}

pub(super) fn prefix_target_from(ui: &Ui, id: egui::Id, n: usize, selected: impl FnOnce() -> Option<usize>, mut label: impl FnMut(usize) -> String) -> Option<usize> {
    let (now, input, back) = ui.input(|i| {
        let text = if i.modifiers.alt || i.modifiers.ctrl || i.modifiers.command { String::new() } else {
            i.events.iter().filter_map(|e| match e {
                egui::Event::Text(s) => Some(s.as_str()), _ => None,
            }).collect::<String>()
        };
        (i.time, text, i.key_pressed(egui::Key::Backspace))
    });
    if input.is_empty() && !back { return None; }
    let id = id.with("prefix");
    let mut prefix = ui.data(|d| d.get_temp::<(f64, String)>(id))
        .filter(|(last, _)| now - last <= 1.2).map(|(_, text)| text).unwrap_or_default();
    if back { prefix.pop(); }
    let typed: String = input.chars().filter(|c| !c.is_control()).flat_map(char::to_lowercase).collect();
    prefix.push_str(&typed);
    let mut find = |text: &str| -> Option<usize> {
        if text.is_empty() { return None; }
        (0..n).find(|&i| label(i).to_lowercase().starts_with(text))
    };
    let mut found = find(&prefix);
    if found.is_none() && !typed.is_empty() && prefix != typed {
        let fallback = match typed.chars().next().filter(|_| typed.chars().count() == 1) {
            Some(letter) => letter_target(n, selected(), letter, &mut label),
            _ => find(&typed),
        };
        if fallback.is_some() {
            prefix = typed;
            found = fallback;
        }
    }
    ui.data_mut(|d| d.insert_temp(id, (now, prefix)));
    found
}

/// `menu` вызывается для контекстного меню строки; `size` — область таблицы целиком (со скроллами)
#[allow(clippy::too_many_arguments)]
pub fn grid(ui: &mut Ui, id: egui::Id, size: Vec2, heads: &[String], defaults: &[f32], n: usize, row_h: f32, head_h: f32, sort_mark: Option<(usize, bool)>,
            selected: &dyn Fn(usize) -> bool, cell: &mut dyn FnMut(usize, usize) -> GCell, menu: &mut dyn FnMut(&mut Ui, usize)) -> GridOut {
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut out = GridOut::default();
    let wid = id.with("widths");
    let mut widths: Vec<f32> = ui.data(|d| d.get_temp::<Vec<f32>>(wid)).filter(|v| v.len() == defaults.len()).unwrap_or_else(|| defaults.to_vec());
    let font = ui.style().text_styles[&TextStyle::Body].clone();
    let vis = ui.visuals().clone();
    let grid_col = if vis.dark_mode { Color32::from_gray(80) } else { Color32::from_gray(215) };
    // одинаковые таблицы двух открытых окон (два Use Report) не должны делить ID нажатий: egui отдаёт их только одному окну
    let hit_id = id.with(ui.layer_id());
    let ctx_id = hit_id.with("ctxrow");
    // «разлиновка» как у списков TES CS: линии строк идут и по пустому месту, вокруг утопленная рамка
    let hl: bool = ui.data(|d| d.get_temp::<bool>(id.with("hlines"))).unwrap_or(false);
    // шапка стоит отдельно над областью прокрутки: строки не могут оказаться под ней
    let body_area = Rect::from_min_max(Pos2::new(area.min.x, area.min.y + head_h), area.max);
    let plain = !vis.dark_mode && ui.data(|d| d.get_temp::<bool>(id.with("white_body"))).unwrap_or(false);
    if plain || hl { ui.painter().rect_filled(body_area, 0.0, if plain { Color32::WHITE } else { vis.extreme_bg_color }); }
    let mut goto: Option<usize> = ui.data_mut(|d| d.remove_temp::<usize>(id.with("goto")));
    // клавиши вверх/вниз, PageUp/PageDown, Home/End двигают выбор в таблице, по которой кликнули последней
    let active = list_active(ui, id, area);
    let ctx = ui.ctx().clone();
    if n > 0 && active {
        use egui::{Key, Modifiers};
        let page = ((body_area.height() / row_h).floor() as isize - 1).max(1);
        let mut step: Option<isize> = None;
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) { step = Some(1); }
            else if i.consume_key(Modifiers::NONE, Key::ArrowUp) { step = Some(-1); }
            else if i.consume_key(Modifiers::NONE, Key::PageDown) { step = Some(page); }
            else if i.consume_key(Modifiers::NONE, Key::PageUp) { step = Some(-page); }
            else if i.consume_key(Modifiers::NONE, Key::Home) { step = Some(isize::MIN / 2); }
            else if i.consume_key(Modifiers::NONE, Key::End) { step = Some(isize::MAX / 2); }
        });
        if let Some(st) = step {
            let cur = (0..n).find(|&i| selected(i));
            let to = match cur { Some(c) => (c as isize).saturating_add(st).clamp(0, n as isize - 1) as usize, None => if st < 0 { n - 1 } else { 0 } };
            out.click = Some(to);
            out.key = true;
            goto = Some(to);
        } else if let Some(to) = if matches!(id, v if v == egui::Id::new("cv_grid1") || v == egui::Id::new("cv_grid2")) {
            prefix_target(ui, id, n, |i| cell(i, 0).text)
        } else if ui.data(|d| d.get_temp::<bool>(id.with("object_prefix"))) == Some(true) {
            prefix_target_from(ui, id, n, || (0..n).find(|&i| selected(i)), |i| cell(i, 0).text)
        } else {
            typed_letter(ui).and_then(|letter| letter_target(n, (0..n).find(|&i| selected(i)), letter, |i| cell(i, 0).text))
        } {
                out.click = Some(to);
                out.key = true;
                goto = Some(to);
        }
    }
    let (off_x, xs) = ui.scope_builder(egui::UiBuilder::new().max_rect(body_area), |ui| {
        // нужна ли прокрутка, решаем по текущим данным, а не по размеру прошлого кадра (иначе полосы мигают при смене списка)
        let need_y = n as f32 * row_h > body_area.height() + 0.5;
        let need_x = widths.iter().sum::<f32>() > body_area.width() - if need_y { 14.0 } else { 0.0 } + 0.5;
        let so = egui::ScrollArea::both().id_salt(id).auto_shrink([false, false]).scroll([need_x, need_y]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show_viewport(ui, |ui, vp| {
                let origin = ui.next_widget_position();
                let sum: f32 = widths.iter().sum();
                let total_w = sum.max(vp.width());
                let total_h = (n as f32 * row_h).max(vp.height());
                let (content, _) = ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::hover());
                let _ = content;
                if let Some(g) = goto { ui.scroll_to_rect(Rect::from_min_size(Pos2::new(origin.x, origin.y + g as f32 * row_h), Vec2::new(10.0, row_h)), None); }
                // фактические ширины: последняя колонка заполняет остаток
                let mut xs = vec![0.0f32];
                for (i, w) in widths.iter().enumerate() { let x = xs[i] + if i + 1 == widths.len() { (total_w - xs[i]).max(*w) } else { *w }; xs.push(x); }
                // строки
                let body = Rect::from_min_size(origin, Vec2::new(total_w, (n as f32 * row_h).max(vp.height())));
                let blank_ok: bool = ui.data(|d| d.get_temp::<bool>(id.with("blank_menu"))).unwrap_or(false);
                let resp = ui.interact(body, hit_id.with("body"), Sense::click_and_drag());
                if resp.drag_started() { if let Some(r) = ui.input(|i| i.pointer.press_origin()).and_then(row_at_pos(body, row_h, n)) { out.drag = Some(r); } }
                let row_at = |p: Pos2| -> Option<usize> { let r = ((p.y - body.min.y) / row_h).floor(); if r >= 0.0 && (r as usize) < n { Some(r as usize) } else { None } };
                if let Some(p) = resp.hover_pos() { out.hover = row_at(p); }
                if resp.secondary_clicked() { match resp.interact_pointer_pos().and_then(row_at) { Some(r) => { ui.data_mut(|d| d.insert_temp(ctx_id, r)); out.click = Some(r); } None => { ui.data_mut(|d| d.insert_temp(ctx_id, usize::MAX)); } } }
                if resp.clicked() || resp.secondary_clicked() || resp.drag_started() { activate_list(ui, id); }
                if resp.clicked() { if let Some(r) = resp.interact_pointer_pos().and_then(row_at) { out.click = Some(r); } }
                if resp.double_clicked() { if let Some(r) = resp.interact_pointer_pos().and_then(row_at) { out.dbl = Some(r); } }
                resp.context_menu(|ui| { mark_menu_open(ui.ctx()); let r = ui.data(|d| d.get_temp::<usize>(ctx_id)).unwrap_or(0); if r == usize::MAX && !blank_ok { ui.close_menu(); } else { menu(ui, r); /* пустое меню (у строки нет действий) не показываем */ if ui.min_rect().width() < 2.0 { ui.close_menu(); } } });
                let first = ((vp.min.y / row_h).floor().max(0.0)) as usize;
                let last = (((vp.max.y / row_h).ceil().max(0.0)) as usize + 1).min(n);
                let painter = ui.painter().clone();
                for i in first..last {
                    let y = body.min.y + i as f32 * row_h;
                    let rr = Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(total_w, row_h));
                    let sel = selected(i);
                    if sel { painter.rect_filled(rr, 0.0, vis.selection.bg_fill); } else if !plain && i % 2 == 1 { painter.rect_filled(rr, 0.0, vis.faint_bg_color); }
                    for c in 0..widths.len() {
                        let g = cell(i, c);
                        let cr = Rect::from_min_max(Pos2::new(origin.x + xs[c], y), Pos2::new(origin.x + xs[c + 1], y + row_h));
                        if !sel { if let Some(b) = g.bg { painter.rect_filled(cr, 0.0, b); } }
                        let col = if sel { vis.selection.stroke.color } else { g.color.unwrap_or(if plain { Color32::BLACK } else { vis.text_color() }) };
                        let ioff = if g.icon.is_some() { 20.0 } else { 0.0 };
                        let t = fit_tail(ui, &g.text, g.tail, &font, cr.width() - 8.0 - ioff);
                        let pos = Pos2::new(cr.min.x + 4.0 + ioff, cr.center().y);
                        if let Some(tid) = g.icon {
                            let ir = super::icons::snap(ui.ctx(), Pos2::new(cr.min.x + 11.0, cr.center().y));
                            painter.with_clip_rect(cr.intersect(ui.clip_rect())).image(tid, ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        painter.with_clip_rect(cr.intersect(ui.clip_rect())).text(pos, Align2::LEFT_CENTER, &t, font.clone(), col);
                        if g.strike && !t.is_empty() {
                            let w = ui.fonts(|f| f.layout_no_wrap(t.clone(), font.clone(), col).size().x);
                            painter.line_segment([Pos2::new(pos.x, pos.y), Pos2::new(pos.x + w, pos.y)], Stroke::new(1.0, col));
                        }
                    }
                }
                if hl {
                    let last_line = ((vp.max.y / row_h).ceil().max(0.0)) as usize + 1;
                    for k in first..=last_line { let y = body.min.y + k as f32 * row_h; painter.line_segment([Pos2::new(origin.x, y), Pos2::new(origin.x + total_w, y)], Stroke::new(1.0, grid_col)); }
                }
                for c in 1..widths.len() { painter.line_segment([Pos2::new(origin.x + xs[c], origin.y + vp.min.y), Pos2::new(origin.x + xs[c], origin.y + vp.max.y)], Stroke::new(1.0, grid_col)); }
                xs
            });
        (so.state.offset.x, so.inner)
    }).inner;
    {
        let painter = ui.painter().clone();
        let origin = Pos2::new(area.min.x - off_x, area.min.y);
                                let hy = area.min.y;
                let total_w = xs[xs.len() - 1];
                let hr = Rect::from_min_size(Pos2::new(origin.x, hy), Vec2::new(total_w, head_h));
                let clip = Rect::from_min_size(Pos2::new(area.min.x, hy), Vec2::new(area.width(), head_h));
                let painter = painter.with_clip_rect(clip);
                painter.rect_filled(clip, 0.0, vis.panel_fill);
                painter.line_segment([Pos2::new(hr.min.x, hr.max.y), Pos2::new(hr.max.x, hr.max.y)], Stroke::new(1.0, Color32::from_gray(160)));
                for c in 0..widths.len() {
                    let cr = Rect::from_min_max(Pos2::new(origin.x + xs[c], hy), Pos2::new(origin.x + xs[c + 1], hy + head_h));
                    let mut t = heads[c].clone();
                    if let Some((sc, asc)) = sort_mark { if sc == c { t.push_str(if asc { " ▲" } else { " ▼" }); } }
                    let tt = fit(ui, &t, &font, cr.width() - 8.0);
                    painter.with_clip_rect(cr.intersect(ui.clip_rect())).text(Pos2::new(cr.min.x + 4.0, cr.center().y), Align2::LEFT_CENTER, &tt, font.clone(), vis.text_color());
                    if c > 0 { painter.line_segment([Pos2::new(cr.min.x, cr.min.y + 2.0), Pos2::new(cr.min.x, cr.max.y - 2.0)], Stroke::new(1.0, Color32::from_gray(160))); }
                    let hresp = ui.interact(Rect::from_min_max(cr.min, Pos2::new(cr.max.x - 3.0, cr.max.y)).intersect(clip), hit_id.with(("head", c)), Sense::click());
                    if hresp.clicked() { out.sort = Some(c); }
                    if c + 1 < widths.len() {
                        let grip = Rect::from_min_max(Pos2::new(cr.max.x - 3.0, cr.min.y), Pos2::new(cr.max.x + 3.0, cr.max.y));
                        let gr = ui.interact(grip.intersect(clip), hit_id.with(("grip", c)), Sense::drag());
                        if gr.hovered() || gr.dragged() { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn); }
                        if gr.dragged() { widths[c] = (widths[c] + gr.drag_delta().x).max(24.0); }
                    }
                }
    }
    ui.data_mut(|d| d.insert_temp(wid, widths));
    out
}
