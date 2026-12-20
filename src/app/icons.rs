//! встроенные значки: типы объектов в таблицах Object Window и кнопки панели инструментов (собственные, не из TES CS)
use eframe::egui;

const TAB: [&[u8]; 23] = [
    include_bytes!("../../assets/tabicons/00_activator.png"),
    include_bytes!("../../assets/tabicons/01_apparatus.png"),
    include_bytes!("../../assets/tabicons/02_armor.png"),
    include_bytes!("../../assets/tabicons/03_bodypart.png"),
    include_bytes!("../../assets/tabicons/04_book.png"),
    include_bytes!("../../assets/tabicons/05_clothing.png"),
    include_bytes!("../../assets/tabicons/06_container.png"),
    include_bytes!("../../assets/tabicons/07_door.png"),
    include_bytes!("../../assets/tabicons/08_ingredient.png"),
    include_bytes!("../../assets/tabicons/09_light.png"),
    include_bytes!("../../assets/tabicons/10_lockpick.png"),
    include_bytes!("../../assets/tabicons/11_misc.png"),
    include_bytes!("../../assets/tabicons/12_probe.png"),
    include_bytes!("../../assets/tabicons/13_repair.png"),
    include_bytes!("../../assets/tabicons/14_static.png"),
    include_bytes!("../../assets/tabicons/15_weapon.png"),
    include_bytes!("../../assets/tabicons/16_npc.png"),
    include_bytes!("../../assets/tabicons/17_creature.png"),
    include_bytes!("../../assets/tabicons/18_levcreature.png"),
    include_bytes!("../../assets/tabicons/19_spell.png"),
    include_bytes!("../../assets/tabicons/20_enchanting.png"),
    include_bytes!("../../assets/tabicons/21_alchemy.png"),
    include_bytes!("../../assets/tabicons/22_levitem.png"),
];
const TB: [&[u8]; 15] = [
    include_bytes!("../../assets/tb/00_open.png"),
    include_bytes!("../../assets/tb/01_save.png"),
    include_bytes!("../../assets/tb/02_props.png"),
    include_bytes!("../../assets/tb/03_undo.png"),
    include_bytes!("../../assets/tb/04_redo.png"),
    include_bytes!("../../assets/tb/05_grid.png"),
    include_bytes!("../../assets/tb/06_red.png"),
    include_bytes!("../../assets/tb/07_landscape.png"),
    include_bytes!("../../assets/tb/08_pathgrid.png"),
    include_bytes!("../../assets/tb/09_bulb.png"),
    include_bytes!("../../assets/tb/10_fog.png"),
    include_bytes!("../../assets/tb/11_bubble.png"),
    include_bytes!("../../assets/tb/12_pencil.png"),
    include_bytes!("../../assets/tb/13_speaker.png"),
    include_bytes!("../../assets/tb/14_magic.png"),
];

const SC: [&[u8]; 7] = [
    include_bytes!("../../assets/sc/00.png"),
    include_bytes!("../../assets/sc/01.png"),
    include_bytes!("../../assets/sc/02.png"),
    include_bytes!("../../assets/sc/03.png"),
    include_bytes!("../../assets/sc/04.png"),
    include_bytes!("../../assets/sc/05.png"),
    include_bytes!("../../assets/sc/06.png"),
];

fn load(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let im = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.to_rgba8();
    let ci = egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw());
    Some(ctx.load_texture(name, ci, egui::TextureOptions::NEAREST))
}

#[derive(Default)]
pub struct Icons { pub tab: Vec<egui::TextureHandle>, pub tb: Vec<egui::TextureHandle>, pub sc: Vec<egui::TextureHandle> }

impl Icons {
    pub fn ensure(&mut self, ctx: &egui::Context) {
        if self.tab.is_empty() { self.tab = TAB.iter().enumerate().filter_map(|(i, b)| load(ctx, &format!("tab{i}"), b)).collect(); }
        if self.sc.is_empty() { self.sc = SC.iter().enumerate().filter_map(|(i, b)| load(ctx, &format!("sc{i}"), b)).collect(); }
        if self.tb.is_empty() { self.tb = TB.iter().enumerate().filter_map(|(i, b)| load(ctx, &format!("tb{i}"), b)).collect(); }
    }
}

/// номер значка типа записи (как кнопки вкладок Object Window)
pub fn tab_index(tag: &[u8; 4]) -> Option<usize> {
    Some(match &tag[..] {
        b"ACTI" => 0, b"APPA" => 1, b"ARMO" => 2, b"BODY" => 3, b"BOOK" => 4, b"CLOT" => 5, b"CONT" => 6, b"DOOR" => 7, b"INGR" => 8, b"LIGH" => 9,
        b"LOCK" => 10, b"MISC" => 11, b"PROB" => 12, b"REPA" => 13, b"STAT" => 14, b"WEAP" => 15, b"NPC_" => 16, b"CREA" => 17, b"LEVC" => 18,
        b"SPEL" => 19, b"ENCH" => 20, b"ALCH" => 21, b"LEVI" => 22,
        _ => return None,
    })
}

/// прямоугольник значка 16x16 вокруг центра: целое число физических пикселей и привязка к сетке пикселей, чтобы значок был чётким, как в TES CS
pub fn snap(ctx: &egui::Context, center: egui::Pos2) -> egui::Rect {
    let ppp = ctx.pixels_per_point();
    let n = ppp.round().max(1.0);
    let sz = 16.0 * n / ppp;
    let x = ((center.x - sz / 2.0) * ppp).round() / ppp;
    let y = ((center.y - sz / 2.0) * ppp).round() / ppp;
    egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(sz, sz))
}

pub(super) fn paint_inventory_icon(painter: &egui::Painter, rect: egui::Rect, icon: egui::TextureId) {
    let step = 6.0f32.max(rect.width().max(rect.height()) / 48.);
    painter.rect_filled(rect, 0., egui::Color32::from_gray(190));
    for y in 0..(rect.height() / step).ceil() as usize {
        for x in (y % 2..(rect.width() / step).ceil() as usize).step_by(2) {
            let pos = rect.min + egui::vec2(x as f32 * step, y as f32 * step);
            let square = egui::Rect::from_min_size(pos, egui::Vec2::splat(step)).intersect(rect);
            painter.rect_filled(square, 0., egui::Color32::from_gray(145));
        }
    }
    painter.image(icon, rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)), egui::Color32::WHITE);
    painter.rect_stroke(rect, 0., egui::Stroke::new(1., egui::Color32::from_gray(110)), egui::StrokeKind::Inside);
}
