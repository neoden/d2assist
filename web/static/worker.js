// Runs the d2assist WebAssembly core off the main thread. Reading the game
// archives must be synchronous for the core, which only workers can do (FileReaderSync).
"use strict";

const VERSION = new URL(self.location.href).searchParams.get("v") || "";
const enc = new TextEncoder();
const dec = new TextDecoder();

let wasm = null; // exports of the current instance
let archives = new Map(); // archive file name (lowercase) -> File, while extracting
let loadedBuild = null; // build id of the game files loaded into the current instance

const mem = () => new Uint8Array(wasm.memory.buffer);

const imports = {
  env: {
    archive_read(namePtr, nameLen, offset, dest, len) {
      const name = dec.decode(mem().slice(namePtr, namePtr + nameLen)).toLowerCase();
      const file = archives.get(name);
      if (!file || offset + len > file.size) return 1;
      try {
        const bytes = new Uint8Array(new FileReaderSync().readAsArrayBuffer(file.slice(offset, offset + len)));
        if (bytes.length !== len) return 1;
        mem().set(bytes, dest); // fresh view: the memory may have grown since the call began
        return 0;
      } catch (e) {
        return 1;
      }
    },
  },
};

let module = null;
async function instantiate() {
  if (!module) module = await WebAssembly.compileStreaming(fetch(`d2assist.wasm?v=${VERSION}`));
  wasm = (await WebAssembly.instantiate(module, imports)).exports;
  loadedBuild = null;
}
const ready = instantiate();

function put(bytes) {
  const ptr = wasm.alloc(bytes.length);
  mem().set(bytes, ptr);
  return [ptr, bytes.length];
}
const putStr = (s) => put(enc.encode(s));

/** Calls an export; returns its output bytes or throws its error message. */
function call(name, ...args) {
  let status;
  try {
    status = wasm[name](...args);
  } catch (e) {
    // A Rust panic traps: report it and start over with a fresh instance.
    const msg = dec.decode(mem().slice(wasm.panic_ptr(), wasm.panic_ptr() + wasm.panic_len()));
    wasm = null;
    throw new Error(`internal error: ${msg || e.message}`);
  }
  const out = mem().slice(wasm.out_ptr(), wasm.out_ptr() + wasm.out_len());
  if (status !== 0) throw new Error(dec.decode(out));
  return out;
}

const handlers = {
  /** files: the selected game files ({name, file}); returns the packed tables and the build id. */
  extract({ files }) {
    archives = new Map();
    let config = null;
    for (const { name, file } of files) {
      const lower = name.toLowerCase();
      if (lower === ".build.config") config = file;
      else if (/^[0-9a-f]{2}-[0-9a-f]{8}\.data$/.test(lower)) archives.set(lower, file);
    }
    if (!config) {
      throw new Error("NO_BUILD_CONFIG"); // worded by the page, in its language
    }
    try {
      const text = new FileReaderSync().readAsText(config);
      const packed = call("extract", ...putStr(text));
      loadedBuild = dec.decode(call("load_files", ...put(packed)));
      return { packed, build: loadedBuild };
    } finally {
      archives = new Map();
    }
  },
  /** Builds the reference data; returns it as a JSON string. */
  build({ packed, build, lang, saves }) {
    if (loadedBuild === null || loadedBuild !== build) loadedBuild = dec.decode(call("load_files", ...put(packed)));
    call("saves_clear");
    // Characters most recently played first: the page opens on the first one.
    const sorted = [...saves].sort((a, b) => b.modified - a.modified);
    for (const s of sorted) call("save_add", ...putStr(s.name), ...put(s.bytes));
    const langs = JSON.parse(dec.decode(call("languages")));
    const json = dec.decode(call("build_reference", ...putStr(langs.includes(lang) ? lang : "enUS")));
    return { json, langs, icons: call("icons") };
  },
};

self.onmessage = async (e) => {
  const { id, cmd, args } = e.data;
  try {
    await ready;
    if (!wasm) await instantiate();
    const result = handlers[cmd](args);
    const transfer = result ? [result.packed, result.icons].filter(Boolean).map((b) => b.buffer) : [];
    self.postMessage({ id, result }, transfer);
  } catch (err) {
    self.postMessage({ id, error: String(err && err.message ? err.message : err) });
  }
};
