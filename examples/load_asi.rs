//! Loads own_radio.asi the way larp's mods loader does (`LoadLibraryW` by full path), in a process
//! that is not the game, and checks what it must do there: return from the loader at once, have
//! no XInput exports, write its log and settings beside itself, log its startup timings, keep a
//! second copy off, and keep waiting for a game that never comes. Nothing of the game is touched.
//!
//! cargo run --release --example load_asi -- <test folder>\mods\own_radio.asi [seconds]

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

/// The module handle and how long `LoadLibraryW` took, in ms.
fn load(path: &Path) -> (usize, u128) {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let started = Instant::now();
    // SAFETY: a NUL-ended UTF-16 path.
    let module = unsafe { LoadLibraryW(wide.as_ptr()) };
    let ms = started.elapsed().as_millis();
    if module.is_null() {
        // SAFETY: a plain Win32 query.
        panic!("LoadLibraryW({}) failed: Windows error {}", path.display(), unsafe { GetLastError() });
    }
    (module as usize, ms)
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let asi = std::path::absolute(PathBuf::from(args.next().expect("usage: load_asi <path to own_radio.asi> [seconds]"))).unwrap();
    let secs: u64 = args.next().and_then(|s| s.to_str()?.parse().ok()).unwrap_or(5);
    let dir = asi.parent().expect("the .asi's folder").to_path_buf();
    let log = dir.join("own_radio.log");
    let ini = dir.join("own_radio.ini");
    let _ = std::fs::remove_file(&log);

    let (module, ms) = load(&asi);
    println!("loaded {} in {ms} ms", asi.display());
    assert!(ms < 2000, "LoadLibraryW took {ms} ms: DllMain must return at once");
    for name in ["XInputGetState\0", "XInputSetState\0", "XInputGetCapabilities\0"] {
        // SAFETY: our module handle and a NUL-ended name.
        let found = unsafe { GetProcAddress(module as _, name.as_ptr()) };
        assert!(found.is_none(), "{} is exported: the XInput proxy is still in", name.trim_end_matches('\0'));
    }
    println!("no XInput exports");

    // A second copy under another name must stay off (one Own Radio per game).
    let twin = dir.join("own_radio_twin.asi");
    std::fs::copy(&asi, &twin).unwrap();
    let _ = load(&twin);

    std::thread::sleep(Duration::from_secs(secs));
    let text = std::fs::read_to_string(&log).unwrap_or_else(|e| panic!("no log at {}: {e}", log.display()));
    println!("---- {}\n{text}----", log.display());
    for needle in [
        "(standalone ASI) loaded from",
        "version check:",
        "settings read:",
        "waiting for the game's image",
        "another copy of Own Radio is already running",
    ] {
        assert!(text.contains(needle), "the log lacks {needle:?}");
    }
    assert!(text.contains("[+"), "no startup timings in the log");
    assert!(!text.contains("found at 0x"), "this process is not the game");
    assert!(ini.is_file(), "own_radio.ini was not written beside the .asi");
    println!("OK: loads like a larp mod, log and settings beside it, waits for the game");
    // The worker is still waiting for the game: end the process without waiting for it.
    std::process::exit(0);
}
