//! Длинные тексты и запасные шрифты лежат в EXE сжатыми (их готовит build.rs) и распаковываются при первом обращении
use eframe::egui::{FontData, FontDefinitions, FontFamily, FontTweak};
use std::io::Read;
use std::sync::{Arc, OnceLock};

fn unpack(z: &[u8]) -> Vec<u8> {
    let mut v = vec![];
    flate2::read::GzDecoder::new(z).read_to_end(&mut v).expect("embedded data");
    v
}

macro_rules! packed { ($f:literal) => { include_bytes!(concat!(env!("OUT_DIR"), "/", $f, ".gz")) } }

fn text(cell: &'static OnceLock<String>, z: &[u8]) -> &'static str { cell.get_or_init(|| String::from_utf8(unpack(z)).expect("embedded text")) }

/// руководство на языке окна
pub fn guide(ru: bool) -> &'static str {
    static T: [OnceLock<String>; 2] = [OnceLock::new(), OnceLock::new()];
    if ru { text(&T[0], packed!("USER_GUIDE_ru.md")) } else { text(&T[1], packed!("USER_GUIDE_en.md")) }
}

/// история версий на языке окна
pub fn history(ru: bool) -> &'static str {
    static T: [OnceLock<String>; 2] = [OnceLock::new(), OnceLock::new()];
    if ru { text(&T[0], packed!("CHANGELOG.md")) } else { text(&T[1], packed!("CHANGELOG_en.md")) }
}

/// запасные шрифты (значки и то, чего нет в шрифте Windows) — те же, что egui ставит сам
pub fn fonts() -> FontDefinitions {
    static F: OnceLock<Vec<(&'static str, Arc<FontData>)>> = OnceLock::new();
    let all = F.get_or_init(|| {
        let f = |name, z: &[u8], scale| (name, Arc::new(FontData::from_owned(unpack(z)).tweak(FontTweak { scale, ..Default::default() })));
        vec![f("Hack", packed!("Hack-Regular.ttf"), 1.0), f("Ubuntu-Light", packed!("Ubuntu-Light.ttf"), 1.0), f("NotoEmoji-Regular", packed!("NotoEmoji-Regular.ttf"), 0.81), f("emoji-icon-font", packed!("emoji-icon-font.ttf"), 0.9)]
    });
    let mut d = FontDefinitions::empty();
    d.font_data = all.iter().map(|(n, f)| (n.to_string(), f.clone())).collect();
    let names: Vec<String> = all.iter().map(|f| f.0.to_string()).collect();
    d.families.insert(FontFamily::Proportional, names[1..].to_vec());
    d.families.insert(FontFamily::Monospace, names);
    d
}
