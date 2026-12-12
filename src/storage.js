// Everything the page keeps in the browser, in one place: what each key holds, the schema version
// with its migrations, and the backup file. Nothing else reads or writes browser storage.
//
// Kinds of data, and how they are treated:
// - made by the user (tracked entries, opened pictures, settings): migrated with care, never dropped
//   silently; a migration that cannot carry something over keeps the old value under backup.<schema>.*;
// - the user's own files (saves): kept as the raw bytes, never transformed, parsed afresh each time;
// - derived from the game install (tables, pictures): a cache, replaced by reading the game folder again.
//
// Changing what a key holds: bump SCHEMA, add a migration from the previous version, describe it below.
"use strict";

const D2Store = (() => {
  const SCHEMA = 1;
  const P = "d2assist.";
  // localStorage keys (without the prefix) and what they hold.
  const KEYS = {
    schema: "schema version the data below is in (number)",
    lang: "game language picked for the data and the interface (enUS, ruRU, …)",
    spoilerIcons: '"1" when pictures of unique and set items show right away',
    revealedIcons: 'pictures opened one by one: JSON ["unique:<table name>" | "set:<table name>"]',
    tracked: "JSON { character name: { runeword | unique | set: [table names], base | sock: [codes], cube: [recipe descriptions] } }",
    character: "name of the character the page is about",
  };

  const raw = {
    get(k) { try { return localStorage.getItem(P + k); } catch (e) { return null; } },
    set(k, v) { try { localStorage.setItem(P + k, v); return true; } catch (e) { return false; } },
    del(k) { try { localStorage.removeItem(P + k); } catch (e) { /* nothing to drop */ } },
  };

  // ---------- migrations: from schema n to n + 1 ----------
  const MIGRATIONS = {
    // 0 -> 1: the start of versioning. Keys from before the rename to d2assist are carried over;
    // tracked entries and opened pictures were keyed by translated names (lost on a language change)
    // and are set aside under backup.0.* rather than converted.
    0() {
      for (const k of ["character", "tracked"]) {
        let old = null;
        try { old = localStorage.getItem("d2advisor." + k); localStorage.removeItem("d2advisor." + k); } catch (e) { /* none */ }
        if (old !== null && raw.get(k) === null) raw.set(k, old);
      }
      for (const k of ["tracked", "revealedIcons"]) {
        const old = raw.get(k);
        if (old !== null) { raw.set("backup.0." + k, old); raw.del(k); }
      }
    },
  };

  // Stored by a newer version of the page (another tab, a cached copy): read, but never write over it.
  let readOnly = false;
  function migrate() {
    const stored = Number(raw.get("schema") || 0);
    if (stored > SCHEMA) { readOnly = true; return; }
    for (let v = stored; v < SCHEMA; v++) MIGRATIONS[v]();
    if (stored !== SCHEMA) raw.set("schema", String(SCHEMA));
  }
  migrate();

  const json = (k, fallback) => { try { const v = JSON.parse(raw.get(k)); return v == null ? fallback : v; } catch (e) { return fallback; } };
  const write = (k, v) => (readOnly ? false : v === null ? (raw.del(k), true) : raw.set(k, typeof v === "string" ? v : JSON.stringify(v)));

  // ---------- IndexedDB: one object store, keys "game" and "saves" ----------
  const idb = (() => {
    let opened = null;
    const open = () => opened || (opened = new Promise((resolve, reject) => {
      const req = indexedDB.open("d2assist", 1);
      req.onupgradeneeded = () => req.result.createObjectStore("kv");
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    }));
    const transact = async (mode, fn) => {
      const d = await open();
      return new Promise((resolve, reject) => {
        const t = d.transaction("kv", mode);
        const req = fn(t.objectStore("kv"));
        t.oncomplete = () => resolve(req && req.result);
        t.onerror = () => reject(t.error);
        t.onabort = () => reject(t.error || new Error("storage write aborted (out of space?)"));
      });
    };
    const guard = () => { if (readOnly) throw new Error("STALE_PAGE"); };
    return {
      // game: { packed: Uint8Array (GameFiles::pack), build: string, date: ms }
      // saves: [{ name, bytes: Uint8Array, modified: ms }]
      get: (k) => transact("readonly", (s) => s.get(k)),
      set: (k, v) => { guard(); return transact("readwrite", (s) => s.put(v, k)); },
      del: (k) => { guard(); return transact("readwrite", (s) => s.delete(k)); },
    };
  })();

  // ---------- the backup file ----------
  const FORMAT = "d2assist-backup";
  const toBase64 = (bytes) => { let s = ""; for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000)); return btoa(s); };
  const fromBase64 = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));

  /** Everything the user made or gave the page, as one object (the game data is left out: it comes from the game folder). */
  async function exportData() {
    const out = {
      format: FORMAT, schema: SCHEMA, exported: new Date().toISOString(),
      settings: { lang: raw.get("lang"), spoilerIcons: raw.get("spoilerIcons") === "1" },
      character: raw.get("character"),
      tracked: json("tracked", {}),
      revealedIcons: json("revealedIcons", []),
    };
    let saves = null;
    try { saves = typeof indexedDB !== "undefined" ? await idb.get("saves") : null; } catch (e) { saves = null; }
    if (saves) out.saves = saves.map((s) => ({ name: s.name, modified: s.modified, data: toBase64(s.bytes) }));
    return out;
  }

  /** Reads a backup file's text; returns it checked, or throws with a reason. */
  function parseBackup(text) {
    let data;
    try { data = JSON.parse(text); } catch (e) { throw new Error("BACKUP_NOT_JSON"); }
    if (!data || data.format !== FORMAT) throw new Error("BACKUP_UNKNOWN");
    if (!(data.schema >= 1)) throw new Error("BACKUP_UNKNOWN");
    if (data.schema > SCHEMA) throw new Error("BACKUP_NEWER");
    // Files from older schemas get their own migrations here as the format moves on.
    return data;
  }

  /** What a backup holds, for showing before it replaces anything. */
  const summary = (data) => ({
    exported: data.exported,
    tracked: Object.values(data.tracked || {}).reduce((a, kinds) => a + Object.values(kinds || {}).reduce((b, l) => b + (Array.isArray(l) ? l.length : 0), 0), 0),
    characters: Object.keys(data.tracked || {}).length,
    revealed: (data.revealedIcons || []).length,
    saves: (data.saves || []).length,
  });

  /** Replaces the user's data with a backup's. Saves are replaced only when the backup has them. */
  async function importData(data) {
    if (readOnly) throw new Error("STALE_PAGE");
    write("lang", data.settings && data.settings.lang ? data.settings.lang : null);
    write("spoilerIcons", data.settings && data.settings.spoilerIcons ? "1" : null);
    write("character", data.character || null);
    write("tracked", data.tracked && typeof data.tracked === "object" ? data.tracked : null);
    write("revealedIcons", Array.isArray(data.revealedIcons) ? data.revealedIcons : null);
    if (Array.isArray(data.saves) && typeof indexedDB !== "undefined") {
      await idb.set("saves", data.saves.map((s) => ({ name: s.name, modified: s.modified, bytes: fromBase64(s.data) })));
    }
  }

  /** Offers the backup as a file to save. */
  async function downloadBackup() {
    const data = await exportData();
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([JSON.stringify(data, null, 1)], { type: "application/json" }));
    a.download = `d2assist-backup-${data.exported.slice(0, 10)}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  }

  return {
    SCHEMA, KEYS,
    get readOnly() { return readOnly; },
    // Typed accessors: the only way the page reads and writes its settings.
    lang: () => raw.get("lang"),
    setLang: (v) => write("lang", v),
    spoilerIcons: () => raw.get("spoilerIcons") === "1",
    setSpoilerIcons: (on) => write("spoilerIcons", on ? "1" : null),
    revealedIcons: () => json("revealedIcons", []).filter((k) => /^(unique|set):/.test(k)),
    setRevealedIcons: (list) => write("revealedIcons", list.length ? list : null),
    tracked: () => json("tracked", {}),
    setTracked: (v) => write("tracked", v),
    character: () => raw.get("character"),
    setCharacter: (v) => write("character", v),
    idb, exportData, parseBackup, summary, importData, downloadBackup,
  };
})();
