//! Аудит расположения статиков свободной сборки по настоящей геометрии NIF: сборка закрыта (лучи с пола не уходят
//! в пустоту), над полом есть свод, пол на стыках без ступенек, стыки и соседство плиток залов — как в ячейках игры,
//! детали не наложены друг на друга. Те же проверки прогоняются на ячейках игры с этими деталями — для сравнения.
//! Запуск: MFRCS_GAME (папка игры), MFRCS_KIT_OUT (куда отчёт и картинки), MFRCS_KIT=dwemer,stronghold

use super::*;
use super::super::r3math::V3;
use super::super::intseal::*;
use mfrcs::core::PluginFile;
use std::collections::{HashMap, HashSet};

/// итог проверок одной сборки или ячейки
#[derive(Default)]
struct Found {
    samples: usize,
    /// точка пола, откуда луч ушёл в пустоту: точка, направление, деталь
    leaks: Vec<(V3, V3, String)>,
    no_floor: Vec<(V3, String)>,
    no_roof: Vec<(V3, String)>,
    steps: Vec<(V3, f32, String)>,
    seam_bad: Vec<String>,
    seams: usize,
    tile_bad: Vec<String>,
    tile_pairs: usize,
    overlap: Vec<String>,
    dup: Vec<String>,
    /// проём детали, к которому ничего не пристыковано и который не закрыт (не заглушка, не выход, не переход)
    open: Vec<String>,
}

impl Found {
    fn line(&self) -> String {
        let leak_parts: HashSet<&str> = self.leaks.iter().map(|l| l.2.as_str()).collect();
        format!("проб {}, утечек {} (в {} деталях), без пола {}, без свода {}, ступенек на стыках {}, стыков не как в игре {}/{}, плиток не как в игре {}/{}, наложений {}, дублей {}, открытых проёмов {}",
            self.samples, self.leaks.len(), leak_parts.len(), self.no_floor.len(), self.no_roof.len(), self.steps.len(), self.seam_bad.len(), self.seams, self.tile_bad.len(), self.tile_pairs, self.overlap.len(), self.dup.len(), self.open.len())
    }
}

/// поставленная деталь: ID, точка, поворот в четвертях
type Put = (String, V3, usize);

/// лучи с пола: утечки, пол, свод
fn probe(w: &World, pts: &[(V3, String)], f: &mut Found) {
    let dirs: Vec<V3> = (0..16).map(|k| { let a = k as f32 * std::f32::consts::TAU / 16.0; [a.cos(), a.sin(), 0.0] }).collect();
    for (p, who) in pts {
        // настоящий пол под пробой
        let Some((dz, _)) = w.ray([p[0], p[1], p[2] + 48.0], [0.0, 0.0, -1.0], 120.0) else { f.no_floor.push((*p, who.clone())); continue };
        let z = p[2] + 48.0 - dz;
        // проба у самой стены или в её толще: не в счёт
        let near = dirs.iter().filter_map(|d| w.ray([p[0], p[1], z + 64.0], *d, 40.0)).count();
        if near > 0 { continue; }
        f.samples += 1;
        // без свода — край пола за стеной: лучи с него не в счёт
        if w.ray([p[0], p[1], z + 16.0], [0.0, 0.0, 1.0], 4000.0).is_none() { f.no_roof.push(([p[0], p[1], z], who.clone())); continue; }
        for h in [40.0, 110.0] {
            for d in &dirs {
                if w.ray([p[0], p[1], z + h], *d, 20000.0).is_none() { f.leaks.push(([p[0], p[1], z + h], *d, who.clone())); break; }
            }
        }
    }
}

/// пол на стыке: по обе стороны от точки проёма
fn step_at(w: &World, s: &Socket, who: &str, f: &mut Found) {
    let (dx, dy) = (DIRS[s.side].0 as f32, DIRS[s.side].1 as f32);
    let probe_z = |x: f32, y: f32| w.ray([x, y, s.floor + 48.0], [0.0, 0.0, -1.0], 160.0).map(|h| s.floor + 48.0 - h.0);
    let (a, b) = (probe_z(s.pos[0] - dx * 24.0, s.pos[1] - dy * 24.0), probe_z(s.pos[0] + dx * 24.0, s.pos[1] + dy * 24.0));
    match (a, b) {
        (Some(a), Some(b)) if (a - b).abs() > 4.0 => f.steps.push(([s.pos[0], s.pos[1], s.floor], a - b, who.to_string())),
        (None, _) | (_, None) => f.steps.push(([s.pos[0], s.pos[1], s.floor], f32::NAN, who.to_string())),
        _ => {}
    }
}

/// стыки: пары деталей с проёмами друг против друга, сдвиг которых не совпал ни с одним стыком игры
fn seams(pieces: &[FreePiece], joints: &Joints, placed: &[(usize, V3, usize)], f: &mut Found) {
    for (i, a) in placed.iter().enumerate() {
        for b in placed.iter().skip(i + 1) {
            let fa = FPlace { piece: a.0, q: a.2, pos: a.1, level: 0, parent: None, entry: None, removed: false };
            let fb = FPlace { piece: b.0, q: b.2, pos: b.1, level: 0, parent: None, entry: None, removed: false };
            for sa in 0..pieces[a.0].sockets.len() {
                let wa = world_socket(pieces, &fa, sa);
                for sb in 0..pieces[b.0].sockets.len() {
                    let wb = world_socket(pieces, &fb, sb);
                    if wb.side != (wa.side + 2) % 4 || (wa.pos[0] - wb.pos[0]).abs() > 48.0 || (wa.pos[1] - wb.pos[1]).abs() > 48.0 || (wa.floor - wb.floor).abs() > 32.0 { continue; }
                    f.seams += 1;
                    let rel = rot_cw([b.1[0] - a.1[0], b.1[1] - a.1[1], b.1[2] - a.1[2]], (4 - a.2) % 4);
                    let dq = (b.2 + 4 - a.2) % 4;
                    let ok = joints.m.get(&(a.0, sa)).is_some_and(|v| v.iter().any(|j| j.0 == b.0 && j.1 == sb && j.3 == dq && (0..3).all(|k| (j.2[k] - rel[k]).abs() <= 2.0)));
                    if !ok { f.seam_bad.push(format!("{}#{sa}~{}#{sb} сдвиг {:?} q{dq}", pieces[a.0].id, pieces[b.0].id, rel.map(|x| x.round()))); }
                }
            }
        }
    }
}

/// соседство плиток (шаг стиля): (A, B, сдвиг B в системе A, поворот B относительно A)
type TileRel = (String, String, [i32; 3], usize);
fn tile_rels(puts: &[Put], tiles: &HashSet<String>, step: f32) -> Vec<TileRel> {
    let mut v = vec![];
    let t: Vec<&Put> = puts.iter().filter(|p| tiles.contains(&p.0)).collect();
    for a in &t {
        for b in &t {
            if std::ptr::eq(*a, *b) { continue; }
            let d = sub(b.1, a.1);
            let dist = d[0].hypot(d[1]);
            if (dist - step).abs() > 24.0 || d[2].abs() > 24.0 { continue; }
            let r = rot_cw(d, (4 - a.2) % 4);
            v.push((a.0.clone(), b.0.clone(), [(r[0] / 8.0).round() as i32, (r[1] / 8.0).round() as i32, (r[2] / 8.0).round() as i32], (b.2 + 4 - a.2) % 4));
        }
    }
    v
}

/// наложения: детали, габариты которых заходят друг в друга глубже 48 по всем осям, хотя стыка между ними нет,
/// и одинаковые объекты в одной точке
fn overlaps(models: &HashMap<String, Geom>, puts: &[Put], joined: &HashSet<(usize, usize)>, f: &mut Found) {
    let bx: Vec<Option<(V3, V3)>> = puts.iter().map(|p| models.get(&p.0).map(|g| world_box(g, p.1, [0.0, 0.0, quarter_rad(p.2)], 1.0))).collect();
    for i in 0..puts.len() {
        for j in i + 1..puts.len() {
            if puts[i].0 == puts[j].0 && (0..3).all(|k| (puts[i].1[k] - puts[j].1[k]).abs() < 2.0) { f.dup.push(format!("{} {:?}", puts[i].0, puts[i].1.map(|x| x.round()))); continue; }
            if joined.contains(&(i, j)) { continue; }
            let (Some(a), Some(b)) = (bx[i], bx[j]) else { continue };
            let o: Vec<f32> = (0..3).map(|k| (a.1[k].min(b.1[k]) - a.0[k].max(b.0[k])).max(0.0)).collect();
            if o.iter().all(|&x| x > 48.0) { f.overlap.push(format!("{}~{} {:?}", puts[i].0, puts[j].0, o.iter().map(|x| x.round()).collect::<Vec<_>>())); }
        }
    }
}

/// картинка сверху: геометрия без свода (срез по высоте), утечки красным, ступеньки оранжевым
fn draw(path: &std::path::Path, w: &World, zcut: (f32, f32), f: &Found) {
    let px = 8.0;
    let (x0, y0) = (w.lo[0] - 64.0, w.lo[1] - 64.0);
    let (wd, ht) = (((w.hi[0] - x0 + 64.0) / px) as usize + 1, ((w.hi[1] - y0 + 64.0) / px) as usize + 1);
    if wd * ht > 9_000_000 { return; }
    let mut zb = vec![f32::MIN; wd * ht];
    let mut img = vec![[18u8, 18, 22]; wd * ht];
    for t in &w.tris {
        let zmax = t[0][2].max(t[1][2]).max(t[2][2]);
        let zmin = t[0][2].min(t[1][2]).min(t[2][2]);
        if zmin > zcut.1 || zmax < zcut.0 { continue; }
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let l = dot(n, n).sqrt().max(1e-6);
        let nz = (n[2] / l).abs();
        let p: Vec<(f32, f32)> = t.iter().map(|v| ((v[0] - x0) / px, (ht as f32 - 1.0) - (v[1] - y0) / px)).collect();
        let (minx, maxx) = (p.iter().map(|q| q.0).fold(f32::MAX, f32::min).max(0.0) as usize, p.iter().map(|q| q.0).fold(f32::MIN, f32::max).min(wd as f32 - 1.0) as usize);
        let (miny, maxy) = (p.iter().map(|q| q.1).fold(f32::MAX, f32::min).max(0.0) as usize, p.iter().map(|q| q.1).fold(f32::MIN, f32::max).min(ht as f32 - 1.0) as usize);
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
        let floorish = nz > 0.7;
        for yy in miny..=maxy {
            for xx in minx..=maxx {
                let (cx, cy) = (xx as f32 + 0.5, yy as f32 + 0.5);
                let ok = if area.abs() < 1e-6 {
                    // стена ребром: линия
                    true
                } else {
                    let w0 = ((p[1].0 - cx) * (p[2].1 - cy) - (p[2].0 - cx) * (p[1].1 - cy)) / area;
                    let w1 = ((p[2].0 - cx) * (p[0].1 - cy) - (p[0].0 - cx) * (p[2].1 - cy)) / area;
                    let w2 = 1.0 - w0 - w1;
                    w0 >= -0.02 && w1 >= -0.02 && w2 >= -0.02
                };
                if !ok { continue; }
                let z = if floorish { (t[0][2] + t[1][2] + t[2][2]) / 3.0 } else { zmax };
                let k = yy * wd + xx;
                if z <= zb[k] { continue; }
                zb[k] = z;
                img[k] = if floorish {
                    let h = ((z - zcut.0) / (zcut.1 - zcut.0)).clamp(0.0, 1.0);
                    [(90.0 + 90.0 * h) as u8, (100.0 + 70.0 * h) as u8, (110.0 + 40.0 * h) as u8]
                } else { [60, 60, 70] };
            }
        }
    }
    let mut dot_at = |x: f32, y: f32, c: [u8; 3], r: i32| {
        let (cx, cy) = (((x - x0) / px) as i32, ((ht as f32 - 1.0) - (y - y0) / px) as i32);
        for dy in -r..=r { for dx in -r..=r {
            let (a, b) = (cx + dx, cy + dy);
            if a >= 0 && b >= 0 && (a as usize) < wd && (b as usize) < ht { img[b as usize * wd + a as usize] = c; }
        } }
    };
    for (p, d, _) in &f.leaks {
        for s in 0..40 { dot_at(p[0] + d[0] * s as f32 * 16.0, p[1] + d[1] * s as f32 * 16.0, [230, 60, 50], 0); }
        dot_at(p[0], p[1], [255, 40, 40], 2);
    }
    for (p, _) in &f.no_roof { dot_at(p[0], p[1], [80, 160, 255], 1); }
    for (p, _, _) in &f.steps { dot_at(p[0], p[1], [255, 160, 0], 3); }
    let mut out = format!("P6\n{wd} {ht}\n255\n").into_bytes();
    for c in &img { out.extend_from_slice(c); }
    std::fs::write(path, out).unwrap();
}

#[test]
#[ignore = "нужны Morrowind.esm и NIF (MFRCS_GAME — папка игры)"]
fn audit_static_placement() {
    let game = std::path::PathBuf::from(std::env::var("MFRCS_GAME").unwrap());
    let outdir = std::path::PathBuf::from(std::env::var("MFRCS_KIT_OUT").unwrap());
    let only: Vec<String> = std::env::var("MFRCS_KIT").unwrap_or("dwemer,stronghold".into()).split(',').map(|s| s.trim().to_string()).collect();
    let seeds: u64 = std::env::var("MFRCS_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(12);
    let data = game.join("Data Files");
    let mut app = super::super::audit_tests::app();
    app.assets = super::super::assets::Assets::new(game.clone());
    app.files = vec![PluginFile::open(data.join("Morrowind.esm").to_str().unwrap(), Some("windows-1251")).unwrap()];
    app.rebuild();
    let kits = parse_kits(DEFAULT_KITS);
    let mut cache: HashMap<String, Option<Geom>> = HashMap::new();
    let mut idx: CellIndex = None;
    let mut report = String::new();
    for kit in kits.iter().filter(|k| only.contains(&k.key)) {
        let d = app.interior_kit_data(kit, &mut cache, &mut idx);
        let ix: HashMap<&str, usize> = d.free.iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect();
        let mut model = |id: &str, app: &mut App| -> Option<Geom> { d.models.get(id).cloned().or_else(|| app.interior_model(id, &mut cache)) };
        let tiles: HashSet<String> = kit.tiles.as_ref().map(|t| t.corner.iter().chain(&t.side).chain(&t.door).chain(&t.center).cloned().collect()).unwrap_or_default();
        let step = kit.tiles.as_ref().map(|t| t.step).unwrap_or(256.0);
        report += &format!("===== [{}] {} =====\n", kit.key, kit.name_ru);
        for id in kit.jamb.iter().map(|j| j.0.clone()).chain(kit.door.iter().map(|d| d.0.clone())).chain(kit.plug.iter().map(|p| p.0.clone())).chain(["door_dwrv_load00".to_string(), "in_strong_vaultdoor00".to_string()]) {
            let g = model(&id, &mut app);
            report += &format!("модель {id}: {:?}\n", g.map(|g| (g.tris.len(), g.min.map(|x| x.round()), g.max.map(|x| x.round()))));
        }
        if std::env::var("MFRCS_GATE_TEST").is_ok() {
            // рама с дверью и рама с заглушкой: лучи сквозь плоскость рамы, карта дыр (y по горизонтали, z по вертикали)
            let mk = |list: &[(String, V3, usize)], app: &mut App, model: &mut dyn FnMut(&str, &mut App) -> Option<Geom>| {
                let mut w = World::new();
                for (n, (id, off, q)) in list.iter().enumerate() { if let Some(g) = model(id, app) { w.add(&g, *off, [0.0, 0.0, quarter_rad(*q)], 1.0, n); } }
                let mut map = String::new();
                for zi in (0..20).rev() {
                    let z = -150.0 + zi as f32 * 16.0;
                    for yi in 0..30 {
                        let y = -232.0 + yi as f32 * 16.0;
                        map.push(if w.ray([-200.0, y, z], [1.0, 0.0, 0.0], 400.0).is_some() { '#' } else { '.' });
                    }
                    map.push_str("   ");
                    for yi in 0..30 {
                        let x = -232.0 + yi as f32 * 16.0;
                        map.push(if w.ray([x, -200.0, z], [0.0, 1.0, 0.0], 400.0).is_some() { '#' } else { '.' });
                    }
                    map.push('\n');
                }
                map
            };
            if let Some((jid, jq)) = kit.jamb.clone() {
                let mut list = vec![(jid.clone(), [0.0; 3], jq)];
                for (did, off, dq) in kit.door.iter().chain(kit.door2.iter()) { let o = rot_cw(*off, jq); list.push((did.clone(), o, (jq + dq) % 4)); }
                report += &format!("рама+дверь {list:?}\n{}", mk(&list, &mut app, &mut model));
                let pl: Vec<(String, V3, usize)> = kit.plug.iter().map(|(id, off, pq)| (id.clone(), *off, *pq)).collect();
                report += &format!("заглушка {pl:?}\n{}", mk(&pl, &mut app, &mut model));
            }
            // проёмы плиток и с чем они стыкуются в игре
            for (i, pc) in d.free.iter().enumerate().filter(|(_, p)| tiles.contains(&p.id)) {
                report += &format!("плитка {} габарит {:?}..{:?}\n", pc.id, pc.min.map(|x| x.round()), pc.max.map(|x| x.round()));
                for (si, sk) in pc.sockets.iter().enumerate() {
                    let mut with: HashMap<String, usize> = HashMap::new();
                    for j in d.joints.m.get(&(i, si)).into_iter().flatten() { *with.entry(format!("{}#{} {:?} q{}", d.free[j.0].id, j.1, j.2.map(|x| x.round()), j.3)).or_default() += 1; }
                    report += &format!("  #{si} сторона {} точка {:?} ширина {}: {:?}\n", sk.side, sk.pos.map(|x| x.round()), sk.width.round(), with.keys().take(8).collect::<Vec<_>>());
                }
            }
            // каждый стык набора попарно на просвет
            {
                let geo: HashMap<String, Geom> = d.free.iter().filter_map(|p| Some((p.id.clone(), model(&p.id, &mut app)?))).collect();
                let all = joint_leaks(&d.free, &d.joints, &|id: &str| geo.get(id));
                let bad: Vec<&(usize, usize, usize, usize, V3, usize, usize)> = all.iter().filter(|x| x.6 > 0).collect();
                report += &format!("стыков проверено {}, с просветом {}:\n", all.len(), bad.len());
                for x in bad { report += &format!("  {}#{} → {}#{} сдвиг {:?} q{}: лучей в пустоту {}\n", d.free[x.0].id, x.1, d.free[x.2].id, x.3, x.4.map(|v| v.round()), x.5, x.6); }
            }
            // заглушки: снятые стены по ширине и `plug` стиля — на каждом проёме каждой детали
            {
                let geo: HashMap<String, Geom> = d.free.iter().filter_map(|p| Some((p.id.clone(), model(&p.id, &mut app)?))).collect();
                let mut res: HashMap<String, (usize, usize, Vec<String>)> = HashMap::new();
                for (a, pc) in d.free.iter().enumerate() {
                    if !pc.parts.is_empty() || pc.part_only { continue; }
                    let Some(ga) = geo.get(&pc.id) else { continue };
                    let fa = FPlace { piece: a, q: 0, pos: [0.0; 3], level: 0, parent: None, entry: None, removed: false };
                    for sa in 0..pc.sockets.len() {
                        let ws = world_socket(&d.free, &fa, sa);
                        let learned = d.joints.walls.get(&wall_key(ws.width)).or_else(|| d.joints.walls.get(&(wall_key(ws.width) - 1))).or_else(|| d.joints.walls.get(&(wall_key(ws.width) + 1)));
                        let list: Vec<(String, V3, usize)> = match d.joints.walls_at.get(&(a, sa)) { Some(Some(w)) => vec![w.clone()], Some(None) => kit.plug.clone(), None => match learned { Some(w) => vec![w.clone()], None => kit.plug.clone() } };
                        let base = [ws.pos[0], ws.pos[1], ws.floor + kit.gate_z];
                        let mut gs = vec![];
                        for (id, off, pq) in &list {
                            let o = rot_cw(*off, ws.side);
                            if let Some(g) = model(id, &mut app) { gs.push((g, [base[0] + o[0], base[1] + o[1], base[2] + o[2]], (ws.side + pq) % 4)); }
                        }
                        let refs: Vec<(&Geom, V3, usize)> = gs.iter().map(|(g, p, q)| (g, *p, *q)).collect();
                        let n = plug_leak(&d.free, a, sa, ga, &refs);
                        let key = format!("{:?} (ширина {})", list.iter().map(|x| format!("{} {:?} q{}", x.0, x.1, x.2)).collect::<Vec<_>>(), ws.width.round());
                        let e = res.entry(key).or_default();
                        e.0 += 1;
                        if n >= SEAL_RAYS { e.1 += 1; e.2.push(format!("{}#{sa} ({n})", pc.id)); }
                    }
                }
                report += "заглушки на проёмах деталей (проёмов, со щелью):\n";
                let mut v: Vec<_> = res.into_iter().collect(); v.sort();
                for (k, (n, b, ex)) in v { report += &format!("  {k}: {n}, со щелью {b} {:?}\n", &ex[..ex.len().min(6)]); }
            }
            if kit.key == "stronghold" {
                app.interior_cells(&mut idx);
                let cells = idx.as_ref().map(|c| c.1.clone()).unwrap_or_default();
                let mut rel: HashMap<String, usize> = HashMap::new();
                for (_, refs) in &cells {
                    for wr in refs.iter().filter(|r| r.id.starts_with("in_stronghold_wall") || r.id.starts_with("in_strongruin_wall") || r.id == "in_strong_wall" || r.id.contains("divider")) {
                        let wq = ((wr.rot[2] / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
                        // ближайший проём детали набора
                        let mut best: Option<(f32, String)> = None;
                        for r in refs.iter() {
                            let Some(&pi) = ix.get(r.id.as_str()) else { continue };
                            let q = ((r.rot[2] / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
                            let fp = FPlace { piece: pi, q, pos: r.pos, level: 0, parent: None, entry: None, removed: false };
                            for sk in 0..d.free[pi].sockets.len() {
                                let ws = world_socket(&d.free, &fp, sk);
                                let dd = (ws.pos[0] - wr.pos[0]).hypot(ws.pos[1] - wr.pos[1]);
                                if dd < 200.0 && best.as_ref().is_none_or(|b| dd < b.0) {
                                    let o = rot_cw([wr.pos[0] - ws.pos[0], wr.pos[1] - ws.pos[1], wr.pos[2] - ws.floor], (4 - ws.side) % 4);
                                    best = Some((dd, format!("{} у проёма {}#{sk} (ширина {}): сдвиг {:?} q{}", wr.id, r.id, ws.width, o.map(|x| x.round()), (wq + 4 - ws.side) % 4)));
                                }
                            }
                        }
                        *rel.entry(best.map(|b| b.1).unwrap_or(format!("{} не у проёма", wr.id))).or_default() += 1;
                    }
                }
                let mut v: Vec<_> = rel.into_iter().collect(); v.sort_by(|a, b| b.1.cmp(&a.1));
                for (k, n) in v.iter().take(25) { report += &format!("  ×{n}: {k}\n"); }
            }
            {
                app.interior_cells(&mut idx);
                let cells: Vec<(String, Vec<SeenRef>)> = idx.as_ref().map(|c| c.1.clone()).unwrap_or_default().into_iter()
                    .filter(|(n, _)| kit.cells.is_empty() || kit.cells.iter().any(|c| n.split('\u{1}').next().unwrap_or("").contains(c.as_str()))).collect();
                // что стоит рядом с деталью в игре (статика не из набора) — по каждой детали из MFRCS_NEAR
                for pid in std::env::var("MFRCS_NEAR").unwrap_or_default().split(',').filter(|x| !x.is_empty()) {
                    let mut near: HashMap<String, usize> = HashMap::new();
                    let mut total = 0;
                    for (_, refs) in &cells {
                        for a in refs.iter().filter(|r| r.id == pid) {
                            total += 1;
                            let q = ((a.rot[2] / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
                            for r in refs.iter().filter(|r| r.tag == *b"STAT" && !std::ptr::eq(*r, a)) {
                                let o = rot_cw(sub(r.pos, a.pos), (4 - q) % 4);
                                if o[0].abs() > 400.0 || o[1].abs() > 400.0 || o[2].abs() > 300.0 { continue; }
                                let rq = ((r.rot[2] / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
                                *near.entry(format!("{} {:?} q{}", r.id, o.map(|x| (x / 8.0).round() * 8.0), (rq + 4 - q) % 4)).or_default() += 1;
                            }
                        }
                    }
                    let mut v: Vec<_> = near.into_iter().filter(|x| x.1 * 6 >= total).collect(); v.sort_by(|a, b| b.1.cmp(&a.1));
                    let g = model(pid, &mut app).map(|g| (g.min.map(|x| x.round()), g.max.map(|x| x.round())));
                    report += &format!("рядом с {pid} (в игре {total}, габарит {g:?}):\n");
                    let top: usize = std::env::var("MFRCS_NEAR_TOP").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
                    for (k, n) in v.iter().take(top) { report += &format!("  ×{n}: {k}\n"); }
                }
            }
            if kit.key == "stronghold" {
                let cands: Vec<String> = app.ids(&[b"STAT"]).iter().map(|s| s.to_lowercase()).filter(|s| s.contains("strong") && ["wall", "divider", "end", "cap", "block", "plug"].iter().any(|k| s.contains(k))).collect();
                for c in cands {
                    let g = model(&c, &mut app).map(|g| (g.min.map(|x| x.round()), g.max.map(|x| x.round())));
                    report += &format!("{c} {g:?}\n{}", mk(&[(c.clone(), [0.0; 3], 0)], &mut app, &mut model));
                }
            }
            continue;
        }
        if std::env::var("MFRCS_ONLY_MODELS").is_ok() {
            app.interior_cells(&mut idx);
            let cells = idx.as_ref().map(|c| c.1.clone()).unwrap_or_default();
            let mut rel: HashMap<String, usize> = HashMap::new();
            let jid = kit.jamb.as_ref().map(|j| j.0.clone()).unwrap_or_default();
            for (_, refs) in &cells {
                for j in refs.iter().filter(|r| r.id == jid) {
                    let q = ((j.rot[2] / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
                    let near: Vec<String> = refs.iter().filter(|r| r.id != jid && r.id.contains("door") && (r.pos[0] - j.pos[0]).hypot(r.pos[1] - j.pos[1]) < 260.0).map(|r| {
                        let o = rot_cw(sub(r.pos, j.pos), (4 - q) % 4);
                        let rq = ((r.rot[2] / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
                        format!("{} {:?} q{}", r.id, o.map(|x| x.round()), (rq + 4 - q) % 4)
                    }).collect();
                    let mut near = near; near.sort();
                    *rel.entry(near.join(" + ")).or_default() += 1;
                }
            }
            let mut v: Vec<_> = rel.into_iter().collect(); v.sort_by(|a, b| b.1.cmp(&a.1));
            for (k, n) in v.iter().take(12) { report += &format!("  у рамы ×{n}: {k}\n"); }
            continue;
        }
        // ячейки игры с деталями стиля: те же проверки — для сравнения, и соседство плиток как образец
        app.interior_cells(&mut idx);
        let cells = idx.as_ref().map(|c| c.1.clone()).unwrap_or_default();
        let mut vanilla_rels: HashSet<TileRel> = HashSet::new();
        let mut vn = 0;
        let mut vsum = Found::default();
        let vmax: usize = std::env::var("MFRCS_VANILLA_N").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
        for (text, refs) in &cells {
            let name = text.split('\u{1}').next().unwrap_or("");
            if !kit.cells.is_empty() && !kit.cells.iter().any(|c| name.contains(c.as_str())) { continue; }
            let mine: Vec<&SeenRef> = refs.iter().filter(|r| ix.contains_key(r.id.as_str()) || tiles.contains(&r.id)).collect();
            if mine.len() < 4 { continue; }
            let quarter = |r: &SeenRef| { let qf = r.rot[2] / std::f32::consts::FRAC_PI_2; ((qf - qf.round()).abs() < 0.02 && r.rot[0].abs() < 0.02 && r.rot[1].abs() < 0.02).then_some((qf.round() as i32).rem_euclid(4) as usize) };
            let puts: Vec<Put> = mine.iter().filter_map(|r| Some((r.id.clone(), r.pos, quarter(r)?))).collect();
            vanilla_rels.extend(tile_rels(&puts, &tiles, step));
            if vn >= vmax || std::env::var("MFRCS_NO_VANILLA").is_ok() { continue; }
            vn += 1;
            let mut w = World::new();
            for (n, r) in refs.iter().enumerate() {
                if r.tag != *b"STAT" && r.tag != *b"DOOR" { continue; }
                if let Some(g) = model(&r.id, &mut app) { w.add(&g, r.pos, r.rot, r.sc, n); }
            }
            let mut f = Found::default();
            let mut pts = vec![];
            for p in &puts { if let Some(&pi) = ix.get(p.0.as_str()) { pts.extend(floor_samples(&d.free[pi], p.1, p.2).into_iter().map(|x| (x, p.0.clone()))); } }
            probe(&w, &pts, &mut f);
            let placed: Vec<(usize, V3, usize)> = puts.iter().filter_map(|p| Some((*ix.get(p.0.as_str())?, p.1, p.2))).collect();
            seams(&d.free, &d.joints, &placed, &mut f);
            report += &format!("игра: {name}: деталей {}; {}\n", puts.len(), f.line());
            for l in f.leaks.iter().take(3) { report += &format!("    утечка у {} {:?}\n", l.2, l.0.map(|x| x.round())); }
            vsum.samples += f.samples;
            vsum.leaks.extend(f.leaks);
            vsum.no_roof.extend(f.no_roof);
            vsum.no_floor.extend(f.no_floor);
        }
        report += &format!("игра, всего {vn} ячеек: проб {}, утечек {}, без свода {}, без пола {}; образцов соседства плиток {}\n", vsum.samples, vsum.leaks.len(), vsum.no_roof.len(), vsum.no_floor.len(), vanilla_rels.len());
        // сборки генератора: подземелья 1 и 3 уровня, разные размеры залов, комнаты всех размеров
        let mut variants: Vec<(String, FreeParams)> = vec![];
        for s in 0..seeds {
            let (lv, cnt) = if s % 3 == 2 { (3, 36) } else { (1, 18 + (s as usize % 4) * 6) };
            let rs = match s % 4 { 0 => [4, 3, 0, 0], 1 => [4, 3, 3, 4], 2 => [4, 3, 5, 6], _ => [4, 3, 2, 3] };
            variants.push((format!("подземелье {s}, уровней {lv}, деталей {cnt}, залы {}–{}", rs[2], rs[3]), FreeParams { count: cnt, levels: lv, branch: 0.35, dead_ends: 0.2, seed: s, per_level: vec![], room: false, room_size: rs }));
        }
        if kit.tiles.is_some() {
            for wv in 3..=6 { for hv in 2..=6 {
                variants.push((format!("комната {wv}×{hv}"), FreeParams { count: 1, levels: 1, branch: 0.0, dead_ends: 0.0, seed: (wv * 10 + hv) as u64, per_level: vec![], room: true, room_size: [wv, hv, 2, 6] }));
            } }
        }
        let mut total = Found::default();
        let mut bad_tiles: HashMap<String, usize> = HashMap::new();
        let mut leak_by: HashMap<String, usize> = HashMap::new();
        for (vi, (label, fp)) in variants.iter().enumerate() {
            let tg = std::time::Instant::now();
            let plan = match free_generate(fp, &d.free, &d.joints, kit) { Ok(p) => p, Err(e) => { report += &format!("{label}: нет плана ({e})\n"); continue } };
            if std::env::var("MFRCS_TIMING").is_ok() { eprintln!("план {label}: {:.2} с", tg.elapsed().as_secs_f32()); }
            let places = free_build(&plan, &d.free, kit, [0.0; 3]);
            let mut w = World::new();
            let mut nomodel = vec![];
            for (n, p) in places.iter().enumerate() {
                match model(&p.id, &mut app) { Some(g) => w.add(&g, p.pos, p.rot, p.sc, n), None => nomodel.push(p.id.clone()) }
            }
            let mut f = Found::default();
            // пробы — по полу деталей
            let mut pts = vec![];
            let mut placed = vec![];
            for (_, p) in plan.alive() {
                let pc = &d.free[p.piece];
                pts.extend(floor_samples(pc, p.pos, p.q).into_iter().map(|x| (x, pc.id.clone())));
                placed.push((p.piece, p.pos, p.q));
            }
            probe(&w, &pts, &mut f);
            for (_, p) in plan.alive() {
                if let Some(e) = p.entry { step_at(&w, &world_socket(&d.free, p, e), &d.free[p.piece].id, &mut f); }
            }
            seams(&d.free, &d.joints, &placed, &mut f);
            // открытые проёмы
            let alive: Vec<(usize, &FPlace)> = plan.alive().collect();
            for &(ai, a) in &alive {
                for sa in 0..d.free[a.piece].sockets.len() {
                    if plan.plugs.contains(&(ai, sa)) || plan.exit == Some((ai, sa)) || plan.links.iter().any(|l| l.0 == (ai, sa) || l.1 == (ai, sa)) { continue; }
                    let wa = world_socket(&d.free, a, sa);
                    let joined = alive.iter().any(|&(bi, b)| bi != ai && (0..d.free[b.piece].sockets.len()).any(|sb| { let wb = world_socket(&d.free, b, sb); wb.side == (wa.side + 2) % 4 && (wa.pos[0] - wb.pos[0]).abs() <= 48.0 && (wa.pos[1] - wb.pos[1]).abs() <= 48.0 && (wa.floor - wb.floor).abs() <= 32.0 }));
                    if !joined { f.open.push(format!("{}#{sa} {:?}", d.free[a.piece].id, [wa.pos[0].round(), wa.pos[1].round(), wa.floor.round()])); }
                }
            }
            let puts: Vec<Put> = places.iter().filter(|p| p.kind != PlaceKind::Decor).map(|p| (p.id.clone(), p.pos, ((p.rot[2] / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize)).collect();
            for r in tile_rels(&puts, &tiles, step) {
                f.tile_pairs += 1;
                if !vanilla_rels.contains(&r) { *bad_tiles.entry(format!("{}→{} {:?} q{}", r.0, r.1, r.2.map(|x| x * 8), r.3)).or_default() += 1; f.tile_bad.push(r.0.clone()); }
            }
            // наложения: плитки одного зала друг с другом не считаются
            overlaps(&d.models, &puts, &HashSet::new(), &mut f);
            f.overlap.retain(|o| !(tiles.iter().any(|t| o.starts_with(t.as_str())) && tiles.iter().any(|t| o.contains(&format!("~{t} ")))));
            for l in &f.leaks { *leak_by.entry(l.2.clone()).or_default() += 1; }
            report += &format!("{label}: деталей {}, объектов {}{}; {}\n", plan.alive().count(), places.len(), if nomodel.is_empty() { String::new() } else { format!(" (без модели {nomodel:?})") }, f.line());
            for l in f.leaks.iter().take(4) { report += &format!("    утечка у {} {:?} → {:?}\n", l.2, l.0.map(|x| x.round()), [l.1[0], l.1[1]].map(|x| (x * 100.0).round() / 100.0)); }
            for s in f.steps.iter().take(4) { report += &format!("    ступенька у {} {:?} перепад {}\n", s.2, s.0.map(|x| x.round()), s.1); }
            for s in f.seam_bad.iter().take(3) { report += &format!("    стык не как в игре: {s}\n"); }
            for s in f.overlap.iter().take(4) { report += &format!("    наложение: {s}\n"); }
            for s in f.open.iter().take(4) { report += &format!("    открытый проём: {s}\n"); }
            for s in f.dup.iter().take(3) { report += &format!("    дубль: {s}\n"); }
            for s in f.no_floor.iter().take(2) { report += &format!("    без пола: {} {:?}\n", s.1, s.0.map(|x| x.round())); }
            for s in f.no_roof.iter().take(2) { report += &format!("    без свода: {} {:?}\n", s.1, s.0.map(|x| x.round())); }
            if vi < 4 || label.starts_with("комната 4×3") || label.starts_with("комната 6×6") || !f.leaks.is_empty() && vi < 40 {
                // по картинке на уровень
                for lv in 0..plan.levels {
                    let lz: Vec<f32> = plan.alive().filter(|(_, p)| p.level == lv).map(|(_, p)| p.pos[2]).collect();
                    if lz.is_empty() { continue; }
                    let lo = lz.iter().cloned().fold(f32::MAX, f32::min) - 200.0;
                    let hi = lz.iter().cloned().fold(f32::MIN, f32::max) + 300.0;
                    let name = format!("{}_{:02}_L{}.ppm", kit.key, vi, lv + 1);
                    draw(&outdir.join(name), &w, (lo, hi), &f);
                }
            }
            std::fs::write(outdir.join("placement.txt"), &report).unwrap();
            total.samples += f.samples;
            total.leaks.extend(f.leaks);
            total.no_floor.extend(f.no_floor);
            total.no_roof.extend(f.no_roof);
            total.steps.extend(f.steps);
            total.seam_bad.extend(f.seam_bad);
            total.seams += f.seams;
            total.tile_bad.extend(f.tile_bad);
            total.tile_pairs += f.tile_pairs;
            total.overlap.extend(f.overlap);
            total.dup.extend(f.dup);
            total.open.extend(f.open);
        }
        // обстановка: сколько предметов на деталь, алтари и урны на них — у сборок и в ячейках игры
        {
            let altar = |id: &str| id.contains("altar");
            let urn = |id: &str| id.starts_with("urn_");
            let on_altar = |places: &[(String, V3)]| -> (usize, usize, usize) {
                let alt: Vec<&V3> = places.iter().filter(|p| altar(&p.0)).map(|p| &p.1).collect();
                let urns: Vec<&V3> = places.iter().filter(|p| urn(&p.0)).map(|p| &p.1).collect();
                let on = urns.iter().filter(|u| alt.iter().any(|a| (u[0] - a[0]).hypot(u[1] - a[1]) < 70.0 && u[2] > a[2] + 30.0 && u[2] < a[2] + 120.0)).count();
                (alt.len(), urns.len(), on)
            };
            let mut cats: HashMap<String, usize> = HashMap::new();
            let (mut np, mut ni, mut na, mut nu, mut no) = (0, 0, 0, 0, 0);
            // правила стиля: редкий свет, существа, сундуки, вещи на алтарях, середины залов, существа в алтарях
            let rare = |id: &str| kit.spacing.iter().any(|(ids, _)| ids.iter().any(|p| p != "creatures" && pat_match(p, id)));
            let chest = |id: &str| kit.ensure.iter().any(|(ids, _)| ids.iter().any(|p| pat_match(p, id)));
            let bare_ok = |id: &str| kit.bare.iter().any(|(_, ok)| ok.iter().any(|p| pat_match(p, id)));
            let rules = |dec: &[(String, V3)], is_crea: &dyn Fn(&str) -> bool, mids: &[V3]| -> [usize; 7] {
                let alt: Vec<&V3> = dec.iter().filter(|p| altar(&p.0)).map(|p| &p.1).collect();
                let on = |a: &V3, p: &(String, V3)| (p.1[0] - a[0]).abs() < 70.0 && (p.1[1] - a[1]).abs() < 70.0 && p.1[2] > a[2] + 20.0 && p.1[2] < a[2] + 120.0;
                let with_items = alt.iter().filter(|a| dec.iter().any(|p| !altar(&p.0) && !urn(&p.0) && !p.0.starts_with("sound_") && on(a, p))).count();
                let crea_in_altar = dec.iter().filter(|p| is_crea(&p.0) && alt.iter().any(|a| (p.1[0] - a[0]).abs() < 60.0 && (p.1[1] - a[1]).abs() < 60.0 && p.1[2] < a[2] + 60.0)).count();
                let mid_busy = dec.iter().filter(|p| !is_crea(&p.0) && !p.0.starts_with("sound_") && !bare_ok(&p.0) && !p.0.contains("ashpit_01")
                    && mids.iter().any(|m| (p.1[0] - m[0]).abs() < 128.0 && (p.1[1] - m[1]).abs() < 128.0 && (p.1[2] - m[2]).abs() < 200.0)).count();
                [dec.iter().filter(|p| rare(&p.0)).count(), dec.iter().filter(|p| is_crea(&p.0)).count(), dec.iter().filter(|p| chest(&p.0)).count(), with_items, crea_in_altar, mid_busy, mids.len()]
            };
            let mut rg = [0usize; 7];
            // замечания к 3.6.7: кости над полом, жаровни у стены, существа в яме, тело с урнами, бра без косяка,
            // сундуки в стене, вещи в сундучках
            let mut fx = [0usize; 11];
            let mut rv = [0usize; 7];
            for (label, fp) in variants.iter().take(12) {
                let Ok(plan) = free_generate(fp, &d.free, &d.joints, kit) else { continue };
                let mut v = free_build(&plan, &d.free, kit, [0.0; 3]);
                let o = DecorOpts { lights: true, containers: true, creatures: true, clutter: true, loot: true, goods: 0, density: 0.5, mult: kit.decor_mult.max(1) };
                v.extend(decorate_spots_kit(&free_spots(&plan, &d.free, [0.0; 3]), &d.decor[0], &o, fp.seed, kit));
                let att = attach_decor(&v, &d.decor[0], &o, fp.seed, kit);
                v.extend(att);
                v.extend(free_centers(&plan, &d.free, kit, [0.0; 3], fp.seed));
                let urn_before = v.iter().filter(|p| urn(&p.id)).count();
                if std::env::var("MFRCS_SETTLE_SUM").is_ok() { eprintln!("CREA before {}", v.iter().filter(|p| matches!(d.tags.get(&p.id), Some(b"CREA" | b"LEVC"))).count()); }
                let ts = std::time::Instant::now();
                let st = settle_kit(&mut v, &|id: &str| d.models.get(id).cloned(), &|id: &str| d.hold(id), Some(kit));
                if std::env::var("MFRCS_SETTLE_SUM").is_ok() {
                    eprintln!("CREA after {} sconce00 {} attached {}", v.iter().filter(|p| matches!(d.tags.get(&p.id), Some(b"CREA" | b"LEVC"))).count(), v.iter().filter(|p| p.id.starts_with("light_sconce00")).count(), v.iter().filter(|p| p.grp >= 7_000_000 && p.grp < 8_000_000).count());
                    let top = |v: &Vec<String>| { let mut m: HashMap<&str, usize> = HashMap::new(); for x in v { *m.entry(x.as_str()).or_default() += 1; } let mut t: Vec<_> = m.into_iter().collect(); t.sort_by(|a, b| b.1.cmp(&a.1)); t.truncate(6); format!("{t:?} (списков существ {})", v.iter().filter(|x| x.contains("_lev")).count()) };
                    eprintln!("SUM {label}: висят {} {}; наложены {} {}; в стене {} {}; сдвинуто {} {}", st.floating.len(), top(&st.floating), st.overlap.len(), top(&st.overlap), st.in_wall.len(), top(&st.in_wall), st.dropped.len(), top(&st.dropped));
                }
                if std::env::var("MFRCS_TIMING").is_ok() { eprintln!("опоры {label}: {} объектов, {:.2} с", v.len(), ts.elapsed().as_secs_f32()); }
                if urn_before > 0 { report += &format!("  урн до проверки опор {urn_before}; висят {:?}; наложены {:?}; снаружи {:?}; в стене {:?}\n",
                    st.floating.iter().filter(|x| urn(x)).count(), st.overlap.iter().filter(|x| urn(x)).count(), st.outside.iter().filter(|x| urn(x)).count(), st.in_wall.iter().filter(|x| urn(x)).count()); }
                let dec: Vec<(String, V3)> = v.iter().filter(|p| p.kind == PlaceKind::Decor).map(|p| (p.id.clone(), p.pos)).collect();
                for p in &dec { *cats.entry(d.tags.get(&p.0).map(|t| String::from_utf8_lossy(t).to_string()).unwrap_or("?".into())).or_default() += 1; }
                {
                    use super::super::intsettle::{mesh_low, World};
                    let mut world = World::default();
                    for p in v.iter().filter(|p| p.kind != PlaceKind::Decor) { if let Some(g) = d.models.get(&p.id) { world.add_placed(g, p.pos, p.rot, p.sc); } }
                    let dec: Vec<&Place> = v.iter().filter(|p| p.kind == PlaceKind::Decor).collect();
                    let gbox = |p: &Place| d.models.get(&p.id).filter(|g| !g.is_empty()).map(|g| world_box(g, p.pos, p.rot, p.sc));
                    for p in &dec {
                        let Some((lo, hi)) = gbox(p) else { continue };
                        let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
                        if p.id.starts_with("furn_bone") {
                            let low = mesh_low(&d.models[&p.id], p.pos, p.rot, p.sc);
                            fx[0] += 1;
                            if let Some(f) = world.floor(cx, cy, low - 16.0, low + 1.0) { if low - f > 1.0 { fx[1] += 1; if std::env::var("MFRCS_SETTLE_SUM").is_ok() { eprintln!("BONE {} gap {:.1} rot {:?} h {:.0} grp {}", p.id, low - f, p.rot, hi[2] - lo[2], p.grp); } } }
                        }
                        if p.id.starts_with("light_velothi_brazier") {
                            fx[2] += 1;
                            if world.touches([lo[0] - 8.0, lo[1] - 8.0, lo[2] + 4.0], [hi[0] + 8.0, hi[1] + 8.0, hi[2]]) { fx[3] += 1; }
                        }
                        if p.id.contains("chest") && world.floor(cx, cy, lo[2] - 10.0, lo[2] + 10.0).is_some() {
                            fx[4] += 1;
                            let h = hi[2] - lo[2];
                            if world.touches([lo[0] + 2.0, lo[1] + 2.0, lo[2] + h * 0.3], [hi[0] - 2.0, hi[1] - 2.0, hi[2] - h * 0.2]) { fx[5] += 1; }
                        }
                        if p.id.starts_with("light_sconce00") && !v.iter().any(|q| q.id.starts_with("in_velothismall_dj") && (q.pos[0] - p.pos[0]).hypot(q.pos[1] - p.pos[1]) <= 160.0) { fx[6] += 1; }
                    }
                    let crea = |p: &Place| matches!(d.tags.get(&p.id), Some(b"CREA" | b"LEVC"));
                    fx[7] += dec.iter().filter(|c| crea(c) && dec.iter().any(|a| a.id.contains("ashpit_01") && (a.pos[0] - c.pos[0]).hypot(a.pos[1] - c.pos[1]) < 90.0 && (a.pos[2] - c.pos[2]).abs() < 200.0)).count();
                    for a in dec.iter().filter(|p| p.id == "furn_velothi_altar_01") {
                        let on: Vec<&&Place> = dec.iter().filter(|p| (p.pos[0] - a.pos[0]).abs() < 70.0 && (p.pos[1] - a.pos[1]).abs() < 70.0 && p.pos[2] > a.pos[2] + 16.0 && p.pos[2] < a.pos[2] + 160.0).collect();
                        if on.iter().any(|p| p.id.starts_with("contain_corpse")) { fx[8] += 1; if on.iter().any(|p| p.id.starts_with("urn_")) { fx[9] += 1; } }
                    }
                    // вещь на алтаре задевает сундучок / урну другого снимка или добавленную
                    for (i, p) in dec.iter().enumerate() {
                        let Some((lo, hi)) = gbox(p) else { continue };
                        if !(p.id.contains("chest") && (p.grp & TOP != 0 || dec.iter().any(|q| q.grp & TOP != 0 && q.grp & !TOP == p.grp))) { continue; }
                        for (j, q) in dec.iter().enumerate() {
                            if i == j || q.grp & !TOP != p.grp & !TOP || q.grp == p.grp || q.id.contains("altar") { continue; }
                            let Some((a, b)) = gbox(q) else { continue };
                            let ov = (0..3).map(|k| (hi[k].min(b[k]) - lo[k].max(a[k])).max(0.0)).product::<f32>();
                            if ov > 0.04 * (0..3).map(|k| b[k] - a[k]).product::<f32>().min((0..3).map(|k| hi[k] - lo[k]).product::<f32>()).max(1.0) { fx[10] += 1; }
                        }
                    }
                }
                let pcs = plan.alive().map(|(_, p)| if d.free[p.piece].parts.is_empty() { 1 } else { d.free[p.piece].parts.len() }).sum::<usize>();
                let (a, u, on) = on_altar(&dec);
                let mids: Vec<V3> = free_spots(&plan, &d.free, [0.0; 3]).into_iter().filter(|(id, _, _)| kit.bare.iter().any(|(ps, _)| ps.iter().any(|p| pat_match(p, id)))).map(|(_, c, _)| c).collect();
                let r = rules(&dec, &|id: &str| matches!(d.tags.get(id), Some(b"CREA" | b"LEVC")), &mids);
                for k in 0..7 { rg[k] += r[k]; }
                report += &format!("обстановка {label}: деталей {pcs}, предметов {}, алтарей {a} (с вещами {}), урн {u} (на алтарях {on}); жаровен/копий {}, существ {} (в алтарях {}), сундуков {}, лишнего в серединах залов {} на {} плиток\n", dec.len(), r[3], r[0], r[1], r[4], r[2], r[5], r[6]);
                np += pcs; ni += dec.len(); na += a; nu += u; no += on;
            }
            let pool_urns: usize = d.decor[0].by_piece.values().flatten().map(|sn| sn.iter().filter(|i| urn(&i.id)).count()).sum();
            let pool_alt: usize = d.decor[0].by_piece.values().flatten().map(|sn| sn.iter().filter(|i| altar(&i.id)).count()).sum();
            report += &format!("снимков {}, в них алтарей {pool_alt}, урн {pool_urns}\n", d.decor[0].snapshots());
            report += &format!("обстановка сборок: на деталь {:.1} предмета, алтарей {na}, урн {nu} (на алтарях {no}); по типам {cats:?}\n", ni as f32 / np.max(1) as f32);
            // игра
            let (mut vp, mut vi, mut va, mut vu, mut vo) = (0, 0, 0, 0, 0);
            for (text, refs) in &cells {
                let name = text.split('\u{1}').next().unwrap_or("");
                if kit.cells.is_empty() || !kit.cells.iter().any(|c| name.contains(c.as_str())) { continue; }
                vp += refs.iter().filter(|r| ix.contains_key(r.id.as_str()) || tiles.contains(&r.id)).count();
                let dec: Vec<(String, V3)> = refs.iter().filter(|r| r.tag != *b"DOOR" && !(r.tag == *b"STAT" && r.id.starts_with("in_"))).map(|r| (r.id.clone(), r.pos)).collect();
                let (a, u, on) = on_altar(&dec);
                vi += dec.len(); va += a; vu += u; vo += on;
                let mids: Vec<V3> = refs.iter().filter(|r| kit.bare.iter().any(|(ps, _)| ps.iter().any(|p| pat_match(p, &r.id)))).map(|r| r.pos).collect();
                let tags: HashMap<&str, [u8; 4]> = refs.iter().map(|r| (r.id.as_str(), r.tag)).collect();
                let r = rules(&dec, &|id: &str| matches!(tags.get(id), Some(b"CREA" | b"LEVC")), &mids);
                for k in 0..7 { rv[k] += r[k]; }
            }
            report += &format!("обстановка игры: на деталь {:.1} предмета, алтарей {va}, урн {vu} (на алтарях {vo})\n", vi as f32 / vp.max(1) as f32);
            let per = |x: usize, n: usize| x as f32 * 100.0 / n.max(1) as f32;
            report += &format!("правила (на 100 деталей) сборки / игра: жаровни и копья {:.1} / {:.1}; существа {:.1} / {:.1}; сундуки {:.1} / {:.1}; алтари с вещами {:.0}% / {:.0}%; существ в алтарях {} / {}; лишнего в серединах залов на плитку {:.2} / {:.2}\n",
                per(rg[0], np), per(rv[0], vp), per(rg[1], np), per(rv[1], vp), per(rg[2], np), per(rv[2], vp), per(rg[3], na), per(rv[3], va), rg[4], rv[4], rg[5] as f32 / rg[6].max(1) as f32, rv[5] as f32 / rv[6].max(1) as f32);
            report += &format!("проверки замечаний (сборки): кости над полом выше 1 ед. {} из {}; жаровни у стены (до 8 ед.) {} из {}; сундуки на полу, задевающие стену, {} из {}; бра sconce00 без косяка рядом {}; существа в яме ashpit_01 {}; тела на алтарях {} (с урнами {}); вещи алтаря, врезанные в сундучок, {}\n",
                fx[1], fx[0], fx[3], fx[2], fx[5], fx[4], fx[6], fx[7], fx[8], fx[9], fx[10]);
        }
        report += &format!("ИТОГ [{}]: {}\n", kit.key, total.line());
        let mut lb: Vec<_> = leak_by.into_iter().collect();
        lb.sort_by(|a, b| b.1.cmp(&a.1));
        report += &format!("  утечки по деталям: {lb:?}\n");
        let mut bt: Vec<_> = bad_tiles.into_iter().collect();
        bt.sort_by(|a, b| b.1.cmp(&a.1));
        report += &format!("  соседство плиток, которого нет в игре: {:?}\n\n", &bt[..bt.len().min(20)]);
    }
    std::fs::write(outdir.join("placement.txt"), &report).unwrap();
    println!("{report}");
}
