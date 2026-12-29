//! The one permission that Keyhop cannot do without, and how to get it.

use crate::{ffi, ipc};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::Duration;

/// Also right on macOS 27, where the page has another name.
const PAGE: &str = "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Accessibility";
/// Set when Keyhop has started itself again, so that it does not ask twice.
const ASKED: &str = "KEYHOP_ASKED";

/// Wait until Keyhop may hear keys.
pub fn wait() {
    if ffi::trusted(std::env::var_os(ASKED).is_none()) {
        return;
    }
    if std::env::var_os(ASKED).is_none() {
        eprintln!("keyhop: waiting for permission: System Settings > Privacy & Security > Accessibility (on macOS 27: System & App Protection Override) > Keyhop. For help: keyhop permissions");
    }
    ipc::waiting(true);
    loop {
        // macOS 27 may go on saying no to a program that asked before it was allowed. A new one hears the truth.
        for _ in 0..4 {
            std::thread::sleep(Duration::from_millis(500));
            if ffi::trusted(false) {
                return ipc::waiting(false);
            }
        }
        let Ok(me) = std::env::current_exe() else { continue };
        if Command::new(&me).arg("trusted").status().is_ok_and(|s| s.success()) {
            let e = Command::new(&me).args(std::env::args_os().skip(1)).env(ASKED, "1").exec();
            eprintln!("keyhop: could not start again: {e}");
        }
    }
}

/// `keyhop permissions`: show where to allow it, and wait until it is.
pub fn help() -> i32 {
    // Whether the running Keyhop has it. This one, in a terminal, would be told about the terminal.
    let works = || ipc::send(&["status".into()]).is_some_and(|r| r.0 == 0);
    if works() || ffi::trusted(true) {
        println!("granted"); // For scripts that wait for it.
        return 0;
    }
    let app = std::env::current_exe().and_then(std::fs::canonicalize).ok();
    let app = app.as_deref().and_then(|p| p.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")));
    eprintln!(
        "Keyhop needs one permission, to hear its keys and to move the pointer. In the page that opens now
(System Settings > Privacy & Security > Accessibility; on macOS 27: System & App Protection Override):

  1. If Keyhop is in the list, turn it on.
  2. If not, drag Keyhop from the Finder window into the list, or click + and choose it."
    );
    if let Some(a) = app {
        eprintln!("     It is here (press Cmd-Shift-G to type a place): {}", a.display());
        let _ = Command::new("/usr/bin/open").arg("-R").arg(a).status();
    }
    let _ = Command::new("/usr/bin/open").arg(PAGE).status();
    if ipc::send(&["status".into()]).is_none() {
        eprintln!("\nKeyhop is not running yet: brew services start keyhop");
    }
    eprintln!("\nWaiting. Ctrl-C ends only this.");
    while !works() && !ffi::trusted(false) {
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("granted");
    0
}
