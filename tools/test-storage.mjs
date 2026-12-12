// Tests src/storage.js against snapshots of what earlier versions left in the browser.
// Run: node tools/test-storage.mjs (web/build.sh runs it). Exits with 1 on a failure.
//
// When a key changes format: add a snapshot of the old data below and what the migration must make of it.
import fs from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";

// Objects made inside the vm context have that context's prototypes: compare them as plain data.
const same = (actual, expected, message) => assert.deepEqual(JSON.parse(JSON.stringify(actual)), expected, message);

const source = fs.readFileSync(new URL("../src/storage.js", import.meta.url), "utf8");

/** Loads storage.js over a fake localStorage holding `items`; returns the module and the storage. */
function load(items) {
  const data = new Map(Object.entries(items));
  const localStorage = {
    getItem: (k) => (data.has(k) ? data.get(k) : null),
    setItem: (k, v) => data.set(k, String(v)),
    removeItem: (k) => data.delete(k),
  };
  const context = { localStorage, btoa: (s) => Buffer.from(s, "binary").toString("base64"), atob: (s) => Buffer.from(s, "base64").toString("binary"), Uint8Array };
  vm.createContext(context);
  vm.runInContext(source + "\nthis.D2Store = D2Store;", context);
  return { store: context.D2Store, data };
}

const tests = {
  "a first visit starts at the current schema"() {
    const { store, data } = load({});
    assert.equal(data.get("d2assist.schema"), String(store.SCHEMA));
    same(store.tracked(), {});
    assert.equal(store.readOnly, false);
  },

  "schema 0: tracked and opened pictures keyed by names are set aside, not lost"() {
    const tracked = JSON.stringify({ rojen: { runeword: ["Spirit"], base: ["xtp"] } });
    const revealed = JSON.stringify(["helmet/helm"]);
    const { store, data } = load({ "d2assist.tracked": tracked, "d2assist.revealedIcons": revealed, "d2assist.lang": "ruRU" });
    assert.equal(data.get("d2assist.schema"), "1");
    assert.equal(data.get("d2assist.backup.0.tracked"), tracked);
    assert.equal(data.get("d2assist.backup.0.revealedIcons"), revealed);
    same(store.tracked(), {});
    same(store.revealedIcons(), []);
    assert.equal(store.lang(), "ruRU", "settings are kept as they are");
  },

  "schema 0: keys from before the rename to d2assist are carried over"() {
    const { store, data } = load({ "d2advisor.character": "rojen", "d2advisor.tracked": "{}" });
    assert.equal(store.character(), "rojen");
    assert.equal(data.has("d2advisor.character"), false);
    assert.equal(data.get("d2assist.backup.0.tracked"), "{}");
  },

  "data from a newer page is read but never written over"() {
    const { store, data } = load({ "d2assist.schema": "99", "d2assist.tracked": '{"a":{}}' });
    assert.equal(store.readOnly, true);
    same(store.tracked(), { a: {} });
    assert.equal(store.setTracked({ b: {} }), false);
    assert.equal(data.get("d2assist.tracked"), '{"a":{}}');
    assert.equal(data.get("d2assist.schema"), "99");
  },

  "migrations run once"() {
    const first = load({ "d2assist.tracked": "{}" });
    first.store.setTracked({ rojen: { unique: ["The Gnasher"] } });
    const again = load(Object.fromEntries(first.data));
    same(again.store.tracked(), { rojen: { unique: ["The Gnasher"] } });
  },

  async "a backup goes out and comes back the same"() {
    const { store } = load({});
    store.setLang("deDE");
    store.setSpoilerIcons(true);
    store.setCharacter("rojen");
    store.setTracked({ rojen: { unique: ["The Gnasher"], base: ["xtp"] } });
    store.setRevealedIcons(["unique:The Gnasher"]);
    const file = JSON.stringify(await store.exportData());

    const other = load({});
    const backup = other.store.parseBackup(file);
    same(other.store.summary(backup), { exported: backup.exported, tracked: 2, characters: 1, revealed: 1, saves: 0 });
    await other.store.importData(backup);
    assert.equal(other.store.lang(), "deDE");
    assert.equal(other.store.spoilerIcons(), true);
    assert.equal(other.store.character(), "rojen");
    same(other.store.tracked(), { rojen: { unique: ["The Gnasher"], base: ["xtp"] } });
    same(other.store.revealedIcons(), ["unique:The Gnasher"]);
  },

  "files that are not a backup, or from a newer page, are refused"() {
    const { store } = load({});
    assert.throws(() => store.parseBackup("not json"), /BACKUP_NOT_JSON/);
    assert.throws(() => store.parseBackup('{"tracked":{}}'), /BACKUP_UNKNOWN/);
    assert.throws(() => store.parseBackup(JSON.stringify({ format: "d2assist-backup", schema: 99 })), /BACKUP_NEWER/);
  },
};

let failed = 0;
for (const [name, test] of Object.entries(tests)) {
  try {
    await test();
  } catch (e) {
    failed++;
    console.log(`FAIL ${name}\n  ${e.message.split("\n").join("\n  ")}`);
  }
}
console.log(`storage: ${Object.keys(tests).length - failed}/${Object.keys(tests).length} tests passed`);
process.exit(failed ? 1 : 0);
