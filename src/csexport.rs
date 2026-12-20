//! File → Export Data: текстовые таблицы в формате TES CS (weapons.txt, npcs.txt, dialogue.txt и т.д.)
//! Формат снят с выгрузок настоящего TES CS: поля через табуляцию, после каждого поля табуляция,
//! строки CRLF, кодировка плагина, без шапки, первое поле тип записи.
use crate::core::PluginFile;
use serde_json::Value;
use std::collections::HashMap;

pub struct ExpFile { pub name: &'static str, pub bytes: Vec<u8>, pub rows: usize }

/// файлы TES CS по порядку меню: имя файла, типы записей внутри
pub const FILES: &[(&str, &str, &[&str])] = &[
    ("activators.txt", "Activator", &["ACTI"]),
    ("alchemy.txt", "Alchemy", &["ALCH"]),
    ("apparatus.txt", "Apparatus", &["APPA"]),
    ("armor.txt", "Armor", &["ARMO"]),
    ("books.txt", "Book", &["BOOK"]),
    ("clothing.txt", "Clothing", &["CLOT"]),
    ("containers.txt", "Container", &["CONT"]),
    ("creature.txt", "Creature", &["CREA"]),
    ("doors.txt", "Door", &["DOOR"]),
    ("enchanting.txt", "Enchanting", &["ENCH"]),
    ("ingredient.txt", "Ingredient", &["INGR"]),
    ("lights.txt", "Lights", &["LIGH"]),
    ("lockpicks.txt", "Lockpick", &["LOCK"]),
    ("miscellaneous.txt", "Miscellaneous Item", &["MISC"]),
    ("npcs.txt", "NPC", &["NPC_"]),
    ("probes.txt", "Probe", &["PROB"]),
    ("repair items.txt", "Repair Item", &["REPA"]),
    ("spellmaking.txt", "Spellmaking", &["SPEL"]),
    ("weapons.txt", "Weapon", &["WEAP"]),
    ("skills.txt", "Skill", &["SKIL"]),
    ("magiceffects.txt", "Magic Effect", &["MGEF"]),
    ("gamesettings.txt", "Game Settings", &["GMST"]),
    ("factions.txt", "Faction", &["FACT"]),
    ("dialogue.txt", "Dialogue", &["INFO"]),
    ("cell-exteriors.txt", "Exterior Cell", &["CELLX"]),
    ("cell-interiors.txt", "Interior Cell", &["CELLI"]),
    ("birthsign-region.txt", "BirthSign & Region Text", &["BSGN", "REGN"]),
    ("race-class.txt", "Race & Class Text", &["RACE", "CLAS"]),
];

const SKILLS: [&str; 27] = [
    "Block", "Armorer", "MediumArmor", "HeavyArmor", "BluntWeapon", "LongBlade", "Axe", "Spear", "Athletics", "Enchant", "Destruction", "Alteration", "Illusion",
    "Conjuration", "Mysticism", "Restoration", "Alchemy", "Unarmored", "Security", "Sneak", "Acrobatics", "LightArmor", "ShortBlade", "Marksman", "Mercantile",
    "Speechcraft", "HandToHand",
];
const ATTRS: [&str; 8] = ["strength", "intelligence", "willpower", "agility", "speed", "endurance", "personality", "luck"];
const ATTRS_N: [&str; 8] = ["Strength", "Intelligence", "Willpower", "Agility", "Speed", "Endurance", "Personality", "Luck"];
const SCHOOLS: [&str; 6] = ["Alteration", "Conjuration", "Destruction", "Illusion", "Mysticism", "Restoration"];
const EFFECTS: [&str; 143] = [
    "WaterBreathing", "SwiftSwim", "WaterWalking", "Shield", "FireShield", "LightningShield", "FrostShield", "Burden", "Feather", "Jump", "Levitate", "SlowFall", "Lock", "Open",
    "FireDamage", "ShockDamage", "FrostDamage", "DrainAttribute", "DrainHealth", "DrainMagicka", "DrainFatigue", "DrainSkill", "DamageAttribute", "DamageHealth",
    "DamageMagicka", "DamageFatigue", "DamageSkill", "Poison", "WeaknessToFire", "WeaknessToFrost", "WeaknessToShock", "WeaknessToMagicka", "WeaknessToCommonDisease",
    "WeaknessToBlightDisease", "WeaknessToCorprus", "WeaknessToPoison", "WeaknessToNormalWeapons", "DisintegrateWeapon", "DisintegrateArmor", "Invisibility", "Chameleon",
    "Light", "Sanctuary", "NightEye", "Charm", "Paralyze", "Silence", "Blind", "Sound", "CalmHumanoid", "CalmCreature", "FrenzyHumanoid", "FrenzyCreature", "DemoralizeHumanoid",
    "DemoralizeCreature", "RallyHumanoid", "RallyCreature", "Dispel", "SoulTrap", "Telekinesis", "Mark", "Recall", "DivineIntervention", "AlmsiviIntervention", "DetectAnimal",
    "DetectEnchantment", "DetectKey", "SpellAbsorption", "Reflect", "CureCommonDisease", "CureBlightDisease", "CureCorprus", "CurePoison", "CureParalyzation", "RestoreAttribute",
    "RestoreHealth", "RestoreMagicka", "RestoreFatigue", "RestoreSkill", "FortifyAttribute", "FortifyHealth", "FortifyMagicka", "FortifyFatigue", "FortifySkill",
    "FortifyMagickaMultiplier", "AbsorbAttribute", "AbsorbHealth", "AbsorbMagicka", "AbsorbFatigue", "AbsorbSkill", "ResistFire", "ResistFrost", "ResistShock", "ResistMagicka",
    "ResistCommonDisease", "ResistBlightDisease", "ResistCorprus", "ResistPoison", "ResistNormalWeapons", "ResistParalysis", "RemoveCurse", "TurnUndead", "SummonScamp",
    "SummonClannfear", "SummonDaedroth", "SummonDremora", "SummonGhost", "SummonSkeleton", "SummonLeastBonewalker", "SummonGreaterBonewalker", "SummonBonelord", "SummonTwilight",
    "SummonHunger", "SummonGoldenSaint", "SummonFlameAtronach", "SummonFrostAtronach", "SummonStormAtronach", "FortifyAttackBonus", "CommandCreature", "CommandHumanoid",
    "BoundDagger", "BoundLongsword", "BoundMace", "BoundBattleAxe", "BoundSpear", "BoundLongbow", "ExtraSpell", "BoundCuirass", "BoundHelm", "BoundBoots", "BoundShield",
    "BoundGloves", "Corprus", "Vampirism", "SummonCenturionSphere", "SunDamage", "StuntedMagicka", "SummonFabricant", "SummonWolf", "SummonBear", "SummonBoneWolf", "Summon04",
    "Summon05",
];

fn effect_key(e: &str) -> &str {
    match e {
        "DrainMagicka" => "DrainSpellpoints", "RestoreMagicka" => "RestoreSpellPoints", "AbsorbMagicka" => "AbsorbSpellPoints", "FortifyMagicka" => "FortifySpellPoints",
        "WeaknessToCorprus" => "WeaknessToCorprusDisease", "CureCorprus" => "CureCorprusDisease", "ResistCorprus" => "ResistCorprusDisease", "Corprus" => "Corpus",
        "SummonGhost" => "SummonAncestralGhost", "SummonSkeleton" => "SummonSkeletalMinion", "SummonTwilight" => "SummonWingedTwilight",
        "CommandCreature" => "CommandCreatures", "CommandHumanoid" => "CommandHumanoids",
        "SummonWolf" => "SummonCreature01", "SummonBear" => "SummonCreature02", "SummonBoneWolf" => "SummonCreature03", "Summon04" => "SummonCreature04", "Summon05" => "SummonCreature05",
        o => o,
    }
}

// ---- помощники значений ----
fn sv<'a>(v: &'a Value, p: &str) -> &'a str {
    let mut c = v;
    for k in p.split('.') { c = &c[k]; }
    c.as_str().unwrap_or("")
}
fn fv(v: &Value, p: &str) -> f64 {
    let mut c = v;
    for k in p.split('.') { c = &c[k]; }
    c.as_f64().unwrap_or(0.0)
}
fn iv(v: &Value, p: &str) -> i64 {
    let mut c = v;
    for k in p.split('.') { c = &c[k]; }
    c.as_i64().or_else(|| c.as_f64().map(|x| x as i64)).unwrap_or(0)
}
fn has(flags: &str, t: &str) -> bool { flags.split('|').any(|x| x.trim() == t) }

/// как %.2f в TES CS: числа от 1e17 печатаются 17 значащими цифрами, дальше нули
fn f2(x: f64) -> String { ff(x, 2) }
fn ff(x: f64, d: usize) -> String {
    if x.abs() >= 1e17 && x.is_finite() {
        let s = format!("{:.16e}", x.abs());
        let (m, e) = s.split_once('e').unwrap();
        let e: i32 = e.parse().unwrap_or(0);
        let digits: String = m.chars().filter(|c| c.is_ascii_digit()).collect();
        let mut out = digits;
        while (out.len() as i32) < e + 1 { out.push('0'); }
        let sign = if x < 0.0 { "-" } else { "" };
        return format!("{sign}{out}.{}", "0".repeat(d));
    }
    format!("{:.*}", d, x)
}

/// поле: пустая строка без кавычек, иначе в кавычках с удвоением кавычек; после поля табуляция
fn q(s: &str) -> String { if s.is_empty() { "\t".into() } else { qa(s) } }
/// поле всегда в кавычках
fn qa(s: &str) -> String { format!("\"{}\"\t", text(s).replace('"', "\"\"")) }
fn n(x: i64) -> String { qa(&x.to_string()) }
fn fq(x: f64) -> String { qa(&f2(x)) }
fn nm(s: &str) -> String { q(s.trim_end_matches(' ')) }
fn text(s: &str) -> String { s.replace("\r\n", "[CRLF]").replace('\t', "[TAB]") }

fn armor_type(t: &str) -> (i64, &str) {
    match t { "Helmet" => (0, "Helmet"), "Cuirass" => (1, "Cuirass"), "LeftPauldron" => (2, "Left Pauldron"), "RightPauldron" => (3, "Right Pauldron"), "Greaves" => (4, "Greaves"),
        "Boots" => (5, "Boots"), "LeftGauntlet" => (6, "Left Gauntlet"), "RightGauntlet" => (7, "Right Gauntlet"), "Shield" => (8, "Shield"), "LeftBracer" => (9, "Left Bracer"),
        "RightBracer" => (10, "Right Bracer"), _ => (0, "Helmet") }
}
fn clot_type(t: &str) -> (i64, &str) {
    match t { "Pants" => (0, "Pants"), "Shoes" => (1, "Shoes"), "Shirt" => (2, "Shirt"), "Belt" => (3, "Belt"), "Robe" => (4, "Robe"), "RightGlove" => (5, "Right Glove"),
        "LeftGlove" => (6, "Left Glove"), "Skirt" => (7, "Skirt"), "Ring" => (8, "Ring"), "Amulet" => (9, "Amulet"), _ => (0, "Pants") }
}
fn appa_type(t: &str) -> (i64, &str) {
    match t { "MortarAndPestle" => (0, "Mortar/Pestle"), "Alembic" => (1, "Alembic"), "Calcinator" => (2, "Calcinator"), "Retort" => (3, "Retort"), _ => (0, "Mortar/Pestle") }
}
fn weap_type(t: &str) -> (i64, &str) {
    match t { "ShortBladeOneHand" => (0, "ShortBladeOneHand"), "LongBladeOneHand" => (1, "LongBladeOneHand"), "LongBladeTwoClose" => (2, "LongBladeTwoClose"),
        "BluntOneHand" => (3, "BluntOneHand"), "BluntTwoClose" => (4, "BluntTwoClose"), "BluntTwoWide" => (5, "BluntTwoWide"), "SpearTwoWide" => (6, "SpearTwoWide"),
        "AxeOneHand" => (7, "AxeOneHand"), "AxeTwoHand" => (8, "AxeTwoClose"), "MarksmanBow" => (9, "MarksmanBow"), "MarksmanCrossbow" => (10, "MarksmanCrossbow"),
        "MarksmanThrown" => (11, "MarksmanThrown"), "Arrow" => (12, "Arrow"), "Bolt" => (13, "Bolt"), _ => (0, "ShortBladeOneHand") }
}
fn crea_type(t: &str) -> (i64, &str) {
    match t { "Normal" => (0, "Creature"), "Daedra" => (1, "Daedra"), "Undead" => (2, "Undead"), "Humanoid" => (3, "Humanoid"), _ => (0, "Creature") }
}
fn skill_idx(s: &str) -> i64 { SKILLS.iter().position(|x| *x == s).map(|p| p as i64).unwrap_or(-1) }

/// контекст выгрузки: названия из GMST, расы и классы (для автозаполнения NPC)
struct Cx { gmst: HashMap<String, String>, races: HashMap<String, Value>, classes: HashMap<String, Value>, skill_attr: HashMap<String, i64> }

impl Cx {
    fn name_effect(&self, e: &str) -> String { self.gmst.get(&format!("seffect{}", effect_key(e)).to_lowercase()).cloned().unwrap_or_else(|| e.to_string()) }
    fn name_skill(&self, e: &str) -> String { self.gmst.get(&format!("sskill{e}").to_lowercase()).cloned().unwrap_or_else(|| e.to_string()) }
}

fn func_label(f: &str) -> String {
    // "PcHealthPercent" -> "PC Health Percent", "TalkedToPc" -> "Talked To PC"
    let mut words: Vec<String> = vec![];
    let cs: Vec<char> = f.chars().collect();
    let mut cur = String::new();
    for (i, &c) in cs.iter().enumerate() {
        if i > 0 && c.is_uppercase() && cs[i - 1].is_lowercase() { words.push(std::mem::take(&mut cur)); }
        cur.push(c);
    }
    if !cur.is_empty() { words.push(cur); }
    words.iter().map(|w| if w == "Pc" { "PC".to_string() } else { w.clone() }).collect::<Vec<_>>().join(" ")
}

fn aidt_present(raw: &[u8]) -> bool {
    let mut q = 16;
    while q + 8 <= raw.len() {
        let l = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
        if &raw[q..q + 4] == b"AIDT" { return true; }
        q += 8 + l;
    }
    false
}
fn gmst_value_present(raw: &[u8]) -> bool {
    let mut q = 16;
    while q + 8 <= raw.len() {
        let l = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
        if matches!(&raw[q..q + 4], b"STRV" | b"INTV" | b"FLTV") { return true; }
        q += 8 + l;
    }
    false
}

/// строка NPC: у NPC с автозаполнением характеристики считаются, как в TES CS
fn npc_row(cx: &Cx, j: &Value, raw: &[u8]) -> String {
    let d = &j["data"];
    let flags = sv(j, "npc_flags");
    let auto = has(flags, "AUTO_CALCULATE");
    let fem = has(flags, "FEMALE");
    let level = iv(d, "level");
    let (mut health, mut magicka, mut fatigue) = (0i64, 0i64, 0i64);
    let mut at = [0i64; 8];
    if let Some(st) = d.get("stats").filter(|s| s.is_object()) {
        health = iv(st, "health"); magicka = iv(st, "magicka"); fatigue = iv(st, "fatigue");
        for (i, a) in st["attributes"].as_array().into_iter().flatten().take(8).enumerate() { at[i] = a.as_i64().unwrap_or(0); }
    } else if auto {
        let race = cx.races.get(&sv(j, "race").to_lowercase());
        let class = cx.classes.get(&sv(j, "class").to_lowercase());
        if let (Some(r), Some(c)) = (race, class) {
            let cd = &c["data"];
            let a1 = sv(cd, "attribute1"); let a2 = sv(cd, "attribute2");
            let skills_of = |key: &str| -> Vec<String> { (1..=5).map(|i| sv(cd, &format!("{key}{i}")).to_string()).collect() };
            let maj = skills_of("major"); let min = skills_of("minor");
            for a in 0..8 {
                let base = r["data"][ATTRS[a]][if fem { 1 } else { 0 }].as_i64().unwrap_or(0);
                let fav = if ATTRS_N[a] == a1 || ATTRS_N[a] == a2 { 10 } else { 0 };
                let (mut nmj, mut nmn, mut nall) = (0i64, 0i64, 0i64);
                for (sk, &g) in &cx.skill_attr { if g == a as i64 { nall += 1; if maj.contains(sk) { nmj += 1; } else if min.contains(sk) { nmn += 1; } } }
                let nx = nall - nmj - nmn;
                let grow = if a < 7 { round_even((level - 1) as f64 * (nmj as f64 + 0.5 * nmn as f64 + 0.2 * nx as f64)) } else { 0 };
                at[a] = (base + fav + grow).min(100);
            }
            let per = match sv(cd, "specialization") { "Combat" => 5, "Magic" => 3, _ => 4 } + if a1 == "Endurance" || a2 == "Endurance" { 1 } else { 0 };
            health = (at[0] + at[5]).div_euclid(2) + (level - 1) * per;
            magicka = at[1] * 2;
            fatigue = at[0] + at[2] + at[3] + at[5];
        }
    }
    let a = &j["ai_data"];
    let (fight, flee, alarm, hello) = if aidt_present(raw) { (iv(a, "fight"), iv(a, "flee"), iv(a, "alarm"), iv(a, "hello")) } else { (30, 30, 0, 30) };
    let mut s = q(sv(j, "id")) + &nm(sv(j, "name")) + &n(level) + &n(health) + &n(magicka) + &n(fatigue) + &n(iv(d, "gold")) + &n(iv(d, "disposition")) + &n(iv(d, "reputation"))
        + &n(fight) + &n(flee) + &n(alarm) + &n(hello) + &q(sv(j, "faction")) + &n(iv(d, "rank")) + &q(sv(j, "class")) + &q(sv(j, "race")) + &n(auto as i64);
    for v in at { s += &n(v); }
    s
}

/// округление до чётного при .5, как у банковского округления (так считает TES CS)
fn round_even(x: f64) -> i64 {
    let f = x.floor();
    let d = x - f;
    if (d - 0.5).abs() < 1e-9 { if (f as i64) % 2 == 0 { f as i64 } else { f as i64 + 1 } } else { x.round() as i64 }
}

fn info_row(j: &Value, topic: &str) -> String {
    let d = &j["data"];
    let num = |v: i64| if v == 0 { "\t".to_string() } else { format!("{v}\t") };
    let faction = sv(j, "speaker_faction");
    let mut s = qa(sv(j, "prev_id")) + &qa(sv(j, "id")) + &qa(sv(j, "next_id")) + &qa(sv(d, "dialogue_type")) + &qa(topic) + &qa(&text(sv(j, "text"))) + &q(&text(sv(j, "script_text")))
        + &num(iv(d, "disposition")) + &num(iv(d, "speaker_rank")) + &(if sv(d, "speaker_sex") == "Any" { "\t".to_string() } else { format!("{}\t", sv(d, "speaker_sex")) })
        + &num(iv(d, "player_rank")) + &q(sv(j, "speaker_id")) + &q(sv(j, "speaker_race")) + &q(sv(j, "speaker_class"))
        + &(if faction == "FFFF" { "-NO FACTION-\t".to_string() } else { q(faction) }) + &q(sv(j, "speaker_cell")) + &q(sv(j, "player_faction")) + &q(sv(j, "sound_path"));
    let mut slots: Vec<[String; 4]> = vec![Default::default(); 6];
    for f in j["filters"].as_array().into_iter().flatten() {
        let k = f["index"].as_u64().unwrap_or(99) as usize;
        if k >= 6 { continue; }
        let ft = sv(f, "filter_type");
        let label = match ft { "NotId" => "Not ID", "NotFaction" => "Not Faction", "NotClass" => "Not Class", "NotRace" => "Not Race", "NotCell" => "Not Cell", "NotLocal" => "Not Local", o => o };
        let id = if ft == "Function" { func_label(sv(f, "function")) } else { sv(f, "id").to_string() };
        let cmp = match sv(f, "comparison") { "Equal" => "=", "NotEqual" => "!=", "Greater" => ">", "GreaterEqual" => ">=", "Less" => "<", "LessEqual" => "<=", _ => "=" };
        let v = f["value"]["data"].as_f64().unwrap_or(0.0);
        slots[k] = [label.to_string(), id, cmp.to_string(), f2(v)];
    }
    for sl in &slots { for x in sl { s += x; s += "\t"; } }
    let qs = &j["quest_state"];
    let qt = if qs.is_object() {
        let t = sv(qs, "type");
        format!("Q{}{}{}", (t == "Name") as u8, (t == "Finished") as u8, (t == "Restart") as u8)
    } else if sv(d, "dialogue_type") == "Journal" { "Q000".to_string() } else { String::new() };
    s += &qt;
    s += "\t";
    s
}

fn cell_flag(j: &Value, t: &str) -> bool { has(sv(&j["data"], "flags"), t) }

fn row_for(cx: &Cx, tag: &str, j: &Value, raw: &[u8], gmst_idx: usize) -> Option<String> {
    let d = &j["data"];
    let id = sv(j, "id");
    let name = nm(sv(j, "name"));
    let lead = format!("\"{tag}\"\t");
    Some(match tag {
        "ACTI" => lead + &q(id) + &name,
        "ALCH" => lead + &q(id) + &name + &fq(fv(d, "weight")) + &n(iv(d, "value")) + &n(has(sv(d, "flags"), "AUTO_CALCULATE") as i64),
        "APPA" => { let (i, t) = appa_type(sv(d, "apparatus_type")); lead + &q(id) + &name + &n(i) + &q(t) + &fq(fv(d, "weight")) + &n(iv(d, "value")) + &fq(fv(d, "quality")) }
        "ARMO" => { let (i, t) = armor_type(sv(d, "armor_type")); lead + &q(id) + &name + &n(i) + &q(t) + &fq(fv(d, "weight")) + &n(iv(d, "value")) + &n(iv(d, "enchantment")) + &n(iv(d, "health")) + &n(iv(d, "armor_rating")) }
        "BOOK" => lead + &q(id) + &name + &qa(&text(sv(j, "text"))) + &fq(fv(d, "weight")) + &n(iv(d, "value")) + &n(skill_idx(sv(d, "skill"))) + &n((sv(d, "book_type") == "Scroll") as i64) + &n(iv(d, "enchantment")),
        "CLOT" => { let (i, t) = clot_type(sv(d, "clothing_type")); lead + &q(id) + &name + &n(i) + &q(t) + &fq(fv(d, "weight")) + &n(iv(d, "value")) + &n(iv(d, "enchantment")) }
        "CONT" => { let f = sv(j, "container_flags"); lead + &q(id) + &name + &fq(fv(j, "encumbrance")) + &n(has(f, "ORGANIC") as i64) + &n(has(f, "RESPAWNS") as i64) }
        "CREA" => {
            let a = &j["ai_data"];
            let (i, t) = crea_type(sv(d, "creature_type"));
            let mut s = lead + &q(id) + &name + &n(i) + &q(t) + &n(iv(d, "level")) + &n(iv(d, "health")) + &n(iv(d, "magicka")) + &n(iv(d, "fatigue")) + &n(iv(d, "soul")) + &n(iv(d, "gold"))
                + &n(iv(d, "combat")) + &n(iv(d, "magic")) + &n(iv(d, "stealth")) + &n(iv(a, "fight")) + &n(iv(a, "flee")) + &n(iv(a, "alarm")) + &n(iv(a, "hello"));
            for k in ["attack1", "attack2", "attack3"] { s += &n(d[k][0].as_i64().unwrap_or(0)); s += &n(d[k][1].as_i64().unwrap_or(0)); }
            for k in ATTRS { s += &n(iv(d, k)); }
            s
        }
        "DOOR" => lead + &q(id) + &name,
        "ENCH" => {
            let t = match sv(d, "enchant_type") { "CastOnce" => 0, "CastOnStrike" => 1, "CastWhenUsed" => 2, _ => 3 };
            lead + &q(id) + &n(t) + &n(iv(d, "cost")) + &n(iv(d, "max_charge")) + &n(has(sv(d, "flags"), "AUTO_CALCULATE") as i64)
        }
        "INGR" => lead + &q(id) + &name + &fq(fv(d, "weight")) + &n(iv(d, "value")),
        "LIGH" => lead + &q(id) + &name + &fq(fv(d, "weight")) + &n(iv(d, "value")) + &n(iv(d, "time")) + &n(iv(d, "radius")) + &n(d["color"][0].as_i64().unwrap_or(0)) + &n(d["color"][1].as_i64().unwrap_or(0)) + &n(d["color"][2].as_i64().unwrap_or(0)),
        "LOCK" | "PROB" | "REPA" => lead + &q(id) + &name + &fq(fv(d, "weight")) + &n(iv(d, "value")) + &fq(fv(d, "quality")) + &n(iv(d, "uses")),
        "MISC" => lead + &q(id) + &name + &fq(fv(d, "weight")) + &n(iv(d, "value")),
        "NPC_" => lead + &npc_row(cx, j, raw),
        "SPEL" => {
            let t = match sv(d, "spell_type") { "Spell" => 0, "Ability" => 1, "Blight" => 2, "Disease" => 3, "Curse" => 4, _ => 5 };
            lead + &q(id) + &name + &n(t) + &n(iv(d, "cost")) + &n(has(sv(d, "flags"), "AUTO_CALCULATE") as i64)
        }
        "WEAP" => {
            let (i, t) = weap_type(sv(d, "weapon_type"));
            lead + &q(id) + &name + &n(i) + &q(t) + &fq(fv(d, "weight")) + &n(iv(d, "value")) + &n(iv(d, "enchantment")) + &n(iv(d, "health")) + &fq(fv(d, "speed")) + &fq(fv(d, "reach"))
                + &n(iv(d, "chop_min")) + &n(iv(d, "chop_max")) + &n(iv(d, "slash_min")) + &n(iv(d, "slash_max")) + &n(iv(d, "thrust_min")) + &n(iv(d, "thrust_max"))
                + &n(has(sv(d, "flags"), "IGNORES_NORMAL_WEAPON_RESISTANCE") as i64)
        }
        "SKIL" => {
            let sid = sv(j, "skill_id");
            let mut s = lead + &qa(&skill_idx(sid).to_string());
            s += &nm(&cx.name_skill(sid)); s += &q(sv(j, "description")); s += &n(iv(d, "governing_attribute")); s += &n(iv(d, "specialization"));
            for x in d["actions"].as_array().into_iter().flatten() { s += &fq(x.as_f64().unwrap_or(0.0)); }
            s
        }
        "MGEF" => {
            let e = sv(j, "effect_id");
            let idx = EFFECTS.iter().position(|x| *x == e).unwrap_or(0) as i64;
            let school = SCHOOLS.iter().position(|x| *x == sv(d, "school")).unwrap_or(0) as i64;
            lead + &n(idx) + &nm(&cx.name_effect(e)) + &q(sv(j, "description")) + &n(school) + &fq(fv(d, "base_cost")) + &fq(fv(d, "speed")) + &fq(fv(d, "size")) + &fq(fv(d, "size_cap"))
        }
        "GMST" => {
            let v = &j["value"];
            let mut s = qa(&gmst_idx.to_string()) + &qa(id);
            if !gmst_value_present(raw) { s += "\t\t\t"; }
            else { match sv(v, "type") {
                "String" => { s += &q(sv(v, "data")); s += "\t\t"; }
                "Integer" => { s += &format!("\t{}\t\t", v["data"].as_i64().unwrap_or(0)); }
                _ => { s += &format!("\t\t{}\t", ff(v["data"].as_f64().unwrap_or(0.0), 4)); }
            } }
            s
        }
        "FACT" => {
            let mut s = lead + &q(id) + &name;
            let ranks = j["rank_names"].as_array();
            for i in 0..10 { s += &qa(ranks.and_then(|r| r.get(i)).and_then(|x| x.as_str()).unwrap_or("")); }
            s
        }
        "RACE" | "CLAS" | "BSGN" => lead + &q(id) + &name + &q(sv(j, "description")),
        "REGN" => lead + &q(id) + &name,
        "CELLX" => {
            let g = &d["grid"];
            let has_mc = cell_flag(j, "0x40");
            let mc = |i: usize| if has_mc { j["map_color"][i].as_i64().unwrap_or(0) } else { 0 };
            "\"CELL\"\t".to_string() + &qa(&g[0].as_i64().unwrap_or(0).to_string()) + &qa(&g[1].as_i64().unwrap_or(0).to_string()) + &nm(sv(j, "name"))
                + &n(cell_flag(j, "RESTING_IS_ILLEGAL") as i64) + &n(has_mc as i64) + &n(mc(0)) + &n(mc(1)) + &n(mc(2))
        }
        "CELLI" => {
            let nmv = sv(j, "name").trim_end_matches(' ');
            "\"CELL\"\t".to_string() + &qa(nmv) + &qa(nmv) + &n(cell_flag(j, "RESTING_IS_ILLEGAL") as i64) + &n(cell_flag(j, "HAS_WATER") as i64)
        }
        _ => return None,
    })
}

fn is_interior(j: &Value) -> bool { cell_flag(j, "IS_INTERIOR") }

/// выгрузка одного файла TES CS. only_new: только записи активного плагина (new_*.txt), иначе итог по всем загруженным
pub struct GenRow { pub tg: &'static str, pub fi: usize, pub ri: usize, pub row: String }

fn gen_rows(files: &[&PluginFile], active: Option<usize>, only_new: bool, k: usize, cx: &Cx) -> Vec<GenRow> {
    let (_, _, types) = FILES[k];
    let mut out: Vec<GenRow> = vec![];
    for &tg in types {
        if tg == "INFO" { export_dialogue(files, active, only_new, &mut out); continue; }
        let real: &str = match tg { "CELLX" | "CELLI" => "CELL", o => o };
        let mut tag = [0u8; 4];
        tag.copy_from_slice(real.as_bytes());
        let list = collect(files, active, only_new, &tag, tg == "CELLX", tg == "CELLI");
        for (idx, (fi, ri)) in list.into_iter().enumerate() {
            let f = files[fi];
            let Ok(j) = f.record_json(ri) else { continue };
            if let Some(row) = row_for(cx, tg, &j, f.raw(ri), idx + 1) { out.push(GenRow { tg, fi, ri, row }); }
        }
    }
    out
}

pub fn export_file(files: &[&PluginFile], active: Option<usize>, only_new: bool, k: usize) -> ExpFile {
    let cx = context(files);
    let enc = active.and_then(|a| files.get(a)).or_else(|| files.first()).map(|f| f.enc).unwrap_or(encoding_rs::WINDOWS_1252);
    let mut out = String::new();
    let rows = gen_rows(files, active, only_new, k, &cx);
    for r in &rows { out += &r.row; out += "\r\n"; }
    ExpFile { name: FILES[k].0, bytes: enc.encode(&out).0.into_owned(), rows: rows.len() }
}

fn rec_key(f: &PluginFile, ri: usize) -> String {
    let r = &f.recs[ri];
    if &r.tag == b"CELL" && !r.extra.is_empty() { format!("g{}", r.extra) } else { r.id.to_lowercase() }
}

/// записи типа в порядке TES CS: порядок файла, поздний плагин заменяет запись по месту
fn collect(files: &[&PluginFile], active: Option<usize>, only_new: bool, tag: &[u8; 4], ext_cells: bool, int_cells: bool) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = vec![];
    let mut pos: HashMap<String, usize> = HashMap::new();
    let range: Vec<usize> = if only_new { active.into_iter().collect() } else { (0..files.len()).collect() };
    for fi in range {
        let f = files[fi];
        for ri in 1..f.recs.len() {
            let r = &f.recs[ri];
            if &r.tag != tag || r.hidden { continue; }
            if tag == b"CELL" {
                let interior = r.extra.is_empty();
                if (ext_cells && interior) || (int_cells && !interior) { continue; }
            }
            let key = rec_key(f, ri);
            if r.deleted() { if let Some(&p) = pos.get(&key) { out[p] = (usize::MAX, 0); } continue; }
            match pos.get(&key) { Some(&p) => out[p] = (fi, ri), None => { pos.insert(key, out.len()); out.push((fi, ri)); } }
        }
    }
    out.retain(|x| x.0 != usize::MAX);
    out
}

fn export_dialogue(files: &[&PluginFile], active: Option<usize>, only_new: bool, out: &mut Vec<GenRow>) {
    // темы в порядке первого появления, реплики темы по порядку, поздний плагин заменяет реплику по ID
    let mut topics: Vec<(String, String)> = vec![];
    let mut tpos: HashMap<String, usize> = HashMap::new();
    let mut infos: Vec<Vec<(String, (usize, usize))>> = vec![];
    let range: Vec<usize> = if only_new { active.into_iter().collect() } else { (0..files.len()).collect() };
    for fi in range {
        let f = files[fi];
        let mut cur: Option<usize> = None;
        for ri in 1..f.recs.len() {
            let r = &f.recs[ri];
            if r.hidden { continue; }
            match &r.tag {
                b"DIAL" => {
                    let key = r.id.to_lowercase();
                    let k = *tpos.entry(key).or_insert_with(|| { topics.push((r.id.clone(), String::new())); infos.push(vec![]); topics.len() - 1 });
                    cur = Some(k);
                }
                b"INFO" => {
                    let Some(k) = cur else { continue };
                    if r.deleted() { infos[k].retain(|x| x.0 != r.id); continue; }
                    match infos[k].iter().position(|x| x.0 == r.id) { Some(p) => infos[k][p].1 = (fi, ri), None => infos[k].push((r.id.clone(), (fi, ri))) }
                }
                _ => {}
            }
        }
    }
    for (k, (topic, _)) in topics.iter().enumerate() {
        for (_, (fi, ri)) in &infos[k] {
            let Ok(j) = files[*fi].record_json(*ri) else { continue };
            out.push(GenRow { tg: "INFO", fi: *fi, ri: *ri, row: info_row(&j, topic) });
        }
    }
}

fn context(files: &[&PluginFile]) -> Cx {
    let mut cx = Cx { gmst: HashMap::new(), races: HashMap::new(), classes: HashMap::new(), skill_attr: HashMap::new() };
    for f in files {
        for ri in 1..f.recs.len() {
            let r = &f.recs[ri];
            if r.deleted() { continue; }
            match &r.tag {
                b"GMST" => { if let Ok(j) = f.record_json(ri) { if sv(&j["value"], "type") == "String" { cx.gmst.insert(sv(&j, "id").to_lowercase(), sv(&j["value"], "data").to_string()); } } }
                b"RACE" => { if let Ok(j) = f.record_json(ri) { cx.races.insert(sv(&j, "id").to_lowercase(), j); } }
                b"CLAS" => { if let Ok(j) = f.record_json(ri) { cx.classes.insert(sv(&j, "id").to_lowercase(), j); } }
                b"SKIL" => { if let Ok(j) = f.record_json(ri) { cx.skill_attr.insert(sv(&j, "skill_id").to_string(), iv(&j["data"], "governing_attribute")); } }
                _ => {}
            }
        }
    }
    if cx.skill_attr.is_empty() {
        // нет записей навыков: стандартные управляющие атрибуты
        let g = [3, 0, 5, 5, 0, 0, 0, 5, 4, 1, 2, 2, 6, 1, 2, 2, 1, 4, 1, 3, 0, 3, 4, 3, 6, 6, 4];
        for (i, s) in SKILLS.iter().enumerate() { cx.skill_attr.insert(s.to_string(), g[i]); }
    }
    cx
}

// ================= Import Data =================
// Принцип: строка файла сверяется с выгрузкой той же записи; меняются только отличающиеся ячейки.
// Записи ищутся по ключу (ID, индекс навыка/эффекта, координаты ячейки), новые записи не создаются.

pub struct Change { pub fi: usize, pub ri: usize, pub tg: &'static str, pub id: String, pub value: Value, pub cells: usize }
#[derive(Default)]
pub struct ImportPlan {
    pub changes: Vec<Change>,
    pub lines: usize,
    pub same: usize,
    pub not_found: Vec<String>,
    pub ignored: usize,
    pub errors: Vec<String>,
}

/// разбор строки: поля в кавычках (кавычка удваивается) или без них, каждое оканчивается табуляцией
fn parse_cells(line: &str) -> Vec<String> {
    let cs: Vec<char> = line.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < cs.len() {
        let mut cur = String::new();
        if cs[i] == '"' {
            i += 1;
            while i < cs.len() {
                if cs[i] == '"' { if i + 1 < cs.len() && cs[i + 1] == '"' { cur.push('"'); i += 2; continue; } i += 1; break; }
                cur.push(cs[i]); i += 1;
            }
            while i < cs.len() && cs[i] != '\t' { i += 1; }
        } else {
            while i < cs.len() && cs[i] != '\t' { cur.push(cs[i]); i += 1; }
        }
        i += 1;
        out.push(cur.replace("[CRLF]", "\r\n").replace("[TAB]", "\t"));
    }
    out
}

fn put(j: &mut Value, path: &str, v: Value) {
    let mut cur = j;
    let parts: Vec<&str> = path.split('.').collect();
    for (n, p) in parts.iter().enumerate() {
        let last = n + 1 == parts.len();
        if let Ok(ix) = p.parse::<usize>() {
            if !cur.is_array() { *cur = Value::Array(vec![]); }
            let a = cur.as_array_mut().unwrap();
            while a.len() <= ix { a.push(Value::Null); }
            if last { a[ix] = v; return; }
            cur = &mut a[ix];
        } else {
            if !cur.is_object() { *cur = Value::Object(Default::default()); }
            let o = cur.as_object_mut().unwrap();
            if last { o.insert(p.to_string(), v); return; }
            cur = o.entry(p.to_string()).or_insert(Value::Null);
        }
    }
}

fn set_flag(j: &mut Value, path: &str, flag: &str, on: bool) {
    let cur = { let mut c = &*j; for k in path.split('.') { c = &c[k]; } c.as_str().unwrap_or("").to_string() };
    let mut parts: Vec<String> = cur.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    let has = parts.iter().any(|x| x == flag);
    if on && !has { parts.push(flag.to_string()); }
    if !on && has { parts.retain(|x| x != flag); }
    put(j, path, Value::String(parts.join(" | ")));
}

fn pint(s: &str) -> Result<i64, String> {
    let t = s.trim();
    if t.is_empty() { return Ok(0); }
    t.parse::<i64>().or_else(|_| t.parse::<f64>().map(|x| x as i64)).map_err(|_| (if crate::is_ru() { format!("не число: «{s}»") } else { format!("not a number: «{s}»") }))
}
fn pfloat(s: &str) -> Result<Value, String> {
    let t = s.trim();
    let x = if t.is_empty() { 0.0 } else { t.parse::<f64>().map_err(|_| (if crate::is_ru() { format!("не число: «{s}»") } else { format!("not a number: «{s}»") }))? };
    serde_json::Number::from_f64(x).map(Value::Number).ok_or_else(|| (if crate::is_ru() { format!("не число: «{s}»") } else { format!("not a number: «{s}»") }))
}
fn pidx(s: &str, names: &[&str]) -> Result<Value, String> {
    let i = pint(s)?;
    names.get(i as usize).filter(|_| i >= 0).map(|x| Value::String(x.to_string())).ok_or_else(|| (if crate::is_ru() { format!("индекс вне диапазона: {s}") } else { format!("index out of range: {s}") }))
}

const ARMOR_T: [&str; 11] = ["Helmet", "Cuirass", "LeftPauldron", "RightPauldron", "Greaves", "Boots", "LeftGauntlet", "RightGauntlet", "Shield", "LeftBracer", "RightBracer"];
const CLOT_T: [&str; 10] = ["Pants", "Shoes", "Shirt", "Belt", "Robe", "RightGlove", "LeftGlove", "Skirt", "Ring", "Amulet"];
const APPA_T: [&str; 4] = ["MortarAndPestle", "Alembic", "Calcinator", "Retort"];
const WEAP_T: [&str; 14] = ["ShortBladeOneHand", "LongBladeOneHand", "LongBladeTwoClose", "BluntOneHand", "BluntTwoClose", "BluntTwoWide", "SpearTwoWide", "AxeOneHand", "AxeTwoHand", "MarksmanBow", "MarksmanCrossbow", "MarksmanThrown", "Arrow", "Bolt"];
const CREA_T: [&str; 4] = ["Normal", "Daedra", "Undead", "Humanoid"];
const ENCH_T: [&str; 4] = ["CastOnce", "CastOnStrike", "CastWhenUsed", "ConstantEffect"];
const SPEL_T: [&str; 6] = ["Spell", "Ability", "Blight", "Disease", "Curse", "Power"];

enum K<'a> { S(&'a str), I(&'a str), F(&'a str), Flag(&'a str, &'a str), T(&'a str, &'a [&'a str]), Skip }

/// какой путь JSON отвечает за колонку; None: колонка выводная или служебная (индекс, название типа, ссылки)
fn col_kind(tg: &str, c: usize) -> Option<K<'static>> {
    use K::*;
    let name = |c: usize| if c == 2 { Some(S("name")) } else { None };
    Some(match tg {
        "ACTI" | "DOOR" => return name(c),
        "ALCH" => match c { 2 => S("name"), 3 => F("data.weight"), 4 => I("data.value"), 5 => Flag("data.flags", "AUTO_CALCULATE"), _ => return None },
        "APPA" => match c { 2 => S("name"), 3 => T("data.apparatus_type", &APPA_T), 5 => F("data.weight"), 6 => I("data.value"), 7 => F("data.quality"), _ => return None },
        "ARMO" => match c { 2 => S("name"), 3 => T("data.armor_type", &ARMOR_T), 5 => F("data.weight"), 6 => I("data.value"), 7 => I("data.enchantment"), 8 => I("data.health"), 9 => I("data.armor_rating"), _ => return None },
        "BOOK" => match c { 2 => S("name"), 3 => S("text"), 4 => F("data.weight"), 5 => I("data.value"), 6 => Skip, 7 => Skip, 8 => I("data.enchantment"), _ => return None },
        "CLOT" => match c { 2 => S("name"), 3 => T("data.clothing_type", &CLOT_T), 5 => F("data.weight"), 6 => I("data.value"), 7 => I("data.enchantment"), _ => return None },
        "CONT" => match c { 2 => S("name"), 3 => F("encumbrance"), 4 => Flag("container_flags", "ORGANIC"), 5 => Flag("container_flags", "RESPAWNS"), _ => return None },
        "CREA" => match c {
            2 => S("name"), 3 => T("data.creature_type", &CREA_T), 5 => I("data.level"), 6 => I("data.health"), 7 => I("data.magicka"), 8 => I("data.fatigue"), 9 => I("data.soul"), 10 => I("data.gold"),
            11 => I("data.combat"), 12 => I("data.magic"), 13 => I("data.stealth"), 14 => I("ai_data.fight"), 15 => I("ai_data.flee"), 16 => I("ai_data.alarm"), 17 => I("ai_data.hello"),
            18 => I("data.attack1.0"), 19 => I("data.attack1.1"), 20 => I("data.attack2.0"), 21 => I("data.attack2.1"), 22 => I("data.attack3.0"), 23 => I("data.attack3.1"),
            24 => I("data.strength"), 25 => I("data.intelligence"), 26 => I("data.willpower"), 27 => I("data.agility"), 28 => I("data.speed"), 29 => I("data.endurance"), 30 => I("data.personality"), 31 => I("data.luck"),
            _ => return None },
        "ENCH" => match c { 2 => T("data.enchant_type", &ENCH_T), 3 => I("data.cost"), 4 => I("data.max_charge"), 5 => Flag("data.flags", "AUTO_CALCULATE"), _ => return None },
        "INGR" => match c { 2 => S("name"), 3 => F("data.weight"), 4 => I("data.value"), _ => return None },
        "LIGH" => match c { 2 => S("name"), 3 => F("data.weight"), 4 => I("data.value"), 5 => I("data.time"), 6 => I("data.radius"), 7 => I("data.color.0"), 8 => I("data.color.1"), 9 => I("data.color.2"), _ => return None },
        "LOCK" | "PROB" | "REPA" => match c { 2 => S("name"), 3 => F("data.weight"), 4 => I("data.value"), 5 => F("data.quality"), 6 => I("data.uses"), _ => return None },
        "MISC" => match c { 2 => S("name"), 3 => F("data.weight"), 4 => I("data.value"), _ => return None },
        "NPC_" => match c {
            2 => S("name"), 3 => I("data.level"), 4 => I("data.stats.health"), 5 => I("data.stats.magicka"), 6 => I("data.stats.fatigue"), 7 => I("data.gold"), 8 => I("data.disposition"), 9 => I("data.reputation"),
            10 => I("ai_data.fight"), 11 => I("ai_data.flee"), 12 => I("ai_data.alarm"), 13 => I("ai_data.hello"), 14 => S("faction"), 15 => I("data.rank"), 16 => S("class"), 17 => S("race"),
            18 => Flag("npc_flags", "AUTO_CALCULATE"),
            19 => I("data.stats.attributes.0"), 20 => I("data.stats.attributes.1"), 21 => I("data.stats.attributes.2"), 22 => I("data.stats.attributes.3"),
            23 => I("data.stats.attributes.4"), 24 => I("data.stats.attributes.5"), 25 => I("data.stats.attributes.6"), 26 => I("data.stats.attributes.7"),
            _ => return None },
        "SPEL" => match c { 2 => S("name"), 3 => T("data.spell_type", &SPEL_T), 4 => I("data.cost"), 5 => Flag("data.flags", "AUTO_CALCULATE"), _ => return None },
        "WEAP" => match c {
            2 => S("name"), 3 => T("data.weapon_type", &WEAP_T), 5 => F("data.weight"), 6 => I("data.value"), 7 => I("data.enchantment"), 8 => I("data.health"), 9 => F("data.speed"), 10 => F("data.reach"),
            11 => I("data.chop_min"), 12 => I("data.chop_max"), 13 => I("data.slash_min"), 14 => I("data.slash_max"), 15 => I("data.thrust_min"), 16 => I("data.thrust_max"),
            17 => Flag("data.flags", "IGNORES_NORMAL_WEAPON_RESISTANCE"), _ => return None },
        "SKIL" => match c { 3 => S("description"), 4 => I("data.governing_attribute"), 5 => I("data.specialization"), 6 => F("data.actions.0"), 7 => F("data.actions.1"), 8 => F("data.actions.2"), 9 => F("data.actions.3"), _ => return None },
        "MGEF" => match c { 3 => S("description"), 4 => T("data.school", &SCHOOLS), 5 => F("data.base_cost"), 6 => F("data.speed"), 7 => F("data.size"), 8 => F("data.size_cap"), _ => return None },
        "FACT" => match c { 2 => S("name"), 3..=12 => return Some(S(["rank_names.0", "rank_names.1", "rank_names.2", "rank_names.3", "rank_names.4", "rank_names.5", "rank_names.6", "rank_names.7", "rank_names.8", "rank_names.9"][c - 3])), _ => return None },
        "RACE" | "CLAS" | "BSGN" => match c { 2 => S("name"), 3 => S("description"), _ => return None },
        "REGN" => return name(c),
        "CELLX" => match c { 3 => S("name"), 4 => Flag("data.flags", "RESTING_IS_ILLEGAL"), 5 => Flag("data.flags", "0x40"), 6 => I("map_color.0"), 7 => I("map_color.1"), 8 => I("map_color.2"), _ => return None },
        "CELLI" => match c { 3 => Flag("data.flags", "RESTING_IS_ILLEGAL"), 4 => Flag("data.flags", "HAS_WATER"), _ => return None },
        "INFO" => match c {
            5 => S("text"), 6 => S("script_text"), 7 => I("data.disposition"), 8 => I("data.speaker_rank"), 9 => Skip, 10 => I("data.player_rank"),
            11 => S("speaker_id"), 12 => S("speaker_race"), 13 => S("speaker_class"), 14 => Skip, 15 => S("speaker_cell"), 16 => S("player_faction"), 17 => S("sound_path"), _ => return None },
        _ => return None,
    })
}

/// применяет одну ячейку; Ok(false) — ячейка не импортируется
fn apply_cell(tg: &str, c: usize, val: &str, j: &mut Value) -> Result<bool, String> {
    let Some(k) = col_kind(tg, c) else { return Ok(false) };
    match k {
        K::S(p) => { put(j, p, Value::String(val.to_string())); }
        K::I(p) => {
            if tg == "NPC_" && p.starts_with("data.stats") && !j["data"]["stats"].is_object() { return Ok(false); }
            if tg == "NPC_" && p.starts_with("data.stats") && has(sv(j, "npc_flags"), "AUTO_CALCULATE") { return Ok(false); }
            put(j, p, Value::from(pint(val)?));
        }
        K::F(p) => { put(j, p, pfloat(val)?); }
        K::Flag(p, f) => {
            let on = pint(val)? != 0;
            set_flag(j, p, f, on);
            if tg == "CELLX" && c == 5 && !on { put(j, "map_color", Value::Null); j.as_object_mut().map(|o| o.remove("map_color")); }
        }
        K::T(p, names) => { put(j, p, pidx(val, names)?); }
        K::Skip => {
            match (tg, c) {
                ("BOOK", 6) => { let i = pint(val)?; put(j, "data.skill", Value::String(if i < 0 { "None".into() } else { SKILLS.get(i as usize).ok_or((if crate::is_ru() { "навык вне диапазона" } else { "skill out of range" }))?.to_string() })); }
                ("BOOK", 7) => { put(j, "data.book_type", Value::String(if pint(val)? != 0 { "Scroll".into() } else { "Book".into() })); }
                ("INFO", 9) => { put(j, "data.speaker_sex", Value::String(if val.is_empty() { "Any".into() } else { val.to_string() })); }
                ("INFO", 14) => { put(j, "speaker_faction", Value::String(if val == "-NO FACTION-" { "FFFF".into() } else { val.to_string() })); }
                _ => return Ok(false),
            }
        }
    }
    Ok(true)
}

/// ключ строки файла/выгрузки (None: строка без ключа)
fn row_key(tg: &str, cells: &[String]) -> Option<String> {
    let g = |i: usize| cells.get(i).map(|s| s.as_str());
    Some(match tg {
        "GMST" => g(1)?.to_lowercase(),
        "INFO" => format!("{}\u{1}{}", g(1)?, g(4).unwrap_or("").to_lowercase()),
        "CELLX" => format!("{},{}", g(1)?, g(2)?),
        "CELLI" => g(1)?.to_lowercase(),
        _ => g(1)?.to_lowercase(),
    })
}

pub fn plan_import(files: &[&PluginFile], active: Option<usize>, k: usize, bytes: &[u8]) -> ImportPlan {
    let mut plan = ImportPlan::default();
    let cx = context(files);
    let enc = active.and_then(|a| files.get(a)).or_else(|| files.first()).map(|f| f.enc).unwrap_or(encoding_rs::WINDOWS_1252);
    let (txt, _, _) = enc.decode(bytes);
    let txt = txt.trim_start_matches('\u{feff}').to_string();
    let existing = gen_rows(files, active, false, k, &cx);
    let mut by_key: HashMap<(String, String), usize> = HashMap::new();
    for (i, r) in existing.iter().enumerate() {
        let cells = parse_cells(&r.row);
        if let Some(key) = row_key(r.tg, &cells) { by_key.insert((r.tg.to_string(), key), i); }
    }
    let types = FILES[k].2;
    let mut pending: HashMap<usize, (Value, usize)> = HashMap::new();
    let lines: Vec<&str> = if txt.contains("\r\n") { txt.split("\r\n").collect() } else { txt.split('\n').collect() };
    for (ln, line) in lines.iter().enumerate() {
        if line.trim().is_empty() { continue; }
        plan.lines += 1;
        let cells = parse_cells(line);
        // тип строки: у ячеек по первой колонке, у остальных по файлу
        let tg: &'static str = if types == ["INFO"] { "INFO" } else if types == ["GMST"] { "GMST" }
            else {
                let first = cells.first().map(|s| s.as_str()).unwrap_or("");
                match types.iter().find(|t| match **t { "CELLX" => first == "CELL" && cells.len() >= 9, "CELLI" => first == "CELL" && cells.len() < 9, o => o == first }) { Some(t) => t, None => { plan.errors.push((if crate::is_ru() { format!("строка {}: неизвестный тип «{}»", ln + 1, first) } else { format!("line {}: unknown type «{}»", ln + 1, first) })); continue; } }
            };
        let Some(key) = row_key(tg, &cells) else { plan.errors.push((if crate::is_ru() { format!("строка {}: нет ключа", ln + 1) } else { format!("line {}: no key", ln + 1) })); continue };
        let Some(&ei) = by_key.get(&(tg.to_string(), key.clone())) else { plan.not_found.push(format!("{} {}", tg, key)); continue };
        let old = parse_cells(&existing[ei].row);
        let (fi, ri) = (existing[ei].fi, existing[ei].ri);
        let mut ents: Vec<(usize, &String)> = vec![];
        for (c, v) in cells.iter().enumerate() { if old.get(c) != Some(v) { ents.push((c, v)); } }
        if ents.is_empty() { plan.same += 1; continue; }
        let entry = pending.entry(ei);
        let (mut value, mut n) = match entry { std::collections::hash_map::Entry::Occupied(o) => o.remove(), std::collections::hash_map::Entry::Vacant(_) => match files[fi].record_json(ri) { Ok(v) => (v, 0), Err(e) => { plan.errors.push((if crate::is_ru() { format!("строка {}: {e}", ln + 1) } else { format!("line {}: {e}", ln + 1) })); continue } } };
        let mut touched = 0;
        for (c, v) in ents {
            if tg == "GMST" {
                let vt = sv(&value["value"], "type").to_string();
                let ok = match (c, vt.as_str()) {
                    (2, "String") => { put(&mut value, "value.data", Value::String(v.clone())); true }
                    (3, "Integer") => match pint(v) { Ok(i) => { put(&mut value, "value.data", Value::from(i)); true } Err(e) => { plan.errors.push((if crate::is_ru() { format!("строка {}: {e}", ln + 1) } else { format!("line {}: {e}", ln + 1) })); false } },
                    (4, "Float") => match pfloat(v) { Ok(x) => { put(&mut value, "value.data", x); true } Err(e) => { plan.errors.push((if crate::is_ru() { format!("строка {}: {e}", ln + 1) } else { format!("line {}: {e}", ln + 1) })); false } },
                    _ => false,
                };
                if ok { touched += 1; } else if c >= 2 { plan.ignored += 1; }
                continue;
            }
            match apply_cell(tg, c, v, &mut value) { Ok(true) => touched += 1, Ok(false) => plan.ignored += 1, Err(e) => plan.errors.push((if crate::is_ru() { format!("строка {} колонка {}: {e}", ln + 1, c + 1) } else { format!("line {} column {}: {e}", ln + 1, c + 1) })) }
        }
        n += touched;
        pending.insert(ei, (value, n));
    }
    let mut keys: Vec<usize> = pending.keys().cloned().collect();
    keys.sort();
    for ei in keys {
        let (value, n) = pending.remove(&ei).unwrap();
        let r = &existing[ei];
        if n == 0 { plan.same += 1; continue; }
        let id = { let c = parse_cells(&r.row); row_key(r.tg, &c).unwrap_or_default() };
        plan.changes.push(Change { fi: r.fi, ri: r.ri, tg: r.tg, id, value, cells: n });
    }
    plan
}
