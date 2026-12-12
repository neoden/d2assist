//! Builds the game reference: one self-contained HTML page generated from the
//! game's own tables (runewords, uniques, sets, bases, affixes, skills, cube
//! recipes, monsters, areas).

use crate::describe::{describe_keyed, merge_keyed_ranges, mods_to_stats_at, mods_to_stats_pick, sprintf, Arg, Pick};
use crate::files::GameFiles;
use crate::tables::{GameData, Mod, Table};
use anyhow::Result;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};

/// The page shell (styles and layout) and the script that renders the reference.
/// The web build serves them as separate files; the CLI inlines both.
pub const PAGE: &str = include_str!("page.html");
pub const APP: &str = include_str!("app.js");
/// Browser storage: keys, schema and migrations, the backup file (src/storage.js).
pub const STORAGE: &str = include_str!("storage.js");
/// Where the scripts go in the page shell.
pub const SCRIPTS_PLACEHOLDER: &str = "<!--SCRIPTS-->";
/// Interface translations: the lookup code and one catalog per language (`src/i18n/<code>.json`).
pub const I18N: &str = include_str!("i18n.js");
/// Every catalog in src/i18n, found by build.rs: `(language, JSON)`.
pub const LOCALES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// The catalogs and the lookup code as one script: `I18N_MESSAGES = {…}` followed by `i18n.js`.
pub fn i18n_script() -> String {
    let catalogs: Vec<String> = LOCALES.iter().map(|(code, json)| format!("{code:?}: {}", json.trim())).collect();
    format!("const I18N_MESSAGES = {{{}}};\n{I18N}", catalogs.join(",\n"))
}
/// Skill levels the per-level tables cover.
const SKILL_LEVELS: i64 = 40;
/// Highest level an item can drop at.
const MAX_ITEM_LEVEL: i64 = 99;
const DIFFICULTIES: [&str; 3] = ["", "(N)", "(H)"];

struct ItemType {
    name: String,
    /// Body locations an item of this type is worn in (head, tors, rarm, …).
    body: Vec<String>,
    parents: Vec<String>,
    max_sockets: [i64; 3],
    class: String,
    /// Weight of the type's items inside the automatic treasure classes (weap12, armo60, …).
    rarity: i64,
    /// The type has automatic treasure classes of its own.
    auto_tc: bool,
}

/// Where the super uniques live (levels.txt ids). The tables do not say: the spots are baked
/// into the map files, so this list is plain game knowledge. Those missing here never spawn.
const SUPER_UNIQUE_AREAS: &[(&str, i64)] = &[
    ("Bishibosh", 3), ("Bonebreak", 18), ("Coldcrow", 9), ("Rakanishu", 4), ("Treehead WoodFist", 5), ("Griswold", 38),
    ("The Countess", 25), ("Pitspawn Fouldog", 30), ("Boneash", 33), ("Radament", 49), ("Bloodwitch the Wild", 60),
    ("Fangskin", 61), ("Beetleburst", 43), ("Leatherarm", 59), ("Coldworm the Burrower", 64), ("Fire Eye", 54),
    ("Dark Elder", 44), ("The Summoner", 74), ("Ancient Kaa the Soulless", 66), ("The Smith", 28), ("Web Mage the Burning", 85),
    ("Witch Doctor Endugu", 91), ("Stormtree", 79), ("Sarina the Battlemaid", 94), ("Icehawk Riftwing", 92),
    ("Ismail Vilehand", 83), ("Geleb Flamefinger", 83), ("Toorc Icefist", 83),
    ("Bremm Sparkfist", 102), ("Wyand Voidfinger", 102), ("Maffer Dragonhand", 102),
    ("Infector of Souls", 108), ("Lord De Seis", 108), ("Grand Vizier of Chaos", 108), ("The Cow King", 39), ("Corpsefire", 8),
    ("The Feature Creep", 107), ("Siege Boss", 110), ("Dac Farren", 110), ("Megaflow Rectifier", 111), ("Eyeback Unleashed", 111),
    ("Sharp Tooth Sayer", 111), ("Threash Socket", 112), ("Bonesaw Breaker", 115), ("Frozenstein", 114), ("Snapchip Shatter", 119),
    ("Pindleskin", 121), ("Nihlathak Boss", 124), ("Ancient Barbarian 1", 120), ("Ancient Barbarian 2", 120), ("Ancient Barbarian 3", 120),
    ("Baal Subject 1", 131), ("Baal Subject 2", 131), ("Baal Subject 3", 131), ("Baal Subject 4", 131), ("Baal Subject 5", 131),
];

/// Lairs of the bosses that are placed by the maps rather than listed in levels.txt (monstats id -> level id).
const BOSS_AREAS: &[(&str, i64)] = &[
    ("andariel", 37), ("bloodraven", 17), ("griswold", 38), ("radament", 49), ("summoner", 74), ("duriel", 73), ("mephisto", 102),
    ("izual", 105), ("diablo", 108), ("nihlathakboss", 124), ("baalcrab", 132),
];

struct Ctx<'a> {
    data: &'a GameData,
    /// English strings, loaded when the reference language is not English (search aliases).
    english: Option<&'a GameData>,
    files: &'a GameFiles,
    excel: &'static str,
    types: HashMap<String, ItemType>,
    /// propertygroups.txt: code -> (pick mode, member modifiers).
    groups: HashMap<String, (i64, Vec<Mod>)>,
}

/// Prefix of a tooltip line that is one of several alternatives the item rolls.
const ONE_OF: &str = "◇ ";

fn mod_of(t: &Table, row: &[String], cols: [&str; 4]) -> Option<Mod> {
    let code = t.get(row, cols[0]);
    (!code.is_empty() && !code.starts_with('*')).then(|| Mod {
        code: code.to_string(),
        param: t.get(row, cols[1]).to_string(),
        min: t.int(row, cols[2]).unwrap_or(0),
        max: t.int(row, cols[3]).unwrap_or(0),
    })
}

/// Reads numbered modifier columns; `cols(i)` names the code/param/min/max columns of slot `i`.
fn mods_of(t: &Table, row: &[String], slots: std::ops::RangeInclusive<usize>, cols: impl Fn(usize) -> [String; 4]) -> Vec<Mod> {
    slots
        .filter_map(|i| {
            let c = cols(i);
            mod_of(t, row, [&c[0], &c[1], &c[2], &c[3]])
        })
        .collect()
}

fn list(t: &Table, row: &[String], prefix: &str, n: usize) -> Vec<String> {
    (1..=n).map(|i| t.get(row, &format!("{prefix}{i}")).to_string()).filter(|s| !s.is_empty() && s != "0").collect()
}

fn flag(t: &Table, row: &[String], col: &str) -> bool {
    t.get(row, col) == "1"
}

/// Value at skill level `level` of a stat that grows in the game's five level brackets.
fn by_level(base: i64, per: [i64; 5], level: i64) -> i64 {
    let span = |from: i64, len: i64| (level - from).clamp(0, len);
    base + per[0] * span(1, 7) + per[1] * span(8, 8) + per[2] * span(16, 6) + per[3] * span(22, 6) + per[4] * (level - 28).max(0)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

impl Ctx<'_> {
    fn table(&self, name: &str) -> Result<Table> {
        Table::load(self.files, self.excel, name)
    }

    /// Puts the localized name (and the English one, when different) into `o`.
    fn name(&self, o: &mut Map<String, Value>, key: &str) {
        let name = self.data.text(key);
        if let Some(en) = self.english.map(|e| e.text(key)).filter(|en| *en != name) {
            o.insert("en".into(), en.into());
        }
        o.insert("n".into(), name.into());
    }

    /// The item's inventory icon (key below `icons/`), when the game files have one.
    fn icon(&self, o: &mut Map<String, Value>, icon: Option<&str>) {
        if let Some(icon) = icon {
            o.insert("ic".into(), icon.into());
        }
    }

    /// A unique or set item's icon. Most rings and amulets have no picture of their own: each one
    /// that drops gets one of its base's pictures at random (`icr`: how many), so theirs gives nothing away.
    fn named_icon(&self, o: &mut Map<String, Value>, key: &str, code: &str) {
        let icons = &self.data.icons;
        let icon = icons.named(key, code);
        self.icon(o, icon);
        if let Some(icon) = icon.filter(|i| Some(*i) == icons.base(code)) {
            let n = icons.variants(icon);
            if n > 0 {
                o.insert("icr".into(), n.into());
            }
        }
    }

    /// Tooltip lines for a list of modifiers, random ranges shown as `(low-high)`.
    fn props(&self, mods: &[Mod]) -> Vec<String> {
        self.props_keyed(mods, 0).into_iter().map(|(line, _)| line).collect()
    }

    /// Puts an item's tooltip lines into `o` as `p`, and as `pk` the key of the number each
    /// line states (see [`describe_keyed`]) — what the page filters and sorts items by.
    fn item_props(&self, o: &mut Map<String, Value>, mods: &[Mod], item_level: i64) {
        let (lines, keys): (Vec<String>, Vec<String>) = self.props_keyed(mods, item_level).into_iter().unzip();
        o.insert("p".into(), json!(lines));
        o.insert("pk".into(), json!(keys));
    }

    fn props_keyed(&self, mods: &[Mod], item_level: i64) -> Vec<(String, String)> {
        let d = self.data;
        let mut extra = Vec::new();
        let mut plain = Vec::new();
        for m in mods {
            match (m.code.as_str(), self.groups.get(&m.code)) {
                // Pick mode 0 grants every member; the other modes roll one of them.
                (_, Some((0, members))) => plain.extend(members.iter().cloned()),
                (_, Some((_, members))) => {
                    for member in members {
                        extra.extend(self.props(std::slice::from_ref(member)).into_iter().map(|l| format!("{ONE_OF}{l}")));
                    }
                }
                ("ethereal", _) => extra.push(d.text("strethereal")),
                ("skill-rand", _) => {
                    // +param levels to one random skill out of the id range min..=max.
                    let roll = |skill: i64| Mod { code: "skill".into(), param: skill.to_string(), min: m.param.parse().unwrap_or(1), max: m.param.parse().unwrap_or(1) };
                    let (first, last) = (d.skill_mention(m.min as u16), d.skill_mention(m.max as u16));
                    extra.extend(self.props(&[roll(m.min)]).into_iter().map(|l| format!("{ONE_OF}{}", l.replace(&first, &format!("{first} … {last}")))));
                }
                ("randclassskill", _) => {
                    let levels = d.properties.get(&m.code).and_then(|f| f.first()).and_then(|f| f.val).unwrap_or(1);
                    for class in d.classes.iter().skip(m.min.max(0) as usize).take((m.max - m.min + 1).max(0) as usize) {
                        extra.push(format!("{ONE_OF}{}", sprintf(&d.text(&class.all_skills_key), &[Arg::Int(levels)])));
                    }
                }
                _ => plain.push(m.clone()),
            }
        }
        // An item drops at its own level or above, up to the highest monster level.
        let (lo, other) = mods_to_stats_at(d, &plain, Pick::Lo, item_level);
        let (hi, _) = mods_to_stats_at(d, &plain, Pick::Hi, if item_level > 0 { MAX_ITEM_LEVEL } else { 0 });
        let mut lines = merge_keyed_ranges(&describe_keyed(d, &lo, None), &describe_keyed(d, &hi, None));
        // Stats the game shows through dedicated tooltip lines rather than stat descriptions.
        let both = |name: &str| {
            let id = d.stat_id(name)?;
            let get = |s: &[crate::describe::RawStat]| s.iter().find(|x| x.id == id).map(|x| x.value);
            Some((get(&lo)?, get(&hi)?))
        };
        if let Some((a, b)) = both("item_numsockets") {
            let n = if a == b { a.to_string() } else { format!("{a}-{b}") };
            lines.push((d.text("Socketable").replace("%i", &n), "item_numsockets".into()));
        }
        lines.extend(extra.into_iter().chain(other).map(|l| (l, String::new())));
        lines
    }

    /// The stats a list of modifiers grants at its lowest roll, as `[name, param, value]`.
    fn stat_list(&self, mods: &[Mod]) -> Value {
        self.stat_list_pick(mods, Pick::Lo)
    }

    /// Like `stat_list` for either end of the rolls. Modifiers that roll one of several
    /// alternatives are left out: there is no telling which one an item will get.
    fn stat_list_pick(&self, mods: &[Mod], pick: Pick) -> Value {
        let mut plain = Vec::new();
        for m in mods {
            match self.groups.get(&m.code) {
                Some((0, members)) => plain.extend(members.iter().cloned()),
                Some(_) => {}
                None => plain.push(m.clone()),
            }
        }
        let (stats, _) = mods_to_stats_pick(self.data, &plain, pick);
        stats.iter().filter_map(|s| Some(json!([self.data.stats.get(&s.id)?.name, s.param, s.value]))).collect()
    }

    /// Puts the stats of an item's modifiers into `o`: `st` at the lowest rolls, `sh` at the highest when they differ.
    fn roll_stats(&self, o: &mut Map<String, Value>, mods: &[Mod]) {
        let (lo, hi) = (self.stat_list_pick(mods, Pick::Lo), self.stat_list_pick(mods, Pick::Hi));
        if hi != lo {
            o.insert("sh".into(), hi);
        }
        o.insert("st".into(), lo);
    }

    /// Stats that scale with character level: `name -> [divisor shift, target stat]`.
    fn per_level_stats(&self) -> Result<Value> {
        let t = self.table("itemstatcost.txt")?;
        let mut o = Map::new();
        for row in &t.rows {
            if matches!(t.get(row, "op"), "2" | "4" | "5") && t.get(row, "op base") == "level" {
                o.insert(t.get(row, "Stat").into(), json!([t.int(row, "op param").unwrap_or(0), t.get(row, "op stat1"), t.get(row, "op")]));
            }
        }
        Ok(Value::Object(o))
    }

    fn type_name(&self, code: &str) -> String {
        self.types.get(code).map(|t| t.name.clone()).unwrap_or_else(|| code.to_string())
    }

    /// A type code with all the types it counts as.
    fn type_closure(&self, code: &str) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut todo = vec![code.to_string()];
        while let Some(c) = todo.pop() {
            if c.is_empty() || !seen.insert(c.clone()) {
                continue;
            }
            if let Some(t) = self.types.get(&c) {
                todo.extend(t.parents.iter().cloned());
            }
        }
        seen.into_iter().collect()
    }

    fn bases(&self) -> Result<Value> {
        let mut out = Vec::new();
        for (file, kind) in [("armor.txt", "armor"), ("weapons.txt", "weapon"), ("misc.txt", "misc")] {
            let t = self.table(file)?;
            for row in &t.rows {
                let code = t.get(row, "code");
                if code.is_empty() {
                    continue;
                }
                let int = |c: &str| t.int(row, c).unwrap_or(0);
                let mut o = Map::new();
                self.name(&mut o, t.get(row, "namestr"));
                o.insert("c".into(), code.into());
                self.icon(&mut o, self.data.icons.base(code));
                o.insert("k".into(), kind.into());
                let (ty, ty2) = (t.get(row, "type"), t.get(row, "type2"));
                o.insert("t".into(), ty.into());
                let mut closure = self.type_closure(ty);
                closure.extend(self.type_closure(ty2));
                closure.sort();
                closure.dedup();
                o.insert("ts".into(), json!(closure));
                o.insert("ql".into(), int("level").into());
                o.insert("lr".into(), int("levelreq").into());
                o.insert("sp".into(), flag(&t, row, "spawnable").into());
                o.insert("sz".into(), json!([int("invwidth"), int("invheight")]));
                o.insert("rar".into(), self.types.get(ty).map_or(0, |x| x.rarity).into());
                if kind == "misc" {
                    out.push(Value::Object(o));
                    continue;
                }
                let (norm, uber, ultra) = (t.get(row, "normcode"), t.get(row, "ubercode"), t.get(row, "ultracode"));
                let tier = if code == ultra { 2 } else if code == uber { 1 } else { 0 };
                o.insert("tier".into(), tier.into());
                o.insert("fam".into(), json!([norm, uber, ultra]));
                o.insert("rs".into(), int("reqstr").into());
                o.insert("rd".into(), int("reqdex").into());
                o.insert("dur".into(), (if flag(&t, row, "nodurability") { 0 } else { int("durability") }).into());
                o.insert("spd".into(), int("speed").into());
                o.insert("ml".into(), int("magic lvl").into());
                let type_caps = self.types.get(ty).map_or([0; 3], |x| x.max_sockets);
                let cap = int("gemsockets");
                o.insert("sock".into(), json!(type_caps.map(|c| c.min(cap))));
                if let Some(class) = self.type_closure(ty).iter().find_map(|c| self.types.get(c).map(|x| &x.class).filter(|c| !c.is_empty())) {
                    o.insert("cls".into(), class.as_str().into());
                }
                if kind == "armor" {
                    o.insert("ac".into(), json!([int("minac"), int("maxac")]));
                    if int("block") > 0 {
                        o.insert("blk".into(), int("block").into());
                    }
                    if int("maxdam") > 0 {
                        o.insert("d1".into(), json!([int("mindam"), int("maxdam")]));
                    }
                } else {
                    for (key, min, max) in [("d1", "mindam", "maxdam"), ("d2", "2handmindam", "2handmaxdam"), ("dt", "minmisdam", "maxmisdam")] {
                        if int(max) > 0 {
                            o.insert(key.into(), json!([int(min), int(max)]));
                        }
                    }
                    o.insert("rng".into(), int("rangeadder").into());
                    o.insert("sb".into(), int("StrBonus").into());
                    o.insert("db".into(), int("DexBonus").into());
                    o.insert("h2".into(), flag(&t, row, "2handed").into());
                }
                out.push(Value::Object(o));
            }
        }
        Ok(Value::Array(out))
    }

    fn uniques(&self) -> Result<Value> {
        let t = self.table("uniqueitems.txt")?;
        let mut out = Vec::new();
        for row in &t.rows {
            let (key, code) = (t.get(row, "index"), t.get(row, "code"));
            if key.is_empty() || code.is_empty() {
                continue;
            }
            let mut o = Map::new();
            self.name(&mut o, key);
            // The table's own name: a stable id across languages.
            o.insert("k".into(), key.into());
            o.insert("c".into(), code.into());
            self.named_icon(&mut o, key, code);
            o.insert("ql".into(), t.int(row, "lvl").unwrap_or(0).into());
            o.insert("lr".into(), t.int(row, "lvl req").unwrap_or(0).into());
            o.insert("sp".into(), (flag(&t, row, "spawnable") && !flag(&t, row, "disabled")).into());
            if !t.get(row, "firstLadderSeason").is_empty() {
                o.insert("lad".into(), true.into());
            }
            o.insert("rar".into(), t.int(row, "rarity").unwrap_or(0).into());
            if t.get(row, "DropConditionCalc").contains("hell") {
                o.insert("hell".into(), true.into());
            }
            let mods = mods_of(&t, row, 1..=12, |i| [format!("prop{i}"), format!("par{i}"), format!("min{i}"), format!("max{i}")]);
            self.item_props(&mut o, &mods, t.int(row, "lvl").unwrap_or(0));
            self.roll_stats(&mut o, &mods);
            out.push(Value::Object(o));
        }
        Ok(Value::Array(out))
    }

    fn sets(&self) -> Result<Value> {
        let items_table = self.table("setitems.txt")?;
        let t = &items_table;
        let mut items: HashMap<String, Vec<Value>> = HashMap::new();
        for row in &t.rows {
            let (key, set, code) = (t.get(row, "index"), t.get(row, "set"), t.get(row, "item"));
            if key.is_empty() || set.is_empty() || code.is_empty() {
                continue;
            }
            let mut o = Map::new();
            self.name(&mut o, key);
            o.insert("k".into(), key.into());
            o.insert("c".into(), code.into());
            self.named_icon(&mut o, key, code);
            // Some sets are in the table but never drop (Warlord's Glory).
            o.insert("sp".into(), (flag(t, row, "spawnable") && !flag(t, row, "disabled")).into());
            o.insert("ql".into(), t.int(row, "lvl").unwrap_or(0).into());
            o.insert("lr".into(), t.int(row, "lvl req").unwrap_or(0).into());
            o.insert("rar".into(), t.int(row, "rarity").unwrap_or(0).into());
            let mods = mods_of(t, row, 1..=9, |i| [format!("prop{i}"), format!("par{i}"), format!("min{i}"), format!("max{i}")]);
            self.item_props(&mut o, &mods, t.int(row, "lvl").unwrap_or(0));
            self.roll_stats(&mut o, &mods);
            // "add func" 2: bonus slot n unlocks with n + 1 set items worn; 1: tied to specific other items.
            let by_count = t.get(row, "add func") == "2";
            let mut bonuses = Vec::new();
            for slot in 1..=5 {
                let mods: Vec<Mod> = ["a", "b"]
                    .iter()
                    .filter_map(|ab| {
                        let c = [format!("aprop{slot}{ab}"), format!("apar{slot}{ab}"), format!("amin{slot}{ab}"), format!("amax{slot}{ab}")];
                        mod_of(t, row, [&c[0], &c[1], &c[2], &c[3]])
                    })
                    .collect();
                if !mods.is_empty() {
                    bonuses.push(json!({"n": if by_count { slot + 1 } else { 0 }, "p": self.props(&mods), "st": self.stat_list(&mods)}));
                }
            }
            o.insert("b".into(), bonuses.into());
            items.entry(set.to_string()).or_default().push(Value::Object(o));
        }

        let t = self.table("sets.txt")?;
        let mut out = Vec::new();
        for row in &t.rows {
            let (index, key) = (t.get(row, "index"), t.get(row, "name"));
            let Some(set_items) = items.remove(index) else { continue };
            let mut o = Map::new();
            self.name(&mut o, key);
            o.insert("items".into(), set_items.into());
            let mut partial = Vec::new();
            for count in 2..=5 {
                let mods: Vec<Mod> = ["a", "b"]
                    .iter()
                    .filter_map(|ab| {
                        let c = [format!("PCode{count}{ab}"), format!("PParam{count}{ab}"), format!("PMin{count}{ab}"), format!("PMax{count}{ab}")];
                        mod_of(&t, row, [&c[0], &c[1], &c[2], &c[3]])
                    })
                    .collect();
                if !mods.is_empty() {
                    partial.push(json!({"n": count, "p": self.props(&mods), "st": self.stat_list(&mods)}));
                }
            }
            o.insert("partial".into(), partial.into());
            let full = mods_of(&t, row, 1..=8, |i| [format!("FCode{i}"), format!("FParam{i}"), format!("FMin{i}"), format!("FMax{i}")]);
            o.insert("full".into(), json!(self.props(&full)));
            o.insert("fst".into(), self.stat_list(&full));
            out.push(Value::Object(o));
        }
        Ok(Value::Array(out))
    }

    fn runewords(&self) -> Result<Value> {
        let t = self.table("runes.txt")?;
        let mut out = Vec::new();
        for row in &t.rows {
            let key = t.get(row, "Name");
            let runes = list(&t, row, "Rune", 6);
            if !flag(&t, row, "complete") || runes.is_empty() {
                continue;
            }
            let mut o = Map::new();
            self.name(&mut o, key);
            o.insert("k".into(), key.into());
            let level = runes.iter().filter_map(|r| self.data.items.get(r)).map(|b| b.level_req).max().unwrap_or(0);
            o.insert("lr".into(), level.into());
            o.insert("rn".into(), json!(runes.iter().map(|r| self.data.text(&format!("{r}L"))).collect::<Vec<_>>()));
            o.insert("runes".into(), json!(runes));
            o.insert("it".into(), json!(list(&t, row, "itype", 6)));
            o.insert("et".into(), json!(list(&t, row, "etype", 3)));
            if !t.get(row, "firstLadderSeason").is_empty() {
                o.insert("lad".into(), true.into());
            }
            let mods = mods_of(&t, row, 1..=7, |i| [format!("T1Code{i}"), format!("T1Param{i}"), format!("T1Min{i}"), format!("T1Max{i}")]);
            self.item_props(&mut o, &mods, 0);
            self.roll_stats(&mut o, &mods);
            out.push(Value::Object(o));
        }
        Ok(Value::Array(out))
    }

    /// Runes, gems and jewels-like socket fillers with what they grant per item kind.
    fn socketables(&self) -> Result<Value> {
        let t = self.table("gems.txt")?;
        let mut out = Vec::new();
        for row in &t.rows {
            let code = t.get(row, "code");
            let Some(base) = self.data.items.get(code) else { continue };
            let mut o = Map::new();
            self.name(&mut o, &base.name_key);
            o.insert("c".into(), code.into());
            self.icon(&mut o, self.data.icons.base(code));
            o.insert("t".into(), base.item_type.as_str().into());
            o.insert("lr".into(), base.level_req.into());
            let mut stats = Map::new();
            for (key, prefix) in [("w", "weapon"), ("a", "helm"), ("s", "shield")] {
                let mods = mods_of(&t, row, 1..=3, |i| {
                    [format!("{prefix}Mod{i}Code"), format!("{prefix}Mod{i}Param"), format!("{prefix}Mod{i}Min"), format!("{prefix}Mod{i}Max")]
                });
                o.insert(key.into(), json!(self.props(&mods)));
                stats.insert(key.into(), self.stat_list(&mods));
            }
            o.insert("st".into(), stats.into());
            out.push(Value::Object(o));
        }
        Ok(Value::Array(out))
    }

    fn affixes(&self) -> Result<Value> {
        let mut out = Vec::new();
        for (file, kind) in [("magicprefix.txt", "prefix"), ("magicsuffix.txt", "suffix"), ("automagic.txt", "auto")] {
            let t = self.table(file)?;
            for (index, row) in t.rows.iter().enumerate() {
                let key = t.get(row, "Name");
                if key.is_empty() || !flag(&t, row, "spawnable") {
                    continue;
                }
                let mods = mods_of(&t, row, 1..=3, |i| [format!("mod{i}code"), format!("mod{i}param"), format!("mod{i}min"), format!("mod{i}max")]);
                if mods.is_empty() {
                    continue;
                }
                let mut o = Map::new();
                self.name(&mut o, key);
                o.insert("k".into(), kind.into());
                o.insert("id".into(), index.into());
                o.insert("lvl".into(), t.int(row, "level").unwrap_or(0).into());
                if let Some(max) = t.int(row, "maxlevel").filter(|m| *m > 0) {
                    o.insert("max".into(), max.into());
                }
                o.insert("lr".into(), t.int(row, "levelreq").unwrap_or(0).into());
                o.insert("rare".into(), flag(&t, row, "rare").into());
                o.insert("freq".into(), t.int(row, "frequency").unwrap_or(0).into());
                o.insert("grp".into(), t.int(row, "group").unwrap_or(0).into());
                // Version 0 rows belong to the game without the expansion.
                if t.int(row, "version").unwrap_or(0) == 0 {
                    o.insert("old".into(), true.into());
                }
                if !t.get(row, "classspecific").is_empty() {
                    o.insert("cls".into(), t.get(row, "classspecific").into());
                }
                o.insert("it".into(), json!(list(&t, row, "itype", 7)));
                o.insert("et".into(), json!(list(&t, row, "etype", 5)));
                o.insert("p".into(), json!(self.props(&mods)));
                out.push(Value::Object(o));
            }
        }
        Ok(Value::Array(out))
    }

    fn skills(&self) -> Result<Value> {
        let d = self.data;
        let desc_table = self.table("skilldesc.txt")?;
        let descs: HashMap<&str, &Vec<String>> = desc_table.rows.iter().map(|r| (desc_table.get(r, "skilldesc"), r)).collect();
        let t = self.table("skills.txt")?;
        let mut out = Vec::new();
        // Every formula sent to the page, to find the other skills and the missiles they name.
        let mut formulas: Vec<String> = Vec::new();
        let mut desc_missiles: Vec<String> = Vec::new();
        for row in &t.rows {
            let (Some(id), class) = (t.int(row, "*Id"), t.get(row, "charclass")) else { continue };
            let Some(desc) = descs.get(t.get(row, "skilldesc")).filter(|_| !class.is_empty()) else { continue };
            let dget = |c: &str| desc_table.get(desc, c);
            let int = |c: &str| t.int(row, c).unwrap_or(0);
            let mut o = Map::new();
            self.name(&mut o, dget("str name"));
            o.insert("id".into(), id.into());
            o.insert("cls".into(), class.into());
            o.insert("tab".into(), desc_table.int(desc, "SkillPage").unwrap_or(0).into());
            o.insert("row".into(), desc_table.int(desc, "SkillRow").unwrap_or(0).into());
            o.insert("col".into(), desc_table.int(desc, "SkillColumn").unwrap_or(0).into());
            o.insert("lr".into(), int("reqlevel").into());
            o.insert("max".into(), int("maxlvl").into());
            let reqs: Vec<u16> = list(&t, row, "reqskill", 3).iter().filter_map(|s| d.skill_ref(s)).collect();
            o.insert("req".into(), json!(reqs));
            o.insert("desc".into(), d.text(dget("str long")).into());
            if flag(&t, row, "passive") {
                o.insert("passive".into(), true.into());
            }
            if flag(&t, row, "aura") {
                o.insert("aura".into(), true.into());
            }
            // Always-on passives with a plain linear (ln) or diminishing (dm) formula: [stat, kind, a, b].
            if !t.get(row, "passivestate").is_empty() {
                let mut passives = Vec::new();
                for i in 1..=14 {
                    let (stat, calc) = (t.get(row, &format!("passivestat{i}")), t.get(row, &format!("passivecalc{i}")));
                    let bytes = calc.as_bytes();
                    if stat.is_empty() || bytes.len() != 4 || !(calc.starts_with("ln") || calc.starts_with("dm")) {
                        continue;
                    }
                    let param = |digit: u8| int(&format!("Param{}", digit as char));
                    passives.push(json!([stat, &calc[..2], param(bytes[2]), param(bytes[3])]));
                }
                if !passives.is_empty() {
                    o.insert("pas".into(), passives.into());
                    if !t.get(row, "passiveitype").is_empty() {
                        o.insert("pit".into(), t.get(row, "passiveitype").into());
                    }
                }
            }
            if int("localdelay") > 0 {
                o.insert("delay".into(), round1(int("localdelay") as f64 / 25.0).into());
            }

            // Synergy block of the skill tooltip; calcs that are a plain number or a skill parameter resolve here.
            let calc = |s: &str| -> Option<i64> {
                s.parse().ok().or_else(|| s.strip_prefix("par").and_then(|n| t.int(row, &format!("Param{n}"))))
            };
            let mut synergies = Vec::new();
            for i in 1..=7 {
                let func = dget(&format!("dsc3line{i}"));
                let (a, b) = (d.text(dget(&format!("dsc3texta{i}"))), d.text(dget(&format!("dsc3textb{i}"))));
                let (ca, cb) = (calc(dget(&format!("dsc3calca{i}"))), calc(dget(&format!("dsc3calcb{i}"))));
                // In the "skill: bonus per level" lines the second text is the name of the skill that gives the bonus.
                let b = if matches!(func, "76" | "77" | "79") { d.mention(b) } else { b };
                let line = match (func, ca, cb) {
                    ("40", _, _) => sprintf(&a, &[Arg::Str(b)]),
                    ("76", Some(v), _) => sprintf(&a, &[Arg::Str(b), Arg::Int(v)]),
                    ("77", Some(v), Some(w)) => sprintf(&a, &[Arg::Str(b), Arg::Int(v), Arg::Int(w)]),
                    ("79", Some(v), Some(w)) if w != 0 => sprintf(&a, &[Arg::Str(b), Arg::Str(format!("{}", v as f64 / w as f64))]),
                    ("18", _, _) => a,
                    ("78", _, _) => sprintf(&a, &[Arg::Str(b)]),
                    _ => continue,
                };
                synergies.push(line);
            }
            o.insert("syn".into(), json!(synergies));

            // The tooltip's own lines, as the game stores them: a text with a formula or two. The page works them out
            // (see "skill tooltip formulas" there), so it gets the formulas and every number they can refer to.
            let mut tip = Vec::new();
            for (prefix, count) in [("desc", 6), ("dsc2", 5)] {
                for i in 1..=count {
                    let func = desc_table.int(desc, &format!("{prefix}line{i}")).unwrap_or(0);
                    if func == 0 {
                        continue;
                    }
                    let text = |c: &str| {
                        let key = dget(&format!("{prefix}text{c}{i}"));
                        if key.is_empty() { String::new() } else { d.text(key) }
                    };
                    let (ca, cb) = (dget(&format!("{prefix}calca{i}")).trim_matches('"'), dget(&format!("{prefix}calcb{i}")).trim_matches('"'));
                    formulas.extend([ca.to_string(), cb.to_string()]);
                    tip.push(json!([func, text("a"), text("b"), ca, cb]));
                }
            }
            if !tip.is_empty() {
                let mut calcs = Map::new();
                for (short, col, count) in [("clc", "calc", 10), ("ast", "aurastatcalc", 6), ("pst", "passivecalc", 14)] {
                    for i in 1..=count {
                        let f = t.get(row, &format!("{col}{i}")).trim_matches('"');
                        if !f.is_empty() {
                            formulas.push(f.to_string());
                            calcs.insert(format!("{short}{i}"), f.into());
                        }
                    }
                }
                let cols = |base: &str, per: &str, n: usize| -> Vec<i64> { std::iter::once(int(base)).chain((1..=n).map(|i| int(&format!("{per}{i}")))).collect() };
                let missiles: Vec<&str> = (1..=3).map(|i| dget(&format!("descmissile{i}"))).collect();
                desc_missiles.extend(missiles.iter().filter(|m| !m.is_empty()).map(|m| m.to_lowercase()));
                o.insert("tip".into(), json!({
                    "lines": tip,
                    "key": t.get(row, "skill").to_lowercase(),
                    "par": (1..=20).map(|i| int(&format!("Param{i}"))).collect::<Vec<_>>(),
                    "calc": calcs,
                    "pstat": (1..=14).map(|i| t.get(row, &format!("passivestat{i}"))).collect::<Vec<_>>(),
                    "mis": missiles,
                    "hs": int("HitShift"),
                    "emin": cols("EMin", "EMinLev", 5), "emax": cols("EMax", "EMaxLev", 5),
                    "pmin": cols("MinDam", "MinLevDam", 5), "pmax": cols("MaxDam", "MaxLevDam", 5),
                    "elen": cols("ELen", "ELevLen", 3),
                    "toht": [int("ToHit"), int("LevToHit")],
                    "tohtc": t.get(row, "ToHitCalc").trim_matches('"'),
                    "mana": [int("mana"), int("lvlmana"), int("manashift"), int("minmana")],
                }));
            }

            // Per-level tables: mana cost and the base damage rolled by the skill itself (no synergies or masteries).
            let levels = 1..=SKILL_LEVELS;
            let mana_shift = 2f64.powi(int("manashift") as i32) / 256.0;
            if int("mana") > 0 || int("lvlmana") > 0 {
                let mana: Vec<f64> = levels
                    .clone()
                    .map(|l| round1(((int("mana") + int("lvlmana") * (l - 1)) as f64 * mana_shift).max(int("minmana") as f64)))
                    .collect();
                o.insert("mana".into(), json!(mana));
            }
            let hit_shift = 2f64.powi(int("HitShift") as i32) / 256.0;
            let per = |prefix: &str| [1, 2, 3, 4, 5].map(|i| int(&format!("{prefix}{i}")));
            let element = t.get(row, "EType");
            if !element.is_empty() && (int("EMax") > 0 || per("EMaxLev").iter().any(|v| *v > 0)) {
                let length = |l: i64| {
                    let per = [int("ELevLen1"), int("ELevLen2"), int("ELevLen3"), 0, 0];
                    let span = |from: i64, len: i64| (l - from).clamp(0, len);
                    int("ELen") + per[0] * span(1, 7) + per[1] * span(8, 8) + per[2] * (l - 16).max(0)
                };
                // Poison rolls a per-frame rate that runs for the whole duration.
                let scale = |v: i64, l: i64| {
                    let v = v as f64 * hit_shift;
                    round1(if element == "pois" { v * length(l) as f64 } else { v })
                };
                let min: Vec<f64> = levels.clone().map(|l| scale(by_level(int("EMin"), per("EMinLev"), l), l)).collect();
                let max: Vec<f64> = levels.clone().map(|l| scale(by_level(int("EMax"), per("EMaxLev"), l), l)).collect();
                o.insert("el".into(), element.into());
                o.insert("emin".into(), json!(min));
                o.insert("emax".into(), json!(max));
                if int("ELen") > 0 {
                    let secs: Vec<f64> = levels.clone().map(|l| round1(length(l) as f64 / 25.0)).collect();
                    o.insert("elen".into(), json!(secs));
                }
            }
            if int("MaxDam") > 0 || per("MaxLevDam").iter().any(|v| *v > 0) {
                let min: Vec<f64> = levels.clone().map(|l| round1(by_level(int("MinDam"), per("MinLevDam"), l) as f64 * hit_shift)).collect();
                let max: Vec<f64> = levels.clone().map(|l| round1(by_level(int("MaxDam"), per("MaxLevDam"), l) as f64 * hit_shift)).collect();
                o.insert("pmin".into(), json!(min));
                o.insert("pmax".into(), json!(max));
            }
            if int("ToHit") != 0 || int("LevToHit") != 0 {
                let ar: Vec<i64> = levels.clone().map(|l| int("ToHit") + int("LevToHit") * (l - 1)).collect();
                o.insert("ar".into(), json!(ar));
            }
            out.push(Value::Object(o));
        }
        // What the formulas reach outside their own skill: parameters of other skills (monster skills among them)
        // and a few columns of missiles.
        let quoted = |call: &str| -> Vec<String> {
            let mut names = Vec::new();
            for f in &formulas {
                let mut rest = f.as_str();
                while let Some(at) = rest.find(call) {
                    rest = &rest[at + call.len()..];
                    if let Some(end) = rest.find('\'') {
                        names.push(rest[..end].to_lowercase());
                    }
                }
            }
            names
        };
        let mut params = Map::new();
        for name in quoted("skill('").into_iter().chain(quoted("sklvl('")) {
            if let Some(row) = t.rows.iter().find(|r| t.get(r, "skill").eq_ignore_ascii_case(&name)) {
                params.insert(name, json!((1..=20).map(|i| t.int(row, &format!("Param{i}")).unwrap_or(0)).collect::<Vec<_>>()));
            }
        }
        let mt = self.table("missiles.txt")?;
        let mut missiles = Map::new();
        for name in quoted("miss('").into_iter().chain(desc_missiles) {
            if let Some(row) = mt.rows.iter().find(|r| mt.get(r, "Missile").eq_ignore_ascii_case(&name)) {
                let int = |c: &str| mt.int(row, c).unwrap_or(0);
                let cols = |base: &str, per: &str| -> Vec<i64> { std::iter::once(int(base)).chain((1..=5).map(|i| int(&format!("{per}{i}")))).collect() };
                missiles.insert(name, json!({
                    "par": (1..=5).map(|i| int(&format!("Param{i}"))).collect::<Vec<_>>(), "rang": int("Range"), "hs": int("HitShift"),
                    "emin": cols("EMin", "MinELev"), "emax": cols("EMax", "MaxELev"),
                }));
            }
        }
        Ok(json!({ "list": out, "params": params, "missiles": missiles }))
    }

    fn classes(&self) -> Result<Value> {
        let t = self.table("charstats.txt")?;
        let short = ["Am", "So", "Ne", "Pa", "Ba", "Dr", "As", "Wa"];
        let mut out = Vec::new();
        for (i, class) in self.data.classes.iter().enumerate() {
            let Some(row) = t.rows.iter().find(|r| t.get(r, "class") == class.name) else { continue };
            let int = |c: &str| t.int(row, c).unwrap_or(0);
            let quarter = |c: &str| int(c) as f64 / 4.0;
            let mut o = Map::new();
            self.name(&mut o, &class.name);
            o.insert("c".into(), class.code.as_str().into());
            // The tree names ("Fire Spells") are not keyed by tab, so pair them with the tabs
            // through the words they share with the per-tab item bonus text ("+%d to Fire Skills").
            let english = self.english.unwrap_or(self.data);
            let words = |s: &str| -> Vec<String> {
                s.to_lowercase().split(|c: char| !c.is_alphabetic()).filter(|w| w.len() > 2 && !["skills", "spells", "and", "combat"].contains(w)).map(String::from).collect()
            };
            let keys: Vec<String> = (1..=3).map(|n| format!("SkillCategory{}{n}", short.get(i).copied().unwrap_or(""))).collect();
            let score = |tab: usize, key: &str| {
                let tab_words = words(&english.text(&class.tab_keys[tab]));
                words(&english.text(key)).iter().filter(|w| tab_words.contains(w)).count()
            };
            let orders = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
            let best = orders.iter().max_by_key(|o| (0..3).map(|tab| score(tab, &keys[o[tab]])).sum::<usize>()).unwrap_or(&orders[0]);
            let tabs: Vec<String> = (0..3).map(|tab| self.data.text_opt(&keys[best[tab]]).map(String::from).unwrap_or_else(|| format!("{}", tab + 1))).collect();
            o.insert("tabs".into(), json!(tabs));
            o.insert("base".into(), json!({"str": int("str"), "dex": int("dex"), "int": int("int"), "vit": int("vit"), "stamina": int("stamina"), "hpadd": int("hpadd")}));
            o.insert(
                "gain".into(),
                json!({
                    "life_lvl": quarter("LifePerLevel"), "mana_lvl": quarter("ManaPerLevel"), "stam_lvl": quarter("StaminaPerLevel"),
                    "life_vit": quarter("LifePerVitality"), "mana_enr": quarter("ManaPerMagic"), "stam_vit": quarter("StaminaPerVitality"),
                    "stat_lvl": int("StatPerLevel"), "block": int("BlockFactor"),
                }),
            );
            out.push(Value::Object(o));
        }
        Ok(Value::Array(out))
    }

    /// One cube ingredient or output: `"code,qty=3,mag"` and the like.
    fn cube_part(&self, spec: &str) -> Value {
        let d = self.data;
        let spec = spec.trim_matches('"');
        let mut tokens = spec.split(',');
        let head = tokens.next().unwrap_or("");
        let mut o = Map::new();
        if let Some(base) = d.items.get(head) {
            o.insert("n".into(), d.text(&base.name_key).into());
            o.insert("item".into(), head.into());
        } else if self.types.contains_key(head) {
            o.insert("n".into(), self.type_name(head).into());
            o.insert("type".into(), head.into());
        } else {
            // "any", "useitem", "usetype" (left to the page to word) or a unique / portal name.
            o.insert("n".into(), d.text(head).into());
            o.insert("special".into(), head.into());
        }
        let mut flags = Vec::new();
        for token in tokens {
            match token.split_once('=') {
                Some(("qty", n)) => {
                    o.insert("qty".into(), n.parse::<i64>().unwrap_or(1).into());
                }
                Some((kind @ ("pre" | "suf"), n)) => {
                    let table = if kind == "pre" { &d.prefixes } else { &d.suffixes };
                    let name = n.parse::<usize>().ok().and_then(|i| table.get(i)).map(|e| d.text(&e.name_key));
                    flags.push(format!("{kind}={}", name.unwrap_or_else(|| n.to_string())));
                }
                _ => flags.push(token.to_string()),
            }
        }
        o.insert("f".into(), json!(flags));
        Value::Object(o)
    }

    fn cube(&self) -> Result<Value> {
        let t = self.table("cubemain.txt")?;
        let classes: HashMap<&str, String> = self.data.classes.iter().map(|c| (c.code.as_str(), self.data.text(&c.name))).collect();
        let mut out = Vec::new();
        for row in &t.rows {
            if !flag(&t, row, "enabled") {
                continue;
            }
            let inputs: Vec<Value> = (1..=7).map(|i| t.get(row, &format!("input {i}"))).filter(|s| !s.is_empty()).map(|s| self.cube_part(s)).collect();
            let mut outputs = Vec::new();
            for prefix in ["", "b ", "c "] {
                let spec = t.get(row, &if prefix.is_empty() { "output".to_string() } else { format!("output {}", prefix.trim()) });
                if spec.is_empty() {
                    continue;
                }
                let Value::Object(mut o) = self.cube_part(spec) else { continue };
                for (key, col) in [("lvl", "lvl"), ("plvl", "plvl"), ("ilvl", "ilvl")] {
                    if let Some(v) = t.int(row, &format!("{prefix}{col}")).filter(|v| *v > 0) {
                        o.insert(key.into(), v.into());
                    }
                }
                let mods = mods_of(&t, row, 1..=5, |i| {
                    [format!("{prefix}mod {i}"), format!("{prefix}mod {i} param"), format!("{prefix}mod {i} min"), format!("{prefix}mod {i} max")]
                });
                o.insert("p".into(), json!(self.props(&mods)));
                outputs.push(Value::Object(o));
            }
            if inputs.is_empty() || outputs.is_empty() {
                continue;
            }
            let mut o = Map::new();
            o.insert("n".into(), t.get(row, "description").into());
            o.insert("in".into(), inputs.into());
            o.insert("out".into(), outputs.into());
            if let Some(class) = classes.get(t.get(row, "class")) {
                o.insert("cls".into(), class.as_str().into());
            }
            if !t.get(row, "firstLadderSeason").is_empty() {
                o.insert("lad".into(), true.into());
            }
            out.push(Value::Object(o));
        }
        Ok(Value::Array(out))
    }

    fn monsters(&self) -> Result<Value> {
        let levels = self.table("monlvl.txt")?;
        let hp_at = |level: i64, diff: &str| -> i64 {
            levels.rows.iter().find(|r| levels.int(r, "Level") == Some(level)).and_then(|r| levels.int(r, &format!("L-HP{diff}"))).unwrap_or(0)
        };
        let t = self.table("monstats.txt")?;
        let mut out = Vec::new();
        for row in &t.rows {
            let key = t.get(row, "NameStr");
            // Level 0 rows are traps, pets and other helper objects.
            if !flag(&t, row, "enabled") || !flag(&t, row, "killable") || key.is_empty() || flag(&t, row, "npc") || t.int(row, "Level").unwrap_or(0) == 0 {
                continue;
            }
            if self.data.text_opt(key).is_none() {
                continue;
            }
            let int = |c: &str| t.int(row, c).unwrap_or(0);
            let mut o = Map::new();
            self.name(&mut o, key);
            o.insert("id".into(), t.get(row, "Id").into());
            o.insert("type".into(), t.get(row, "MonType").into());
            let lvl = DIFFICULTIES.map(|d| int(&format!("Level{d}")));
            o.insert("lvl".into(), json!(lvl));
            let mut res = Map::new();
            for (key, col) in [("dm", "ResDm"), ("ma", "ResMa"), ("fi", "ResFi"), ("li", "ResLi"), ("co", "ResCo"), ("po", "ResPo")] {
                res.insert(key.into(), json!(DIFFICULTIES.map(|d| int(&format!("{col}{d}")))));
            }
            o.insert("res".into(), res.into());
            let no_ratio = flag(&t, row, "noRatio");
            let hp: Vec<[i64; 2]> = DIFFICULTIES
                .iter()
                .zip(lvl)
                .map(|(d, l)| {
                    let (min_col, max_col) = if d.is_empty() { ("minHP".into(), "maxHP".into()) } else { (format!("MinHP{d}"), format!("MaxHP{d}")) };
                    let scale = |v: i64| if no_ratio { v } else { v * hp_at(l, d) / 100 };
                    [scale(int(&min_col)), scale(int(&max_col))]
                })
                .collect();
            o.insert("hp".into(), json!(hp));
            o.insert("xp".into(), json!(DIFFICULTIES.map(|d| int(&format!("Exp{d}")))));
            let flags: Vec<&str> = [("lUndead", "undead"), ("hUndead", "undead"), ("demon", "demon"), ("boss", "boss"), ("primeevil", "primeevil")]
                .iter()
                .filter(|(col, _)| flag(&t, row, col))
                .map(|(_, f)| *f)
                .collect();
            o.insert("f".into(), json!(flags));
            // Treasure classes per difficulty: regular, champion, unique, first (quest) kill.
            let tc = DIFFICULTIES.map(|d| ["", "Champ", "Unique", "Quest"].map(|kind| t.get(row, &format!("TreasureClass{kind}{d}")).to_string()));
            o.insert("tc".into(), json!(tc));
            out.push(Value::Object(o));
        }
        Ok(Value::Array(out))
    }

    fn super_uniques(&self) -> Result<Value> {
        let t = self.table("superuniques.txt")?;
        let mut out = Vec::new();
        for row in &t.rows {
            let (key, class) = (t.get(row, "Name"), t.get(row, "Class"));
            if key.is_empty() || class.is_empty() {
                continue;
            }
            let mut o = Map::new();
            self.name(&mut o, key);
            o.insert("base".into(), class.into());
            let id = t.get(row, "Superunique");
            o.insert("id".into(), id.into());
            o.insert("tc".into(), json!(DIFFICULTIES.map(|d| t.get(row, &format!("TC{d}")))));
            if let Some((_, area)) = SUPER_UNIQUE_AREAS.iter().find(|(name, _)| *name == id) {
                o.insert("area".into(), (*area).into());
            }
            o.insert("grp".into(), json!([t.int(row, "MinGrp").unwrap_or(0), t.int(row, "MaxGrp").unwrap_or(0)]));
            out.push(Value::Object(o));
        }
        Ok(Value::Array(out))
    }

    fn areas(&self) -> Result<Value> {
        let t = self.table("levels.txt")?;
        let mut out = Vec::new();
        for row in &t.rows {
            let (Some(id), key) = (t.int(row, "Id"), t.get(row, "LevelName")) else { continue };
            if id == 0 || key.is_empty() {
                continue;
            }
            let mut o = Map::new();
            self.name(&mut o, key);
            o.insert("id".into(), id.into());
            o.insert("act".into(), (t.int(row, "Act").unwrap_or(0) + 1).into());
            o.insert("lvl".into(), json!(DIFFICULTIES.map(|d| t.int(row, &format!("MonLvlEx{d}")).unwrap_or(0))));
            o.insert("wp".into(), t.int(row, "Waypoint").is_some_and(|w| w != 255).into());
            o.insert("mon".into(), json!(list(&t, row, "mon", 25)));
            o.insert("nmon".into(), json!(list(&t, row, "nmon", 25)));
            o.insert("umon".into(), json!(list(&t, row, "umon", 25)));
            out.push(Value::Object(o));
        }
        Ok(Value::Array(out))
    }

    /// What the drop calculator needs: the treasure classes, the quality ratios and the boss lairs.
    fn drops(&self) -> Result<Value> {
        let t = self.table("treasureclassex.txt")?;
        let mut classes = Vec::new();
        for row in &t.rows {
            let name = t.get(row, "Treasure Class");
            if name.is_empty() {
                continue;
            }
            let int = |c: &str| t.int(row, c).unwrap_or(0);
            let entries: Vec<Value> = (1..=10)
                .filter_map(|i| {
                    let item = t.get(row, &format!("Item{i}"));
                    (!item.is_empty()).then(|| json!([item, int(&format!("Prob{i}"))]))
                })
                .collect();
            let mut o = Map::new();
            o.insert("n".into(), name.into());
            if let Some(group) = t.int(row, "group") {
                o.insert("g".into(), group.into());
                o.insert("l".into(), int("level").into());
            }
            o.insert("p".into(), int("Picks").into());
            o.insert("q".into(), json!([int("Unique"), int("Set"), int("Rare"), int("Magic")]));
            o.insert("nd".into(), int("NoDrop").into());
            o.insert("e".into(), entries.into());
            if !t.get(row, "ConditionCalc").is_empty() {
                o.insert("c".into(), t.get(row, "ConditionCalc").trim_matches('"').into());
            }
            classes.push(Value::Object(o));
        }
        // Expansion rows only; the page picks one by base tier and class restriction.
        let t = self.table("itemratio.txt")?;
        let mut ratios = Vec::new();
        for row in t.rows.iter().filter(|r| t.get(r, "Version") == "1") {
            let triple = |name: &str| json!([t.int(row, name).unwrap_or(0), t.int(row, &format!("{name}Divisor")).unwrap_or(1), t.int(row, &format!("{name}Min")).unwrap_or(0)]);
            ratios.push(json!({"uber": flag(&t, row, "Uber"), "cls": flag(&t, row, "Class Specific"), "u": triple("Unique"), "s": triple("Set"), "r": triple("Rare"), "m": triple("Magic")}));
        }
        let mut auto: Vec<&String> = self.types.iter().filter(|(_, t)| t.auto_tc).map(|(code, _)| code).collect();
        auto.sort();
        let lairs: Map<String, Value> = BOSS_AREAS.iter().map(|(id, area)| (id.to_string(), Value::from(*area))).collect();
        Ok(json!({"tc": classes, "ratio": ratios, "auto": auto, "lairs": lairs}))
    }

    fn misc_tables(&self) -> Result<Value> {
        let t = self.table("experience.txt")?;
        let column = self.data.classes.first().map(|c| c.name.clone()).unwrap_or_default();
        let xp: Vec<Value> = t
            .rows
            .iter()
            .filter_map(|r| Some(json!([t.int(r, "Level")?, t.int(r, &column)?, t.int(r, "ExpRatio").unwrap_or(0)])))
            .collect();
        let t = self.table("difficultylevels.txt")?;
        let difficulty: Vec<Value> = t
            .rows
            .iter()
            .filter(|r| !t.get(r, "Name").is_empty())
            .map(|r| {
                json!({
                    "n": t.get(r, "Name"),
                    "res": t.int(r, "ResistPenalty").unwrap_or(0),
                    "xp_loss": t.int(r, "DeathExpPenalty").unwrap_or(0),
                    "static": t.int(r, "StaticFieldMin").unwrap_or(0),
                    "leech_life": t.int(r, "LifeStealDivisor").unwrap_or(0),
                    "leech_mana": t.int(r, "ManaStealDivisor").unwrap_or(0),
                })
            })
            .collect();
        Ok(json!({"xp": xp, "difficulty": difficulty}))
    }

    fn type_list(&self) -> Value {
        let mut o = Map::new();
        for (code, t) in &self.types {
            o.insert(code.clone(), json!({"n": t.name, "p": t.parents, "b": t.body}));
        }
        Value::Object(o)
    }
}

/// The item icons as one script for a self-contained page: `window.D2_ICONS = {key: "data:image/png;base64,…"}`.
pub fn icons_script(files: &GameFiles) -> String {
    let entries: Vec<String> = crate::icons::all(files).map(|(key, png)| format!("{key:?}:\"data:image/png;base64,{}\"", base64(png))).collect();
    format!("window.D2_ICONS = {{{}}};\n", entries.join(","))
}

fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |acc, (i, b)| acc | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// Wraps the reference data into the self-contained HTML page; `icons` is [`icons_script`] or empty.
pub fn render(data: &Value, icons: &str) -> Result<String> {
    // "</" must not appear inside the inline <script> block.
    let payload = serde_json::to_string(data)?.replace("</", "<\\/");
    let i18n = i18n_script().replace("</", "<\\/");
    let storage = STORAGE.replace("</", "<\\/");
    let scripts = format!("<script>\n{i18n}</script>\n<script>\n{storage}</script>\n<script>\n{icons}const DATA = {payload};\n</script>\n<script>\n{APP}</script>");
    Ok(PAGE.replacen(SCRIPTS_PLACEHOLDER, &scripts, 1))
}

/// Collects the reference data for `lang` out of the game files.
/// `owned` is the player's characters and stashes, shown on the page's own tab.
/// `mark_skills` wraps skill names in property lines in invisible marks, which the page turns into links.
pub fn build(files: &GameFiles, lang: &str, owned: Option<Value>, mark_skills: bool) -> Result<Value> {
    let mut data = GameData::load(files, lang, false)?;
    data.mark_skills = mark_skills;
    let english = if lang == "enUS" { None } else { Some(GameData::load(files, "enUS", false)?) };
    let excel = GameFiles::excel_dir(false);

    let mut types = HashMap::new();
    let t = Table::load(files, excel, "itemtypes.txt")?;
    for row in &t.rows {
        let code = t.get(row, "Code");
        if code.is_empty() {
            continue;
        }
        types.insert(
            code.to_string(),
            ItemType {
                name: t.get(row, "ItemType").to_string(),
                body: if flag(&t, row, "Body") { [t.get(row, "BodyLoc1"), t.get(row, "BodyLoc2")].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect() } else { Vec::new() },
                parents: [t.get(row, "Equiv1"), t.get(row, "Equiv2")].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect(),
                max_sockets: [1, 2, 3].map(|i| t.int(row, &format!("MaxSockets{i}")).unwrap_or(0)),
                class: t.get(row, "Class").to_string(),
                rarity: t.int(row, "Rarity").unwrap_or(0),
                auto_tc: flag(&t, row, "TreasureClass"),
            },
        );
    }

    let mut groups = HashMap::new();
    if let Ok(t) = Table::load(files, excel, "propertygroups.txt") {
        for row in &t.rows {
            let mut members = Vec::new();
            for i in 1..=8 {
                let Some(base) = mod_of(&t, row, [&format!("Prop{i}"), &format!("ParMin{i}"), &format!("ModMin{i}"), &format!("ModMax{i}")]) else { continue };
                // A numeric parameter range stands for one alternative per value.
                match (base.param.parse::<i64>(), t.int(row, &format!("ParMax{i}"))) {
                    (Ok(a), Some(b)) if b > a => members.extend((a..=b).map(|p| Mod { param: p.to_string(), ..base.clone() })),
                    _ => members.push(base),
                }
            }
            groups.insert(t.get(row, "code").to_string(), (t.int(row, "PickMode").unwrap_or(0), members));
        }
    }

    let ctx = Ctx { data: &data, english: english.as_ref(), files, excel, types, groups };
    let build_id = files.build_id().unwrap_or_default();
    let labels: Map<String, Value> = [
        ("normal", "strCreateGameNormalText"),
        ("nightmare", "strCreateGameNightmareText"),
        ("hell", "strCreateGameHellText"),
        ("req_level", "ItemStats1p"),
        ("req_str", "ItemStats1e"),
        ("req_dex", "ItemStats1f"),
    ]
    .iter()
    .map(|(k, key)| (k.to_string(), Value::from(data.text(key))))
    .collect();
    let mut skills = ctx.skills()?;
    let all = json!({
        "lang": lang,
        "build": build_id.split_whitespace().next().unwrap_or(""),
        "labels": labels,
        "types": ctx.type_list(),
        "perlevel": ctx.per_level_stats()?,
        "classes": ctx.classes()?,
        "runewords": ctx.runewords()?,
        "socketables": ctx.socketables()?,
        "uniques": ctx.uniques()?,
        "sets": ctx.sets()?,
        "bases": ctx.bases()?,
        "affixes": ctx.affixes()?,
        "skills": skills["list"].take(),
        "skillcalc": skills,
        "cube": ctx.cube()?,
        "monsters": ctx.monsters()?,
        "superuniques": ctx.super_uniques()?,
        "areas": ctx.areas()?,
        "drops": ctx.drops()?,
        "tables": ctx.misc_tables()?,
        "owned": owned,
    });
    Ok(all)
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64() {
        assert_eq!(super::base64(b"a"), "YQ==");
        assert_eq!(super::base64(b"ab"), "YWI=");
        assert_eq!(super::base64(b"abc"), "YWJj");
        assert_eq!(super::base64(&[0xff, 0xfe, 0x00, 0x01]), "//4AAQ==");
    }
}
