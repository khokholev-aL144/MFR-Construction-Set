//! расчёты для форм NPC и контейнеров: автопросчёт характеристик (Auto Calculate Stats), вес предметов, данные заклинаний
//! Формулы совпадают с TES CS (проверены по значениям из окон оригинального CS на нескольких NPC)
use super::lookups::{ATTRS, EFFECTS, SKILLS};
use super::ui::App;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::rc::Rc;

pub struct RaceI { pub attrs: [[i32; 2]; 8], pub bonus: Vec<(usize, i32)>, pub spells: Vec<String> }
pub struct ClassI { pub attrs: [usize; 2], pub spec: u8, pub major: Vec<usize>, pub minor: Vec<usize> }
pub struct SpellI { pub ty: String, pub cost: i32, pub always: bool, pub effects: Vec<EffI> }
pub struct EffI { pub effect: String, pub min: f32, pub max: f32, pub dur: f32, pub area: f32, pub target: bool }

#[derive(Default)]
pub struct ActorCache {
    index: HashMap<[u8; 4], HashMap<String, (usize, usize)>>,
    weight: HashMap<String, f32>,
    spells: HashMap<String, Option<Rc<SpellI>>>,
    races: HashMap<String, Option<Rc<RaceI>>>,
    classes: HashMap<String, Option<Rc<ClassI>>>,
    skills: Option<Rc<Vec<(usize, u8)>>>,
    gmst: HashMap<String, f32>,
    school: Option<Rc<HashMap<String, (usize, f32)>>>,
    mg: Option<Rc<HashMap<usize, MgefA>>>,
    spl: Option<Rc<Vec<SpelA>>>,
    autosp: HashMap<String, Vec<String>>,
}

pub struct Calc { pub attrs: [i32; 8], pub skills: [i32; 27], pub health: i32, pub magicka: i32, pub fatigue: i32 }

impl Calc {
    /// значения в виде блока stats записи NPC (как их хранит плагин при отключённом Auto Calculate)
    pub fn to_json(&self) -> Value {
        json!({"attributes": self.attrs.to_vec(), "skills": self.skills.to_vec(), "health": self.health, "magicka": self.magicka, "fatigue": self.fatigue})
    }
}

fn s_at(v: &Value, p: &str) -> String { v.pointer(p).and_then(|x| x.as_str()).unwrap_or("").to_string() }
fn skill_ix(n: &str) -> Option<usize> { SKILLS.iter().position(|s| *s == n) }

/// флаги эффектов, которые игра и CS задают жестко (в файле у MGEF хранятся только 0x200 / 0x400 / 0x800), по номеру эффекта
const HARD_FLAGS: [u32; 143] = [0x11c8, 0x11c0, 0x11c8, 0x11e0, 0x11e0, 0x11e0, 0x11e0, 0x11d0, 0x11c0, 0x11c0, 0x11e0, 0x11c0, 0x11184, 0x11184, 0x1f0, 0x1f0, 0x1f0, 0x11d2, 0x11f0, 0x11d0, 0x11d0, 0x11d1, 0x1d2, 0x1f0, 0x1d0, 0x1d0, 0x1d1, 0x1f0, 0x11d0, 0x11d0, 0x11d0, 0x11d0, 0x11d0, 0x11d0, 0x11d0, 0x11d0, 0x11d0, 0x1d0, 0x1d0, 0x11c8, 0x31c0, 0x11c0, 0x11c0, 0x11c0, 0x1180, 0x11d8, 0x11d8, 0x11d0, 0x11d0, 0x11180, 0x11180, 0x11180, 0x11180, 0x11180, 0x11180, 0x11180, 0x11180, 0x11c4, 0x111b8, 0x1040, 0x104c, 0x104c, 0x104c, 0x104c, 0x1040, 0x1040, 0x1040, 0x11c0, 0x11c0, 0x1cc, 0x1cc, 0x1cc, 0x1cc, 0x1cc, 0x1c2, 0x1c0, 0x1c0, 0x1c0, 0x1c1, 0x11c2, 0x11c0, 0x11c0, 0x11c0, 0x11c1, 0x11c0, 0x21192, 0x20190, 0x20190, 0x20190, 0x21191, 0x11c0, 0x11c0, 0x11c0, 0x11c0, 0x11c0, 0x11c0, 0x11c0, 0x11c0, 0x11c0, 0x11c0, 0x1c0, 0x11190, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x9048, 0x11c0, 0x1180, 0x1180, 0x5048, 0x5048, 0x5048, 0x5048, 0x5048, 0x5048, 0x1188, 0x5048, 0x5048, 0x5048, 0x5048, 0x5048, 0x1048, 0x104c, 0x1048, 0x40, 0x11c8, 0x1048, 0x1048, 0x1048, 0x1048, 0x1048, 0x1048];

/// эффект для автоподбора заклинаний: школа (номер навыка), базовая стоимость, флаги
#[derive(Clone, Copy)]
struct MgefA { school: usize, base: f32, flags: u32 }

/// заклинание для автоподбора: ID, тип Spell, флаги, стоимость, эффекты (эффект, навык, атрибут, дальность, площадь, длительность, мин, макс)
struct SpelA { id: String, spell: bool, autocalc: bool, always: bool, cost: i32, effects: Vec<(usize, i32, i32, u8, i32, i32, i32, i32)> }

impl App {
    fn mgef_table(&mut self) -> Rc<HashMap<usize, MgefA>> {
        if let Some(m) = &self.ac.mg { return m.clone(); }
        let mut m = HashMap::new();
        for (f, r) in self.by_type.get(b"MGEF").cloned().unwrap_or_default() {
            let Ok(v) = self.files[f].record_json(r) else { continue };
            let Some(ix) = EFFECTS.iter().position(|e| *e == s_at(&v, "/effect_id")) else { continue };
            let fs = s_at(&v, "/data/flags");
            let mut fl = HARD_FLAGS.get(ix).copied().unwrap_or(0);
            for (n, b) in [("ALLOW_SPELLMAKING", 0x200u32), ("ALLOW_ENCHANTING", 0x400), ("NEGATIVE_LIGHTING", 0x800)] { if super::widgets::has_flag(&fs, n) { fl |= b; } }
            let school = skill_ix(&s_at(&v, "/data/school")).unwrap_or(11);
            m.insert(ix, MgefA { school, base: v.pointer("/data/base_cost").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32, flags: fl });
        }
        let rc = Rc::new(m);
        self.ac.mg = Some(rc.clone());
        rc
    }

    /// все заклинания в порядке загрузки, как их перебирает игра: место записи — где ID встретился впервые, данные — от победителя
    fn spells_in_load_order(&mut self) -> Rc<Vec<SpelA>> {
        if let Some(l) = &self.ac.spl { return l.clone(); }
        let mut order: Vec<String> = vec![];
        let mut seen = std::collections::HashSet::new();
        for f in &self.files { for r in f.recs.iter().skip(1) { if &r.tag == b"SPEL" && !r.hidden { let k = r.id.to_lowercase(); if seen.insert(k.clone()) { order.push(k); } } } }
        let mut out = vec![];
        for k in order {
            let Some(&(f, r)) = self.win.get(&(String::from("SPEL"), k)) else { continue };
            if self.files[f].recs[r].deleted() { continue; }
            let Ok(v) = self.files[f].record_json(r) else { continue };
            let fl = s_at(&v, "/data/flags");
            let effects = v.pointer("/effects").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|e| {
                let ix = EFFECTS.iter().position(|x| *x == s_at(e, "/magic_effect"))?;
                let n = |p: &str| e.pointer(p).and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                let sk = skill_ix(&s_at(e, "/skill")).map(|x| x as i32).unwrap_or(-1);
                let at = ATTRS.iter().position(|x| *x == s_at(e, "/attribute")).map(|x| x as i32).unwrap_or(-1);
                let rg = match s_at(e, "/range").as_str() { "OnTouch" => 1, "OnTarget" => 2, _ => 0 };
                Some((ix, sk, at, rg, n("/area"), n("/duration"), n("/min_magnitude"), n("/max_magnitude")))
            }).collect()).unwrap_or_default();
            out.push(SpelA { id: s_at(&v, "/id"), spell: s_at(&v, "/data/spell_type") == "Spell", autocalc: super::widgets::has_flag(&fl, "AUTO_CALCULATE"), always: super::widgets::has_flag(&fl, "ALWAYS_SUCCEEDS"), cost: v.pointer("/data/cost").and_then(|x| x.as_i64()).unwrap_or(0) as i32, effects });
        }
        let rc = Rc::new(out);
        self.ac.spl = Some(rc.clone());
        rc
    }

    /// заклинания, которые игра и TES CS подбирают NPC с Auto Calculate (алгоритм движка, как в OpenMW autocalcspell.cpp).
    /// CS при снятии галочки Auto Calculate записывает их в список заклинаний NPC, чтобы NPC их не потерял
    pub fn autocalc_npc_spells(&mut self, attrs: &[i32; 8], skills: &[i32; 27], race: &str) -> Vec<String> {
        let key = format!("{}|{:?}|{:?}", race.to_lowercase(), attrs, skills);
        if let Some(x) = self.ac.autosp.get(&key) { return x.clone(); }
        let out = self.autocalc_npc_spells_raw(attrs, skills, race);
        self.ac.autosp.insert(key, out.clone());
        out
    }

    fn autocalc_npc_spells_raw(&mut self, attrs: &[i32; 8], skills: &[i32; 27], race: &str) -> Vec<String> {
        let mg = self.mgef_table();
        let sp = self.spells_in_load_order();
        let race_sp: Vec<String> = self.race_info(race).map(|r| r.spells.iter().map(|x| x.to_lowercase()).collect()).unwrap_or_default();
        let mult = self.gmst_f("fEffectCostMult", 0.5);
        let base_magicka = self.gmst_f("fNPCbaseMagickaMult", 2.0) * attrs[1] as f32;
        let times = self.gmst_f("iAutoSpellTimesCanCast", 3.0);
        let att_min = self.gmst_f("iAutoSpellAttSkillMin", 70.0) as i32;
        let chance_min = self.gmst_f("fAutoSpellChance", 80.0);
        // школы: навык -> (лимит, счетчик, предел достигнут, минимальная стоимость, самое слабое)
        let mut caps: HashMap<usize, (i32, i32, bool, i32, Option<usize>)> = HashMap::new();
        for (sk, g) in [(11usize, "iAutoSpellAlterationMax"), (13, "iAutoSpellConjurationMax"), (10, "iAutoSpellDestructionMax"), (12, "iAutoSpellIllusionMax"), (14, "iAutoSpellMysticismMax"), (15, "iAutoSpellRestorationMax")] {
            let lim = self.gmst_f(g, 5.0) as i32;
            caps.insert(sk, (lim, 0, lim <= 0, i32::MAX, None));
        }
        let cost_of = |s: &SpelA| -> i32 {
            if !s.autocalc { return s.cost; }
            let mut c = 0.0f32;
            for e in &s.effects {
                let Some(m) = mg.get(&e.0) else { continue };
                let (mut mn, mut mx) = (e.6, e.7);
                if m.flags & 0x8 != 0 { mn = 1; mx = 1; }
                let (mn, mx) = (mn.max(1), mx.max(1));
                let mut dur = if m.flags & 0x4 != 0 { 1 } else { e.5 };
                if m.flags & 0x1000 == 0 { dur = dur.max(1); }
                let mut x = 0.5 * (mn + mx) as f32 * 0.1 * m.base * dur as f32 + 0.05 * e.4.max(0) as f32 * m.base;
                x = (x * mult).max(0.0);
                if e.3 == 2 { x *= 1.5; }
                c += x;
            }
            c.round() as i32
        };
        let weakest = |s: &SpelA| -> Option<usize> {
            let mut min = f32::MAX;
            let mut out = None;
            for e in &s.effects {
                let Some(m) = mg.get(&e.0) else { continue };
                let (mut mn, mut mx) = (1, 1);
                if m.flags & 0x8 == 0 { mn = e.6; mx = e.7; }
                let mut dur = if m.flags & 0x4 == 0 { e.5 } else { 0 };
                if m.flags & 0x1000 == 0 { dur = dur.max(1); }
                let mut x = 0.5 * (mn.max(1) + mx.max(1)) as f32 * 0.1 * m.base * (1 + dur) as f32 + 0.05 * e.4.max(1) as f32 * m.base;
                x *= mult;
                if e.3 == 2 { x *= 1.5; }
                let s2 = 2.0 * skills[m.school] as f32;
                if s2 - x < min { min = s2 - x; out = Some(m.school); }
            }
            out
        };
        let mut sel: Vec<usize> = vec![];
        for (i, s) in sp.iter().enumerate() {
            if !s.spell || !s.autocalc { continue; }
            let c = cost_of(s);
            if base_magicka < times * c as f32 { continue; }
            if race_sp.contains(&s.id.to_lowercase()) { continue; }
            let ok = s.effects.iter().all(|e| {
                let fl = mg.get(&e.0).map(|m| m.flags).unwrap_or(0);
                (fl & 1 == 0 || (e.1 >= 0 && skills[e.1 as usize] >= att_min)) && (fl & 2 == 0 || (e.2 >= 0 && attrs[e.2 as usize] >= att_min))
            });
            if !ok { continue; }
            let Some(sch) = weakest(s) else { continue };
            let Some(cap) = caps.get(&sch).copied() else { continue };
            if cap.2 && c <= cap.3 { continue; }
            let chance = if s.always { 100.0 } else { 2.0 * skills[sch] as f32 - c as f32 + 0.2 * attrs[2] as f32 + 0.1 * attrs[7] as f32 };
            if chance < chance_min { continue; }
            sel.push(i);
            let cap = caps.get_mut(&sch).unwrap();
            if cap.2 {
                if let Some(wk) = cap.4 { if let Some(p) = sel.iter().position(|&x| x == wk) { sel.remove(p); } }
                cap.3 = i32::MAX;
                for &t in &sel { let tc = cost_of(&sp[t]); if tc < cap.3 { cap.3 = tc; cap.4 = Some(t); } }
            } else {
                cap.1 += 1;
                if cap.1 == cap.0 { cap.2 = true; }
                if c < cap.3 { cap.4 = Some(i); cap.3 = c; }
            }
        }
        sel.into_iter().map(|i| sp[i].id.clone()).collect()
    }

    /// раса со звериным телом (Beast Race): CS дает таким NPC анимацию base_animKnA.nif
    pub fn race_is_beast(&mut self, id: &str) -> bool {
        self.find_rec(b"RACE", id).and_then(|(f, r)| self.files[f].record_json(r).ok()).map(|v| super::widgets::has_flag(&s_at(&v, "/data/flags"), "BEAST_RACE")).unwrap_or(false)
    }
    /// запись по типу и ID (регистр не важен), среди победителей загруженных файлов
    fn find_rec(&mut self, tag: &[u8; 4], id: &str) -> Option<(usize, usize)> {
        if !self.ac.index.contains_key(tag) {
            let mut m = HashMap::new();
            if let Some(l) = self.by_type.get(tag) { for &(f, r) in l { let rec = &self.files[f].recs[r]; if !rec.deleted() { m.insert(rec.id.to_lowercase(), (f, r)); } } }
            self.ac.index.insert(*tag, m);
        }
        self.ac.index.get(tag).and_then(|m| m.get(&id.to_lowercase())).copied()
    }

    pub fn gmst_f(&mut self, id: &str, def: f32) -> f32 {
        if let Some(x) = self.ac.gmst.get(id) { return *x; }
        let val = self.find_rec(b"GMST", id).and_then(|(f, r)| self.files[f].record_json(r).ok()).and_then(|v| v.pointer("/value/data").and_then(|x| x.as_f64())).map(|x| x as f32).unwrap_or(def);
        self.ac.gmst.insert(id.to_string(), val);
        val
    }

    /// вес предмета (0 для списков уровней и неизвестных ID)
    pub fn weight_of(&mut self, id: &str) -> f32 {
        let k = id.to_lowercase();
        if let Some(w) = self.ac.weight.get(&k) { return *w; }
        let mut w = 0.0;
        for t in super::dialogs::ITEM_TAGS.iter().copied() {
            if t == b"LEVI" { continue; }
            if let Some((f, r)) = self.find_rec(t, id) { w = self.files[f].record_json(r).ok().and_then(|v| v.pointer("/data/weight").and_then(|x| x.as_f64())).unwrap_or(0.0) as f32; break; }
        }
        self.ac.weight.insert(k, w);
        w
    }

    /// суммарный вес содержимого (список вида [[count, id], ...]) по пути p
    pub fn inv_weight(&mut self, v: &Value, p: &str) -> f32 {
        let rows: Vec<(f32, String)> = v.pointer(p).and_then(|x| x.as_array()).map(|a| a.iter().map(|r| (r.pointer("/0").and_then(|x| x.as_f64()).unwrap_or(0.0).abs() as f32, s_at(r, "/1"))).collect()).unwrap_or_default();
        rows.into_iter().map(|(c, id)| c * self.weight_of(&id)).sum()
    }

    fn skill_table(&mut self) -> Rc<Vec<(usize, u8)>> {
        if let Some(t) = &self.ac.skills { return t.clone(); }
        // governing attribute и specialization из записей SKIL; если записи нет — значения оригинала
        let mut t: Vec<(usize, u8)> = vec![(3, 0), (0, 0), (5, 0), (5, 0), (0, 0), (0, 0), (0, 0), (5, 0), (4, 0), (1, 1), (2, 1), (2, 1), (6, 1), (1, 1), (2, 1), (2, 1), (1, 1), (4, 1), (1, 2), (3, 2), (0, 2), (3, 2), (4, 2), (3, 2), (6, 2), (6, 2), (4, 2)];
        if let Some(l) = self.by_type.get(b"SKIL").cloned() {
            for (f, r) in l {
                let Ok(v) = self.files[f].record_json(r) else { continue };
                if let Some(i) = skill_ix(&s_at(&v, "/skill_id")) {
                    let a = v.pointer("/data/governing_attribute").and_then(|x| x.as_i64()).unwrap_or(t[i].0 as i64).clamp(0, 7) as usize;
                    let sp = v.pointer("/data/specialization").and_then(|x| x.as_i64()).unwrap_or(t[i].1 as i64).clamp(0, 2) as u8;
                    t[i] = (a, sp);
                }
            }
        }
        let rc = Rc::new(t);
        self.ac.skills = Some(rc.clone());
        rc
    }

    pub fn race_info(&mut self, id: &str) -> Option<Rc<RaceI>> {
        let k = id.to_lowercase();
        if let Some(x) = self.ac.races.get(&k) { return x.clone(); }
        let out = (|| {
            let (f, r) = self.find_rec(b"RACE", id)?;
            let v = self.files[f].record_json(r).ok()?;
            let mut attrs = [[40i32; 2]; 8];
            for (i, k) in ["strength", "intelligence", "willpower", "agility", "speed", "endurance", "personality", "luck"].iter().enumerate() {
                for g in 0..2 { attrs[i][g] = v.pointer(&format!("/data/{k}/{g}")).and_then(|x| x.as_i64()).unwrap_or(40) as i32; }
            }
            let mut bonus = vec![];
            for j in 0..7 {
                if let Some(si) = skill_ix(&s_at(&v, &format!("/data/skill_bonuses/skill_{j}"))) {
                    bonus.push((si, v.pointer(&format!("/data/skill_bonuses/bonus_{j}")).and_then(|x| x.as_i64()).unwrap_or(0) as i32));
                }
            }
            let spells = v.pointer("/spells").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
            Some(Rc::new(RaceI { attrs, bonus, spells }))
        })();
        self.ac.races.insert(k, out.clone());
        out
    }

    pub fn class_info(&mut self, id: &str) -> Option<Rc<ClassI>> {
        let k = id.to_lowercase();
        if let Some(x) = self.ac.classes.get(&k) { return x.clone(); }
        let out = (|| {
            let (f, r) = self.find_rec(b"CLAS", id)?;
            let v = self.files[f].record_json(r).ok()?;
            let at = |n: &str| ATTRS.iter().position(|a| *a == s_at(&v, &format!("/data/{n}"))).unwrap_or(0);
            let spec = match s_at(&v, "/data/specialization").as_str() { "Combat" => 0, "Magic" => 1, _ => 2 };
            let list = |pre: &str| (1..=5).filter_map(|i| skill_ix(&s_at(&v, &format!("/data/{pre}{i}")))).collect::<Vec<_>>();
            Some(Rc::new(ClassI { attrs: [at("attribute1"), at("attribute2")], spec, major: list("major"), minor: list("minor") }))
        })();
        self.ac.classes.insert(k, out.clone());
        out
    }

    /// автопросчёт NPC как в CS: атрибуты расы + 10 за основные атрибуты класса + прирост за уровень; навыки; здоровье, магия, усталость
    pub fn actor_calc(&mut self, v: &Value) -> Option<Calc> {
        let race = self.race_info(&s_at(v, "/race"))?;
        let cl = self.class_info(&s_at(v, "/class"))?;
        let sk = self.skill_table();
        let level = v.pointer("/data/level").and_then(|x| x.as_i64()).unwrap_or(1).max(1) as f32;
        let fem = super::widgets::has_flag(&s_at(v, "/npc_flags"), "FEMALE");
        let mut base = [0i32; 8];
        for i in 0..8 { base[i] = race.attrs[i][fem as usize]; }
        for a in cl.attrs { base[a] += 10; }
        let mut attrs = [0i32; 8];
        for i in 0..8 {
            let mut m = 0.0f32;
            for (s, (a, _)) in sk.iter().enumerate() {
                if *a != i { continue; }
                m += if cl.major.contains(&s) { 1.0 } else if cl.minor.contains(&s) { 0.5 } else { 0.2 };
            }
            attrs[i] = (base[i] + ((level - 1.0) * m).round_ties_even() as i32).min(100);
        }
        let mut skills = [0i32; 27];
        for (s, (_, sp)) in sk.iter().enumerate() {
            let cls = cl.major.contains(&s) || cl.minor.contains(&s);
            let b = if cl.major.contains(&s) { 30.0 } else if cl.minor.contains(&s) { 15.0 } else { 5.0 };
            let rb = race.bonus.iter().find(|x| x.0 == s).map(|x| x.1).unwrap_or(0) as f32;
            let same = *sp == cl.spec;
            let val = b + rb + if same { 5.0 } else { 0.0 } + (level - 1.0) * ((if cls { 1.0 } else { 0.1 }) + if same { 0.5 } else { 0.0 });
            skills[s] = (val.round_ties_even() as i32).min(100);
        }
        let mult = 3 + match cl.spec { 0 => 2, 2 => 1, _ => 0 } + if cl.attrs.contains(&5) { 1 } else { 0 };
        let health = (attrs[0] + attrs[5]) / 2 + mult * (level as i32 - 1);
        Some(Calc { attrs, skills, health, magicka: attrs[1] * 2, fatigue: attrs[0] + attrs[2] + attrs[3] + attrs[5] })
    }

    pub fn spell_info(&mut self, id: &str) -> Option<Rc<SpellI>> {
        let k = id.to_lowercase();
        if let Some(x) = self.ac.spells.get(&k) { return x.clone(); }
        let out = (|| {
            let (f, r) = self.find_rec(b"SPEL", id)?;
            let v = self.files[f].record_json(r).ok()?;
            let effects = v.pointer("/effects").and_then(|x| x.as_array()).map(|a| a.iter().map(|e| {
                let n = |p: &str| e.pointer(p).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                EffI { effect: s_at(e, "/magic_effect"), min: n("/min_magnitude"), max: n("/max_magnitude"), dur: n("/duration"), area: n("/area"), target: s_at(e, "/range") == "OnTarget" }
            }).collect()).unwrap_or_default();
            Some(Rc::new(SpellI { ty: s_at(&v, "/data/spell_type"), cost: v.pointer("/data/cost").and_then(|x| x.as_i64()).unwrap_or(0) as i32, always: super::widgets::has_flag(&s_at(&v, "/data/flags"), "ALWAYS_SUCCEEDS"), effects }))
        })();
        self.ac.spells.insert(k, out.clone());
        out
    }

    fn school_map(&mut self) -> Rc<HashMap<String, (usize, f32)>> {
        if let Some(m) = &self.ac.school { return m.clone(); }
        let mut m = HashMap::new();
        for (f, r) in self.by_type.get(b"MGEF").cloned().unwrap_or_default() {
            let Ok(v) = self.files[f].record_json(r) else { continue };
            let sc = skill_ix(&s_at(&v, "/data/school")).unwrap_or(11);
            m.insert(s_at(&v, "/effect_id"), (sc, v.pointer("/data/base_cost").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32));
        }
        let rc = Rc::new(m);
        self.ac.school = Some(rc.clone());
        rc
    }

    /// шанс успешного заклинания в процентах для данных характеристик; способности, силы и «всегда успешные» заклинания — 100
    pub fn cast_chance(&mut self, sp: &SpellI, skills: &[i32; 27], will: i32, luck: i32) -> i32 {
        if sp.always || sp.ty != "Spell" { return 100; }
        let sm = self.school_map();
        let mult = self.gmst_f("fEffectCostMult", 0.5);
        let (fb, fm) = (self.gmst_f("fFatigueBase", 1.25), self.gmst_f("fFatigueMult", 0.5));
        let mut y = f32::MAX;
        let mut lowest = 0.0f32;
        for e in &sp.effects {
            let (sc, base) = sm.get(&e.effect).copied().unwrap_or((11, 0.0));
            let mut x = e.dur.max(1.0) * 0.1 * base * 0.5 * (e.min + e.max) + e.area * 0.05 * base;
            if e.target { x *= 1.5; }
            x *= mult;
            let s = 2.0 * skills[sc] as f32;
            if s - x < y { y = s - x; lowest = s; }
        }
        let _ = y;
        let chance = (lowest - sp.cost as f32 + 0.2 * will as f32 + 0.1 * luck as f32) * (fb - fm * 0.0);
        chance.clamp(0.0, 100.0).round() as i32
    }
}
