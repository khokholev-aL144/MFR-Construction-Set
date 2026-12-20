//! вкладки окна объектов (как в TES CS) и их колонки
use super::lookups::{pretty_enum, Names};
use super::widgets::{gb, gf, gi, gs, gv, has_flag};
use mfrcs::core::Rec;
use serde_json::Value;
use std::collections::HashMap;

pub struct Col { pub name: &'static str, pub w: f32 }
pub struct TabDef { pub label: &'static str, pub tag: [u8; 4], pub json_type: &'static str, pub cols: Vec<Col> }

fn c(name: &'static str, w: f32) -> Col { Col { name, w } }

pub struct RowCx<'a> {
    pub names: &'a Names,
    pub counts: &'a HashMap<String, u32>,
    pub ranks: &'a HashMap<String, Vec<String>>,
}

fn tail(v: &mut Vec<Col>, persists: bool) {
    if persists { v.push(c("Persists", 62.0)); }
    v.push(c("Blocked", 58.0));
    v.push(c("Modified", 62.0));
}

pub fn tabs() -> Vec<TabDef> {
    let mut out = vec![];
    let mut add = |label: &'static str, tag: &[u8; 4], jt: &'static str, mid: Vec<Col>, persists: bool, count: bool| {
        let mut cols = vec![c("ID", 190.0)];
        if count { cols.push(c("Count", 48.0)); }
        cols.extend(mid);
        tail(&mut cols, persists);
        out.push(TabDef { label, tag: *tag, json_type: jt, cols });
    };
    add("Activator", b"ACTI", "Activator", vec![c("Name", 190.0), c("Script", 150.0), c("Model", 230.0)], true, true);
    add("Apparatus", b"APPA", "Apparatus", vec![c("Type", 90.0), c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Value", 52.0), c("Quality", 52.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("Armor", b"ARMO", "Armor", vec![c("Type", 90.0), c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Weight Class", 80.0), c("Value", 52.0), c("Health", 52.0), c("Enchanting", 110.0), c("Enc.", 48.0), c("Rating", 52.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("Body Part", b"BODY", "Bodypart", vec![c("Type", 70.0), c("Race", 100.0), c("Part", 80.0), c("Fem.", 44.0), c("Play.", 44.0), c("Model", 260.0)], false, false);
    add("Book", b"BOOK", "Book", vec![c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Value", 52.0), c("Scroll", 48.0), c("Teaches", 100.0), c("Enchanting", 110.0), c("Enc.", 48.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("Clothing", b"CLOT", "Clothing", vec![c("Type", 80.0), c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Value", 52.0), c("Enchanting", 110.0), c("Enchantment", 80.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("Container", b"CONT", "Container", vec![c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Organic", 52.0), c("Respawns", 60.0), c("Item List", 260.0), c("Model", 220.0)], true, true);
    add("Door", b"DOOR", "Door", vec![c("Name", 190.0), c("Script", 110.0), c("Model", 250.0)], true, true);
    add("Ingredient", b"INGR", "Ingredient", vec![c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Value", 52.0), c("Effect 1", 140.0), c("Effect 2", 140.0), c("Effect 3", 140.0), c("Effect 4", 140.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("Light", b"LIGH", "Light", vec![c("Name", 160.0), c("Script", 110.0), c("Sound", 100.0), c("Weight", 52.0), c("Value", 52.0), c("Time", 44.0), c("Radius", 52.0), c("Inventory", 150.0), c("Model", 220.0)], true, true);
    add("Lockpick", b"LOCK", "Lockpick", vec![c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Value", 52.0), c("Uses", 44.0), c("Quality", 52.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("Misc Item", b"MISC", "MiscItem", vec![c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Value", 52.0), c("Inventory", 200.0), c("Model", 240.0)], true, true);
    add("Probe", b"PROB", "Probe", vec![c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Value", 52.0), c("Uses", 44.0), c("Quality", 52.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("Repair Item", b"REPA", "RepairItem", vec![c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Value", 52.0), c("Uses", 44.0), c("Quality", 52.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("Static", b"STAT", "Static", vec![c("Model", 330.0)], true, true);
    add("Weapon", b"WEAP", "Weapon", vec![c("Type", 130.0), c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Health", 52.0), c("Value", 52.0), c("Enchanting", 110.0), c("Enchantment", 80.0), c("Speed", 48.0), c("Reach", 48.0), c("ChopMin", 56.0), c("ChopMax", 56.0), c("SlashMin", 56.0), c("SlashMax", 56.0), c("ThrustMin", 60.0), c("ThrustMax", 60.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("NPC", b"NPC_", "Npc", vec![c("Name", 190.0), c("Script", 110.0), c("Level", 44.0), c("Race", 90.0), c("Fem.", 40.0), c("Class", 100.0), c("Faction", 100.0), c("Rank", 90.0), c("Auto...", 44.0), c("Esse...", 44.0), c("Respawns", 60.0), c("Animation", 150.0)], true, true);
    add("Creature", b"CREA", "Creature", vec![c("Name", 190.0), c("Type", 70.0), c("Script", 110.0), c("Sound", 100.0), c("Level", 44.0), c("Essential", 60.0), c("Respawns", 60.0), c("Movement Type", 90.0), c("WeaponAndShield", 100.0), c("Bipedal", 54.0), c("Soul", 44.0), c("Model", 220.0)], true, true);
    add("Leveled Creature", b"LEVC", "LeveledCreature", vec![c("All <= PC", 70.0), c("Chance None", 76.0), c("Creature List", 520.0)], false, true);
    add("Spellmaking", b"SPEL", "Spell", vec![c("Name", 190.0), c("Type", 100.0), c("Cost", 48.0), c("Range", 60.0), c("AutoCalc", 60.0), c("PC Start", 60.0)], false, true);
    add("Enchanting", b"ENCH", "Enchanting", vec![c("Charge", 60.0), c("Type", 130.0), c("Cost", 48.0), c("AutoCalc", 60.0)], false, true);
    add("Alchemy", b"ALCH", "Alchemy", vec![c("Name", 190.0), c("Script", 110.0), c("Weight", 52.0), c("Value", 52.0), c("AutoCalc", 60.0), c("Inventory", 170.0), c("Model", 220.0)], true, true);
    add("Leveled Item", b"LEVI", "LeveledItem", vec![c("All <= PC", 70.0), c("Chance for Nothing", 110.0), c("Item List", 520.0)], false, true);
    out
}

fn yn(b: bool) -> String { if b { "yes".into() } else { "no".into() } }
fn f2(x: f64) -> String { format!("{:.2}", x as f32) }
fn s(v: &Value, p: &str) -> String { gs(v, p) }
fn n(v: &Value, p: &str) -> String { gi(v, p).to_string() }

fn type_pretty(t: &str) -> String {
    match t { "MortarAndPestle" => "Mortar/Pestle".into(), _ => pretty_enum(t) }
}

fn effect_text(names: &Names, e: &str, skill: &str, attr: &str) -> String {
    let mut t = names.effect(e);
    if e.ends_with("Attribute") && attr != "None" && !attr.is_empty() { t += &format!(" {}", names.attr(attr)); }
    if e.ends_with("Skill") && skill != "None" && !skill.is_empty() { t += &format!(" {}", names.skill(skill)); }
    t
}

fn list_ids(v: &Value, key: &str, idx: usize) -> String {
    let Some(a) = gv(v, key).as_array() else { return String::new() };
    let mut out = String::new();
    for it in a {
        let id = it.get(idx).and_then(|x| x.as_str()).unwrap_or("");
        if !out.is_empty() { out.push_str(", "); }
        out.push_str(id);
        if out.len() > 400 { out.push('…'); break; }
    }
    out
}

fn armor_weight_class(v: &Value) -> String {
    let base = match gs(v, "/data/armor_type").as_str() {
        "Helmet" => 5.0, "Cuirass" => 30.0, "LeftPauldron" | "RightPauldron" => 10.0, "Greaves" => 15.0, "Boots" => 20.0,
        "LeftGauntlet" | "RightGauntlet" => 5.0, "Shield" => 15.0, "LeftBracer" | "RightBracer" => 5.0, _ => 0.0,
    };
    let w = gf(v, "/data/weight") as f32;
    if base == 0.0 { return String::new(); }
    if w <= base * 0.6 { "Light".into() } else if w <= base * 0.9 { "Medium".into() } else { "Heavy".into() }
}

/// ячейки строки (без ID/Count и без хвоста Persists/Blocked/Modified)
pub fn mid(tag: &[u8; 4], v: &Value, cx: &RowCx) -> Vec<String> {
    match &tag[..] {
        b"ACTI" => vec![s(v, "/name"), s(v, "/script"), s(v, "/mesh")],
        b"APPA" => vec![type_pretty(&s(v, "/data/apparatus_type")), s(v, "/name"), s(v, "/script"), f2(gf(v, "/data/weight")), n(v, "/data/value"), f2(gf(v, "/data/quality")), s(v, "/icon"), s(v, "/mesh")],
        b"ARMO" => vec![pretty_enum(&s(v, "/data/armor_type")), s(v, "/name"), s(v, "/script"), f2(gf(v, "/data/weight")), armor_weight_class(v), n(v, "/data/value"), n(v, "/data/health"), s(v, "/enchanting"), n(v, "/data/enchantment"), n(v, "/data/armor_rating"), s(v, "/icon"), s(v, "/mesh")],
        b"BODY" => vec![s(v, "/data/bodypart_type"), s(v, "/race"), pretty_enum(&s(v, "/data/part")), yn(has_flag(&s(v, "/data/flags"), "FEMALE")), yn(!has_flag(&s(v, "/data/flags"), "NOT_PLAYABLE")), s(v, "/mesh")],
        b"BOOK" => vec![s(v, "/name"), s(v, "/script"), f2(gf(v, "/data/weight")), n(v, "/data/value"), yn(s(v, "/data/book_type") == "Scroll"), { let k = s(v, "/data/skill"); if k == "None" { String::new() } else { cx.names.skill(&k) } }, s(v, "/enchanting"), n(v, "/data/enchantment"), s(v, "/icon"), s(v, "/mesh")],
        b"CLOT" => vec![pretty_enum(&s(v, "/data/clothing_type")), s(v, "/name"), s(v, "/script"), f2(gf(v, "/data/weight")), n(v, "/data/value"), s(v, "/enchanting"), n(v, "/data/enchantment"), s(v, "/icon"), s(v, "/mesh")],
        b"CONT" => {
            let fl = s(v, "/container_flags");
            vec![s(v, "/name"), s(v, "/script"), f2(gf(v, "/encumbrance")), yn(has_flag(&fl, "ORGANIC")), yn(has_flag(&fl, "RESPAWNS")), list_ids(v, "/inventory", 1), s(v, "/mesh")]
        }
        b"DOOR" => vec![s(v, "/name"), s(v, "/script"), s(v, "/mesh")],
        b"INGR" => {
            let mut r = vec![s(v, "/name"), s(v, "/script"), f2(gf(v, "/data/weight")), n(v, "/data/value")];
            for i in 0..4 {
                let e = gs(v, &format!("/data/effects/{i}"));
                r.push(effect_text(cx.names, &e, &gs(v, &format!("/data/skills/{i}")), &gs(v, &format!("/data/attributes/{i}"))));
            }
            r.push(s(v, "/icon"));
            r.push(s(v, "/mesh"));
            r
        }
        b"LIGH" => vec![s(v, "/name"), s(v, "/script"), s(v, "/sound"), f2(gf(v, "/data/weight")), n(v, "/data/value"), n(v, "/data/time"), n(v, "/data/radius"), s(v, "/icon"), s(v, "/mesh")],
        b"LOCK" | b"PROB" | b"REPA" => vec![s(v, "/name"), s(v, "/script"), f2(gf(v, "/data/weight")), n(v, "/data/value"), n(v, "/data/uses"), f2(gf(v, "/data/quality")), s(v, "/icon"), s(v, "/mesh")],
        b"MISC" => vec![s(v, "/name"), s(v, "/script"), f2(gf(v, "/data/weight")), n(v, "/data/value"), s(v, "/icon"), s(v, "/mesh")],
        b"STAT" => vec![s(v, "/mesh")],
        b"WEAP" => vec![s(v, "/data/weapon_type"), s(v, "/name"), s(v, "/script"), f2(gf(v, "/data/weight")), n(v, "/data/health"), n(v, "/data/value"), s(v, "/enchanting"), n(v, "/data/enchantment"), f2(gf(v, "/data/speed")), f2(gf(v, "/data/reach")),
            n(v, "/data/chop_min"), n(v, "/data/chop_max"), n(v, "/data/slash_min"), n(v, "/data/slash_max"), n(v, "/data/thrust_min"), n(v, "/data/thrust_max"), s(v, "/icon"), s(v, "/mesh")],
        b"NPC_" => {
            let fl = s(v, "/npc_flags");
            let fac = s(v, "/faction");
            let rank = gi(v, "/data/rank");
            let rname = if fac.is_empty() { String::new() } else { cx.ranks.get(&fac.to_lowercase()).and_then(|r| r.get(rank as usize)).cloned().unwrap_or_else(|| rank.to_string()) };
            vec![s(v, "/name"), s(v, "/script"), n(v, "/data/level"), s(v, "/race"), yn(has_flag(&fl, "FEMALE")), s(v, "/class"), fac, rname, yn(has_flag(&fl, "AUTO_CALCULATE")), yn(has_flag(&fl, "ESSENTIAL")), yn(has_flag(&fl, "RESPAWN")), String::new()]
        }
        b"CREA" => {
            let fl = s(v, "/creature_flags");
            let mv = if has_flag(&fl, "BIPED") { "Bipedal" } else if has_flag(&fl, "FLIES") { "Fly" } else if has_flag(&fl, "WALKS") { "Walk" } else if has_flag(&fl, "SWIMS") { "Swim" } else { "None" };
            vec![s(v, "/name"), s(v, "/data/creature_type"), s(v, "/script"), s(v, "/sound"), n(v, "/data/level"), yn(has_flag(&fl, "ESSENTIAL")), yn(has_flag(&fl, "RESPAWN")), mv.into(), yn(has_flag(&fl, "WEAPON_AND_SHIELD")), yn(has_flag(&fl, "BIPED")), n(v, "/data/soul"), s(v, "/mesh")]
        }
        b"LEVC" => vec![yn(has_flag(&s(v, "/leveled_creature_flags"), "CALCULATE_FROM_ALL_LEVELS")), n(v, "/chance_none"), list_ids(v, "/creatures", 0)],
        b"LEVI" => vec![yn(has_flag(&s(v, "/leveled_item_flags"), "CALCULATE_FROM_ALL_LEVELS")), n(v, "/chance_none"), list_ids(v, "/items", 0)],
        b"SPEL" => {
            let fl = s(v, "/data/flags");
            let rg = gs(v, "/effects/0/range");
            vec![s(v, "/name"), if super::i18n::is_ru() { super::i18n::tld(&cx.names.spell_type(&s(v, "/data/spell_type"))) } else { pretty_enum(&s(v, "/data/spell_type")) }, n(v, "/data/cost"), match rg.as_str() { "OnSelf" => "Self", "OnTouch" => "Touch", "OnTarget" => "Target", _ => "" }.into(), yn(has_flag(&fl, "AUTO_CALCULATE")), yn(has_flag(&fl, "PC_START_SPELL"))]
        }
        b"ENCH" => vec![n(v, "/data/max_charge"), if super::i18n::is_ru() { super::i18n::tld(&cx.names.cast_type(&s(v, "/data/enchant_type"))) } else { pretty_enum(&s(v, "/data/enchant_type")) }, n(v, "/data/cost"), yn(has_flag(&s(v, "/data/flags"), "AUTO_CALCULATE"))],
        b"ALCH" => vec![s(v, "/name"), s(v, "/script"), f2(gf(v, "/data/weight")), n(v, "/data/value"), yn(has_flag(&s(v, "/data/flags"), "AUTO_CALCULATE")), s(v, "/icon"), s(v, "/mesh")],
        _ => vec![],
    }
}

pub(super) fn tile_details(ui: &mut eframe::egui::Ui, tab: &TabDef, cells: &[String], value: Option<&Value>) {
    use super::i18n::tl;
    for (col, value) in tab.cols.iter().zip(cells) {
        if value.trim().is_empty() || ["ID", "Name", "Script", "Model"].contains(&col.name) { continue; }
        let label = match col.name {
            "Enchanting" => "Attached enchantment",
            "Enc." | "Enchantment" => "Enchantment capacity",
            "Inventory" => "Icon",
            other => other,
        };
        ui.label(format!("{}: {value}", tl(label)));
    }
    let Some(value) = value else { return };
    let extra: &[(&str, &str)] = match &tab.tag {
        b"NPC_" => &[("Health", "/data/stats/health"), ("Magicka", "/data/stats/magicka"), ("Fatigue", "/data/stats/fatigue"), ("Gold", "/data/gold"), ("Disposition", "/data/disposition"), ("Reputation", "/data/reputation"),
            ("Head", "/head"), ("Hair", "/hair")],
        b"CREA" => &[("Health", "/data/health"), ("Magicka", "/data/magicka"), ("Fatigue", "/data/fatigue"),
            ("Combat", "/data/combat"), ("Magic", "/data/magic"), ("Stealth", "/data/stealth"), ("Gold", "/data/gold"),
            ("Attack 1", "/data/attack1"), ("Attack 2", "/data/attack2"), ("Attack 3", "/data/attack3"), ("Scale", "/scale")],
        b"MISC" => &[("Is key", "/data/is_key")],
        b"LIGH" => &[("Color", "/data/color"), ("Flags", "/data/flags")],
        _ => &[],
    };
    for &(label, path) in extra {
        if let Some(field) = value.pointer(path).filter(|field| !field.is_null()) {
            let shown = field.as_str().map_or_else(|| field.to_string(), str::to_owned);
            if !shown.is_empty() { ui.label(format!("{}: {shown}", tl(label))); }
        }
    }
    if let Some(parts) = value.get("biped_objects").and_then(Value::as_array).filter(|parts| !parts.is_empty()) {
        let mut lines = Vec::new();
        for part in parts {
            let slot = pretty_enum(&gs(part, "/biped_object_type"));
            let male = gs(part, "/male_bodypart");
            let female = gs(part, "/female_bodypart");
            let models = [male.as_str(), female.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>();
            if !models.is_empty() { lines.push(format!("{slot}: {}", models.join(" / "))); }
        }
        if !lines.is_empty() { ui.label(format!("{}: {}", tl("Body Parts"), lines.join(", "))); }
    }
    for (key, label) in [("spells", "Spells"), ("effects", "Effects"), ("inventory", "Inventory contents")] {
        let Some(entries) = value.get(key).and_then(Value::as_array).filter(|entries| !entries.is_empty()) else { continue };
        if key == "effects" {
            let effects = entries.iter().filter_map(|entry| {
                let effect = gs(entry, "/effect_id");
                (!effect.is_empty()).then(|| pretty_enum(&effect))
            }).collect::<Vec<_>>();
            if !effects.is_empty() { ui.label(format!("{}: {}", tl(label), effects.join(", "))); }
        } else {
            let mut names = entries.iter().take(8).filter_map(|entry| {
                if key == "inventory" {
                    Some(format!("{} × {}", entry.get(0)?.as_i64()?.unsigned_abs(), entry.get(1)?.as_str()?))
                } else {
                    entry.as_str().map(str::to_owned)
                }
            }).collect::<Vec<_>>();
            if entries.len() > 8 { names.push(format!("… +{}", entries.len() - 8)); }
            if !names.is_empty() { ui.label(format!("{}: {}", tl(label), names.join(", "))); }
        }
    }
}

pub fn full_row(tab: &TabDef, rec: &Rec, v: &Value, cx: &RowCx, modified: bool) -> Vec<String> {
    let mut r = vec![rec.id.clone()];
    if tab.cols.iter().any(|c| c.name == "Count") { r.push(cx.counts.get(&rec.id.to_lowercase()).copied().unwrap_or(0).to_string()); }
    r.extend(mid(&tab.tag, v, cx));
    if tab.cols.iter().any(|c| c.name == "Persists") { r.push(yn(rec.flags & 0x400 != 0)); }
    r.push(yn(rec.flags & 0x2000 != 0));
    r.push(yn(modified));
    let _ = gb;
    r
}
