//! Plan resource copies against the vanilla catalog before changing the active plugin.
use super::{assets::{self, Assets}, ui::App};
use bytes_io::Reader;
use eframe::egui::{self, Ui};
use mfrcs::core::{PluginFile, State};
use std::{collections::{BTreeMap, HashSet}, fs, io::Write, path::{Path, PathBuf}, sync::{Arc, mpsc}};
use tes3::nif::{NiStream, NiType, TextureSource};

pub(super) fn vanilla_paths() -> &'static str {
    use std::io::Read;
    static VANILLA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VANILLA.get_or_init(|| {
        let mut paths = String::new();
        flate2::read::ZlibDecoder::new(include_bytes!("mtb_paths.zlib").as_slice())
            .read_to_string(&mut paths).expect("embedded vanilla resource paths");
        paths
    })
}
const KINDS: [&str; 3] = ["Meshes", "Icons", "Textures"];
type Key = (usize, String);
type Changes = Vec<(usize, Vec<u8>, Vec<u8>)>;

fn tr(ru: &'static str, en: &'static str) -> &'static str {
    if super::i18n::is_ru() { ru } else { en }
}
fn relative(s: &str) -> Result<String, String> {
    let s = s.replace('/', "\\");
    if s.split('\\').any(|c| !valid_name(c)) { return Err(format!("Invalid resource path: {s}")); }
    Ok(s)
}
fn valid_name(s: &str) -> bool {
    if s.is_empty() || s.ends_with([' ', '.']) || s.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c)) { return false; }
    let stem = s.split('.').next().unwrap().trim_end().to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$")
        && !["COM", "LPT"].iter().any(|p| stem.strip_prefix(p).is_some_and(|n| matches!(n, "0"|"1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9"|"¹"|"²"|"³")))
}
fn variants(kind: usize, rel: &str) -> impl Iterator<Item = String> + '_ {
    let stem = rel.rsplit_once('.').map(|x| x.0);
    std::iter::once(rel.to_owned()).chain(["dds", "tga", "bmp"].into_iter().filter_map(move |ext|
        (kind != 0).then_some(stem).flatten().map(|s| format!("{s}.{ext}"))))
}
fn vanilla(v: &HashSet<&str>, kind: usize, rel: &str) -> bool {
    v.contains(format!("{}\\{}", KINDS[kind], rel).to_lowercase().as_str())
}
fn standard_folder(kind: usize, rel: &str) -> Option<&str> {
    let mut parts = rel.split('\\');
    let first = parts.next().unwrap_or_default();
    let Some(second) = parts.next() else { return (kind == 2).then_some(""); };
    let (folder, filename) = if first.eq_ignore_ascii_case("MFR") {
        (second, parts.next())
    } else { (first, Some(second)) };
    let category = folder.to_ascii_lowercase();
    // v — прежняя папка текстур магических эффектов: теперь они в e, старые раскладываются заново
    let folders = match kind {
        0 => "abcdefghijklmnoprstuwx",
        1 => "achklmnsvw",
        _ => "abcdefghijklmnopqrstuwx",
    };
    (category.len() == 1 && folders.contains(&category) && filename.is_some() && parts.next().is_none())
        .then_some(folder)
}

fn in_standard_folder(kind: usize, rel: &str, category: Option<&str>) -> bool {
    standard_folder(kind, rel).is_some_and(|folder| category.is_none_or(|cat| folder.eq_ignore_ascii_case(cat)))
}

fn special_category(tag: &[u8; 4], id: &str, path: &str, kind: usize) -> Option<&'static str> {
    use super::model_sets::matches_terms;
    if kind == 1 { return None; }
    let id = words(id);
    let path = words(path);
    let matches = |terms| [id.as_str(), path.as_str()].into_iter().any(|text| matches_terms(text, terms));
    // u — ковры, гобелены, знамёна и вывески (модели и текстуры)
    if matches(&[
        "tapestry", "tapestries", "banner", "banners", "sign", "signs", "signboard", "signpost", "signbase",
    ]) {
        return Some("u");
    }
    // q — текстуры воды, крови и лавы; сами модели идут по типу записи
    if is_liquid(&id, &path) { return (kind == 2).then_some("q"); }
    if kind != 0 { return None; }
    if matches(&["rug", "rugs", "carpet", "carpets", "kilim"]) { return Some("u"); }
    // флора статикой — в f; растения со сбором (контейнеры) остаются в o
    if tag == b"STAT"
        && matches(&["flora", "flor", "plant", "plants", "mushroom", "mushrooms", "fungus", "fungi", "cactus", "fern", "shrub", "flower", "tree"])
    {
        return Some("f");
    }
    if tag == b"LIGH" { return Some("l"); }
    if matches!(tag, b"STAT" | b"ACTI")
        && matches(&["off", "unlit", "extinguished", "burnedout", "burntout", "burnt", "out", "nofire", "noflame"])
        && matches(&[
            "light", "lantern", "torch", "tikitorch", "lamp", "candle", "candles", "brazier", "braz", "chandelier",
            "fire", "fireplace", "campfire", "logpile", "lights",
        ])
    {
        return Some("l");
    }
    None
}

/// вода, кровь, лава (ID или путь уже разбиты на слова)
fn is_liquid(id: &str, path: &str) -> bool {
    use super::model_sets::matches_terms;
    [id, path].into_iter().any(|text| matches_terms(text, &[
        "blood", "bloodsplat", "bloodpool", "bloodstain", "bloodspurt",
        "water", "waterfall", "waterspout", "waterspray", "watersurface", "waterfoam", "waterplane",
        "lava", "lavapot", "lavacave", "lavaspark", "lavasteam", "lavaflow", "lavafall",
    ]))
}

fn words(text: &str) -> String {
    let mut words = String::with_capacity(text.len());
    let mut after_lower = false;
    for ch in text.chars() {
        if after_lower && ch.is_ascii_uppercase() { words.push('_'); }
        words.push(ch.to_ascii_lowercase());
        after_lower = ch.is_ascii_lowercase();
    }
    words
}

fn category(tag: &[u8; 4], id: &str, path: &str, body_kind: Option<u8>, kind: usize) -> &'static str {
    let furniture = || {
        [id, path.rsplit('\\').next().unwrap_or(path)].into_iter().any(|name| {
            let name = name.to_ascii_lowercase();
            let parts: Vec<_> = name.split(|c: char| !c.is_ascii_alphanumeric()).collect();
            parts.iter().any(|p| matches!(*p, "furn" | "furniture" | "chair" | "bench" | "shelf" | "shelves" | "stool" | "table" | "desk" | "bed" | "bookshelf"))
        })
    };
    match tag {
        b"ARMO" => "a", b"CLOT" => "c", b"WEAP" => "w",
        b"CREA" => "r", b"NPC_" => "b", b"LIGH" => "l", b"DOOR" => "d",
        b"INGR" => "n", b"MGEF" if kind == 1 => "s", b"MGEF" => "e",
        b"BODY" => match body_kind { Some(1) => "c", Some(2) => "a", _ => "b" },
        b"STAT" | b"ACTI" => if furniture() { "f" } else { "x" },
        b"CONT" => "o",
        _ => "m",
    }
}

struct Record { index: usize, raw: Vec<u8>, fields: Vec<(usize, usize, Key)> }
#[derive(Clone)]
/// `liquid` — модель воды, крови или лавы: её текстуры идут в q
struct Asset { cat: String, source: String, model: bool, liquid: bool }
/// общий ресурс: особые папки (q, u) важнее обычных, текстура магического эффекта (e) уступает модели,
/// иначе — первая по алфавиту
fn prefer_category(asset: &mut Asset, cat: &str) {
    let rank = |c: &str| match c { "q" | "u" => 0, "e" => 2, _ => 1 };
    if (rank(cat), cat) < (rank(&asset.cat), asset.cat.as_str()) {
        asset.cat = cat.into();
    }
}

/// `issues` — что не прочиталось и останется как есть; `found` — текстуры, найденные в другой папке мода,
/// (строка отчёта), `direct` — их пути, если сам найденный файл переносить не нужно
#[derive(Default)]
struct Scan { records: Vec<Record>, assets: BTreeMap<Key, Asset>, aliases: BTreeMap<Key, Key>, issues: Vec<String>, found: Vec<String>, direct: BTreeMap<Key, String> }

fn take_records(file: &PluginFile) -> Scan {
    let mut out = Scan::default();
    for (i, rec) in file.recs.iter().enumerate() {
        if rec.deleted() || rec.hidden || rec.state == State::Deleted { continue; }
        let raw = file.raw(i);
        let mut fields = vec![];
        let subs = super::render::subs(raw);
        let body_kind = subs.iter().find(|(t, _)| t == b"BYDT").and_then(|(_, b)| b.get(3)).copied();
        for (tag, data) in subs {
            let kind = match (&rec.tag, &tag) {
                (b"MGEF", b"PTEX") => 2,
                (_, b"MODL") if matches!(&rec.tag, b"ACTI"|b"ALCH"|b"APPA"|b"ARMO"|b"BODY"|b"BOOK"|b"CLOT"|b"CONT"|b"CREA"|b"DOOR"|b"INGR"|b"LIGH"|b"LOCK"|b"MISC"|b"NPC_"|b"PROB"|b"REPA"|b"STAT"|b"WEAP") => 0,
                (_, b"ITEX") if matches!(&rec.tag, b"APPA"|b"ARMO"|b"BOOK"|b"CLOT"|b"INGR"|b"LIGH"|b"LOCK"|b"MGEF"|b"MISC"|b"PROB"|b"REPA"|b"WEAP") => 1,
                _ => continue,
            };
            let path = super::render::text(file.enc, data);
            if path.is_empty() { continue; }
            let path = match relative(&path) { Ok(path) => path, Err(e) => { out.issues.push(format!("{}: {e}", rec.id)); continue; } };
            let prefix_len = KINDS[kind].len() + 1;
            let path = if path.get(..prefix_len).is_some_and(|s| s.ends_with('\\') && s[..s.len() - 1].eq_ignore_ascii_case(KINDS[kind])) {
                path[prefix_len..].to_owned()
            } else { path };
            let special = special_category(&rec.tag, &rec.id, &path, kind);
            let key = (kind, path.to_lowercase());
            let start = data.as_ptr() as usize - raw.as_ptr() as usize;
            fields.push((start, data.len(), key.clone()));
            if in_standard_folder(kind, &path, special) { continue; }
            let cat = special.unwrap_or_else(|| category(&rec.tag, &rec.id, &path, body_kind, kind));
            out.assets.entry(key)
                .and_modify(|asset| prefer_category(asset, cat))
                .and_modify(|asset| asset.liquid |= kind == 0 && is_liquid(&words(&rec.id), &words(&path)))
                .or_insert_with(|| Asset { cat: cat.into(), model: kind == 0, liquid: kind == 0 && is_liquid(&words(&rec.id), &words(&path)), source: path });
        }
        if !fields.is_empty() { out.records.push(Record { index: i, raw: raw.to_vec(), fields }); }
    }
    for record in &mut out.records {
        record.fields.retain(|(_, _, key)| out.assets.contains_key(key));
    }
    out.records.retain(|record| !record.fields.is_empty());
    out
}

// Record exact byte ranges of external texture strings. Preserve the rest of the
// mesh, including block order, unreferenced blocks and any trailing data.
pub(super) fn nif_fields(bytes: &[u8]) -> Result<Vec<(usize, usize, String)>, String> {
    super::nifview::guard(|| {
        if bytes.get(..40) != Some(&NiStream::HEADER) { return Err("Unsupported NIF header".into()); }
        let mut reader = Reader::new(bytes);
        reader.cursor.set_position(40);
        let io = |e: std::io::Error| e.to_string();
        let version: u32 = reader.load().map_err(io)?;
        if version != NiStream::VERSION { return Err("Unsupported NIF version".into()); }
        let n: u32 = reader.load().map_err(io)?;
        if n as usize > bytes.len() / 8 { return Err("Invalid NIF block count".into()); }
        let mut out = vec![];
        for index in 0..n {
            let start = reader.cursor.position() as usize;
            // Legacy NetImmerse blocks can occur in an otherwise 4.0.0.2 file.
            let length = |p: usize| -> Result<usize, String> {
                Ok(u32::from_le_bytes(bytes.get(p..p+4).ok_or("Short NIF field")?.try_into().unwrap()) as usize)
            };
            let ty_end = start + 4 + length(start)?;
            let ty = bytes.get(start+4..ty_end).ok_or("Short NIF block type")?;
            match ty {
                b"NiTextureProperty" => {
                    let end = ty_end + 4 + length(ty_end)? + 8 + 2 + 4;
                    if end > bytes.len() { return Err("Short NiTextureProperty".into()); }
                    reader.cursor.set_position(end as u64);
                    continue;
                }
                b"NiImage" => {
                    let flag = *bytes.get(ty_end).ok_or("Short NiImage")?;
                    let p = ty_end + 1;
                    let (len, end) = if flag == 0 { (0, p + 4 + 8) } else {
                        let len = length(p)?;
                        (len, p + 4 + len + 8)
                    };
                    if end > bytes.len() { return Err("Short NiImage payload".into()); }
                    if len > 0 {
                        let field = &bytes[p+4..p+4+len];
                        let end = field.iter().position(|&v| v == 0).unwrap_or(len);
                        let path = encoding_rs::WINDOWS_1252.decode(&field[..end]).0.into_owned();
                        if !path.is_empty() { out.push((p, len, path)); }
                    }
                    reader.cursor.set_position(end as u64);
                    continue;
                }
                _ => (),
            }
            let block: NiType = reader.load().map_err(|e| {
                let ty = bytes.get(start..start+4).and_then(|b| {
                    let n = u32::from_le_bytes(b.try_into().ok()?) as usize;
                    bytes.get(start+4..start+4+n.min(80))
                }).unwrap_or_default();
                format!("block {index} ({}) at {start}, read stopped at {}: {e}", String::from_utf8_lossy(ty).escape_default(), reader.cursor.position())
            })?;
            let stop = reader.cursor.position() as usize;
            if let NiType::NiSourceTexture(src) = block {
                if let TextureSource::External(path) = src.source {
                    let u32_at = |p: usize| -> Result<usize, String> {
                        Ok(u32::from_le_bytes(bytes.get(p..p+4).ok_or("Short NIF texture field")?.try_into().unwrap()) as usize)
                    };
                    let name = start + 4 + u32_at(start)?;
                    let length_pos = name + 4 + u32_at(name)? + 8 + 1;
                    let len = u32_at(length_pos)?;
                    if length_pos + 4 + len > stop { return Err("Short NIF texture path".into()); }
                    if !path.is_empty() { out.push((length_pos, len, path)); }
                }
            }
        }
        let roots: u32 = reader.load().map_err(io)?;
        if roots as usize > bytes.len().saturating_sub(reader.cursor.position() as usize) / 4 { return Err("Invalid NIF roots".into()); }
        Ok(out)
    })
}
pub(super) fn texture_rel(path: &str) -> Result<String, String> {
    let path = path.replace('/', "\\");
    let lower = path.to_ascii_lowercase();
    let rel = if let Some(i) = lower.rfind("\\textures\\") { &path[i+10..] }
        else if lower.starts_with("textures\\") { &path[9..] } else { &path };
    relative(rel)
}
fn read(assets: &mut Assets, kind: usize, rel: &str) -> Option<(String, Vec<u8>)> {
    variants(kind, rel).find_map(|candidate| assets.read(KINDS[kind], &candidate).map(|b| (candidate, b)))
}
fn prog(tx: &mpsc::Sender<Event>, stage: usize, n: usize, total: usize) {
    if n == 0 || n == total || n % 16 == 0 { let _ = tx.send(Event::Progress(stage, if n == total { 1.0 } else { n as f32 / total as f32 })); }
}
/// Все файлы текстур на диске по имени без расширения.
fn texture_names(roots: &[PathBuf]) -> BTreeMap<String, Vec<String>> {
    let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for root in roots {
        let mut stack = vec![(root.join(KINDS[2]), String::new())];
        while let Some((dir, rel)) = stack.pop() {
            for entry in fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok) {
                let Ok(kind) = entry.file_type() else { continue };
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = if rel.is_empty() { name.clone() } else { format!("{rel}\\{name}") };
                if kind.is_dir() { stack.push((entry.path(), path)); }
                else if let Some((stem, ext)) = name.rsplit_once('.') {
                    if ["dds", "tga", "bmp"].iter().any(|e| ext.eq_ignore_ascii_case(e)) { names.entry(stem.to_lowercase()).or_default().push(path); }
                }
            }
        }
    }
    names
}
/// содержимое модели без путей текстур: у разложенной копии отличаются только они
fn without_textures(mut bytes: Vec<u8>) -> Option<Vec<u8>> {
    for (p, len, _) in nif_fields(&bytes).ok()?.into_iter().rev() { bytes.drain(p..p + 4 + len); }
    Some(bytes)
}
/// Прежние места файлов, которыми плагин уже пользуется из новых папок: то же имя (или имя без добавленного
/// номера) и то же содержимое. Пути со своей папкой (Meshes\…), строчными буквами. Кто ещё ими пользуется, решает вызывающий.
pub(super) fn former_files(root: &Path, plugin: &Path) -> Result<HashSet<String>, String> {
    let file = PluginFile::open(&plugin.to_string_lossy(), None)?;
    // всё, что лежит на диске: точный путь и список путей по имени
    let mut disk: BTreeMap<Key, u64> = BTreeMap::new();
    let mut names: BTreeMap<Key, Vec<String>> = BTreeMap::new();
    for (kind, dir) in KINDS.iter().enumerate() {
        let base = root.join(dir);
        super::rescleanup::walk(&base, |p, m| {
            let rel = super::rescleanup::relative(&base, &p).to_lowercase();
            names.entry((kind, rel.rsplit('\\').next().unwrap_or(&rel).to_owned())).or_default().push(rel.clone());
            disk.insert((kind, rel), m.len());
        }, &mut vec![]);
    }
    let read = |kind: usize, rel: &str| fs::read(root.join(KINDS[kind]).join(rel)).ok();
    let find = |kind: usize, rel: &str| variants(kind, rel).map(|v| v.to_lowercase()).find(|v| disk.contains_key(&(kind, v.clone())));
    let mut current: std::collections::BTreeSet<Key> = Default::default();
    for (i, rec) in file.recs.iter().enumerate() {
        if rec.deleted() || rec.state == State::Deleted { continue; }
        for (tag, data) in super::render::subs(file.raw(i)) {
            let Some(kind) = super::rescleanup::record_asset_kind(&rec.tag, &tag).filter(|&k| k < 3) else { continue };
            let path = super::render::text(file.enc, data).replace('/', "\\").to_lowercase();
            let prefix = format!("{}\\", KINDS[kind].to_lowercase());
            let rel = path.strip_prefix(&prefix).unwrap_or(&path);
            let parts = if kind == 0 { family(rel) } else { vec![rel.to_owned()] };
            for rel in parts { if let Some(found) = find(kind, &rel) { current.insert((kind, found)); } }
        }
    }
    let models: Vec<String> = current.iter().filter(|k| k.0 == 0 && k.1.ends_with(".nif")).map(|k| k.1.clone()).collect();
    for model in models {
        let Some(fields) = read(0, &model).and_then(|b| nif_fields(&b).ok()) else { continue };
        for (_, _, path) in fields {
            if let Some(found) = texture_rel(&path).ok().and_then(|rel| find(2, &rel)) { current.insert((2, found)); }
        }
    }
    let mut out = HashSet::new();
    for (kind, rel) in &current {
        let name = rel.rsplit('\\').next().unwrap_or(rel);
        // раскладка дописывает к занятому имени номер от 2: name.dds → name2.dds
        let mut wanted = vec![name.to_owned()];
        if let Some((stem, ext)) = name.rsplit_once('.') {
            for cut in 1..=5 {
                let Some((head, number)) = stem.len().checked_sub(cut).and_then(|at| stem.split_at_checked(at)) else { break };
                if head.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) { break; }
                if !number.starts_with('0') && number != "1" { wanted.push(format!("{head}.{ext}")); }
            }
        }
        let nif = name.ends_with(".nif");
        let mut content = None;
        for old in wanted.iter().filter_map(|n| names.get(&(*kind, n.clone()))).flatten() {
            let key = (*kind, old.clone());
            if current.contains(&key) || (!nif && disk.get(&key) != disk.get(&(*kind, rel.clone()))) { continue; }
            let load = |rel: &str| read(*kind, rel).and_then(|b| if nif { without_textures(b) } else { Some(b) });
            let mine = content.get_or_insert_with(|| load(rel));
            if mine.is_some() && load(old) == *mine { out.insert(format!("{}\\{old}", KINDS[*kind].to_lowercase())); }
        }
    }
    Ok(out)
}
/// Файл с тем же именем в той же папке мода (первая папка пути совпадает). Если подходят несколько
/// одинаково близких, не угадываем.
fn moved_texture(names: &BTreeMap<String, Vec<String>>, rel: &str) -> Option<String> {
    let (dir, name) = rel.rsplit_once('\\')?;
    let near = |path: &str| path.split('\\').zip(dir.split('\\')).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count();
    let list = names.get(&name.rsplit_once('.').map_or(name, |x| x.0).to_lowercase())?;
    let best = list.iter().map(|p| near(p)).max().filter(|&n| n > 0)?;
    let mut fit = list.iter().filter(|p| near(p) == best);
    let first = fit.next()?;
    fit.next().is_none().then(|| first.clone())
}
fn scan_more(root: PathBuf, mut scan: Scan, tx: &mpsc::Sender<Event>) -> Scan {
    let vanilla_set: HashSet<_> = vanilla_paths().lines().collect();
    let mut reader = Assets::new(root);
    let mut resources = BTreeMap::new();
    let total = scan.assets.len();
    for (i, (key, mut asset)) in std::mem::take(&mut scan.assets).into_iter().enumerate() {
        prog(tx, 0, i, total);
        if vanilla(&vanilla_set, key.0, &asset.source) { continue; }
        let Some((source, _)) = read(&mut reader, key.0, &asset.source) else {
            scan.issues.push(format!("{}\\{}", KINDS[key.0], asset.source)); continue;
        };
        if vanilla(&vanilla_set, key.0, &source) { continue; }
        asset.source = source;
        resources.insert(key, asset);
    }
    prog(tx, 0, total, total);
    let models: Vec<_> = resources.iter().filter(|(_, a)| a.model).map(|(k, a)| (k.clone(), a.clone())).collect();
    let mut names = None;
    let mut moved: BTreeMap<Key, String> = BTreeMap::new();
    for (i, (model_key, asset)) in models.iter().enumerate() {
        prog(tx, 1, i, models.len());
        let mut textures = vec![];
        let mut broken = false;
        for model in family(&asset.source).into_iter().filter(|name| name.to_ascii_lowercase().ends_with(".nif")) {
            let Some((_, bytes)) = read(&mut reader, 0, &model) else { continue };
            match nif_fields(&bytes) {
                Ok(list) => textures.extend(list.into_iter().map(|(_, _, path)| (model.clone(), path))),
                Err(e) => { scan.issues.push(format!("{model}: {e}")); broken = true; }
            }
        }
        // в такой модели нельзя поправить пути текстур: она остаётся на месте
        if broken { resources.remove(model_key); continue; }
        for (model, path) in textures {
            let rel = match texture_rel(&path) { Ok(rel) => rel, Err(e) => { scan.issues.push(format!("{model}: {e}")); continue; } };
            let special = special_category(b"MGEF", "", &rel, 2);
            if in_standard_folder(2, &rel, special) || vanilla(&vanilla_set, 2, &rel) { continue; }
            let category = special.unwrap_or(if asset.liquid { "q" } else { &asset.cat });
            let key = (2, rel.to_lowercase());
            if let Some(source) = moved.get(&key) { scan.found.push(format!("{model}: {path} -> Textures\\{source}")); }
            if let Some(texture) = resources.get_mut(&key) {
                prefer_category(texture, category);
                continue;
            }
            if scan.direct.contains_key(&key) { continue; }
            if let Some((source, _)) = read(&mut reader, 2, &rel) {
                if vanilla(&vanilla_set, 2, &source) { continue; }
                resources.insert(key, Asset { source, cat: category.into(), model: false, liquid: false });
                continue;
            }
            let names = names.get_or_insert_with(|| texture_names(&reader.roots()));
            let Some(source) = moved_texture(names, &rel) else { scan.issues.push(format!("{model}: {path}")); continue; };
            scan.found.push(format!("{model}: {path} -> Textures\\{source}"));
            moved.insert(key.clone(), source.clone());
            if in_standard_folder(2, &source, special) || vanilla(&vanilla_set, 2, &source) { scan.direct.insert(key, source); }
            else { resources.insert(key, Asset { source, cat: category.into(), model: false, liquid: false }); }
        }
    }
    prog(tx, 1, models.len(), models.len());
    for (key, asset) in resources {
        let canonical = if key.0 == 2 { (2, asset.source.to_lowercase()) } else { key.clone() };
        if key != canonical { scan.aliases.insert(key, canonical.clone()); }
        scan.assets.entry(canonical)
            .and_modify(|existing| prefer_category(existing, &asset.cat))
            .or_insert(asset);
    }
    scan.issues.sort();
    scan.issues.dedup();
    scan.found.sort();
    scan.found.dedup();
    scan
}

pub(super) fn family(path: &str) -> Vec<String> {
    let (dir, name) = path.rsplit_once('\\').map_or(("", path), |(d, n)| (d, n));
    let qualified = |name: String| if dir.is_empty() { name } else { format!("{dir}\\{name}") };
    let Some((stem, ext)) = name.rsplit_once('.') else { return vec![path.into()] };
    if !ext.eq_ignore_ascii_case("nif") { return vec![path.into()]; }
    let mut result = vec![path.into(), qualified(format!("{stem}.kf"))];
    if !stem.starts_with(['x', 'X']) {
        result.push(qualified(format!("x{stem}.nif")));
        result.push(qualified(format!("x{stem}.kf")));
    }
    result
}
#[derive(Clone)]
struct Plan { paths: BTreeMap<Key, String>, aliases: BTreeMap<Key, Key>, rows: Vec<(Key, String)>, numbered: Vec<(Key, String)>, reused: Vec<(Key, String)>, direct: BTreeMap<Key, String>, errors: Vec<(Key, String)> }
fn plan(scan: &Scan, root: &Path, prefix: &str, names: &BTreeMap<Key, String>, enc: &'static encoding_rs::Encoding) -> Plan {
    let mut out = Plan { paths: BTreeMap::new(), aliases: scan.aliases.clone(), rows: vec![], numbered: vec![], reused: vec![], direct: scan.direct.clone(), errors: vec![] };
    let mut occupied = HashSet::new();
    let mut planned: BTreeMap<(usize, String), String> = BTreeMap::new();
    let vanilla_set: HashSet<_> = vanilla_paths().lines().collect();
    // Index each actual destination directory once, including directories used only
    // for collision checks. A missing candidate should never scan its siblings.
    let mut disk: BTreeMap<(usize, String), HashSet<String>> = BTreeMap::new();
    let mut archives = Assets::new(root.parent().unwrap_or(root).to_path_buf());
    for (key, asset) in &scan.assets {
        let name = names.get(key).map(String::as_str).unwrap_or_else(|| asset.source.rsplit('\\').next().unwrap());
        let cat = if prefix.is_empty() { asset.cat.clone() } else { format!("{prefix}\\{}", asset.cat) };
        let prefix_path = |name| format!("{cat}\\{name}");
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
        let orig_ext = asset.source.rsplit_once('.').map_or("", |x| x.1);
        if !valid_name(name) || !ext.eq_ignore_ascii_case(orig_ext) {
            out.errors.push((key.clone(), tr("Укажи имя файла с исходным расширением.", "Enter a filename with the original extension.").into())); continue;
        }
        let mut found = false;
        let source_family = if key.0 == 0 { family(&asset.source) } else { vec![asset.source.clone()] };
        for number in 1..=10_000 {
            let filename = if number == 1 { name.to_string() } else if ext.is_empty() { format!("{stem}{number}") } else { format!("{stem}{number}.{ext}") };
            let target = prefix_path(filename);
            let (bytes, _, lossy) = enc.encode(&target);
            if key.0 == 2 && (lossy || encoding_rs::WINDOWS_1252.encode(&target).2) {
                out.errors.push((key.clone(), format!("{}: {target}", tr("Имя не поддерживается кодировкой ресурсов", "Filename is not representable in the resource encoding")))); break;
            }
            if key.0 < 2 && (lossy || target.chars().count() > 31 || bytes.len() > 31) {
                out.errors.push((key.clone(), format!("{}: {target}", tr("До 31 символа, без Meshes или Icons", "Up to 31 characters, excluding Meshes or Icons")))); break;
            }
            let target_family = if key.0 == 0 { family(&target) } else { vec![target.clone()] };
            if target_family.len() != source_family.len() {
                out.errors.push((key.clone(), tr("При переименовании модели сохрани начальную букву x, если она была, и не добавляй её без необходимости.", "Keep the model's original x-prefix convention when renaming.").into())); break;
            }
            // An existing model can stay in place only if its whole family stays in place and no texture is relocated.
            let allow_self = key.0 != 0 || !scan.assets.keys().any(|k| k.0 == 2);
            let entries = disk.entry((key.0, cat.to_lowercase())).or_insert_with(|| {
                let base = root.join(KINDS[key.0]);
                let dir = assets::find_loose(&base, &cat).unwrap_or_else(|| base.join(&cat));
                fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().to_lowercase()).collect()
            });
            let clashes = target_family.iter().zip(&source_family).any(|(to, from)| {
                let self_path = allow_self && to.eq_ignore_ascii_case(from);
                variants(key.0, to).any(|v| occupied.contains(&(key.0, v.to_lowercase()))) || (!self_path &&
                    (variants(key.0, to).any(|v|
                        vanilla(&vanilla_set, key.0, &v) || entries.contains(&v.rsplit('\\').next().unwrap().to_lowercase()) || archives.contains_archive(KINDS[key.0], &v))))
            });
            if clashes {
                // то же самое содержимое уже лежит (или ляжет) под этим именем: вторая копия не нужна
                let same = key.0 != 0 && !vanilla(&vanilla_set, key.0, &target) && {
                    let there = match planned.get(&(key.0, target.to_lowercase())) {
                        Some(source) => archives.read(KINDS[key.0], source),
                        None => assets::find_loose(&root.join(KINDS[key.0]), &target).and_then(|p| fs::read(p).ok()),
                    };
                    there.is_some() && there == archives.read(KINDS[key.0], &asset.source)
                };
                if !same { continue; }
                out.reused.push((key.clone(), target.clone()));
                out.rows.push((key.clone(), target.clone()));
                out.paths.insert(key.clone(), target);
                found = true;
                break;
            }
            planned.insert((key.0, target.to_lowercase()), asset.source.clone());
            for p in target_family { for v in variants(key.0, &p) { occupied.insert((key.0, v.to_lowercase())); } }
            if number > 1 { out.numbered.push((key.clone(), target.clone())); }
            out.rows.push((key.clone(), target.clone()));
            out.paths.insert(key.clone(), target);
            found = true;
            break;
        }
        if !found && !out.errors.iter().any(|(k, _)| k == key) {
            out.errors.push((key.clone(), tr("Нет свободного имени.", "No free filename.").into()));
        }
    }
    out
}

impl Plan {
    fn destination(&self, key: &Key) -> Option<&String> {
        self.paths.get(self.aliases.get(key).unwrap_or(key)).or_else(|| self.direct.get(key))
    }
}

pub(super) fn rewrite_nif(
    mut bytes: Vec<u8>,
    fields: Vec<(usize, usize, String)>,
    mut replacement: impl FnMut(&str) -> Result<Option<String>, String>,
) -> Result<Vec<u8>, String> {
    for (p, len, path) in fields.into_iter().rev() {
        let Some(new) = replacement(&path)? else { continue };
        let (data, _, lossy) = encoding_rs::WINDOWS_1252.encode(&new);
        if lossy { return Err(format!("NIF cannot encode: {new}")); }
        let final_nul = bytes[p+4..p+4+len].last() == Some(&0);
        let mut field = ((data.len() + usize::from(final_nul)) as u32).to_le_bytes().to_vec();
        field.extend(data.iter());
        if final_nul { field.push(0); }
        bytes.splice(p..p+4+len, field);
    }
    nif_fields(&bytes)?;
    Ok(bytes)
}

fn patch_nif(bytes: Vec<u8>, plan: &Plan) -> Result<Vec<u8>, String> {
    let fields = nif_fields(&bytes)?;
    rewrite_nif(bytes, fields, |path| {
        let Ok(rel) = texture_rel(path) else { return Ok(None) };
        let key = (2, rel.to_lowercase());
        let Some(new) = plan.destination(&key) else { return Ok(None) };
        if key.1 == new.to_lowercase() { return Ok(None); }
        let lower = path.to_ascii_lowercase();
        Ok(Some(if lower.starts_with("textures\\") || lower.starts_with("textures/") {
            format!("Textures\\{new}")
        } else { new.clone() }))
    })
}
fn record_changes(scan: &Scan, plan: &Plan, enc: &'static encoding_rs::Encoding) -> Changes {
    let mut changes = vec![];
    for rec in &scan.records {
        let mut raw = rec.raw.clone();
        for (p, len, key) in rec.fields.iter().rev() {
            let Some(to) = plan.destination(key) else { continue };
            if to.to_lowercase() == key.1 { continue; }
            let (data, _, _) = enc.encode(to);
            let null = raw[*p..*p+*len].last() == Some(&0);
            let mut patch = ((data.len() + usize::from(null)) as u32).to_le_bytes().to_vec();
            patch.extend(data.iter());
            if null { patch.push(0); }
            raw.splice(p-4..p+len, patch);
        }
        let size = (raw.len() - 16) as u32;
        raw[4..8].copy_from_slice(&size.to_le_bytes());
        if raw != rec.raw { changes.push((rec.index, rec.raw.clone(), raw)); }
    }
    changes
}
fn output_path(root: &Path, kind: usize, to: &str) -> Result<PathBuf, String> {
    let mut dir = root.to_path_buf();
    for part in std::iter::once(KINDS[kind]).chain(to.split('\\').take(to.matches('\\').count())) {
        dir.push(part);
        match fs::symlink_metadata(&dir) {
            Ok(m) if !m.is_dir() || m.file_type().is_symlink() => return Err(format!("Invalid destination directory: {}", dir.display())),
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?,
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
        if !dir.canonicalize().is_ok_and(|p| p.starts_with(root)) { return Err(format!("Destination outside Data Files: {}", dir.display())); }
    }
    Ok(dir.join(to.rsplit('\\').next().unwrap()))
}
struct Written(Vec<PathBuf>);
impl Drop for Written {
    fn drop(&mut self) { for path in &self.0 { let _ = fs::remove_file(path); } }
}
fn apply(game: PathBuf, scan: &Scan, plan: &Plan, tx: &mpsc::Sender<Event>) -> Result<Written, String> {
    let mut assets = Assets::new(game);
    let root = assets.data_dir().canonicalize().map_err(|e| e.to_string())?;
    let mut written = Written(vec![]);
    let total = plan.paths.len();
    for (i, (key, to)) in plan.paths.iter().enumerate() {
        prog(tx, 2, i, total);
        if plan.reused.iter().any(|(k, _)| k == key) { continue; }
        let a = &scan.assets[key];
        let (froms, tos) = if a.model { (family(&a.source), family(to)) } else { (vec![a.source.clone()], vec![to.clone()]) };
        for (index, (from, to)) in froms.into_iter().zip(tos).enumerate() {
            if from.eq_ignore_ascii_case(&to) { continue; }
            let Some(data) = assets.read(KINDS[key.0], &from) else {
                if index == 0 { return Err(format!("Resource disappeared: {from}")); }
                continue;
            };
            let data = if a.model && from.to_ascii_lowercase().ends_with(".nif") { patch_nif(data, plan)? } else { data };
            let path = output_path(&root, key.0, &to)?;
            let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            written.0.push(path);
            file.write_all(&data).and_then(|()| file.sync_all()).map_err(|e| format!("{to}: {e}"))?;
        }
    }
    prog(tx, 2, total, total);
    let n = written.0.len();
    for (i, p) in written.0.iter().enumerate() {
        prog(tx, 3, i, n);
        let check = fs::metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
        if !check.is_file() || check.len() == 0 { return Err(format!("Invalid output: {}", p.display())); }
    }
    prog(tx, 3, n, n);
    Ok(written)
}

enum Event { Progress(usize, f32), Scanned(Arc<Scan>), Planned(u64, Plan), Applied(Arc<Scan>, Changes, Result<Written, String>) }
#[derive(Default)]
pub struct LayoutWin {
    mode: usize, custom: String, scan: Option<Arc<Scan>>, plan: Option<Plan>, names: BTreeMap<Key, String>,
    rx: Option<mpsc::Receiver<Event>>, progress: [f32; 4], file: String, gen: u64, msg: String, done: bool, result_tab: usize,
    plan_rx: Option<mpsc::Receiver<Event>>, revision: u64, plan_after: Option<std::time::Instant>,
}

impl App {
    pub(super) fn layout_dialog(&mut self, ui: &mut Ui, w: &mut LayoutWin) -> bool {
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 7.0);
        ui.spacing_mut().button_padding = egui::vec2(12.0, 5.0);
        egui::Frame::new().inner_margin(12).show(ui, |ui| self.layout_content(ui, w)).inner
    }

    fn layout_content(&mut self, ui: &mut Ui, w: &mut LayoutWin) -> bool {
        let active = self.active.filter(|_| !self.new_plugin);
        let mut finished = None;
        if let Some(rx) = &w.rx {
            loop {
                match rx.try_recv() {
                    Ok(Event::Progress(s, p)) => w.progress[s] = p,
                    Ok(event) => { finished = Some(event); break; }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(_) => { w.msg = tr("Задача прервана.", "Task interrupted.").into(); w.rx = None; break; }
                }
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
        let current = active.filter(|&a| self.files[a].path == w.file && self.gen == w.gen);
        if let Some(event) = finished {
            w.rx = None;
            match event {
                Event::Scanned(scan) => w.scan = Some(scan),
                Event::Applied(scan, changes, Ok(mut written)) => {
                    w.scan = Some(scan);
                    if let Some(a) = current.filter(|&a| changes.iter().all(|(ri, old, _)| self.files[a].recs.get(*ri).is_some_and(|r| !r.deleted() && !r.hidden) && self.files[a].raw(*ri) == old)) {
                        let group = self.undo_group;
                        self.undo_group = self.new_undo_group();
                        for (ri, _, data) in changes {
                            self.push_undo(a, ri);
                            let rec = &mut self.files[a].recs[ri];
                            rec.new_bytes = Some(data);
                            if rec.state == State::Clean { rec.state = State::Modified; }
                            self.files[a].settle(ri);
                        }
                        self.undo_group = group;
                        let count = written.0.len();
                        written.0.clear();
                        self.close_rec_dlgs();
                        self.rebuild();
                        self.assets = Assets::with_paths(self.assets.game.clone(), self.assets.paths.clone());
                        if let Some((f, r)) = self.r3.cell { self.r3_load_cell(f, r); }
                        w.done = true;
                        w.msg = if super::i18n::is_ru() {
                            format!("Создано файлов: {count}. Сохрани плагин (Ctrl+S), затем нажми «Старые файлы», чтобы убрать их со старых мест.")
                        } else { format!("Files created: {count}. Save the plugin (Ctrl+S), then click Old Files to clear the old locations.") };
                        self.log(w.msg.clone());
                    } else { w.msg = tr("Активный плагин изменился. Копии отменены.", "The active plugin changed. Copies rolled back.").into(); }
                }
                Event::Applied(scan, _, Err(e)) => { w.scan = Some(scan); w.plan = None; w.msg = e; },
                Event::Progress(..) | Event::Planned(..) => unreachable!(),
            }
        }
        ui.heading(tr("Раскладка ресурсов", "Organize Resources"));
        ui.label(tr("Разложи ресурсы из сторонних папок: файлы копируются в новые, а старые потом уходят в резерв кнопкой «Старые файлы».", "Organize resources from nonstandard folders: files are copied to new ones, then Old Files moves the originals to backup."));
        ui.add_space(5.0);
        let idle = w.rx.is_none();
        let mut changed = false;
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr("Активный плагин:", "Active plugin:"));
                ui.label(active.map(|a| self.files[a].name()).unwrap_or_else(|| tr("Плагин не выбран", "No plugin selected").into()));
            });
            ui.add_space(3.0);
            ui.add_enabled_ui(idle, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(tr("Куда раскладывать:", "Destination:"));
                    changed |= ui.radio_value(&mut w.mode, 0, tr("Штатные папки", "Standard folders")).on_hover_text(r"a\, c\, w\").changed();
                    changed |= ui.radio_value(&mut w.mode, 1, tr("Папки в MFR", "Folders under MFR")).on_hover_text(r"MFR\a\, MFR\c\, MFR\w\").changed();
                    changed |= ui.radio_value(&mut w.mode, 2, tr("Свой каталог", "Custom folder")).changed();
                    if w.mode == 2 { changed |= ui.add(egui::TextEdit::singleline(&mut w.custom).char_limit(4).hint_text("Abcd").desired_width(90.0)).changed(); }
                });
            });
        });
        let prefix = match w.mode { 0 => "", 1 => "MFR", _ => w.custom.as_str() }.to_owned();
        let valid = w.mode != 2 || (valid_name(&prefix) && prefix.chars().count() <= 4);
        if !valid { ui.label(tr("Укажи имя каталога длиной от 1 до 4 символов.", "Enter a folder name of 1 to 4 characters.")); }
        if ui.add_enabled(idle && active.is_some(), egui::Button::new(tr("Проверить ресурсы", "Scan Resources"))).clicked() {
            let a = active.unwrap();
            let scan = take_records(&self.files[a]);
            w.scan = None; w.plan = None; w.plan_rx = None; w.plan_after = None; w.result_tab = 0; w.msg.clear(); w.names.clear(); w.done = false; w.progress = [0.; 4];
            w.file = self.files[a].path.clone(); w.gen = self.gen;
            let game = self.assets.game.clone();
            let (tx, rx) = mpsc::channel();
            w.rx = Some(rx);
            std::thread::spawn(move || { let scan = scan_more(game, scan, &tx); let _ = tx.send(Event::Scanned(Arc::new(scan))); });
        }
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong(tr("Этапы работы", "Progress"));
            let bar_width = (ui.available_width() - 240.0).clamp(36.0, 440.0);
            egui::Grid::new("layout_progress").num_columns(3).spacing([14.0, 5.0]).show(ui, |ui| {
                for (i, caption) in [tr("Записи и файлы", "Records and files"), tr("Текстуры моделей", "Model textures"), tr("Размещение файлов", "Copy files"), tr("Проверка результата", "Verify output")].into_iter().enumerate() {
                    ui.label(caption);
                    ui.add(egui::ProgressBar::new(w.progress[i]).desired_width(bar_width).desired_height(9.0).corner_radius(2));
                    ui.label(if w.progress[i] > 0.0 { format!("{:.0}%", 100.0 * w.progress[i]) } else { "—".into() });
                    ui.end_row();
                }
            });
        });
        ui.add_space(4.0);
        if changed && !w.done {
            w.plan = None;
            w.revision = w.revision.wrapping_add(1);
            w.plan_after = Some(std::time::Instant::now() + std::time::Duration::from_millis(if w.mode == 2 { 300 } else { 0 }));
        }
        if let Some(rx) = &w.plan_rx {
            match rx.try_recv() {
                Ok(Event::Planned(revision, plan)) => {
                    if w.revision == revision { w.plan = Some(plan); w.plan_after = None; }
                    w.plan_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(40)),
                _ => {
                    w.plan_rx = None;
                    w.msg = tr("Не удалось пересчитать план.", "Could not recalculate the plan.").into();
                    w.plan_after = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
                }
            }
        }
        if idle && valid && (w.plan.is_none() || w.plan_after.is_some()) && w.plan_rx.is_none() && !w.done {
            if let (Some(scan), Some(a)) = (&w.scan, current) {
                if let Some(delay) = w.plan_after.and_then(|t| t.checked_duration_since(std::time::Instant::now())) {
                    ui.ctx().request_repaint_after(delay);
                } else {
                    let scan = Arc::clone(scan);
                    let root = self.assets.data_dir();
                    let names = w.names.clone();
                    let enc = self.files[a].enc;
                    let revision = w.revision;
                    let (tx, rx) = mpsc::channel();
                    w.plan_rx = Some(rx);
                    std::thread::spawn(move || { let _ = tx.send(Event::Planned(revision, plan(&scan, &root, &prefix, &names, enc))); });
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
                }
            }
        }
        if w.scan.is_some() && (w.plan.is_none() || w.plan_after.is_some()) && valid && idle && !w.done {
            ui.label(tr("Пересчитываю план раскладки…", "Recalculating planned paths…"));
        }
        if !w.msg.is_empty() { ui.label(&w.msg); }
        let mut rename = false;
        let count = w.plan.as_ref().map_or(0, |p| p.paths.len());
        let errors = w.plan.as_ref().map_or(0, |p| p.errors.len());
        let numbered = w.plan.as_ref().map_or(0, |p| p.numbered.len() + p.reused.len());
        let notes = w.scan.as_ref().map_or(0, |s| s.issues.len() + s.found.len());
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut w.result_tab, 0, format!("{} ({count})", tr("План раскладки", "Planned paths")));
            ui.selectable_value(&mut w.result_tab, 1, format!("{} ({errors})", tr("Нужна правка", "Needs attention")));
            ui.selectable_value(&mut w.result_tab, 2, format!("{} ({numbered})", tr("Занятые имена", "Name collisions")));
            ui.selectable_value(&mut w.result_tab, 3, format!("{} ({notes})", tr("Замечания", "Notes")));
        });
        ui.separator();
        super::widgets::report_panel(ui, |ui| {
            let list_height = (ui.available_height() - 46.0).max(70.0);
            let results = egui::ScrollArea::vertical().id_salt(("layout_results", w.result_tab)).min_scrolled_height(list_height).max_height(list_height)
                .auto_shrink([false, false]);
            let preview = w.plan.as_ref().filter(|p| w.result_tab == 0 && !p.rows.is_empty());
            if let Some(plan) = preview {
                ui.columns(2, |cols| { cols[0].strong(tr("Исходный путь", "Source")); cols[1].strong(tr("Новый путь", "Destination")); });
                let row_height = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
                results.max_height((list_height - row_height).max(40.0)).min_scrolled_height(0.0).show_rows(ui, row_height, plan.rows.len(), |ui, visible| {
                    for ((k, from), to) in &plan.rows[visible] {
                        ui.columns(2, |cols| {
                            let from = format!("{}\\{from}", KINDS[*k]);
                            cols[0].add(egui::Label::new(&from).truncate()).on_hover_text(from);
                            cols[1].add(egui::Label::new(to).truncate()).on_hover_text(to);
                        });
                        ui.add_space(4.0);
                    }
                });
            } else {
                results.show(ui, |ui| {
                    ui.set_width((ui.available_width() - 12.0).max(60.0));
                    if w.scan.is_none() {
                        ui.label(tr("Запусти проверку, чтобы увидеть план раскладки.", "Scan the active plugin to preview the layout."));
                        return;
                    }
                    let scan = w.scan.as_ref().unwrap();
                    match w.result_tab {
                        1 => {
                            if errors == 0 && w.names.is_empty() { ui.label(tr("Ручные исправления не нужны.", "No changes needed.")); }
                            if let Some(plan) = &w.plan {
                                for (key, _) in &plan.errors {
                                    w.names.entry(key.clone()).or_insert_with(|| scan.assets[key].source.rsplit('\\').next().unwrap().into());
                                }
                                for (key, entry) in &mut w.names {
                                    let original = &scan.assets[key].source;
                                    ui.push_id(key, |ui| ui.group(|ui| {
                                        ui.set_width(ui.available_width());
                                        ui.strong(format!("{}\\{original}", KINDS[key.0]));
                                        if let Some((_, err)) = plan.errors.iter().find(|(k, _)| k == key) {
                                            ui.colored_label(ui.visuals().error_fg_color, err);
                                        }
                                        rename |= ui.add(egui::TextEdit::singleline(entry)
                                            .desired_width(340.0).hint_text(tr("Новое имя файла", "New filename"))).changed();
                                    }));
                                }
                            }
                        }
                        2 => {
                            if let Some(plan) = &w.plan {
                                let list = |ui: &mut Ui, rows: &[(Key, String)]| for ((k, from), to) in rows {
                                    ui.label(format!("{0}\\{from}  →  {0}\\{to}", KINDS[*k]));
                                };
                                if !plan.numbered.is_empty() {
                                    ui.strong(tr("Имя занято другим файлом: копия получит номер в конце имени. Ничего делать не нужно.", "The name belongs to a different file, so the copy gets a number at the end. No action needed."));
                                    list(ui, &plan.numbered);
                                }
                                if !plan.reused.is_empty() {
                                    ui.strong(tr("Точно такой же файл уже есть: вторая копия не создаётся, ссылки ведут на него.", "An identical file already exists: no second copy is made and references point to it."));
                                    list(ui, &plan.reused);
                                }
                            }
                            if numbered == 0 { ui.label(tr("Занятых имён нет.", "No name collisions.")); }
                        }
                        3 => {
                            if notes == 0 { ui.label(tr("Замечаний нет.", "No notes.")); }
                            if !scan.found.is_empty() {
                                ui.strong(tr("Текстуры нет по пути из модели, но она есть в соседней папке. В копии модели путь будет исправлен.", "The texture is not at the path stored in the mesh but exists in a nearby folder. The path will be fixed in the copied mesh."));
                                for line in &scan.found { ui.label(line); }
                            }
                            if !scan.issues.is_empty() {
                                ui.strong(tr("Не найдено или не прочитано. Эти ссылки останутся как есть, остальное можно раскладывать.", "Missing or unreadable. These references stay as they are; everything else can be organized."));
                                for issue in &scan.issues { ui.label(issue); }
                            }
                        }
                        _ => {
                            if count == 0 {
                                ui.label(if errors == 0 {
                                    tr("Нет ресурсов для раскладки.", "No resources to organize.")
                                } else { tr("Открой вкладку «Нужна правка».", "See the Needs attention tab.") });
                            }

                        }
                    }
                });
            }
        });
        ui.separator();
        if rename {
            w.revision = w.revision.wrapping_add(1);
            w.plan_after = Some(std::time::Instant::now() + std::time::Duration::from_millis(300));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            // Keep the edit rows visible while typing; the Apply button stays disabled.
        }
        let stale = w.plan_after.is_some() || w.plan_rx.is_some();
        // почему «Применить» недоступна: причина видна рядом с кнопкой
        let blocked: Option<String> = if !idle || (stale && w.scan.is_some()) { Some(tr("Подожди, идёт работа.", "Working, please wait.").into()) }
            else if w.done { Some(tr("Раскладка применена.", "Layout applied.").into()) }
            else if w.scan.is_none() { Some(tr("Сначала нажми «Проверить ресурсы».", "Click Scan Resources first.").into()) }
            else if current.is_none() { Some(tr("Плагин изменился после проверки: нажми «Проверить ресурсы» ещё раз.", "The plugin changed after the scan: click Scan Resources again.").into()) }
            else if !valid { Some(tr("Укажи имя своего каталога.", "Enter a custom folder name.").into()) }
            else if errors > 0 { Some(if super::i18n::is_ru() { format!("Не подходят имена файлов: {errors}. Исправь их на вкладке «Нужна правка».") } else { format!("Unsuitable filenames: {errors}. Fix them on the Needs attention tab.") }) }
            else if count == 0 { Some(tr("Раскладывать нечего.", "Nothing to organize.").into()) }
            else { None };
        let can_apply = blocked.is_none() && w.plan.is_some();
        let mut close = false;
        let unsaved = self.has_unsaved();
        ui.horizontal(|ui| {
            if ui.add_enabled(can_apply, egui::Button::new(tr("Применить раскладку", "Apply Layout"))).on_disabled_hover_text(blocked.as_deref().unwrap_or_default()).clicked() {
                let scan = w.scan.take().unwrap();
                let plan = w.plan.as_ref().unwrap().clone();
                let game = self.assets.game.clone();
                let enc = self.files[current.unwrap()].enc;
                let (tx, rx) = mpsc::channel();
                w.rx = Some(rx);
                std::thread::spawn(move || {
                    let result = apply(game, &scan, &plan, &tx);
                    let changes = record_changes(&scan, &plan, enc);
                    let _ = tx.send(Event::Applied(scan, changes, result));
                });
            }
            let can_save = !stale && w.plan.is_some() && w.scan.is_some();
            if ui.add_enabled(can_save, egui::Button::new(tr("Сохранить план в TXT", "Save Plan as TXT")))
                .on_hover_text(tr("Записать предлагаемые правки в текстовый файл, ничего не меняя", "Write the proposed changes to a text file without changing anything")).clicked() {
                let plugin = current.map(|a| self.files[a].name()).unwrap_or_default();
                let stem: String = plugin.rsplit_once('.').map_or(plugin.as_str(), |x| x.0).chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
                let target = rfd::FileDialog::new().set_title(tr("Сохранить план раскладки", "Save Layout Plan"))
                    .set_directory(super::ui::exe_dir()).set_file_name(format!("MFRCS_layout_{stem}.txt")).add_filter("Text", &["txt"]).save_file();
                if let (Some(path), Some(scan), Some(plan)) = (target, &w.scan, &w.plan) {
                    let prefix = match w.mode { 0 => "", 1 => "MFR", _ => w.custom.as_str() };
                    let text = plan_report(&plugin, prefix, scan, plan);
                    w.msg = match mfrcs::fileio::atomic_write(&path, text.as_bytes(), None) {
                        Ok(_) => format!("{} {}", tr("План сохранён:", "Plan saved:"), path.display()),
                        Err(e) => e.to_string(),
                    };
                }
            }
            if ui.add_enabled(idle && active.is_some() && !unsaved, egui::Button::new(tr("Старые файлы", "Old Files")))
                .on_hover_text(tr("Найти прежние места уже разложенных файлов и убрать их в резерв, если ими никто больше не пользуется", "Find the former locations of organized files and move them to backup if nothing else uses them"))
                .on_disabled_hover_text(tr("Сначала сохрани плагин (Ctrl+S).", "Save the plugin first (Ctrl+S).")).clicked() {
                let plugin = PathBuf::from(&self.files[active.unwrap()].path);
                self.open_tool(super::ui::Kind::ResourceCleanup(Box::new(super::rescleanup::CleanupWin::after_layout(plugin))), "Old Files After Layout…", [960., 710.]);
            }
            close = ui.add_enabled(idle, egui::Button::new(tr("Закрыть", "Close"))).clicked();
            if let Some(why) = &blocked { ui.add(egui::Label::new(why).truncate()).on_hover_text(why); }
        });
        close
    }
}

/// предлагаемые правки раскладки текстом (до применения): что куда переносится, что требует правки, занятые имена
fn plan_report(plugin: &str, prefix: &str, scan: &Scan, plan: &Plan) -> String {
    let mut s = format!("MFRCS — {}: {plugin}\r\n", tr("Раскладка ресурсов", "Organize Resources"));
    let dest = if prefix.is_empty() { tr("штатные папки", "standard folders").to_string() } else { format!("{prefix}\\") };
    s.push_str(&format!("{} {dest}\r\n{} {}\r\n\r\n", tr("Куда раскладывать:", "Destination:"), tr("Файлов к раскладке:", "Files to organize:"), plan.rows.len()));
    for ((k, from), to) in &plan.rows { s.push_str(&format!("{}\\{from}\t->\t{to}\r\n", KINDS[*k])); }
    if !plan.errors.is_empty() {
        s.push_str(&format!("\r\n{}\r\n", tr("Нужна правка:", "Needs attention:")));
        for (key, err) in &plan.errors {
            let source = scan.assets.get(key).map_or("", |a| a.source.as_str());
            s.push_str(&format!("{}\\{source}\t{err}\r\n", KINDS[key.0]));
        }
    }
    for (title, rows) in [
        (tr("Занятые имена (копия получит номер):", "Name collisions (the copy gets a number):"), &plan.numbered),
        (tr("Такой же файл уже есть (копия не создаётся):", "Identical file exists (no copy is made):"), &plan.reused),
    ] {
        if rows.is_empty() { continue; }
        s.push_str(&format!("\r\n{title}\r\n"));
        for ((k, from), to) in rows { s.push_str(&format!("{0}\\{from}\t->\t{0}\\{to}\r\n", KINDS[*k])); }
    }
    for (title, lines) in [
        (tr("Текстура найдена в другой папке, путь в копии модели будет исправлен:", "Texture found in another folder, the path will be fixed in the copied mesh:"), &scan.found),
        (tr("Не найдено или не прочитано, останется как есть:", "Missing or unreadable, left as is:"), &scan.issues),
    ] {
        if lines.is_empty() { continue; }
        s.push_str(&format!("\r\n{title}\r\n"));
        for line in lines { s.push_str(line); s.push_str("\r\n"); }
    }
    s
}


#[cfg(test)]
mod tests {
    use super::*;
    use tes3::nif::{NiSourceTexture, NiObject};

    #[test]
    fn layout_plan_is_saved_as_text_before_applying() {
        let mut scan = Scan { issues: vec!["bad.nif: broken".into()], ..Default::default() };
        let plan = Plan { paths: BTreeMap::new(), aliases: BTreeMap::new(), rows: vec![((0, "x\\hut.nif".into()), "Meshes\\MFR\\a\\hut.nif".into())],
            numbered: vec![((0, "x\\hut_0.nif".into()), "hut_01.nif".into())], reused: vec![], direct: BTreeMap::new(), errors: vec![((1, "y\\big.tga".into()), "too long".into())] };
        scan.assets.clear();
        let s = plan_report("Test Plugin.esp", "MFR", &scan, &plan);
        assert!(s.contains("Test Plugin.esp"));
        assert!(s.contains(&format!("{}\\x\\hut.nif\t->\tMeshes\\MFR\\a\\hut.nif\r\n", KINDS[0])));
        assert!(s.contains("too long") && s.contains("bad.nif: broken") && s.contains("hut_01.nif"));
        assert!(!s.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn layout_rewrites_numbered_nif_and_preserves_existing_files() {
        assert!(in_standard_folder(0, r"a\item.nif", None));
        assert!(in_standard_folder(0, r"mFr\a\item.nif", None));
        assert!(in_standard_folder(2, "new.dds", None));
        assert!(in_standard_folder(2, r"MFR\a\new.dds", None));
        assert!(!in_standard_folder(2, r"external\new.dds", None));
        assert!(!in_standard_folder(0, r"vendor\a\item.nif", None));
        assert!(!in_standard_folder(0, r"MFR\a\vendor\item.nif", None));
        assert_eq!(category(b"STAT", "rock", r"vendor\f\1.nif", None, 0), "x");
        assert_eq!(category(b"STAT", "furn_ash_table_01", r"vendor\1.nif", None, 0), "f");
        assert_eq!(category(b"BOOK", "", "1.nif", None, 0), "m");
        assert_eq!(category(b"MGEF", "", "1.dds", None, 1), "s");
        let temp = std::env::temp_dir().join(format!("mfrcs-layout-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        struct Temp(PathBuf);
        impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
        let _temp = Temp(temp.clone());
        let root = temp.join("Data Files");
        let put = |rel, data: &[u8]| {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        };
        let mut nif = NiStream::new();
        let src = nif.insert(NiSourceTexture { source: TextureSource::External(r"textures\misc\layout_ore.tga".into()), ..Default::default() });
        nif.roots.push(src.cast::<NiObject>());
        let alias = nif.insert(NiSourceTexture { source: TextureSource::External(r"textures\misc\layout_ore.dds".into()), ..Default::default() });
        nif.roots.push(alias.cast::<NiObject>());
        let mut mesh = nif.save_bytes().unwrap();
        mesh.extend(b"TAIL");
        put(r"Meshes\loose\layout_axe.nif", &mesh);
        put(r"Meshes\loose\xlayout_axe.kf", b"KF");
        put(r"Meshes\ABCD\w\layout_axe.nif", b"already here");
        put(r"Meshes\ABCD\w\layout_axe2.nif", b"already here too");
        put(r"Textures\misc\layout_ore.dds", b"ORE");
        put(r"Textures\ABCD\w\layout_ore.dds", b"existing tex");
        let vanilla_icon = vanilla_paths().lines().find_map(|line| line.strip_prefix("icons\\")).unwrap();
        let sub = |tag: &[u8;4], data: &[u8]| [tag.as_slice(), &(data.len() as u32).to_le_bytes(), data].concat();
        let rec = |tag: &[u8;4], data: Vec<u8>| [tag.as_slice(), &(data.len() as u32).to_le_bytes(), &[0;8], &data].concat();
        let esp = [
            rec(b"TES3", sub(b"HEDR", &[0;300])),
            rec(b"WEAP", [sub(b"NAME", b"axe\0"), sub(b"MODL", b"loose\\layout_axe.nif\0"),
                sub(b"ZZZZ", &[1, 2, 3])].concat()),
            rec(b"WEAP", [sub(b"NAME", b"vanilla\0"), sub(b"ITEX", vanilla_icon.as_bytes())].concat()),
        ].concat();
        let plugin = PluginFile::from_bytes("fixture.esp", esp, Some("windows-1251")).unwrap();
        let scan = take_records(&plugin);
        let (tx, _rx) = mpsc::channel();
        let scan = scan_more(temp.clone(), scan, &tx);
        assert!(scan.issues.is_empty(), "{:?}", scan.issues);
        assert_eq!(scan.assets.len(), 2);
        let planned = plan(&scan, &root, "ABCD", &BTreeMap::new(), encoding_rs::WINDOWS_1251);
        assert!(planned.errors.is_empty(), "{:?}", planned.errors);
        assert_eq!(planned.numbered.iter().map(|(_, to)| to.as_str()).collect::<Vec<_>>(), [r"ABCD\w\layout_axe3.nif", r"ABCD\w\layout_ore2.dds"]);
        let changes = record_changes(&scan, &planned, plugin.enc);
        assert_eq!(changes.len(), 1);
        let updated = super::super::render::subs(&changes[0].2);
        assert!(updated.contains(&(*b"MODL", b"ABCD\\w\\layout_axe3.nif\0")));
        assert!(updated.contains(&(*b"ZZZZ", &[1, 2, 3])));
        let output = apply(temp, &scan, &planned, &tx).unwrap();
        let nif_path = root.join(r"Meshes\ABCD\w\layout_axe3.nif");
        let bytes = fs::read(&nif_path).unwrap();
        assert!(bytes.ends_with(b"TAIL"));
        let fields = nif_fields(&bytes).unwrap();
        assert_eq!(fields.len(), 2);
        assert!(fields.iter().all(|(_, _, s)| s == r"Textures\ABCD\w\layout_ore2.dds"));
        assert_eq!(fs::read(root.join(r"Meshes\ABCD\w\xlayout_axe3.kf")).unwrap(), b"KF");
        assert_eq!(fs::read(root.join(r"Meshes\ABCD\w\layout_axe.nif")).unwrap(), b"already here");
        drop(output);
        assert!(!nif_path.exists());
        assert_eq!(fs::read(root.join(r"Meshes\loose\layout_axe.nif")).unwrap(), mesh);
        let mut long = BTreeMap::new();
        long.insert((0, r"loose\layout_axe.nif".into()), "this_filename_exceeds_the_limit.nif".into());
        assert_eq!(plan(&scan, &root, "ABCD", &long, encoding_rs::WINDOWS_1251).errors.len(), 1);

        // A second model (Misc Item) shares the texture with the weapon.
        // The file order puts the weapon first, but m must beat w.
        let misc = r"loose\zz_layout_misc.nif";
        put(r"Meshes\loose\zz_layout_misc.nif", &mesh);
        let mut with_effect = plugin.bytes.to_vec();
        with_effect.extend(rec(b"MGEF", [
            sub(b"INDX", &0u32.to_le_bytes()),
            sub(b"PTEX", b"misc\\layout_ore.tga\0"),
        ].concat()));
        let with_effect = PluginFile::from_bytes("texture-alias.esp", with_effect, Some("windows-1251")).unwrap();
        let mut both = take_records(&with_effect);
        both.assets.insert((0, misc.into()), Asset { cat: "m".into(), source: misc.into(), model: true, liquid: false });
        let both = scan_more(root.parent().unwrap().to_owned(), both, &tx);
        let together = plan(&both, &root, "ABCD", &BTreeMap::new(), plugin.enc);
        assert_eq!(together.paths.keys().filter(|k| k.0 == 2).count(), 1);
        for ext in ["dds", "tga"] {
            assert_eq!(together.destination(&(2, format!(r"misc\layout_ore.{ext}"))).map(String::as_str), Some(r"ABCD\m\layout_ore.dds"));
        }
        let changes = record_changes(&both, &together, with_effect.enc);
        let effect = changes.iter().find(|(_, old, _)| old.starts_with(b"MGEF")).unwrap();
        assert!(super::super::render::subs(&effect.2).contains(&(*b"PTEX", b"ABCD\\m\\layout_ore.dds\0")));

    }

    /// Нечитаемая модель и ненайденная текстура не держат остальную раскладку; одинаковые файлы не дублируются.
    #[test]
    fn layout_applies_around_unreadable_resources() {
        let temp = std::env::temp_dir().join(format!("mfrcs-layout-skip-{}", std::process::id()));
        struct Temp(PathBuf);
        impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
        let _temp = Temp(temp.clone());
        let root = temp.join("Data Files");
        let put = |rel: &str, data: &[u8]| {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        };
        let mut nif = NiStream::new();
        for path in [r"textures\modx\moved_a.dds", r"textures\modx\nowhere.dds", r"textures\modx\one\twin.dds", r"textures\modx\two\twin.dds", r"textures\modx\one\both.dds", r"textures\modx\two\both.dds"] {
            let src = nif.insert(NiSourceTexture { source: TextureSource::External(path.into()), ..Default::default() });
            nif.roots.push(src.cast::<NiObject>());
        }
        put(r"Meshes\modx\good.nif", &nif.save_bytes().unwrap());
        put(r"Meshes\modx\bad.nif", b"not a mesh");
        put(r"Textures\modx\sub\moved_a.dds", b"MOVED");
        put(r"Textures\modx\one\twin.dds", b"TWIN");
        put(r"Textures\modx\two\twin.dds", b"TWIN");
        put(r"Textures\MFR\x\twin.dds", b"TWIN");
        put(r"Textures\modx\one\both.dds", b"BOTH");
        put(r"Textures\modx\two\both.dds", b"BOTH");
        let sub = |tag: &[u8;4], data: &[u8]| [tag.as_slice(), &(data.len() as u32).to_le_bytes(), data].concat();
        let rec = |tag: &[u8;4], data: Vec<u8>| [tag.as_slice(), &(data.len() as u32).to_le_bytes(), &[0;8], &data].concat();
        let stat = |id: &[u8], model: &[u8]| rec(b"STAT", [sub(b"NAME", id), sub(b"MODL", model)].concat());
        let esp = [rec(b"TES3", sub(b"HEDR", &[0;300])), stat(b"good\0", b"modx\\good.nif\0"), stat(b"bad\0", b"modx\\bad.nif\0"),
            stat(b"gone\0", b"modx\\gone.nif\0"), stat(b"odd\0", b"modx\\..\\odd.nif\0")].concat();
        let file = PluginFile::from_bytes("skip.esp", esp, Some("windows-1251")).unwrap();
        let (tx, _rx) = mpsc::channel();
        let scan = scan_more(temp.clone(), take_records(&file), &tx);
        assert_eq!(scan.issues.len(), 4, "{:?}", scan.issues);
        assert_eq!(scan.found.len(), 1, "{:?}", scan.found);
        let planned = plan(&scan, &root, "MFR", &BTreeMap::new(), file.enc);
        assert!(planned.errors.is_empty() && planned.numbered.is_empty(), "{:?} {:?}", planned.errors, planned.numbered);
        assert_eq!(planned.reused.len(), 3, "{:?}", planned.reused);
        let changes = record_changes(&scan, &planned, file.enc);
        assert_eq!(changes.len(), 1);
        let written = apply(temp, &scan, &planned, &tx).unwrap();
        assert_eq!(written.0.len(), 3);
        let fields = nif_fields(&fs::read(root.join(r"Meshes\MFR\x\good.nif")).unwrap()).unwrap();
        let paths: Vec<_> = fields.iter().map(|(_, _, p)| p.as_str()).collect();
        assert_eq!(paths, [r"Textures\MFR\x\moved_a.dds", r"textures\modx\nowhere.dds", r"Textures\MFR\x\twin.dds", r"Textures\MFR\x\twin.dds", r"Textures\MFR\x\both.dds", r"Textures\MFR\x\both.dds"]);
        drop(written);
        assert_eq!(fs::read(root.join(r"Textures\MFR\x\twin.dds")).unwrap(), b"TWIN");
    }

    /// Ручная проверка на настоящем плагине: MFRCS_TEST_GAME и MFRCS_TEST_PLUGIN (имя в Data Files).
    #[test]
    #[ignore = "requires a local plugin and assets"]
    fn plans_local_plugin() {
        let game = PathBuf::from(std::env::var_os("MFRCS_TEST_GAME").unwrap());
        let root = game.join("Data Files");
        let path = root.join(std::env::var_os("MFRCS_TEST_PLUGIN").unwrap());
        let file = PluginFile::open(path.to_str().unwrap(), Some("windows-1251")).unwrap();
        let (tx, _rx) = mpsc::channel();
        let scan = scan_more(game.clone(), take_records(&file), &tx);
        let planned = plan(&scan, &root, "MFR", &BTreeMap::new(), file.enc);
        eprintln!("{}", plan_report("plugin", "MFR", &scan, &planned));
        let written = apply(game, &scan, &planned, &tx).unwrap();
        eprintln!("written {}, records {}", written.0.len(), record_changes(&scan, &planned, file.enc).len());
        for p in &written.0 {
            if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("nif")) { eprintln!("{} {:?}", p.display(), nif_fields(&fs::read(p).unwrap()).unwrap()); }
        }
    }

    #[test]
    fn special_resources_move_out_of_other_standard_categories() {
        for (tag, id, path, kind, expected) in [
            (b"STAT", "", r"o\flora_sugarcane_01.nif", 0, "f"),
            (b"STAT", "PC_m1_Anv_GR_S3_Rug", r"tr\f\tr_furn_com_rug_r03.nif", 0, "u"),
            (b"STAT", "AB_FloraCactus", r"MFR\x\cactus.nif", 0, "f"),
            (b"STAT", "", r"x\furn_tikitorch_out.nif", 0, "l"),
            (b"STAT", "", r"f\furn_chandelier_burnedout.nif", 0, "l"),
            (b"STAT", "", r"MFR\i\drh_braz01_noflame.nif", 0, "l"),
            (b"LIGH", "", r"x\dark_01.nif", 0, "l"),
            (b"STAT", "", r"f\furn_tapestry10.nif", 0, "u"),
            (b"STAT", "", r"f\furn_signbase_01.nif", 0, "u"),
            (b"STAT", "", r"f\furn_banner_hlaalu_01.nif", 0, "u"),
            (b"MGEF", "", r"x\Terrain_LavaPot_03.dds", 2, "q"),
            (b"MGEF", "", "bloodsplat2.dds", 2, "q"),
            (b"MGEF", "", r"MFR\w\water01.dds", 2, "q"),
            (b"MGEF", "", r"MFR\u\water01.dds", 2, "q"),
        ] {
            assert_eq!(special_category(tag, id, path, kind), Some(expected), "{path}");
            assert!(!in_standard_folder(kind, path, Some(expected)), "{path}");
        }
        assert!(in_standard_folder(2, r"MFR\Q\water01.dds", Some("q")));
        // модели воды, крови и лавы — по типу записи; растения со сбором — контейнеры (o)
        assert_eq!(special_category(b"STAT", "", r"x\Terrain_LavaPot_03.nif", 0), None);
        assert_eq!(special_category(b"ACTI", "", r"MFR\x\water_fall.nif", 0), None);
        assert_eq!(special_category(b"CONT", "", r"o\flora_sugarcane_01.nif", 0), None);
        assert_eq!(category(b"CONT", "flora_x", r"o\flora_x.nif", None, 0), "o");
        assert_eq!(category(b"MGEF", "", "fx.dds", None, 2), "e");
        assert!(!in_standard_folder(2, r"MFR\v\fx.dds", None));
        assert!(is_liquid("", &words(r"x\BloodPool01.nif")));
        assert_eq!(special_category(b"ARMO", "", "a_bloodworm_helm.nif", 0), None);
        assert_eq!(special_category(b"MISC", "", "bugdesign.nif", 0), None);
        let mut shared = Asset { cat: "a".into(), source: "bloodsplat.dds".into(), model: false, liquid: false };
        prefer_category(&mut shared, "u");
        prefer_category(&mut shared, "f");
        assert_eq!(shared.cat, "u");
        prefer_category(&mut shared, "q");
        assert_eq!(shared.cat, "q");
    }

    #[test]
    fn shared_paths_use_first_category_independent_of_record_order() {
        let sub = |tag: &[u8;4], data: &[u8]| [tag.as_slice(), &(data.len() as u32).to_le_bytes(), data].concat();
        let rec = |tag: &[u8;4], data: Vec<u8>| [tag.as_slice(), &(data.len() as u32).to_le_bytes(), &[0;8], &data].concat();
        for tags in [[b"STAT", b"DOOR"], [b"DOOR", b"STAT"]] {
            let mut esp = rec(b"TES3", sub(b"HEDR", &[0;300]));
            for tag in tags {
                esp.extend(rec(tag, [
                    sub(b"NAME", b"shared\0"), sub(b"MODL", b"third_party\\shared.nif\0"),
                ].concat()));
            }
            let file = PluginFile::from_bytes("shared.esp", esp, Some("windows-1251")).unwrap();
            let scan = take_records(&file);
            let planned = plan(&scan, Path::new("nonexistent_shared_paths"), "MFR", &BTreeMap::new(), file.enc);
            assert_eq!(planned.rows.len(), 1);
            assert_eq!(planned.rows[0].1, r"MFR\d\shared.nif");
            let changes = record_changes(&scan, &planned, file.enc);
            assert_eq!(changes.len(), 2);
            for (_, _, new) in changes {
                assert!(super::super::render::subs(&new).contains(&(*b"MODL", b"MFR\\d\\shared.nif\0")));
            }
        }
        assert_eq!(category(b"MISC", "misc", "third_party\\mesh.nif", None, 0), "m");
    }

    #[test]
    #[ignore = "requires the local Doors of Oblivion plugin and assets"]
    fn plans_doors_of_oblivion_with_special_categories() {
        let game = PathBuf::from(std::env::var_os("MFRCS_TEST_GAME").unwrap());
        let root = game.join("Data Files");
        let path = root.join("EDIT_The Doors of Oblivion 1.4_RUS.esp");
        let file = PluginFile::open(path.to_str().unwrap(), Some("windows-1251")).unwrap();
        let (tx, _rx) = mpsc::channel();
        let started = std::time::Instant::now();
        let mut scan = scan_more(game, take_records(&file), &tx);
        eprintln!("scan: {:?}, {} candidates, {} unresolved", started.elapsed(), scan.assets.len(), scan.issues.len());
        assert!(scan.issues.is_empty());
        let actual = plan(&scan, &root, "MFR", &BTreeMap::new(), file.enc);
        eprintln!("Actual plugin: {} destinations and {} names requiring review", actual.paths.len(), actual.errors.len());
        scan.assets.clear();
        // Stress the planner against the real destination folders without copying anything.
        for i in 0..4000 {
            let name = format!("organize_stress_{i}.nif");
            let path = format!(r"external\{name}");
            let cat = ["a", "d", "w", "x"][i % 4].to_owned();
            scan.assets.insert((0, path.clone()), Asset { cat, source: path, model: true, liquid: false });
        }
        for prefix in ["", "MFR", "Abcd"] {
            let started = std::time::Instant::now();
            let plan = plan(&scan, &root, prefix, &BTreeMap::new(), file.enc);
            assert_eq!(plan.paths.len(), 4000);
            for ((kind, _), path) in &plan.paths { assert!(*kind == 2 || path.chars().count() <= 31); }
            eprintln!("{prefix:?}: {:?}, {} paths, {} rename entries", started.elapsed(), plan.paths.len(), plan.errors.len());
        }
    }

    #[test]
    #[ignore = "requires local MFR assets"]
    fn parses_actual_mfr_nif_texture_references() {
        let base = PathBuf::from(std::env::var_os("MFRCS_TEST_MESHES").unwrap());
        let path = base.join(r"MFR\o\contain_rock_iron_1.nif");
        let fields = nif_fields(&fs::read(path).unwrap()).unwrap();
        assert!(fields.iter().any(|(_, _, t)| t.to_ascii_lowercase().contains("rock_iron_tx_1_bmp")));
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires local meshes"]
fn inspect_mfr_nif_variants() {
    let root = std::path::PathBuf::from(std::env::var_os("MFRCS_TEST_MESHES").unwrap());
    for rel in [r"MFR\o\xkwama_egg_bomb.nif", r"MFR\r\bonelord_2.nif"] {
        let bytes = if rel.contains("egg_bomb") { include_bytes!("../../tests/fixtures/xkwama_egg_bomb_from_git.nif").to_vec() } else { std::fs::read(root.join(rel)).unwrap() };
        let result = nif_fields(&bytes); eprintln!("{rel}: {result:?}");
        if rel.contains("bonelord") { assert!(result.unwrap().iter().any(|(_,_,s)| s.to_lowercase().contains("bonelord_robe2"))); }
        else { assert!(result.unwrap().iter().any(|(_,_,s)| s.to_lowercase().contains("egg_kwama"))); }
    }
    let intact = include_bytes!("../../tests/fixtures/xkwama_egg_bomb_from_git.nif");
    assert!(nif_fields(&intact[..32756]).is_err(), "truncation must not be accepted");
}