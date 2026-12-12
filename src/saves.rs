//! Reading character saves (`.d2s`) and shared stashes (`.d2i`) from their bytes.

use crate::dump;
use crate::files::GameFiles;
use crate::tables::GameData;
use anyhow::{anyhow, Context, Result};
use d2s::{CharacterFlags, D2Save, D2StashSave, GameVersion, TxtData};
use serde_json::{json, Value};
use std::collections::HashSet;

pub fn is_base_game(save: &D2Save) -> bool {
    save.character.preview.game_version != GameVersion::ReignOfTheWarlock
}

/// The five tables the save parser needs, out of the given table folder.
fn txt_data(files: &GameFiles, base_game: bool, version: u32) -> Result<TxtData> {
    let dir = GameFiles::excel_dir(base_game);
    let t = |name: &str| files.text(&format!("{dir}/{name}"));
    Ok(TxtData::from_strings(
        version,
        &t("itemtypes.txt")?,
        &t("itemstatcost.txt")?,
        &t("weapons.txt")?,
        &t("armor.txt")?,
        &t("misc.txt")?,
    )?)
}

/// Parses a character save. Also returns the tables it was read with, which its shared stash needs too.
pub fn load_save(bytes: &[u8], files: &GameFiles) -> Result<(D2Save, TxtData)> {
    // The header tells which table set (expansion pack or base game) the items use.
    let version = u32::from_le_bytes(bytes.get(4..8).ok_or_else(|| anyhow!("the save is too short"))?.try_into()?);
    let mut txt = txt_data(files, false, version)?;
    let mut save = D2Save::from_bytes_with(bytes, &txt)?;
    if is_base_game(&save) {
        txt = txt_data(files, true, version)?;
        save = D2Save::from_bytes_with(bytes, &txt)?;
    }
    Ok((save, txt))
}

pub fn load_stash(bytes: &[u8], txt: &TxtData) -> Result<D2StashSave> {
    Ok(D2StashSave::from_bytes_with(bytes, txt)?)
}

/// File name of the shared stash a character uses.
pub fn shared_stash_name(save: &D2Save) -> String {
    let core = if save.character.flags.contains(CharacterFlags::HARDCORE) { "HardCore" } else { "SoftCore" };
    let prefix = if is_base_game(save) { "" } else { "Modern" };
    format!("{prefix}SharedStash{core}V2.d2i")
}

/// A save file handed in by name.
pub struct SaveBytes<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
}

/// Everything the player owns: one dump per character plus each shared stash once.
/// Characters that share a stash file can trade freely, so that file names their item pool.
/// `characters` should come most recently played first; `stashes` are looked up by file name.
/// Unreadable saves are skipped and reported through `warn`.
pub fn owned_items(
    files: &GameFiles,
    characters: &[SaveBytes],
    stashes: &[SaveBytes],
    lang: &str,
    mark_skills: bool,
    warn: &mut dyn FnMut(String),
) -> Result<Value> {
    let mut out_chars = Vec::new();
    let mut out_stashes: Vec<Value> = Vec::new();
    let mut seen = HashSet::new();
    for c in characters {
        let (save, txt) = match load_save(c.bytes, files) {
            Ok(loaded) => loaded,
            Err(e) => {
                warn(format!("skipping {}: {e:#}", c.name));
                continue;
            }
        };
        let mut data = GameData::load(files, lang, is_base_game(&save))?;
        data.mark_skills = mark_skills;
        let pool = shared_stash_name(&save);
        let stash_file = stashes.iter().find(|s| s.name.eq_ignore_ascii_case(&pool));
        let stash = match stash_file {
            Some(s) if seen.insert(pool.clone()) => Some(load_stash(s.bytes, &txt).with_context(|| format!("parsing {}", s.name))?),
            _ => None,
        };
        let mut dump = dump::build(&data, &save, c.name, stash.as_ref().map(|s| (s, pool.as_str())));
        if let Some(shared) = dump.shared_stash.take() {
            out_stashes.push(serde_json::to_value(shared)?);
        }
        let mut value = serde_json::to_value(dump)?;
        value["pool"] = pool.into();
        out_chars.push(value);
    }
    Ok(json!({ "characters": out_chars, "stashes": out_stashes }))
}
