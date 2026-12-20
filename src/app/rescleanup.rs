//! Conservative dependency scan. Only loose files in the primary Data Files can be moved;
//! other data folders, when chosen, are read for references only.
use super::{assets, reslayout, ui::{App, exe_dir}};
use eframe::egui::{self, Ui};
use mfrcs::core::PluginFile;
use std::{collections::{HashMap, HashSet}, fs, io::{Read, Write}, path::{Path, PathBuf}, sync::{Arc, mpsc}, time::SystemTime};
use std::os::windows::fs::MetadataExt;

pub(super) const DIRS: [&str; 5] = ["Meshes", "Icons", "Textures", "BookArt", "Sound"];
pub(super) const AUDIO: &[&str] = &["wav", "mp3", "ogg", "flac", "aac", "m4a", "opus", "aiff", "wma"];
pub(super) const IMAGES: &[&str] = &["dds","tga","bmp","png","jpg","jpeg","gif","tif","tiff","webp","pcx","ico","hdr","ktx","ktx2","exr","psd","rgb","rgba","sgi"];
pub(super) const MODELS: &[&str] = &["nif","kf","osg","osgt","osgb","osgx","ive","dae","obj","fbx","gltf","glb","stl","ply","msh"];
const TEXT: &[&str] = &["lua","omwscripts","cfg","ini","json","toml","yaml","yml","xml","txt","csv","material","osgt","osg","dae","obj","mtl","html","css","fx","glsl","vert","frag","hlsl","shader","jsonc","luae"];
type Key = (usize, String);

fn extra_vanilla_paths() -> &'static str {
    static PATHS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PATHS.get_or_init(|| {
        let mut text = String::new();
        flate2::read::GzDecoder::new(include_bytes!("cleanup_vanilla_extra.gz").as_slice())
            .read_to_string(&mut text).expect("embedded BookArt and Sound catalog");
        text
    })
}
pub(super) fn tr(ru: &'static str, en: &'static str) -> &'static str { if super::i18n::is_ru() { ru } else { en } }
fn ext(p: &Path) -> String { p.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase() }
pub(super) fn reparse(m: &fs::Metadata) -> bool { m.file_attributes() & 0x400 != 0 }
fn norm(s: &str) -> String { s.replace('/', "\\").to_lowercase() }
pub(super) fn relative(root: &Path, p: &Path) -> String { p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('/', "\\") }

pub(super) fn walk(root: &Path, mut visit: impl FnMut(PathBuf, fs::Metadata), issues: &mut Vec<String>) {
    if fs::symlink_metadata(root).is_ok_and(|metadata| reparse(&metadata)) {
        issues.push(format!("{}: junction / link", root.display()));
        return;
    }
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        let rd = match fs::read_dir(&dir) { Ok(rd) => rd, Err(e) => { issues.push(format!("{}: {e}", dir.display())); continue; } };
        for entry in rd {
            match entry.and_then(|e| fs::symlink_metadata(e.path()).map(|m| (e.path(), m))) {
                Ok((p, m)) if reparse(&m) => issues.push(format!("{}: junction / link", p.display())),
                Ok((p, m)) if m.is_dir() => pending.push(p),
                Ok((p, m)) if m.is_file() => visit(p, m),
                Ok(_) => (),
                Err(e) => issues.push(format!("{}: {e}", dir.display())),
            }
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct File { rel: String, len: u64, modified: Option<SystemTime> }
impl File {
    fn at(root: &Path, p: &Path, m: &fs::Metadata) -> Self {
        Self { rel: relative(root, p), len: m.len(), modified: m.modified().ok() }
    }
}
#[derive(Clone, Default)]
struct ResultList {
    candidates: Vec<File>, review: Vec<File>, caches: Vec<File>, issues: Vec<String>,
    plugins: usize, meshes: usize, loose: usize, kept: usize,
    block_all: bool, block_textures: bool,
}
#[derive(Default)]
struct References {
    keys: HashSet<Key>,
    stems: HashSet<Key>,
    // Literal filenames in scripts/configuration can lack the base directory.
    literals: HashSet<String>,
    // Index by the word immediately preceding the extension, including filenames containing spaces.
    anchors: HashMap<String, Vec<String>>,
    prefixes: HashSet<String>,
}
impl References {
    fn path(&mut self, kind: usize, input: &str) {
        let input = norm(input.trim_matches(|c| c == '\0' || c == ' ' || c == '"'));
        if input.is_empty() { return; }
        let prefix = format!("{}\\", DIRS[kind].to_lowercase());
        let path = input.rsplit_once(&prefix).map_or(input.as_str(), |(_, s)| s).trim_start_matches('\\');
        self.keys.insert((kind, path.into()));
        let (stem, _) = path.rsplit_once('.').unwrap_or((path, ""));
        if kind > 0 {
            self.stems.insert((kind, stem.into()));
            // OpenMW also retries a texture using its basename.
            if kind == 2 { self.stems.insert((kind, stem.rsplit('\\').next().unwrap_or(stem).into())); }
        } else {
            for name in reslayout::family(path) { self.keys.insert((kind, norm(&name))); }
            let (dir, name) = stem.rsplit_once('\\').unwrap_or(("", stem));
            let bare = name.strip_prefix('x').unwrap_or(name);
            let base = |n: &str| if dir.is_empty() { n.into() } else { format!("{dir}\\{n}") };
            for (s, e) in [("", "nif"), (".1st", "nif"), (".1st", "kf"), ("_sh","nif"), ("_dist","nif"), ("","kf")] {
                for prefix in ["", "x"] { self.keys.insert((0, base(&format!("{prefix}{bare}{s}.{e}")))); }
            }
        }
    }
    fn add_filename(&mut self, name: &str) {
        let name = norm(name);
        let word = name.rsplit(char::is_whitespace).next().unwrap_or(&name);
        self.anchors.entry(word.into()).or_default().push(name);
    }
    fn text(&mut self, data: &[u8]) {
        // Match both Windows-1251 and UTF-8. Quotes, slashes and spaces are
        // allowed in paths, including Lua's doubled backslash escapes.
        let latin = String::from_utf8_lossy(data);
        self.text_encoded(&latin);
        if matches!(latin, std::borrow::Cow::Owned(_)) {
            let decoded = encoding_rs::WINDOWS_1251.decode(data).0;
            self.text_encoded(&decoded);
        }
        if data.starts_with(&[0xff, 0xfe]) || data.starts_with(&[0xfe, 0xff]) {
            let dec = if data[0] == 0xff { encoding_rs::UTF_16LE } else { encoding_rs::UTF_16BE };
            self.text_encoded(&dec.decode(data).0);
        }
    }
    fn text_encoded(&mut self, data: &str) {
        let data = norm(data);
        for line in data.lines().filter(|line| line.contains("..") || line.contains("%s") || line.contains("%d")) {
            for quote in line.split(['"', '\'']) {
                let piece = quote.trim().trim_matches('\\');
                if piece.len() > 2 && piece.contains('\\') && !piece.contains(char::is_whitespace) {
                    let path = piece.replace(r"\\", r"\");
                    if let Some((parent, _)) = path.rsplit_once('\\') {
                        self.prefixes.insert(parent.to_owned());
                    }
                }
            }
        }
        let delim = |c: char| c.is_whitespace() || c.is_control() || "\\\"'<>|=,;()[]{}:".contains(c);
        let mut pos = 0;
        for token in data.split_inclusive(delim) {
            let word = token.trim_end_matches(delim);
            let end = pos + word.len();
            pos += token.len();
            if let Some(names) = self.anchors.get(word) {
                for name in names {
                    if data.get(..end).is_some_and(|s| s.ends_with(name)) { self.literals.insert(name.clone()); }
                }
            }
        }
    }
    fn used(&self, kind: usize, rel: &str) -> bool {
        let rel = norm(rel);
        if self.keys.contains(&(kind, rel.clone())) { return true; }
        let name = rel.rsplit('\\').next().unwrap_or(&rel);
        if self.literals.contains(name) { return true; }
        let prefix = DIRS[kind];
        let mut candidate = rel.as_str();
        loop {
            if self.prefixes.contains(candidate) || self.prefixes.contains(&format!("{}\\{candidate}", prefix.to_ascii_lowercase())) { return true; }
            let Some((parent, _)) = candidate.rsplit_once('\\') else { break };
            candidate = parent;
        }
        if kind == 0 {
            let (stem, _) = name.rsplit_once('.').unwrap_or((name, ""));
            let stem = stem.strip_prefix('x').unwrap_or(stem);
            let stem = [".1st","_sh","_dist"].iter().find_map(|s| stem.strip_suffix(s)).unwrap_or(stem);
            return ["", "x"].iter().any(|p| ["nif","kf"].iter().any(|e| self.literals.contains(&format!("{p}{stem}.{e}"))));
        }
        let (stem, _) = rel.rsplit_once('.').unwrap_or((&rel, ""));
        let base = ["_diffusespec","_spec","_nh","_n","_normal","_gloss","_bump","_nm"].iter().find_map(|s| stem.strip_suffix(s)).unwrap_or(stem);
        let short = base.rsplit('\\').next().unwrap_or(base);
        if kind == 3 {
            let mut parts = stem.rsplitn(3, '_');
            if let (Some(h), Some(w), Some(base)) = (parts.next(), parts.next(), parts.next()) {
                if !h.is_empty() && !w.is_empty() && h.bytes().chain(w.bytes()).all(|b| b.is_ascii_digit()) {
                    if self.stems.contains(&(kind, base.into())) || IMAGES.iter().any(|e| {
                        self.literals.contains(&format!("{}.{e}", base.rsplit('\\').next().unwrap_or(base)))
                    }) { return true; }
                }
            }
        }
        if kind == 4 {
            return self.stems.contains(&(kind, stem.into())) || AUDIO.iter().any(|e| self.literals.contains(&format!("{short}.{e}")));
        }
        [stem, base].iter().any(|s| self.stems.contains(&(kind, (*s).into())))
            || (kind == 2 && self.stems.contains(&(kind, short.into())))
            || (kind == 2 && IMAGES.iter().any(|ext| self.literals.contains(&format!("{short}.{ext}"))))
    }
}

pub(super) fn record_asset_kind(record: &[u8; 4], field: &[u8; 4]) -> Option<usize> {
    match (record, field) {
        (_, b"MODL") => Some(0),
        (_, b"ITEX") => Some(1),
        (b"SOUN", b"FNAM") | (b"INFO", b"SNAM") => Some(4),
        (b"LTEX", b"DATA") | (b"BSGN", b"TNAM") | (b"MGEF", b"PTEX") |
        (b"LIGH", b"TEXT") | (b"REGN", b"BNAM") => Some(2),
        _ => None,
    }
}

pub(super) fn book_images(html: &str) -> Vec<String> {
    let html = html.to_lowercase();
    html.split('<').filter_map(|part| {
        let (tag, attrs) = part.trim_start().split_once(char::is_whitespace)?;
        if tag != "img" { return None; }
        let (_, src) = attrs.split('>').next()?.split_once("src")?;
        let src = src.trim_start().strip_prefix('=')?.trim_start();
        match src.chars().next()? {
            q @ ('"' | '\'') => src[1..].split(q).next(),
            _ => src.split_whitespace().next(),
        }.map(str::to_owned)
    }).collect()
}

fn plugin(path: &Path, refs: &mut References) -> Result<(), String> {
    let file = PluginFile::open(&path.to_string_lossy(), None)?;
    if file.recs.first().is_none_or(|r| &r.tag != b"TES3") { return Err("Not a TES3 plugin".into()); }
    for (i, rec) in file.recs.iter().enumerate() {
        if rec.deleted() { continue; }
        for (tag, bytes) in super::render::subs(file.raw(i)) {
            if let Some(kind) = record_asset_kind(&rec.tag, &tag) {
                refs.path(kind, &super::render::text(file.enc, bytes));
            }
            if matches!(&tag, b"SCTX" | b"SCDT" | b"BNAM" | b"TEXT" | b"DESC") { refs.text(bytes); }
            if &rec.tag == b"BOOK" && &tag == b"TEXT" {
                let html = super::render::text(file.enc, bytes);
                for path in book_images(&html) {
                    refs.path(3, &path);
                    refs.path(2, &path);
                }
            }
        }
    }
    Ok(())
}

fn nif_refs(bytes: &[u8], refs: &mut References) -> Result<(), String> {
    let fields = reslayout::nif_fields(bytes)?;
    for (_, _, path) in fields { refs.path(2, &path); }
    Ok(())
}

fn is_engine(kind: usize, rel: &str) -> bool {
    let path = norm(rel);
    let name = path.rsplit('\\').next().unwrap_or(&path);
    let first = path.split('\\').next().unwrap_or("");
    ["mwse","mge3","openmw","hud","ui","menu","menus","animations","water","nvwater","shaders","fonts"]
        .contains(&first)
        || path.split('\\').any(|p| matches!(p, "mwse"|"mge3"|"openmw"|"hud"|"ui"|"menu"|"menus"|"animations"|"shaders"))
        || (kind == 0 && ["base_anim","xbase_anim","xargonian_swim","sky_","marker_","weather_"]
            .iter().any(|p| name.starts_with(p)))
        || (kind == 2 && ["tx_water","tx_sky","tx_menu","tx_cursor"]
            .iter().any(|p| name.starts_with(p)))
}

fn stage(tx: &mpsc::Sender<Message>, s: usize, n: usize, total: usize) {
    if n == total || n % 64 == 0 {
        let _ = tx.send(Message::Progress(s, if n == total { 1. } else { n as f32 / total as f32 }));
    }
}
fn is_thumbnail_cache(path: &Path) -> bool {
    const CFB: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";
    const CATALOG: &[u8] = b"C\0a\0t\0a\0l\0o\0g\0\0\0";
    if !path.file_name().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("Thumbs.db")) {
        return false;
    }
    let mut bytes = Vec::new();
    fs::File::open(path).and_then(|f| f.take(1 << 20).read_to_end(&mut bytes)).is_ok()
        && bytes.starts_with(CFB)
        && bytes.windows(CATALOG.len()).any(|window| window == CATALOG)
}

fn scan(game: &Path, extra: &[PathBuf], tx: &mpsc::Sender<Message>) -> Result<ResultList, String> {

    let folder = game.join("Data Files");
    if fs::symlink_metadata(&folder).is_ok_and(|m| reparse(&m)) {
        return Err(format!("{}: junction / link", folder.display()));
    }
    let root = folder.canonicalize().map_err(|e| format!("Data Files: {e}"))?;
    let mut out = ResultList::default();
    let mut refs = References::default();
    let mut loose = Vec::new();
    let mut unreadable_models = HashSet::new();
    let mut text_files = Vec::new();
    let mut plugins = vec![];
    let mut archives = vec![];
    let mut models = vec![];
    let kind_of = |root: &Path, p: &Path| -> Option<usize> {
        let first = p.strip_prefix(root).ok()?.components().next()?.as_os_str().to_str()?;
        DIRS.iter().position(|d| d.eq_ignore_ascii_case(first))
    };
    let mut walk_issues = vec![];
    walk(&root, |p, m| {
        let e = ext(&p);
        if matches!(e.as_str(), "esp"|"esm"|"omwaddon"|"omwgame") { plugins.push(p.clone()); }
        else if e == "bsa" { archives.push(p.clone()); }
        else if e == "nif" || e == "kf" { models.push(p.clone()); }
        else if TEXT.contains(&e.as_str()) { text_files.push(p.clone()); }
        else if MODELS.contains(&e.as_str()) { out.block_textures = true; }
        if let Some(kind) = kind_of(&root, &p) {
            if is_thumbnail_cache(&p) {
                out.caches.push(File::at(&root, &p, &m));
                return;
            }
            if let Some(name) = p.file_name().and_then(|s| s.to_str()) { refs.add_filename(name); }
            loose.push((kind, e, File::at(&root, &p, &m)));
        }
    }, &mut walk_issues);
    for dir in extra {
        let Ok(other) = dir.canonicalize() else { out.issues.push(format!("{}: {}", dir.display(), tr("папка недоступна", "folder unavailable"))); continue };
        if other == root { continue; }
        walk(&other, |p, _| {
            let e = ext(&p);
            if matches!(e.as_str(), "esp"|"esm"|"omwaddon"|"omwgame") { plugins.push(p); }
            else if e == "bsa" { archives.push(p); }
            else if e == "nif" || e == "kf" { models.push(p); }
            else if TEXT.contains(&e.as_str()) { text_files.push(p); }
            else if MODELS.contains(&e.as_str()) { out.block_textures = true; }
        }, &mut walk_issues);
    }
    if !walk_issues.is_empty() { out.block_all = true; out.issues.append(&mut walk_issues); }
    for names in refs.anchors.values_mut() { names.sort(); names.dedup(); }
    let n = plugins.len();
    for (i, p) in plugins.into_iter().enumerate() {
        stage(tx,0,i,n);
        match plugin(&p, &mut refs) {
            Ok(()) => out.plugins += 1,
            Err(e) => { out.block_all = true; out.issues.push(format!("{}: {e}", p.display())); }
        }
    }
    stage(tx,0,n,n);
    let total = models.len() + archives.len();
    let model_count = models.len();
    for (i, p) in models.into_iter().enumerate() {
        stage(tx,1,i,total);
        match fs::read(&p) {
            Ok(bytes) => {
                if ext(&p) == "nif" {
                    if bytes.is_empty() {
                        out.issues.push(format!("{}: {}", p.display(), tr("пустой NIF (0 байт)", "empty NIF (0 bytes)")));
                        if p.starts_with(&root) { unreadable_models.insert(norm(&relative(&root, &p))); }
                    } else if let Err(e) = nif_refs(&bytes, &mut refs) {
                        out.issues.push(format!("{}: {e}", p.display()));
                        if p.starts_with(&root) { unreadable_models.insert(norm(&relative(&root, &p))); }
                        out.block_textures = true;
                    }
                    out.meshes += 1;
                }
                if ext(&p) == "kf" { refs.text(&bytes); }
            }
            Err(e) => { out.block_all = true; out.issues.push(format!("{}: {e}", p.display())); }
        }
    }
    for (i, p) in archives.into_iter().enumerate() {
        stage(tx,1,model_count+i,total);
        let success = assets::inspect_archive(&p, |name, reader| {
            let e = ext(Path::new(name));
            let is_nif = e == "nif";
            if !is_nif && e != "kf" && !TEXT.contains(&e.as_str()) { return Ok(()); }
            let mut bytes = Vec::new();
            reader.take(64 << 20).read_to_end(&mut bytes)?;
            if bytes.len() == 64 << 20 { return Err(std::io::Error::other("BSA entry exceeds scan limit")); }
            if is_nif {
                if bytes.is_empty() {
                    out.issues.push(format!("{} → {name}: {}", p.display(), tr("пустой NIF (0 байт)", "empty NIF (0 bytes)")));
                } else if let Err(e) = nif_refs(&bytes, &mut refs) {
                    out.issues.push(format!("{} → {name}: {e}", p.display()));
                    out.block_textures = true;
                }
                out.meshes += 1;
            }
            if !is_nif { refs.text(&bytes); }
            Ok(())
        });
        if let Err(e) = success { out.block_all = true; out.issues.push(format!("{}: {e}", p.display())); }
    }
    stage(tx,1,total,total);
    text_files.sort(); text_files.dedup();
    let total = text_files.len();
    for (i, p) in text_files.into_iter().enumerate() {
        stage(tx,2,i,total);
        if !p.exists() { continue; }
        match fs::File::open(&p).and_then(|f| {
            let mut b = Vec::new();
            f.take(32 << 20).read_to_end(&mut b)?;
            Ok(b)
        }) {
            Ok(b) if b.len() < 32 << 20 => refs.text(&b),
            result => { out.block_all = true; out.issues.push(format!("{}: {}", p.display(), result.err().map_or("File too large".into(), |e| e.to_string()))); }
        }
    }
    stage(tx,2,total,total);
    // Apply model-family relationships to literals spotted in Lua/INI.
    let vanilla: HashSet<_> = reslayout::vanilla_paths().lines().chain(extra_vanilla_paths().lines()).collect();
    out.loose = loose.len() + out.caches.len();
    let total = loose.len();
    for (i, (kind, ext, f)) in loose.into_iter().enumerate() {
        stage(tx,3,i,total);
        let key = norm(&f.rel);
        let rel = key.split_once('\\').map_or(key.as_str(), |(_, s)| s);
        if vanilla.contains(key.as_str()) || is_engine(kind, rel) || refs.used(kind, rel) {
            out.kept += 1;
            continue;
        }
        let known = match kind { 0 => MODELS, 4 => AUDIO, _ => IMAGES }.contains(&ext.as_str());
        // Native OpenMW model formats can have arbitrary external dependencies;
        // offer them for review rather than infer dependencies from the extension.
        let uncertain_model = kind == 0 && (ext != "nif" || unreadable_models.contains(&key));
        if known && !uncertain_model && !(kind == 2 && out.block_textures) && f.modified.is_some() {
            out.candidates.push(f);
        } else {
            out.review.push(f);
        }
    }
    stage(tx,3,total,total);
    for files in [&mut out.candidates, &mut out.review, &mut out.caches] { files.sort_by_cached_key(|f| norm(&f.rel)); }
    out.issues.sort(); out.issues.dedup();
    Ok(out)
}

fn save_report(r: &ResultList, dir: &Path) -> Result<PathBuf, String> {
    let mut body = String::from("MFRCS — Data Files\n\n");
    for (title, rows) in [(tr("Кандидаты", "Candidates"), &r.candidates), (tr("Ручная проверка", "Manual review"), &r.review), (tr("Кэш эскизов Windows", "Windows thumbnail cache"), &r.caches)] {
        body.push_str(title); body.push('\n');
        for f in rows { body.push_str(&f.rel); body.push('\n'); }
        body.push('\n');
    }
    for issue in &r.issues { body.push_str(issue); body.push('\n'); }
    let p = dir.join("MFRCS_unused_resources.txt");
    mfrcs::fileio::atomic_write(&p, body.as_bytes(), None).map_err(|e| e.to_string())?;
    Ok(p)
}

fn checked_source(root: &Path, f: &File) -> Result<PathBuf, String> {
    let mut source = root.to_path_buf();
    for part in Path::new(&f.rel).components() {
        if !matches!(part, std::path::Component::Normal(_)) { return Err(f.rel.clone()); }
        source.push(part);
        if reparse(&fs::symlink_metadata(&source).map_err(|e| format!("{}: {e}", source.display()))?) {
            return Err(format!("Junction / link: {}", source.display()));
        }
    }
    let meta = fs::metadata(&source).map_err(|e| e.to_string())?;
    if !meta.is_file() || File::at(root, &source, &meta) != *f ||
        !source.canonicalize().is_ok_and(|p| p.starts_with(root)) { return Err(format!("Changed: {}", f.rel)); }
    Ok(source)
}

fn remove_caches(root: &Path, files: &[File]) -> Result<(usize, Vec<File>, Vec<String>), String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut removed = 0;
    let mut failed = Vec::new();
    let mut errors = Vec::new();
    for f in files {
        let result = checked_source(&root, f).and_then(|path| {
            if !is_thumbnail_cache(&path) {
                return Err("Thumbnail cache signature changed".into());
            }
            fs::remove_file(path).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => removed += 1,
            Err(err) => {
                failed.push(f.clone());
                errors.push(format!("{}: {err}", f.rel));
            }
        }
    }
    Ok((removed, failed, errors))
}

fn remove_loose(root: &Path, dir: &Path, requested: &[File], latest: &ResultList, tx: &mpsc::Sender<Message>) -> Result<(usize, PathBuf), String> {
    if latest.block_all { return Err(tr("Очистка отменена: повторная проверка нашла ошибки.", "Cleanup canceled: the rescan found errors.").into()); }
    let available: HashMap<_, _> = latest.candidates.iter().map(|f| (&f.rel, f)).collect();
    if requested.iter().any(|f| available.get(&f.rel).copied() != Some(f)) {
        return Err(tr("Список изменился. Выполни проверку заново.", "The list has changed. Scan again.").into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let backup = dir.join(format!("MFRCS_removed_resources_{stamp}"));
    if backup.starts_with(&root) { return Err("Backup must be outside Data Files".into()); }
    let mut paths = vec![];
    for f in requested {
        let source = checked_source(&root, f)?;
        paths.push((source, backup.join(&f.rel)));
    }
    fs::create_dir(&backup).map_err(|e| e.to_string())?;
    let mut manifest = fs::OpenOptions::new().create_new(true).write(true).open(backup.join("files.txt")).map_err(|e| e.to_string())?;
    for f in requested { writeln!(manifest, "{}", f.rel).map_err(|e| e.to_string())?; }
    manifest.sync_all().map_err(|e| e.to_string())?;
    let mut moved: Vec<(&PathBuf, &PathBuf)> = vec![];
    for (i, (source, dest)) in paths.iter().enumerate() {
        stage(tx,4,i,paths.len());
        let op = fs::create_dir_all(dest.parent().unwrap()).and_then(|()| fs::rename(source, dest));
        if let Err(e) = op {
            let mut failed = vec![];
            for (from, to) in moved.into_iter().rev() {
                if from.exists() || fs::rename(to, from).is_err() { failed.push(to.display().to_string()); }
            }
            return Err(format!("{}: {e}{}", source.display(), if failed.is_empty() { String::new() } else { format!("\nBackup: {}\n{}", backup.display(), failed.join("\n")) }));
        }
        moved.push((source, dest));
    }
    stage(tx,4,paths.len(),paths.len());
    Ok((moved.len(), backup))
}

enum Message { Progress(usize, f32), Scanned(Result<ResultList, String>), Removed(Result<(usize, PathBuf), String>) }

#[derive(Default)]
pub struct CleanupWin {
    rx: Option<mpsc::Receiver<Message>>, progress: [f32; 5], result: Option<Arc<ResultList>>,
    tab: usize, confirm: bool, confirm_cache: bool, notice: String,
    // папки, из которых последняя проверка брала ссылки, кроме основной Data Files; повторная проверка перед переносом берёт те же
    primary_only: bool, scope: Vec<PathBuf>,
}
impl CleanupWin {
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        loop {
            let msg = match rx.try_recv() {
                Ok(Message::Progress(i, value)) => { self.progress[i] = value; continue; }
                Ok(msg) => msg,
                Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(std::time::Duration::from_millis(60)); return; }
                Err(_) => Message::Scanned(Err(tr("Проверка прервана.", "Scan interrupted.").into())),
            };
            self.rx = None;
            match msg {
                Message::Scanned(Ok(r)) => self.result = Some(Arc::new(r)),
                Message::Removed(Ok((n, p))) => {
                    self.notice = format!("{} {n}\n{}", tr("Перемещено в резерв:", "Moved to backup:"), p.display());
                    self.result = None;
                }
                Message::Scanned(Err(e)) | Message::Removed(Err(e)) => self.notice = e,
                _ => (),
            }
            return;
        }
    }
}

impl App {
    pub(super) fn cleanup_dialog(&mut self, ui: &mut Ui, w: &mut CleanupWin) -> bool {
        w.poll(ui.ctx());
        ui.spacing_mut().item_spacing = egui::vec2(10., 7.);
        ui.spacing_mut().button_padding = egui::vec2(12., 5.);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            ui.heading(tr("Поиск лишних ресурсов", "Find Unused Resources"));
            ui.label(tr("Проверяет BookArt, Icons, Meshes, Textures и Sound, даже без открытых плагинов.", "Checks BookArt, Icons, Meshes, Textures and Sound even when no plugin is open."));
            ui.weak(tr("В больших сборках проверка может занять несколько минут и временно повысить нагрузку на процессор.", "On large installations the scan may take several minutes and temporarily increase CPU usage."));
            let busy = w.rx.is_some();
            let primary = self.assets.data_dir();
            let primary_canonical = primary.canonicalize().ok();
            let extra: Vec<PathBuf> = self.assets.roots().into_iter()
                .filter(|r| if let (Some(p), Ok(c)) = (&primary_canonical, r.canonicalize()) { c != *p } else { *r != primary }).collect();
            if !extra.is_empty() {
                ui.add_enabled_ui(!busy && !w.confirm && !w.confirm_cache, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.radio_value(&mut w.primary_only, false, tr("Все подключённые папки данных", "All data folders"));
                        ui.radio_value(&mut w.primary_only, true, tr("Только основная Data Files", "Main Data Files only"));
                    });
                });
                ui.weak(tr("Ссылки ищутся в выбранных папках, в резерв переносятся только файлы основной Data Files.", "References are read from the chosen folders; only files in the main Data Files are moved to backup."));
            }
            if ui.add_enabled(!busy && !w.confirm && !w.confirm_cache, egui::Button::new(tr("Проверить Data Files", "Scan Data Files"))).clicked() {
                w.notice.clear(); w.result = None; w.tab = 0; w.progress = [0.; 5];
                w.scope = if w.primary_only { vec![] } else { extra };
                let game = self.assets.game.clone();
                let scope = w.scope.clone();
                let (tx, rx) = mpsc::channel();
                w.rx = Some(rx);
                std::thread::spawn(move || { let _ = tx.send(Message::Scanned(scan(&game, &scope, &tx))); });
                ui.ctx().request_repaint();
            }
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.strong(tr("Этапы проверки", "Scan progress"));
                let width = (ui.available_width() - 245.).clamp(36., 490.);
                egui::Grid::new("unused_progress").spacing([14., 5.]).show(ui, |ui| {
                    for (i, name) in [tr("Плагины и мастера", "Plugins and masters"), tr("Модели и архивы", "Models and archives"),
                        tr("Скрипты и настройки", "Scripts and settings"), tr("Сверка путей", "Compare paths"), tr("Перенос в резерв", "Move to backup")].into_iter().enumerate() {
                        ui.label(name);
                        ui.add(egui::ProgressBar::new(w.progress[i]).desired_width(width).desired_height(9.).corner_radius(2));
                        ui.label(if w.progress[i] == 0. { "—".into() } else { format!("{:.0}%", w.progress[i] * 100.) });
                        ui.end_row();
                    }
                });
            });
            if !w.notice.is_empty() { ui.label(&w.notice); }
            let result = w.result.clone();
            if let Some(r) = &result {
                ui.label(if super::i18n::is_ru() { format!("Плагинов: {} · Моделей: {} · Файлов: {} · Защищено: {}", r.plugins, r.meshes, r.loose, r.kept) }
                    else { format!("Plugins: {} · Models: {} · Files: {} · Protected: {}", r.plugins, r.meshes, r.loose, r.kept) });
                if r.block_all { ui.colored_label(ui.visuals().error_fg_color, tr("Удаление недоступно: проверены не все источники.", "Removal disabled: some sources could not be scanned.")); }
                if r.block_textures { ui.label(tr("Не все модели разобраны полностью. Неопознанные текстуры оставлены для ручной проверки.", "Some models could not be fully read. Unreferenced textures require manual review.")); }
                ui.horizontal_wrapped(|ui| {
                    for (i, (name, count)) in [(tr("Кандидаты", "Candidates"), r.candidates.len()),
                        (tr("Ручная проверка", "Manual review"), r.review.len()), (tr("Замечания", "Scan issues"), r.issues.len()),
                        (tr("Кэш эскизов Windows", "Windows thumbnail cache"), r.caches.len())].into_iter().enumerate() {
                        ui.selectable_value(&mut w.tab, i, format!("{name} ({count})"));
                    }
                });
            }
            ui.separator();
            let height = (ui.available_height() - if w.confirm || w.confirm_cache { 120. } else { 52. }).max(70.);
            super::widgets::report_panel(ui, |ui| {
                let scroll = egui::ScrollArea::vertical().id_salt(("unused_list", w.tab)).max_height(height).auto_shrink([false, false]);
                if let Some(r) = &result {
                    let count = match w.tab { 0 => r.candidates.len(), 1 => r.review.len(), 2 => r.issues.len(), _ => r.caches.len() };
                    scroll.show_rows(ui, ui.text_style_height(&egui::TextStyle::Body)+4., count.max(1), |ui, range| {
                        for i in range {
                            let name = if count == 0 { tr("Список пуст.", "Nothing to list.") } else {
                                match w.tab { 0 => &r.candidates[i].rel, 1 => &r.review[i].rel, 2 => &r.issues[i], _ => &r.caches[i].rel }
                            };
                            ui.add(egui::Label::new(name).truncate()).on_hover_text(name);
                            ui.add_space(4.);
                        }
                    });
                } else { scroll.show(ui, |ui| { ui.label(tr("Запусти проверку, чтобы увидеть список.", "Run the scan to see the list.")); }); }
            });
            ui.separator();
            let clean = !self.has_unsaved();
            if w.confirm {
                ui.strong(format!("{} {}?", tr("Убрать из Data Files все найденные файлы:", "Remove from Data Files all candidates:"), result.as_ref().map_or(0, |r| r.candidates.len())));
                ui.label(tr("Сначала повторная проверка, затем перенос в резерв рядом с MFRCS. Скрипты могут вычислять имена во время игры.", "The editor rescans before moving files to backup. Scripts can construct filenames at runtime."));
            }
            if w.confirm_cache {
                ui.strong(tr("Удалить найденные Thumbs.db без резервной копии?", "Permanently delete the detected Thumbs.db files?"));
            }
            let mut close = false;
            ui.horizontal_wrapped(|ui| {
                if w.confirm_cache {
                    if ui.button(tr("Удалить без копии", "Delete permanently")).clicked() {
                        if let Some(r) = &mut w.result {
                            let r = Arc::make_mut(r);
                            match remove_caches(&self.assets.game.join("Data Files"), &r.caches) {
                                Ok((n, failed, errors)) => {
                                    w.notice = format!("{} {n}", tr("Удалено файлов кэша:", "Cache files deleted:"));
                                    r.caches = failed;
                                    r.loose -= n;
                                    if !errors.is_empty() { w.tab = 2; }
                                    r.issues.extend(errors);
                                }
                                Err(err) => w.notice = err,
                            }
                        }
                        w.confirm_cache = false;
                    }
                    if ui.button(tr("Отмена", "Cancel")).clicked() { w.confirm_cache = false; }
                } else if w.confirm {
                    if ui.add_enabled(clean, egui::Button::new(tr("Да, убрать с резервом", "Yes, move to backup"))).clicked() {
                        if let Some(requested) = result.as_ref().cloned() {
                            let game = self.assets.game.clone();
                            let scope = w.scope.clone();
                            let dir = exe_dir();
                            let (tx, rx) = mpsc::channel();
                            w.rx = Some(rx); w.progress = [0.; 5]; w.notice.clear();
                            std::thread::spawn(move || {
                                let r = scan(&game, &scope, &tx).and_then(|latest|
                                    remove_loose(&game.join("Data Files"), &dir, &requested.candidates, &latest, &tx));
                                let _ = tx.send(Message::Removed(r));
                            });
                            ui.ctx().request_repaint();
                        }
                        w.confirm = false;
                    }
                    if ui.button(tr("Отмена", "Cancel")).clicked() { w.confirm = false; }
                } else {
                    if ui.add_enabled(!busy && result.is_some(), egui::Button::new(tr("Сохранить список TXT", "Save TXT List"))).clicked() {
                        w.notice = save_report(result.as_ref().unwrap(), &exe_dir()).map_or_else(|e| e, |p| p.display().to_string());
                    }
                    if ui.add_enabled(!busy && clean && result.as_ref().is_some_and(|r| !r.block_all && !r.candidates.is_empty()), egui::Button::new(tr("Удалить лишнее…", "Remove Unused…")))
                        .on_disabled_hover_text(tr("Нужна полная проверка и сохранённые правки.", "Requires a complete scan and saved edits.")).clicked() { w.confirm = true; }
                    if ui.add_enabled(!busy && result.as_ref().is_some_and(|r| !r.caches.is_empty()),
                        egui::Button::new(tr("Удалить Thumbs.db…", "Delete Thumbs.db…"))).clicked() {
                        w.confirm_cache = true;
                    }
                    close = ui.add_enabled(!busy, egui::Button::new(tr("Закрыть", "Close"))).clicked();
                }
            });
            close
        }).inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tes3::nif::{NiObject, NiSourceTexture, NiStream, TextureSource};

    #[test]
    fn cleanup_keeps_implicit_dependencies_and_requires_a_fresh_plan() {
        struct Temp(PathBuf);
        impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
        let game = Temp(std::env::temp_dir().join(format!("mfrcs-unused-{}-{}", std::process::id(),
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos())));
        let root = game.0.join("Data Files");
        let put = |path: &str, bytes: &[u8]| {
            let p = root.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, bytes).unwrap();
        };
        let sub = |tag: &[u8;4], data: &[u8]| [tag.as_slice(), &(data.len() as u32).to_le_bytes(), data].concat();
        let rec = |tag: &[u8;4], data: Vec<u8>| [tag.as_slice(), &(data.len() as u32).to_le_bytes(), &[0;8], &data].concat();
        let esp = [
            rec(b"TES3", sub(b"HEDR", &[0;300])),
            rec(b"CREA", [sub(b"NAME", b"test_creature\0"), sub(b"MODL", b"custom\\bone_lord.nif\0")].concat()),
            rec(b"LTEX", [sub(b"NAME", b"new_land\0"), sub(b"DATA", b"terrain\\newland.tga\0")].concat()),
            rec(b"MISC", [sub(b"NAME", b"new_item\0"), sub(b"ITEX", b"custom\\item.tga\0")].concat()),
            rec(b"SOUN", [sub(b"NAME", b"voice\0"), sub(b"FNAM", b"custom\\voice.wav\0")].concat()),
            rec(b"BOOK", sub(b"TEXT", br#"<IMG SRC="library\plate.tga">"#)),
        ].concat();
        put(r"inactive.esm", &esp);
        let mesh = |tex: &str| {
            let mut n = NiStream::new();
            let link = n.insert(NiSourceTexture { source: TextureSource::External(tex.into()), ..Default::default() });
            n.roots.push(link.cast::<NiObject>());
            n.save_bytes().unwrap()
        };
        put(r"Meshes\custom\bone_lord.nif", &mesh(r"textures\custom\bone.tga"));
        put(r"Meshes\custom\xbone_lord.nif", &mesh(r"textures\custom\xonly.png"));
        put(r"Meshes\custom\xbone_lord.kf", b"opaque animation");
        put(r"Meshes\custom\bone_lord_sh.nif", &mesh(r"textures\custom\bone.tga"));
        put(r"Meshes\custom\orphan.nif", &mesh(r"textures\custom\orphan_dependency.bmp"));
        put(r"Meshes\custom\script only.nif", &mesh(r"textures\custom\bone.tga"));
        put(r"MWSE\mods\example\main.lua", br#"tes3.loadMesh("custom\\script only.nif")"#);
        put(r"Scripts\example\openmw.lua", br#"local image = 'Icons/custom/lua_only.png'; local sound = 'Sound/custom/lua_only.ogg'"#);
        put(r"Icons\custom\lua_only.png", b"icon");
        put(r"Sound\custom\lua_only.ogg", b"audio");
        put(r"Sound\custom\voice.mp3", b"audio");
        put(r"BookArt\library\plate_64_64.dds", b"page");
        put(r"Animations\test\extra.nif", &mesh(r"textures\custom\anim_only.dds"));
        put(r"Textures\custom\anim_only.dds", b"texture");
        for f in [r"Textures\terrain\newland.dds", r"Textures\terrain\newland_nh.dds", r"Textures\custom\bone.dds",
            r"Textures\custom\xonly.png", r"Textures\custom\orphan_dependency.bmp", r"Icons\custom\item.dds",
            r"Icons\custom\unused.dds", r"Textures\unused.png", r"Textures\readme.ps1"] { put(f, b"fixture"); }
        // An archived mesh may depend on a loose replacer texture.
        let name = b"meshes\\archived.nif\0";
        let archived = mesh(r"textures\custom\archive_only.dds");
        let mut bsa = vec![];
        for n in [0x100, 12 + name.len() as u32, 1, archived.len() as u32, 0, 0] {
            bsa.extend(n.to_le_bytes());
        }
        bsa.extend(name); bsa.extend([0;8]); bsa.extend(archived);
        put("mod.bsa", &bsa);
        put(r"Textures\custom\archive_only.dds", b"texture");
        let (tx, _rx) = mpsc::channel();
        let found = scan(&game.0, &[], &tx).unwrap();
        assert!(!found.block_all && !found.block_textures, "{:?}", found.issues);
        let paths: Vec<_> = found.candidates.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(paths, [r"Icons\custom\unused.dds", r"Meshes\custom\orphan.nif", r"Textures\unused.png"]);
        assert_eq!(found.review.len(), 1);
        let report = save_report(&found, &game.0).unwrap();
        assert_eq!(report.parent(), Some(game.0.as_path()));
        assert!(fs::read_to_string(report).unwrap().contains(r"Textures\readme.ps1"));
        put(r"Textures\unused.png", b"longer content");
        let latest = scan(&game.0, &[], &tx).unwrap();
        assert!(remove_loose(&root, &game.0, &found.candidates, &latest, &tx).is_err());
        assert!(root.join(r"Meshes\custom\orphan.nif").exists());
        let (n, backup) = remove_loose(&root, &game.0, &latest.candidates, &latest, &tx).unwrap();
        assert_eq!(n, 3);
        assert!(backup.join(r"Textures\unused.png").exists());
        assert!(root.join(r"Textures\readme.ps1").exists());
        assert!(root.join(r"Meshes\custom\xbone_lord.kf").exists());
        assert!(!root.join(r"Icons\custom\unused.dds").exists());
        put("broken.esp", b"not a plugin");
        put(r"Meshes\broken.nif", b"not a mesh");
        put(r"Textures\another.png", b"image");
        let incomplete = scan(&game.0, &[], &tx).unwrap();
        assert!(incomplete.block_all && incomplete.block_textures);
        assert!(incomplete.review.iter().any(|f| f.rel == r"Textures\another.png"));
    }

    #[test]
    fn thumbnail_cache_needs_a_signature_and_unchanged_file() {
        let folder = std::env::temp_dir().join(format!("mfrcs-thumbs-{}", std::process::id()));
        let dir = folder.join("Data Files").join("Textures");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Thumbs.db");
        let root = dir.parent().unwrap().canonicalize().unwrap();
        let (tx, _rx) = mpsc::channel();
        fs::write(&path, b"unrelated").unwrap();
        let before = scan(&folder, &[], &tx).unwrap();
        assert!(before.caches.is_empty());
        assert!(before.review.iter().any(|f| f.rel == r"Textures\Thumbs.db"));

        let bytes = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1C\0a\0t\0a\0l\0o\0g\0\0\0";
        fs::write(&path, bytes).unwrap();
        let result = scan(&folder, &[], &tx).unwrap();
        assert_eq!(result.caches.len(), 1);
        assert!(result.review.is_empty() && result.candidates.is_empty());
        assert_eq!(remove_caches(&root, &result.caches).unwrap().0, 1);
        assert!(!path.exists());

        fs::write(&path, b"replacement").unwrap();
        assert_eq!(remove_caches(&root, &result.caches).unwrap().0, 0);
        assert_eq!(fs::read(&path).unwrap(), b"replacement");
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(root).unwrap();
        fs::remove_dir(folder).unwrap();
    }

    #[test]
    fn references_from_other_data_folders_protect_main_files() {
        let base = std::env::temp_dir().join(format!("mfrcs-unused-extra-{}", std::process::id()));
        let root = base.join("Data Files");
        let other = base.join("mods").join("extra");
        for (dir, path, bytes) in [(&root, r"Icons\custom\shared.dds", &b"icon"[..]), (&other, r"Scripts\extra\main.lua", &b"local icon = 'Icons/custom/shared.dds'"[..])] {
            let p = dir.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, bytes).unwrap();
        }
        let (tx, _rx) = mpsc::channel();
        let main_only = scan(&base, &[], &tx).unwrap();
        assert!(main_only.candidates.iter().any(|f| f.rel == r"Icons\custom\shared.dds"));
        let all = scan(&base, &[other], &tx).unwrap();
        assert!(all.candidates.is_empty() && !all.block_all, "{:?}", all.issues);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    #[ignore = "requires the installed MFR Data Files"]
    fn audit_real_data_files_read_only() {
        let game = PathBuf::from(std::env::var_os("MFRCS_TEST_GAME").unwrap());
        let (tx, _rx) = mpsc::channel();
        let start = std::time::Instant::now();
        let result = scan(&game, &[], &tx).unwrap();
        eprintln!("elapsed={:?}; plugins={} meshes={} files={} candidates={} review={} issues={} block_all={} block_textures={}",
            start.elapsed(), result.plugins, result.meshes, result.loose, result.candidates.len(), result.review.len(), result.issues.len(), result.block_all, result.block_textures);
        for issue in result.issues.iter().take(25) { eprintln!("{issue}"); }
        assert!(result.plugins >= 10 && result.meshes >= 1000);
        assert!(!result.candidates.iter().any(|f| norm(&f.rel).ends_with(r"\xbonelord.kf")));
    }
}