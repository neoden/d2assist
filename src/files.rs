//! The extracted game files held in memory, keyed by relative path
//! (`excel/armor.txt`, `excel/base/armor.txt`, `strings/skills.json`, `build.txt`).
//!
//! Nothing in the core touches the filesystem: the CLI fills this from a folder,
//! the web page from browser storage.

use anyhow::{anyhow, Result};
use std::collections::BTreeMap;

/// Name of the entry that records which game build the files came from.
pub const BUILD_MARKER: &str = "build.txt";

const PACK_MAGIC: &[u8] = b"D2AF";

#[derive(Default, Clone)]
pub struct GameFiles {
    files: BTreeMap<String, Vec<u8>>,
}

impl GameFiles {
    pub fn new() -> GameFiles {
        GameFiles::default()
    }

    /// Adds a file. Paths use `/` and are matched case-insensitively.
    pub fn insert(&mut self, path: &str, data: Vec<u8>) {
        self.files.insert(path.replace('\\', "/").to_ascii_lowercase(), data);
    }

    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(&path.to_ascii_lowercase()).map(Vec::as_slice)
    }

    /// A file's contents as text (lossy UTF-8).
    pub fn text(&self, path: &str) -> Result<String> {
        let bytes = self.get(path).ok_or_else(|| anyhow!("game file {path} is missing"))?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    /// All files, in path order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.files.iter().map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Whether the game tables are present at all.
    pub fn has_tables(&self) -> bool {
        self.files.keys().any(|k| k.starts_with("excel/"))
    }

    /// The game build the files were extracted from, when recorded.
    pub fn build_id(&self) -> Option<String> {
        self.get(BUILD_MARKER).map(|b| String::from_utf8_lossy(b).trim().to_string())
    }

    /// Serializes all files into one blob (for storing them as a single value).
    /// Layout: `D2AF`, then per file `u32 path length | path | u32 data length | data` (little endian).
    pub fn pack(&self) -> Vec<u8> {
        let size = self.files.iter().map(|(k, v)| 8 + k.len() + v.len()).sum::<usize>();
        let mut out = Vec::with_capacity(4 + size);
        out.extend_from_slice(PACK_MAGIC);
        for (k, v) in &self.files {
            out.extend_from_slice(&(k.len() as u32).to_le_bytes());
            out.extend_from_slice(k.as_bytes());
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            out.extend_from_slice(v);
        }
        out
    }

    /// Reverses [`GameFiles::pack`].
    pub fn unpack(blob: &[u8]) -> Result<GameFiles> {
        let rest = blob.strip_prefix(PACK_MAGIC).ok_or_else(|| anyhow!("not a packed game files blob"))?;
        fn chunk<'a>(rest: &mut &'a [u8]) -> Result<&'a [u8]> {
            let len = rest.get(..4).ok_or_else(|| anyhow!("truncated game files blob"))?;
            let len = u32::from_le_bytes(len.try_into()?) as usize;
            let data = rest.get(4..4 + len).ok_or_else(|| anyhow!("truncated game files blob"))?;
            *rest = &rest[4 + len..];
            Ok(data)
        }
        let mut rest = rest;
        let mut files = GameFiles::new();
        while !rest.is_empty() {
            let path = std::str::from_utf8(chunk(&mut rest)?)?.to_string();
            let data = chunk(&mut rest)?.to_vec();
            files.insert(&path, data);
        }
        Ok(files)
    }

    /// Folder (inside these files) holding the tables of the expansion pack or of the base game.
    pub fn excel_dir(base_game: bool) -> &'static str {
        if base_game {
            "excel/base"
        } else {
            "excel"
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod fs {
    use super::GameFiles;
    use anyhow::{Context, Result};
    use std::path::Path;

    impl GameFiles {
        /// Reads every file under `dir` (recursively).
        pub fn from_dir(dir: &Path) -> Result<GameFiles> {
            let mut files = GameFiles::new();
            let mut stack = vec![dir.to_path_buf()];
            while let Some(d) = stack.pop() {
                let entries = match std::fs::read_dir(&d) {
                    Ok(e) => e,
                    Err(e) if d == dir && e.kind() == std::io::ErrorKind::NotFound => return Ok(files),
                    Err(e) => return Err(e).with_context(|| format!("reading {}", d.display())),
                };
                for e in entries {
                    let path = e?.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else {
                        let rel = path.strip_prefix(dir)?.to_string_lossy().into_owned();
                        let data = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
                        files.insert(&rel, data);
                    }
                }
            }
            Ok(files)
        }

        /// Writes every file under `dir`, creating folders as needed.
        pub fn write_dir(&self, dir: &Path) -> Result<()> {
            for (rel, data) in self.iter() {
                let dest = dir.join(rel);
                std::fs::create_dir_all(dest.parent().unwrap())?;
                std::fs::write(&dest, data).with_context(|| format!("writing {}", dest.display()))?;
            }
            Ok(())
        }
    }
}
