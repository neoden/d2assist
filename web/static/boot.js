// Web front end of d2assist: everything happens in the browser. The game tables
// are read from the player's own install and kept in IndexedDB together with the
// saves; the reference is built from them by the WebAssembly core on each visit.
"use strict";

(() => {
  const VERSION = document.currentScript.dataset.v || "";
  const $ = (s) => document.querySelector(s);
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
  // All browser storage goes through D2Store (storage.js).
  const revealedCount = () => D2Store.revealedIcons().length;
  /** The game language matching the browser's, if the game has one. */
  function browserLang() {
    const nav = (navigator.language || "en").toLowerCase();
    if (nav.startsWith("zh")) return /tw|hk|mo|hant/.test(nav) ? "zhTW" : "zhCN";
    if (nav === "es-mx" || (nav.startsWith("es-") && nav !== "es-es")) return "esMX";
    const map = { de: "deDE", es: "esES", fr: "frFR", it: "itIT", ja: "jaJP", ko: "koKR", pl: "plPL", pt: "ptBR", ru: "ruRU" };
    return map[nav.slice(0, 2)] || "enUS";
  }
  // The game language picked in the data dialog (or the browser's); the interface follows it.
  const GAME_LANG = D2Store.lang() || browserLang();
  const UI_LOCALE = i18nLanguage(GAME_LANG);
  const tx = i18nTranslator(UI_LOCALE);
  document.documentElement.lang = i18nLanguage(GAME_LANG);
  document.title = tx("page.title");

  const db = D2Store.idb;

  // ---------- the worker running the WebAssembly core ----------
  const worker = new Worker(`worker.js?v=${VERSION}`);
  let nextId = 0;
  const pending = new Map();
  worker.onmessage = (e) => {
    const { id, result, error } = e.data;
    const p = pending.get(id);
    pending.delete(id);
    if (error) p.reject(new Error(error)); else p.resolve(result);
  };
  worker.onerror = (e) => { for (const p of pending.values()) p.reject(new Error(e.message || "the worker failed to start")); pending.clear(); };
  const rpc = (cmd, args) => new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, cmd, args });
  });

  // ---------- picking files ----------
  /** Lets the user choose a folder; returns its files as {path, file} (path relative to it).
   * <input webkitdirectory>, not showDirectoryPicker(): Chrome's picker refuses folders it deems
   * system ones (anything under ~/.local, where Steam keeps the game on Linux), and reports that
   * the same way as a cancel. */
  async function pickFolder() {
    const files = await pickWithInput({ webkitdirectory: true });
    if (!files) return null;
    return files.map((file) => ({ path: file.webkitRelativePath.split("/").slice(1).join("/"), file }));
  }

  function pickWithInput(props) {
    return new Promise((resolve) => {
      const input = Object.assign(document.createElement("input"), { type: "file", ...props });
      input.addEventListener("change", () => resolve(input.files.length ? [...input.files] : null));
      input.addEventListener("cancel", () => resolve(null));
      input.click();
    });
  }

  // ---------- actions ----------
  async function importGame() {
    return extractFrom(await pickFolder());
  }

  /** The other way in: the files of the Data folder picked by hand. */
  async function importGameFiles() {
    const files = await pickWithInput({ multiple: true });
    return extractFrom(files && files.map((file) => ({ path: file.name, file })));
  }

  async function extractFrom(picked) {
    if (!picked) return false;
    // Archives sit next to .build.config (the Data folder, or Data/ under the install folder).
    const config = picked.find((f) => f.path.split("/").pop() === ".build.config" && f.path.split("/").length <= 2);
    const dir = config ? config.path.slice(0, config.path.length - ".build.config".length) : "";
    const files = picked.filter((f) => f.path.startsWith(dir) && !f.path.slice(dir.length).includes("/")).map((f) => ({ name: f.file.name, file: f.file }));
    const { packed, build } = await rpc("extract", { files }).catch((e) => { throw e.message === "NO_BUILD_CONFIG" ? new Error(tx("boot.error.noConfig")) : e; });
    await db.set("game", { packed, build, date: Date.now() });
    return true;
  }

  async function storeSaves(files) {
    const saves = [];
    for (const file of files) {
      if (!/\.(d2s|d2i)$/i.test(file.name)) continue;
      saves.push({ name: file.name, bytes: new Uint8Array(await file.arrayBuffer()), modified: file.lastModified });
    }
    if (!saves.length) throw new Error(tx("boot.error.noSaves"));
    await db.set("saves", saves);
    return true;
  }

  async function importSaveFolder() {
    const picked = await pickFolder();
    if (!picked) return false;
    // Only the folder itself: backups in subfolders would repeat the characters.
    return storeSaves(picked.filter((f) => !f.path.includes("/")).map((f) => f.file));
  }

  async function importSaveFiles() {
    const files = await pickWithInput({ multiple: true, accept: ".d2s,.d2i" });
    return files ? storeSaves(files) : false;
  }

  /** Runs an action from a button: shows progress and errors, reloads the page when something changed. */
  function action(button, fn, busyText) {
    button.addEventListener("click", async () => {
      const box = button.closest("[data-box]");
      const err = box && box.querySelector(".d2a-err");
      if (err) err.textContent = "";
      const label = button.textContent;
      button.disabled = true;
      button.textContent = busyText || label;
      try {
        if (await fn()) location.reload();
      } catch (e) {
        console.error(e);
        if (err) err.textContent = e.message;
      } finally {
        button.disabled = false;
        button.textContent = label;
      }
    });
  }

  // ---------- page parts ----------
  const css = document.createElement("style");
  css.textContent = `
.d2a-setup { max-width: 720px; margin: 24px auto; padding: 0 16px; }
.d2a-setup h2 { font-size: 18px; color: var(--accent); margin: 0 0 8px; }
.d2a-step { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 14px 16px; margin: 12px 0; }
.d2a-step h3 { margin: 0 0 6px; font-size: 15px; }
.d2a-step p, .d2a-dialog p { margin: 6px 0; color: var(--dim); }
.d2a-step code, .d2a-dialog code { color: var(--text); font-size: 12.5px; word-break: break-all; }
.d2a-btn { font: inherit; color: var(--text); background: var(--panel2); border: 1px solid var(--line); border-radius: 6px; padding: 6px 12px; cursor: pointer; margin: 6px 6px 0 0; }
.d2a-btn:hover:not(:disabled) { border-color: var(--accent); }
.d2a-btn.main { border-color: var(--accent); color: var(--accent); }
.d2a-btn:disabled { opacity: .55; cursor: default; }
.d2a-err { color: var(--bad); margin-top: 6px; }
.d2a-err:empty { display: none; }
.d2a-ok { color: var(--good); }
.d2a-gear { font: inherit; font-size: 13px; color: var(--dim); background: none; border: 1px solid var(--line); border-radius: 6px; padding: 0 10px; cursor: pointer; white-space: nowrap; display: inline-flex; align-items: center; }
.d2a-gear:hover { color: var(--text); border-color: var(--accent); }
.d2a-dialog { background: var(--bg); color: var(--text); border: 1px solid var(--line); border-radius: 10px; padding: 0; width: min(560px, calc(100vw - 32px)); max-height: calc(100vh - 32px); }
.d2a-dialog::backdrop { background: rgba(0, 0, 0, .55); }
.d2a-dialog .d2a-in { padding: 14px 16px; }
.d2a-dialog h2 { font-size: 16px; margin: 0 0 4px; color: var(--accent); display: flex; justify-content: space-between; align-items: center; }
.d2a-dialog section { border-top: 1px solid var(--line); padding: 10px 0; }
.d2a-dialog h3 { font-size: 13px; margin: 0 0 4px; text-transform: uppercase; letter-spacing: .05em; color: var(--dim); }
#meta #d2a-lang { padding: 0 6px; color: var(--text); }
.d2a-paths { margin: 6px 0; display: grid; grid-template-columns: auto 1fr auto; gap: 4px 8px; align-items: baseline; }
.d2a-paths span { color: var(--dim); white-space: nowrap; }
.d2a-paths code { word-break: normal; overflow-wrap: break-word; }
.d2a-copy { font: inherit; font-size: 12px; color: var(--link); background: none; border: 0; padding: 0; cursor: pointer; }
.d2a-banner { display: flex; flex-wrap: wrap; gap: 4px 12px; align-items: center; padding: 8px 16px; background: var(--panel2); border-bottom: 1px solid var(--line); color: var(--text); }
.d2a-banner .d2a-btn { margin: 0; }
.d2a-check { display: flex; gap: 8px; align-items: center; color: var(--text); cursor: pointer; margin: 6px 0; }
.d2a-x { font: inherit; font-size: 18px; background: none; border: 0; color: var(--dim); cursor: pointer; }
`;
  document.head.appendChild(css);

  const PRIVACY = tx("boot.privacy");

  /** The choice about spoiler pictures (an unchecked box until the viewer says otherwise). */
  const picturesHtml = () => `<label class="d2a-check"><input type="checkbox" id="d2a-spoilers"${D2Store.spoilerIcons() ? " checked" : ""}> ${tx("boot.pics.spoilers")}</label><p>${tx("boot.pics.help")}</p>`;

  /** The item icons from the worker (packed key -> PNG, see GameFiles::pack) as object URLs. */
  function unpackIcons(blob) {
    const out = {};
    if (!blob || blob.length < 4) return out;
    const view = new DataView(blob.buffer, blob.byteOffset, blob.byteLength);
    const dec = new TextDecoder();
    let pos = 4; // "D2AF"
    while (pos + 8 <= blob.length) {
      const n = view.getUint32(pos, true);
      const key = dec.decode(blob.subarray(pos + 4, pos + 4 + n));
      pos += 4 + n;
      const m = view.getUint32(pos, true);
      out[key] = URL.createObjectURL(new Blob([blob.subarray(pos + 4, pos + 4 + m)], { type: "image/png" }));
      pos += 4 + m;
    }
    return out;
  }

  // Where the game keeps the saves (the same for Steam and Battle.net on Windows; 2536520 is the game's Steam id).
  const SAVE_PATHS = [
    ["boot.path.windows", "%USERPROFILE%\\Saved Games\\Diablo II Resurrected"],
    ["boot.path.linux", "~/.local/share/Steam/steamapps/compatdata/2536520/pfx/drive_c/users/steamuser/Saved Games/Diablo II Resurrected"],
    ["boot.path.flatpak", "~/.var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/compatdata/2536520/pfx/drive_c/users/steamuser/Saved Games/Diablo II Resurrected"],
  ];
  const savePathsHtml = () => `<div class="d2a-paths">${SAVE_PATHS.map(([label, path]) =>
    `<span>${tx(label)}</span><code>${esc(path).replace(/([\/\\])/g, "$1<wbr>")}</code><button class="d2a-copy" data-copy="${esc(path)}">${tx("boot.copy")}</button>`).join("")}</div><p>${tx("boot.path.tip")}</p>`;
  document.addEventListener("click", async (e) => {
    const b = e.target.closest("[data-copy]");
    if (!b) return;
    try { await navigator.clipboard.writeText(b.dataset.copy); } catch (err) { return; }
    b.textContent = tx("boot.copied");
    setTimeout(() => { b.textContent = tx("boot.copy"); }, 1500);
  });

  function setupScreen(game) {
    document.body.classList.add("d2a-boot");
    $("#q").hidden = true;
    $("#main").innerHTML = `<div class="d2a-setup">
      <h2>${tx("boot.setup.title")}</h2>
      <p class="note">${tx("boot.setup.intro")} ${PRIVACY}</p>
      <div class="d2a-step" data-box>
        <h3>${tx("boot.game.title")} ${game ? `<span class="d2a-ok">${tx("boot.game.read", { build: esc(game.build.slice(0, 8)) })}</span>` : ""}</h3>
        <p>${tx("boot.game.help")}</p>
        <p>${tx("boot.game.battlenet")}</p>
        <button class="d2a-btn ${game ? "" : "main"}" id="d2a-game">${tx(game ? "boot.game.again" : "boot.game.choose")}</button>
        <button class="d2a-btn" id="d2a-game-files" title="${tx("boot.game.files.title")}">${tx("boot.game.files")}</button>
        <p>${tx("boot.game.files.help")}</p>
        <div class="d2a-err"></div>
      </div>
      <div class="d2a-step" data-box>
        <h3>${tx("boot.saves.title")} <span class="tag">${tx("boot.optional")}</span></h3>
        <p>${tx("boot.saves.help")}</p>
        ${savePathsHtml()}
        <button class="d2a-btn" id="d2a-saves" ${game ? "" : "disabled"}>${tx("boot.saves.choose")}</button>
        <button class="d2a-btn" id="d2a-save-files" ${game ? "" : "disabled"}>${tx("boot.saves.files")}</button>
        <div class="d2a-err"></div>
      </div>
      <div class="d2a-step" data-box>
        <h3>${tx("boot.pics.title")}</h3>
        ${picturesHtml()}
      </div>
    </div>`;
    $("#d2a-spoilers").addEventListener("change", (e) => D2Store.setSpoilerIcons(e.target.checked));
    action($("#d2a-game"), importGame, tx("boot.busy.game"));
    action($("#d2a-game-files"), importGameFiles, tx("boot.busy.game"));
    action($("#d2a-saves"), importSaveFolder, tx("boot.busy.saves"));
    action($("#d2a-save-files"), importSaveFiles, tx("boot.busy.saves"));
  }

  /** The "data" button and dialog shown next to the reference. */
  function dataDialog(game, saves, hasIcons) {
    const data = window.DATA;
    const chars = data.owned ? data.owned.characters : [];
    const gear = Object.assign(document.createElement("button"), { className: "d2a-gear", textContent: tx("boot.data"), title: tx("boot.data.title") });
    $(".top h1").after(gear);
    const dlg = document.createElement("dialog");
    dlg.className = "d2a-dialog";
    dlg.innerHTML = `<div class="d2a-in">
      <h2>${tx("boot.dialog.title")} <button class="d2a-x" title="${tx("boot.close")}">×</button></h2>
      <p>${PRIVACY}</p>
      <section data-box>
        <h3>${tx("boot.dialog.game")}</h3>
        <p>${tx("boot.dialog.build", { build: esc(game.build.slice(0, 8)), date: esc(new Date(game.date).toLocaleDateString(UI_LOCALE)) })}</p>
        <button class="d2a-btn" id="d2a-game">${tx("boot.dialog.gameAgain")}</button>
        <button class="d2a-btn" id="d2a-game-files">${tx("boot.game.files")}</button>
        <div class="d2a-err"></div>
      </section>
      <section data-box>
        <h3>${tx("boot.dialog.chars")}</h3>
        <p>${chars.length ? chars.map((c) => `<b style="color:var(--text)">${esc(c.character.name)}</b> ${esc(c.character.class)} ${c.character.level}`).join(" · ") : tx("boot.dialog.noChars")}
        ${saves.length ? ` <span class="tag">${tx("boot.dialog.saveFiles", { count: saves.length, date: esc(new Date(Math.max(...saves.map((s) => s.modified))).toLocaleString(UI_LOCALE)) })}</span>` : ""}</p>
        ${(data.warnings || []).map((w) => `<p class="d2a-err">${esc(w)}</p>`).join("")}
        ${savePathsHtml()}
        <button class="d2a-btn main" id="d2a-saves">${tx(saves.length ? "boot.dialog.savesAgain" : "boot.saves.choose")}</button>
        <button class="d2a-btn" id="d2a-save-files">${tx("boot.saves.files")}</button>
        ${saves.length ? `<button class="d2a-btn" id="d2a-forget-saves">${tx("boot.dialog.forgetChars")}</button>` : ""}
        <div class="d2a-err"></div>
      </section>
      <section data-box>
        <h3>${tx("boot.dialog.pics")}</h3>
        ${hasIcons ? "" : `<p class="d2a-err">${tx("boot.pics.missing")}</p>`}
        ${picturesHtml()}
        ${revealedCount() ? `<button class="d2a-btn" id="d2a-hide-revealed">${tx("boot.pics.hideAgain", { count: revealedCount() })}</button>` : ""}
      </section>
      <section data-box>
        <h3>${tx("boot.backup.title")}</h3>
        <p>${tx("boot.backup.help")}</p>
        <button class="d2a-btn" id="d2a-backup-save">${tx("boot.backup.export")}</button>
        <button class="d2a-btn" id="d2a-backup-load">${tx("boot.backup.import")}</button>
        <div id="d2a-backup-preview"></div>
        <div class="d2a-err"></div>
      </section>
      <section data-box>
        <h3>${tx("boot.dialog.forgetAll.title")}</h3>
        <p>${tx("boot.dialog.forgetAll.help")}</p>
        <button class="d2a-btn" id="d2a-forget-all">${tx("boot.dialog.forgetAll")}</button>
        <div class="d2a-err"></div>
      </section>
    </div>`;
    document.body.appendChild(dlg);
    gear.addEventListener("click", () => dlg.showModal());
    dlg.querySelector(".d2a-x").addEventListener("click", () => dlg.close());
    dlg.addEventListener("click", (e) => { if (e.target === dlg) dlg.close(); });
    action(dlg.querySelector("#d2a-game"), importGame, tx("boot.busy.game"));
    action(dlg.querySelector("#d2a-game-files"), importGameFiles, tx("boot.busy.game"));
    action(dlg.querySelector("#d2a-saves"), importSaveFolder, tx("boot.busy.saves"));
    action(dlg.querySelector("#d2a-save-files"), importSaveFiles, tx("boot.busy.saves"));
    // Backup: save everything the user made into one file; restoring shows what the file holds first.
    dlg.querySelector("#d2a-backup-save").addEventListener("click", () => D2Store.downloadBackup());
    action(dlg.querySelector("#d2a-backup-load"), async () => {
      const files = await pickWithInput({ accept: ".json,application/json" });
      if (!files) return false;
      let data;
      try { data = D2Store.parseBackup(await files[0].text()); } catch (e) { throw new Error(tx("backup.error." + e.message)); }
      const sum = D2Store.summary(data);
      const box = dlg.querySelector("#d2a-backup-preview");
      box.innerHTML = `<p>${tx("boot.backup.preview", { file: esc(files[0].name), date: esc(new Date(sum.exported).toLocaleString(UI_LOCALE)), tracked: sum.tracked, characters: sum.characters, revealed: sum.revealed, saves: sum.saves })}</p>
        <button class="d2a-btn main" id="d2a-backup-apply">${tx("boot.backup.apply")}</button>`;
      action(box.querySelector("#d2a-backup-apply"), async () => {
        try { await D2Store.importData(data); } catch (e) { throw new Error(tx("backup.error." + e.message)); }
        return true;
      });
      return false;
    });
    const hideAgain = dlg.querySelector("#d2a-hide-revealed");
    if (hideAgain) hideAgain.addEventListener("click", () => { D2Store.setRevealedIcons([]); location.reload(); });
    dlg.querySelector("#d2a-spoilers").addEventListener("change", (e) => { D2Store.setSpoilerIcons(e.target.checked); location.reload(); });
    const forgetSaves = dlg.querySelector("#d2a-forget-saves");
    if (forgetSaves) action(forgetSaves, async () => { await db.del("saves"); return true; });
    // Two clicks instead of a browser confirm() dialog.
    const all = dlg.querySelector("#d2a-forget-all");
    all.addEventListener("click", async () => {
      if (all.dataset.armed !== "1") { all.dataset.armed = "1"; all.textContent = tx("boot.dialog.confirm"); return; }
      all.disabled = true;
      try { await db.del("game"); await db.del("saves"); location.reload(); } catch (e) { all.nextElementSibling.textContent = e.message; all.disabled = false; }
    });
  }

  // Each game language named in itself. The CJK characters here are the ones tools/label-font.py cuts.
  const LANGUAGE_NAMES = {
    deDE: "Deutsch", enUS: "English", esES: "Español (España)", esMX: "Español (Latinoamérica)", frFR: "Français", itIT: "Italiano",
    jaJP: "日本語", koKR: "한국어", plPL: "Polski", ptBR: "Português", ruRU: "Русский", zhCN: "简体中文", zhTW: "繁體中文",
  };

  /** The language picker, in place of the language shown at the right of the header. */
  function languagePicker(langs, lang, build) {
    const name = (code) => LANGUAGE_NAMES[code] || code;
    $("#meta").innerHTML = `<select id="d2a-lang" title="${tx("boot.language.title")}">${langs.map((l) => `<option value="${esc(l)}"${l === lang ? " selected" : ""}>${esc(name(l))}</option>`).join("")}</select><span>${tx("meta.buildShort", { build: esc(build.slice(0, 8)) })}</span>`;
    $("#d2a-lang").addEventListener("change", (e) => { D2Store.setLang(e.target.value); location.reload(); });
  }

  /** Japanese, Korean and Chinese text comes with its own font, so the page does not depend on the
   * visitor's system fonts. It is cut by unicode-range: only the slices with characters on the page load.
   * It goes after the system font, which keeps drawing the Latin text. */
  // The fonts' stylesheets go in before any text that needs them is drawn (fonts/*/font.css use
  // font-display: block, so such text waits for its slice instead of showing empty boxes meanwhile).
  function useCjkFont(gameLang) {
    const font = { jaJP: ["ja", "Noto Sans JP Variable"], koKR: ["ko", "Noto Sans KR Variable"], zhCN: ["zh-CN", "Noto Sans SC Variable"], zhTW: ["zh-TW", "Noto Sans TC Variable"] }[gameLang];
    // The language picker names each language in itself: a few CJK characters, drawn by a tiny font of their own.
    const sheets = [stylesheet(`fonts/labels.css?v=${VERSION}`)];
    if (font) sheets.push(stylesheet(`fonts/${font[0]}/font.css?v=${VERSION}`));
    const style = document.createElement("style");
    style.textContent = `body { font-family: system-ui, "Segoe UI", ${font ? `"${font[1]}", ` : ""}sans-serif; }
#d2a-lang, #d2a-lang option { font-family: system-ui, "Segoe UI", "D2A Language Names", sans-serif; }`;
    document.head.append(style);
    return Promise.all(sheets);
  }

  /** Adds a stylesheet; resolves once it is in (or failed: the page then does without it). */
  function stylesheet(href) {
    return new Promise((resolve) => {
      const link = Object.assign(document.createElement("link"), { rel: "stylesheet", href });
      link.addEventListener("load", resolve);
      link.addEventListener("error", resolve);
      document.head.append(link);
    });
  }

  function fail(message) {
    $("#main").innerHTML = `<div class="d2a-setup"><div class="d2a-step" data-box><h3>${tx("boot.error.title")}</h3><p class="d2a-err">${esc(message)}</p>
      <button class="d2a-btn" id="d2a-game">${tx("boot.dialog.gameAgain")}</button><div class="d2a-err"></div></div></div>`;
    action($("#d2a-game"), importGame, tx("boot.busy.game"));
  }

  async function start() {
    // Ask the browser not to clear this site's storage when space runs low (it may say no).
    try { if (navigator.storage && navigator.storage.persist && !(await navigator.storage.persisted())) navigator.storage.persist(); } catch (e) { /* not offered */ }
    // Data written by a newer version of the page (another tab): this one reads it but must not write.
    if (D2Store.readOnly) {
      const bar = document.createElement("div");
      bar.className = "d2a-banner";
      bar.innerHTML = `<span>${tx("backup.error.STALE_PAGE")}</span> <button class="d2a-btn main" onclick="location.reload()">${tx("boot.reload")}</button>`;
      document.querySelector("header").after(bar);
    }
    // The language picked (or the browser's) is the one the data will be in.
    await useCjkFont(GAME_LANG);
    $(".top h1").textContent = tx("page.title");
    let game, saves;
    try {
      [game, saves] = await Promise.all([db.get("game"), db.get("saves")]);
    } catch (e) {
      $("#main").innerHTML = `<div class="d2a-setup"><p class="d2a-err">${tx("boot.error.storage", { error: esc(e.message) })}</p></div>`;
      return;
    }
    saves = saves || [];
    if (!game) return setupScreen(null);
    $("#main").innerHTML = `<p class="note" style="padding:16px">${tx("boot.building")}</p>`;
    const lang = GAME_LANG;
    let built;
    try {
      built = await rpc("build", { packed: game.packed, build: game.build, lang, saves });
    } catch (e) {
      console.error(e);
      return fail(e.message);
    }
    window.DATA = JSON.parse(built.json);
    window.D2_ICONS = unpackIcons(built.icons);
    $("#main").innerHTML = "";
    const hasIcons = Object.keys(window.D2_ICONS).length > 0;
    dataDialog(game, saves, hasIcons);
    // Game data read by an older version has no item pictures; only reading the folder again brings them.
    if (!hasIcons) {
      const bar = document.createElement("div");
      bar.className = "d2a-banner";
      bar.dataset.box = "";
      bar.innerHTML = `<span>${tx("boot.pics.missing")}</span> <button class="d2a-btn main" id="d2a-banner-game">${tx("boot.dialog.gameAgain")}</button><span class="d2a-err"></span>`;
      document.querySelector("header").after(bar);
      action(bar.querySelector("#d2a-banner-game"), importGame, tx("boot.busy.game"));
    }
    if (!(window.DATA.owned && window.DATA.owned.characters.length)) {
      $("#who").innerHTML = `<button class="d2a-gear" id="d2a-add-chars" title="${tx("boot.addChars.title")}">${tx("boot.addChars")}</button>`;
      $("#d2a-add-chars").addEventListener("click", () => document.querySelector(".d2a-gear").click());
    }
    const app = document.createElement("script");
    app.src = `app.js?v=${VERSION}`;
    // The page writes its own language label there; the picker replaces it once the page is up.
    app.addEventListener("load", () => languagePicker(built.langs, window.DATA.lang, window.DATA.build));
    document.body.appendChild(app);
  }

  start();
})();
