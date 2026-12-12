# d2assist

CLI helper for **Diablo II: Resurrected**: reads your saves and the game tables
straight from the installed game and turns them into something readable.

- `d2assist dump [CHARACTER]` — full inventory of a character (equipment, belt,
  inventory, cube, stash, mercenary) plus the shared stash, as JSON or text.
- `d2assist list` — characters found in the save folder.
- `d2assist reference` — one self-contained HTML page with runewords, uniques,
  sets, bases, affixes, skills, cube recipes, monsters and areas (optionally with
  your characters and stash). `--json` emits the raw data instead.
- `d2assist extract-data` — (re-)extract the game tables from the install (CASC).

Names and properties can be localized with `--lang` (`enUS`, `ruRU`, `deDE`, …).

## Build

```sh
cargo build --release
./target/release/d2assist reference --open
```

## Paths

Detected automatically (Steam on Linux, including Proton prefixes and Flatpak),
or set explicitly:

| Flag          | Default                                     |
|---------------|---------------------------------------------|
| `--save-dir`  | `~/Saved Games/Diablo II Resurrected` or the Proton prefix |
| `--game-dir`  | `<steam>/steamapps/common/Diablo II Resurrected` |
| `--data-dir`  | `$XDG_DATA_HOME/d2assist/gamedata`          |

Extracted tables are cached in the data dir and refreshed when the game build changes.
The generated reference goes to `~/.local/share/d2assist/reference.html` by default.

Game data is not included in this repository — it is read from your own copy of the game.
