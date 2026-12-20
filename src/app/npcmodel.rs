//! сборка модели NPC для окна рендера: скелет расы, части тела по расе и полу, голова, прическа, броня и одежда из инвентаря
//! (как в OpenMW: скиннутая геометрия садится на кости скелета по именам, жесткие части крепятся к кости слота)
use super::nifview::{self, RawPart, Skel};
use super::render::{le_u32, r3log, subs, text, R3};
use super::ui::App;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// кость крепления по слоту брони/одежды (INDX), имена узлов скелета Morrowind
fn slot_bone(slot: u8) -> &'static str {
    match slot {
        0 | 1 => "Head", 2 => "Neck", 3 => "Chest", 4 | 5 => "Groin", 6 => "Right Hand", 7 => "Left Hand", 8 => "Right Wrist", 9 => "Left Wrist",
        10 => "Shield Bone", 11 => "Right Forearm", 12 => "Left Forearm", 13 => "Right Upper Arm", 14 => "Left Upper Arm", 15 => "Right Foot", 16 => "Left Foot",
        17 => "Right Ankle", 18 => "Left Ankle", 19 => "Right Knee", 20 => "Left Knee", 21 => "Right Upper Leg", 22 => "Left Upper Leg",
        23 => "Right Clavicle", 24 => "Left Clavicle", 25 => "Weapon Bone", _ => "Tail",
    }
}

/// слот брони (INDX) -> (часть кожи BYDT, сторона: 0 обе, 1 правая, 2 левая); None - слот не закрывает кожу
fn slot_skin(slot: u8) -> Option<(u8, u8)> {
    Some(match slot {
        0 => (0, 0), 1 => (1, 0), 2 => (2, 0), 3 => (3, 0), 4 => (4, 0),
        6 => (5, 1), 7 => (5, 2), 8 => (6, 1), 9 => (6, 2), 11 => (7, 1), 12 => (7, 2), 13 => (8, 1), 14 => (8, 2),
        15 => (9, 1), 16 => (9, 2), 17 => (10, 1), 18 => (10, 2), 19 => (11, 1), 20 => (11, 2), 21 => (12, 1), 22 => (12, 2),
        23 => (13, 1), 24 => (13, 2), 26 => (14, 0),
        _ => return None,
    })
}

/// имя узла скиннутой формы ("Tri Left Hand") -> (часть кожи, сторона); None - служебная форма
fn shape_part(name: &str) -> Option<(u8, u8)> {
    let n = name.to_lowercase();
    let n = n.trim().strip_prefix("tri ").unwrap_or(n.trim()).to_string();
    let (side, base) = if let Some(r) = n.strip_prefix("left ") { (2u8, r.to_string()) } else if let Some(r) = n.strip_prefix("right ") { (1u8, r.to_string()) } else { (0u8, n) };
    let base = base.trim();
    let base = match base.rsplit_once(' ') { Some((h, t)) if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) => h.trim(), _ => base };
    let p = match base {
        "head" => 0, "neck" => 2, "chest" => 3, "groin" => 4, "hand" => 5, "wrist" => 6, "forearm" => 7, "upper arm" => 8,
        "foot" => 9, "ankle" => 10, "knee" => 11, "upper leg" => 12, "clavicle" | "pauldron" => 13, "tail" => 14,
        _ => return None,
    };
    Some((p, side))
}

fn skin_bone(_part: u8) -> &'static str { "Bip01" }

impl App {
    /// индекс частей кожи рас: (раса, часть, женская) -> запись BODY
    fn npc_body_index(&self, r3: &mut R3) {
        if r3.body_gen == self.gen && !r3.body_idx.is_empty() { return; }
        r3.body_gen = self.gen;
        r3.body_idx.clear();
        for ((tag, _), &(fi, ri)) in self.win.iter() {
            if tag != "BODY" { continue; }
            let f = &self.files[fi];
            let (mut race, mut bydt, mut model) = (String::new(), [0u8; 4], String::new());
            for (st, d) in subs(f.raw(ri)) {
                match &st {
                    b"FNAM" => race = text(f.enc, d).to_lowercase(),
                    b"BYDT" if d.len() >= 4 => bydt = [d[0], d[1], d[2], d[3]],
                    b"MODL" => model = text(f.enc, d).to_lowercase(),
                    _ => {}
                }
            }
            if race.is_empty() || bydt[1] != 0 || bydt[3] != 0 || model.is_empty() || model.contains(".1st") { continue; }
            let key = (race, bydt[0], bydt[2] & 1 != 0);
            match r3.body_idx.get(&key) { Some(&(of, orr)) if (of, orr) > (fi, ri) => {} _ => { r3.body_idx.insert(key, (fi, ri)); } }
        }
    }

    fn body_model(&self, tag: &str, id: &str) -> Option<String> {
        let &(fi, ri) = self.win.get(&(tag.to_string(), id.to_lowercase()))?;
        let f = &self.files[fi];
        for (st, d) in subs(f.raw(ri)) { if &st == b"MODL" { let m = text(f.enc, d); if !m.trim().is_empty() { return Some(m); } } }
        None
    }

    /// часть тела из файла: разбор кэшируется на всю сцену (у NPC одной расы файлы общие)
    fn npc_load(&mut self, r3: &mut R3, model: &str, bone: &str, skel: &Skel, cache: bool) -> Vec<RawPart> {
        let rel = model.replace('/', "\\");
        let key = format!("{}|{}", rel.to_lowercase(), bone.to_lowercase());
        if cache { if let Some(v) = r3.npc_cache.get(&key) { return (**v).clone(); } }
        let v = self.assets.read("Meshes", &rel).and_then(|b| nifview::extract_on(&b, skel, bone).ok()).unwrap_or_default();
        if cache { r3.npc_cache.insert(key, Arc::new(v.clone())); }
        v
    }

    fn npc_frame(&mut self, name: &str, frame: u32) -> Option<Vec<u8>> {
        let model = self.assets.read("Meshes", name)?;
        let kf = super::animation::companion(&mut self.assets, name);
        super::animation::frame(&model, kf.as_deref(), frame)
    }

    fn npc_skeleton(&mut self, r3: &mut R3, name: &str) -> Option<Arc<Skel>> {
        if let Some(s) = r3.skels.get(name) { return s.clone(); }
        let res = self.assets.read("Meshes", name).and_then(|b| nifview::skeleton(&b).ok()).map(Arc::new);
        r3.skels.insert(name.to_string(), res.clone());
        res
    }

    /// слоты экипировки NPC: слот (INDX) -> id части тела; лучший предмет по цене, броня сильнее одежды
    fn npc_equipment(&self, items: &[(String, i32)], female: bool) -> (BTreeMap<u8, String>, bool) {
        // в слоте остаётся одна вещь: мантия закрывает броню, броня закрывает одежду; внутри слоя побеждает более дорогая
        let mut best: BTreeMap<u8, (u8, u32, String)> = BTreeMap::new();
        let mut robe = false;
        for (id, cnt) in items {
            if *cnt == 0 { continue; }
            for (tag, prio0) in [("ARMO", 2u8), ("CLOT", 1u8)] {
                let Some(&(fi, ri)) = self.win.get(&(tag.to_string(), id.to_lowercase())) else { continue };
                let f = &self.files[fi];
                let mut value = 0u32;
                let mut prio = prio0;
                let mut cur: Option<u8> = None;
                let mut parts: Vec<(u8, String, String)> = vec![];
                for (st, d) in subs(f.raw(ri)) {
                    match &st {
                        b"AODT" if d.len() >= 12 => value = le_u32(d, 8),
                        b"CTDT" if d.len() >= 10 => { value = u16::from_le_bytes([d[8], d[9]]) as u32; if le_u32(d, 0) == 4 { prio = 3; } }
                        b"INDX" if !d.is_empty() => { cur = Some(d[0]); parts.push((d[0], String::new(), String::new())); }
                        b"BNAM" => if let (Some(_), Some(p)) = (cur, parts.last_mut()) { p.1 = text(f.enc, d); },
                        b"CNAM" => if let (Some(_), Some(p)) = (cur, parts.last_mut()) { p.2 = text(f.enc, d); },
                        _ => {}
                    }
                }
                if prio == 3 { robe = true; }
                for (slot, m, fm) in parts {
                    let body = if female && !fm.trim().is_empty() { fm } else { m };
                    if body.trim().is_empty() || slot == 10 || slot == 25 { continue; }
                    let better = match best.get(&slot) { None => true, Some((p, v, _)) => (prio, value) > (*p, *v) };
                    if better { best.insert(slot, (prio, value, body)); }
                }
                break;
            }
        }
        // мантия закрывает всё, кроме шлема, головы и шеи, наплечников, кистей и стоп
        if robe { best.retain(|slot, (p, _, _)| *p == 3 || matches!(*slot, 0 | 1 | 2 | 6 | 7 | 15 | 16 | 23 | 24)); }
        // рукав не должен просвечивать сквозь перчатку или наруч: броня на кисти или запястье убирает рукав одежды на запястье и предплечье;
        // плечо рукава остается. На ногах, как в игре, каждый слот сам по себе: сапоги закрывают только свои слоты, штанина на колене и бедре видна
        for (arm, cloth) in [(&[6u8, 8][..], &[8u8, 11][..]), (&[7, 9], &[9, 12])] {
            if arm.iter().any(|s| best.get(s).map_or(false, |(p, _, _)| *p == 2)) {
                for s in cloth { if best.get(s).map_or(false, |(p, _, _)| *p == 1) { best.remove(s); } }
            }
        }
        (best.into_iter().map(|(k, (_, _, b))| (k, b)).collect(), robe)
    }

    /// оружие и щит в руках: лучшее по цене холодное оружие и щит из инвентаря (как показывает TES CS); возвращает файлы моделей
    fn npc_held(&self, items: &[(String, i32)]) -> (Option<String>, Option<String>) {
        let (mut weap, mut shield): (Option<(u32, String)>, Option<(u32, String)>) = (None, None);
        for (id, cnt) in items {
            if *cnt == 0 { continue; }
            let lc = id.to_lowercase();
            if let Some(&(fi, ri)) = self.win.get(&("WEAP".to_string(), lc.clone())) {
                let f = &self.files[fi];
                let (mut model, mut value, mut ty) = (String::new(), 0u32, 255u16);
                for (st, d) in subs(f.raw(ri)) {
                    match &st {
                        b"MODL" => model = text(f.enc, d),
                        b"WPDT" if d.len() >= 10 => { value = le_u32(d, 4); ty = u16::from_le_bytes([d[8], d[9]]); }
                        _ => {}
                    }
                }
                // только холодное оружие (типы 0-8): луки, метательное и боеприпасы не рисуем
                if ty <= 8 && !model.trim().is_empty() && weap.as_ref().map_or(true, |w| value > w.0) { weap = Some((value, model)); }
            } else if let Some(&(fi, ri)) = self.win.get(&("ARMO".to_string(), lc)) {
                let f = &self.files[fi];
                let (mut model, mut value, mut ty) = (String::new(), 0u32, 255u32);
                for (st, d) in subs(f.raw(ri)) {
                    match &st {
                        b"MODL" => model = text(f.enc, d),
                        b"AODT" if d.len() >= 12 => { ty = le_u32(d, 0); value = le_u32(d, 8); }
                        _ => {}
                    }
                }
                if ty == 8 && !model.trim().is_empty() && shield.as_ref().map_or(true, |w| value > w.0) { shield = Some((value, model)); }
            }
        }
        (weap.map(|w| w.1), shield.map(|w| w.1))
    }

    /// подпись записи NPC (раса, пол, голова, прическа, инвентарь): при её смене модель в окне рендера собирается заново
    pub(super) fn npc_sig(&self, id: &str) -> u64 {
        use std::hash::{Hash, Hasher};
        let Some(&(fi, ri)) = self.win.get(&("NPC_".to_string(), id.to_lowercase())) else { return 0 };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let f = &self.files[fi];
        for (st, d) in subs(f.raw(ri)) { if matches!(&st, b"RNAM" | b"FLAG" | b"BNAM" | b"KNAM" | b"NPCO" | b"MODL") { st.hash(&mut h); d.hash(&mut h); } }
        h.finish()
    }

    /// части модели NPC по записи (пусто - нечего собрать, тогда рисуется заглушка)
    pub(super) fn npc_parts(&mut self, r3: &mut R3, id: &str, frame: Option<u32>) -> Vec<RawPart> {
        // в пути модели после ID стоит подпись записи ("id\\подпись")
        let id = id.rsplit_once('\\').map_or(id, |x| x.0);
        let Some(&(fi, ri)) = self.win.get(&("NPC_".to_string(), id.to_lowercase())) else { return vec![] };
        let (mut race, mut female, mut head, mut hair, mut custom) = (String::new(), false, String::new(), String::new(), String::new());
        let mut items: Vec<(String, i32)> = vec![];
        {
            let f = &self.files[fi];
            for (st, d) in subs(f.raw(ri)) {
                match &st {
                    b"RNAM" => race = text(f.enc, d).to_lowercase(),
                    b"MODL" => custom = text(f.enc, d),
                    b"FLAG" if d.len() >= 4 => female = le_u32(d, 0) & 1 != 0,
                    b"BNAM" => head = text(f.enc, d),
                    b"KNAM" => hair = text(f.enc, d),
                    b"NPCO" if d.len() >= 8 => items.push((text(f.enc, &d[4..]), le_u32(d, 0) as i32)),
                    _ => {}
                }
            }
        }
        if race.is_empty() { return vec![]; }
        self.npc_body_index(r3);
        let beast = race.contains("khajiit") || race.contains("argonian");
        let skel_name = if beast { "base_animkna.nif" } else if female { "base_anim_female.nif" } else { "base_anim.nif" };
        let custom = custom.trim().to_string();
        let skel = (if custom.is_empty() { None } else { self.npc_skeleton(r3, &custom) }).or_else(|| self.npc_skeleton(r3, skel_name)).or_else(|| self.npc_skeleton(r3, "base_anim.nif"));
        let Some(mut skel) = skel else { r3log(&format!("NPC {id}: нет скелета {skel_name}")); return vec![] };
        let custom_frame = frame.filter(|_| !custom.is_empty()).and_then(|frame| self.npc_frame(&custom, frame));
        if let Some(frame) = frame {
            let next = custom_frame.as_deref().and_then(|b| nifview::skeleton(b).ok())
                .or_else(|| self.npc_frame(skel_name, frame).and_then(|b| nifview::skeleton(&b).ok()));
            let Some(next) = next else { return vec![] };
            skel = Arc::new(next);
        }
        let cache = frame.is_none();
        // в файлах анимаций (например MFR\b\AM_Cough.nif) точек крепления Head, Neck, Left Hand и т.д. нет как узлов (вместо них формы-заглушки):
        // недостающие точки берем из обычного скелета расы и пола, иначе голова и прическа оказываются под землей
        if !custom.is_empty() {
            if let Some(def) = self.npc_skeleton(r3, skel_name) {
                if def.keys().any(|k| !skel.contains_key(k)) {
                    let mut m = (*skel).clone();
                    for (k, w) in def.iter() { m.entry(k.clone()).or_insert(*w); }
                    skel = Arc::new(m);
                }
            }
        }
        let (equip, robe) = self.npc_equipment(&items, female);

        let mut out: Vec<RawPart> = vec![];
        // собственная модель NPC: её видимая геометрия (например кирка в руке) рисуется вместе с частями тела; полотно «Shadow» — тень, не тело
        if !custom.is_empty() {
            if let Some(b) = custom_frame.or_else(|| self.assets.read("Meshes", &custom)) { if let Ok(ps) = nifview::extract(&b, false) {
                // формы без текстуры с именами частей тела (Head, Left Knee, Tri QuadPatch01) - заглушки точек крепления, в игре не видны
                out.extend(ps.into_iter().filter(|p| p.v.len() >= 6 && !(p.tex.is_none() && (shape_part(&p.name).is_some() || p.name.to_lowercase().contains("quadpatch")))));
            } }
        }
        // броня и одежда: если файла части нет (нет в Data Files и BSA), кожа под ней остается видимой
        let mut covered: HashSet<(u8, u8)> = HashSet::new();
        for (slot, body) in &equip {
            let Some(m) = self.body_model("BODY", body) else { continue };
            let mut v = self.npc_load(r3, &m, slot_bone(*slot), &skel, cache);
            // общий скинованный файл брони (A_M_Chitin_skinned.NIF и др.) содержит формы обеих сторон под одним именем: для левого и правого слота оставляем формы своей стороны
            if let Some((part, side)) = slot_skin(*slot) {
                let mx = |p: &RawPart| if p.v.is_empty() { 0.0 } else { p.v.iter().map(|q| q[0]).sum::<f32>() / p.v.len() as f32 };
                let flags: Vec<bool> = v.iter().map(|p| shape_part(&p.name).map_or(true, |(pp, sd)| pp == part && (side == 0 || sd == 0 || sd == side))).collect();
                if flags.iter().any(|&b| b) { let mut it = flags.into_iter(); v.retain(|_| it.next().unwrap_or(true)); }
                if side != 0 && !v.iter().any(|p| p.bill) {
                    let xs: Vec<f32> = v.iter().map(|p| mx(p)).collect();
                    // левая сторона у моделей лежит при отрицательных X
                    if xs.iter().any(|&x| x < -5.0) && xs.iter().any(|&x| x > 5.0) {
                        let mut it = xs.into_iter();
                        v.retain(|_| { let x = it.next().unwrap_or(0.0); if side == 2 { x < -5.0 } else { x > 5.0 } });
                    }
                }
            }
            // статичная часть для одной стороны, назначенная на кость другой (левый наплечник с мешем правого): как в игре, зеркалим
            let bone = slot_bone(*slot);
            let (nv, sum) = v.iter().fold((0usize, 0f32), |a, p| (a.0 + p.v.len(), a.1 + p.v.iter().map(|q| q[0]).sum::<f32>()));
            if nv > 0 && !v.iter().any(|p| p.bill) {
                let mx = sum / nv as f32;
                let other = if bone.starts_with("Left ") { Some(bone.replacen("Left ", "Right ", 1)) } else if bone.starts_with("Right ") { Some(bone.replacen("Right ", "Left ", 1)) } else { None };
                if let Some(o) = other {
                    if (bone.starts_with("Left ") && mx > 5.0) || (bone.starts_with("Right ") && mx < -5.0) {
                        v = self.npc_load(r3, &m, &o, &skel, cache);
                        for p in v.iter_mut() {
                            for q in p.v.iter_mut() { q[0] = -q[0]; }
                            for q in p.n.iter_mut() { q[0] = -q[0]; }
                            for t in p.idx.chunks_mut(3) { if t.len() == 3 { t.swap(1, 2); } }
                        }
                    }
                }
            }
            r3log(&format!("  equip slot {slot} {body} -> {m}: {} форм", v.len()));
            if v.is_empty() { continue; }
            if let Some(c) = slot_skin(*slot) { covered.insert(c); }
            out.extend(v);
        }
        // кожа под мантией не видна: грудь, пах, запястья, предплечья, плечи, лодыжки, колени и бёдра
        if robe { for p in [3u8, 4, 6, 7, 8, 10, 11, 12] { covered.insert((p, 0)); } }
        let blocked = |p: u8, side: u8| covered.contains(&(p, 0)) || (side != 0 && covered.contains(&(p, side))) || (side == 0 && covered.contains(&(p, 1)) && covered.contains(&(p, 2)));
        // оружие и щит в руках
        let (weap, shield) = self.npc_held(&items);
        for (m, bone) in [(weap, "Weapon Bone"), (shield, "Shield Bone")] {
            let Some(m) = m else { continue };
            let v = self.npc_load(r3, &m, bone, &skel, cache);
            r3log(&format!("  held {bone} {m}: {} форм", v.len()));
            out.extend(v);
        }
        // голова и прическа
        if !head.trim().is_empty() {
            if let Some(m) = self.body_model("BODY", &head) { out.extend(self.npc_load(r3, &m, "Head", &skel, cache)); }
        }
        if !hair.trim().is_empty() && !covered.contains(&(1, 0)) && !covered.contains(&(0, 0)) {
            if let Some(m) = self.body_model("BODY", &hair) { out.extend(self.npc_load(r3, &m, "Head", &skel, cache)); }
        }
        // кожа: по файлу на часть, из файла берем только формы этой части (в общих файлах "Skins" лежит все тело)
        for part in 2u8..=14 {
            let Some(&(bf, br)) = r3.body_idx.get(&(race.clone(), part, female)) else { continue };
            let model = { let f = &self.files[bf]; subs(f.raw(br)).into_iter().find(|(s, _)| s == b"MODL").map(|(_, d)| text(f.enc, d)).unwrap_or_default() };
            if model.trim().is_empty() { continue; }
            for p in self.npc_load(r3, &model, skin_bone(part), &skel, cache) {
                if p.v.len() < 6 { continue; }
                match shape_part(&p.name) {
                    Some((pp, side)) if pp == part => { if !blocked(pp, side) { out.push(p); } }
                    _ => {}
                }
            }
        }
        // рост и вес расы (RADT: рост м/ж, вес м/ж): TES CS и игра растягивают модель по X и Y весом, по Z ростом
        if let Some(&(rf, rr)) = self.win.get(&("RACE".to_string(), race.clone())) {
            let f = &self.files[rf];
            for (st, d) in subs(f.raw(rr)) {
                if &st == b"RADT" && d.len() >= 136 {
                    let g = |o: usize| f32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
                    let (h, wt) = if female { (g(124), g(132)) } else { (g(120), g(128)) };
                    if h > 0.1 && wt > 0.1 && ((h - 1.0).abs() > 1e-3 || (wt - 1.0).abs() > 1e-3) {
                        for p in out.iter_mut() {
                            for q in p.v.iter_mut() { q[0] *= wt; q[1] *= wt; q[2] *= h; }
                            for q in p.n.iter_mut() {
                                let n = [q[0] / wt, q[1] / wt, q[2] / h];
                                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
                                *q = [n[0] / l, n[1] / l, n[2] / l];
                            }
                        }
                    }
                }
            }
        }
        for p in &out {
            let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
            for v in &p.v { for k in 0..3 { mn[k] = mn[k].min(v[k]); mx[k] = mx[k].max(v[k]); } }
            r3log(&format!("  part {:?} tex={:?} verts={} bbox={:.0?}..{:.0?}", p.name, p.tex, p.v.len(), mn, mx));
        }
        r3log(&format!("NPC {id}: race={race} f={female} head={head} hair={hair} equip={} parts={}", equip.len(), out.len()));
        out
    }
}
