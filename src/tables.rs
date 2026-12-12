//! Game tables (`excel/*.txt`) and localized strings needed to name and
//! describe items.

use crate::files::GameFiles;
use anyhow::{anyhow, Context, Result};
use std::collections::HashMap;

/// A tab-separated game table.
pub struct Table {
    cols: HashMap<String, usize>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    /// Loads `<dir>/<name>` out of the game files.
    pub fn load(files: &GameFiles, dir: &str, name: &str) -> Result<Table> {
        let path = format!("{dir}/{name}");
        let text = files.text(&path)?;
        let mut lines = text.lines();
        let header = lines.next().ok_or_else(|| anyhow!("{path} is empty"))?;
        let mut cols = HashMap::new();
        for (i, c) in header.split('\t').enumerate() {
            cols.entry(c.trim().to_string()).or_insert(i);
        }
        let rows = lines.map(|l| l.split('\t').map(|c| c.trim().to_string()).collect()).collect();
        Ok(Table { cols, rows })
    }

    pub fn get<'a>(&self, row: &'a [String], col: &str) -> &'a str {
        self.cols.get(col).and_then(|&i| row.get(i)).map(String::as_str).unwrap_or("")
    }

    pub fn int(&self, row: &[String], col: &str) -> Option<i64> {
        self.get(row, col).parse().ok()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BaseKind {
    Armor,
    Weapon,
    Misc,
}

pub struct BaseItem {
    pub kind: BaseKind,
    pub name_key: String,
    pub item_type: String,
    pub width: u8,
    pub height: u8,
    pub req_str: i64,
    pub req_dex: i64,
    pub level_req: i64,
    /// 0 = weapon, 1 = armor/helm, 2 = shield.
    pub gem_apply_type: i64,
    pub one_hand_damage: Option<(i64, i64)>,
    pub two_hand_damage: Option<(i64, i64)>,
    pub throw_damage: Option<(i64, i64)>,
}



pub struct NamedEntry {
    pub name_key: String,
    pub level_req: i64,
    pub set_key: String,
}

pub struct StatDef {
    pub name: String,
    pub val_shift: u32,
    pub encode: i64,
    pub op: i64,
    pub op_param: u32,
    pub desc_priority: i64,
    pub desc_func: i64,
    pub desc_pos: String,
    pub desc_neg: String,
    pub desc_str2: String,
    pub dgrp: i64,
    pub dgrp_str: String,
}

pub struct SkillDef {
    pub name_key: String,
    pub fallback_name: String,
    pub char_class: String,
    pub req_level: i64,
}

pub struct ClassDef {
    pub name: String,
    pub code: String,
    pub all_skills_key: String,
    pub tab_keys: [String; 3],
    pub class_only_key: String,
}

/// One `func`/`stat` slot of a properties.txt row.
pub struct PropFunc {
    pub func: i64,
    pub stat: Option<u16>,
    pub val: Option<i64>,
}

/// A `(property code, param, min, max)` modifier as found in gems.txt.
#[derive(Clone)]
pub struct Mod {
    pub code: String,
    pub param: String,
    pub min: i64,
    pub max: i64,
}

/// Invisible characters put around a skill name in a property line (see [`GameData::mark_skills`]).
pub const SKILL_MARK: (char, char) = ('\u{2061}', '\u{2062}');

pub struct GameData {
    /// Wrap skill names in property lines in [`SKILL_MARK`] so the reference page can link them.
    pub mark_skills: bool,
    strings: HashMap<String, String>,
    /// The same strings as the game has them: grammatical forms (`[ms]…[fs]…`) and colour codes kept.
    /// Item names are put together from these (see [`crate::names`]).
    raw_strings: HashMap<String, String>,
    runeword_keys: HashMap<u16, String>,
    pub items: HashMap<String, BaseItem>,
    /// Item type code -> internal (English) type name.
    pub item_types: HashMap<String, String>,
    pub uniques: HashMap<u16, NamedEntry>,
    pub set_items: HashMap<u16, NamedEntry>,
    pub prefixes: Vec<NamedEntry>,
    pub suffixes: Vec<NamedEntry>,
    pub rare_prefixes: Vec<String>,
    pub rare_suffixes: Vec<String>,
    pub low_quality: Vec<String>,
    pub stats: HashMap<u16, StatDef>,
    stat_ids: HashMap<String, u16>,
    pub skills: HashMap<u16, SkillDef>,
    /// Lower-cased internal skill name (skills.txt `skill`) -> id.
    pub skill_ids: HashMap<String, u16>,
    /// monstats.txt `*hcIdx` -> name string key.
    pub monster_names: HashMap<i64, String>,
    pub classes: Vec<ClassDef>,
    pub properties: HashMap<String, Vec<PropFunc>>,
    /// gems.txt: item code -> [weapon mods, armor/helm mods, shield mods].
    pub gems: HashMap<String, [Vec<Mod>; 3]>,
    pub hirelings: HashMap<u16, (String, String)>,
    /// Which inventory icon each item uses (empty for game files without icons).
    pub icons: crate::icons::IconIndex,
}

/// Strips colour codes and flattens newlines. Localized strings may carry
/// several grammatical forms (`[ms]…[fs]…[nl]…`); only the first is kept.
pub fn clean(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut forms_seen = 0;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '[' {
            if let Some(close) = chars[i..].iter().position(|&x| x == ']') {
                let inner = &chars[i + 1..i + close];
                if !inner.is_empty() && inner.len() <= 3 && inner.iter().all(|x| x.is_ascii_lowercase()) {
                    forms_seen += 1;
                    if forms_seen > 1 {
                        break;
                    }
                    i += close + 1;
                    continue;
                }
            }
        }
        if c == 'ÿ' && chars.get(i + 1) == Some(&'c') {
            i += 3;
            continue;
        }
        out.push(if c == '\n' || c == '\r' { ' ' } else { c });
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn pair(t: &Table, row: &[String], min: &str, max: &str) -> Option<(i64, i64)> {
    match (t.int(row, min), t.int(row, max)) {
        (Some(a), Some(b)) if b > 0 => Some((a, b)),
        _ => None,
    }
}

impl GameData {
    /// Loads tables from `excel` (or `excel/base` for pre-expansion-pack
    /// characters) and strings from `strings` in the given language.
    pub fn load(files: &GameFiles, lang: &str, base_game: bool) -> Result<GameData> {
        let excel = GameFiles::excel_dir(base_game);

        let mut strings = HashMap::new();
        let mut raw_strings = HashMap::new();
        let mut runeword_keys = HashMap::new();
        let mut lang_seen = false;
        let string_files = files.iter().filter(|(p, _)| p.starts_with("strings/") && p.ends_with(".json"));
        for (path, bytes) in string_files {
            let text = String::from_utf8_lossy(bytes);
            let entries: Vec<serde_json::Value> =
                serde_json::from_str(text.trim_start_matches('\u{feff}')).with_context(|| format!("parsing {path}"))?;
            let is_runes = path == "strings/item-runes.json";
            for e in entries {
                let Some(key) = e.get("Key").and_then(|k| k.as_str()) else { continue };
                let localized = e.get(lang).and_then(|v| v.as_str());
                lang_seen |= localized.is_some();
                let value = localized.filter(|s| !s.is_empty()).or_else(|| e.get("enUS").and_then(|v| v.as_str()));
                if let Some(value) = value {
                    strings.entry(key.to_string()).or_insert_with(|| clean(value));
                    raw_strings.entry(key.to_string()).or_insert_with(|| value.to_string());
                }
                if is_runes && key.starts_with("Runeword") {
                    if let Some(id) = e.get("id").and_then(|v| v.as_u64()) {
                        runeword_keys.insert(id as u16, key.to_string());
                    }
                }
            }
        }
        if !lang_seen {
            return Err(anyhow!("language {lang:?} not found in the string tables (try enUS, ruRU, deDE, …)"));
        }

        let mut items = HashMap::new();
        for (file, kind) in [("armor.txt", BaseKind::Armor), ("weapons.txt", BaseKind::Weapon), ("misc.txt", BaseKind::Misc)] {
            let t = Table::load(files, excel, file)?;
            for row in &t.rows {
                let code = t.get(row, "code");
                if code.is_empty() {
                    continue;
                }
                items.insert(
                    code.to_string(),
                    BaseItem {
                        kind,
                        name_key: t.get(row, "namestr").to_string(),
                        item_type: t.get(row, "type").to_string(),
                        width: t.int(row, "invwidth").unwrap_or(1) as u8,
                        height: t.int(row, "invheight").unwrap_or(1) as u8,
                        req_str: t.int(row, "reqstr").unwrap_or(0),
                        req_dex: t.int(row, "reqdex").unwrap_or(0),
                        level_req: t.int(row, "levelreq").unwrap_or(0),
                        gem_apply_type: t.int(row, "gemapplytype").unwrap_or(0),
                        one_hand_damage: pair(&t, row, "mindam", "maxdam"),
                        two_hand_damage: pair(&t, row, "2handmindam", "2handmaxdam"),
                        throw_damage: pair(&t, row, "minmisdam", "maxmisdam"),
                    },
                );
            }
        }

        let mut item_types = HashMap::new();
        let t = Table::load(files, excel, "itemtypes.txt")?;
        for row in &t.rows {
            let code = t.get(row, "Code");
            if code.is_empty() {
                continue;
            }
            item_types.insert(code.to_string(), t.get(row, "ItemType").to_string());
        }

        let by_id = |file: &str| -> Result<HashMap<u16, NamedEntry>> {
            let t = Table::load(files, excel, file)?;
            let mut map = HashMap::new();
            for row in &t.rows {
                let (Some(id), key) = (t.int(row, "*ID"), t.get(row, "index")) else { continue };
                if key.is_empty() {
                    continue;
                }
                map.insert(
                    id as u16,
                    NamedEntry {
                        name_key: key.to_string(),
                        level_req: t.int(row, "lvl req").unwrap_or(0),
                        set_key: t.get(row, "set").to_string(),
                    },
                );
            }
            Ok(map)
        };
        let uniques = by_id("uniqueitems.txt")?;
        let set_items = by_id("setitems.txt")?;

        // Affix ids are plain row indices (blank separator rows included).
        let affixes = |file: &str| -> Result<Vec<NamedEntry>> {
            let t = Table::load(files, excel, file)?;
            Ok(t.rows
                .iter()
                .map(|row| NamedEntry {
                    name_key: t.get(row, "Name").to_string(),
                    level_req: t.int(row, "levelreq").unwrap_or(0),
                    set_key: String::new(),
                })
                .collect())
        };
        let prefixes = affixes("magicprefix.txt")?;
        let suffixes = affixes("magicsuffix.txt")?;
        let names = |file: &str, col: &str| -> Result<Vec<String>> {
            let t = Table::load(files, excel, file)?;
            Ok(t.rows.iter().map(|row| t.get(row, col).to_string()).collect())
        };
        let rare_prefixes = names("rareprefix.txt", "name")?;
        let rare_suffixes = names("raresuffix.txt", "name")?;
        let low_quality = names("lowqualityitems.txt", "name").unwrap_or_default();

        let mut stats = HashMap::new();
        let mut stat_ids = HashMap::new();
        let t = Table::load(files, excel, "itemstatcost.txt")?;
        for row in &t.rows {
            let Some(id) = t.int(row, "*ID") else { continue };
            let name = t.get(row, "Stat").to_string();
            stat_ids.insert(name.clone(), id as u16);
            stats.insert(
                id as u16,
                StatDef {
                    name,
                    val_shift: t.int(row, "ValShift").unwrap_or(0) as u32,
                    encode: t.int(row, "Encode").unwrap_or(0),
                    op: t.int(row, "op").unwrap_or(0),
                    op_param: t.int(row, "op param").unwrap_or(0) as u32,
                    desc_priority: t.int(row, "descpriority").unwrap_or(0),
                    desc_func: t.int(row, "descfunc").unwrap_or(0),
                    desc_pos: t.get(row, "descstrpos").to_string(),
                    desc_neg: t.get(row, "descstrneg").to_string(),
                    desc_str2: t.get(row, "descstr2").to_string(),
                    dgrp: t.int(row, "dgrp").unwrap_or(0),
                    dgrp_str: t.get(row, "dgrpstrpos").to_string(),
                },
            );
        }

        let mut skill_desc = HashMap::new();
        let t = Table::load(files, excel, "skilldesc.txt")?;
        for row in &t.rows {
            skill_desc.insert(t.get(row, "skilldesc").to_string(), t.get(row, "str name").to_string());
        }
        let mut skills = HashMap::new();
        let mut skill_ids = HashMap::new();
        let t = Table::load(files, excel, "skills.txt")?;
        for row in &t.rows {
            let Some(id) = t.int(row, "*Id") else { continue };
            skill_ids.insert(t.get(row, "skill").to_lowercase(), id as u16);
            skills.insert(
                id as u16,
                SkillDef {
                    name_key: skill_desc.get(t.get(row, "skilldesc")).cloned().unwrap_or_default(),
                    fallback_name: t.get(row, "skill").to_string(),
                    char_class: t.get(row, "charclass").to_string(),
                    req_level: t.int(row, "reqlevel").unwrap_or(1),
                },
            );
        }

        let mut monster_names = HashMap::new();
        if let Ok(t) = Table::load(files, excel, "monstats.txt") {
            for row in &t.rows {
                if let Some(id) = t.int(row, "*hcIdx") {
                    monster_names.insert(id, t.get(row, "NameStr").to_string());
                }
            }
        }

        // Class index -> code, taken from playerclass.txt ("Expansion" separator rows skipped).
        let mut class_codes = HashMap::new();
        let t = Table::load(files, excel, "playerclass.txt")?;
        for row in &t.rows {
            let (name, code) = (t.get(row, "Player Class"), t.get(row, "Code"));
            if !code.is_empty() {
                class_codes.insert(name.to_string(), code.to_string());
            }
        }
        let mut classes = Vec::new();
        let t = Table::load(files, excel, "charstats.txt")?;
        for row in &t.rows {
            let name = t.get(row, "class");
            if name.is_empty() || name == "Expansion" {
                continue;
            }
            classes.push(ClassDef {
                name: name.to_string(),
                code: class_codes.get(name).cloned().unwrap_or_default(),
                all_skills_key: t.get(row, "StrAllSkills").to_string(),
                tab_keys: ["StrSkillTab1", "StrSkillTab2", "StrSkillTab3"].map(|c| t.get(row, c).to_string()),
                class_only_key: t.get(row, "StrClassOnly").to_string(),
            });
        }

        let mut properties = HashMap::new();
        let t = Table::load(files, excel, "properties.txt")?;
        for row in &t.rows {
            let code = t.get(row, "code");
            if code.is_empty() {
                continue;
            }
            let mut funcs = Vec::new();
            for i in 1..=7 {
                let Some(func) = t.int(row, &format!("func{i}")) else { continue };
                funcs.push(PropFunc {
                    func,
                    stat: stat_ids.get(t.get(row, &format!("stat{i}"))).copied(),
                    val: t.int(row, &format!("val{i}")),
                });
            }
            properties.insert(code.to_string(), funcs);
        }

        let mut gems = HashMap::new();
        let t = Table::load(files, excel, "gems.txt")?;
        for row in &t.rows {
            let code = t.get(row, "code");
            if code.is_empty() {
                continue;
            }
            let group = |prefix: &str| -> Vec<Mod> {
                (1..=3)
                    .filter_map(|i| {
                        let code = t.get(row, &format!("{prefix}Mod{i}Code"));
                        (!code.is_empty()).then(|| Mod {
                            code: code.to_string(),
                            param: t.get(row, &format!("{prefix}Mod{i}Param")).to_string(),
                            min: t.int(row, &format!("{prefix}Mod{i}Min")).unwrap_or(0),
                            max: t.int(row, &format!("{prefix}Mod{i}Max")).unwrap_or(0),
                        })
                    })
                    .collect()
            };
            gems.insert(code.to_string(), [group("weapon"), group("helm"), group("shield")]);
        }

        let mut hirelings = HashMap::new();
        if let Ok(t) = Table::load(files, excel, "hireling.txt") {
            for row in &t.rows {
                if let Some(id) = t.int(row, "Id") {
                    hirelings
                        .entry(id as u16)
                        .or_insert_with(|| (t.get(row, "Hireling").to_string(), t.get(row, "NameFirst").to_string()));
                }
            }
        }

        Ok(GameData {
            mark_skills: false,
            icons: crate::icons::IconIndex::load(files),
            strings,
            raw_strings,
            runeword_keys,
            items,
            item_types,
            uniques,
            set_items,
            prefixes,
            suffixes,
            rare_prefixes,
            rare_suffixes,
            low_quality,
            stats,
            stat_ids,
            skills,
            skill_ids,
            monster_names,
            classes,
            properties,
            gems,
            hirelings,
        })
    }

    /// Localized string for a key, or the key itself when there is no translation.
    pub fn text(&self, key: &str) -> String {
        self.strings.get(key).cloned().unwrap_or_else(|| key.to_string())
    }

    /// A string as the game has it, forms and all (the key itself when there is none).
    pub fn raw(&self, key: &str) -> String {
        self.raw_strings.get(key).cloned().unwrap_or_else(|| key.to_string())
    }

    pub fn text_opt(&self, key: &str) -> Option<&str> {
        self.strings.get(key).map(String::as_str)
    }

    pub fn stat_id(&self, name: &str) -> Option<u16> {
        self.stat_ids.get(name).copied()
    }

    pub fn runeword_name(&self, id: u16) -> Option<String> {
        self.runeword_keys.get(&id).map(|k| self.text(k))
    }

    /// Resolves a skill reference as the tables spell it: a numeric id or an internal name.
    pub fn skill_ref(&self, s: &str) -> Option<u16> {
        s.parse().ok().or_else(|| self.skill_ids.get(&s.to_lowercase()).copied())
    }

    /// A skill's name as it goes into a property line: marked when the page asked for it.
    pub fn skill_mention(&self, id: u16) -> String {
        self.mention(self.skill_name(id))
    }

    pub fn mention(&self, name: String) -> String {
        if self.mark_skills { format!("{}{name}{}", SKILL_MARK.0, SKILL_MARK.1) } else { name }
    }

    pub fn skill_name(&self, id: u16) -> String {
        match self.skills.get(&id) {
            Some(s) => self.text_opt(&s.name_key).map(String::from).unwrap_or_else(|| s.fallback_name.clone()),
            None => format!("skill #{id}"),
        }
    }
}
