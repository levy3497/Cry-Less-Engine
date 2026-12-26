//! Why a game given to a player stopped. A release build on Windows has no console,
//! so without this an error or a panic only closes the window.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Once;

thread_local! {
    static CAUGHT: Cell<bool> = const { Cell::new(false) };
}

/// Runs what may panic and go on; such a panic is not why the game stopped.
pub(crate) fn caught<T>(f: impl FnOnce() -> T) -> std::thread::Result<T> {
    CAUGHT.set(true);
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    CAUGHT.set(false);
    done
}

/// Reports panics of a release build, also those of `setup`, which runs before `run`.
pub(crate) fn watch() {
    static HOOK: Once = Once::new();
    if cfg!(debug_assertions) || std::env::var_os(crate::AGENT).is_some() {
        return;
    }
    HOOK.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            before(panic);
            if !CAUGHT.get() {
                report(&panic.to_string());
            }
        }));
    });
}

/// Keeps the first failure, which the later ones follow from, and shows it where
/// there is no console.
pub(crate) fn report(why: &str) {
    static FIRST: Once = Once::new();
    FIRST.call_once(|| {
        let kept = crate::save::data_root().and_then(|root| keep(&root, &name(), why));
        let kept = kept.map(|at| format!("\n\nKept in {}", at.display()));
        show(&format!("{why}{}", kept.unwrap_or_default()));
    });
}

fn name() -> String {
    let exe = std::env::current_exe().ok();
    let stem = exe.as_deref().and_then(Path::file_stem);
    stem.map_or_else(|| "game".into(), |s| s.to_string_lossy().into_owned())
}

fn keep(root: &Path, game: &str, why: &str) -> Option<PathBuf> {
    let at = root.join(format!("crash-{game}.log"));
    std::fs::create_dir_all(root).ok()?;
    std::fs::write(&at, why).ok()?;
    Some(at)
}

#[cfg(windows)]
fn show(text: &str) {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        safe fn GetConsoleWindow() -> *mut c_void;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(owner: *mut c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    const ERROR_ICON: u32 = 0x10;
    if !GetConsoleWindow().is_null() {
        return;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("The game stopped"));
    // On its own thread: the box runs a message loop, which must not enter the
    // window's code on the thread that failed.
    let shown = std::thread::spawn(move || {
        // SAFETY: both strings end in zero and live until the call returns.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                ERROR_ICON,
            )
        };
    });
    let _ = shown.join();
}

#[cfg(not(windows))]
fn show(_: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_kept_in_the_data_folder() {
        let root = std::env::temp_dir().join(format!("cle-crash-{}", std::process::id()));
        let at = keep(&root, "game", "no GPU adapter").unwrap();
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "no GPU adapter");
        std::fs::remove_dir_all(root).unwrap();
    }
}
