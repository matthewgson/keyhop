//! For the sandbox: press keys the way a keyboard would, and guard the keyboard the way a password
//! field does. Only keys that neither a person nor macOS uses: F14 and F15 are not among them, they change the brightness. F20 is
//! left out because something on this Mac keeps it from every app.
//!
//!   press +f16 40 -f16       down, 40 ms, up          press =f16     an automatic repeat
//!   press guard ... open     secure input on and off again (off at the end in any case)
//!   press has +l             wait until Keyhop has the keyboard, or stop: letters must not reach any app
//!   press lock ... unlock    say that the screen is locked, to the sandbox only
//!   press quiet              wait until nobody has typed for a second
use std::ffi::c_void;
type Id = *mut c_void;
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn EnableSecureEventInput() -> i32;
    fn DisableSecureEventInput() -> i32;
}
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceCreate(s: i32) -> Id;
    fn CGEventCreateKeyboardEvent(s: Id, k: u16, d: bool) -> Id;
    fn CGEventSetType(e: Id, t: u32);
    fn CGEventSetFlags(e: Id, f: u64);
    fn CGEventSetIntegerValueField(e: Id, f: u32, v: i64);
    fn CGEventPost(l: u32, e: Id);
    fn CGEventSourceSecondsSinceLastEventType(s: i32, t: u32) -> f64;
    fn CFNotificationCenterGetDistributedCenter() -> Id;
    fn CFNotificationCenterPostNotification(c: Id, name: Id, object: Id, info: Id, at_once: u8);
    fn CFStringCreateWithCString(a: Id, s: *const std::ffi::c_char, enc: u32) -> Id;
}
const KEYS: [(&str, u16); 8] = [("f13", 105), ("f16", 106), ("f17", 64), ("f18", 79), ("f19", 80), ("l", 37), ("c", 8), ("space", 49)];
/// Key, its flags when down.
const MODIFIERS: [(&str, u16, u64); 3] = [("right-cmd", 54, 0x10_0110), ("right-ctrl", 62, 0x4_2100), ("fn", 63, 0x80_0100)];

/// Whether `ok` came true within so many milliseconds.
fn wait(ms: u32, ok: impl Fn() -> bool) -> bool {
    (0..ms).any(|_| ok() || { std::thread::sleep(std::time::Duration::from_millis(1)); false })
}

fn main() {
    let src = unsafe { CGEventSourceCreate(1) };
    let mut guards = 0;
    for a in std::env::args().skip(1) {
        println!("# {a}");
        if let Ok(ms) = a.parse() {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            continue;
        }
        match a.as_str() {
            "guard" => {
                unsafe { EnableSecureEventInput() };
                guards += 1;
                continue;
            }
            "open" => {
                unsafe { DisableSecureEventInput() };
                guards -= 1;
                continue;
            }
            "lock" | "unlock" => {
                let name = if a == "lock" { c"keyhop.sandbox.screenIsLocked" } else { c"keyhop.sandbox.screenIsUnlocked" };
                let none = std::ptr::null_mut;
                unsafe { CFNotificationCenterPostNotification(CFNotificationCenterGetDistributedCenter(), CFStringCreateWithCString(none(), name.as_ptr(), 0x0800_0100), none(), none(), 1) };
                continue;
            }
            "has" => {
                let log = std::env::var("KEYHOP_DIR").expect("run by the sandbox") + "/log";
                if !wait(300, || std::fs::read_to_string(&log).is_ok_and(|l| l.contains("has the keyboard"))) {
                    eprintln!("Keyhop does not have the keyboard");
                    break;
                }
                continue;
            }
            "quiet" => {
                wait(30_000, || [10, 11, 12].iter().all(|k| unsafe { CGEventSourceSecondsSinceLastEventType(1, *k) } > 1.0));
                continue;
            }
            _ => {}
        }
        let (how, key) = a.split_at(1);
        unsafe {
            let e = if let Some((_, k, flags)) = MODIFIERS.iter().find(|m| m.0 == key) {
                let e = CGEventCreateKeyboardEvent(src, *k, how == "+");
                CGEventSetType(e, 12);
                CGEventSetFlags(e, if how == "+" { *flags } else { 0x100 });
                e
            } else {
                let k = KEYS.iter().find(|k| k.0 == key).expect("one of KEYS or MODIFIERS").1;
                let e = CGEventCreateKeyboardEvent(src, k, how != "-");
                CGEventSetFlags(e, if k < 50 { 0x100 } else { 0x80_0100 });
                CGEventSetIntegerValueField(e, 8, i64::from(how == "="));
                e
            };
            CGEventPost(0, e);
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    for _ in 0..guards {
        unsafe { DisableSecureEventInput() };
    }
}
