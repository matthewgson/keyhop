//! Global hot keys through Carbon. They need no permission, and macOS delivers them even while it
//! guards the keyboard for a password field. This is what lets Keyhop work there.

use crate::ffi::{Id, NIL};
use std::collections::HashMap;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

unsafe extern "C" {
    fn GetEventDispatcherTarget() -> Id;
    fn InstallEventHandler(target: Id, f: extern "C" fn(Id, Id, Id) -> i32, n: usize, types: *const EventType, data: Id, out: *mut Id) -> i32;
    fn RegisterEventHotKey(key: u32, mods: u32, id: KeyId, target: Id, options: u32, out: *mut Id) -> i32;
    fn UnregisterEventHotKey(k: Id) -> i32;
    fn GetEventParameter(e: Id, name: u32, kind: u32, actual: Id, size: usize, actual_size: Id, out: *mut KeyId) -> i32;
    fn GetEventKind(e: Id) -> u32;
}

const OURS: u32 = u32::from_be_bytes(*b"khop");
const DOWN: u32 = 5;
const UP: u32 = 6;

/// A key and its Carbon modifiers.
pub type Combo = (u16, u32);

extern "C" fn pressed(_: Id, event: Id, _: Id) -> i32 {
    let mut k = KeyId::default();
    let (direct, hkid) = (u32::from_be_bytes(*b"----"), u32::from_be_bytes(*b"hkid"));
    let e = unsafe { GetEventParameter(event, direct, hkid, NIL, size_of::<KeyId>(), NIL, &mut k) };
    if e != 0 || k.signature != OURS {
        return -9874; // Not ours: pass it on.
    }
    crate::app::hot_key((k.id as u16, k.id >> 16), unsafe { GetEventKind(event) } == DOWN);
    0
}

#[derive(Default)]
pub struct HotKeys(HashMap<Combo, Id>);

impl HotKeys {
    pub fn new() -> HotKeys {
        let class = u32::from_be_bytes(*b"keyb");
        let types = [EventType { class, kind: DOWN }, EventType { class, kind: UP }];
        unsafe { InstallEventHandler(GetEventDispatcherTarget(), pressed, 2, types.as_ptr(), NIL, &mut NIL.clone()) };
        HotKeys::default()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Hold exactly these.
    pub fn set(&mut self, want: &[Combo]) {
        self.0.retain(|c, k| {
            let keep = want.contains(c);
            if !keep {
                unsafe { UnregisterEventHotKey(*k) };
            }
            keep
        });
        for c in want {
            self.0.entry(*c).or_insert_with(|| {
                let mut out = NIL;
                let id = KeyId { signature: OURS, id: u32::from(c.0) | c.1 << 16 };
                unsafe { RegisterEventHotKey(c.0.into(), c.1, id, GetEventDispatcherTarget(), 0, &mut out) };
                out
            });
        }
        self.0.retain(|_, k| !k.is_null());
    }
}
