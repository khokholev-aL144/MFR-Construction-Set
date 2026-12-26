//! таблица в стиле TES CS: белое поле, кнопочная шапка, выбор строки, Delete / правая кнопка удаляют строку,
//! правая кнопка по таблице открывает «добавить по ID» (маленькая форма со строкой ввода)
use super::i18n::tl;
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2};

pub struct TableOut { pub del: Option<usize>, pub add: bool, pub new_row: bool }

/// описание таблицы: heads — (заголовок, доля ширины); n — число строк; строки с номером >= del_max не удаляются (например, заклинания расы)
pub struct Tbl<'a> {
    pub salt: &'a str,
    pub area: Rect,
    pub sz: f32,
    pub rh: f32,
    pub heads: &'a [(&'a str, f32)],
    pub n: usize,
    pub del_max: usize,
    pub locked: bool,
    pub can_add: bool,
    pub add_label: &'a str,
    /// щелчок по заголовку сортирует (повторный щелчок меняет направление); состояние читает вызывающий через sort_state
    pub sortable: bool,
}

/// текущая сортировка таблицы: (столбец, по возрастанию)
pub fn sort_state(ui: &Ui, salt: &str) -> Option<(usize, bool)> { ui.data(|d| d.get_temp(egui::Id::new(("cst_sort", salt)))) }

/// порядок строк по ключу столбца; без сортировки — как есть
pub fn sorted_order<K: PartialOrd>(n: usize, sort: Option<(usize, bool)>, key: impl Fn(usize, usize) -> K) -> Vec<usize> {
    let mut o: Vec<usize> = (0..n).collect();
    if let Some((c, asc)) = sort {
        o.sort_by(|&a, &b| { let x = key(a, c).partial_cmp(&key(b, c)).unwrap_or(std::cmp::Ordering::Equal); if asc { x } else { x.reverse() } });
    }
    o
}

/// cell рисует содержимое ячейки (строка, столбец) в её прямоугольнике. Возвращает строку, которую просят удалить, и просьбу добавить запись
pub fn cs_table(ui: &mut Ui, t: &Tbl, cell: &mut dyn FnMut(&mut Ui, usize, usize, Rect)) -> TableOut {
    let area = t.area;
    let (sz, rh, n) = (t.sz, t.rh, t.n);
    let dark = ui.visuals().dark_mode;
    let (bg, line, head_bg) = if dark { (Color32::from_gray(28), Color32::from_gray(70), Color32::from_gray(60)) } else { (Color32::WHITE, Color32::from_gray(200), Color32::from_gray(236)) };
    let painter = ui.painter().clone();
    painter.rect_filled(area, 0.0, bg);
    let hh = rh;
    // ширины столбцов можно менять перетаскиванием границ в шапке; доли хранятся по имени таблицы
    let cols_id = egui::Id::new(("cst_cols", t.salt));
    let mut fr: Vec<f32> = ui.data(|d| d.get_temp::<Vec<f32>>(cols_id)).filter(|f| f.len() == t.heads.len()).unwrap_or_else(|| t.heads.iter().map(|h| h.1).collect());
    let total: f32 = fr.iter().sum();
    let mk_xs = |fr: &[f32]| -> Vec<f32> { let mut a = vec![area.min.x]; let mut acc = 0.0; for f in fr { acc += f; a.push(area.min.x + area.width() * acc / total); } a };
    let mut xs = mk_xs(&fr);
    {
        for i in 1..t.heads.len() {
            let hr = Rect::from_min_max(Pos2::new(xs[i] - 3.0, area.min.y), Pos2::new(xs[i] + 3.0, area.min.y + hh));
            let rsp = ui.interact(hr, egui::Id::new(("cst_hs", t.salt, i)).with(ui.layer_id()), Sense::drag());
            if rsp.hovered() || rsp.dragged() { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal); }
            if rsp.dragged() {
                let d = rsp.drag_delta().x / area.width() * total;
                let min = 0.06 * total;
                let d = d.clamp(min - fr[i - 1], fr[i] - min);
                fr[i - 1] += d; fr[i] -= d;
            }
        }
        xs = mk_xs(&fr);
        ui.data_mut(|dt| dt.insert_temp(cols_id, fr));
    }
    // шапка
    for (i, (txt, _)) in t.heads.iter().enumerate() {
        let r = Rect::from_min_max(Pos2::new(xs[i], area.min.y), Pos2::new(xs[i + 1], area.min.y + hh));
        painter.rect_filled(r, 0.0, head_bg);
        let (hi, lo) = if dark { (Color32::from_gray(110), Color32::from_gray(10)) } else { (Color32::WHITE, Color32::from_gray(110)) };
        let rr = r.shrink(0.5);
        painter.line_segment([rr.left_bottom(), rr.left_top()], Stroke::new(1.0, hi));
        painter.line_segment([rr.left_top(), rr.right_top()], Stroke::new(1.0, hi));
        painter.line_segment([rr.right_top(), rr.right_bottom()], Stroke::new(1.0, lo));
        painter.line_segment([rr.right_bottom(), rr.left_bottom()], Stroke::new(1.0, lo));
        // длинный заголовок слегка уменьшается, чтобы поместиться в кнопку шапки
        let tc = ui.visuals().text_color();
        let full = painter.layout_no_wrap(txt.to_string(), FontId::proportional(sz), tc).size().x;
        let k = ((r.width() - 6.0) / full.max(1.0)).clamp(0.75, 1.0);
        painter.with_clip_rect(r).text(Pos2::new(r.min.x + 4.0, r.center().y), Align2::LEFT_CENTER, *txt, FontId::proportional(sz * k), tc);
        if t.sortable && !txt.is_empty() {
            let sid = egui::Id::new(("cst_sort", t.salt));
            let cur: Option<(usize, bool)> = ui.data(|d| d.get_temp(sid));
            let hit = Rect::from_min_max(Pos2::new(r.min.x + 4.0, r.min.y), Pos2::new(r.max.x - 4.0, r.max.y));
            if ui.interact(hit, egui::Id::new(("cst_hclick", t.salt, i)).with(ui.layer_id()), Sense::click()).clicked() {
                let nv = match cur { Some((c, asc)) if c == i => (i, !asc), _ => (i, true) };
                ui.data_mut(|d| d.insert_temp(sid, nv));
                ui.ctx().request_repaint();
            }
            // треугольник направления у столбца, по которому идёт сортировка (в шрифте нет стрелок)
            if let Some((c, asc)) = cur { if c == i {
                let (cx, cy, h) = (r.max.x - 9.0, r.center().y, 3.5);
                let pts = if asc { vec![Pos2::new(cx - h, cy + h * 0.6), Pos2::new(cx + h, cy + h * 0.6), Pos2::new(cx, cy - h * 0.6)] } else { vec![Pos2::new(cx - h, cy - h * 0.6), Pos2::new(cx + h, cy - h * 0.6), Pos2::new(cx, cy + h * 0.6)] };
                painter.add(egui::Shape::convex_polygon(pts, tc, Stroke::NONE));
            } }
        }
    }
    let body = Rect::from_min_max(Pos2::new(area.min.x, area.min.y + hh), area.max);
    let sel_id = egui::Id::new(("cst_sel", t.salt));
    let mut sel: Option<usize> = ui.data(|d| d.get_temp(sel_id));
    let mut del: Option<usize> = None;
    let mut add = false;
    let mut new_row = false;
    // необязательный пункт «New» в меню (подпись кладёт вызывающий в данные перед таблицей)
    let new_label: Option<String> = ui.data(|d| d.get_temp(egui::Id::new(("cst_newlbl", t.salt))));
    // фон таблицы (вне строк) отвечает на правую кнопку: «добавить»
    let body_resp = ui.interact(body, egui::Id::new(("cst_body", t.salt)).with(ui.layer_id()), Sense::click());
    let mut bui = ui.new_child(UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::LEFT)));
    bui.set_clip_rect(body.intersect(ui.clip_rect()));
    // заметная полоса прокрутки: серый ползунок на светло-сером фоне
    bui.visuals_mut().extreme_bg_color = if dark { Color32::from_gray(45) } else { Color32::from_gray(226) };
    bui.spacing_mut().scroll.foreground_color = true;
    // show_rows считает высоту строки вместе с межстрочным интервалом: без нуля прокрутка расходится с реальными строками
    bui.spacing_mut().item_spacing = Vec2::ZERO;
    let mut sa = egui::ScrollArea::vertical().id_salt(("cst", t.salt)).auto_shrink([false, false]).max_height(body.height());
    // после добавления записи (перетаскиванием или формой) прокручиваем в конец
    if ui.ctx().data_mut(|d| d.remove_temp::<bool>(egui::Id::new("cst_goto_last"))).unwrap_or(false) { sa = sa.vertical_scroll_offset((n as f32 * rh - body.height() + rh).max(0.0)); }
    // стрелки вверх/вниз, Home/End: перемещают выбор и прокручивают таблицу, если не печатаем в поле
    let off_id = egui::Id::new(("cst_off", t.salt));
    if n > 0 && (sel.is_some() || ui.rect_contains_pointer(body)) && !ui.ctx().wants_keyboard_input() {
        let (up, dn, home, end) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Home), i.key_pressed(Key::End)));
        let ns = if up { Some(sel.map_or(0, |s| s.saturating_sub(1))) } else if dn { Some(sel.map_or(0, |s| (s + 1).min(n - 1))) } else if home { Some(0) } else if end { Some(n - 1) } else { None };
        if let Some(ns) = ns {
            sel = Some(ns);
            let off: f32 = ui.data(|d| d.get_temp(off_id)).unwrap_or(0.0);
            let (top, bot) = (ns as f32 * rh, (ns as f32 + 1.0) * rh);
            if top < off { sa = sa.vertical_scroll_offset(top); } else if bot > off + body.height() { sa = sa.vertical_scroll_offset(bot - body.height()); }
        }
    }
    // место под полосу прокрутки нужно, только когда она есть
    let sbw = if n as f32 * rh > body.height() { 14.0 } else { 0.0 };
    let pointer = ui.input(|i| if i.pointer.primary_pressed() || i.pointer.secondary_pressed() { i.pointer.interact_pos() } else { None });
    let text_col = if t.locked { ui.visuals().weak_text_color() } else { ui.visuals().text_color() };
    let sa_out = sa.show_rows(&mut bui, rh, n, |ui, range| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let st = ui.style_mut();
        st.spacing.interact_size.y = rh - 2.0;
        st.interaction.selectable_labels = false;
        for tsy in [egui::TextStyle::Body, egui::TextStyle::Button] { st.text_styles.insert(tsy, FontId::proportional(sz)); }
        for r in range {
            let (rc, resp) = ui.allocate_exact_size(Vec2::new(body.width() - sbw, rh), Sense::click());
            if pointer.is_some_and(|p| rc.contains(p) && body.contains(p)) { sel = Some(r); }
            if sel == Some(r) { ui.painter().rect_filled(rc, 0.0, ui.visuals().selection.bg_fill.linear_multiply(0.45)); }
            ui.painter().line_segment([rc.left_bottom(), rc.right_bottom()], Stroke::new(1.0, line));
            if !t.locked {
                resp.context_menu(|ui| {
                    if t.can_add && ui.button(t.add_label).clicked() { add = true; ui.close_menu(); }
                    if let Some(nl) = &new_label { if ui.button(nl).clicked() { new_row = true; ui.close_menu(); } }
                    if r < t.del_max && ui.button(tl("Delete")).clicked() { del = Some(r); ui.close_menu(); }
                });
            }
            for c in 0..t.heads.len() {
                let cr = Rect::from_min_max(Pos2::new(xs[c] + 2.0, rc.min.y), Pos2::new((xs[c + 1] - 2.0).min(rc.max.x), rc.max.y));
                let mut cu = ui.new_child(UiBuilder::new().max_rect(cr).layout(egui::Layout::left_to_right(egui::Align::Center)));
                cu.set_clip_rect(cr.intersect(ui.clip_rect()));
                cu.visuals_mut().override_text_color = Some(text_col);
                if t.locked { cu.disable(); }
                cell(&mut cu, r, c, cr);
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(off_id, sa_out.state.offset.y));
    // пустая часть таблицы тоже расчерчена строками, как в CS
    {
        let mut y = body.min.y + n as f32 * rh - sa_out.state.offset.y;
        while y < area.max.y - 1.0 {
            if y > body.min.y { painter.line_segment([Pos2::new(body.min.x, y), Pos2::new(body.max.x - sbw, y)], Stroke::new(1.0, line)); }
            y += rh;
        }
    }
    if !t.locked && t.can_add { body_resp.context_menu(|ui| { if ui.button(t.add_label).clicked() { add = true; ui.close_menu(); } if let Some(nl) = &new_label { if ui.button(nl).clicked() { new_row = true; ui.close_menu(); } } }); }
    for x in &xs[1..xs.len() - 1] { painter.line_segment([Pos2::new(*x, body.min.y), Pos2::new(*x, area.max.y)], Stroke::new(1.0, line)); }
    painter.rect_stroke(area, 0.0, Stroke::new(1.0, Color32::from_gray(if dark { 110 } else { 120 })), egui::StrokeKind::Inside);
    // Delete — удалить выбранную строку, если в данный момент не печатаем в поле
    if !t.locked { if let Some(s) = sel { if s < t.del_max && !ui.ctx().wants_keyboard_input() && !ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("r3_hover")).unwrap_or(false)) && ui.input(|i| i.key_pressed(Key::Delete)) { del = Some(s); } } }
    if del.is_some() { sel = None; }
    if sel.is_some_and(|s| s >= n) { sel = None; }
    ui.data_mut(|d| match sel { Some(s) => d.insert_temp(sel_id, s), None => { d.remove::<usize>(sel_id); } });
    TableOut { del, add, new_row }
}

/// текст ячейки по центру строки по вертикали (без виджетов: клик проходит к строке); возвращает правый край текста
pub fn cell_text(ui: &Ui, cr: Rect, dx: f32, txt: &str, sz: f32) -> f32 {
    let col = if ui.is_enabled() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    let col = ui.visuals().override_text_color.filter(|_| ui.is_enabled()).unwrap_or(col);
    let r = ui.painter().with_clip_rect(cr.intersect(ui.clip_rect())).text(Pos2::new(cr.min.x + dx, cr.center().y), Align2::LEFT_CENTER, txt, FontId::proportional(sz), col);
    r.max.x
}

/// значок 16x16 в начале ячейки; возвращает смещение, с которого начинать текст
pub fn cell_icon(ui: &Ui, cr: Rect, tex: Option<&egui::TextureHandle>) -> f32 {
    let Some(t) = tex else { return 3.0 };
    let r = super::icons::snap(ui.ctx(), Pos2::new(cr.min.x + 9.0, cr.center().y));
    let s = r.width();
    ui.painter().with_clip_rect(cr.intersect(ui.clip_rect())).image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), if ui.is_enabled() { Color32::WHITE } else { Color32::from_white_alpha(120) });
    s + 4.0
}

/// список с выбором одного элемента (как ListBox в CS); при первом кадре прокручивается к выбранному; locked — только просмотр
pub fn list_box(ui: &mut Ui, salt: &str, area: Rect, sz: f32, items: &[String], cur: &str, locked: bool) -> Option<String> {
    let dark = ui.visuals().dark_mode;
    ui.painter().rect_filled(area, 0.0, if dark { Color32::from_gray(28) } else { Color32::WHITE });
    let mut pick = None;
    let mut bui = ui.new_child(UiBuilder::new().max_rect(area.shrink(1.0)).layout(egui::Layout::top_down(egui::Align::LEFT)));
    bui.set_clip_rect(area.intersect(ui.clip_rect()));
    bui.visuals_mut().extreme_bg_color = if dark { Color32::from_gray(45) } else { Color32::from_gray(226) };
    bui.spacing_mut().scroll.foreground_color = true;
    bui.spacing_mut().item_spacing = Vec2::ZERO;
    let first = super::widgets::first_open(ui, egui::Id::new(("lbx", salt)));
    let rh = sz + 5.0;
    let mut sa = egui::ScrollArea::vertical().id_salt(("lb", salt)).auto_shrink([false, false]).max_height(area.height() - 2.0);
    if first { if let Some(ix) = items.iter().position(|o| o == cur) { sa = sa.vertical_scroll_offset((ix as f32 * rh - area.height() * 0.4).max(0.0)); } }
    sa.show_rows(&mut bui, rh, items.len(), |ui, range| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for i in range {
            let (rc, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rh), if locked { Sense::hover() } else { Sense::click() });
            if items[i] == cur { ui.painter().rect_filled(rc, 0.0, if locked { ui.visuals().selection.bg_fill.linear_multiply(0.5) } else { ui.visuals().selection.bg_fill }); }
            let col = if locked { ui.visuals().weak_text_color() } else if items[i] == cur { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
            ui.painter().with_clip_rect(rc).text(Pos2::new(rc.min.x + 3.0, rc.center().y), Align2::LEFT_CENTER, &items[i], FontId::proportional(sz), col);
            if resp.clicked() { pick = Some(items[i].clone()); }
        }
    });
    ui.painter().rect_stroke(area, 0.0, Stroke::new(1.0, Color32::from_gray(if dark { 110 } else { 120 })), egui::StrokeKind::Inside);
    pick
}

#[derive(Clone, Default)]
struct AddSt { open: bool, text: String, pos: Pos2, focus: bool }

/// открыть форму «добавить по ID» около курсора
pub fn open_add(ui: &Ui, salt: &str) {
    let pos = ui.input(|i| i.pointer.latest_pos()).unwrap_or(Pos2::new(40.0, 40.0));
    ui.data_mut(|d| d.insert_temp(egui::Id::new(("addid", salt)), AddSt { open: true, text: String::new(), pos, focus: true }));
}

/// небольшая форма со строкой ввода ID. Красная рамка, пока записи с таким ID нет в списке допустимых (opts).
/// Возвращает ID записи (в написании из списка), когда человек нажал OK / Enter
pub fn add_form(ui: &Ui, salt: &str, title: &str, opts: &[String]) -> Option<String> {
    let id = egui::Id::new(("addid", salt));
    let mut st: AddSt = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if !st.open { return None; }
    let ctx = ui.ctx().clone();
    let mut result: Option<String> = None;
    let mut close = false;
    let screen = ctx.screen_rect();
    let pos = Pos2::new(st.pos.x.min(screen.max.x - 290.0).max(screen.min.x + 2.0), st.pos.y.min(screen.max.y - 190.0).max(screen.min.y + 2.0));
    egui::Window::new(title).id(egui::Id::new(("addwin", salt))).fixed_pos(pos).collapsible(false).resizable(false).order(egui::Order::Foreground).show(&ctx, |ui| {
        ui.set_width(270.0);
        ui.label(tl("Object ID:"));
        let q = st.text.trim().to_lowercase();
        let found: Option<&String> = if q.is_empty() { None } else { opts.iter().find(|o| o.to_lowercase() == q) };
        let bad = !q.is_empty() && found.is_none();
        let mut te = egui::TextEdit::singleline(&mut st.text).desired_width(f32::INFINITY).vertical_align(egui::Align::Center);
        if bad { te = te.text_color(super::widgets::RED); }
        let r = ui.add(te);
        if bad { ui.painter().rect_stroke(r.rect.expand(1.0), 2.0, Stroke::new(1.5, super::widgets::RED), egui::StrokeKind::Outside); }
        if st.focus { r.request_focus(); st.focus = false; }
        // подсказки: подходящие записи (до 6), по щелчку подставляются в поле
        if !q.is_empty() && found.is_none() {
            let mut shown = 0;
            for o in opts.iter().filter(|o| o.to_lowercase().contains(&q)).take(6) {
                if ui.add(egui::Button::new(o.as_str()).frame(false).min_size(Vec2::new(ui.available_width(), 0.0))).clicked() { st.text = o.clone(); st.focus = true; }
                shown += 1;
            }
            if shown == 0 { ui.label(egui::RichText::new(tl("No such object in the list")).color(super::widgets::RED).small()); }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let ok_clicked = super::widgets::button_sz(ui, Some([80.0, 26.0]), found.is_some(), tl("OK")).clicked();
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (ok_clicked || enter) && found.is_some() { result = found.cloned(); close = true; }
            if super::widgets::button_sz(ui, Some([80.0, 26.0]), true, tl("Cancel")).clicked() { close = true; }
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) { close = true; }
    });
    if close { st.open = false; }
    // пока форма открыта, Esc закрывает только её, а не всю форму записи
    let uid = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("cur_dlg_uid"))).unwrap_or(0);
    ui.data_mut(|d| d.insert_temp(egui::Id::new(("addform_open", uid)), st.open));
    ui.data_mut(|d| d.insert_temp(id, st));
    result
}
