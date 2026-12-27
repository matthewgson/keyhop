//! Above permission alerts and password prompts. Those are in a layer of the screen of their own, and no
//! window level, not even the highest, reaches over it. The only way there is a layer that is higher still.
//!
//! These functions are private: macOS has no public ones for this. (The others are in `mac.rs`.) They are looked up
//! by name, so if a later macOS drops them, the grid is where any other window can be.

use crate::ffi::{self, Id, msg};
use std::ffi::{CStr, c_char};
use std::sync::OnceLock;

/// Administrator prompts are at 200, permission alerts at 300, Notification Center on the lock screen at 400.
const HEIGHT: i32 = 350;

unsafe extern "C" {
    fn dlsym(from: isize, name: *const c_char) -> Id;
}

struct Layer {
    connection: i32,
    space: u64,
    add: unsafe extern "C" fn(i32, u64, Id, i32) -> i32,
}

fn make() -> Option<Layer> {
    /// A function of any library that is loaded. AppKit brings the one that has these.
    macro_rules! find {
        ($name:expr, $kind:ty) => {{
            let f = unsafe { dlsym(-2, CStr::as_ptr($name)) };
            if f.is_null() {
                return None;
            }
            unsafe { std::mem::transmute::<Id, $kind>(f) }
        }};
    }
    let connection = find!(c"SLSMainConnectionID", unsafe extern "C" fn() -> i32);
    let create = find!(c"SLSSpaceCreate", unsafe extern "C" fn(i32, i32, Id) -> u64);
    let raise = find!(c"SLSSpaceSetAbsoluteLevel", unsafe extern "C" fn(i32, u64, i32) -> i32);
    let show = find!(c"SLSShowSpaces", unsafe extern "C" fn(i32, Id) -> i32);
    let add = find!(c"SLSSpaceAddWindowsAndRemoveFromSpaces", unsafe extern "C" fn(i32, u64, Id, i32) -> i32);
    unsafe {
        let connection = connection();
        let space = create(connection, 1, ffi::NIL);
        if space == 0 || raise(connection, space, HEIGHT) != 0 {
            return None;
        }
        show(connection, ffi::array(&[ffi::whole(space as i64).id()]).id());
        Some(Layer { connection, space, add })
    }
}

/// Move a window there. It stays when it is hidden and shown again. False if macOS has no such layer.
pub fn put(window: Id) -> bool {
    static LAYER: OnceLock<Option<Layer>> = OnceLock::new();
    let Some(l) = LAYER.get_or_init(make) else { return false };
    let number = ffi::whole(msg!(i64; window, c"windowNumber"));
    let from_every_space = 7;
    unsafe { (l.add)(l.connection, l.space, ffi::array(&[number.id()]).id(), from_every_space) };
    true
}
