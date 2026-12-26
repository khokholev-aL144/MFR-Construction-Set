//! превью модели: разбор NIF 4.0.0.2 (Morrowind) и простой программный рендер (ортографика, z-буфер, текстура + свет)
use std::collections::HashMap;
use std::rc::Rc;

pub struct TexImg { pub w: usize, pub h: usize, pub rgba: Vec<u8> }

struct Rd<'a> { b: &'a [u8], p: usize }
impl<'a> Rd<'a> {
    fn u8(&mut self) -> Result<u8, String> { let v = *self.b.get(self.p).ok_or("eof")?; self.p += 1; Ok(v) }
    fn u16(&mut self) -> Result<u16, String> { let s = self.b.get(self.p..self.p + 2).ok_or("eof")?; self.p += 2; Ok(u16::from_le_bytes([s[0], s[1]])) }
    fn u32(&mut self) -> Result<u32, String> { let s = self.b.get(self.p..self.p + 4).ok_or("eof")?; self.p += 4; Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]])) }
    fn i32(&mut self) -> Result<i32, String> { Ok(self.u32()? as i32) }
    fn f32(&mut self) -> Result<f32, String> { Ok(f32::from_bits(self.u32()?)) }
    fn skip(&mut self, n: usize) -> Result<(), String> { if self.p + n > self.b.len() { return Err("eof".into()); } self.p += n; Ok(()) }
    fn string(&mut self) -> Result<String, String> {
        let n = self.u32()? as usize;
        if n > 4096 { return Err("string".into()); }
        let s = self.b.get(self.p..self.p + n).ok_or("eof")?;
        self.p += n;
        Ok(String::from_utf8_lossy(s).to_string())
    }
    fn v3(&mut self) -> Result<[f32; 3], String> { Ok([self.f32()?, self.f32()?, self.f32()?]) }
}

#[derive(Default, Clone)]
struct Obj {
    name: String,
    hidden: bool,
    t: [f32; 3],
    r: [[f32; 3]; 3],
    s: f32,
    props: Vec<i32>,
    /// первый контроллер в цепочке (-1 - нет)
    ctrl: i32,
    flags: u16,
}

enum Block {
    Node { o: Obj, children: Vec<i32>, collision: bool, switch: Option<usize>, effects: Vec<i32>, bill: bool },
    Shape { o: Obj, data: i32, skin: i32 },
    Skin { data: i32, bones: Vec<i32> },
    SkinData { all: Xf, bones: Vec<([[f32; 3]; 3], [f32; 3], f32, Vec<(u16, f32)>)> },
    Data { v: Vec<[f32; 3]>, n: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, extra_uv: Vec<Vec<[f32; 2]>>, tris: Vec<[u16; 3]>, col: Vec<[f32; 4]> },
    PData { v: Vec<[f32; 3]>, sizes: Vec<f32>, radius: f32, active: usize, nump: usize },
    Tex { base: i32, clamp: u32, detail: Option<DetailSlot>, decal: Option<DetailSlot>, glow: Option<DetailSlot>, bump: Option<BumpSlot> },
    /// NiTextureEffect: карта окружения (env map) и ее текстура
    TexEffect { src: i32, env: bool },
    Source { file: String },
    Material { ambient: [f32; 3], diffuse: [f32; 3], emissive: [f32; 3], alpha: f32 },
    Alpha { flags: u16, thr: u8 },
    Stencil { two: bool },
    /// контроллер: следующий в цепочке и данные (у NiVisController - видимость в первом ключе)
    Ctrl { next: i32, data: i32, vis: bool },
    VisData { first: Option<bool> },
    Other,
}

fn key_group(r: &mut Rd, vals: usize) -> Result<(), String> {
    let n = r.u32()? as usize;
    if n == 0 { return Ok(()); }
    let kind = r.u32()?;
    let per = 4 + 4 * vals + match kind { 2 => 8 * vals, 3 => 12, _ => 0 };
    r.skip(n.checked_mul(per).ok_or("keys")?)
}

fn obj_net(r: &mut Rd) -> Result<String, String> { let n = r.string()?; r.i32()?; r.i32()?; Ok(n) }
fn obj_net_c(r: &mut Rd) -> Result<(String, i32), String> { let n = r.string()?; r.i32()?; let c = r.i32()?; Ok((n, c)) }

fn av_object(r: &mut Rd) -> Result<Obj, String> {
    let (name, ctrl) = obj_net_c(r)?;
    let flags = r.u16()?;
    let t = r.v3()?;
    let mut m = [[0f32; 3]; 3];
    for i in 0..3 { for j in 0..3 { m[i][j] = r.f32()?; } }
    let s = r.f32()?;
    r.skip(12)?; // скорость
    let np = r.u32()? as usize;
    if np > 256 { return Err("props".into()); }
    let mut props = vec![];
    for _ in 0..np { props.push(r.i32()?); }
    if r.u32()? != 0 {
        match r.u32()? {
            0 => r.skip(16)?,
            1 => r.skip(60)?,
            2 => r.skip(32)?,
            _ => return Err("bound".into()),
        }
    }
    Ok(Obj { name, hidden: flags & 1 != 0, t, r: m, s, props, ctrl, flags })
}

pub fn debug_types(bytes: &[u8]) -> Vec<String> {
    let mut out = vec![];
    let nl = bytes.iter().position(|&c| c == 0x0A).unwrap_or(0);
    let mut r = Rd { b: bytes, p: nl + 1 };
    let _ = r.u32(); let nb = r.u32().unwrap_or(0);
    out.push(format!("blocks={nb}"));
    out
}

fn header_at(b: &[u8], p: usize) -> bool {
    let Some(s) = b.get(p..p + 4) else { return false };
    let n = u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize;
    if !(4..=40).contains(&n) { return false; }
    let Some(name) = b.get(p + 4..p + 4 + n) else { return false };
    if !name.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_') { return false; }
    name.starts_with(b"Ni") || name.starts_with(b"Root") || name.starts_with(b"Avoid") || name.starts_with(b"Bs") || name.starts_with(b"BS")
}

/// следующий блок начинается с корректного имени типа (или это конец файла/хвост со списком корней)
fn plausible_next(r: &Rd) -> bool {
    header_at(r.b, r.p) || r.b.len().saturating_sub(r.p) <= 4 + 4 * 64
}

/// пропуск блока неизвестного типа: ищем начало следующего блока по имени типа
fn resync(r: &mut Rd) -> bool {
    let mut p = r.p;
    while p + 8 <= r.b.len() {
        if header_at(r.b, p) { r.p = p; return true; }
        p += 1;
    }
    false
}

thread_local! { pub static NIF_WARN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) }; }
/// предупреждения последнего разбора NIF: пропущенные блоки неизвестных типов и обрыв разбора
pub fn take_warnings() -> Vec<String> { NIF_WARN.with(|w| std::mem::take(&mut *w.borrow_mut())) }
#[derive(Clone, Copy)]
struct DetailSlot { source: i32, clamp: u32, uv_set: usize }

#[derive(Clone, Copy)]
struct BumpSlot {
    texture: DetailSlot,
    luma: [f32; 2],
    matrix: [f32; 4],
}


fn btype(b: &Block) -> &'static str { match b { Block::Node { .. } => "Node", Block::Shape { .. } => "Shape", Block::Data { .. } => "Data", Block::Tex { .. } => "Tex", Block::Source { .. } => "Source", Block::Material { .. } => "Material", Block::Alpha { .. } => "Alpha", _ => "Other" } }
fn warn(s: String) { NIF_WARN.with(|w| { let mut w = w.borrow_mut(); if !w.contains(&s) && w.len() < 20 { w.push(s); } }); }

fn parse(bytes: &[u8]) -> Result<(Vec<Block>, Vec<i32>), String> {
    VISIT_BUDGET.with(|b| b.set(400_000));
    let nl = bytes.iter().position(|&c| c == 0x0A).ok_or((if super::i18n::is_ru() { "не NIF" } else { "not a NIF" }))?;
    if !bytes.starts_with(b"NetImmerse File Format") { return Err((if super::i18n::is_ru() { "не NIF" } else { "not a NIF" }).into()); }
    let mut r = Rd { b: bytes, p: nl + 1 };
    let ver = r.u32()?;
    if ver != 0x04000002 && ver != 0x04000000 { return Err((if super::i18n::is_ru() { format!("версия NIF {ver:#x} не поддерживается") } else { format!("NIF version {ver:#x} is not supported") })); }
    let nb = r.u32()? as usize;
    if nb > 100_000 { return Err("blocks".into()); }
    let mut blocks: Vec<Block> = vec![];
    for _ in 0..nb {
        let ty = match r.string() { Ok(t) => t, Err(_) => break };
        let res: Result<Block, String> = (|| {
            Ok(match ty.as_str() {
                "NiNode" | "NiCollisionSwitch" | "NiBSAnimationNode" | "NiBSParticleNode" | "NiBillboardNode" | "RootCollisionNode" | "AvoidNode" | "NiSwitchNode" | "NiLODNode" | "NiSortAdjustNode" => {
                    let o = av_object(&mut r)?;
                    let nc = r.u32()? as usize;
                    if nc > 100_000 { return Err("children".into()); }
                    let mut ch = vec![];
                    for _ in 0..nc { ch.push(r.i32()?); }
                    let ne = r.u32()? as usize;
                    if ne > 10_000 { return Err("effects".into()); }
                    let mut effects = vec![];
                    for _ in 0..ne { effects.push(r.i32()?); }
                    let sw = match ty.as_str() {
                        "NiSwitchNode" => Some(r.u32()? as usize),
                        "NiLODNode" => Some(0),
                        _ => None,
                    };
                    if ty == "NiLODNode" { r.skip(16)?; let n = r.u32()? as usize; if n > 1000 { return Err("lod".into()); } r.skip(n * 8)?; }
                    Block::Node { collision: ty == "RootCollisionNode" || ty == "AvoidNode", o, children: ch, switch: sw, effects, bill: ty == "NiBillboardNode" }
                }
                "NiAmbientLight" | "NiDirectionalLight" | "NiPointLight" | "NiSpotLight" => {
                    av_object(&mut r)?;
                    r.skip(4 + 36)?;
                    if ty == "NiPointLight" { r.skip(12)?; }
                    if ty == "NiSpotLight" { r.skip(12 + 8)?; }
                    Block::Other
                }
                "NiTriShape" | "NiTriStrips" | "NiParticles" | "NiRotatingParticles" | "NiAutoNormalParticles" => {
                    let o = av_object(&mut r)?;
                    let d = r.i32()?;
                    let sk = r.i32()?;
                    Block::Shape { o, data: d, skin: sk }
                }
                "NiTriShapeData" | "NiTriStripsData" => {
                    let nv = r.u16()? as usize;
                    let mut v = vec![];
                    if r.u32()? != 0 { for _ in 0..nv { v.push(r.v3()?); } }
                    let mut n = vec![];
                    if r.u32()? != 0 { for _ in 0..nv { n.push(r.v3()?); } }
                    r.skip(16)?; // центр и радиус
                    let mut col = vec![];
                    if r.u32()? != 0 { for _ in 0..nv { col.push([r.f32()?, r.f32()?, r.f32()?, r.f32()?]); } }
                    let nuv = r.u16()? as usize;
                    let has_uv = r.u32()? != 0;
                    let mut uv = vec![];
                    let mut extra_uv = vec![];
                    if has_uv {
                        if nuv > 63 { return Err("uv sets".into()); }
                        let end = r.p.checked_add(8 * nv * nuv).ok_or("uv data")?;
                        if end > r.b.len() { return Err("uv data".into()); }
                        for set in 0..nuv {
                            let coords = if set == 0 { &mut uv } else {
                                extra_uv.push(Vec::new());
                                extra_uv.last_mut().unwrap()
                            };
                            for _ in 0..nv { coords.push([r.f32()?, r.f32()?]); }
                        }
                    }
                    let nt = r.u16()? as usize;
                    let mut tris = vec![];
                    if ty == "NiTriStripsData" {
                        // полосы треугольников: чётные треугольники берутся с обратным порядком вершин
                        let ns = r.u16()? as usize;
                        let mut lens = vec![];
                        for _ in 0..ns { lens.push(r.u16()? as usize); }
                        for k in lens {
                            let mut p = Vec::with_capacity(k);
                            for _ in 0..k { p.push(r.u16()?); }
                            for i in 2..k {
                                let (a, b, c) = (p[i - 2], p[i - 1], p[i]);
                                if a == b || b == c || a == c { continue; }
                                tris.push(if i % 2 == 0 { [a, b, c] } else { [a, c, b] });
                            }
                        }
                    } else {
                        r.u32()?;
                        for _ in 0..nt { tris.push([r.u16()?, r.u16()?, r.u16()?]); }
                        let ng = r.u16()? as usize;
                        for _ in 0..ng { let k = r.u16()? as usize; r.skip(2 * k)?; }
                    }
                    Block::Data { v, n, uv, extra_uv, tris, col }
                }
                "NiParticlesData" | "NiRotatingParticlesData" | "NiAutoNormalParticlesData" => {
                    let start = r.p;
                    let mut res = None;
                    for with_rot in [ty == "NiRotatingParticlesData", false] {
                        r.p = start;
                        let one = (|| -> Result<(Block, bool), String> {
                            let nv = r.u16()? as usize;
                            let mut v = vec![];
                            if r.u32()? != 0 { for _ in 0..nv { v.push(r.v3()?); } }
                            if r.u32()? != 0 { r.skip(12 * nv)?; }
                            r.skip(16)?;
                            if r.u32()? != 0 { r.skip(16 * nv)?; }
                            let nuv = r.u16()? as usize;
                            if r.u32()? != 0 { r.skip(8 * nv * nuv)?; }
                            let nump = r.u16()? as usize;
                            let radius = r.f32()?;
                            let active = r.u16()? as usize;
                            let mut sizes = vec![];
                            if r.u32()? != 0 { for _ in 0..nv { sizes.push(r.f32()?); } }
                            if with_rot && r.u32()? != 0 { r.skip(16 * nv)?; }
                            Ok((Block::PData { v, sizes, radius, active, nump }, plausible_next(&r)))
                        })();
                        if let Ok((b, ok)) = one { if ok { res = Some(b); break; } if res.is_none() { res = Some(b); } }
                    }
                    res.ok_or_else(|| "particles".to_string())?
                }
                "NiTexturingProperty" => {
                    obj_net(&mut r)?;
                    r.u16()?; let apply = r.u32()?;
                    let cnt = r.u32()? as usize;
                    let mut slots: Vec<(usize, i32)> = Vec::new();
                    if cnt > 16 { return Err("tex".into()); }
                    let mut base = -1;
                    let mut clamp = 3;
                    let mut detail = None;
                    let mut decal = None;
                    let mut glow = None;
                    let mut bump = None;
                    for i in 0..cnt {
                        if r.u32()? != 0 {
                            let src = r.i32()?;
                            let cl = r.u32()?;
                            r.skip(4)?; // filter mode
                            let uv_set = r.u32()? as usize;
                            r.skip(6)?;
                            if i == 2 && src >= 0 { detail = Some(DetailSlot { source: src, clamp: cl, uv_set }); }
                            if i == 4 && src >= 0 { glow = Some(DetailSlot { source: src, clamp: cl, uv_set }); }
                            if i == 6 && src >= 0 { decal = Some(DetailSlot { source: src, clamp: cl, uv_set }); }
                            slots.push((i, src));
                            if i == 0 { base = src; clamp = cl; }
                            if i == 5 {
                                let luma = [r.f32()?, r.f32()?];
                                let matrix = [r.f32()?, r.f32()?, r.f32()?, r.f32()?];
                                if src >= 0 && luma.iter().chain(&matrix).all(|f| f.is_finite()) {
                                    bump = Some(BumpSlot { texture: DetailSlot { source: src, clamp: cl, uv_set }, luma, matrix });
                                }
                            }
                        }
                    }
                    if std::env::var_os("NIFDBG").is_some() { eprintln!("texprop #{} apply={} slots={:?}", blocks.len(), apply, slots); }
                    Block::Tex { base, clamp, detail, decal, glow, bump }
                }
                "NiTextureEffect" => {
                    let _ = av_object(&mut r)?;
                    let na = r.u32()? as usize;
                    if na > 10_000 { return Err("effect".into()); }
                    r.skip(4 * na)?;
                    r.skip(36 + 12 + 4 + 4)?;
                    let kind = r.u32()?;
                    let _coord = r.u32()?;
                    let src = r.i32()?;
                    r.skip(1 + 16 + 2 + 2 + 2)?;
                    Block::TexEffect { src, env: kind == 2 }
                }
                "NiTextureProperty" => {
                    obj_net(&mut r)?;
                    r.u16()?;
                    Block::Tex { base: r.i32()?, clamp: 3, detail: None, decal: None, glow: None, bump: None }
                }
                "NiImage" => {
                    let external = r.u8()? != 0;
                    let file = if external { r.string()? } else { r.i32()?; String::new() };
                    r.skip(8)?;
                    if external { Block::Source { file } } else { Block::Other }
                }
                "NiParticleSystemController" => {
                    let next = r.i32()?;
                    // Count and active count precede 40-byte particle records in NIF 4.
                    r.skip(133)?;
                    let count = r.u16()? as usize;
                    r.skip(2 + count * 40 + 13)?;
                    Block::Ctrl { next, data: -1, vis: false }
                }
                "NiSourceTexture" => {
                    obj_net(&mut r)?;
                    let ext = r.u8()?;
                    let mut file = String::new();
                    if ext != 0 { file = r.string()?; } else { return Err((if super::i18n::is_ru() { "встроенная текстура" } else { "embedded texture" }).into()); }
                    r.skip(12 + 1)?;
                    Block::Source { file }
                }
                "NiMaterialProperty" => {
                    obj_net(&mut r)?;
                    r.u16()?;
                    let ambient = r.v3()?.map(|c| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 });
                    let d = r.v3()?; let d = [d[0].clamp(0.0, 1.0), d[1].clamp(0.0, 1.0), d[2].clamp(0.0, 1.0)];
                    r.skip(12)?;
                    let emissive = r.v3()?.map(|c| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 });
                    r.skip(4)?;
                    let al = r.f32()?;
                    Block::Material { ambient, diffuse: d, emissive, alpha: if al.is_finite() { al.clamp(0.0, 1.0) } else { 1.0 } }
                }
                "NiAlphaProperty" => { obj_net(&mut r)?; let f = r.u16()?; let t = r.u8()?; Block::Alpha { flags: f, thr: t } }
                "NiZBufferProperty" | "NiSpecularProperty" | "NiWireframeProperty" | "NiDitherProperty" | "NiShadeProperty" => { obj_net(&mut r)?; r.skip(2)?; Block::Other }
                "NiVertexColorProperty" => { obj_net(&mut r)?; r.skip(10)?; Block::Other }
                "NiStencilProperty" => { obj_net(&mut r)?; r.skip(27)?; let dm = r.u32()?; Block::Stencil { two: dm == 3 } }
                "NiStringExtraData" => { r.i32()?; r.u32()?; r.string()?; Block::Other }
                "NiTextKeyExtraData" => {
                    r.i32()?; r.u32()?;
                    let n = r.u32()? as usize;
                    for _ in 0..n { r.f32()?; r.string()?; }
                    Block::Other
                }
                "NiKeyframeController" | "NiVisController" | "NiAlphaController" | "NiMaterialColorController" => { let next = r.i32()?; r.skip(2 + 16 + 4)?; let data = r.i32()?; Block::Ctrl { next, data, vis: ty == "NiVisController" } }
                "NiFlipController" => {
                    let next = r.i32()?;
                    r.skip(2 + 16 + 4 + 12)?;
                    let textures = r.u32()? as usize;
                    r.skip(textures.checked_mul(4).ok_or("flip textures")?)?;
                    Block::Ctrl { next, data: -1, vis: false }
                }
                "NiUVController" => { let next = r.i32()?; r.skip(2 + 16 + 4 + 2 + 4)?; Block::Ctrl { next, data: -1, vis: false } }
                "NiKeyframeData" => {
                    let n = r.u32()? as usize;
                    if n > 0 {
                        let ty = r.u32()?;
                        if ty == 4 { r.skip(4)?; for _ in 0..3 { key_group(&mut r, 1)?; } }
                        else { r.skip(n * (4 + 16 + if ty == 3 { 12 } else { 0 }))?; }
                    }
                    key_group(&mut r, 3)?;
                    key_group(&mut r, 1)?;
                    Block::Other
                }
                "NiVisData" => { let n = r.u32()? as usize; let mut first = None; for i in 0..n { r.f32()?; let v = r.u8()?; if i == 0 { first = Some(v != 0); } } Block::VisData { first } }
                "NiUVData" => { for _ in 0..4 { key_group(&mut r, 1)?; } Block::Other }
                "NiFloatData" => { key_group(&mut r, 1)?; Block::Other }
                "NiPosData" => { key_group(&mut r, 3)?; Block::Other }
                "NiColorData" => { key_group(&mut r, 4)?; Block::Other }
                "NiSkinInstance" => {
                    let data = r.i32()?;
                    r.skip(4)?;
                    let n = r.u32()? as usize;
                    if n > 10_000 { return Err("bones".into()); }
                    let mut bones = vec![];
                    for _ in 0..n { bones.push(r.i32()?); }
                    Block::Skin { data, bones }
                }
                "NiSkinData" => {
                    let mut am = [[0f32; 3]; 3];
                    for i in 0..3 { for j in 0..3 { am[i][j] = r.f32()?; } }
                    let at = r.v3()?;
                    let asc = r.f32()?;
                    let all = Xf { r: am, t: at, s: asc };
                    let n = r.u32()? as usize;
                    r.skip(4)?; // ссылка на skin partition
                    if n > 10_000 { return Err("bones".into()); }
                    let mut bones = vec![];
                    for _ in 0..n {
                        let mut m = [[0f32; 3]; 3];
                        for i in 0..3 { for j in 0..3 { m[i][j] = r.f32()?; } }
                        let t = r.v3()?;
                        let sc = r.f32()?;
                        r.skip(16)?;
                        let k = r.u16()? as usize;
                        let mut w = Vec::with_capacity(k);
                        for _ in 0..k { let vi = r.u16()?; let wt = r.f32()?; w.push((vi, wt)); }
                        bones.push((m, t, sc, w));
                    }
                    Block::SkinData { all, bones }
                }
                _ => { if resync(&mut r) { warn((if super::i18n::is_ru() { format!("пропущен блок {ty:?} (№{} после {:?})", blocks.len(), blocks.len().checked_sub(1).map(|i| btype(&blocks[i])).unwrap_or("")) } else { format!("skipped block {ty:?} (#{} after {:?})", blocks.len(), blocks.len().checked_sub(1).map(|i| btype(&blocks[i])).unwrap_or("")) })); Block::Other } else { return Err((if super::i18n::is_ru() { format!("тип блока {ty}") } else { format!("block type {ty}") })); } }
            })
        })();
        match res { Ok(b) => blocks.push(b), Err(e) => { warn(if super::i18n::is_ru() { format!("разбор оборвался на блоке {} ({ty}): {e}", blocks.len()) } else { format!("parsing stopped at block {} ({ty}): {e}", blocks.len()) }); if std::env::var("NIFDBG").is_ok() { eprintln!("stop at block {} ({ty}): {e}", blocks.len()); } break } }
    }
    // узлы, которые NiVisController в начале анимации держит скрытыми (молнии, вспышки), в TES CS не видны
    let hide: Vec<usize> = blocks.iter().enumerate().filter_map(|(i, b)| {
        let o = match b { Block::Node { o, .. } | Block::Shape { o, .. } => o, _ => return None };
        let mut c = o.ctrl; let mut n = 0;
        while c >= 0 && n < 16 {
            let Some(Block::Ctrl { next, data, vis }) = blocks.get(c as usize) else { break };
            if *vis { if let Some(Block::VisData { first: Some(false) }) = blocks.get(*data as usize) { return Some(i); } }
            c = *next; n += 1;
        }
        None
    }).collect();
    for i in hide { match &mut blocks[i] { Block::Node { o, .. } | Block::Shape { o, .. } => o.hidden = true, _ => {} } }
    let mut roots = vec![];
    if blocks.len() == nb {
        if let Ok(n) = r.u32() { for _ in 0..n.min(64) { if let Ok(x) = r.i32() { roots.push(x); } } }
    }
    if roots.is_empty() { roots.push(0); }
    Ok((blocks, roots))
}

#[derive(Clone, Copy)]
pub struct Xf { r: [[f32; 3]; 3], t: [f32; 3], s: f32 }
impl Xf {
    fn id() -> Xf { Xf { r: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], t: [0.; 3], s: 1.0 } }
    fn apply(&self, p: [f32; 3]) -> [f32; 3] {
        let mut o = [0f32; 3];
        for i in 0..3 { o[i] = (self.r[i][0] * p[0] + self.r[i][1] * p[1] + self.r[i][2] * p[2]) * self.s + self.t[i]; }
        o
    }
    fn rot(&self, p: [f32; 3]) -> [f32; 3] {
        let mut o = [0f32; 3];
        for i in 0..3 { o[i] = self.r[i][0] * p[0] + self.r[i][1] * p[1] + self.r[i][2] * p[2]; }
        o
    }
    fn then(&self, c: &Xf) -> Xf {
        // self * c: сначала c, потом self
        let mut r = [[0f32; 3]; 3];
        for i in 0..3 { for j in 0..3 { for k in 0..3 { r[i][j] += self.r[i][k] * c.r[k][j]; } } }
        let ct = self.apply(c.t);
        Xf { r, t: ct, s: self.s * c.s }
    }
}

/// мировые преобразования узлов (нужны костям для скининга)
// у повреждённой модели узел может ссылаться сам на себя или на предка: глубина ограничена, но дерево раздувается в степень, поэтому общий бюджет обходов на разбор
thread_local! { static VISIT_BUDGET: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
fn spend() -> bool { VISIT_BUDGET.with(|b| { let v = b.get(); if v == 0 { false } else { b.set(v - 1); true } }) }

fn node_worlds(blocks: &[Block], roots: &[i32]) -> HashMap<i32, Xf> {
    fn go(blocks: &[Block], idx: i32, xf: &Xf, out: &mut HashMap<i32, Xf>, depth: usize) {
        if idx < 0 || depth > 64 || !spend() { return; }
        if let Some(Block::Node { o, children, .. }) = blocks.get(idx as usize) {
            let w = xf.then(&Xf { r: o.r, t: o.t, s: o.s });
            out.insert(idx, w);
            for &c in children { go(blocks, c, &w, out, depth + 1); }
        }
    }
    let mut out = HashMap::new();
    for &r in roots { go(blocks, r, &Xf::id(), &mut out, 0); }
    out
}

/// узел NiBillboardNode: в игре и TES CS всё под ним повёрнуто к камере (+X узла — вправо, +Y — вверх, +Z — к зрителю).
/// `rel` — преобразование внутри узла, `pole` — узел только крутится вокруг вертикали
#[derive(Clone, Copy)]
struct Face { center: [f32; 3], rel: Xf, pole: bool }

impl Face {
    fn of(o: &Obj, w: &Xf) -> Option<Face> {
        let up = w.rot([0.0, 1.0, 0.0])[2];
        // режим — биты 5-6: 1 — вокруг своей оси Y (дальше умеем только стоящую вертикально), остальные — к камере
        match (o.flags >> 5) & 3 {
            1 if up < 0.95 => None,
            mode => Some(Face { center: w.t, rel: Xf { s: w.s, ..Xf::id() }, pole: mode == 1 }),
        }
    }
}

/// вершины и нормали скиннутой модели в позе по умолчанию: сумма по костям вес * (мир кости * преобразование кости из NiSkinData) * вершина
fn skinned(blocks: &[Block], skin: i32, v: &[[f32; 3]], nn: &[[f32; 3]], worlds: &HashMap<i32, Xf>) -> Option<(Vec<[f32; 3]>, Vec<[f32; 3]>)> {
    if skin < 0 { return None; }
    let Some(Block::Skin { data, bones }) = blocks.get(skin as usize) else { return None };
    let Some(Block::SkinData { bones: bd, .. }) = blocks.get(*data as usize) else { return None };
    let n = v.len();
    let (mut ov, mut on, mut ws) = (vec![[0f32; 3]; n], vec![[0f32; 3]; n], vec![0f32; n]);
    for (bi, (m, t, sc, wts)) in bd.iter().enumerate() {
        let Some(bw) = bones.get(bi).and_then(|b| worlds.get(b)) else { continue };
        let x = bw.then(&Xf { r: *m, t: *t, s: *sc });
        for &(vi, w) in wts {
            let i = vi as usize;
            if i >= n || w <= 0.0 { continue; }
            let p = x.apply(v[i]);
            for k in 0..3 { ov[i][k] += w * p[k]; }
            if let Some(nv) = nn.get(i) { let q = x.rot(*nv); for k in 0..3 { on[i][k] += w * q[k]; } }
            ws[i] += w;
        }
    }
    let mut any = false;
    for i in 0..n {
        if ws[i] > 1e-4 { any = true; for k in 0..3 { ov[i][k] /= ws[i]; } let l = (on[i][0] * on[i][0] + on[i][1] * on[i][1] + on[i][2] * on[i][2]).sqrt(); if l > 1e-6 { for k in 0..3 { on[i][k] /= l; } } }
        else { ov[i] = v[i]; on[i] = nn.get(i).copied().unwrap_or([0.0; 3]); }
    }
    if any { Some((ov, on)) } else { None }
}

#[derive(Clone, Copy)]
struct Mat { tex: Option<i32>, detail: Option<DetailSlot>, decal: Option<DetailSlot>, glow: Option<DetailSlot>, clamp: u32, col: [f32; 3], ambient: [f32; 3], emissive: [f32; 3], alpha: f32, mode: u8, thr: u8, two: bool, bump: Option<BumpSlot>, env: Option<i32> }

fn sample(tex: &TexImg, uv: [[f32; 2]; 3], bary: [f32; 3], clamp: u32) -> &[u8] {
    let coord = |axis: usize, size: usize, wrap: bool| {
        let c = bary[0] * uv[0][axis] + bary[1] * uv[1][axis] + bary[2] * uv[2][axis];
        let unit = if wrap { c - c.floor() } else { c.clamp(0.0, 0.9999) };
        ((unit * size as f32) as usize).min(size - 1)
    };
    let x = coord(0, tex.w, clamp & 2 != 0);
    let y = coord(1, tex.h, clamp & 1 != 0);
    &tex.rgba[(y * tex.w + x) * 4..][..4]
}

fn apply_props(blocks: &[Block], o: &Obj, mat: Mat) -> Mat {
    let mut m = mat;
    for &p in &o.props {
        match blocks.get(p as usize) {
            Some(Block::Tex { base, clamp, detail, decal, glow, bump }) if *base >= 0 => { m.tex = Some(*base); m.detail = *detail; m.decal = *decal; m.glow = *glow; m.clamp = *clamp; m.bump = *bump; }
            Some(Block::Material { ambient, diffuse, emissive, alpha }) => {
                m.ambient = *ambient; m.col = *diffuse; m.emissive = *emissive; m.alpha = *alpha;
            }
            Some(Block::Alpha { flags, thr }) => {
                m.mode = if flags & 1 != 0 { if (flags >> 5) & 0xF == 0 { 6 } else { 2 } } else if flags & 0x200 != 0 { 1 } else { 0 };
                m.thr = *thr;
            }
            Some(Block::Stencil { two }) => m.two = *two,
            _ => {}
        }
    }
    m
}

impl Mat {
    fn additive_ambient(&self) -> [f32; 3] {
        // Additive meshes can carry their tint entirely in the ambient channel.
        if self.mode == 6 && self.col == [0.0; 3] { self.ambient } else { [0.0; 3] }
    }
}

struct TriDetail { tex: Rc<TexImg>, uv: [[f32; 2]; 3], clamp: u32 }

struct Tri { v: [[f32; 3]; 3], n: [[f32; 3]; 3], uv: [[f32; 2]; 3], tex: Option<Rc<TexImg>>, detail: Option<TriDetail>, decal: Option<TriDetail>, glow: Option<TriDetail>, decal_alpha: [f32; 3], col: [f32; 3], emissive: [f32; 3], alpha: f32, mode: u8, thr: u8, two: bool, clamp: u32, fnm: [f32; 3] }

fn collect(blocks: &[Block], worlds: &HashMap<i32, Xf>, idx: i32, xf: &Xf, mat: Mat, loader: &mut dyn FnMut(&str) -> Option<Rc<TexImg>>, cache: &mut HashMap<i32, Option<Rc<TexImg>>>, out: &mut Vec<Tri>, depth: usize) {
    if idx < 0 || depth > 64 || !spend() { return; }
    let Some(b) = blocks.get(idx as usize) else { return };
    let local = |o: &Obj| Xf { r: o.r, t: o.t, s: o.s };
    let low = |n: &str| n.to_lowercase();
    match b {
        Block::Node { o, children, collision, switch, bill, .. } => {
            let n = low(&o.name);
            if *collision || o.hidden || n.contains("marker") || n.starts_with("bounding box") { return; }
            let mut transform = local(o);
            if depth == 0 && o.name.eq_ignore_ascii_case("blood_decal") { transform.s = 1.0; }
            let mut w = xf.then(&transform);
            if *bill && Face::of(o, &w).is_some_and(|f| !f.pole) { w.r = VIEW.get(); }
            let m = apply_props(blocks, o, mat);
            for (i, &ch) in children.iter().enumerate() {
                if switch.is_none_or(|selected| selected == i) {
                    collect(blocks, worlds, ch, &w, m, loader, cache, out, depth + 1);
                }
            }
        }
        Block::Shape { o, data, skin } => {
            let n = low(&o.name);
            if o.hidden || n.contains("marker") || n.starts_with("bounding box") { return; }
            let w = xf.then(&local(o));
            let m = apply_props(blocks, o, mat);
            let Some(Block::Data { v, n: nn, uv, extra_uv, tris, col: vertex_colors }) = blocks.get(*data as usize) else { return };
            let mut texture = |src: i32| {
                cache.entry(src).or_insert_with(|| match blocks.get(src as usize) { Some(Block::Source { file }) => loader(file), _ => None }).clone()
            };
            let img = m.tex.and_then(&mut texture);
            let mut layer = |slot: DetailSlot| {
                Some((texture(slot.source)?, detail_uv(uv, extra_uv, slot.uv_set)?, slot.clamp))
            };
            let detail = m.detail.and_then(&mut layer);
            let decal = m.decal.and_then(&mut layer);
            let glow = m.glow.and_then(&mut layer);
            if std::env::var("NIFDBG").is_ok() {
                let (mut a, mut b) = ([f32::MAX; 2], [f32::MIN; 2]);
                for t in uv { for k in 0..2 { a[k] = a[k].min(t[k]); b[k] = b[k].max(t[k]); } }
                let tf = m.tex.and_then(|t| match blocks.get(t as usize) { Some(Block::Source { file }) => Some(file.clone()), _ => None }); eprintln!("shape {} file={:?} skin={} tex={:?} clamp={} mode={} thr={} two={} col={:?} uv {:?}..{:?} tris={}", o.name, tf, skin, m.tex, m.clamp, m.mode, m.thr, m.two, m.col, a, b, tris.len());
            }
            let (wv, wn): (Vec<[f32; 3]>, Vec<[f32; 3]>) = match skinned(blocks, *skin, v, nn, worlds) {
                Some(x) => x,
                None => (v.iter().map(|p| w.apply(*p)).collect(), nn.iter().map(|p| w.rot(*p)).collect()),
            };
            for tr in tris {
                let (a, b2, c2) = (tr[0] as usize, tr[1] as usize, tr[2] as usize);
                if a >= wv.len() || b2 >= wv.len() || c2 >= wv.len() { continue; }
                let g = |i: usize| -> [f32; 2] { uv.get(i).copied().unwrap_or([0.0, 0.0]) };
                let nrm = |i: usize| -> [f32; 3] { wn.get(i).copied().unwrap_or([0.0, 0.0, 0.0]) };
                let (p0, p1, p2) = (wv[a], wv[b2], wv[c2]);
                let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
                let fnm = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
                // текстура не загрузилась: рисуем серым, а не цветом материала, чтобы не было белых пятен
                let col = if m.tex.is_some() && img.is_none() { [0.62, 0.60, 0.56] } else { m.col };
                let layer = |(tex, uv, clamp): &(Rc<TexImg>, &[[f32; 2]], u32)| {
                    Some(TriDetail { tex: tex.clone(), uv: [*uv.get(a)?, *uv.get(b2)?, *uv.get(c2)?], clamp: *clamp })
                };
                let detail = detail.as_ref().and_then(layer);
                let decal = decal.as_ref().and_then(layer);
                let glow = glow.as_ref().and_then(layer);
                let decal_alpha = [a, b2, c2].map(|i| vertex_colors.get(i).map_or(m.alpha, |c| c[3]));
                let ambient = m.additive_ambient();
                let emissive = if m.tex.is_some() && img.is_none() { [0.0; 3] }
                    else { std::array::from_fn(|i| m.emissive[i].max(ambient[i])) };
                out.push(Tri { v: [p0, p1, p2], n: [nrm(a), nrm(b2), nrm(c2)], uv: [g(a), g(b2), g(c2)], tex: img.clone(), detail, decal, glow, decal_alpha, col, emissive, alpha: m.alpha, mode: m.mode, thr: m.thr, two: m.two, clamp: m.clamp, fnm });
            }
        }
        _ => {}
    }
}

thread_local! {
    /// оси зрителя превью (вправо, вверх, к зрителю — по столбцам) для узлов, повёрнутых к камере
    static VIEW: std::cell::Cell<[[f32; 3]; 3]> = const { std::cell::Cell::new([[1., 0., 0.], [0., 0., -1.], [0., 1., 0.]]) };
}

/// размер итоговой картинки
pub const SIZE: usize = 256;

fn render_in(bytes: &[u8], yaw_deg: f32, pitch_deg: f32, size: usize, ss: usize, loader: &mut dyn FnMut(&str) -> Option<Rc<TexImg>>) -> Result<Vec<u8>, String> {
    let (blocks, roots) = parse(bytes)?;
    let ((sy, cy), (sp, cp)) = (yaw_deg.to_radians().sin_cos(), pitch_deg.to_radians().sin_cos());
    VIEW.set([[cy, sy * sp, -sy * cp], [-sy, cy * sp, -cy * cp], [0.0, cp, sp]]);
    let mut tris: Vec<Tri> = vec![];
    let mut cache = HashMap::new();
    let worlds = node_worlds(&blocks, &roots);
    for r in roots { collect(&blocks, &worlds, r, &Xf::id(), Mat { tex: None, detail: None, decal: None, glow: None, clamp: 3, col: [1.0, 1.0, 1.0], ambient: [0.0; 3], emissive: [0.0; 3], alpha: 1.0, mode: 0, thr: 0, two: false, bump: None, env: None }, loader, &mut cache, &mut tris, 0); }
    raster_preview(tris, yaw_deg, pitch_deg, size, ss)
}

fn raster_preview(mut tris: Vec<Tri>, yaw_deg: f32, pitch_deg: f32, size: usize, ss: usize) -> Result<Vec<u8>, String> {
    if tris.is_empty() { return Err((if super::i18n::is_ru() { "в модели нет геометрии" } else { "the model has no geometry" }).into()); }
    // вид: поворот вокруг Z и наклон камеры
    let (yaw, pitch) = (yaw_deg.to_radians(), pitch_deg.to_radians());
    let (cy, sy, cp, sp) = (yaw.cos(), yaw.sin(), pitch.cos(), pitch.sin());
    let view = |p: [f32; 3]| -> [f32; 3] {
        let qx = p[0] * cy - p[1] * sy;
        let qy = p[0] * sy + p[1] * cy;
        let qz = p[2];
        [qx, qz * cp + qy * sp, qy * cp - qz * sp]
    };
    let to_viewer = [-sy * cp, -cy * cp, sp];
    // отсечение задних граней (если у модели нет двусторонности); если так пропала почти вся геометрия, рисуем всё
    let front = |t: &Tri| t.two || t.fnm[0] * to_viewer[0] + t.fnm[1] * to_viewer[1] + t.fnm[2] * to_viewer[2] >= 0.0;
    let kept = tris.iter().filter(|t| front(t)).count();
    if kept * 10 >= tris.len() { tris.retain(|t| front(t)); } else { for t in tris.iter_mut() { t.two = true; } }
    let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
    for t in &mut tris {
        for k in 0..3 {
            let q = view(t.v[k]);
            t.v[k] = q;
            let nq = view(t.n[k]);
            t.n[k] = nq;
            for i in 0..3 { mn[i] = mn[i].min(q[i]); mx[i] = mx[i].max(q[i]); }
        }
    }
    let w = size * ss;
    let ext = (mx[0] - mn[0]).max(mx[1] - mn[1]).max(1e-3);
    let scale = w as f32 * 0.88 / ext;
    let (cx, cyy) = ((mx[0] + mn[0]) * 0.5, (mx[1] + mn[1]) * 0.5);
    let to_px = |q: [f32; 3]| -> (f32, f32, f32) { (w as f32 * 0.5 + (q[0] - cx) * scale, w as f32 * 0.5 - (q[1] - cyy) * scale, q[2]) };
    let mut zb = vec![f32::MAX; w * w];
    let mut img = vec![0f32; w * w * 4]; // rgb + покрытие
    let light = { let l = [0.45f32, -0.65, 0.62]; let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt(); [l[0] / n, l[1] / n, l[2] / n] };
    let mut order: Vec<usize> = (0..tris.len()).filter(|&i| tris[i].mode != 2 && tris[i].mode != 6).collect();
    let mut blended: Vec<usize> = (0..tris.len()).filter(|&i| tris[i].mode == 2 || tris[i].mode == 6).collect();
    blended.sort_by(|&a, &b| {
        let za: f32 = tris[a].v.iter().map(|q| q[2]).sum();
        let zb2: f32 = tris[b].v.iter().map(|q| q[2]).sum();
        zb2.partial_cmp(&za).unwrap_or(std::cmp::Ordering::Equal)
    });
    order.extend(blended);
    for &ti in &order {
        let t = &tris[ti];
        let p: Vec<(f32, f32, f32)> = t.v.iter().map(|q| to_px(*q)).collect();
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
        if area.abs() < 1e-6 { continue; }
        // нормаль грани (в видовых координатах) на случай, если нет нормалей вершин
        let e1 = [t.v[1][0] - t.v[0][0], t.v[1][1] - t.v[0][1], t.v[1][2] - t.v[0][2]];
        let e2 = [t.v[2][0] - t.v[0][0], t.v[2][1] - t.v[0][1], t.v[2][2] - t.v[0][2]];
        let mut fnm = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        let fl = (fnm[0] * fnm[0] + fnm[1] * fnm[1] + fnm[2] * fnm[2]).sqrt().max(1e-9);
        for c in fnm.iter_mut() { *c /= fl; }
        let has_n = t.n.iter().all(|n| n[0] * n[0] + n[1] * n[1] + n[2] * n[2] > 0.1);
        let x0 = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let x1 = (p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil() as i64).clamp(0, w as i64 - 1) as usize;
        let y0 = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let y1 = (p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil() as i64).clamp(0, w as i64 - 1) as usize;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[2].0 - px) * (p[1].1 - py)) / area;
                let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[0].0 - px) * (p[2].1 - py)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 { continue; }
                let z = w0 * p[0].2 + w1 * p[1].2 + w2 * p[2].2;
                let zi = y * w + x;
                if z >= zb[zi] { continue; }
                let mut albedo = [1.0; 3];
                let mut alpha = 1.0f32;
                let bary = [w0, w1, w2];
                if let Some(tx) = &t.tex {
                    let rgba = sample(tx, t.uv, bary, t.clamp);
                    let ta = rgba[3];
                    match t.mode {
                        1 => { if ta < t.thr.max(1) { continue; } }
                        2 | 6 => { alpha = ta as f32 / 255.0; if alpha < 0.02 { continue; } }
                        _ => {}
                    }
                    albedo = [rgba[0], rgba[1], rgba[2]].map(|c| c as f32 / 255.0);
                }
                let vertex_alpha = (0..3).map(|i| bary[i] * t.decal_alpha[i]).sum::<f32>().clamp(0.0, 1.0);
                if t.mode == 2 || t.mode == 6 { alpha *= vertex_alpha; }
                if let Some(detail) = &t.detail {
                    let rgba = sample(&detail.tex, detail.uv, bary, detail.clamp);
                    for i in 0..3 { albedo[i] = (albedo[i] * rgba[i] as f32 * (2.0 / 255.0)).min(1.0); }
                }
                if let Some(decal) = &t.decal {
                    let rgba = sample(&decal.tex, decal.uv, bary, decal.clamp);
                    let blend = (vertex_alpha * f32::from(rgba[3]) / 255.0).clamp(0.0, 1.0);
                    for i in 0..3 { albedo[i] += (f32::from(rgba[i]) / 255.0 - albedo[i]) * blend; }
                }
                let mut n = if has_n { [w0 * t.n[0][0] + w1 * t.n[1][0] + w2 * t.n[2][0], w0 * t.n[0][1] + w1 * t.n[1][1] + w2 * t.n[2][1], w0 * t.n[0][2] + w1 * t.n[1][2] + w2 * t.n[2][2]] } else { fnm };
                let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
                for c in n.iter_mut() { *c /= nl; }
                if n[2] > 0.0 { for c in n.iter_mut() { *c = -*c; } }
                let d = -(n[0] * light[0] + n[1] * light[1] + n[2] * light[2]);
                let lit = 0.50 + 0.55 * d.max(0.0);
                let o = zi * 4;
                let shine = t.glow.as_ref().map(|g| sample(&g.tex, g.uv, bary, g.clamp));
                let c3: [f32; 3] = std::array::from_fn(|i| (albedo[i] * (t.col[i] * lit).max(t.emissive[i]) + shine.map_or(0.0, |s| f32::from(s[i]) / 255.0)).min(1.0));
                if t.mode == 6 {
                    for k in 0..3 { img[o + k] = (img[o + k] + c3[k] * alpha).min(1.0); }
                    img[o + 3] = (img[o + 3] + alpha * (c3[0] + c3[1] + c3[2]) / 3.0).min(1.0);
                } else if t.mode == 2 {
                    for k in 0..3 { img[o + k] = img[o + k] * (1.0 - alpha) + c3[k] * alpha; }
                    img[o + 3] = img[o + 3] * (1.0 - alpha) + alpha;
                } else {
                    zb[zi] = z;
                    img[o..o + 3].copy_from_slice(&c3);
                    img[o + 3] = 1.0;
                }
            }
        }
    }
    // фон и уменьшение
    let mut out = vec![0u8; size * size * 4];
    for y in 0..size {
        let bgv = 62.0 + 26.0 * (1.0 - y as f32 / size as f32);
        for x in 0..size {
            let (mut r, mut g, mut b, mut a) = (0f32, 0f32, 0f32, 0f32);
            for dy in 0..ss { for dx in 0..ss {
                let o = ((y * ss + dy) * w + x * ss + dx) * 4;
                r += img[o]; g += img[o + 1]; b += img[o + 2]; a += img[o + 3];
            } }
            let k = (ss * ss) as f32;
            let cov = a / k;
            let bg = bgv / 255.0;
            let o = (y * size + x) * 4;
            let mix = |c: f32, bgc: f32| -> u8 { (((c / k) + bgc * (1.0 - cov)) * 255.0).clamp(0.0, 255.0) as u8 };
            out[o] = mix(r, bg); out[o + 1] = mix(g, bg); out[o + 2] = mix(b, bg * 1.1); out[o + 3] = 255;
        }
    }
    Ok(out)
}

/// часть модели для GPU: геометрия в координатах модели (узлы уже применены), материал и имя текстуры
#[derive(Clone)]
pub struct RawPart {
    pub name: String,
    pub v: Vec<[f32; 3]>, pub n: Vec<[f32; 3]>, pub uv: Vec<[f32; 2]>, pub c: Vec<[f32; 4]>, pub idx: Vec<u32>,
    pub detail: Option<RawDetail>, pub decal: Option<RawDetail>, pub glow: Option<RawDetail>, pub bump: Option<RawBump>, pub ambient: [f32; 3], pub emissive: [f32; 3],
    pub tex: Option<String>, pub env: Option<String>, pub mode: u8, pub thr: u8, pub two: bool, pub col: [f32; 3], pub alpha: f32, pub clamp: u32, pub coll: bool, pub bill: bool, pub mk: bool,
    /// часть, повёрнутая к камере: середина и сдвиги вершин вправо, вверх и к зрителю
    pub face: Option<RawFace>,
}

#[derive(Clone)]
pub struct RawFace { pub center: [f32; 3], pub at: Vec<[f32; 3]>, pub pole: bool }

#[derive(Clone)]
pub struct RawDetail {
    pub texture: String,
    pub uv: Vec<[f32; 2]>,
    pub clamp: u32,
}

#[derive(Clone)]
pub struct RawBump {
    pub map: RawDetail,
    pub luma: [f32; 2],
    pub matrix: [f32; 4],
}

fn detail_uv<'a>(base: &'a [[f32; 2]], extra: &'a [Vec<[f32; 2]>], set: usize) -> Option<&'a [[f32; 2]]> {
    if set == 0 { Some(base) } else { extra.get(set - 1).map(Vec::as_slice) }
}

fn walk(blocks: &[Block], worlds: &HashMap<i32, Xf>, idx: i32, xf: &Xf, face: Option<Face>, mat: Mat, coll: bool, out: &mut Vec<RawPart>, depth: usize) {
    if idx < 0 || depth > 64 || !spend() { return; }
    let Some(b) = blocks.get(idx as usize) else { return };
    let local = |o: &Obj| Xf { r: o.r, t: o.t, s: o.s };
    let skip_name = |n: &str| { let n = n.to_lowercase(); n.trim() == "tri shadow" && depth > 0 || depth > 0 && ((n.contains("marker") && !KEEP_MARKERS.get()) || n.starts_with("bounding box")) };
    match b {
        Block::Node { o, children, collision, switch, effects, bill } => {
            if o.hidden && !coll && !*collision { return; }
            if skip_name(&o.name) { return; }
            // как в Morrowind и TES CS: поворот и сдвиг корневого узла игнорируются (у модулей гномов in_dwrv_corr3/4 поворот 90 градусов, у dwrv_shaft30 сдвиг -600 по Z)
            let mut lo = local(o);
            if std::env::var("NIFDBG").is_ok() { eprintln!("node d={} {:?} t={:?} s={} r={:?}", depth, o.name, o.t, o.s, o.r); }
            if depth == 0 { lo.r = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]; lo.t = [0., 0., 0.]; }
            // The placed reference supplies the scale of these decal meshes in TES CS.
            if depth == 0 && o.name.eq_ignore_ascii_case("blood_decal") { lo.s = 1.0; }
            let w = xf.then(&lo);
            let face = match face { Some(f) => Some(Face { rel: f.rel.then(&lo), ..f }), None if *bill => Face::of(o, &w), None => None };
            let mut m = apply_props(blocks, o, mat);
            // карта окружения узла (NiTextureEffect) действует на все его потомки: в Morrowind ее видно на частях со слотом bump
            for &e in effects { if let Some(Block::TexEffect { src, env: true }) = blocks.get(e as usize) { if *src >= 0 { m.env = Some(*src); } } }
            for (i, &ch) in children.iter().enumerate() {
                if switch.is_none_or(|selected| selected == i) {
                    walk(blocks, worlds, ch, &w, face, m, coll || *collision, out, depth + 1);
                }
            }
        }
        Block::Shape { o, data, skin } => {
            if o.hidden && !coll { return; }
            let mk = depth > 0 && o.name.to_lowercase().contains("marker") && !KEEP_MARKERS.get() && !coll;
            if !mk && skip_name(&o.name) { return; }
            if std::env::var("NIFDBG").is_ok() { eprintln!("shape d={} {:?} t={:?} s={}", depth, o.name, o.t, o.s); }
            let w = xf.then(&local(o));
            let m = apply_props(blocks, o, mat);
            let tex = m.tex.and_then(|src| match blocks.get(src as usize) { Some(Block::Source { file }) => Some(file.clone()), _ => None });
            if let Some(Block::PData { v, sizes, radius, active, nump }) = blocks.get(*data as usize) {
                // частицы: статичный снимок из камерных спрайтов (центр в v, угол и размер в n)
                let cnt = if *active > 0 { (*active).min(v.len()) } else { (*nump).min(v.len().max(*nump)).min(24) };
                let zero = v.iter().take(cnt.max(1)).all(|p| p.iter().all(|c| c.abs() < 1e-3));
                let (mut pv, mut pn, mut puv, mut pidx) = (vec![], vec![], vec![], vec![]);
                for i in 0..cnt.max(if v.is_empty() { 0 } else { 1 }) {
                    let c = if zero || i >= v.len() {
                        let h = (i as u32).wrapping_mul(2654435761);
                        let f = |k: u32| (((h >> k) & 0xFF) as f32 / 255.0) - 0.5;
                        [f(0) * 120.0, f(8) * 120.0, (f(16) + 0.5) * 100.0]
                    } else { v[i] };
                    if std::env::var("NIFDBG").is_ok() && i == 0 { eprintln!("particles {} radius={} active={} nump={} size0={:?} v0={:?}", o.name, radius, active, nump, sizes.first(), v.first()); }
                    let sz = (if *radius > 0.0 { *radius } else { 1.0 } * sizes.get(i).copied().filter(|x| *x > 0.0).unwrap_or(1.0)).max(1.0) * w.s;
                    let base = pv.len() as u32;
                    let cw = w.apply(c);
                    for (cx, cy, u, vv) in [(-1.0f32, -1.0f32, 0.0f32, 1.0f32), (1.0, -1.0, 1.0, 1.0), (1.0, 1.0, 1.0, 0.0), (-1.0, 1.0, 0.0, 0.0)] {
                        pv.push(cw); pn.push([cx, cy, sz]); puv.push([u, vv]);
                    }
                    pidx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
                if pidx.is_empty() || coll { return; }
                let n = pv.len();
                // Как в TES CS (рендерер NetImmerse DX8): смешивание из NiAlphaProperty файла (огонь и искры обычно
                // складываются, src alpha + one), цвет = текстура × свечение материала (у огня оно белое, поэтому
                // пламя светлое и не зависит от освещения). Дым не светится: оставляем приглушенный оттенок.
                let tl = tex.as_deref().unwrap_or("").to_lowercase();
                let glow = m.emissive.iter().copied().fold(0.0f32, f32::max) > 0.05;
                let (pcol, pal) = if glow { (m.emissive.map(|x| x.min(1.0)), m.alpha) }
                    else if tl.contains("smoke") { ([0.45, 0.43, 0.42], 0.35) }
                    else { (m.col, m.alpha) };
                let pmode = if m.mode == 6 || m.mode == 2 { m.mode } else { 2 };
                out.push(RawPart { name: o.name.clone(), v: pv, n: pn, uv: puv, c: vec![[1.0; 4]; n], idx: pidx, detail: None, decal: None, glow: None, bump: None, ambient: [0.0; 3], emissive: [0.0; 3], tex, env: None, mode: pmode, thr: 0, two: true, col: pcol, alpha: pal, clamp: m.clamp, coll: false, bill: true, mk, face: None });
                return;
            }
            let Some(Block::Data { v, n: nn, uv, extra_uv, tris, col }) = blocks.get(*data as usize) else { return };
            let layer = |slot: DetailSlot| {
                let Block::Source { file } = blocks.get(slot.source as usize)? else { return None };
                let uv = detail_uv(uv, extra_uv, slot.uv_set).filter(|uv| uv.len() == v.len())?;
                Some(RawDetail { texture: file.clone(), uv: uv.to_vec(), clamp: slot.clamp })
            };
            let detail = m.detail.and_then(layer);
            let decal = m.decal.and_then(layer);
            let glow = m.glow.and_then(layer);
            let bump = m.bump.and_then(|slot| Some(RawBump {
                map: layer(slot.texture)?, luma: slot.luma, matrix: slot.matrix,
            }));
            let idx: Vec<u32> = tris.iter().filter(|t| t.iter().all(|&i| (i as usize) < v.len())).flat_map(|t| [t[0] as u32, t[1] as u32, t[2] as u32]).collect();
            if idx.is_empty() { return; }
            let (wv, wn): (Vec<[f32; 3]>, Vec<[f32; 3]>) = match skinned(blocks, *skin, v, nn, worlds) {
                Some(x) => x,
                None => (v.iter().map(|p| w.apply(*p)).collect(), nn.iter().map(|p| w.rot(*p)).collect()),
            };
            let face = face.filter(|_| !coll && *skin < 0).map(|f| { let r = f.rel.then(&local(o)); RawFace { center: f.center, at: v.iter().map(|p| r.apply(*p)).collect(), pole: f.pole } });
            out.push(RawPart {
                name: o.name.clone(), v: wv, n: wn, uv: uv.clone(), c: col.clone(), idx, detail, decal, glow, bump, ambient: m.additive_ambient(), emissive: m.emissive,
                tex, env: if m.bump.is_some() { m.env.and_then(|src| match blocks.get(src as usize) { Some(Block::Source { file }) => Some(file.clone()), _ => None }) } else { None }, mode: m.mode, thr: m.thr, two: m.two, col: m.col, alpha: m.alpha, clamp: m.clamp, coll, bill: false, mk, face,
            });
        }
        _ => {}
    }
}

/// разбирает NIF в список частей для рендера (видимая геометрия и геометрия столкновений)
/// сами модели маркеров (marker_*.nif, EditorMarker) рисуем целиком; в обычных моделях узлы с "marker" в имени служебные
thread_local! {
    static KEEP_MARKERS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn extract_in(bytes: &[u8], keep_markers: bool) -> Result<Vec<RawPart>, String> {
    KEEP_MARKERS.set(keep_markers);
    let (blocks, roots) = parse(bytes)?;
    let mut out = vec![];
    let worlds = node_worlds(&blocks, &roots);
    for r in roots { walk(&blocks, &worlds, r, &Xf::id(), None, Mat { tex: None, detail: None, decal: None, glow: None, clamp: 3, col: [1.0, 1.0, 1.0], ambient: [0.0; 3], emissive: [0.0; 3], alpha: 1.0, mode: 0, thr: 0, two: false, bump: None, env: None }, false, &mut out, 0); }
    Ok(out)
}

/// скелет: мировые преобразования узлов по именам (для сборки NPC из частей тела)
pub type Skel = HashMap<String, Xf>;

fn skeleton_in(bytes: &[u8]) -> Result<Skel, String> {
    let (blocks, roots) = parse(bytes)?;
    let worlds = node_worlds(&blocks, &roots);
    let mut out = Skel::new();
    for (i, w) in worlds { if let Some(Block::Node { o, .. }) = blocks.get(i as usize) { if !o.name.is_empty() { out.entry(o.name.to_lowercase()).or_insert(w); } } }
    Ok(out)
}

/// часть тела в позе скелета: скиннутая геометрия садится на кости скелета по именам, жесткая крепится к кости attach
fn extract_on_in(bytes: &[u8], skel: &Skel, attach: &str) -> Result<Vec<RawPart>, String> {
    KEEP_MARKERS.set(false);
    let (blocks, roots) = parse(bytes)?;
    let mut worlds = node_worlds(&blocks, &roots);
    for (i, w) in worlds.iter_mut() { if let Some(Block::Node { o, .. }) = blocks.get(*i as usize) { if let Some(sw) = skel.get(&o.name.to_lowercase()) { *w = *sw; } } }
    let base = skel.get(&attach.to_lowercase()).copied().unwrap_or(Xf::id());
    let mut out = vec![];
    for r in roots { walk(&blocks, &worlds, r, &base, None, Mat { tex: None, detail: None, decal: None, glow: None, clamp: 3, col: [1.0, 1.0, 1.0], ambient: [0.0; 3], emissive: [0.0; 3], alpha: 1.0, mode: 0, thr: 0, two: false, bump: None, env: None }, false, &mut out, 0); }
    Ok(out)
}

// битая или нестандартная модель из чужого мода не должна ронять редактор: любая паника разбора становится ошибкой
pub(super) fn guard<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    super::ui::QUIET_PANIC.with(|q| q.set(true));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("модель повреждена".to_string()));
    super::ui::QUIET_PANIC.with(|q| q.set(false));
    r
}
#[cfg(test)]
pub fn render(bytes: &[u8], yaw_deg: f32, loader: &mut dyn FnMut(&str) -> Option<Rc<TexImg>>) -> Result<Vec<u8>, String> { guard(|| render_in(bytes, yaw_deg, 12., SIZE, 2, loader)) }
pub(super) fn tile_render(bytes: &[u8], yaw: f32, pitch: u8, loader: &mut dyn FnMut(&str) -> Option<Rc<TexImg>>) -> Result<Vec<u8>, String> {
    guard(|| render_in(bytes, yaw, f32::from(pitch), SIZE, 2, loader))
}

pub(super) fn portrait_render(parts: Vec<RawPart>, yaw: f32, loader: &mut dyn FnMut(&str) -> Option<Rc<TexImg>>) -> Result<Vec<u8>, String> {
    use super::r3math::{cross, sub};
    let mut tris = Vec::new();
    for part in parts.into_iter().filter(|part| !part.coll && !part.bill && !part.mk) {
        let tex = part.tex.as_deref().and_then(&mut *loader);
        let detail = part.detail.as_ref().and_then(|d| loader(&d.texture).map(|tex| (d, tex)));
        let decal = part.decal.as_ref().and_then(|d| loader(&d.texture).map(|tex| (d, tex)));
        let glow = part.glow.as_ref().and_then(|d| loader(&d.texture).map(|tex| (d, tex)));
        for face in part.idx.chunks_exact(3) {
            let i = [face[0] as usize, face[1] as usize, face[2] as usize];
            if i.iter().any(|&n| n >= part.v.len()) { continue; }
            let v = i.map(|n| part.v[n]);
            let n = i.map(|n| part.n.get(n).copied().unwrap_or_default());
            let uv = i.map(|n| part.uv.get(n).copied().unwrap_or_default());
            let layer = |(d, tex): &(&RawDetail, Rc<TexImg>)| TriDetail {
                tex: tex.clone(), uv: i.map(|n| d.uv.get(n).copied().unwrap_or_default()), clamp: d.clamp,
            };
            let detail = detail.as_ref().map(layer);
            let decal = decal.as_ref().map(layer);
            let glow = glow.as_ref().map(layer);
            let decal_alpha = i.map(|n| part.c.get(n).map_or(part.alpha, |c| c[3]));
            tris.push(Tri {
                v, n, uv, tex: tex.clone(), detail, decal, glow, decal_alpha, col: part.col, emissive: part.emissive,
                alpha: part.alpha, mode: part.mode, thr: part.thr, two: part.two, clamp: part.clamp,
                fnm: cross(sub(v[1], v[0]), sub(v[2], v[0])),
            });
        }
    }
    raster_preview(tris, yaw, 12., SIZE, 2)
}

pub(super) const PREVIEW_SIZE: usize = 448;
pub(super) fn render_actor(bytes: &[u8], yaw: f32, pitch: f32, loader: &mut dyn FnMut(&str) -> Option<Rc<TexImg>>) -> Result<Vec<u8>, String> {
    guard(|| render_in(bytes, yaw, pitch, PREVIEW_SIZE, 1, loader))
}
pub fn extract(bytes: &[u8], keep_markers: bool) -> Result<Vec<RawPart>, String> { guard(|| extract_in(bytes, keep_markers)) }
pub fn skeleton(bytes: &[u8]) -> Result<Skel, String> { guard(|| skeleton_in(bytes)) }
pub fn extract_on(bytes: &[u8], skel: &Skel, attach: &str) -> Result<Vec<RawPart>, String> { guard(|| extract_on_in(bytes, skel, attach)) }

#[cfg(test)]
mod fuzz {
    use super::*;
    #[test]
    fn billboard_node_turns_to_the_viewer_and_keeps_the_glow_layer() {
        let obj = |t, props: Vec<i32>, flags| Obj { name: String::new(), hidden: false, t, r: Xf::id().r, s: 2.0, props, ctrl: -1, flags };
        let scene = |flags| vec![
            Block::Node { o: obj([0.; 3], vec![], 0), children: vec![1], collision: false, switch: None, effects: vec![], bill: false },
            Block::Node { o: obj([0., 0., 5.], vec![], flags), children: vec![2], collision: false, switch: None, effects: vec![], bill: true },
            Block::Shape { o: obj([1., 0., 0.], vec![4], 0), data: 3, skin: -1 },
            Block::Data { v: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]], n: vec![], uv: vec![[0.; 2]; 3], extra_uv: vec![], tris: vec![[0, 1, 2]], col: vec![] },
            Block::Tex { base: 5, clamp: 3, detail: None, decal: None, glow: Some(DetailSlot { source: 6, clamp: 3, uv_set: 0 }), bump: None },
            Block::Source { file: "base.dds".into() }, Block::Source { file: "shine.dds".into() },
        ];
        let part = |flags| {
            VISIT_BUDGET.with(|b| b.set(100));
            let mut out = vec![];
            let mat = Mat { tex: None, detail: None, decal: None, glow: None, clamp: 3, col: [1.0, 1.0, 1.0], ambient: [0.0; 3], emissive: [0.0; 3], alpha: 1.0, mode: 0, thr: 0, two: false, bump: None, env: None };
            walk(&scene(flags), &HashMap::new(), 0, &Xf::id(), None, mat, false, &mut out, 0);
            assert_eq!(out.len(), 1);
            out.remove(0)
        };
        let turned = part(0);
        assert_eq!(turned.glow.as_ref().map(|g| g.texture.as_str()), Some("shine.dds"));
        let face = turned.face.expect("узел повёрнут к камере");
        assert!(!face.pole);
        // положение узла и масштабы всех уровней сохраняются, сдвиг ребёнка идёт вправо по экрану
        assert_eq!(face.center, [0., 0., 10.]);
        assert_eq!(face.at[0], [4., 0., 0.]);
        assert_eq!(face.at[2], [4., 8., 0.]);
        // вращение вокруг вертикали: ось узла лежит в плоскости, поэтому такая часть остаётся на месте
        assert!(part(1 << 5).face.is_none());
    }

    fn rng(s: &mut u64) -> u64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; *s }
    #[test]
    #[ignore = "requires Anvil meshes and textures from Tamriel Data"]
    fn anvil_fresco_uses_its_own_uv_and_alpha() {
        let root = std::path::PathBuf::from("../../..");
        let mut assets = super::super::assets::Assets::new(root.clone());
        for (name, expected) in [
            ("pc_ex_anv_goldenr_01a", "fresco_06a"),
            ("pc_ex_anv_building_11", "fresco_bearfight"),
        ] {
            let model = std::fs::read(root.join(format!("Data Files/Meshes/pc/x/{name}.nif"))).unwrap();
            let parts = extract(&model, false).unwrap();
            let decorated: Vec<_> = parts.iter().filter_map(|part| {
                let decal = part.decal.as_ref()?;
                decal.texture.contains(expected).then_some((part, decal))
            }).collect();
            assert!(!decorated.is_empty(), "{name}");
            assert!(decorated.iter().all(|(part, decal)| decal.uv.len() == part.v.len() && decal.clamp == 0));
            assert!(decorated.iter().any(|(part, decal)| part.uv != decal.uv));
            let mut best = None;
            let mut most_changed = 0;
            for yaw in [0., 45., 90., 135., 180., 225., 270., 315.] {
                let after = render(&model, yaw, &mut |image| assets.rgba("Textures", image)).unwrap();
                let before = render(&model, yaw, &mut |image| {
                    if image.contains(expected) { None } else { assets.rgba("Textures", image) }
                }).unwrap();
                let different = before.chunks_exact(4).zip(after.chunks_exact(4)).filter(|(a, b)| a != b).count();
                if different > most_changed {
                    most_changed = different;
                    best = Some((yaw, before, after));
                }
            }
            assert!(most_changed > 0 && most_changed < SIZE * SIZE / 5, "{name}: {most_changed} changed pixels");
            let (yaw, before, after) = best.unwrap();
            eprintln!("{name}: {most_changed} changed pixels at {yaw} degrees");
            for (variant, image) in [("before", before), ("after", after)] {
                let path = format!("audit/results/{name}-{variant}.png");
                image::save_buffer(path, &image, SIZE as u32, SIZE as u32, image::ColorType::Rgba8).unwrap();
            }
        }
    }

    #[test]
    #[ignore = "requires the installed Tamriel Data and MFR models"]
    fn anvil_standalone_frescoes_and_balmora_canopy() {
        let game = std::path::PathBuf::from("../../..");
        let mut assets = super::super::assets::Assets::new(game);
        for stem in ["06a", "06e"] {
            let model = assets.read("Meshes", &format!(r"pc\x\pc_ex_GC_fresco_{stem}.nif")).unwrap();
            let (blocks, _) = parse(&model).unwrap();
            let authored_vertices = blocks.iter().find_map(|block| {
                if let Block::Data { v, .. } = block { Some(v) } else { None }
            }).unwrap();
            let parts = extract(&model, false).unwrap();
            assert_eq!(parts.len(), 1);
            assert_eq!(&parts[0].v, authored_vertices);
            assert!(assets.rgba("Textures", parts[0].tex.as_deref().unwrap()).is_some());
        }
        let model = assets.read("Meshes", r"MFR\f\Flora_tree_Bal_GM.nif").unwrap();
        let parts = extract(&model, false).unwrap();
        let canopy = parts.iter().filter_map(|p| p.tex.as_deref()).find(|path| path.contains("tx_bal_gm_tree01")).unwrap();
        assert!(canopy.starts_with('\\'));
        let tex = assets.rgba("Textures", canopy).unwrap();
        assert!(tex.rgba.chunks_exact(4).any(|p| p[3] > 128 && p[0] > p[1]));
        assert!(tex.rgba.chunks_exact(4).any(|p| p[3] == 0));
    }

    #[test]
    #[ignore = "requires the installed MFR models"]
    fn astral_dagoth_preview_and_render_geometry() {
        let model = std::fs::read("../../../Data Files/Meshes/MFR/r/Astral_Dagothr.nif").unwrap();
        let parts = extract(&model, false).unwrap();
        assert!(parts.iter().any(|part| !part.coll && part.mode == 6 && part.alpha > 0.0
            && part.ambient[0] > 0.5 && !part.idx.is_empty()));
        let mut assets = super::super::assets::Assets::new(std::path::PathBuf::from("../../.."));
        let mut textures = 0;
        let preview = render(&model, 180.0, &mut |image| {
            let tex = assets.rgba("Textures", image);
            textures += usize::from(tex.is_some());
            tex
        }).unwrap();
        assert!(textures >= 3);
        let tinted = preview.chunks_exact(4).filter(|pixel| pixel[0] > pixel[1].saturating_add(12)).count();
        eprintln!("{tinted} visible red pixels in the textured preview");
        assert!(tinted > 100);
    }

    /// Превью моделей в PNG: MFRCS_TEST_GAME, MFRCS_TEST_MODELS (пути через ;), MFRCS_TEST_OUT.
    #[test]
    #[ignore = "requires local meshes"]
    fn render_local_models() {
        let mut assets = super::super::assets::Assets::new(std::env::var("MFRCS_TEST_GAME").unwrap().into());
        for (i, model) in std::env::var("MFRCS_TEST_MODELS").unwrap().split(';').enumerate() {
            let bytes = assets.read("Meshes", model).unwrap();
            let img = render(&bytes, 0.0, &mut |image| assets.rgba("Textures", image)).unwrap();
            let clear = img.chunks_exact(4).filter(|p| p[3] == 0).count();
            eprintln!("{model}: {clear} of {} pixels transparent", img.len() / 4);
            let side = ((img.len() / 4) as f64).sqrt() as u32;
            image::RgbaImage::from_raw(side, side, img).unwrap().save(format!("{}/{i}.png", std::env::var("MFRCS_TEST_OUT").unwrap())).unwrap();
        }
    }

    #[test]
    fn nif_fuzz() {
        let dir = std::env::var("NIF_DIR").unwrap_or_default();
        let Ok(rd) = std::fs::read_dir(&dir) else { return };
        let files: Vec<Vec<u8>> = rd.flatten().filter(|e| e.path().extension().map_or(false, |x| x == "nif")).take(40).filter_map(|e| std::fs::read(e.path()).ok()).collect();
        let mut seed = 0x9E3779B97F4A7C15u64;
        let (mut panics, mut runs) = (0, 0);
        std::panic::set_hook(Box::new(|_| {}));
        for src in &files {
            for _ in 0..300 {
                let mut b = src.clone();
                for _ in 0..1 + rng(&mut seed) % 6 {
                    let p = rng(&mut seed) as usize % b.len();
                    match rng(&mut seed) % 3 { 0 => b[p] = rng(&mut seed) as u8, 1 => { for k in 0..4 { if p + k < b.len() { b[p + k] = 0xFF; } } } _ => { b.truncate(p.max(8)); } }
                }
                runs += 1;
                let _ = std::fs::write("cur.nif", &b);
                let t0 = std::time::Instant::now();
                let skel = Skel::new();
                if std::panic::catch_unwind(|| { let _ = extract_in(&b, false); }).is_err() { panics += 1; }
                if std::panic::catch_unwind(|| { let _ = skeleton_in(&b); }).is_err() { panics += 1; }
                if std::panic::catch_unwind(|| { let _ = extract_on_in(&b, &skel, "Bip01"); }).is_err() { panics += 1; }
                if t0.elapsed().as_millis() > 500 { eprintln!("NIFFUZZ slow {} ms", t0.elapsed().as_millis()); let _ = std::fs::write(format!("slow{runs}.nif"), &b); }
            }
        }
        eprintln!("NIFFUZZ runs {runs} panics {panics}");
    }

    #[test]
    fn nif_one() {
        let Ok(f) = std::env::var("NIF_ONE") else { return };
        let b = std::fs::read(f).unwrap();
        let which = std::env::var("NIF_FN").unwrap_or_default();
        let t0 = std::time::Instant::now();
        match which.as_str() {
            "extract" => { let _ = extract_in(&b, false); }
            "skel" => { let _ = skeleton_in(&b); }
            _ => { let _ = extract_on_in(&b, &Skel::new(), "Bip01"); }
        }
        eprintln!("NIFONE {} ms", t0.elapsed().as_millis());
    }

    #[test]
    #[ignore = "requires the torch model; MFRCS_TORCH_NIF=path"]
    fn torch_fire_is_additive_and_bright_like_tes_cs() {
        let b = std::fs::read(std::env::var("MFRCS_TORCH_NIF").unwrap()).unwrap();
        let parts = extract(&b, false).unwrap();
        let fire = parts.iter().find(|p| p.bill && p.tex.as_deref().is_some_and(|t| t.to_lowercase().contains("fire") && !t.to_lowercase().contains("spark"))).unwrap();
        assert_eq!(fire.mode, 6, "fire must be additive");
        assert_eq!(fire.col, [1.0; 3], "fire keeps the texture colour");
        let smoke = parts.iter().find(|p| p.bill && p.tex.as_deref().is_some_and(|t| t.to_lowercase().contains("smoke"))).unwrap();
        assert_eq!(smoke.mode, 2);
    }
}
