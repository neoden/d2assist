# d2assist

Helper for **Diablo II: Resurrected**: reads your saves and the game tables
straight from the installed game and turns them into something readable.
It comes as a command-line tool and as a static web page that does the same in the browser.

![The reference page: runewords checked against the runes and bases you own](screenshots/d2reference.png)

## Web page

`web/build.sh` builds a static site into `dist/` (HTML, JS and the core compiled
to WebAssembly) that can be hosted anywhere, e.g. GitHub Pages
(`.github/workflows/pages.yml`). There is no server side and no game data in it:

- on the first visit the player picks the game's `Data` folder; the page reads the
  ~16 MB of tables out of the archives and keeps them in the browser (IndexedDB);
- the player can add their save folder (`.d2s` characters, `.d2i` shared stashes),
  also kept in the browser only;
- the reference is built from these on each visit, in any of the game's languages.

Only the Steam install layout (`data/.build.config`) is supported for now.

Japanese, Korean and Chinese pages bring their own font (Noto Sans, SIL OFL 1.1, via Fontsource),
so they do not depend on the visitor's system fonts. `web/fetch-fonts.sh` (run by the build) puts it
into `dist/fonts/`; it is cut by unicode-range, so a browser only downloads the slices it needs.
Versions and checksums are pinned in the script.

```sh
./web/build.sh                      # needs: rustup target add wasm32-unknown-unknown
python3 -m http.server -d dist 8000 # then open http://localhost:8000
```

## Command line

- `d2assist dump [CHARACTER]` — full inventory of a character (equipment, belt,
  inventory, cube, stash, mercenary) plus the shared stash, as JSON or text.
- `d2assist list` — characters found in the save folder.
- `d2assist reference` — one self-contained HTML page with runewords, uniques,
  sets, bases, affixes, skills, cube recipes, monsters and areas (optionally with
  your characters and stash). `--json` emits the raw data instead.
- `d2assist extract-data` — (re-)extract the game tables from the install (CASC).

Names and properties can be localized with `--lang` (`enUS`, `ruRU`, `deDE`, …).

### Build

```sh
cargo build --release
./target/release/d2assist reference --open
```

### Paths

Detected automatically (Steam on Linux, including Proton prefixes and Flatpak),
or set explicitly:

| Flag          | Default                                     |
|---------------|---------------------------------------------|
| `--save-dir`  | `~/Saved Games/Diablo II Resurrected` or the Proton prefix |
| `--game-dir`  | `<steam>/steamapps/common/Diablo II Resurrected` |
| `--data-dir`  | `$XDG_DATA_HOME/d2assist/gamedata`          |

Extracted tables are cached in the data dir and refreshed when the game build changes.
The generated reference goes to `~/.local/share/d2assist/reference.html` by default.

Game data is not included in this repository or in the site — it is read from your own copy of the game.

## Data kept in the browser

All of it goes through `src/storage.js`: the list of keys and what each holds, a schema version
with migrations, and the backup file. Three kinds of data, treated differently:

- made by the user (tracked items, opened pictures, settings): migrated with care; what a migration
  cannot carry over is kept under `backup.<schema>.*`, never dropped silently;
- the user's save files: kept as raw bytes, never transformed, parsed afresh on every visit;
- the game tables and pictures: a cache of the game folder, replaced by reading it again.

Tracked entries use ids that do not change with the language (table names, item codes). Data
written by a newer version of the page (another tab) is read but never written over. The data
dialog saves everything the user made, saves included, into one backup file and restores it.

Changing what a key holds: bump `SCHEMA` in `src/storage.js`, add a migration, and add a snapshot of
the old data with the expected result to `tools/test-storage.mjs` (the site build runs it).

## Interface languages

Item, skill, monster and area names come from the game in any of its 13 languages. The interface
text lives in message catalogs, `src/i18n/<code>.json`, one per game language; the interface
follows the language of the game data and falls back to English where there is no catalog.

A message is a string with `{name}` placeholders, or an object of plural forms (`one`, `few`,
`many`, `other`) chosen by `count`. To add a language: copy `en.json` to `<code>.json` and translate it; the CLI and the site
pick up every catalog by themselves. A catalog named for a language and region (`zh-TW`) wins
over one for the language alone (`es`, used by both Spanish game languages).
`tools/check-i18n.py` checks that every key the code uses exists and that all catalogs have the same
keys and placeholders; the site build runs it.

## Layout

- `src/` — the core library (no filesystem access: works on bytes) and the CLI (`main.rs`);
  `page.html` + `app.js` are the reference page, inlined by the CLI, served as files by the site.
- `web/` — the WebAssembly wrapper (`src/lib.rs`, a plain C ABI), the browser glue
  (`static/boot.js`, `static/worker.js`) and the site build script.
