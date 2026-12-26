//! иконки и модели: поиск в Data Files и в BSA (формат Morrowind), превью иконок
use eframe::egui;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Clone)]
struct Ent { bsa: usize, off: u64, size: u64 }

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct DataPaths {
    pub roots: Vec<PathBuf>,
    pub archives: Option<Vec<String>>,
    pub output: Option<PathBuf>,
}

impl DataPaths {
    pub fn roots(&self, game: &Path) -> Vec<PathBuf> {
        if self.roots.is_empty() { vec![game.join("Data Files")] } else { self.roots.clone() }
    }

    pub fn archive_files(&self, roots: &[PathBuf]) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for root in roots {
            if !regular_dir(root) { continue; }
            let mut list: Vec<_> = std::fs::read_dir(root).into_iter().flatten().flatten()
                .map(|entry| entry.path())
                .filter(|p| p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("bsa")) && regular_file(p))
                .collect();
            list.sort();
            files.extend(list);
        }
        let Some(order) = &self.archives else { return files };
        order.iter().filter_map(|name| files.iter().rev().find(|p| {
            p.file_name().is_some_and(|file| file.eq_ignore_ascii_case(name))
        }).cloned()).collect()
    }
}

fn regular_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !super::rescleanup::reparse(&m))
}

fn regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !super::rescleanup::reparse(&m))
}

pub struct Assets {
    pub(super) paths: DataPaths,
    pub game: PathBuf,
    bsas: Vec<PathBuf>,
    idx: Option<HashMap<String, Ent>>,
    tex: HashMap<String, Option<egui::TextureHandle>>,
    imgs: HashMap<String, Option<std::rc::Rc<super::nifview::TexImg>>>,
    imgs_bytes: usize,
    /// папки модов MO2, если редактор запущен через него (см. mo2.rs)
    pub(super) mo2: Option<super::mo2::Mo2>,
}

/// поиск пути без учёта регистра (нужно только вне Windows, на Windows просто существующий путь)
fn find_ci(base: &Path, rel: &str) -> Option<PathBuf> {
    if rel.starts_with(['\\', '/']) || rel.contains(':') || rel.split(['\\', '/']).any(|p| p == "..") { return None; }
    if std::fs::symlink_metadata(base).is_ok_and(|m| super::rescleanup::reparse(&m)) { return None; }
    let mut cur = base.to_path_buf();
    for part in rel.split(['\\', '/']).filter(|p| !p.is_empty()) {
        let direct = cur.join(part);
        if let Ok(metadata) = std::fs::symlink_metadata(&direct) {
            if super::rescleanup::reparse(&metadata) { return None; }
            cur = direct;
            continue;
        }
        let lp = part.to_lowercase();
        let mut found = None;
        for e in std::fs::read_dir(&cur).ok()?.flatten() {
            if e.file_name().to_string_lossy().to_lowercase() == lp { found = Some(e.path()); break; }
        }
        cur = found?;
        if super::rescleanup::reparse(&std::fs::symlink_metadata(&cur).ok()?) { return None; }
    }
    Some(cur)
}

#[cfg(test)]
#[test]
fn resource_lookup_rejects_paths_outside_its_base() {
    for rel in ["..\\outside.nif", "../outside.nif", "C:\\Windows\\win.ini", "\\\\server\\share\\a.nif", "/outside.nif", "file:stream"] {
        assert!(find_ci(&std::env::temp_dir(), rel).is_none(), "accepted {rel}");
    }
}

fn archive_entries(p: &Path, bi: usize) -> Result<HashMap<String, Ent>, String> {
    let mut idx = HashMap::new();
            let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
            let mut h = [0u8; 12];
            if f.read_exact(&mut h).is_err() { return Err("Invalid BSA table".into()); }
            let hash_ofs = u32::from_le_bytes(h[4..8].try_into().unwrap()) as u64;
            let n = u32::from_le_bytes(h[8..12].try_into().unwrap()) as usize;
            if u32::from_le_bytes(h[0..4].try_into().unwrap()) != 0x100 || n == 0 || n > 2_000_000 { return Err("Invalid BSA table".into()); }
            let flen = f.metadata().map(|m| m.len()).unwrap_or(0);
            if hash_ofs > flen || (n as u64) * 20 > flen { return Err("Invalid BSA table".into()); }
            let mut recs = vec![0u8; n * 8];
            let mut nofs = vec![0u8; n * 4];
            if f.read_exact(&mut recs).is_err() || f.read_exact(&mut nofs).is_err() { return Err("Invalid BSA table".into()); }
            let names_len = (hash_ofs as usize).checked_sub(n * 12).filter(|&len| len <= 128 << 20).ok_or("Invalid BSA names size")?;
            let mut names = vec![0u8; names_len];
            if f.read_exact(&mut names).is_err() { return Err("Invalid BSA table".into()); }
            let data_start = 12 + hash_ofs + 8 * n as u64;
            for i in 0..n {
                let size = u32::from_le_bytes(recs[i * 8..i * 8 + 4].try_into().unwrap()) as u64;
                let off = u32::from_le_bytes(recs[i * 8 + 4..i * 8 + 8].try_into().unwrap()) as u64;
                let no = u32::from_le_bytes(nofs[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
                if no >= names.len() { return Err("Invalid BSA table".into()); }
                let end = names[no..].iter().position(|&b| b == 0).map(|x| no + x).unwrap_or(names.len());
                let name = String::from_utf8_lossy(&names[no..end]).to_lowercase().replace('/', "\\");
                if off.checked_add(size).and_then(|v| v.checked_add(data_start)).is_none_or(|v| v > flen) { return Err("Invalid BSA file range".into()); }
                idx.insert(name, Ent { bsa: bi, off: data_start + off, size });
            }
    Ok(idx)
}

pub(super) fn archive_paths(path: &Path) -> Result<Vec<String>, String> {
    Ok(archive_entries(path, 0)?.into_keys().collect())
}

pub(super) fn inspect_archive(path: &Path, mut visit: impl FnMut(&str, &mut dyn Read) -> std::io::Result<()>) -> Result<(), String> {
    let entries = archive_entries(path, 0)?;
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    for (name, e) in entries {
        file.seek(SeekFrom::Start(e.off)).map_err(|e| e.to_string())?;
        visit(&name, &mut (&mut file).take(e.size)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(super) fn find_loose(base: &Path, rel: &str) -> Option<PathBuf> { find_ci(base, rel) }

impl Assets {
    pub fn new(game: PathBuf) -> Assets { Assets { game, paths: DataPaths::default(), bsas: vec![], idx: None, tex: HashMap::new(), imgs: HashMap::new(), imgs_bytes: 0, mo2: None } }

    pub fn data_dir(&self) -> PathBuf { self.game.join("Data Files") }

    pub(super) fn with_paths(game: PathBuf, paths: DataPaths) -> Self {
        let mo2 = super::mo2::detect(&game);
        Self { paths, mo2, ..Self::new(game) }
    }

    pub(super) fn roots(&self) -> Vec<PathBuf> { self.paths.roots(&self.game) }

    pub(super) fn browse_dir(&self, kind: &str) -> Option<PathBuf> {
        self.roots().into_iter().rev().map(|root| root.join(kind)).find(|root| root.is_dir())
    }

    pub(super) fn loose(&self, kind: &str, rel: &str) -> Option<PathBuf> {
        self.roots().into_iter().rev().filter(|root| regular_dir(root))
            .find_map(|root| find_ci(&root.join(kind), rel).filter(|path| path.is_file()))
            .or_else(|| self.mo2.as_ref()?.roots.iter().rev().filter(|root| regular_dir(root))
                .find_map(|root| find_ci(&root.join(kind), rel).filter(|path| path.is_file())))
    }

    /// путь файла относительно папки вида ресурса (Meshes, Sound…) в папках данных. Сравнивается настоящий путь,
    /// затем путь как есть без учёта регистра, затем хвост после папки вида: если по нему в данных лежит тот же
    /// файл (ссылки, подключённые диски, папки модов), он и берётся
    pub(super) fn relative_file(&self, kind: &str, path: &Path) -> Option<String> {
        if let Ok(real) = path.canonicalize() {
            if let Some(rel) = self.roots().into_iter().filter_map(|root| root.join(kind).canonicalize().ok())
                .find_map(|base| real.strip_prefix(base).ok().map(|rel| rel.to_string_lossy().replace('/', "\\"))) { return Some(rel); }
        }
        let plain = |p: &Path| { let s = p.to_string_lossy().replace('/', "\\"); s.strip_prefix("\\\\?\\").unwrap_or(&s).trim_end_matches('\\').to_string() };
        let full = plain(path);
        for root in self.roots() {
            let base = format!("{}\\", plain(&root.join(kind)));
            if full.len() > base.len() && full.get(..base.len()).is_some_and(|b| b.eq_ignore_ascii_case(&base) || b.to_lowercase() == base.to_lowercase()) {
                return Some(full[base.len()..].to_string());
            }
        }
        let parts: Vec<&str> = full.split('\\').collect();
        let same = |a: &Path| -> bool {
            if let (Ok(x), Ok(y)) = (a.canonicalize(), path.canonicalize()) { if x == y { return true; } }
            match (std::fs::metadata(a), std::fs::metadata(path)) { (Ok(x), Ok(y)) => x.len() == y.len() && x.modified().ok() == y.modified().ok(), _ => false }
        };
        for i in (0..parts.len().saturating_sub(1)).rev() {
            if !parts[i].eq_ignore_ascii_case(kind) { continue; }
            let rel = parts[i + 1..].join("\\");
            if self.loose(kind, &rel).is_some_and(|found| same(&found)) { return Some(rel); }
        }
        None
    }

    fn ensure_index(&mut self) {
        if self.idx.is_some() { return; }
        let list = self.paths.archive_files(&self.roots());
        let mut idx = HashMap::new();
        for (bi, path) in list.iter().enumerate() {
            if let Ok(entries) = archive_entries(path, bi) { idx.extend(entries); }
        }
        self.bsas = list;
        self.idx = Some(idx);
    }

    /// архив, из которого берётся ресурс (если его нет россыпью)
    pub(super) fn archive_of(&mut self, kind: &str, rel: &str) -> Option<PathBuf> {
        self.ensure_index();
        let e = self.idx.as_ref()?.get(&format!("{}\\{}", kind, rel.replace('/', "\\")).to_lowercase())?;
        self.bsas.get(e.bsa).cloned()
    }

    pub(super) fn contains_archive(&mut self, kind: &str, rel: &str) -> bool {
        self.ensure_index();
        self.idx.as_ref().is_some_and(|i| i.contains_key(&format!("{}\\{}",kind, rel.replace('/', "\\")).to_lowercase()))
    }

    pub(super) fn exists(&mut self, kind: &str, rel: &str) -> bool {
        !rel.is_empty() && (self.loose(kind, rel).is_some() || self.contains_archive(kind, rel))
    }

    /// Loose resources override BSA resources. Within each set, later sources win.
    pub fn read(&mut self, kind: &str, rel: &str) -> Option<Vec<u8>> {
        if rel.trim().is_empty() { return None; }
        if let Some(path) = self.loose(kind, rel) { return std::fs::read(path).ok(); }
        self.ensure_index();
        let key = format!("{}\\{}", kind, rel.replace('/', "\\")).to_lowercase();
        let e = self.idx.as_ref()?.get(&key)?;
        let mut f = std::fs::File::open(&self.bsas[e.bsa]).ok()?;
        f.seek(SeekFrom::Start(e.off)).ok()?;
        if e.off.saturating_add(e.size) > f.metadata().map(|m| m.len()).unwrap_or(0) { return None; }
        let mut buf = vec![0u8; e.size as usize];
        f.read_exact(&mut buf).ok()?;
        Some(buf)
    }

    pub fn resolve(&mut self, kind: &str, input: &str) -> Result<String, String> {
        let mut rel = input.trim().replace('/', "\\");
        if rel.is_empty() { return Ok(String::new()); }
        if Path::new(&rel).is_absolute() {
            rel = self.relative_file(kind, Path::new(&rel)).ok_or_else(|| format!("outside:{kind}"))?;
        } else {
            for prefix in [format!("data files\\{}\\", kind.to_lowercase()), format!("{}\\", kind.to_lowercase())] {
                if rel.to_lowercase().starts_with(&prefix) { rel = rel[prefix.len()..].to_string(); break; }
            }
        }
        if rel.starts_with('\\') || rel.contains(':') || rel.split('\\').any(|p| p == "..") {
            return Err(format!("outside:{kind}"));
        }
        if self.exists(kind, &rel) { return Ok(rel); }
        if kind == "Icons" {
            if let Some((stem, _)) = rel.rsplit_once('.') {
                if ["tga", "dds", "bmp"].iter().any(|ext| self.exists(kind, &format!("{stem}.{ext}"))) { return Ok(rel); }
            }
        }
        Err(format!("notfound:{kind}\\{rel}"))
    }

    fn image_path(rel: &str) -> String {
        let rel = rel.replace('/', "\\");
        // Some authored NIFs start the standard texture directory with a separator.
        let relative = rel.trim_start_matches('\\');
        if relative.get(..9).is_some_and(|p| p.eq_ignore_ascii_case("textures\\")) { return relative[9..].to_string(); }
        rel
    }
    /// файлы, где может лежать картинка, в порядке поиска
    fn image_names(kind: &str, rel: &str) -> Vec<String> {
        let mut cand = vec![rel.to_owned()];
        if let Some(dot) = rel.rfind('.') { for ext in ["tga", "dds", "bmp"] { cand.push(format!("{}.{ext}", &rel[..dot])); } }
        // как в игре: текстура, которой нет в своей папке, берётся по имени файла из корня Textures
        if kind.eq_ignore_ascii_case("textures") { if let Some((_, file)) = rel.rsplit_once('\\') {
            if let Some((stem, _)) = file.rsplit_once('.') { cand.push(format!("{stem}.dds")); cand.push(file.to_owned()); cand.push(format!("{stem}.tga")); }
        } }
        cand
    }
    /// нераспакованный файл текстуры, найденный так же, как в rgba
    pub(super) fn packed(&mut self, kind: &str, rel: &str) -> Option<Vec<u8>> {
        Self::image_names(kind, &Self::image_path(rel)).into_iter().find_map(|c| self.read(kind, &c))
    }

    /// текстура модели как массив RGBA (для превью)
    pub fn rgba(&mut self, kind: &str, rel: &str) -> Option<std::rc::Rc<super::nifview::TexImg>> {
        let rel = Self::image_path(rel);
        let key = format!("{kind}\\{rel}").to_lowercase();
        if let Some(t) = self.imgs.get(&key) { return t.clone(); }
        let mut res = None;
        for c in Self::image_names(kind, &rel) {
            let Some(bytes) = self.read(kind, &c) else { continue };
            if let Some(t) = decode_tex(&bytes) { res = Some(std::rc::Rc::new(t)); break; }
        }
        // распакованные текстуры занимают по мегабайту и больше: кэш не растёт без предела (что ещё нужно, перечитается)
        const IMG_BUDGET: usize = 384 << 20;
        if let Some(t) = &res { self.imgs_bytes += t.rgba.len(); }
        if self.imgs_bytes > IMG_BUDGET { self.imgs.clear(); self.imgs_bytes = res.as_ref().map_or(0, |t| t.rgba.len()); }
        self.imgs.insert(key, res.clone());
        res
    }

    pub(super) fn icon_editor_path(&mut self, rel: &str) -> Result<PathBuf, String> {
        use super::i18n::tl;
        let rel = self.resolve("Icons", rel).map_err(|_| tl("Icon file could not be opened").to_owned())?;
        let mut paths = vec![rel.clone()];
        if let Some((stem, _)) = rel.rsplit_once('.') {
            for extension in ["dds", "tga", "bmp"] {
                let candidate = format!("{stem}.{extension}");
                if !candidate.eq_ignore_ascii_case(&rel) { paths.push(candidate); }
            }
        }

        for rel in paths {
            if let Some(path) = self.loose("Icons", &rel) { return Ok(path); }
            if let Some(bytes) = self.read("Icons", &rel) {
                use std::hash::{Hash, Hasher};
                let mut id = std::collections::hash_map::DefaultHasher::new();
                rel.to_lowercase().hash(&mut id);
                bytes.hash(&mut id);
                let dir = std::env::temp_dir().join("MFRCS_icons").join(format!("{:016x}", id.finish()));
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let name = rel.rsplit(['\\', '/']).next().unwrap_or_default();
                let path = dir.join(name);
                if !path.exists() { std::fs::write(&path, bytes).map_err(|e| e.to_string())?; }
                return Ok(path);
            }
        }
        Err(tl("Icon file could not be opened").to_owned())
    }

    pub fn texture(&mut self, ctx: &egui::Context, kind: &str, rel: &str) -> Option<egui::TextureHandle> {
        let key = format!("{kind}\\{rel}").to_lowercase();
        if let Some(t) = self.tex.get(&key) { return t.clone(); }
        let t = self.load(ctx, kind, rel);
        if self.tex.len() > 3000 { self.tex.clear(); } // предел кэша иконок/текстур
        self.tex.insert(key, t.clone());
        t
    }

    fn load(&mut self, ctx: &egui::Context, kind: &str, rel: &str) -> Option<egui::TextureHandle> {
        let mut bytes = self.read(kind, rel);
        if bytes.is_none() {
            // CS пробует и другое расширение (tga <-> dds)
            if let Some(dot) = rel.rfind('.') {
                for ext in ["tga", "dds", "bmp"] {
                    if rel[dot + 1..].eq_ignore_ascii_case(ext) { continue; }
                    let alt = format!("{}.{ext}", &rel[..dot]);
                    if let Some(b) = self.read(kind, &alt) { bytes = Some(b); break; }
                }
            }
        }
        let image = decode_tex(&bytes?)?;
        let ci = egui::ColorImage::from_rgba_unmultiplied([image.w, image.h], &image.rgba);
        Some(ctx.load_texture(format!("{kind}/{rel}"), ci, if kind == "Icons" { egui::TextureOptions::NEAREST } else { egui::TextureOptions::LINEAR }))
    }
}

/// распознаёт формат по содержимому, а не по расширению; несжатые DDS разбирает сам
pub(super) fn decode_tex(b: &[u8]) -> Option<super::nifview::TexImg> {
    use super::nifview::TexImg;
    if b.len() > 128 && &b[0..4] == b"DDS " {
        // DXT1 хранит прозрачный цвет в самих блоках, а библиотека отдаёт его чёрным без альфы: разбираем сами
        if &b[84..88] == b"DXT1" && u32::from_le_bytes([b[80], b[81], b[82], b[83]]) & 4 != 0 {
            let size = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize;
            if let Some(rgba) = bcn(&b[128..], size(16), size(12), b"DXT1") { return Some(TexImg { w: size(16), h: size(12), rgba }); }
        }
        if let Ok(img) = image::load_from_memory_with_format(b, image::ImageFormat::Dds) {
            let img = img.to_rgba8();
            return Some(TexImg { w: img.width() as usize, h: img.height() as usize, rgba: img.into_raw() });
        }
        let u = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let (h, w, bits) = (u(12) as usize, u(16) as usize, u(88) as usize);
        // сжатые форматы, которые не принял декодер библиотеки (нестандартная шапка и т.п.)
        if u(80) & 4 != 0 {
            let mut four = [b[84], b[85], b[86], b[87]];
            let mut off = 128;
            if &four == b"DX10" && b.len() > 148 { four = match u(128) { 71 | 72 => *b"DXT1", 74 | 75 => *b"DXT3", 77 | 78 => *b"DXT5", 80 | 81 => *b"ATI1", 83 | 84 => *b"ATI2", _ => four }; off = 148; }
            if let Some(rgba) = bcn(&b[off.min(b.len())..], w, h, &four) { return Some(TexImg { w, h, rgba }); }
        }
        // несжатые с яркостью (L8, A8L8)
        if u(80) & 0x20000 != 0 && (bits == 8 || bits == 16) && w > 0 && h > 0 && w <= 8192 && h <= 8192 && b.len() >= 128 + w * h * bits / 8 {
            let bpp = bits / 8;
            let mut out = Vec::with_capacity(w * h * 4);
            for i in 0..w * h { let l = b[128 + i * bpp]; let a = if bpp == 2 { b[128 + i * bpp + 1] } else { 255 }; out.extend_from_slice(&[l, l, l, a]); }
            return Some(TexImg { w, h, rgba: out });
        }
        let (rm, gm, bm, am) = (u(92), u(96), u(100), u(104));
        if w == 0 || h == 0 || w > 8192 || h > 8192 || ![16, 24, 32].contains(&bits) || rm | gm | bm == 0 { return None; }
        let bpp = bits / 8;
        if b.len() < 128 + w * h * bpp { return None; }
        let ch = |v: u32, m: u32| -> u8 {
            if m == 0 { return 255; }
            let sh = m.trailing_zeros();
            let n = (m >> sh).count_ones();
            let x = (v & m) >> sh;
            ((x as u64 * 255) / ((1u64 << n) - 1)) as u8
        };
        let mut out = Vec::with_capacity(w * h * 4);
        for i in 0..w * h {
            let o = 128 + i * bpp;
            let mut v = 0u32;
            for k in 0..bpp { v |= (b[o + k] as u32) << (8 * k); }
            out.extend_from_slice(&[ch(v, rm), ch(v, gm), ch(v, bm), if am == 0 { 255 } else { ch(v, am) }]);
        }
        return Some(TexImg { w, h, rgba: out });
    }
    let fmt = if b.starts_with(b"BM") { image::ImageFormat::Bmp } else { image::ImageFormat::Tga };
    let img = image::load_from_memory_with_format(b, fmt).ok()?.to_rgba8();
    Some(TexImg { w: img.width() as usize, h: img.height() as usize, rgba: img.into_raw() })
}


fn c565(c: u16) -> [u8; 3] {
    let (r, g, b) = ((c >> 11) & 31, (c >> 5) & 63, c & 31);
    [((r * 255 + 15) / 31) as u8, ((g * 255 + 31) / 63) as u8, ((b * 255 + 15) / 31) as u8]
}

/// первый уровень BC1/BC2/BC3/BC4/BC5 в RGBA8
fn bcn(d: &[u8], w: usize, h: usize, four: &[u8; 4]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || w > 8192 || h > 8192 { return None; }
    let (bs, kind) = match four { b"DXT1" => (8, 1), b"DXT2" | b"DXT3" => (16, 3), b"DXT4" | b"DXT5" => (16, 5), b"ATI1" | b"BC4U" => (8, 4), b"ATI2" | b"BC5U" => (16, 6), _ => return None };
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    if d.len() < bw * bh * bs { return None; }
    let mut out = vec![255u8; w * h * 4];
    let alpha_tab = |a0: u8, a1: u8| -> [u8; 8] {
        let (x, y) = (a0 as u32, a1 as u32);
        let mut t = [a0, a1, 0, 0, 0, 0, 0, 0];
        if x > y { for i in 1..7u32 { t[1 + i as usize] = (((7 - i) * x + i * y) / 7) as u8; } }
        else { for i in 1..5u32 { t[1 + i as usize] = (((5 - i) * x + i * y) / 5) as u8; } t[6] = 0; t[7] = 255; }
        t
    };
    for by in 0..bh {
        for bx in 0..bw {
            let blk = &d[(by * bw + bx) * bs..];
            let mut px = [[0u8, 0, 0, 255]; 16];
            if kind == 4 || kind == 6 {
                for ch in 0..if kind == 6 { 2 } else { 1 } {
                    let o = &blk[ch * 8..];
                    let t = alpha_tab(o[0], o[1]);
                    let mut bits = 0u64; for k in 0..6 { bits |= (o[2 + k] as u64) << (8 * k); }
                    for i in 0..16 { let v = t[((bits >> (3 * i)) & 7) as usize]; if kind == 4 { px[i] = [v, v, v, 255]; } else { px[i][ch] = v; } }
                }
                if kind == 6 { for p in px.iter_mut() { let x = p[0] as f32 / 127.5 - 1.0; let y = p[1] as f32 / 127.5 - 1.0; let z = (1.0 - x * x - y * y).max(0.0).sqrt(); p[2] = ((z * 0.5 + 0.5) * 255.0) as u8; } }
            } else {
                let cb = if kind == 1 { blk } else { &blk[8..] };
                let (c0, c1) = (u16::from_le_bytes([cb[0], cb[1]]), u16::from_le_bytes([cb[2], cb[3]]));
                let (p0, p1) = (c565(c0), c565(c1));
                let mut pal = [[0u8; 4]; 4];
                pal[0] = [p0[0], p0[1], p0[2], 255]; pal[1] = [p1[0], p1[1], p1[2], 255];
                if c0 > c1 || kind != 1 {
                    for k in 0..3 { pal[2][k] = ((2 * p0[k] as u32 + p1[k] as u32) / 3) as u8; pal[3][k] = ((p0[k] as u32 + 2 * p1[k] as u32) / 3) as u8; }
                    pal[2][3] = 255; pal[3][3] = 255;
                } else {
                    for k in 0..3 { pal[2][k] = ((p0[k] as u32 + p1[k] as u32) / 2) as u8; }
                    pal[2][3] = 255; pal[3] = [0, 0, 0, 0];
                }
                let idx = u32::from_le_bytes([cb[4], cb[5], cb[6], cb[7]]);
                for i in 0..16 { px[i] = pal[((idx >> (2 * i)) & 3) as usize]; }
                if kind == 3 { for i in 0..16 { let v = (blk[i / 2] >> (4 * (i % 2))) & 15; px[i][3] = v * 17; } }
                if kind == 5 {
                    let t = alpha_tab(blk[0], blk[1]);
                    let mut bits = 0u64; for k in 0..6 { bits |= (blk[2 + k] as u64) << (8 * k); }
                    for i in 0..16 { px[i][3] = t[((bits >> (3 * i)) & 7) as usize]; }
                }
            }
            for i in 0..16 {
                let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                if x < w && y < h { let o = (y * w + x) * 4; out[o..o + 4].copy_from_slice(&px[i]); }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
#[test]
fn dxt1_keeps_its_transparent_color() {
    let mut dds = vec![0u8; 128];
    dds[..4].copy_from_slice(b"DDS ");
    for (o, v) in [(4usize, 124u32), (8, 0x1007), (12, 4), (16, 4), (76, 32), (80, 4), (108, 0x1000)] { dds[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
    dds[84..88].copy_from_slice(b"DXT1");
    // color0 <= color1: четвёртый номер палитры — прозрачный; первая строка блока прозрачная, остальные белые
    dds.extend([0x00, 0x00, 0xFF, 0xFF, 0xFF, 0x55, 0x55, 0x55]);
    let img = decode_tex(&dds).unwrap();
    assert!(img.rgba[..16].chunks(4).all(|p| p[3] == 0));
    assert!(img.rgba[16..].chunks(4).all(|p| p == [255; 4]));
    // color0 > color1: прозрачности нет
    dds[128..132].copy_from_slice(&[0xFF, 0xFF, 0x00, 0x00]);
    assert!(decode_tex(&dds).unwrap().rgba.chunks(4).all(|p| p[3] == 255));
}
