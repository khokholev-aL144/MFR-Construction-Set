//! Снимки ячеек без видеокарты (только для проверок): геометрия и текстуры — через разбор NIF редактора, свет — от
//! светильников ячейки. Нужны, чтобы сравнивать сгенерированные пещеры с пещерами игры с одинаковых точек.
//! Задание — JSON (MFRCS_SHOTS): [{ "refs": [[id, pos, rot, sc]…], "cams": [{ "out", "pos", "at", "w", "h", "ortho" }] }]

use super::super::assets::Assets;
use super::super::nifview::{extract, RawPart, TexImg};
use super::super::r3math::{cross, dot, norm, obj_matrix, sub, xform_dir, xform_point, V3};
use mfrcs::core::PluginFile;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

struct Item { m: [f32; 16], parts: Arc<Vec<RawPart>> }
struct Lamp { pos: V3, rad: f32, col: V3 }
struct Tex { w: usize, h: usize, px: Vec<u8> }

fn v3(v: &Value) -> V3 { let g = |k: usize| v[k].as_f64().unwrap_or(0.0) as f32; [g(0), g(1), g(2)] }

#[test]
#[ignore = "requires Morrowind.esm, NIF files and textures"]
fn render_cells() {
    let game = std::path::PathBuf::from(std::env::var("MFRCS_GAME").unwrap());
    let out = std::path::PathBuf::from(std::env::var("MFRCS_KIT_OUT").unwrap());
    let jobs: Value = serde_json::from_slice(&std::fs::read(std::env::var("MFRCS_SHOTS").unwrap()).unwrap()).unwrap();
    let list_only = std::env::var_os("MFRCS_SHOT_LIST").is_some();
    let mut app = super::super::audit_tests::app();
    app.assets = Assets::new(game.clone());
    app.files = vec![PluginFile::open(game.join("Data Files/Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap()];
    app.rebuild();
    let mut meshes: HashMap<String, Option<Arc<Vec<RawPart>>>> = HashMap::new();
    let mut texs: HashMap<String, Option<Arc<Tex>>> = HashMap::new();
    let mut missing: BTreeSet<String> = BTreeSet::new();
    for job in jobs.as_array().unwrap() {
        let (mut items, mut lamps): (Vec<Item>, Vec<Lamp>) = (vec![], vec![]);
        for r in job["refs"].as_array().unwrap() {
            let id = r[0].as_str().unwrap_or("").to_lowercase();
            let (pos, rot, sc) = (v3(&r[1]), v3(&r[2]), r[3].as_f64().unwrap_or(1.0) as f32);
            if let Some(b) = app.r3_base_info(&id) { if let Some(rad) = b.radius { lamps.push(Lamp { pos, rad: rad * 1.6, col: b.lcol }); } }
            let mesh = meshes.entry(id.clone()).or_insert_with(|| {
                let model = app.r3_base_info(&id).and_then(|b| b.model)?;
                let Some(b) = app.assets.read("Meshes", &model) else { missing.insert(format!("meshes/{model}")); return None };
                extract(&b, false).ok().map(|v| Arc::new(v.into_iter().filter(|p| !p.coll && !p.mk).collect()))
            }).clone();
            if let Some(parts) = mesh { items.push(Item { m: obj_matrix(pos, rot, sc), parts }); }
        }
        for it in &items { for p in it.parts.iter() { if let Some(t) = &p.tex {
            texs.entry(t.to_lowercase()).or_insert_with(|| {
                let t = if t.get(..9).is_some_and(|p| p.eq_ignore_ascii_case("textures\\")) { &t[9..] } else { t.as_str() };
                let alt = t.rfind('.').map(|d| format!("{}.dds", &t[..d])).unwrap_or_default();
                let i = app.assets.read("Textures", &alt).or_else(|| app.assets.read("Textures", t)).and_then(|b| super::super::assets::decode_tex(&b));
                if i.is_none() { missing.insert(format!("textures/{t}")); }
                i.map(|i: TexImg| Arc::new(to_tex(i)))
            });
        } } }
        if list_only { continue; }
        for c in job["cams"].as_array().unwrap() { shot(&items, &lamps, &texs, c, &out); }
    }
    for m in &missing { println!("НЕТ {m}"); }
}

/// большая текстура уменьшается усреднением: без мипов издали она рябит
fn to_tex(i: TexImg) -> Tex {
    let k = (i.w.max(i.h) / 256).max(1);
    let (w, h) = ((i.w / k).max(1), (i.h / k).max(1));
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h { for x in 0..w { for c in 0..4 {
        let mut s = 0usize;
        let mut n = 0;
        for a in 0..k { for b in 0..k { let at = ((y * k + a).min(i.h - 1) * i.w + (x * k + b).min(i.w - 1)) * 4 + c; s += i.rgba[at] as usize; n += 1; } }
        px[(y * w + x) * 4 + c] = (s / n) as u8;
    } } }
    Tex { w, h, px }
}

fn shot(items: &[Item], lamps: &[Lamp], texs: &HashMap<String, Option<Arc<Tex>>>, c: &Value, out: &std::path::Path) {
    let (w, h) = (c["w"].as_u64().unwrap_or(480) as usize, c["h"].as_u64().unwrap_or(300) as usize);
    let (eye, at) = (v3(&c["pos"]), v3(&c["at"]));
    let ortho = c["ortho"].as_f64().map(|v| v as f32);
    let f = norm(sub(at, eye));
    let up0 = if f[2].abs() > 0.99 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let r = norm(cross(f, up0));
    let u = cross(r, f);
    let fl = w as f32 * 0.5 / (75f32.to_radians() * 0.5).tan();
    let mut zb = vec![f32::MAX; w * h];
    let mut img = vec![[0f32; 3]; w * h];
    let near = 4.0f32;
    for it in items { for p in it.parts.iter() {
        if p.bill || p.v.is_empty() { continue; }
        let tex = p.tex.as_ref().and_then(|t| texs.get(&t.to_lowercase())).and_then(|t| t.as_ref());
        let vs: Vec<V3> = p.v.iter().map(|v| xform_point(&it.m, *v)).collect();
        let cam: Vec<V3> = vs.iter().map(|v| { let d = sub(*v, eye); [dot(d, r), dot(d, u), dot(d, f)] }).collect();
        // свет по вершинам
        let lit: Vec<V3> = vs.iter().enumerate().map(|(i, v)| {
            let n = p.n.get(i).map(|n| norm(xform_dir(&it.m, *n))).unwrap_or([0.0, 0.0, 1.0]);
            let mut l = if ortho.is_some() { let k = 0.35 + 0.5 * n[2].abs(); [k; 3] } else { [0.16 + p.emissive[0], 0.15 + p.emissive[1], 0.14 + p.emissive[2]] };
            for a in lamps { let d = sub(a.pos, *v); let q = dot(d, d).sqrt(); if q < a.rad { let k = (1.0 - q / a.rad) * dot(n, norm(d)).max(0.0) * 1.3; for x in 0..3 { l[x] += a.col[x] * k; } } }
            if let Some(vc) = p.c.get(i) { for x in 0..3 { l[x] *= vc[x]; } }
            l
        }).collect();
        for t in p.idx.chunks_exact(3) {
            let ix = [t[0] as usize, t[1] as usize, t[2] as usize];
            if ix.iter().any(|&i| i >= vs.len()) { continue; }
            let nn = cross(sub(vs[ix[1]], vs[ix[0]]), sub(vs[ix[2]], vs[ix[0]]));
            let facing = if ortho.is_some() { dot(nn, f) } else { dot(nn, sub(vs[ix[0]], eye)) };
            if facing > 0.0 && !p.two { continue; }
            // отсечение ближней плоскостью
            let at = |i: usize| -> [f32; 8] { let uv = p.uv.get(i).copied().unwrap_or([0.0; 2]); [cam[i][0], cam[i][1], cam[i][2], uv[0], uv[1], lit[i][0], lit[i][1], lit[i][2]] };
            let src = [at(ix[0]), at(ix[1]), at(ix[2])];
            let mut poly: Vec<[f32; 8]> = vec![];
            for k in 0..3 {
                let (a, b) = (src[k], src[(k + 1) % 3]);
                if a[2] >= near { poly.push(a); }
                if (a[2] >= near) != (b[2] >= near) { let s = (near - a[2]) / (b[2] - a[2]); let mut m = [0f32; 8]; for x in 0..8 { m[x] = a[x] + (b[x] - a[x]) * s; } poly.push(m); }
            }
            for k in 1..poly.len().saturating_sub(1) { tri(&[poly[0], poly[k], poly[k + 1]], ortho, fl, w, h, tex.map(|t| t.as_ref()), p, &mut zb, &mut img); }
        }
    } }
    let px: Vec<u8> = img.iter().flat_map(|c| c.map(|v| (v.clamp(0.0, 1.0).powf(0.8) * 255.0) as u8)).collect();
    image::RgbImage::from_raw(w as u32, h as u32, px).unwrap().save(out.join(c["out"].as_str().unwrap())).unwrap();
}

#[allow(clippy::too_many_arguments)]
fn tri(t: &[[f32; 8]; 3], ortho: Option<f32>, fl: f32, w: usize, h: usize, tex: Option<&Tex>, p: &RawPart, zb: &mut [f32], img: &mut [[f32; 3]]) {
    let s: Vec<[f32; 3]> = t.iter().map(|v| { let k = match ortho { Some(o) => w as f32 / o, None => fl / v[2] }; [w as f32 * 0.5 + v[0] * k, h as f32 * 0.5 - v[1] * k, if ortho.is_some() { 1.0 } else { 1.0 / v[2] }] }).collect();
    let area = (s[1][0] - s[0][0]) * (s[2][1] - s[0][1]) - (s[2][0] - s[0][0]) * (s[1][1] - s[0][1]);
    if area.abs() < 1e-6 { return; }
    let lim = |a: f32, m: usize| a.clamp(0.0, m as f32) as usize;
    let (x0, x1) = (lim(s.iter().map(|v| v[0]).fold(f32::MAX, f32::min).floor(), w), lim(s.iter().map(|v| v[0]).fold(f32::MIN, f32::max).ceil(), w));
    let (y0, y1) = (lim(s.iter().map(|v| v[1]).fold(f32::MAX, f32::min).floor(), h), lim(s.iter().map(|v| v[1]).fold(f32::MIN, f32::max).ceil(), h));
    for y in y0..y1 { for x in x0..x1 {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let a = ((s[1][0] - fx) * (s[2][1] - fy) - (s[2][0] - fx) * (s[1][1] - fy)) / area;
        let b = ((s[2][0] - fx) * (s[0][1] - fy) - (s[0][0] - fx) * (s[2][1] - fy)) / area;
        let c = 1.0 - a - b;
        if a < 0.0 || b < 0.0 || c < 0.0 { continue; }
        let iz = a * s[0][2] + b * s[1][2] + c * s[2][2];
        let k = [a * s[0][2] / iz, b * s[1][2] / iz, c * s[2][2] / iz];
        let g = |i: usize| k[0] * t[0][i] + k[1] * t[1][i] + k[2] * t[2][i];
        let z = g(2);
        let at = y * w + x;
        if z >= zb[at] { continue; }
        let mut col = [p.col[0], p.col[1], p.col[2]];
        let mut al = p.alpha;
        if let Some(tx) = tex {
            let uvx = |v: f32, n: usize| (((v - v.floor()) * n as f32) as usize).min(n - 1);
            let i = (uvx(g(4), tx.h) * tx.w + uvx(g(3), tx.w)) * 4;
            col = [tx.px[i] as f32 / 255.0, tx.px[i + 1] as f32 / 255.0, tx.px[i + 2] as f32 / 255.0];
            al *= tx.px[i + 3] as f32 / 255.0;
        }
        if p.mode != 0 && al < 0.4 { continue; }
        zb[at] = z;
        img[at] = [col[0] * g(5), col[1] * g(6), col[2] * g(7)];
    } }
}
