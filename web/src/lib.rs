//! The d2assist core as a plain WebAssembly module (no wasm-bindgen).
//!
//! Calling convention: JS allocates input buffers with [`alloc`], writes into
//! them and passes `(ptr, len)` pairs; the callee takes ownership and frees them.
//! Calls return 0 on success and 1 on failure; either way the result (JSON,
//! text or bytes, or the error message) is left in the output buffer, read
//! with [`out_ptr`] / [`out_len`]. After a trap (a Rust panic) the module
//! state is unusable: JS reads [`panic_ptr`] / [`panic_len`] and instantiates
//! the module again.

use anyhow::{anyhow, Result};
use d2assist::saves::{self, SaveBytes};
use d2assist::{casc, reference, GameFiles};
use std::cell::RefCell;
use std::sync::Once;

#[link(wasm_import_module = "env")]
extern "C" {
    /// Fills `dest[..len]` with the bytes at `offset` of the archive file
    /// `data/<name>` of the game install. Returns 0 on success.
    fn archive_read(name_ptr: *const u8, name_len: usize, offset: f64, dest: *mut u8, len: usize) -> i32;
}

#[derive(Default)]
struct State {
    files: GameFiles,
    /// Character saves (`.d2s`), most recently played first.
    characters: Vec<(String, Vec<u8>)>,
    /// Shared stashes (`.d2i`).
    stashes: Vec<(String, Vec<u8>)>,
    out: Vec<u8>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

static mut PANIC: Vec<u8> = Vec::new();
static HOOK: Once = Once::new();

fn install_panic_hook() {
    HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            // Single-threaded, and nothing else touches PANIC while a panic is reported.
            unsafe { *std::ptr::addr_of_mut!(PANIC) = info.to_string().into_bytes() };
        }))
    });
}

/// Takes back a buffer handed out by [`alloc`].
unsafe fn take(ptr: *mut u8, len: usize) -> Vec<u8> {
    if len == 0 {
        return Vec::new();
    }
    Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)).into_vec()
}

unsafe fn take_string(ptr: *mut u8, len: usize) -> Result<String> {
    Ok(String::from_utf8(take(ptr, len))?)
}

/// Runs a call and stores its result or error in the output buffer.
fn run(f: impl FnOnce(&mut State) -> Result<Vec<u8>>) -> i32 {
    install_panic_hook();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let (status, out) = match f(&mut s) {
            Ok(out) => (0, out),
            Err(e) => (1, format!("{e:#}").into_bytes()),
        };
        s.out = out;
        status
    })
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return std::ptr::NonNull::dangling().as_ptr();
    }
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr`/`len` must come from [`alloc`] and not have been passed to any other call.
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(take(ptr, len));
}

#[no_mangle]
pub extern "C" fn out_ptr() -> *const u8 {
    STATE.with(|s| s.borrow().out.as_ptr())
}

#[no_mangle]
pub extern "C" fn out_len() -> usize {
    STATE.with(|s| s.borrow().out.len())
}

#[no_mangle]
pub extern "C" fn panic_ptr() -> *const u8 {
    unsafe { (*std::ptr::addr_of!(PANIC)).as_ptr() }
}

#[no_mangle]
pub extern "C" fn panic_len() -> usize {
    unsafe { (*std::ptr::addr_of!(PANIC)).len() }
}

/// Game build id from the contents of `data/.build.config`. Output: the id (text).
///
/// # Safety
/// Pointer/length pairs must come from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn build_id(cfg_ptr: *mut u8, cfg_len: usize) -> i32 {
    let cfg = take_string(cfg_ptr, cfg_len);
    run(|_| Ok(casc::build_id(&cfg?)?.into_bytes()))
}

/// Extracts the game tables out of the install, reading the archives through
/// `archive_read`, and keeps them loaded. Output: the packed files (see [`load_files`]).
///
/// # Safety
/// Pointer/length pairs must come from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn extract(cfg_ptr: *mut u8, cfg_len: usize) -> i32 {
    let cfg = take_string(cfg_ptr, cfg_len);
    run(|s| {
        let mut read = |name: &str, offset: u64, len: usize| -> Result<Vec<u8>> {
            let mut buf = vec![0u8; len];
            match archive_read(name.as_ptr(), name.len(), offset as f64, buf.as_mut_ptr(), len) {
                0 => Ok(buf),
                _ => Err(anyhow!("could not read data/{name} (is the whole game data folder selected?)")),
            }
        };
        s.files = casc::extract(&cfg?, &mut read)?;
        Ok(s.files.pack())
    })
}

/// Loads game files packed by [`extract`]. Output: the game build id (text).
///
/// # Safety
/// Pointer/length pairs must come from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn load_files(ptr: *mut u8, len: usize) -> i32 {
    let blob = take(ptr, len);
    run(|s| {
        s.files = GameFiles::unpack(&blob)?;
        Ok(s.files.build_id().unwrap_or_default().into_bytes())
    })
}

/// The item icons of the loaded game files, packed like [`load_files`] takes them (keys below `icons/`).
/// Empty when the files have none (extracted by an older version).
#[no_mangle]
pub extern "C" fn icons() -> i32 {
    run(|s| {
        let mut out = GameFiles::new();
        for (key, png) in d2assist::icons::all(&s.files) {
            out.insert(key, png.to_vec());
        }
        Ok(if out.is_empty() { Vec::new() } else { out.pack() })
    })
}

/// Languages the loaded string tables carry. Output: JSON array of codes.
#[no_mangle]
pub extern "C" fn languages() -> i32 {
    run(|s| {
        let text = s.files.text("strings/item-names.json")?;
        let entries: Vec<serde_json::Map<String, serde_json::Value>> = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        let langs: Vec<&String> = entries.first().map(|e| e.keys().filter(|k| *k != "Key" && *k != "id").collect()).unwrap_or_default();
        Ok(serde_json::to_vec(&langs)?)
    })
}

#[no_mangle]
pub extern "C" fn saves_clear() -> i32 {
    run(|s| {
        s.characters.clear();
        s.stashes.clear();
        Ok(Vec::new())
    })
}

/// Adds a save file: a character (`.d2s`) or a shared stash (`.d2i`), by file name.
/// Add characters most recently played first.
///
/// # Safety
/// Pointer/length pairs must come from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn save_add(name_ptr: *mut u8, name_len: usize, data_ptr: *mut u8, data_len: usize) -> i32 {
    let name = take_string(name_ptr, name_len);
    let data = take(data_ptr, data_len);
    run(|s| {
        let name = name?;
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".d2s") {
            s.characters.push((name, data));
        } else if lower.ends_with(".d2i") {
            s.stashes.push((name, data));
        } else {
            return Err(anyhow!("{name} is not a character save (.d2s) or shared stash (.d2i)"));
        }
        Ok(Vec::new())
    })
}

/// Builds the reference data in `lang`, with the added saves.
/// Output: JSON (as the CLI's `reference --json`), plus `warnings` about unreadable saves.
///
/// # Safety
/// Pointer/length pairs must come from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn build_reference(lang_ptr: *mut u8, lang_len: usize) -> i32 {
    let lang = take_string(lang_ptr, lang_len);
    run(|s| {
        let lang = lang?;
        if !s.files.has_tables() {
            return Err(anyhow!("no game tables loaded"));
        }
        let mut warnings = Vec::new();
        let owned = if s.characters.is_empty() {
            None
        } else {
            let chars: Vec<_> = s.characters.iter().map(|(name, bytes)| SaveBytes { name, bytes }).collect();
            let stashes: Vec<_> = s.stashes.iter().map(|(name, bytes)| SaveBytes { name, bytes }).collect();
            Some(saves::owned_items(&s.files, &chars, &stashes, &lang, true, &mut |w| warnings.push(w))?)
        };
        let mut data = reference::build(&s.files, &lang, owned, true)?;
        data["warnings"] = warnings.into();
        Ok(serde_json::to_vec(&data)?)
    })
}
