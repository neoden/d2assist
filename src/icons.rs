//! Inventory icons: the game's `.sprite` images turned into PNG, and which icon an item uses.
//!
//! The icons are the ones of the game's low-end graphics setting
//! (`data/hd/global/ui/items/<kind>/<group>/<name>.lowend.sprite`), stored in the
//! game files as `icons/<group>/<name>.png`. `data/hd/items/{items,uniques,sets}.json`
//! say which icon a base item (by code), a unique and a set item (by name) use.

use crate::files::GameFiles;
use anyhow::{bail, Result};
use flate2::{write::ZlibEncoder, Compression};
use std::collections::{HashMap, HashSet};
use std::io::Write;

/// A `.sprite` image (`SpA1`: a 40-byte header, then RGBA pixels, frames side by side)
/// as a PNG of its first frame.
pub fn sprite_to_png(data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 40 || &data[..4] != b"SpA1" {
        bail!("not a sprite");
    }
    let u16_at = |o: usize| u16::from_le_bytes([data[o], data[o + 1]]) as usize;
    let u32_at = |o: usize| u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as usize;
    let (frame_width, width, height) = (u16_at(6), u32_at(8), u32_at(12));
    let pixels = &data[40..];
    if frame_width == 0 || frame_width > width || height == 0 || pixels.len() < width * height * 4 {
        bail!("bad sprite size {frame_width}/{width}x{height}");
    }
    let rows = (0..height).map(|y| &pixels[y * width * 4..(y * width + frame_width) * 4]);
    Ok(png(frame_width as u32, height as u32, rows))
}

/// A minimal RGBA PNG encoder: per row the filter that leaves the smallest sum of
/// absolute values (the usual heuristic), then zlib at its best.
fn png<'a>(width: u32, height: u32, rows: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
    const BPP: usize = 4;
    let mut raw = Vec::new();
    let mut prev: Vec<u8> = Vec::new();
    let mut line = Vec::new();
    for row in rows {
        if prev.is_empty() {
            prev = vec![0; row.len()];
        }
        let mut best: Option<(u64, u8, Vec<u8>)> = None;
        for filter in 0..5u8 {
            line.clear();
            for i in 0..row.len() {
                let (a, b) = (if i >= BPP { row[i - BPP] } else { 0 }, prev[i]);
                let c = if i >= BPP { prev[i - BPP] } else { 0 };
                let predicted = match filter {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => ((a as u16 + b as u16) / 2) as u8,
                    _ => paeth(a, b, c),
                };
                line.push(row[i].wrapping_sub(predicted));
            }
            let cost = line.iter().map(|&v| (v as i8).unsigned_abs() as u64).sum();
            if best.as_ref().is_none_or(|(c, _, _)| cost < *c) {
                best = Some((cost, filter, line.clone()));
            }
        }
        let (_, filter, filtered) = best.expect("five filters tried");
        raw.push(filter);
        raw.extend_from_slice(&filtered);
        prev.clear();
        prev.extend_from_slice(row);
    }
    let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
    z.write_all(&raw).expect("in-memory write");
    let idat = z.finish().expect("in-memory write");

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bits, RGBA, deflate, no filter, no interlace
    for (kind, body) in [(b"IHDR", &ihdr[..]), (b"IDAT", &idat[..]), (b"IEND", &[][..])] {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }
    out
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    !crc
}

/// Where an icon goes in the game files, from its path in the archive below
/// `data/hd/global/ui/items/` (`weapon/axe/hand_axe.lowend.sprite` -> `icons/axe/hand_axe.png`).
pub fn stored_path(archive_rest: &str) -> Option<String> {
    let stem = archive_rest.strip_suffix(".lowend.sprite")?;
    let (_kind, key) = stem.split_once('/')?;
    Some(format!("icons/{key}.png"))
}

/// An icon's key (its path below `icons/`, without `.png`) from an asset name of the
/// mapping files: `axe/hand_axe`, or relative to another kind: `../misc/body_part/fragment_cold`.
fn asset_key(asset: &str) -> String {
    match asset.strip_prefix("../") {
        Some(full) => full.split_once('/').map_or(full, |(_, key)| key).to_string(),
        None => asset.to_string(),
    }
}

/// The name the mapping files give a unique or set item: its table name in lower case,
/// apostrophes dropped, anything else that is not a letter or a digit made `_`.
fn mapping_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars().filter(|c| *c != '\'') {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

/// Which icon each item uses. Empty when the game files have no icons (extracted by an older version).
#[derive(Default)]
pub struct IconIndex {
    bases: HashMap<String, String>,
    named: HashMap<String, String>,
    /// Every icon there is (keys below `icons/`).
    keys: HashSet<String>,
}

impl IconIndex {
    pub fn load(files: &GameFiles) -> IconIndex {
        let mut index = IconIndex { keys: all(files).map(|(key, _)| key.to_string()).collect(), ..IconIndex::default() };
        let read = |name: &str| -> Vec<(String, serde_json::Value)> {
            let Ok(text) = files.text(&format!("hd/{name}.json")) else { return Vec::new() };
            let list: Vec<serde_json::Map<String, serde_json::Value>> =
                serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
            list.into_iter().flatten().collect()
        };
        let has = |key: &str| files.get(&format!("icons/{key}.png")).is_some();
        for (code, v) in read("items") {
            if let Some(key) = v.get("asset").and_then(|a| a.as_str()).map(asset_key).filter(|k| has(k)) {
                index.bases.insert(code, key);
            }
        }
        for (name, v) in read("uniques").into_iter().chain(read("sets")) {
            if let Some(key) = v.get("normal").and_then(|a| a.as_str()).map(asset_key).filter(|k| has(k)) {
                index.named.insert(name, key);
            }
        }
        index
    }

    pub fn is_empty(&self) -> bool {
        self.bases.is_empty()
    }

    /// The icon of a base item, by code.
    pub fn base(&self, code: &str) -> Option<&str> {
        self.bases.get(code).map(String::as_str)
    }

    /// The picture an item actually shows. Rings, amulets, charms and jewels come in several
    /// pictures (`ring1` … `ring5`); an item's save says which (`variable_gfx_id`, from 0).
    pub fn variant(&self, key: &str, gfx: Option<u8>) -> Option<String> {
        let pick = format!("{key}{}", gfx? as u32 + 1);
        self.keys.contains(&pick).then_some(pick)
    }

    /// How many pictures an item of this icon can show (`ring1` … `ring5`: 5); 0 when it has one only.
    pub fn variants(&self, key: &str) -> usize {
        (1..).take_while(|n| self.keys.contains(&format!("{key}{n}"))).count()
    }

    /// The icon of a unique or set item, by its table name (`index` column), else its base's.
    pub fn named(&self, name: &str, base_code: &str) -> Option<&str> {
        self.named.get(&mapping_name(name)).map(String::as_str).or_else(|| self.base(base_code))
    }
}

/// All icons of the game files as `(key, PNG)`.
pub fn all(files: &GameFiles) -> impl Iterator<Item = (&str, &[u8])> {
    files.iter().filter_map(|(path, data)| Some((path.strip_prefix("icons/")?.strip_suffix(".png")?, data)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_keys() {
        assert_eq!(mapping_name("Civerb's Ward"), "civerbs_ward");
        assert_eq!(mapping_name("The Gnasher"), "the_gnasher");
        assert_eq!(asset_key("axe/hand_axe"), "axe/hand_axe");
        assert_eq!(asset_key("../misc/body_part/fragment_cold"), "body_part/fragment_cold");
        assert_eq!(stored_path("weapon/axe/hand_axe.lowend.sprite").as_deref(), Some("icons/axe/hand_axe.png"));
        assert_eq!(stored_path("weapon/axe/hand_axe.sprite"), None);
    }

    #[test]
    fn png_of_a_sprite() {
        let mut s = b"SpA1".to_vec();
        s.extend_from_slice(&[31, 0, 1, 0]); // version, frame width 1
        s.extend_from_slice(&2u32.to_le_bytes()); // two frames wide
        s.extend_from_slice(&1u32.to_le_bytes());
        s.resize(40, 0);
        s.extend_from_slice(&[255, 0, 0, 255, 0, 255, 0, 255]);
        let png = sprite_to_png(&s).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[16..24], &[0, 0, 0, 1, 0, 0, 0, 1]); // 1x1: the first frame only
    }
}
