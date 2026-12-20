//! Filters shared by the table and tile views of Object Window.
use super::{i18n::tl, ui::RowData};
use eframe::egui;

type Set = (&'static str, &'static [&'static str]);

// '*' в конце слова — начало слова (OAAB и Tamriel Data склеивают культуру с остальным: AB_Furn_DeShelf, T_MwDe_FurnM_…)
const FURNITURE: &[Set] = &[
    (
        "Common furniture",
        &["furn_com", "furn_common", "contain_com", "furn_com*", "o_com*", "com_furn*", "mwcom_furn*", "cyrcom_furn*", "skycom_furn*", "hrcom_furn*", "hamcom_furn*"],
    ),
    ("Dark Elf furniture", &["furn_de", "contain_de", "furn_de*", "o_de*", "de_furn*", "mwde_furn*"]),
    ("Imperial furniture", &["furn_imp", "contain_imp", "furn_imp*", "imp_furn*", "cyrimp_furn*"]),
    (
        "Nord furniture",
        &["furn_nord", "contain_nord", "furn_skyrim", "nor_furn*", "skynor_furn*"],
    ),
    (
        "Dwemer furniture",
        &["furn_dwrv", "contain_dwrv", "furn_dwemer", "furn_dwrv*", "o_dw*", "dwe_furn*"],
    ),
];

const CONTAINERS: &[Set] = &[
    ("Plants and mushrooms", &["flora", "plant", "mushroom"]),
    (
        "Ore deposits",
        &["ore", "orevein", "ore_vein", "mine_vein", "mineral_vein"],
    ),
    ("Chests", &["chest", "chests"]),
    (
        "Crates and barrels",
        &["crate", "crates", "barrel", "barrels"],
    ),
    ("Sacks", &["sack", "sacks"]),
    (
        "Furniture containers",
        &[
            "furn",
            "cupboard",
            "wardrobe",
            "dresser",
            "cabinet",
            "drawer",
            "sideboard",
        ],
    ),
    FURNITURE[0],
    FURNITURE[1],
    FURNITURE[2],
    FURNITURE[3],
    FURNITURE[4],
];
const LIGHTS: &[Set] = &[
    (
        "Candles",
        &[
            "candle",
            "candles",
            "candlestick",
            "candleholder",
            "candelabra",
        ],
    ),
    (
        "Lamps and lanterns",
        &["lamp", "lantern", "sconce", "chandelier"],
    ),
    ("Torches", &["torch", "torches"]),
    (
        "Braziers and fireplaces",
        &[
            "brazier",
            "braziers",
            "firepit",
            "fireplace",
            "campfire",
            "bonfire",
        ],
    ),
    ("Lights without a model", &[]),
];
const DOORS: &[Set] = &[
    ("Hlaalu", &["hlaalu", "sethla*"]),
    ("Redoran", &["redoran", "setred*"]),
    ("Telvanni", &["telvanni", "teldoor", "settelv*"]),
    ("Imperial", &["imp", "imperial", "impsmall", "implarge"]),
    ("Dwemer", &["dwrv", "dwemer", "dwe"]),
    ("Nord", &["nord", "skyrim", "nor"]),
    ("Velothi", &["velothi", "velothismall", "velothilarge", "setveloth*"]),
    (
        "Gates and grilles",
        &["gate", "gates", "grate", "grille", "portcullis"],
    ),
    ("Hatches", &["hatch", "trapdoor", "trap_door"]),
    (
        "Hidden doors",
        &["secret", "hidden", "secretdoor", "hiddendoor"],
    ),
];
const ACTIVATORS: &[Set] = &[
    ("Crafting stations", &[]),
    ("Levers and switches", &["lever", "switch", "gateswitch"]),
    ("Traps", &["trap", "trapprojectile"]),
    ("Signs and signposts", &["sign", "signpost", "signs"]),
    ("Shrines", &["altar", "shrine", "shrines"]),
    ("Interactive plants", &["flora", "plant", "mushroom"]),
    ("Interactive furniture", &["furn", "table", "chair", "bed"]),
    FURNITURE[0],
    FURNITURE[1],
    FURNITURE[2],
    FURNITURE[3],
    FURNITURE[4],
];
const ARMOR: &[Set] = &[
    ("Bonemold", &["bonemold"]),
    ("Chitin", &["chitin"]),
    ("Iron", &["iron"]),
    ("Steel", &["steel"]),
    ("Glass", &["glass"]),
    ("Netch leather", &["netch"]),
    ("Dwemer", &["dwrv", "dwemer", "dwarven"]),
    ("Daedric", &["daedric", "daed"]),
    ("Ebony", &["ebony"]),
    ("Silver", &["silver"]),
    ("Adamantium", &["adamantium", "adaman"]),
    ("Mithril", &["mithril"]),
];
// у оружия «нетч» — часть названия, а не материал
const WEAPONS: &[Set] = &[
    ("Bonemold", &["bonemold"]),
    ("Chitin", &["chitin"]),
    ("Iron", &["iron"]),
    ("Steel", &["steel"]),
    ("Glass", &["glass"]),
    ("Dwemer", &["dwrv", "dwemer", "dwarven"]),
    ("Daedric", &["daedric", "daed"]),
    ("Ebony", &["ebony"]),
    ("Silver", &["silver"]),
    ("Adamantium", &["adamantium", "adaman"]),
    ("Mithril", &["mithril"]),
];
// '*' в начале — конец слова (T_He_ClayVase, AB_Misc_WoodBowl), в конце — начало слова
// наборы существ в порядке списка; принадлежность решает creature_group
const CREATURES: &[Set] = &[
    ("Animals", &[]),
    ("Fish and water creatures", &[]),
    ("Spiders", &[]),
    ("Insects", &[]),
    ("Kwama and scribs", &[]),
    ("Dwemer constructs", &[]),
    ("Goblins and trolls", &[]),
    ("Sixth House", &[]),
    ("Other monsters", &[]),
    ("Daedra", &[]),
    ("Undead", &[]),
    ("Humanoids", &[]),
];

/// правила существ по порядку, первое совпадение решает. "^x" — ID начинается с x, "@x" — тип записи,
/// иначе слово (как в matches_terms) в ID или имени файла модели. Набор "" — служебные, ни в каком наборе
const CREATURE_RULES: &[(&str, &[&str])] = &[
    ("", &["^craft_", "^effect_", "^rad_balmora", "^target_", "^mist", "^lilim", "^nephilim"]),
    ("Other monsters", &["^bs_war_sload_beth", "^urnling", "urnling*", "^arena_practice_dummy", "^bs_acd_swordcloud", "^heart_akulakhan"]),
    ("Animals", &["^netch_giant", "*mudcrab*", "mudcrab*", "molec*", "rockcrab*", "^dreugh_land", "*landdreu*"]),
    ("Humanoids", &["^almalexia", "^vivec_god", "^bs_pc_minotaur"]),
    ("Dwemer constructs", &["^dwemer_golem", "^yagrum", "^imperfect"]),
    ("Goblins and trolls", &["^bm_troll"]),
    ("Sixth House", &["^dagoth", "dagoth*", "^ash_", "ashghoul*", "ashzombie*", "ashslave*", "ashvampire*", "^ascended_sleeper", "ascendedsleeper*", "sleeper*", "^corprus", "corprus*", "*_corprus"]),
    ("Undead", &["@undead", "skeleton*", "*skeleton*", "draugr*", "*draugr*", "zombie*", "*zombie*", "^ab_und_", "^abtm_und_", "^bell_ringer", "^sk_dragon_p_ghost", "^dragon_undead", "vamp*", "*vmpst*"]),
    ("Daedra", &["@daedra", "cecaelia*", "^golden saint", "^golden_saint"]),
    ("Humanoids", &["@humanoid"]),
    ("Dwemer constructs", &["*centurion*", "centurion*", "cent*", "sphere*", "steam*"]),
    ("Goblins and trolls", &["gob*", "goblin*", "troll*", "*troll*", "riekling*", "kobold*", "gremlin*"]),
    ("Fish and water creatures", &["*fish*", "*slaufi", "dreugh*", "*dreu*", "ceph*", "cephalopod*", "seacr*", "*prawn", "dolphin*", "sturgeon*", "*sturgeon*"]),
    ("Spiders", &["spider*", "lrgspider", "drid*", "spidr*"]),
    ("Insects", &["bug*", "scorpion*", "beetle*", "*beetle", "shalk*", "*fly", "*fly*", "moth*", "parastylus*", "para*", "nirth*", "muskf*", "orn*", "skrend*", "skyrender*"]),
    ("Kwama and scribs", &["kwama*", "kwa*", "scrib*", "*scrib"]),
    ("Other monsters", &["fabricant*", "*fabricant", "spriggan*", "treant*", "falmer*", "dragon*", "golem*", "*golem", "golmm*", "wisp*", "*wisp", "minotaur*", "mino", "lamia*", "lami*", "ogre*", "giant", "*giant", "werewolf*", "wereboar*", "sload*"]),
    ("Animals", &["@normal"]),
];

/// набор существа по ID, модели и типу записи (normal / daedra / undead / humanoid); None — служебное
pub(super) fn creature_group(id: &str, mesh: &str, kind: &str) -> Option<&'static str> {
    let basename = mesh.rsplit(['\\', '/']).next().unwrap_or_default();
    CREATURE_RULES.iter().find(|(_, rules)| rules.iter().any(|rule| {
        if let Some(prefix) = rule.strip_prefix('^') { id.starts_with(prefix) }
        else if let Some(t) = rule.strip_prefix('@') { kind == t }
        else { matches_terms(id, &[*rule]) || matches_terms(basename, &[*rule]) }
    })).map(|r| r.0).filter(|g| !g.is_empty())
}

const CLOTHING: &[Set] = &[
    ("Common clothing", &["common"]),
    ("Expensive clothing", &["expensive"]),
    ("Extravagant clothing", &["extravagant"]),
    ("Exquisite clothing", &["exquisite"]),
    ("Robes", &["robe", "robes"]),
];
const BOOKS: &[Set] = &[
    ("Scrolls", &["scroll", "scrolls"]),
    ("Notes and letters", &["note", "letter", "parchment"]),
    ("Bound books", &["octavo", "quarto", "folio", "book"]),
];
const MISC: &[Set] = &[
    ("Keys", &["key", "keys"]),
    (
        "Tableware",
        &[
            "plate*", "*plate", "platter*", "*platter", "bowl*", "*bowl", "cup*", "*cup", "pitcher*", "*pitcher",
            "goblet*", "*goblet", "tankard*", "*tankard", "mug*", "*mug", "bottle*", "*bottle", "flask*", "*flask",
            "jug*", "*jug", "vase*", "*vase", "urn", "jar*", "*jar", "spoon*", "*spoon", "fork*", "*fork",
            "knife*", "*knife", "pot", "*pot", "kettle*", "*kettle", "teapot*", "beaker*", "*beaker", "glass",
            "redware", "silverware*", "*silverware", "dish*", "*dish", "tray*", "*tray", "saucer*", "decanter*",
        ],
    ),
    ("Tools", &["tool", "hammer", "pickaxe", "shovel", "shears"]),
];

fn sets(tag: &[u8; 4]) -> &'static [Set] {
    match tag {
        b"CONT" => CONTAINERS,
        b"LIGH" => LIGHTS,
        b"DOOR" => DOORS,
        b"ACTI" => ACTIVATORS,
        b"ARMO" => ARMOR,
        b"WEAP" => WEAPONS,
        b"CREA" => CREATURES,
        b"CLOT" => CLOTHING,
        b"BOOK" => BOOKS,
        b"MISC" => MISC,
        _ => &[],
    }
}

pub(super) fn supported(tag: &[u8; 4]) -> bool {
    !sets(tag).is_empty() || matches!(tag, b"SPEL" | b"ENCH" | b"ALCH" | b"BODY" | b"LEVI")
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct ModelFilter {
    group: usize,
    extra: usize,
    weight: usize,
}

const BODY_TYPES: &[&str] = &["All", "Skin", "Clothing", "Armor"];
const BODY_PARTS: &[&str] = &[
    "All", "Head", "Hair", "Neck", "Chest", "Groin", "Hand", "Wrist", "Forearm", "Upper Arm", "Foot", "Ankle", "Knee",
    "Upper Leg", "Clavicle", "Tail",
];
const WEAPON_KINDS: &[&str] =
    &["All", "Short blade", "Long blade", "Blunt", "Axe", "Spear", "Bow", "Crossbow", "Thrown", "Arrow", "Bolt"];
/// содержимое списков предметов: (название, ключ вида предмета)
const LEVI_KINDS: &[(&str, &str)] = &[
    ("All", ""), ("Weapons", "weapon"), ("Armor", "armor"), ("Clothing", "clothing"), ("Jewelry", "jewelry"),
    ("Potions", "potion"), ("Ingredients", "ingredient"), ("Books", "book"), ("Scrolls", "scroll"),
    ("Misc items", "misc"), ("Tools", "tool"), ("Apparatus", "apparatus"), ("Lights", "light"),
];
const ARMOR_PARTS: &[&str] = &["All", "Helmet", "Cuirass", "Pauldron", "Greaves", "Boots", "Gauntlet", "Bracer", "Shield"];
const ARMOR_WEIGHTS: &[&str] = &["All", "Light armor", "Medium armor", "Heavy armor"];
const CLOTHING_KINDS: &[&str] = &["All", "Shirt", "Pants", "Shoes", "Belt", "Robe", "Gloves", "Skirt"];
const JEWELRY_KINDS: &[&str] = &["All", "Ring", "Amulet"];
const TOOL_KINDS: &[&str] = &["All", "Lockpick", "Probe", "Repair item"];

/// ключ для сравнения: "Upper Arm" -> "upperarm", "Repair item" -> "repair"
fn kind_key(label: &str) -> String {
    match label {
        "Repair item" => "repair".into(),
        _ => label.replace(' ', "").to_ascii_lowercase(),
    }
}

fn levi_subkinds(group: usize) -> &'static [&'static str] {
    match LEVI_KINDS.get(group).map(|k| k.1) {
        Some("weapon") => WEAPON_KINDS,
        Some("armor") => ARMOR_PARTS,
        Some("clothing") => CLOTHING_KINDS,
        Some("jewelry") => JEWELRY_KINDS,
        Some("tool") => TOOL_KINDS,
        _ => &[],
    }
}

fn group_names(tag: &[u8; 4]) -> Vec<&'static str> {
    match tag {
        b"BODY" => BODY_TYPES.to_vec(),
        b"LEVI" => LEVI_KINDS.iter().map(|k| k.0).collect(),
        _ => {
            let catalog = sets(tag);
            if catalog.is_empty() { return vec![]; }
            std::iter::once("All models").chain(catalog.iter().map(|s| s.0)).collect()
        }
    }
}

fn extra_names(tag: &[u8; 4], group: usize) -> &'static [&'static str] {
    match tag {
        b"LIGH" => &["All", "On by default", "Off by default"],
        b"ARMO" => &["All", "Helmet", "Cuirass", "Greaves", "Boots", "Shield", "Pauldron", "Bracer", "Gauntlet"],
        b"CLOT" => &["All", "Ring", "Amulet", "Shirt", "Pants", "Shoes", "Belt", "Robe", "Gloves", "Skirt"],
        b"SPEL" => &["All", "Spell", "Ability", "Blight", "Disease", "Curse", "Power"],
        b"ENCH" => &["All", "Cast Once", "Cast On Strike", "Cast When Used", "Constant Effect"],
        b"ALCH" => &["All", "Bargain", "Cheap", "Standard", "Quality", "Exclusive", "Alcohol", "Other"],
        b"WEAP" => WEAPON_KINDS,
        b"BODY" => BODY_PARTS,
        b"LEVI" => levi_subkinds(group),
        _ => &[],
    }
}

fn weight_names(tag: &[u8; 4], group: usize) -> &'static [&'static str] {
    if tag == b"LEVI" && LEVI_KINDS.get(group).map(|k| k.1) == Some("armor") { ARMOR_WEIGHTS } else { &[] }
}

/// выпадающий список с числом подходящих записей; пустые пункты (кроме первого и выбранного) скрыты
fn count_combo(ui: &mut egui::Ui, id: egui::Id, names: &[&'static str], counts: &[usize], value: &mut usize, height: f32) {
    let label = |i: usize| format!("{} ({})", tl(names[i]), counts.get(i).copied().unwrap_or(0));
    egui::ComboBox::from_id_salt(id).selected_text(label(*value)).height(height).show_ui(ui, |ui| {
        for i in 0..names.len() {
            if i == 0 || i == *value || counts.get(i).copied().unwrap_or(0) > 0 {
                ui.selectable_value(value, i, label(i));
            }
        }
    });
}

impl ModelFilter {
    pub fn controls(ui: &mut egui::Ui, tag: [u8; 4], rows: &[RowData], gen: u64) -> Self {
        let key = ui.id().with(("model_set", tag));
        let mut filter = ui.data(|data| data.get_temp::<Self>(key)).unwrap_or_default();
        let groups = group_names(&tag);
        if filter.group >= groups.len().max(1) { filter = Self::default(); }
        if filter.extra >= extra_names(&tag, filter.group).len().max(1) { filter.extra = 0; }
        if filter.weight >= weight_names(&tag, filter.group).len().max(1) { filter.weight = 0; }
        // числа пересчитываются только при смене данных или выбора
        let counts_key = key.with("counts");
        let stamp = (gen, rows.as_ptr() as usize, rows.len(), filter.group, filter.extra, filter.weight);
        type Counts = std::sync::Arc<[Vec<usize>; 3]>;
        let counts: Counts = match ui.data(|d| d.get_temp::<((u64, usize, usize, usize, usize, usize), Counts)>(counts_key)) {
            Some((st, c)) if st == stamp => c,
            _ => {
                let count = |f: Self| rows.iter().filter(|row| f.matches(&tag, row)).count();
                let c: Counts = std::sync::Arc::new([
                    (0..groups.len()).map(|i| count(Self { group: i, extra: 0, weight: 0 })).collect(),
                    (0..extra_names(&tag, filter.group).len()).map(|i| count(Self { extra: i, ..filter })).collect(),
                    (0..weight_names(&tag, filter.group).len()).map(|i| count(Self { weight: i, ..filter })).collect(),
                ]);
                ui.data_mut(|d| d.insert_temp(counts_key, (stamp, c.clone())));
                c
            }
        };
        let before = filter;
        if !groups.is_empty() {
            ui.label(tl(match &tag { b"BODY" => "Type", b"LEVI" => "Contents", _ => "Static set" }));
            count_combo(ui, key, &groups, &counts[0], &mut filter.group, 480.);
        }
        let kinds = extra_names(&tag, before.group);
        if !kinds.is_empty() {
            if matches!(&tag, b"CLOT" | b"SPEL" | b"ENCH" | b"ALCH") { ui.label(tl("Type")); }
            if &tag == b"BODY" { ui.label(tl("Part")); }
            count_combo(ui, key.with("extra"), kinds, &counts[1], &mut filter.extra, 480.);
        }
        let weights = weight_names(&tag, before.group);
        if !weights.is_empty() {
            ui.label(tl("Weight class"));
            count_combo(ui, key.with("weight"), weights, &counts[2], &mut filter.weight, 200.);
        }
        // у списков уровней подвиды зависят от выбранного содержимого
        if &tag == b"LEVI" && filter.group != before.group { filter.extra = 0; filter.weight = 0; }
        ui.data_mut(|data| data.insert_temp(key, filter));
        filter
    }

    pub fn matches(self, tag: &[u8; 4], row: &RowData) -> bool {
        match tag {
            b"BODY" => {
                let (kind, part) = row.model_type.split_once('|').unwrap_or(("", ""));
                return (self.group == 0 || BODY_TYPES.get(self.group).is_some_and(|t| kind_key(t) == kind))
                    && (self.extra == 0 || BODY_PARTS.get(self.extra).is_some_and(|p| kind_key(p) == part));
            }
            b"LEVI" => return self.levi_matches(&row.model_type),
            _ => {}
        }
        if self.extra != 0 {
            let matches = match tag {
                b"LIGH" => row.light_off == Some(self.extra == 2),
                b"CLOT" => match self.extra {
                    8 => matches!(row.model_type.as_str(), "leftglove" | "rightglove"),
                    n => row.model_type == ["", "ring", "amulet", "shirt", "pants", "shoes", "belt", "robe", "", "skirt"][n],
                },
                b"SPEL" => row.model_type == ["", "spell", "ability", "blight", "disease", "curse", "power"][self.extra],
                b"ENCH" => row.model_type == ["", "castonce", "castonstrike", "castwhenused", "constanteffect"][self.extra],
                b"ALCH" => potion_group(&row.fl[0], &row.fl[5], &row.fl[4]) == self.extra,
                b"ARMO" => row.model_type.contains(
                    ["", "helmet", "cuirass", "greaves", "boots", "shield", "pauldron", "bracer", "gauntlet"][self.extra],
                ),
                b"WEAP" => weapon_kind(&row.model_type) == kind_key(WEAPON_KINDS[self.extra]),
                _ => true,
            };
            if !matches {
                return false;
            }
        }
        let Some((name, terms)) = self.group.checked_sub(1).and_then(|i| sets(tag).get(i)) else {
            return true;
        };
        let by_terms = |terms: &[&str]| matches_terms(&row.fl[0], terms) || matches_terms(&row.fl[5], terms);
        if tag == b"CREA" { return creature_group(&row.fl[0], &row.fl[5], &row.model_type) == Some(*name); }
        match *name {
            "Robes" => row.model_type == "robe",
            "Crafting stations" => craft_station(&row.fl[0], &row.fl[2]),
            "Lights without a model" => row.fl[5].is_empty(),
            "Ore deposits" => [row.fl[0].as_str(), row.fl[5].as_str()].iter().any(|text| {
                text.contains("mine_ore")
                    || matches_terms(
                        text,
                        &["orevein", "ore_vein", "vein", "contain_ore", "mineral_vein"],
                    )
            }),
            // двемерские пауки-центурионы — механизмы, а не пауки
            _ => by_terms(terms),
        }
    }

    /// список подходит, только если в нём (с вложенными списками) нет ничего, кроме выбранного
    fn levi_matches(self, kinds: &str) -> bool {
        let Some(&(_, cat)) = LEVI_KINDS.get(self.group) else { return true };
        if cat.is_empty() { return true; }
        let sub = (self.extra != 0).then(|| levi_subkinds(self.group).get(self.extra).map(|s| kind_key(s))).flatten();
        let weight = ["", "light", "medium", "heavy"].get(self.weight).filter(|w| !w.is_empty());
        !kinds.is_empty() && kinds.split(';').all(|kind| {
            let mut parts = kind.split('|');
            parts.next() == Some(cat)
                && sub.as_deref().is_none_or(|s| parts.next() == Some(s))
                && weight.is_none_or(|w| kind.rsplit('|').next() == Some(*w))
        })
    }
}

/// тип оружия из записи ("longbladetwoclose") -> вид набора ("longblade")
fn weapon_kind(weapon_type: &str) -> &'static str {
    let t = weapon_type.to_ascii_lowercase();
    ["shortblade", "longblade", "blunt", "axe", "spear", "crossbow", "bow", "thrown", "arrow", "bolt"]
        .into_iter().find(|k| t.contains(k)).unwrap_or("")
}

/// базовые веса частей брони и границы лёгкой/средней (GMST iHelmWeight… и fLightMaxMod / fMedMaxMod)
pub(super) struct ArmorWeights { pub base: [f32; 7], pub light: f32, pub medium: f32 }

impl Default for ArmorWeights {
    fn default() -> Self { Self { base: [5., 30., 10., 15., 20., 5., 15.], light: 0.6, medium: 0.9 } }
}

/// GMST, задающие классы брони, в порядке ArmorWeights::base
pub(super) const ARMOR_WEIGHT_GMSTS: [&str; 7] =
    ["iHelmWeight", "iCuirassWeight", "iPauldronWeight", "iGreavesWeight", "iBootsWeight", "iGauntletWeight", "iShieldWeight"];

fn le_i32(d: &[u8], at: usize) -> Option<i32> { d.get(at..at + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
fn le_f32(d: &[u8], at: usize) -> Option<f32> { d.get(at..at + 4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])) }

/// вид предмета для фильтра списков уровней: "weapon|longblade", "armor|helmet|heavy", "jewelry|ring"…
pub(super) fn item_kind(tag: &[u8; 4], subs: &[(&[u8], &[u8])], weights: &ArmorWeights) -> Option<String> {
    let sub = |name: &[u8]| subs.iter().find(|(t, _)| *t == name).map(|(_, d)| *d);
    Some(match tag {
        b"WEAP" => {
            let kind = sub(b"WPDT").and_then(|d| d.get(8..10)).map(|b| u16::from_le_bytes([b[0], b[1]]))?;
            let name = ["shortblade", "longblade", "longblade", "blunt", "blunt", "blunt", "spear", "axe", "axe", "bow",
                "crossbow", "thrown", "arrow", "bolt"].get(kind as usize)?;
            format!("weapon|{name}")
        }
        b"ARMO" => {
            let d = sub(b"AODT")?;
            let (kind, weight) = (le_i32(d, 0)?, le_f32(d, 4)?);
            let (part, base) = match kind {
                0 => ("helmet", 0), 1 => ("cuirass", 1), 2 | 3 => ("pauldron", 2), 4 => ("greaves", 3), 5 => ("boots", 4),
                6 | 7 => ("gauntlet", 5), 8 => ("shield", 6), 9 | 10 => ("bracer", 5), _ => return None,
            };
            let base = weights.base[base];
            let class = if weight <= base * weights.light { "light" } else if weight <= base * weights.medium { "medium" } else { "heavy" };
            format!("armor|{part}|{class}")
        }
        b"CLOT" => {
            let kind = le_i32(sub(b"CTDT")?, 0)?;
            match kind {
                8 => "jewelry|ring".into(),
                9 => "jewelry|amulet".into(),
                _ => format!("clothing|{}", ["pants", "shoes", "shirt", "belt", "robe", "gloves", "gloves", "skirt"].get(kind as usize)?),
            }
        }
        b"BOOK" => if sub(b"BKDT").and_then(|d| le_i32(d, 8)).unwrap_or(0) != 0 { "scroll".into() } else { "book".into() },
        b"ALCH" => "potion".into(),
        b"INGR" => "ingredient".into(),
        b"MISC" => "misc".into(),
        b"LOCK" => "tool|lockpick".into(),
        b"PROB" => "tool|probe".into(),
        b"REPA" => "tool|repair".into(),
        b"APPA" => "apparatus".into(),
        b"LIGH" => "light".into(),
        _ => return None,
    })
}

pub(super) fn matches_terms(text: &str, terms: &[&str]) -> bool {
    terms.iter().any(|term| {
        // "слово*" — только начало слова: дальше могут идти буквы
        // "*слово" — конец слова: перед ним могут идти буквы
        let (term, prefix) = match term.strip_suffix('*') { Some(t) => (t, true), None => (*term, false) };
        let (term, suffix) = match term.strip_prefix('*') { Some(t) => (t, true), None => (term, false) };
        text.match_indices(term).any(|(start, _)| {
            let end = start + term.len();
            let before = text.as_bytes().get(start.wrapping_sub(1));
            let after = text.as_bytes().get(end);
            (suffix || before.is_none_or(|b| !b.is_ascii_alphanumeric()))
                && (prefix || after.is_none_or(|b| !b.is_ascii_alphabetic()))
        })
    })
}

// Station scripts and fixed bellows from the MWSE/OpenMW aL Craft recipe tables.
fn craft_station(id: &str, script: &str) -> bool {
    matches!(
        script,
        "al_craftanvil"
            | "al_craftforge"
            | "al_crafttanning"
            | "al_craftworkbench"
            | "al_craftloom"
            | "al_craftjewerly"
            | "al_craftcauldron"
            | "al_craftwell"
            | "colonyfactor1_well"
            | "fortdisablescript_well"
            | "strong3_well"
    ) || matches!(
        id,
        "furn_de_bellows_01" | "ex_imp_bellows" | "ab_furn_bellowsleft" | "ab_furn_bellowsright"
    )
}

#[test]
fn model_set_terms_and_craft_use_deliberate_matches() {
    assert!(craft_station("custom_station", "al_craftworkbench"));
    assert!(craft_station("ex_imp_bellows", ""));
    assert!(!craft_station("furn_workbench", "unrelated"));
    assert!(matches_terms(r"mfr\x\contain_ore02.nif", &["ore"]));
    assert!(!matches_terms(r"mfr\x\cavern_spore00.nif", &["ore"]));
}


fn potion_group(id: &str, mesh: &str, icon: &str) -> usize {
    const ALCOHOL: &[&str] = &["brandy", "liquor", "brew", "whiskey", "whisky", "wine", "ale", "mead",
        "beer", "sujamma", "shein", "mazte", "greef", "flin", "vodka", "rum", "musa", "sillapi", "yamuz"];
    let known_drink = ["dri_", "potion_", "drink_"].iter().any(|prefix| id.contains(prefix));
    if matches_terms(mesh, ALCOHOL) || matches_terms(id, ALCOHOL)
        || known_drink && ["brandy", "sujamma", "shein", "mazte", "greef", "flin"].iter().any(|name| id.ends_with(name))
    {
        return 6;
    }
    // Standard potion and poison IDs encode quality even when a replacer changes the assets.
    if id.starts_with("p_") || id.starts_with("ps_") {
        if let Some((_, suffix)) = id.rsplit_once('_') {
            match suffix {
                "b" => return 1,
                "c" => return 2,
                "s" => return 3,
                "q" => return 4,
                "e" => return 5,
                _ => {}
            }
        }
    }
    let tiers = ["bargain", "cheap", "standard", "quality", "exclusive"];
    tiers.iter().position(|term| [mesh, icon, id].iter().any(|text| matches_terms(text, &[*term])))
        .map_or(7, |index| index + 1)
}

#[test]
fn potion_filters_distinguish_quality_drinks_and_miscellaneous() {
    for (index, suffix) in ["b", "c", "s", "q", "e"].iter().enumerate() {
        assert_eq!(potion_group(&format!("p_reflection_{suffix}"), "", ""), index + 1);
    }
    assert_eq!(potion_group("custom", "mfr/m/exclusive_68.nif", ""), 5);
    assert_eq!(potion_group("custom", "", "mfr/m/exclusive_68.dds"), 5);
    assert_eq!(potion_group("bs_alc_poti_a_s_mw_an", "d_alc_poti_as.nif", ""), 7);
    assert_eq!(potion_group("p_sujamma", "potion_local_liquor_01.nif", ""), 6);
    assert_eq!(potion_group("ab_alc_healbandage01", "dr_heal_bandage_01.nif", ""), 7);
}

#[test]
#[ignore = "requires the installed MFR master"]
fn potion_filters_include_mfr_base_potions() {
    let mut app = super::audit_tests::app();
    app.files = vec![mfrcs::core::PluginFile::open("../../../Data Files/Morrowind.esm", Some("windows-1251")).unwrap()];
    app.active = None;
    app.rebuild();
    app.ensure_rows(*b"ALCH");
    let rows = &app.rows[b"ALCH"];
    for (suffix, extra) in [("b", 1), ("c", 2), ("s", 3), ("q", 4), ("e", 5)] {
        let id = format!("p_reflection_{suffix}");
        let row = rows.iter().find(|row| row.fl[0] == id).unwrap();
        assert!(ModelFilter { group: 0, extra, weight: 0 }.matches(b"ALCH", row), "{id}");
        assert!(!ModelFilter { group: 0, extra: 7, weight: 0 }.matches(b"ALCH", row), "{id}");
    }
}

#[test]
fn model_sets_know_oaab_and_tamriel_data_names() {
    assert!(matches_terms("ab_furn_deshelf_01", FURNITURE[1].1));
    assert!(matches_terms("t_mwde_furnm_cb1", FURNITURE[1].1));
    assert!(matches_terms("t_cyrimp_furnr_ch1g300", FURNITURE[2].1));
    assert!(matches_terms("t_de_sethla_x_door_01", DOORS[0].1));
    assert!(matches_terms("t_dwe_dngruin_door_01", DOORS[4].1));
    assert!(!matches_terms("t_de_sethla_x_door_01", DOORS[1].1));
    assert!(!matches_terms("furn_dead_body", FURNITURE[1].1) || matches_terms("furn_dead_body", &["furn_de*"]));
}

#[cfg(test)]
fn test_row(id: &str, mesh: &str, model_type: &str) -> RowData {
    let mut fl: [String; 10] = Default::default();
    fl[0] = id.into();
    fl[5] = mesh.into();
    RowData { fi: 0, ri: 0, cells: vec![], hay: String::new(), modified: false, deleted: false, fo: fl.clone(), fl, light_off: None, model_type: model_type.into() }
}

#[cfg(test)]
fn set_index(tag: &[u8; 4], name: &str) -> usize {
    sets(tag).iter().position(|s| s.0 == name).unwrap() + 1
}

#[test]
fn misc_tableware_takes_glued_names_and_decorations_are_gone() {
    let tableware = ModelFilter { group: set_index(b"MISC", "Tableware"), ..Default::default() };
    for id in ["t_he_clayvase_02", "misc_com_wood_spoon_01", "ab_misc_woodbowl_01", "misc_de_goblet_01", "t_imp_silverwarevase_01"] {
        assert!(tableware.matches(b"MISC", &test_row(id, "", "")), "{id}");
    }
    assert!(!tableware.matches(b"MISC", &test_row("misc_dwrv_gear00", "", "")));
    assert!(!MISC.iter().any(|s| s.0 == "Decorations"));
    assert!(!WEAPONS.iter().any(|s| s.0 == "Netch leather"));
}

#[test]
fn creature_sets_use_type_and_names() {
    let f = |name| ModelFilter { group: set_index(b"CREA", name), ..Default::default() };
    let m = |name, id: &str, mesh: &str, kind: &str| f(name).matches(b"CREA", &test_row(id, mesh, kind));
    assert!(m("Fish and water creatures", "slaughterfish_small", "r\\slaughterfish.nif", "normal"));
    assert!(m("Fish and water creatures", "t_cyr_fau_fishcrys_01", "", "normal"));
    assert!(m("Spiders", "t_glb_fau_lrgspider_01", "", "normal"));
    assert!(!m("Spiders", "centurion_spider", "r\\g_centurionspider.nif", "normal"));
    assert!(m("Dwemer constructs", "centurion_spider", "r\\g_centurionspider.nif", "normal"));
    assert!(m("Kwama and scribs", "kwama forager", "r\\kwama forager.nif", "normal"));
    assert!(m("Insects", "t_mw_fau_beetlebr_01", "", "normal"));
    assert!(m("Goblins and trolls", "goblin_grunt", "r\\goblin01.nif", "normal"));
    assert!(m("Daedra", "dremora", "r\\dremora.nif", "daedra"));
    assert!(m("Undead", "skeleton", "r\\skeleton.nif", "undead"));
    assert!(m("Sixth House", "ash_ghoul", "r\\ashghoul.nif", "humanoid"));
    // правки Эла: служебные ни в каком наборе, исключения по ID
    let g = |id: &str, mesh: &str, kind: &str| creature_group(id, mesh, kind);
    for id in ["craft_cauldron", "effect_illusion", "mist", "lilim", "nephilim", "rad_balmora", "target_mannequin", "target_gmb_a"] {
        assert_eq!(g(id, "", "normal"), None, "{id}");
    }
    assert_eq!(g("almalexia", "r\\almelexia.nif", "normal"), Some("Humanoids"));
    assert_eq!(g("vivec_god", "", "normal"), Some("Humanoids"));
    assert_eq!(g("bs_pc_minotaur_01", "", "normal"), Some("Humanoids"));
    assert_eq!(g("yagrum bagarn", "", "normal"), Some("Dwemer constructs"));
    assert_eq!(g("dwemer_golem_giant", "", "normal"), Some("Dwemer constructs"));
    assert_eq!(g("arena_practice_dummy", "", "normal"), Some("Other monsters"));
    assert_eq!(g("bs_acd_swordcloud", "", "normal"), Some("Other monsters"));
    assert_eq!(g("bs_war_sload_beth", "", "undead"), Some("Other monsters"));
    assert_eq!(g("urnling_01", "", "undead"), Some("Other monsters"));
    assert_eq!(g("cecaelia", "mfr\\r\\cecaelia.nif", "normal"), Some("Daedra"));
    assert_eq!(g("golden saint_staada", "r\\golden saint.nif", "normal"), Some("Daedra"));
    assert_eq!(g("bs_skeleton_knight_kill", "", "normal"), Some("Undead"));
    assert_eq!(g("draugr01_dn", "r\\cr_draugr.nif", "normal"), Some("Undead"));
    assert_eq!(g("ab_und_bonerat", "mfr\\r\\bonerat.nif", "normal"), Some("Undead"));
    assert_eq!(g("skeleton_trollbone", "", "normal"), Some("Undead"));
    assert_eq!(g("zombie_dragonscale", "", "normal"), Some("Undead"));
    assert_eq!(g("sk_dragon_p_ghost", "", "normal"), Some("Undead"));
    assert_eq!(g("abtm_und_vampstalk", "", "humanoid"), Some("Undead"));
    assert_eq!(g("bell_ringer", "", "humanoid"), Some("Undead"));
    assert_eq!(g("bm_troll", "", "humanoid"), Some("Goblins and trolls"));
    assert_eq!(g("corprus_stalker", "", "humanoid"), Some("Sixth House"));
    assert_eq!(g("dagoth araynys", "", "humanoid"), Some("Sixth House"));
    assert_eq!(g("ascended_sleeper", "", "humanoid"), Some("Sixth House"));
    assert_eq!(g("netch_giant_unique", "r\\netch_bull.nif", "normal"), Some("Animals"));
    assert_eq!(g("dreugh_land", "", "normal"), Some("Animals"));
    assert_eq!(g("mudcrab", "r\\mudcrab.nif", "normal"), Some("Animals"));
    assert_eq!(g("rockcrab", "", "normal"), Some("Animals"));
    assert_eq!(g("dreugh", "r\\dreugh.nif", "normal"), Some("Fish and water creatures"));
    assert_eq!(g("heart_akulakhan", "", "normal"), Some("Other monsters"));
    assert!(m("Animals", "guar", "r\\guar.nif", "normal"));
    assert!(!m("Animals", "slaughterfish_small", "r\\slaughterfish.nif", "normal"));
    assert!(!m("Animals", "dremora", "r\\dremora.nif", "daedra"));
}

#[test]
fn body_parts_filter_by_type_and_part() {
    let row = test_row("a_adamantium_cl_pauldron", "", "armor|clavicle");
    let f = |group, extra| ModelFilter { group, extra, weight: 0 }.matches(b"BODY", &row);
    assert!(f(0, 0) && f(3, 0) && f(3, 14) && f(0, 14));
    assert!(!f(1, 0) && !f(3, 9));
    assert!(ModelFilter { group: 0, extra: 9, weight: 0 }.matches(b"BODY", &test_row("b_n_dark elf_m_upper arm", "", "skin|upperarm")));
}

#[test]
fn leveled_item_filter_shows_only_pure_lists() {
    let cat = |name: &str| LEVI_KINDS.iter().position(|k| k.0 == name).unwrap();
    let (weapons, armor, jewelry) = (cat("Weapons"), cat("Armor"), cat("Jewelry"));
    let long = WEAPON_KINDS.iter().position(|k| *k == "Long blade").unwrap();
    let f = |group, extra, weight| move |kinds: &str| ModelFilter { group, extra, weight }.levi_matches(kinds);
    assert!(f(weapons, long, 0)("weapon|longblade"));
    assert!(!f(weapons, long, 0)("weapon|longblade;weapon|shortblade"));
    assert!(f(weapons, 0, 0)("weapon|longblade;weapon|shortblade"));
    assert!(!f(weapons, 0, 0)("weapon|longblade;?"));
    assert!(!f(weapons, 0, 0)(""));
    assert!(f(armor, 1, 3)("armor|helmet|heavy"));
    assert!(!f(armor, 1, 3)("armor|helmet|heavy;armor|helmet|light"));
    assert!(f(armor, 0, 2)("armor|cuirass|medium;armor|boots|medium"));
    assert!(f(jewelry, 1, 0)("jewelry|ring"));
    assert!(!f(jewelry, 1, 0)("jewelry|ring;jewelry|amulet"));
    assert!(f(0, 0, 0)("anything"));
}

#[test]
fn item_kinds_come_from_record_data() {
    let w = ArmorWeights::default();
    let mut wpdt = vec![0u8; 32];
    wpdt[8] = 2; // LongBladeTwoClose
    assert_eq!(item_kind(b"WEAP", &[(b"WPDT", &wpdt)], &w).as_deref(), Some("weapon|longblade"));
    let aodt = |kind: i32, weight: f32| { let mut d = kind.to_le_bytes().to_vec(); d.extend(weight.to_le_bytes()); d.extend([0; 16]); d };
    assert_eq!(item_kind(b"ARMO", &[(b"AODT", &aodt(0, 3.0))], &w).as_deref(), Some("armor|helmet|light"));
    assert_eq!(item_kind(b"ARMO", &[(b"AODT", &aodt(1, 27.0))], &w).as_deref(), Some("armor|cuirass|medium"));
    assert_eq!(item_kind(b"ARMO", &[(b"AODT", &aodt(10, 9.0))], &w).as_deref(), Some("armor|bracer|heavy"));
    assert_eq!(item_kind(b"CLOT", &[(b"CTDT", &8i32.to_le_bytes())], &w).as_deref(), Some("jewelry|ring"));
    assert_eq!(item_kind(b"CLOT", &[(b"CTDT", &6i32.to_le_bytes())], &w).as_deref(), Some("clothing|gloves"));
    let mut bkdt = vec![0u8; 20];
    bkdt[8] = 1;
    assert_eq!(item_kind(b"BOOK", &[(b"BKDT", &bkdt)], &w).as_deref(), Some("scroll"));
    assert_eq!(item_kind(b"REPA", &[], &w).as_deref(), Some("tool|repair"));
}
