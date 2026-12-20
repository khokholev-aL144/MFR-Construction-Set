//! справочники: атрибуты, навыки, эффекты и их русские названия (из GMST загруженных плагинов)
use std::collections::HashMap;

pub const ATTRS: [&str; 8] = ["Strength", "Intelligence", "Willpower", "Agility", "Speed", "Endurance", "Personality", "Luck"];
pub const SPECS: [&str; 3] = ["Combat", "Magic", "Stealth"];
pub const SKILLS: [&str; 27] = [
    "Block", "Armorer", "MediumArmor", "HeavyArmor", "BluntWeapon", "LongBlade", "Axe", "Spear", "Athletics", "Enchant", "Destruction", "Alteration", "Illusion",
    "Conjuration", "Mysticism", "Restoration", "Alchemy", "Unarmored", "Security", "Sneak", "Acrobatics", "LightArmor", "ShortBlade", "Marksman", "Mercantile",
    "Speechcraft", "HandToHand",
];
pub const SCHOOLS: [&str; 6] = ["Alteration", "Conjuration", "Destruction", "Illusion", "Mysticism", "Restoration"];
pub const RANGES: [&str; 3] = ["OnSelf", "OnTouch", "OnTarget"];
pub const EFFECTS: [&str; 143] = [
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

pub fn norm(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase() }

/// названия из GMST (в нижнем регистре id -> значение)
#[derive(Default)]
pub struct Names {
    pub gmst: HashMap<String, String>,
}

impl Names {
    fn g(&self, id: &str) -> Option<&String> { self.gmst.get(&id.to_lowercase()).filter(|s| !s.is_empty()) }
    pub fn attr(&self, e: &str) -> String { self.g(&format!("sAttribute{e}")).cloned().unwrap_or_else(|| e.to_string()) }
    pub fn skill(&self, e: &str) -> String { self.g(&format!("sSkill{e}")).cloned().unwrap_or_else(|| if e == "None" { String::new() } else { e.to_string() }) }
    pub fn spec(&self, e: &str) -> String { self.g(&format!("sSpecialization{e}")).cloned().unwrap_or_else(|| e.to_string()) }
    pub fn effect(&self, e: &str) -> String {
        if e == "None" || e.is_empty() { return String::new(); }
        // у части эффектов имя в GMST отличается от имени эффекта в enum
        let key = match e {
            "DrainMagicka" => "DrainSpellpoints", "RestoreMagicka" => "RestoreSpellPoints", "AbsorbMagicka" => "AbsorbSpellPoints", "FortifyMagicka" => "FortifySpellPoints",
            "WeaknessToCorprus" => "WeaknessToCorprusDisease", "CureCorprus" => "CureCorprusDisease", "ResistCorprus" => "ResistCorprusDisease", "Corprus" => "Corpus",
            "SummonGhost" => "SummonAncestralGhost", "SummonSkeleton" => "SummonSkeletalMinion", "SummonTwilight" => "SummonWingedTwilight",
            "CommandCreature" => "CommandCreatures", "CommandHumanoid" => "CommandHumanoids",
            "SummonWolf" => "SummonCreature01", "SummonBear" => "SummonCreature02", "SummonBoneWolf" => "SummonCreature03", "Summon04" => "SummonCreature04", "Summon05" => "SummonCreature05",
            o => o,
        };
        self.g(&format!("sEffect{key}")).cloned().unwrap_or_else(|| e.to_string())
    }
    pub fn skill_i(&self, i: i64) -> String { SKILLS.get(i as usize).map(|e| self.skill(e)).unwrap_or_default() }
    pub fn attr_i(&self, i: i64) -> String { ATTRS.get(i as usize).map(|e| self.attr(e)).unwrap_or_default() }
    pub fn spec_i(&self, i: i64) -> String { SPECS.get(i as usize).map(|e| self.spec(e)).unwrap_or_default() }
    pub fn school(&self, e: &str) -> String { self.skill(e) }
    /// дальность: GMST sRangeSelf / sRangeTouch / sRangeTarget, иначе стандартные английские названия
    pub fn range(&self, e: &str) -> String {
        let (g, d) = match e { "OnSelf" => ("sRangeSelf", "Self"), "OnTouch" => ("sRangeTouch", "Touch"), "OnTarget" => ("sRangeTarget", "Target"), _ => return String::new() };
        self.g(g).cloned().unwrap_or_else(|| d.to_string())
    }
    /// тип заклинания: GMST sTypeSpell и т.д.
    pub fn spell_type(&self, e: &str) -> String {
        let (g, d) = match e { "Spell" => ("sTypeSpell", "Spell"), "Ability" => ("sTypeAbility", "Ability"), "Blight" => ("sTypeBlightDisease", "Blight"), "Disease" => ("sTypeDisease", "Disease"), "Curse" => ("sTypeCurse", "Curse"), "Power" => ("sTypePower", "Power"), _ => return e.to_string() };
        self.g(g).cloned().unwrap_or_else(|| d.to_string())
    }
    /// тип использования зачарования: GMST sItemCast...
    pub fn cast_type(&self, e: &str) -> String {
        let (g, d) = match e { "CastOnce" => ("sItemCastOnce", "Cast Once"), "CastOnStrike" => ("sItemCastWhenStrikes", "Cast When Strikes"), "CastWhenUsed" => ("sItemCastWhenUsed", "Cast When Used"), "ConstantEffect" => ("sItemCastConstant", "Constant Effect"), _ => return e.to_string() };
        self.g(g).cloned().unwrap_or_else(|| d.to_string())
    }
}

/// английское название типа записи (как в CS)
pub fn pretty_enum(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && c.is_uppercase() { out.push(' '); }
        out.push(c);
    }
    out
}

/// эффекты без магнитуды (в движке задано жёстко; в файле плагина этих флагов нет): магнитуда всегда 1 и не редактируется
pub fn no_magnitude(e: &str) -> bool {
    e.starts_with("Summon") && e != "SummonCreature" || e.starts_with("Bound") || e.starts_with("Cure") || matches!(e, "WaterBreathing" | "WaterWalking" | "Invisibility" | "Paralyze" | "Silence" | "SoulTrap" | "Mark" | "Recall" | "DivineIntervention" | "AlmsiviIntervention" | "RemoveCurse" | "ExtraSpell" | "Corprus" | "Vampirism" | "StuntedMagicka")
}


#[cfg(test)]
mod effect_tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn fortify_magicka_effects_use_distinct_settings() {
        let names = Names {
            gmst: [
                ("seffectfortifyspellpoints".into(), "Увеличить магию".into()),
                ("seffectfortifymagickamultiplier".into(), "Увеличить максимум магии".into()),
            ].into(),
        };
        assert_eq!(names.effect("FortifyMagicka"), "Увеличить магию");
        assert_eq!(names.effect("FortifyMagickaMultiplier"), "Увеличить максимум магии");
        assert_eq!(EFFECTS.iter().collect::<HashSet<_>>().len(), EFFECTS.len());
    }
}
