//! Builds the inventory dump (character, mercenary, shared stash) from parsed saves.

use crate::describe::{describe, merge, mods_to_stats, RawStat};
use crate::names;
use crate::tables::{BaseItem, BaseKind, GameData};
use d2s::{
    BodyLocation, CharacterFlags, D2Save, D2StashSave, Item, ItemFlags, ItemMode, ItemQuality, QualityData, QuestFlags,
    QuestsDifficulty, StashTabType, StatId, StorePage,
};
use serde::Serialize;
use std::fmt::Write;

fn is_zero(v: &i64) -> bool {
    *v == 0
}

#[derive(Serialize)]
pub struct StatOut {
    pub id: u16,
    pub name: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub param: i64,
    pub value: i64,
}

#[derive(Serialize, Default, Clone)]
pub struct Location {
    /// equipped | belt | inventory | cube | stash | shared_stash | socket | cursor | mercenary | corpse | golem
    pub container: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<u8>,
}

#[derive(Serialize)]
pub struct SetBonus {
    pub items_required: usize,
    pub properties: Vec<String>,
    /// Stats behind `properties`.
    pub stats: Vec<StatOut>,
}

#[derive(Serialize, Default)]
pub struct ItemOut {
    pub name: String,
    pub base_name: String,
    pub code: String,
    /// Inventory icon: a key below `icons/` in the extracted game files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(rename = "type")]
    pub item_type: String,
    pub quality: String,
    pub location: Location,
    pub size: [u8; 2],
    /// Absent for simple items (potions, gems, runes…), which have no item level.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_level: Option<u8>,
    pub identified: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ethereal: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runeword: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<i64>,
    /// Defense as shown in game (base roll with the item's own defense bonuses applied).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub defense: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_defense: Option<i64>,
    /// Weapon damage `[min, max]` with the item's own damage bonuses applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one_hand_damage: Option<[i64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_hand_damage: Option<[i64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub throw_damage: Option<[i64; 2]>,
    /// `[current, maximum]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub durability: Option<[i64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sockets: Option<usize>,
    #[serde(skip_serializing_if = "is_zero")]
    pub required_level: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub required_strength: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub required_dexterity: i64,
    /// Tooltip lines for the item including everything socketed into it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub set_bonuses: Vec<SetBonus>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub socketed: Vec<ItemOut>,
    /// Effective stats behind `properties` (own + runeword + socketed items).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stats: Vec<StatOut>,
}

#[derive(Serialize)]
pub struct SkillOut {
    pub id: u16,
    pub name: String,
    pub level: u8,
}

#[derive(Serialize)]
pub struct CharacterOut {
    pub name: String,
    pub class: String,
    /// Class code as the tables spell it (ama, sor, nec, pal, bar, dru, ass, war).
    pub class_code: String,
    pub level: u32,
    pub game_version: String,
    pub hardcore: bool,
    pub experience: i64,
    pub strength: i64,
    pub dexterity: i64,
    pub vitality: i64,
    pub energy: i64,
    pub base_life: i64,
    pub base_mana: i64,
    pub base_stamina: i64,
    pub unspent_stat_points: i64,
    pub unspent_skill_points: i64,
    pub gold: i64,
    pub stash_gold: i64,
    /// 1 or 2: which weapon set (I / II) is currently in hand.
    pub active_weapon_set: u32,
    pub skills: Vec<SkillOut>,
}

#[derive(Serialize)]
pub struct MercOut {
    pub name: String,
    #[serde(rename = "type")]
    pub merc_type: String,
    pub dead: bool,
    pub experience: u32,
    pub items: Vec<ItemOut>,
}

#[derive(Serialize)]
pub struct TabOut {
    pub tab: usize,
    /// normal | materials
    pub kind: String,
    pub items: Vec<ItemOut>,
}

#[derive(Serialize)]
pub struct SharedStashOut {
    pub file: String,
    pub gold: u64,
    pub tabs: Vec<TabOut>,
}

#[derive(Serialize)]
pub struct QuestOut {
    pub act: u8,
    /// English name: a stable id.
    pub quest: &'static str,
    /// Name in the dump's language.
    pub name: String,
    /// done | reward_pending | started | not_started
    pub status: &'static str,
    /// What the quest gives, for the quests with a lasting reward.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reward: Option<&'static str>,
}

#[derive(Serialize)]
pub struct DifficultyQuests {
    /// normal | nightmare | hell
    pub difficulty: &'static str,
    pub quests: Vec<QuestOut>,
    /// Akara's stat/skill reset: used | available | not_earned
    pub respec: &'static str,
}

/// A reward the character can still collect.
#[derive(Serialize)]
pub struct OpenReward {
    pub difficulty: &'static str,
    /// English name: a stable id.
    pub quest: &'static str,
    /// Name in the dump's language.
    pub name: String,
    pub reward: &'static str,
    /// What the reward is, for pages that word it themselves:
    /// skill_point | skill_points_2 | stat_points | life | imbue | personalize | socket | hellforge | runes | resistances.
    pub reward_id: &'static str,
    /// reward_pending (quest done, reward not taken) | not_done
    pub status: &'static str,
}

/// Permanent quest rewards, summed over the difficulties.
#[derive(Serialize, Default)]
pub struct QuestRewards {
    /// All-resistance bonus from the Scrolls of Resistance already read (Prison of Ice).
    pub resist_all: i64,
    /// Scrolls of Resistance earned but still unread in the character's items.
    pub unread_resist_scrolls: i64,
    pub skill_points_earned: i64,
    pub skill_points_left: i64,
    pub stat_points_earned: i64,
    pub stat_points_left: i64,
    pub open: Vec<OpenReward>,
}

#[derive(Serialize)]
pub struct QuestsOut {
    pub difficulties: Vec<DifficultyQuests>,
    pub rewards: QuestRewards,
}

fn quest_status(flags: QuestFlags) -> &'static str {
    if flags.contains(QuestFlags::REWARD_GRANTED) {
        "done"
    } else if flags.contains(QuestFlags::REWARD_PENDING) {
        "reward_pending"
    } else if !flags.is_empty() {
        "started"
    } else {
        "not_started"
    }
}

/// String key of a quest's name in the game's string tables (`qstsa<act>q<n>`).
fn quest_key(quest: &str) -> Option<&'static str> {
    Some(match quest {
        "Den of Evil" => "qstsa1q1",
        "Sisters' Burial Grounds" => "qstsa1q2",
        "Tools of the Trade" => "qstsa1q3",
        "The Search for Cain" => "qstsa1q4",
        "The Forgotten Tower" => "qstsa1q5",
        "Sisters to the Slaughter" => "qstsa1q6",
        "Radament's Lair" => "qstsa2q1",
        "The Horadric Staff" => "qstsa2q2",
        "Tainted Sun" => "qstsa2q3",
        "Arcane Sanctuary" => "qstsa2q4",
        "The Summoner" => "qstsa2q5",
        "The Seven Tombs" => "qstsa2q6",
        "Lam Esen's Tome" => "qstsa3q1",
        "Khalim's Will" => "qstsa3q2",
        "Blade of the Old Religion" => "qstsa3q3",
        "The Golden Bird" => "qstsa3q4",
        "The Blackened Temple" => "qstsa3q5",
        "The Guardian" => "qstsa3q6",
        "The Fallen Angel" => "qstsa4q1",
        "Terror's End" => "qstsa4q2",
        "Hell's Forge" => "qstsa4q3",
        "Siege on Harrogath" => "qstsa5q1",
        "Rescue on Mount Arreat" => "qstsa5q2",
        "Prison of Ice" => "qstsa5q3",
        "Betrayal of Harrogath" => "qstsa5q4",
        "Rite of Passage" => "qstsa5q5",
        "Eve of Destruction" => "qstsa5q6",
        _ => return None,
    })
}

fn reward_id(reward: &str) -> &'static str {
    match reward {
        "+1 skill point" => "skill_point",
        "+2 skill points" => "skill_points_2",
        "+5 stat points" => "stat_points",
        "+20 life (potion)" => "life",
        "imbue an item (Charsi)" => "imbue",
        "personalize an item (Anya)" => "personalize",
        "socket an item (Larzuk)" => "socket",
        "a rune and gems" => "hellforge",
        "Ral, Ort and Tal runes" => "runes",
        _ => "resistances",
    }
}

fn quests_out(data: &GameData, save: &D2Save, unread_scrolls: i64) -> QuestsOut {
    let name_of = |quest: &str| quest_key(quest).and_then(|k| data.text_opt(k)).map(String::from).unwrap_or_else(|| quest.to_string());
    const SKILL: &str = "+1 skill point";
    let mut rewards = QuestRewards::default();
    let mut difficulties = Vec::new();
    for (difficulty, q) in [("normal", &save.quests.normal), ("nightmare", &save.quests.nightmare), ("hell", &save.quests.hell)] {
        let q: &QuestsDifficulty = q;
        let list: [(u8, &'static str, QuestFlags, Option<&'static str>); 27] = [
            (1, "Den of Evil", q.act1.den_of_evil, Some(SKILL)),
            (1, "Sisters' Burial Grounds", q.act1.sisters_burial_grounds, None),
            (1, "The Search for Cain", q.act1.the_search_for_cain, None),
            (1, "The Forgotten Tower", q.act1.the_forgotten_tower, None),
            (1, "Tools of the Trade", q.act1.tools_of_the_trade, Some("imbue an item (Charsi)")),
            (1, "Sisters to the Slaughter", q.act1.sisters_to_the_slaughter, None),
            (2, "Radament's Lair", q.act2.radaments_lair, Some(SKILL)),
            (2, "The Horadric Staff", q.act2.the_horadric_staff, None),
            (2, "Tainted Sun", q.act2.tainted_sun, None),
            (2, "Arcane Sanctuary", q.act2.arcane_sanctuary, None),
            (2, "The Summoner", q.act2.the_summoner, None),
            (2, "The Seven Tombs", q.act2.the_seven_tombs, None),
            (3, "The Golden Bird", q.act3.the_golden_bird, Some("+20 life (potion)")),
            (3, "Blade of the Old Religion", q.act3.blade_of_the_old_religion, None),
            (3, "Khalim's Will", q.act3.khalims_will, None),
            (3, "Lam Esen's Tome", q.act3.lam_esens_tome, Some("+5 stat points")),
            (3, "The Blackened Temple", q.act3.the_blackened_temple, None),
            (3, "The Guardian", q.act3.the_guardian, None),
            (4, "The Fallen Angel", q.act4.the_fallen_angel, Some("+2 skill points")),
            (4, "Hell's Forge", q.act4.hellforge, Some("a rune and gems")),
            (4, "Terror's End", q.act4.terrors_end, None),
            (5, "Siege on Harrogath", q.act5.siege_on_harrogath, Some("socket an item (Larzuk)")),
            (5, "Rescue on Mount Arreat", q.act5.rescue_on_mount_arreat, Some("Ral, Ort and Tal runes")),
            (5, "Prison of Ice", q.act5.prison_of_ice, Some("+10 all resistances (scroll)")),
            (5, "Betrayal of Harrogath", q.act5.betrayal_of_harrogath, Some("personalize an item (Anya)")),
            (5, "Rite of Passage", q.act5.rite_of_passage, None),
            (5, "Eve of Destruction", q.act5.eve_of_destruction, None),
        ];
        let mut quests = Vec::new();
        for (act, quest, flags, reward) in list {
            let status = quest_status(flags);
            let done = status == "done";
            match quest {
                "Den of Evil" | "Radament's Lair" => *if done { &mut rewards.skill_points_earned } else { &mut rewards.skill_points_left } += 1,
                "The Fallen Angel" => *if done { &mut rewards.skill_points_earned } else { &mut rewards.skill_points_left } += 2,
                "Lam Esen's Tome" => *if done { &mut rewards.stat_points_earned } else { &mut rewards.stat_points_left } += 5,
                "Prison of Ice" if done => rewards.resist_all += 10,
                _ => {}
            }
            if let (Some(reward), false) = (reward, done) {
                rewards.open.push(OpenReward { difficulty, quest, name: name_of(quest), reward, reward_id: reward_id(reward), status: if status == "reward_pending" { status } else { "not_done" } });
            }
            quests.push(QuestOut { act, quest, name: name_of(quest), status, reward });
        }
        let respec = match quest_status(q.act5.akara_respec) {
            "done" => "used",
            "reward_pending" => "available",
            _ => "not_earned",
        };
        difficulties.push(DifficultyQuests { difficulty, quests, respec });
    }
    // A scroll still lying around has not been read yet.
    rewards.unread_resist_scrolls = unread_scrolls.min(rewards.resist_all / 10);
    rewards.resist_all -= rewards.unread_resist_scrolls * 10;
    QuestsOut { difficulties, rewards }
}

#[derive(Serialize)]
pub struct Dump {
    pub save_file: String,
    pub save_version: u32,
    pub character: CharacterOut,
    pub quests: QuestsOut,
    pub equipped: Vec<ItemOut>,
    pub belt: Vec<ItemOut>,
    pub inventory: Vec<ItemOut>,
    pub cube: Vec<ItemOut>,
    pub stash: Vec<ItemOut>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other: Vec<ItemOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mercenary: Option<MercOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_stash: Option<SharedStashOut>,
}

fn slot_name(loc: BodyLocation) -> String {
    match loc {
        BodyLocation::Head => "head".into(),
        BodyLocation::Neck => "amulet".into(),
        BodyLocation::Torso => "body".into(),
        BodyLocation::RightArm => "right_hand".into(),
        BodyLocation::LeftArm => "left_hand".into(),
        BodyLocation::RightRing => "right_ring".into(),
        BodyLocation::LeftRing => "left_ring".into(),
        BodyLocation::Belt => "belt".into(),
        BodyLocation::Feet => "boots".into(),
        BodyLocation::Gloves => "gloves".into(),
        BodyLocation::RightHand => "swap_right_hand".into(),
        BodyLocation::LeftHand => "swap_left_hand".into(),
        other => format!("slot_{}", other.to_raw()),
    }
}

const SLOT_ORDER: &[&str] = &[
    "head", "amulet", "body", "right_hand", "left_hand", "swap_right_hand", "swap_left_hand", "gloves", "right_ring",
    "left_ring", "belt", "boots",
];

pub struct Builder<'a> {
    pub data: &'a GameData,
    pub char_level: u32,
}

impl Builder<'_> {
    fn raw(&self, stats: &[d2s::Stat]) -> Vec<RawStat> {
        stats
            .iter()
            .map(|s| RawStat {
                id: s.id.0,
                param: s.layer as i64,
                value: s.value >> self.data.stats.get(&s.id.0).map_or(0, |d| d.val_shift),
            })
            .collect()
    }

    fn stat(&self, stats: &[RawStat], name: &str) -> i64 {
        let Some(id) = self.data.stat_id(name) else { return 0 };
        stats.iter().filter(|s| s.id == id).map(|s| s.value).sum()
    }

    /// Location of an item stored on a character (or mercenary).
    fn location(&self, item: &Item) -> Location {
        let p = &item.position;
        let grid = |container: &str| Location { container: container.into(), x: Some(p.inv_x), y: Some(p.inv_y), ..Default::default() };
        match p.mode {
            ItemMode::Equipped => Location { container: "equipped".into(), slot: Some(slot_name(p.body_location)), ..Default::default() },
            ItemMode::InBelt => Location { container: "belt".into(), x: Some(p.inv_x % 4), y: Some(p.inv_x / 4), ..Default::default() },
            ItemMode::OnCursor => Location { container: "cursor".into(), ..Default::default() },
            ItemMode::Socketed => Location { container: "socket".into(), x: Some(p.inv_x), ..Default::default() },
            ItemMode::Stored => match p.store_page {
                StorePage::Inventory => grid("inventory"),
                StorePage::Cube => grid("cube"),
                StorePage::Stash => grid("stash"),
                other => grid(&format!("page_{}", other.to_raw())),
            },
            other => Location { container: format!("mode_{}", other.to_raw()), ..Default::default() },
        }
    }

    fn rare_name(&self, prefix: u8, suffix: u8) -> String {
        let d = self.data;
        // Ids 1..=155 are rare suffixes, 156.. are rare prefixes.
        let first = (prefix as usize).checked_sub(156).and_then(|i| d.rare_prefixes.get(i));
        let second = (suffix as usize).checked_sub(1).and_then(|i| d.rare_suffixes.get(i));
        if first.is_none() && second.is_none() {
            return String::new();
        }
        let (first, second) = (first.map(|k| d.raw(k)), second.map(|k| d.raw(k)));
        names::compose(&self.format("RareFormat", "%0 %1"), &[first.as_deref(), second.as_deref()])
    }

    /// A name format from the game's strings ([`names::compose`]), or the English one when missing.
    fn format(&self, key: &str, english: &str) -> String {
        if self.data.text_opt(key).is_some() { self.data.raw(key) } else { english.to_string() }
    }

    /// Display name plus the level requirement contributed by the name-giving affixes.
    fn name(&self, item: &Item, base_name: &str, out: &mut ItemOut) -> i64 {
        let d = self.data;
        let mut level_req = 0;
        let mut name = base_name.to_string();
        // The base name as the game has it, with its grammatical gender, for the affixes to agree with.
        let base_raw = d.items.get(&item.code_string()).map_or_else(|| base_name.to_string(), |b| d.raw(&b.name_key));
        let base_raw = Some(base_raw.as_str());
        if item.flags.contains(ItemFlags::IS_EAR) {
            out.name = format!("{} (level {})", sprintf_ear(&item.ear_name, base_name), item.ear_level);
            return 0;
        }
        if out.identified {
            match &item.quality_data {
                Some(QualityData::SetUnique { file_index }) => {
                    let table = if item.quality == ItemQuality::Set { &d.set_items } else { &d.uniques };
                    if let Some(e) = table.get(file_index) {
                        name = d.text(&e.name_key);
                        if let Some(icon) = d.icons.named(&e.name_key, &item.code_string()) {
                            out.icon = Some(icon.to_string());
                        }
                        level_req = e.level_req;
                        if item.quality == ItemQuality::Set && !e.set_key.is_empty() {
                            out.set = Some(d.text(&e.set_key));
                        }
                    }
                }
                Some(QualityData::Magic { prefix, suffix }) | Some(QualityData::NormalCharm { prefix, suffix, .. }) => {
                    let p = d.prefixes.get(*prefix as usize).filter(|_| *prefix != 0);
                    let s = d.suffixes.get(*suffix as usize).filter(|_| *suffix != 0);
                    level_req = p.map_or(0, |e| e.level_req).max(s.map_or(0, |e| e.level_req));
                    let piece = |e: Option<&crate::tables::NamedEntry>| e.map(|e| d.raw(&e.name_key)).filter(|s| !s.is_empty());
                    let (p, s) = (piece(p), piece(s));
                    name = names::compose(&self.format("MagicFormat", "%0 %1 %2"), &[p.as_deref(), base_raw, s.as_deref()]);
                }
                Some(QualityData::RareCraft(r)) => {
                    let rare = self.rare_name(r.name_prefix, r.name_suffix);
                    if !rare.is_empty() {
                        name = rare;
                    }
                    let reqs = r.prefixes.iter().filter(|i| **i != 0).filter_map(|i| d.prefixes.get(*i as usize));
                    let reqs = reqs.chain(r.suffixes.iter().filter(|i| **i != 0).filter_map(|i| d.suffixes.get(*i as usize)));
                    level_req = reqs.map(|e| e.level_req).max().unwrap_or(0);
                }
                Some(QualityData::Tempered { name_prefix, name_suffix }) => {
                    let rare = self.rare_name(*name_prefix, *name_suffix);
                    if !rare.is_empty() {
                        name = rare;
                    }
                }
                Some(QualityData::Inferior { file_index }) => {
                    if let Some(k) = d.low_quality.get(*file_index as usize) {
                        name = names::compose(&self.format("LowqualityFormat", "%0 %1"), &[Some(&d.raw(k)), base_raw]);
                    }
                }
                Some(QualityData::Superior { .. }) => {
                    name = names::compose(&self.format("HiqualityFormat", "%0 %1"), &[Some(&d.raw("Hiquality")), base_raw]);
                }
                _ => {}
            }
        }
        if let Some(id) = item.runeword_id {
            let rw = d.runeword_name(id).unwrap_or_else(|| format!("runeword #{id}"));
            name = rw.clone();
            out.runeword = Some(rw);
        }
        if !item.personalized_name.is_empty() {
            // "%s's" (a name ending in s: "%s'"), "de %s", "<%s>": an owner that leads the format
            // goes in front of the item ("Anya's Shield"), any other after it ("Bouclier de Anya").
            let who = &item.personalized_name;
            let key = if who.ends_with(['s', 'S']) { "PlayerNameOnItemstringX" } else { "PlayerNameOnItemstring" };
            let fmt = d.text_opt(key).unwrap_or("%s's");
            let owner = fmt.replacen("%s", who, 1);
            name = if fmt.starts_with("%s") { format!("{owner} {name}") } else { format!("{name} {owner}") };
        }
        out.name = name;
        level_req
    }

    pub fn item(&self, item: &Item, location: Location) -> ItemOut {
        let d = self.data;
        let code = item.code_string();
        let base = d.items.get(&code);
        let base_name = base.map(|b| d.text(&b.name_key)).unwrap_or_else(|| code.clone());
        let mut out = ItemOut {
            base_name: base_name.clone(),
            icon: d.icons.base(&code).map(String::from),
            code,
            item_type: base.and_then(|b| d.item_types.get(&b.item_type)).cloned().unwrap_or_default(),
            quality: format!("{:?}", item.quality).to_lowercase(),
            location,
            size: base.map_or([1, 1], |b| [b.width, b.height]),
            item_level: (!item.flags.contains(ItemFlags::COMPACT_SAVE)).then_some(item.level),
            identified: item.flags.contains(ItemFlags::IDENTIFIED),
            ethereal: item.flags.contains(ItemFlags::ETHEREAL),
            quantity: item.quantity.map(i64::from).or(item.advanced_stash_stack_size.map(i64::from)),
            ..Default::default()
        };
        let mut level_req = self.name(item, &base_name, &mut out).max(base.map_or(0, |b| b.level_req));
        if let Some(pick) = out.icon.as_deref().and_then(|icon| d.icons.variant(icon, item.variable_gfx_id)) {
            out.icon = Some(pick);
        }

        // Own stats, then whatever is socketed (the game folds those into the tooltip too).
        let mut stats = self.raw(&item.stats);
        if let Some(rw) = &item.runeword_stats {
            merge(d, &mut stats, &self.raw(rw));
        }
        let mut extra_lines = Vec::new();
        for (i, socketed) in item.socketed_items().enumerate() {
            let child = self.item(socketed, Location { container: "socket".into(), x: Some(i as u8), ..Default::default() });
            level_req = level_req.max(child.required_level);
            if socketed.stats.is_empty() {
                let slot = base.map_or(0, |b| b.gem_apply_type.clamp(0, 2)) as usize;
                if let Some(mods) = d.gems.get(&child.code) {
                    let (gem_stats, other) = mods_to_stats(d, &mods[slot]);
                    merge(d, &mut stats, &gem_stats);
                    extra_lines.extend(other);
                }
            } else {
                merge(d, &mut stats, &self.raw(&socketed.stats));
            }
            out.socketed.push(child);
        }
        // A gem or rune on its own: show what it would grant in each kind of item.
        if out.identified && item.sockets.is_empty() && stats.is_empty() {
            if let Some(mods) = d.gems.get(&out.code) {
                for (label, group) in ["weapon", "armor/helm", "shield"].iter().zip(mods) {
                    let (gem_stats, other) = mods_to_stats(d, group);
                    let lines: Vec<String> = describe(d, &gem_stats, Some(self.char_level)).into_iter().chain(other).collect();
                    if !lines.is_empty() {
                        extra_lines.push(format!("{label}: {}", lines.join(", ")));
                    }
                }
            }
        }

        if out.identified {
            out.properties = describe(d, &stats, Some(self.char_level));
        }
        out.properties.extend(extra_lines);
        for (i, bonus) in item.set_bonus_stats.iter().enumerate() {
            // Bonus lists are stored in order of the set bits in the mask; bit n needs n+2 items.
            let bit = item.set_item_mask.map_or(i, |mask| (0..5).filter(|b| mask & (1 << b) != 0).nth(i).unwrap_or(i));
            let raw = self.raw(bonus);
            out.set_bonuses.push(SetBonus { items_required: bit + 2, properties: describe(d, &raw, Some(self.char_level)), stats: self.stats_out(&raw) });
        }

        if !item.sockets.is_empty() {
            out.sockets = Some(item.sockets.len());
        }
        if let Some(max) = item.max_durability.filter(|m| *m > 0) {
            out.durability = Some([item.durability.unwrap_or(0) as i64, max as i64]);
        }
        if let Some(def) = item.defense {
            let def = def as i64;
            out.base_defense = Some(def);
            let bonus = self.stat(&stats, "item_armor_percent") + ((self.stat(&stats, "item_armorpercent_perlevel") * self.char_level as i64) >> 3);
            let flat = self.stat(&stats, "armorclass") + ((self.stat(&stats, "item_armor_perlevel") * self.char_level as i64) >> 3);
            out.defense = Some(def * (100 + bonus) / 100 + flat);
        }
        if let Some(b) = base.filter(|b| b.kind == BaseKind::Weapon) {
            let dmg = |range: Option<(i64, i64)>| range.map(|r| self.weapon_damage(r, out.ethereal, &stats));
            out.one_hand_damage = dmg(b.one_hand_damage);
            out.two_hand_damage = dmg(b.two_hand_damage);
            out.throw_damage = dmg(b.throw_damage);
        }
        if let Some(b) = base {
            (out.required_strength, out.required_dexterity) = self.requirements(b, out.ethereal, &stats);
        }
        out.required_level = level_req;
        out.stats = self.stats_out(&stats);
        out
    }

    fn stats_out(&self, stats: &[RawStat]) -> Vec<StatOut> {
        stats
            .iter()
            .map(|s| StatOut {
                id: s.id,
                name: self.data.stats.get(&s.id).map(|x| x.name.clone()).unwrap_or_default(),
                param: s.param,
                value: s.value,
            })
            .collect()
    }

    fn weapon_damage(&self, (min, max): (i64, i64), ethereal: bool, stats: &[RawStat]) -> [i64; 2] {
        let eth = |v: i64| if ethereal { v * 3 / 2 } else { v };
        let lvl = self.char_level as i64;
        let min_pct = self.stat(stats, "item_mindamage_percent");
        let max_pct = self.stat(stats, "item_maxdamage_percent") + ((self.stat(stats, "item_maxdamage_percent_perlevel") * lvl) >> 3);
        let lo = eth(min) * (100 + min_pct) / 100 + self.stat(stats, "mindamage");
        let hi = eth(max) * (100 + max_pct) / 100 + self.stat(stats, "maxdamage") + ((self.stat(stats, "item_maxdamage_perlevel") * lvl) >> 3);
        [lo, hi.max(lo + 1)]
    }

    fn requirements(&self, base: &BaseItem, ethereal: bool, stats: &[RawStat]) -> (i64, i64) {
        let pct = self.stat(stats, "item_req_percent");
        let adjust = |req: i64| {
            if req <= 0 {
                return 0;
            }
            let req = if ethereal { req - 10 } else { req };
            (req + req * pct / 100).max(0)
        };
        (adjust(base.req_str), adjust(base.req_dex))
    }

    fn items(&self, items: &[Item], container: Option<&str>) -> Vec<ItemOut> {
        items
            .iter()
            .map(|item| {
                let mut loc = self.location(item);
                if let Some(c) = container {
                    if loc.container != "equipped" {
                        loc.slot = None;
                    }
                    loc.container = c.into();
                }
                self.item(item, loc)
            })
            .collect()
    }
}

fn sprintf_ear(owner: &str, base_name: &str) -> String {
    format!("{owner}'s {base_name}")
}

fn sort_grid(items: &mut [ItemOut]) {
    items.sort_by_key(|i| (i.location.y, i.location.x));
}

pub fn class_name(data: &GameData, raw: u8) -> String {
    data.classes.get(raw as usize).map(|c| data.text(&c.name)).unwrap_or_else(|| format!("class #{raw}"))
}

pub fn build(data: &GameData, save: &D2Save, save_file: &str, shared: Option<(&D2StashSave, &str)>) -> Dump {
    let level = save.character.level as u32;
    let b = Builder { data, char_level: level };
    let stat = |id: StatId| save.stats.get(id);
    let shift8 = |id: StatId| save.stats.get(id) >> 8;

    let mut skills = Vec::new();
    for (i, &lvl) in save.skills.levels.iter().enumerate() {
        if let (Some(id), true) = (save.skills.skill_id(i), lvl > 0) {
            skills.push(SkillOut { id, name: data.skill_name(id), level: lvl });
        }
    }
    let character = CharacterOut {
        name: save.name().to_string(),
        class: class_name(data, save.character.class.to_raw()),
        class_code: data.classes.get(save.character.class.to_raw() as usize).map(|c| c.code.clone()).unwrap_or_default(),
        level,
        game_version: format!("{:?}", save.character.preview.game_version),
        hardcore: save.character.flags.contains(CharacterFlags::HARDCORE),
        experience: stat(StatId::EXPERIENCE),
        strength: stat(StatId::STRENGTH),
        dexterity: stat(StatId::DEXTERITY),
        vitality: stat(StatId::VITALITY),
        energy: stat(StatId::ENERGY),
        base_life: shift8(StatId::MAX_LIFE),
        base_mana: shift8(StatId::MAX_MANA),
        base_stamina: shift8(StatId::MAX_STAMINA),
        unspent_stat_points: stat(StatId::STAT_POINTS),
        unspent_skill_points: stat(StatId::SKILL_POINTS),
        gold: stat(StatId::GOLD),
        stash_gold: stat(StatId::STASH_GOLD),
        active_weapon_set: save.character.weapon_switch + 1,
        skills,
    };

    let mut dump = Dump {
        save_file: save_file.to_string(),
        save_version: save.version,
        character,
        quests: quests_out(data, save, save.items.0.iter().filter(|i| i.code_string() == "tr2").count() as i64),
        equipped: Vec::new(),
        belt: Vec::new(),
        inventory: Vec::new(),
        cube: Vec::new(),
        stash: Vec::new(),
        other: Vec::new(),
        mercenary: None,
        shared_stash: None,
    };
    for item in b.items(&save.items.0, None) {
        match item.location.container.as_str() {
            "equipped" => dump.equipped.push(item),
            "belt" => dump.belt.push(item),
            "inventory" => dump.inventory.push(item),
            "cube" => dump.cube.push(item),
            "stash" => dump.stash.push(item),
            _ => dump.other.push(item),
        }
    }
    for corpse in &save.corpses.0 {
        dump.other.extend(b.items(&corpse.items.0, Some("corpse")));
    }
    if let Some(golem) = save.iron_golem.as_ref().and_then(|g| g.golem_item.as_ref()) {
        dump.other.push(b.item(golem, Location { container: "golem".into(), ..Default::default() }));
    }
    let slot_rank = |i: &ItemOut| SLOT_ORDER.iter().position(|s| Some(*s) == i.location.slot.as_deref()).unwrap_or(99);
    dump.equipped.sort_by_key(slot_rank);
    for grid in [&mut dump.belt, &mut dump.inventory, &mut dump.cube, &mut dump.stash] {
        sort_grid(grid);
    }

    let merc = &save.character.merc;
    if merc.has_merc() {
        let (merc_type, name_first) = data.hirelings.get(&merc.hireling_id).cloned().unwrap_or_default();
        // Names are consecutive string keys starting at NameFirst (e.g. "merc01").
        let digits = name_first.chars().rev().take_while(char::is_ascii_digit).count();
        let (prefix, number) = name_first.split_at(name_first.len() - digits);
        let name = number
            .parse::<u32>()
            .ok()
            .map(|n| data.text(&format!("{prefix}{:0width$}", n + merc.name_index as u32, width = digits)))
            .unwrap_or_default();
        let mut items = save.merc_items.as_ref().map(|m| b.items(&m.items.0, Some("mercenary"))).unwrap_or_default();
        items.sort_by_key(slot_rank);
        dump.mercenary = Some(MercOut { name, merc_type, dead: merc.is_dead(), experience: merc.experience, items });
    }

    if let Some((stash, file)) = shared {
        let mut out = SharedStashOut { file: file.to_string(), gold: 0, tabs: Vec::new() };
        for (i, tab) in stash.0.iter().enumerate() {
            out.gold += tab.gold as u64;
            let kind = match tab.tab_type {
                StashTabType::Normal => "normal",
                StashTabType::AdvancedStash => "materials",
                _ => continue,
            };
            let mut items = b.items(&tab.items.0, Some("shared_stash"));
            for item in &mut items {
                item.location.tab = Some(i + 1);
                if kind == "materials" {
                    (item.location.x, item.location.y) = (None, None);
                }
            }
            if kind == "normal" {
                sort_grid(&mut items);
            } else {
                // The materials tab keeps an entry for a used-up stack; it holds nothing.
                items.retain(|i| i.quantity != Some(0));
            }
            out.tabs.push(TabOut { tab: i + 1, kind: kind.into(), items });
        }
        dump.shared_stash = Some(out);
    }
    dump
}

// ---------------------------------------------------------------- text rendering

fn item_text(out: &mut String, item: &ItemOut, indent: usize) {
    let pad = " ".repeat(indent);
    let mut head = String::new();
    let loc = &item.location;
    match (&loc.slot, loc.x, loc.y) {
        (Some(slot), ..) => write!(head, "{slot}: ").unwrap(),
        (None, Some(x), Some(y)) => write!(head, "[{x},{y}] ").unwrap(),
        _ => {}
    }
    head.push_str(&item.name);
    if let Some(q) = item.quantity {
        write!(head, " x{q}").unwrap();
    }
    let mut tags = Vec::new();
    if item.name != item.base_name {
        tags.push(item.base_name.clone());
    }
    if item.quality != "normal" || item.runeword.is_some() {
        tags.push(if item.runeword.is_some() { "runeword".into() } else { item.quality.clone() });
    }
    if let Some(set) = &item.set {
        tags.push(format!("set: {set}"));
    }
    if item.ethereal {
        tags.push("ethereal".into());
    }
    if !item.identified {
        tags.push("unidentified".into());
    }
    if !tags.is_empty() {
        write!(head, " ({})", tags.join(", ")).unwrap();
    }
    let mut facts: Vec<String> = item.item_level.iter().map(|l| format!("ilvl {l}")).collect();
    if let Some(d) = item.defense {
        facts.push(format!("defense {d}"));
    }
    for (label, dmg) in [("1h", item.one_hand_damage), ("2h", item.two_hand_damage), ("throw", item.throw_damage)] {
        if let Some([a, b]) = dmg {
            facts.push(format!("{label} dmg {a}-{b}"));
        }
    }
    if let Some([cur, max]) = item.durability {
        facts.push(format!("durability {cur}/{max}"));
    }
    if let Some(n) = item.sockets {
        facts.push(format!("sockets {}/{n}", item.socketed.len()));
    }
    let reqs: Vec<String> = [("lvl", item.required_level), ("str", item.required_strength), ("dex", item.required_dexterity)]
        .iter()
        .filter(|(_, v)| *v > 0)
        .map(|(k, v)| format!("{k} {v}"))
        .collect();
    if !reqs.is_empty() {
        facts.push(format!("requires {}", reqs.join(" ")));
    }
    if facts.is_empty() {
        writeln!(out, "{pad}{head}").unwrap();
    } else {
        writeln!(out, "{pad}{head}  — {}", facts.join(", ")).unwrap();
    }
    for line in &item.properties {
        writeln!(out, "{pad}    {line}").unwrap();
    }
    for bonus in &item.set_bonuses {
        for line in &bonus.properties {
            writeln!(out, "{pad}    {line} ({} set items)", bonus.items_required).unwrap();
        }
    }
    if !item.socketed.is_empty() {
        let names: Vec<&str> = item.socketed.iter().map(|s| s.name.as_str()).collect();
        writeln!(out, "{pad}    socketed: {}", names.join(", ")).unwrap();
    }
}

fn section(out: &mut String, title: &str, items: &[ItemOut]) {
    writeln!(out, "\n== {title} ({}) ==", items.len()).unwrap();
    for item in items {
        item_text(out, item, 2);
    }
}

pub fn render_text(dump: &Dump) -> String {
    let mut out = String::new();
    let c = &dump.character;
    writeln!(out, "{} — {} level {} ({}{})", c.name, c.class, c.level, c.game_version, if c.hardcore { ", hardcore" } else { "" }).unwrap();
    writeln!(
        out,
        "str {} dex {} vit {} ene {} | base life {} mana {} | gold {} + {} in stash | weapon set {}",
        c.strength, c.dexterity, c.vitality, c.energy, c.base_life, c.base_mana, c.gold, c.stash_gold, c.active_weapon_set
    )
    .unwrap();
    if !c.skills.is_empty() {
        let skills: Vec<String> = c.skills.iter().map(|s| format!("{} {}", s.name, s.level)).collect();
        writeln!(out, "skills: {}", skills.join(", ")).unwrap();
    }
    let r = &dump.quests.rewards;
    writeln!(
        out,
        "quest rewards: +{} all resistances, {} skill points ({} left to earn), {} stat points ({} left to earn)",
        r.resist_all, r.skill_points_earned, r.skill_points_left, r.stat_points_earned, r.stat_points_left
    )
    .unwrap();
    for d in &dump.quests.difficulties {
        let done = d.quests.iter().filter(|q| q.status == "done").count();
        let open: Vec<String> = r.open.iter().filter(|o| o.difficulty == d.difficulty).map(|o| {
            format!("{} — {}{}", o.quest, o.reward, if o.status == "reward_pending" { " [ready to claim]" } else { "" })
        }).collect();
        if done > 0 || d.difficulty == "normal" {
            writeln!(out, "  {}: {done}/{} quests, respec {}{}", d.difficulty, d.quests.len(), d.respec.replace('_', " "), if open.is_empty() { String::new() } else { format!("; open: {}", open.join("; ")) }).unwrap();
        }
    }
    section(&mut out, "Equipped", &dump.equipped);
    section(&mut out, "Belt", &dump.belt);
    section(&mut out, "Inventory", &dump.inventory);
    section(&mut out, "Horadric Cube", &dump.cube);
    section(&mut out, "Personal stash", &dump.stash);
    if !dump.other.is_empty() {
        section(&mut out, "Other (cursor / corpse / golem)", &dump.other);
    }
    if let Some(m) = &dump.mercenary {
        let title = format!("Mercenary: {} ({}){}", m.name, m.merc_type, if m.dead { ", dead" } else { "" });
        section(&mut out, &title, &m.items);
    }
    if let Some(s) = &dump.shared_stash {
        writeln!(out, "\n== Shared stash: {} (gold {}) ==", s.file, s.gold).unwrap();
        for tab in &s.tabs {
            writeln!(out, "\n-- tab {} [{}] ({}) --", tab.tab, tab.kind, tab.items.len()).unwrap();
            for item in &tab.items {
                item_text(&mut out, item, 2);
            }
        }
    }
    out
}
