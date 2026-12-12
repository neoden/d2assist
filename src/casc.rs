//! Minimal reader for the "static container" storage layout used by the Steam
//! release of Diablo II: Resurrected (`data/.build.config`, `data/SS-AAAAAAAA.data`).
//!
//! Only what is needed to pull the text tables and string files out of the
//! game is implemented: build config -> TVFS manifest -> BLTE-decoded files.

use crate::files::{GameFiles, BUILD_MARKER};
use anyhow::{anyhow, bail, Context, Result};
use flate2::read::ZlibDecoder;
use std::collections::BTreeMap;
use std::io::Read;

/// String tables the dump and the reference need (file stems under `data/local/lng/strings`).
const STRING_FILES: &[&str] = &[
    "item-names",
    "item-nameaffixes",
    "item-runes",
    "item-gems",
    "item-modifiers",
    "skills",
    "mercenaries",
    "monsters",
    "ui",
    "levels",
    "npcs",
    "objects",
    "shrines",
    "quests",
];

struct Location {
    segment: u8,
    archive: u8,
    offset: u64,
    encoded_size: u32,
}

impl Location {
    /// The 16-byte key is `9 bytes of ekey | segment | archive | 40-bit offset`
    /// (`key-layout-0 = 8 8 40 1` in the build config).
    fn from_key(key: &[u8], encoded_size: u32) -> Result<Location> {
        if key.len() != 16 {
            bail!("unsupported key size {}", key.len());
        }
        let mut offset = 0u64;
        for b in &key[11..16] {
            offset = offset << 8 | *b as u64;
        }
        Ok(Location { segment: key[9], archive: key[10], offset, encoded_size })
    }
}

/// Reads `len` bytes at `offset` of an archive file in the game's `data` folder
/// (`name` is like `00-00000012.data`).
pub type ReadFn<'a> = dyn FnMut(&str, u64, usize) -> Result<Vec<u8>> + 'a;

/// Name of the archive file holding a location.
fn archive_name(loc: &Location) -> String {
    format!("{:02x}-{:08x}.data", loc.segment, loc.archive)
}

fn read_blob(read: &mut ReadFn, loc: &Location) -> Result<Vec<u8>> {
    let name = archive_name(loc);
    let raw = read(&name, loc.offset, loc.encoded_size as usize).with_context(|| format!("reading data/{name}"))?;
    decode(&raw)
}

fn inflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    ZlibDecoder::new(data).read_to_end(&mut out)?;
    Ok(out)
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn be_n(b: &[u8]) -> u32 {
    b.iter().fold(0u32, |acc, x| acc << 8 | *x as u32)
}

/// Decodes a stored blob: either a BLTE stream or a bare zlib stream.
fn decode(data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 8 || &data[..4] != b"BLTE" {
        return inflate(data).context("blob is neither BLTE nor zlib");
    }
    let header_size = be32(&data[4..8]) as usize;
    let mut frames = Vec::new();
    let mut pos;
    if header_size == 0 {
        frames.push(data.len() - 8);
        pos = 8;
    } else {
        let count = be_n(&data[9..12]) as usize;
        for i in 0..count {
            let o = 12 + i * 24;
            frames.push(be32(data.get(o..o + 4).ok_or_else(|| anyhow!("truncated BLTE header"))?) as usize);
        }
        pos = header_size;
    }
    let mut out = Vec::new();
    for size in frames {
        let frame = data.get(pos..pos + size).ok_or_else(|| anyhow!("truncated BLTE frame"))?;
        pos += size;
        match frame.first() {
            Some(b'N') => out.extend_from_slice(&frame[1..]),
            Some(b'Z') => out.extend(inflate(&frame[1..])?),
            other => bail!("unsupported BLTE frame type {other:?}"),
        }
    }
    Ok(out)
}

fn offset_width(table_size: u32) -> usize {
    match table_size {
        s if s > 0xFF_FFFF => 4,
        s if s > 0xFFFF => 3,
        s if s > 0xFF => 2,
        _ => 1,
    }
}

/// Walks a TVFS manifest and returns `(path, location)` for every single-span file.
fn parse_tvfs(v: &[u8]) -> Result<Vec<(String, Location)>> {
    if v.len() < 46 || &v[..4] != b"TVFS" {
        bail!("not a TVFS manifest");
    }
    let ekey_size = v[6] as usize;
    let path_off = be32(&v[12..16]) as usize;
    let path_size = be32(&v[16..20]) as usize;
    let vfs_off = be32(&v[20..24]) as usize;
    let cft_off = be32(&v[28..32]) as usize;
    let cft_size = be32(&v[32..36]);
    let cft_width = offset_width(cft_size);

    let mut out = Vec::new();
    walk(v, path_off, path_off + path_size, String::new(), &mut |name, node| {
        let q = vfs_off + node as usize;
        if v[q] != 1 {
            return Ok(()); // multi-span files are never the small text files we want
        }
        let cft = cft_off + be_n(&v[q + 9..q + 9 + cft_width]) as usize;
        let key = &v[cft..cft + ekey_size];
        let encoded_size = be32(&v[cft + ekey_size..cft + ekey_size + 4]);
        out.push((name.to_string(), Location::from_key(key, encoded_size)?));
        Ok(())
    })?;
    Ok(out)
}

fn walk(
    v: &[u8],
    mut p: usize,
    end: usize,
    base: String,
    emit: &mut dyn FnMut(&str, u32) -> Result<()>,
) -> Result<()> {
    let mut name = base.clone();
    while p < end {
        let mut post = false;
        if v[p] == 0 {
            name.push('/');
            p += 1;
        }
        if p < end && v[p] != 0xFF {
            let n = v[p] as usize;
            name.push_str(&String::from_utf8_lossy(&v[p + 1..p + 1 + n]));
            p += 1 + n;
        }
        if p < end && v[p] == 0 {
            post = true;
            p += 1;
        }
        if p >= end {
            break;
        }
        if v[p] == 0xFF {
            if post {
                name.push('/');
            }
            let node = be32(&v[p + 1..p + 5]);
            p += 5;
            if node & 0x8000_0000 != 0 {
                let len = (node & 0x7FFF_FFFF) as usize - 4;
                walk(v, p, p + len, name, emit)?;
                p += len;
            } else {
                emit(&name, node)?;
            }
            name = base.clone();
        } else {
            name.push('/');
        }
    }
    Ok(())
}

/// Parsed `data/.build.config`.
struct BuildConfig {
    root_key: String,
    /// `(ekey hex, encoded size)` of each `vfs-N` manifest.
    manifests: Vec<(String, u32)>,
}

fn parse_build_config(text: &str) -> Result<BuildConfig> {
    let mut kv = BTreeMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            kv.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    let root_key = kv
        .get("vfs-root")
        .and_then(|v| v.split_whitespace().nth(1))
        .ok_or_else(|| anyhow!("vfs-root missing in data/.build.config"))?
        .to_string();
    let mut manifests = Vec::new();
    for i in 1.. {
        let Some(keys) = kv.get(&format!("vfs-{i}")) else { break };
        let ekey = keys.split_whitespace().nth(1).ok_or_else(|| anyhow!("bad vfs-{i} entry"))?;
        let size = kv
            .get(&format!("vfs-{i}-size"))
            .and_then(|v| v.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or_else(|| anyhow!("bad vfs-{i}-size entry"))?;
        manifests.push((ekey.to_string(), size));
    }
    Ok(BuildConfig { root_key, manifests })
}

/// Identifier of the installed game build (changes whenever the game is patched),
/// from the contents of `data/.build.config`.
pub fn build_id(build_config: &str) -> Result<String> {
    let cfg = parse_build_config(build_config)?;
    Ok(cfg.manifests.iter().map(|(k, _)| k.as_str()).chain([cfg.root_key.as_str()]).collect::<Vec<_>>().join(" "))
}

fn hex_decode(s: &str) -> Result<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        bail!("odd-length hex string");
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(Into::into)).collect()
}

/// Maps a path inside the game archive to the relative output path, if wanted.
fn wanted(path: &str) -> Option<String> {
    let p = path.to_ascii_lowercase();
    if let Some(rest) = p.strip_prefix("data/global/excel/") {
        if rest.ends_with(".txt") && (!rest.contains('/') || rest.strip_prefix("base/").is_some_and(|r| !r.contains('/'))) {
            return Some(format!("excel/{rest}"));
        }
        return None;
    }
    // Which inventory icon each item uses (item code / unique / set item -> asset name).
    if let Some(name) = p.strip_prefix("data/hd/items/").filter(|n| matches!(*n, "items.json" | "uniques.json" | "sets.json")) {
        return Some(format!("hd/{name}"));
    }
    // The inventory icons, in the size of the game's low-end graphics setting.
    if let Some(rest) = p.strip_prefix("data/hd/global/ui/items/") {
        return crate::icons::stored_path(rest);
    }
    // The manifest of the current build spells most of these without the
    // directory separator ("…/lng/stringsitem-names.json"), so accept both.
    let rest = p.strip_prefix("data/local/lng/strings")?;
    let stem = rest.strip_prefix('/').unwrap_or(rest).strip_suffix(".json")?;
    STRING_FILES.contains(&stem).then(|| format!("strings/{stem}.json"))
}

/// Extracts the game tables and string files, given the contents of `data/.build.config`
/// and a way to read the archive files next to it.
pub fn extract(build_config: &str, read: &mut ReadFn) -> Result<GameFiles> {
    let cfg = parse_build_config(build_config)?;
    let mut out = GameFiles::new();
    for (ekey, size) in &cfg.manifests {
        if *ekey == cfg.root_key {
            continue;
        }
        let manifest = read_blob(read, &Location::from_key(&hex_decode(ekey)?, *size)?)?;
        for (path, loc) in parse_tvfs(&manifest)? {
            let Some(rel) = wanted(&path) else { continue };
            let data = read_blob(read, &loc).with_context(|| format!("extracting {path}"))?;
            if rel.starts_with("icons/") {
                // An icon that does not convert is left out: the page then shows none for it.
                if let Ok(png) = crate::icons::sprite_to_png(&data) {
                    out.insert(&rel, png);
                }
                continue;
            }
            out.insert(&rel, data);
        }
    }
    if out.is_empty() {
        bail!("no game tables found in the game archives");
    }
    out.insert(BUILD_MARKER, build_id(build_config)?.into_bytes());
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
pub mod dir {
    //! Reading the archives of a game install on disk.

    use crate::files::GameFiles;
    use anyhow::{Context, Result};
    use std::fs::File;
    use std::io::{Read, Seek, SeekFrom};
    use std::path::Path;

    /// Contents of `<game_dir>/data/.build.config`.
    pub fn build_config(game_dir: &Path) -> Result<String> {
        let path = game_dir.join("data/.build.config");
        std::fs::read_to_string(&path).with_context(|| {
            format!(
                "{} not found. Only the Steam (static container) install layout is supported; \
                 for other installs extract the tables yourself and pass --data-dir",
                path.display()
            )
        })
    }

    pub fn build_id(game_dir: &Path) -> Result<String> {
        super::build_id(&build_config(game_dir)?)
    }

    /// Extracts the game tables from the install in `game_dir`.
    pub fn extract(game_dir: &Path) -> Result<GameFiles> {
        let config = build_config(game_dir)?;
        let data_dir = game_dir.join("data");
        let mut read = |name: &str, offset: u64, len: usize| -> Result<Vec<u8>> {
            let mut f = File::open(data_dir.join(name))?;
            f.seek(SeekFrom::Start(offset))?;
            let mut buf = vec![0u8; len];
            f.read_exact(&mut buf)?;
            Ok(buf)
        };
        super::extract(&config, &mut read).with_context(|| format!("extracting from {}", game_dir.display()))
    }
}
