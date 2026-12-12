//! Turns raw item stats into the property lines the game shows in a tooltip.

use crate::tables::{GameData, Mod, StatDef};
use std::collections::HashSet;

/// An item stat with the save-file value shift already removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawStat {
    pub id: u16,
    pub param: i64,
    pub value: i64,
}

pub enum Arg {
    Int(i64),
    Str(String),
}

/// Minimal printf: `%d %i %u %s` (with an optional `+` flag), `%%`, and the
/// positional `%0`…`%9` form the localized strings use.
pub fn sprintf(template: &str, args: &[Arg]) -> String {
    let mut out = String::new();
    let mut next = 0;
    let mut chars = template.chars().peekable();
    let push = |out: &mut String, arg: Option<&Arg>, plus: bool| match arg {
        Some(Arg::Int(v)) if plus && *v >= 0 => out.push_str(&format!("+{v}")),
        Some(Arg::Int(v)) => out.push_str(&v.to_string()),
        Some(Arg::Str(s)) => out.push_str(s),
        None => {}
    };
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut plus = false;
        if chars.peek() == Some(&'+') {
            plus = true;
            chars.next();
        }
        match chars.peek().copied() {
            Some('%') => {
                chars.next();
                out.push('%');
            }
            Some(d) if d.is_ascii_digit() => {
                chars.next();
                push(&mut out, args.get(d as usize - '0' as usize), plus);
            }
            Some('d' | 'i' | 'u' | 's') => {
                chars.next();
                push(&mut out, args.get(next), plus);
                next += 1;
            }
            _ => out.push('%'),
        }
    }
    out
}

/// Adds `extra` into `into`, summing values of plain stats that share id and param.
pub fn merge(data: &GameData, into: &mut Vec<RawStat>, extra: &[RawStat]) {
    for s in extra {
        let summable = data.stats.get(&s.id).is_none_or(|d| d.encode == 0 || d.encode == 1);
        match into.iter_mut().find(|x| summable && x.id == s.id && x.param == s.param) {
            Some(existing) => existing.value += s.value,
            None => into.push(*s),
        }
    }
}

/// Which end of a modifier's random range to take.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Lo,
    Hi,
}

/// Expands gems.txt-style property modifiers into stats. Modifiers that cannot
/// be expressed as stats are returned as readable text instead.
pub fn mods_to_stats(data: &GameData, mods: &[Mod]) -> (Vec<RawStat>, Vec<String>) {
    mods_to_stats_pick(data, mods, Pick::Lo)
}

/// Like [`mods_to_stats`], rolling every random range to its lowest or highest value.
pub fn mods_to_stats_pick(data: &GameData, mods: &[Mod], pick: Pick) -> (Vec<RawStat>, Vec<String>) {
    mods_to_stats_at(data, mods, pick, 0)
}

/// Highest level a chance-to-cast skill reaches when the item's level sets it.
const CAST_LEVEL_CAP: i64 = 20;

/// Like [`mods_to_stats_pick`] for an item of the given level (0 when unknown), which
/// sets the level of chance-to-cast skills the tables leave at 0.
pub fn mods_to_stats_at(data: &GameData, mods: &[Mod], pick: Pick, item_level: i64) -> (Vec<RawStat>, Vec<String>) {
    let mut stats = Vec::new();
    let mut other = Vec::new();
    let raw_text = |m: &Mod| {
        let param = if m.param.is_empty() { String::new() } else { format!(" [{}]", m.param) };
        if m.min == m.max {
            format!("{}{param} {}", m.code, m.min)
        } else {
            format!("{}{param} {}-{}", m.code, m.min, m.max)
        }
    };
    for m in mods {
        // A few table rows capitalize the code ("Gethit-skill").
        let Some(funcs) = data.properties.get(&m.code).or_else(|| data.properties.get(&m.code.to_lowercase())) else {
            other.push(raw_text(m));
            continue;
        };
        let value = if pick == Pick::Lo { m.min } else { m.max };
        let param = m.param.parse::<i64>().unwrap_or(0);
        let skill = data.skill_ref(&m.param).map(i64::from);
        let mut last_stat = None;
        let mut ok = !funcs.is_empty();
        let mut produced = Vec::new();
        for f in funcs {
            let stat = f.stat.or(last_stat);
            match (f.func, stat) {
                (1 | 2 | 3 | 4 | 8 | 13, Some(id)) => produced.push(RawStat { id, param, value }),
                (5, _) => produced.extend(data.stat_id("mindamage").map(|id| RawStat { id, param: 0, value })),
                (6, _) => produced.extend(data.stat_id("maxdamage").map(|id| RawStat { id, param: 0, value })),
                (7, _) => {
                    for name in ["item_maxdamage_percent", "item_mindamage_percent"] {
                        produced.extend(data.stat_id(name).map(|id| RawStat { id, param: 0, value }));
                    }
                }
                // Skill tab: the tables count tabs 0, 1, 2, … across classes; the stat wants class * 8 + tab.
                (10, Some(id)) => produced.push(RawStat { id, param: param / 3 * 8 + param % 3, value }),
                // Chance to cast: min is the chance, max the skill level.
                (11, Some(id)) => match skill {
                    Some(skill) => {
                        let level = if m.max == 0 && item_level > 0 {
                            let req = data.skills.get(&(skill as u16)).map_or(1, |s| s.req_level);
                            ((item_level - req) / 4 + 1).clamp(1, CAST_LEVEL_CAP)
                        } else {
                            m.max
                        };
                        produced.push(RawStat { id, param: skill << 6 | (level & 63), value: m.min })
                    }
                    None => ok = false,
                },
                (14, Some(id)) => {
                    produced.push(RawStat { id, param: 0, value: if m.min == 0 && m.max == 0 { param } else { value } })
                }
                (15, Some(id)) => produced.push(RawStat { id, param: 0, value: m.min }),
                (16, Some(id)) => produced.push(RawStat { id, param: 0, value: m.max }),
                // Per-level bonuses keep their rate in the parameter (a few rows put it in min/max instead).
                (17, Some(id)) => produced.push(RawStat { id, param: 0, value: if m.param.is_empty() { value } else { param } }),
                // Charges: min is the charge count, max the skill level.
                (19, Some(id)) => match skill {
                    Some(skill) => {
                        let charges = m.min.abs() & 0xFF;
                        produced.push(RawStat { id, param: skill << 6 | (m.max.abs() & 63), value: charges | charges << 8 })
                    }
                    None => ok = false,
                },
                (20, _) => produced.extend(data.stat_id("item_indesctructible").map(|id| RawStat { id, param: 0, value: 1 })),
                (21, Some(id)) => produced.push(RawStat { id, param: f.val.unwrap_or(0), value }),
                (22, Some(id)) => produced.push(RawStat { id, param: skill.unwrap_or(param), value }),
                (24, Some(id)) => produced.push(RawStat { id, param, value }),
                _ => ok = false,
            }
            last_stat = stat;
        }
        if !ok {
            other.push(raw_text(m));
            continue;
        }
        // Each poison source counts once, so stacked durations average out like in game.
        if let (Some(len), Some(count)) = (data.stat_id("poisonlength"), data.stat_id("poison_count")) {
            if produced.iter().any(|s| s.id == len) {
                produced.push(RawStat { id: count, param: 0, value: 1 });
            }
        }
        merge(data, &mut stats, &produced);
    }
    (stats, other)
}

/// Splits a line into its text skeleton and the numbers in it.
fn split_numbers(line: &str) -> (String, Vec<String>) {
    let mut skeleton = String::new();
    let mut numbers = Vec::new();
    let mut current = String::new();
    for c in line.chars() {
        if c.is_ascii_digit() || (c == '.' && !current.is_empty()) {
            current.push(c);
        } else {
            if !current.is_empty() {
                skeleton.push('\u{0}');
                numbers.push(std::mem::take(&mut current));
            }
            skeleton.push(c);
        }
    }
    if !current.is_empty() {
        skeleton.push('\u{0}');
        numbers.push(current);
    }
    (skeleton, numbers)
}

/// Combines the tooltip lines of the lowest and the highest roll into lines
/// that show the varying numbers as `(low-high)`.
/// Takes `(line, key)` pairs as [`describe_keyed`] gives them; every line keeps its key.
pub fn merge_keyed_ranges(lo: &[(String, String)], hi: &[(String, String)]) -> Vec<(String, String)> {
    if lo.len() != hi.len() {
        let mut out = lo.to_vec();
        out.extend(hi.iter().filter(|l| !lo.iter().any(|x| x.0 == l.0)).cloned());
        return out;
    }
    let mut out = Vec::new();
    for ((a, key), (b, key_b)) in lo.iter().zip(hi) {
        let ((skel_a, nums_a), (skel_b, nums_b)) = (split_numbers(a), split_numbers(b));
        if a == b {
            out.push((a.clone(), key.clone()));
        } else if skel_a != skel_b {
            out.push((a.clone(), key.clone()));
            out.push((b.clone(), key_b.clone()));
        } else {
            let mut nums = nums_a.iter().zip(&nums_b);
            let mut line = String::new();
            for c in skel_a.chars() {
                if c != '\u{0}' {
                    line.push(c);
                } else if let Some((x, y)) = nums.next() {
                    line.push_str(&if x == y { x.clone() } else { format!("({x}-{y})") });
                }
            }
            out.push((line, key.clone()));
        }
    }
    out
}

struct Ctx<'a> {
    data: &'a GameData,
    stats: &'a [RawStat],
    used: HashSet<usize>,
    /// `(priority, line, key)`.
    lines: Vec<(i64, String, String)>,
}

impl Ctx<'_> {
    fn find(&self, name: &str) -> Option<(usize, RawStat)> {
        let id = self.data.stat_id(name)?;
        self.stats.iter().enumerate().find(|(i, s)| s.id == id && !self.used.contains(i)).map(|(i, s)| (i, *s))
    }

    fn priority(&self, id: u16) -> i64 {
        self.data.stats.get(&id).map_or(0, |d| d.desc_priority)
    }

    fn hide(&mut self, name: &str) {
        if let Some((i, _)) = self.find(name) {
            self.used.insert(i);
        }
    }

    /// Collapses a min/max pair into the game's "Adds X-Y … damage" line.
    fn range(&mut self, min: &str, max: &str, range_key: &str, single_key: &str) {
        let (Some((i, a)), Some((j, b))) = (self.find(min), self.find(max)) else { return };
        if a.value > b.value {
            return; // the game lists such a pair as two separate lines
        }
        let line = if a.value == b.value && self.data.text_opt(single_key).is_some() {
            sprintf(&self.data.text(single_key), &[Arg::Int(a.value)])
        } else {
            sprintf(&self.data.text(range_key), &[Arg::Int(a.value), Arg::Int(b.value)])
        };
        self.lines.push((self.priority(a.id), line, max.to_string()));
        self.used.extend([i, j]);
    }
}

/// Describes `stats` as tooltip lines, ordered like the game orders them.
/// `char_level` is used to resolve "per character level" bonuses.
pub fn describe(data: &GameData, stats: &[RawStat], char_level: Option<u32>) -> Vec<String> {
    describe_keyed(data, stats, char_level).into_iter().map(|(line, _)| line).collect()
}

/// Stats whose parameter says what the bonus is for (a class, a skill tab, a skill).
const PARAM_NAMED: [i64; 5] = [13, 14, 16, 27, 28];

/// [`describe`] with, next to each line, the key of what it states: the stat's name
/// (`item_magicbonus`), with its parameter where that names the thing (`item_singleskill:54`),
/// several names joined by commas for a group line ("All Resistances"), the high end's stat
/// for a damage range. Empty for the lines that state no single number (poison, chance to cast, charges).
pub fn describe_keyed(data: &GameData, stats: &[RawStat], char_level: Option<u32>) -> Vec<(String, String)> {
    let mut c = Ctx { data, stats, used: HashSet::new(), lines: Vec::new() };

    // Enhanced damage is stored as a min% / max% pair.
    if let (Some((i, a)), Some((j, _))) = (c.find("item_maxdamage_percent"), c.find("item_mindamage_percent")) {
        c.lines.push((c.priority(a.id), sprintf(&data.text("strModEnhancedDamage"), &[Arg::Int(a.value)]), "item_maxdamage_percent".into()));
        c.used.extend([i, j]);
    }
    // Flat damage is duplicated for two-handed and thrown attacks; show it once.
    for (primary, dupes) in [("mindamage", ["secondary_mindamage", "item_throw_mindamage"]), ("maxdamage", ["secondary_maxdamage", "item_throw_maxdamage"])] {
        if let Some((_, p)) = c.find(primary) {
            for d in dupes {
                if c.find(d).is_some_and(|(_, s)| s.value == p.value) {
                    c.hide(d);
                }
            }
        }
    }
    c.range("mindamage", "maxdamage", "strModMinDamageRange", "");
    c.range("firemindam", "firemaxdam", "strModFireDamageRange", "strModFireDamage");
    c.range("lightmindam", "lightmaxdam", "strModLightningDamageRange", "strModLightningDamage");
    c.range("magicmindam", "magicmaxdam", "strModMagicDamageRange", "strModMagicDamage");
    if c.find("coldmindam").is_some() && c.find("coldmaxdam").is_some() {
        c.range("coldmindam", "coldmaxdam", "strModColdDamageRange", "strModColdDamage");
        c.hide("coldlength");
    }
    if let (Some((i, min)), Some((j, max)), Some((k, len))) = (c.find("poisonmindam"), c.find("poisonmaxdam"), c.find("poisonlength")) {
        let count = c.find("poison_count").map_or(1, |(_, s)| s.value.max(1));
        let frames = len.value / count;
        let (lo, hi) = ((min.value * frames + 128) / 256, (max.value * frames + 128) / 256);
        let seconds = Arg::Int((frames + 12) / 25);
        let line = if lo == hi {
            sprintf(&data.text("strModPoisonDamage"), &[Arg::Int(lo), seconds])
        } else {
            sprintf(&data.text("strModPoisonDamageRange"), &[Arg::Int(lo), Arg::Int(hi), seconds])
        };
        c.lines.push((c.priority(min.id), line, String::new()));
        c.used.extend([i, j, k]);
        c.hide("poison_count");
    }

    // Description groups: "All Resistances", "all Attributes".
    let mut groups: Vec<i64> = data.stats.values().map(|d| d.dgrp).filter(|g| *g > 0).collect();
    groups.sort();
    groups.dedup();
    for g in groups {
        let mut members: Vec<(&u16, &StatDef)> = data.stats.iter().filter(|(_, d)| d.dgrp == g).collect();
        members.sort_by_key(|(id, _)| **id);
        let found: Vec<(usize, RawStat)> = members
            .iter()
            .filter_map(|(id, _)| stats.iter().enumerate().find(|(i, s)| s.id == **id && !c.used.contains(i)).map(|(i, s)| (i, *s)))
            .collect();
        if found.len() != members.len() || found.iter().any(|(_, s)| s.value != found[0].1.value) {
            continue;
        }
        let priority = members.iter().map(|(_, d)| d.desc_priority).max().unwrap_or(0);
        let key = members.iter().map(|(_, d)| d.name.as_str()).collect::<Vec<_>>().join(",");
        c.lines.push((priority, sprintf(&data.text(&members[0].1.dgrp_str), &[Arg::Int(found[0].1.value)]), key));
        c.used.extend(found.iter().map(|(i, _)| *i));
    }

    for (i, s) in stats.iter().enumerate() {
        if c.used.contains(&i) {
            continue;
        }
        let Some(def) = data.stats.get(&s.id) else { continue };
        if let Some(line) = describe_one(data, def, s, char_level) {
            let key = match def.desc_func {
                15 | 24 => String::new(),
                f if PARAM_NAMED.contains(&f) => format!("{}:{}", def.name, s.param),
                _ => def.name.clone(),
            };
            c.lines.push((def.desc_priority, line, key));
        }
    }

    c.lines.sort_by_key(|(priority, ..)| -priority);
    c.lines.into_iter().map(|(_, line, key)| (line, key)).collect()
}

fn describe_one(data: &GameData, def: &StatDef, s: &RawStat, char_level: Option<u32>) -> Option<String> {
    let key = if s.value < 0 && !def.desc_neg.is_empty() { &def.desc_neg } else { &def.desc_pos };
    if key.is_empty() {
        return None;
    }
    let template = data.text(key);
    let skill = (s.param >> 6) as u16;
    let level = s.param & 63;
    let class_of = |skill_id: u16| -> Option<&crate::tables::ClassDef> {
        let code = &data.skills.get(&skill_id)?.char_class;
        data.classes.iter().find(|c| !code.is_empty() && c.code == *code)
    };
    let line = match def.desc_func {
        5 => sprintf(&template, &[Arg::Int(s.value * 100 / 128)]),
        // Self-repair: 100 units mend one durability point per second.
        11 if s.value >= 100 => sprintf(&template, &[Arg::Int(s.value / 100)]),
        11 => sprintf(&data.text("ModStre9u"), &[Arg::Int(1), Arg::Int(100 / s.value.max(1))]),
        12 if !template.contains('%') => template,
        13 => {
            let class = data.classes.get(s.param as usize)?;
            sprintf(&data.text(&class.all_skills_key), &[Arg::Int(s.value)])
        }
        14 => {
            let class = data.classes.get((s.param / 8) as usize)?;
            let tab = class.tab_keys.get((s.param % 8) as usize)?;
            format!("{} {}", sprintf(&data.text(tab), &[Arg::Int(s.value)]), data.text(&class.class_only_key))
        }
        15 => sprintf(&template, &[Arg::Int(s.value), Arg::Int(level), Arg::Str(data.skill_mention(skill))]),
        16 => sprintf(&template, &[Arg::Int(s.value), Arg::Str(data.skill_mention(s.param as u16))]),
        22 | 23 => {
            let name = data.monster_names.get(&s.param).map(|k| data.text(k)).unwrap_or_else(|| format!("#{}", s.param));
            sprintf(&template, &[Arg::Int(s.value), Arg::Str(name)])
        }
        24 => sprintf(
            &template,
            &[Arg::Int(level), Arg::Str(data.skill_mention(skill)), Arg::Int(s.value & 0xFF), Arg::Int(s.value >> 8 & 0xFF)],
        ),
        27 => {
            let id = s.param as u16;
            let only = class_of(id).map(|c| data.text(&c.class_only_key)).unwrap_or_default();
            sprintf(&template, &[Arg::Int(s.value), Arg::Str(data.skill_mention(id)), Arg::Str(only)]).trim_end().to_string()
        }
        28 => sprintf(&template, &[Arg::Int(s.value), Arg::Str(data.skill_mention(s.param as u16))]),
        _ if matches!(def.op, 2 | 4 | 5) => {
            // "Per character level" bonus, stored in 1/2^op_param units per level.
            let note = data.text(&def.desc_str2);
            match char_level {
                Some(lvl) => format!("{} {note}", sprintf(&template, &[Arg::Int((s.value * lvl as i64) >> def.op_param)])),
                None => {
                    let per_level = s.value as f64 / (1u64 << def.op_param) as f64;
                    // A template with a literal "+" already carries the sign.
                    let rate = if template.contains("%+") { format!("{per_level:+}/lvl") } else { format!("{per_level}/lvl") };
                    format!("{} {note}", sprintf(&template, &[Arg::Str(rate)]))
                }
            }
        }
        _ => sprintf(&template, &[Arg::Int(s.value)]),
    };
    Some(line)
}
