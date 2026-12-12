//! d2assist — dumps the full inventory state of a Diablo II: Resurrected
//! character (equipment, belt, inventory, cube, stash, mercenary, shared stash).

mod casc;
mod describe;
mod dump;
mod reference;
mod tables;

use anyhow::{anyhow, bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use d2s::{CharacterFlags, D2Save, D2StashSave, GameVersion, TxtData};
use std::path::{Path, PathBuf};
use tables::GameData;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Folder with the save files (default: auto-detected).
    #[arg(long, global = true)]
    save_dir: Option<PathBuf>,
    /// Game install folder (default: auto-detected Steam install).
    #[arg(long, global = true)]
    game_dir: Option<PathBuf>,
    /// Folder holding the extracted game tables (default: ~/.local/share/d2assist/gamedata).
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Dump everything a character owns, plus the shared stash.
    Dump {
        /// Character name (default: the most recently played one).
        character: Option<String>,
        #[arg(long, short, value_enum, default_value_t = Format::Json)]
        format: Format,
        /// Language of item names and properties (enUS, ruRU, deDE, …).
        #[arg(long, default_value = "enUS")]
        lang: String,
        /// Leave the shared stash out.
        #[arg(long)]
        no_shared_stash: bool,
        /// Write to a file instead of stdout.
        #[arg(long, short)]
        output: Option<PathBuf>,
    },
    /// List the characters found in the save folder.
    List,
    /// Generate the game reference (runewords, uniques, sets, bases, affixes, skills,
    /// cube recipes, monsters, areas) as one self-contained HTML page.
    Reference {
        /// Language of names and properties (enUS, ruRU, deDE, …).
        #[arg(long, default_value = "enUS")]
        lang: String,
        /// Emit the raw reference data as JSON instead of the HTML page.
        #[arg(long)]
        json: bool,
        /// Where to write the result (default: ~/.local/share/d2assist/reference.html; `-` for stdout).
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Open the generated page in the browser.
        #[arg(long)]
        open: bool,
        /// Leave your characters and stash out (reference data only).
        #[arg(long)]
        no_characters: bool,
    },
    /// (Re-)extract the game tables from the installed game.
    ExtractData,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Json,
    Text,
}

fn home() -> Result<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).ok_or_else(|| anyhow!("HOME is not set"))
}

fn steam_roots() -> Vec<PathBuf> {
    let Ok(home) = home() else { return Vec::new() };
    [".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"]
        .iter()
        .map(|p| home.join(p))
        .filter(|p| p.is_dir())
        .collect()
}

const SAVE_SUBDIR: &str = "Saved Games/Diablo II Resurrected";

fn find_save_dir() -> Result<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(home) = home() {
        candidates.push(home.join(SAVE_SUBDIR));
    }
    for root in steam_roots() {
        let Ok(entries) = std::fs::read_dir(root.join("steamapps/compatdata")) else { continue };
        for e in entries.flatten() {
            candidates.push(e.path().join("pfx/drive_c/users/steamuser").join(SAVE_SUBDIR));
        }
    }
    candidates
        .into_iter()
        .find(|p| p.is_dir())
        .ok_or_else(|| anyhow!("save folder not found; pass --save-dir \"…/{SAVE_SUBDIR}\""))
}

fn find_game_dir() -> Option<PathBuf> {
    steam_roots().into_iter().map(|r| r.join("steamapps/common/Diablo II Resurrected")).find(|p| p.join("data").is_dir())
}

fn default_data_dir() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_DATA_HOME") {
        Some(p) => PathBuf::from(p),
        None => home()?.join(".local/share"),
    };
    Ok(base.join("d2assist/gamedata"))
}

/// Makes sure the extracted tables exist and match the installed game build.
fn ensure_data(data_dir: &Path, game_dir: Option<&Path>, explicit_data_dir: bool) -> Result<()> {
    let marker = std::fs::read_to_string(data_dir.join(casc::BUILD_MARKER)).ok();
    let have_data = data_dir.join("excel").is_dir();
    let Some(game_dir) = game_dir else {
        if have_data {
            return Ok(());
        }
        bail!("game tables not found in {} and no game install detected; pass --game-dir", data_dir.display());
    };
    // Tables the user supplied by hand carry no marker: never overwrite those.
    if have_data && marker.is_none() && explicit_data_dir {
        return Ok(());
    }
    let current = casc::build_id(game_dir);
    match (&current, &marker) {
        (Ok(id), Some(m)) if id == m && have_data => Ok(()),
        (Err(_), _) if have_data => Ok(()),
        (Err(e), _) => Err(anyhow!("{e:#}")),
        _ => {
            eprintln!("extracting game tables from {} …", game_dir.display());
            let n = casc::extract(game_dir, data_dir)?;
            eprintln!("extracted {n} files into {}", data_dir.display());
            Ok(())
        }
    }
}

struct SaveFile {
    path: PathBuf,
    modified: std::time::SystemTime,
}

fn character_files(save_dir: &Path) -> Result<Vec<SaveFile>> {
    let mut files = Vec::new();
    for e in std::fs::read_dir(save_dir).with_context(|| format!("reading {}", save_dir.display()))? {
        let e = e?;
        let path = e.path();
        if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("d2s")) {
            files.push(SaveFile { modified: e.metadata()?.modified()?, path });
        }
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.modified));
    Ok(files)
}

fn is_base_game(save: &D2Save) -> bool {
    save.character.preview.game_version != GameVersion::ReignOfTheWarlock
}

fn load_save(path: &Path, data_dir: &Path) -> Result<(D2Save, TxtData)> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    // The header tells which table set (expansion pack or base game) the items use.
    let version = u32::from_le_bytes(bytes.get(4..8).ok_or_else(|| anyhow!("{} is too short", path.display()))?.try_into()?);
    let mut txt = TxtData::from_version_dir(GameData::excel_dir(data_dir, false), version)?;
    let mut save = D2Save::from_bytes_with(&bytes, &txt).with_context(|| format!("parsing {}", path.display()))?;
    if is_base_game(&save) {
        txt = TxtData::from_version_dir(GameData::excel_dir(data_dir, true), version)?;
        save = D2Save::from_bytes_with(&bytes, &txt).with_context(|| format!("parsing {}", path.display()))?;
    }
    Ok((save, txt))
}

fn shared_stash_name(save: &D2Save) -> String {
    let core = if save.character.flags.contains(CharacterFlags::HARDCORE) { "HardCore" } else { "SoftCore" };
    let prefix = if is_base_game(save) { "" } else { "Modern" };
    format!("{prefix}SharedStash{core}V2.d2i")
}

/// Everything the player owns: one dump per character plus each shared stash once.
/// Characters that share a stash file can trade freely, so that file names their item pool.
fn owned_items(save_dir: &Path, data_dir: &Path, lang: &str, mark_skills: bool) -> Result<serde_json::Value> {
    let mut characters = Vec::new();
    let mut stashes: Vec<serde_json::Value> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for f in character_files(save_dir)? {
        let (save, txt) = match load_save(&f.path, data_dir) {
            Ok(loaded) => loaded,
            Err(e) => {
                eprintln!("note: skipping {}: {e:#}", f.path.display());
                continue;
            }
        };
        let mut data = GameData::load(data_dir, lang, is_base_game(&save))?;
        data.mark_skills = mark_skills;
        let pool = shared_stash_name(&save);
        let stash_path = save_dir.join(&pool);
        let stash = if seen.insert(pool.clone()) && stash_path.is_file() {
            let bytes = std::fs::read(&stash_path)?;
            Some(D2StashSave::from_bytes_with(&bytes, &txt).with_context(|| format!("parsing {}", stash_path.display()))?)
        } else {
            None
        };
        let mut dump = dump::build(&data, &save, &f.path.to_string_lossy(), stash.as_ref().map(|s| (s, pool.as_str())));
        if let Some(shared) = dump.shared_stash.take() {
            stashes.push(serde_json::to_value(shared)?);
        }
        let mut value = serde_json::to_value(dump)?;
        value["pool"] = pool.into();
        characters.push(value);
    }
    Ok(serde_json::json!({ "characters": characters, "stashes": stashes }))
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let game_dir = cli.game_dir.clone().or_else(find_game_dir);
    let explicit_data_dir = cli.data_dir.is_some();
    let data_dir = match cli.data_dir.clone() {
        Some(d) => d,
        None => default_data_dir()?,
    };

    if let Command::ExtractData = cli.command {
        let game_dir = game_dir.ok_or_else(|| anyhow!("game install not found; pass --game-dir"))?;
        let n = casc::extract(&game_dir, &data_dir)?;
        println!("extracted {n} files into {}", data_dir.display());
        return Ok(());
    }

    ensure_data(&data_dir, game_dir.as_deref(), explicit_data_dir)?;
    if let Command::Reference { lang, json, output, open, no_characters } = &cli.command {
        // The saves are optional here: without them the page is just the reference.
        let owned = match (no_characters, cli.save_dir.clone().map(Ok).unwrap_or_else(find_save_dir)) {
            (true, _) => None,
            (false, Ok(dir)) => Some(owned_items(&dir, &data_dir, lang, !*json)?),
            (false, Err(e)) => {
                eprintln!("note: {e:#}; generating the reference without characters");
                None
            }
        };
        let data = reference::build(&data_dir, lang, owned, !*json)?;
        let text = if *json { serde_json::to_string(&data)? + "\n" } else { reference::render(&data)? };
        let path = match output {
            Some(p) if p.as_os_str() == "-" => {
                print!("{text}");
                return Ok(());
            }
            Some(p) => p.clone(),
            None => data_dir.parent().unwrap_or(&data_dir).join(if *json { "reference.json" } else { "reference.html" }),
        };
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        println!("{}", path.display());
        if *open {
            // Fully detached: the browser must not keep writing to this terminal or die with it.
            let mut browser = std::process::Command::new("xdg-open");
            browser.arg(&path).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            #[cfg(unix)]
            std::os::unix::process::CommandExt::process_group(&mut browser, 0);
            browser.spawn().context("running xdg-open")?;
        }
        return Ok(());
    }
    let save_dir = match cli.save_dir.clone() {
        Some(d) => d,
        None => find_save_dir()?,
    };
    let files = character_files(&save_dir)?;
    if files.is_empty() {
        bail!("no .d2s files in {}", save_dir.display());
    }

    match cli.command {
        Command::ExtractData | Command::Reference { .. } => unreachable!(),
        Command::List => {
            let english = GameData::load(&data_dir, "enUS", false)?;
            for f in &files {
                match load_save(&f.path, &data_dir) {
                    Ok((save, _)) => println!(
                        "{}\t{}\tlevel {}\t{:?}",
                        save.name(),
                        dump::class_name(&english, save.character.class.to_raw()),
                        save.character.level,
                        save.character.preview.game_version
                    ),
                    Err(e) => println!("{}\tunreadable: {e:#}", f.path.display()),
                }
            }
        }
        Command::Dump { character, format, lang, no_shared_stash, output } => {
            let file = match &character {
                Some(name) => files
                    .iter()
                    .find(|f| f.path.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(name)))
                    .ok_or_else(|| anyhow!("no character named {name:?} in {} (try `d2assist list`)", save_dir.display()))?,
                None => &files[0],
            };
            let (save, txt) = load_save(&file.path, &data_dir)?;
            let data = GameData::load(&data_dir, &lang, is_base_game(&save))?;

            let stash_name = shared_stash_name(&save);
            let stash_path = save_dir.join(&stash_name);
            let stash = if no_shared_stash || !stash_path.is_file() {
                None
            } else {
                let bytes = std::fs::read(&stash_path)?;
                Some(D2StashSave::from_bytes_with(&bytes, &txt).with_context(|| format!("parsing {}", stash_path.display()))?)
            };

            let result = dump::build(&data, &save, &file.path.to_string_lossy(), stash.as_ref().map(|s| (s, stash_name.as_str())));
            let text = match format {
                Format::Json => serde_json::to_string_pretty(&result)? + "\n",
                Format::Text => dump::render_text(&result),
            };
            match output {
                Some(path) => std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?,
                None => print!("{text}"),
            }
        }
    }
    Ok(())
}
