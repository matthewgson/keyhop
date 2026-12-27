//! Keys that become others. macOS can do that by itself, before anything else sees the key, for each
//! keyboard separately. Keyhop only tells it once, so typing costs nothing and it works everywhere,
//! password fields included.
//!
//! Karabiner takes the keys from the real keyboards and types them on one of its own. That one is left
//! alone, so while Karabiner runs, all of this changes nothing, and once it quits, it is there already.
//!
//! When Keyhop ends, simpler ones stay, for which it is not needed. Only `keyhop keys off` takes them back.

use crate::config::{self, Config};
use crate::ffi::{self, Cf, Id, NIL, cfstr, name};
use crate::{ipc, keys};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDEventSystemClientCreateSimpleClient(a: Id) -> Id;
    fn IOHIDEventSystemClientCopyServices(c: Id) -> Id;
    fn IOHIDServiceClientConformsTo(s: Id, page: u32, usage: u32) -> u32;
    fn IOHIDServiceClientCopyProperty(s: Id, key: Id) -> Id;
    fn IOHIDServiceClientSetProperty(s: Id, key: Id, v: Id) -> u8;
    fn IOHIDServiceClientGetRegistryID(s: Id) -> Id;
    fn IONotificationPortCreate(main: u32) -> Id;
    fn IONotificationPortGetRunLoopSource(p: Id) -> Id;
    fn IOServiceMatching(class: *const i8) -> Id;
    fn IOServiceAddMatchingNotification(p: Id, kind: *const i8, what: Id, f: extern "C" fn(Id, u32), ctx: Id, out: *mut u32) -> i32;
    fn IOIteratorNext(i: u32) -> u32;
    fn IOObjectRelease(o: u32) -> i32;
    fn IORegistryEntryIDMatching(id: u64) -> Id;
    fn IOServiceGetMatchingService(main: u32, what: Id) -> u32;
    fn IORegistryEntryCreateCFProperty(e: u32, key: Id, a: Id, options: u32) -> Id;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFPreferencesAnyApplication: Id;
    static kCFPreferencesCurrentUser: Id;
    static kCFPreferencesCurrentHost: Id;
    fn CFPreferencesCopyKeyList(app: Id, user: Id, host: Id) -> Id;
    fn CFPreferencesCopyValue(key: Id, app: Id, user: Id, host: Id) -> Id;
    fn CFPreferencesSetValue(key: Id, v: Id, app: Id, user: Id, host: Id);
    fn CFPreferencesSynchronize(app: Id, user: Id, host: Id) -> u8;
}

type Map = Vec<(u64, u64)>;
type Keyboards = Vec<(Cf, String)>;

const FROM: &str = "HIDKeyboardModifierMappingSrc";
const TO: &str = "HIDKeyboardModifierMappingDst";

thread_local! {
    /// The keyboards that were told something, by their number in the system.
    static TOLD: RefCell<HashSet<i64>> = RefCell::new(HashSet::new());
    /// All of them by name, as `apply` last found them, because finding them takes 15 ms. Last comes what they were
    /// found with: they do not keep it themselves, and crash without it.
    static FOUND: RefCell<(Keyboards, Option<Cf>)> = const { RefCell::new((vec![], None)) };
}

/// Returns what has to stay for as long as one of them is used.
fn each(mut f: impl FnMut(Id, i64, &str)) -> Option<Cf> {
    unsafe {
        let client = Cf::own(IOHIDEventSystemClientCreateSimpleClient(NIL))?;
        let all = Cf::own(IOHIDEventSystemClientCopyServices(client.id()))?;
        for s in ffi::items(all.id()).filter(|s| IOHIDServiceClientConformsTo(*s, 1, 6) != 0) {
            let product = Cf::own(IOHIDServiceClientCopyProperty(s, name!("Product"))).and_then(|p| ffi::text(p.id())).unwrap_or_default();
            f(s, ffi::number(IOHIDServiceClientGetRegistryID(s)), product.trim());
        }
        drop(all);
        Some(client)
    }
}

fn pairs(list: Id) -> Map {
    let side = |d, k| ffi::number(ffi::value(d, cfstr(k).id())) as u64;
    ffi::items(list).map(|d| (side(d, FROM), side(d, TO))).collect()
}

fn told(s: Id) -> Map {
    Cf::own(unsafe { IOHIDServiceClientCopyProperty(s, name!("UserKeyMapping")) }).map_or(vec![], |l| pairs(l.id()))
}

/// What a keyboard follows of System Settings' "Modifier Keys". That comes first, and cannot be changed
/// here, only where it is saved. macOS does not even tell programs, but the list of devices has it.
fn system(id: i64) -> Map {
    let all = unsafe {
        let device = IOServiceGetMatchingService(0, IORegistryEntryIDMatching(id as u64));
        let all = Cf::own(IORegistryEntryCreateCFProperty(device, name!("HIDEventServiceProperties"), NIL, 0));
        IOObjectRelease(device);
        all
    };
    all.map_or(vec![], |a| pairs(ffi::value(a.id(), name!("HIDKeyboardModifierMappingPairs"))))
}

fn listed(map: &Map) -> Cf {
    let one = |(from, to): &(u64, u64)| {
        let (from, to) = (ffi::whole(*from as i64), ffi::whole(*to as i64));
        ffi::dictionary(&[(cfstr(FROM).id(), from.id()), (cfstr(TO).id(), to.id())])
    };
    let list: Vec<Cf> = map.iter().map(one).collect();
    let ids: Vec<Id> = list.iter().map(Cf::id).collect();
    ffi::array(&ids)
}

fn tell(s: Id, map: &Map) {
    unsafe { IOHIDServiceClientSetProperty(s, name!("UserKeyMapping"), listed(map).id()) };
}

fn same(a: &Map, b: &Map) -> bool {
    a.len() == b.len() && a.iter().all(|p| b.contains(p))
}

/// What `cfg` changes on the keyboard with this name, with Keyhop there to do the rest or without it.
fn wanted(cfg: &Config, name: &str, there: bool) -> Map {
    let mut map: Map = cfg.only.iter().filter(|o| o.0 == name).flat_map(|o| o.1.clone()).collect();
    let rest: Map = if there { &cfg.change } else { &cfg.without }.iter().filter(|c| !map.iter().any(|m| m.0 == c.0)).copied().collect();
    map.extend(rest);
    map
}

/// The same while the grid and the like are on in a place that keeps the keyboard to itself.
fn detoured(mut map: Map, stand_ins: &[(u16, u16)]) -> Map {
    let all = keys::silenced(stand_ins);
    let via = |u: u64| all.iter().find(|a| a.0 == u).map(|a| a.1);
    map.iter_mut().for_each(|p| p.1 = via(p.1).unwrap_or(p.1));
    let rest: Map = all.iter().filter(|a| !map.iter().any(|p| p.0 == a.0)).copied().collect();
    map.extend(rest);
    map
}

/// Keys that System Settings changes before `ours` can.
fn in_the_way(system: &Map, ours: &Map) -> Map {
    system.iter().filter(|(from, to)| from != to && ours.iter().any(|o| o.0 == *from)).copied().collect()
}

/// For the helper of a Keyhop that was killed during a detour: letters have to be letters again.
pub fn restore() {
    let cfg = config::load().0;
    each(|s, _, name| if !name.starts_with("Karabiner") { tell(s, &wanted(&cfg, name, false)) });
}

/// The same as `apply` in a hurry: somebody is about to press the next key.
pub fn detour(cfg: &Config, stand_ins: Option<&[(u16, u16)]>) {
    FOUND.with_borrow(|found| {
        for (s, name) in &found.0 {
            let map = wanted(cfg, name, true);
            tell(s.id(), &if let Some(d) = stand_ins { detoured(map, d) } else { map });
        }
    });
}

/// Tell every keyboard what `cfg` says, unless it knows. Returns whether Karabiner is running.
pub fn apply(cfg: &Config, there: bool, detour: Option<&[(u16, u16)]>) -> bool {
    let mut karabiner = false;
    TOLD.with(|known| {
        let mut known = known.borrow_mut();
        let mut here = vec![];
        let mut found = vec![];
        let client = each(|s, id, name| {
            if name.starts_with("Karabiner") {
                karabiner = true;
                return;
            }
            here.push(id);
            found.push((Cf::keep(s), name.to_string()));
            let map = wanted(cfg, name, there);
            let map = if let Some(d) = detour { detoured(map, d) } else { map };
            // Only what is new: being told something makes a keyboard let go of its keys.
            if (known.contains(&id) || !map.is_empty()) && !same(&told(s), &map) {
                tell(s, &map);
                known.insert(id);
            }
        });
        FOUND.set((found.into_iter().filter_map(|(s, n)| Some((s?, n))).collect(), client));
        known.retain(|id| here.contains(id));
    });
    karabiner
}

// --- On and off -----------------------------------------------------------------------------

/// This file says that every key is to be itself, until `keyhop keys on`.
fn mark() -> PathBuf {
    ipc::dir().join("keys-off")
}
pub fn are_off() -> bool {
    mark().exists()
}

/// Change the keys as they are without Keyhop, also where System Settings would come first, for every
/// keyboard it ever knew.
pub fn on() -> Result<(), String> {
    let _ = std::fs::remove_file(mark());
    let cfg = config::load().0;
    let ours: Vec<u64> = cfg.change.iter().chain(&cfg.without).chain(cfg.only.iter().flat_map(|o| &o.1)).map(|c| c.0).collect();
    let mut before = remembered();
    let mut now = vec![];
    for (name, mut map) in saved() {
        let took = step_aside(&mut map, &ours);
        if !took.is_empty() {
            before.push((name.clone(), took));
            now.push((name, map));
        }
    }
    // First remember, then change.
    remember(&before)?;
    save(&now);
    Ok(())
}

/// Every key is itself again, or what System Settings made of it before.
pub fn off() -> Result<(), String> {
    std::fs::create_dir_all(ipc::dir()).and_then(|()| std::fs::write(mark(), "")).map_err(|e| format!("{}: {e}", mark().display()))?;
    let before = remembered();
    let mut now = vec![];
    for (name, mut map) in saved() {
        before.iter().filter(|b| b.0 == name).for_each(|b| put_back(&mut map, &b.1));
        if before.iter().any(|b| b.0 == name) {
            now.push((name, map));
        }
    }
    save(&now);
    clear();
    remember(&vec![])
}

fn clear() {
    each(|s, _, name| if !name.starts_with("Karabiner") && !told(s).is_empty() { tell(s, &vec![]) });
}

/// Take what is in the way of `ours` out of what System Settings has saved, and return it.
fn step_aside(map: &mut Map, ours: &[u64]) -> Map {
    let mut took = vec![];
    for p in map.iter_mut().filter(|p| p.0 != p.1 && ours.contains(&p.0)) {
        took.push(*p);
        p.1 = p.0;
    }
    took
}

/// The opposite, but not for keys that somebody has changed there since.
fn put_back(map: &mut Map, took: &Map) {
    for p in map.iter_mut().filter(|p| p.0 == p.1) {
        p.1 = took.iter().find(|t| t.0 == p.0).map_or(p.1, |t| t.1);
    }
}

const SAVED: &str = "com.apple.keyboard.modifiermapping.";
type Saved = Vec<(String, Map)>;

/// What System Settings has saved for each kind of keyboard.
fn saved() -> Saved {
    unsafe {
        let (all, user, host) = (kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesCurrentHost);
        let Some(keys) = Cf::own(CFPreferencesCopyKeyList(all, user, host)) else { return vec![] };
        let names = ffi::items(keys.id()).filter_map(ffi::text).filter(|k| k.starts_with(SAVED));
        names.filter_map(|k| Some((k.clone(), pairs(Cf::own(CFPreferencesCopyValue(cfstr(&k).id(), all, user, host))?.id())))).collect()
    }
}

fn save(entries: &Saved) {
    if entries.is_empty() {
        return;
    }
    unsafe {
        let (all, user, host) = (kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesCurrentHost);
        entries.iter().for_each(|(k, map)| CFPreferencesSetValue(cfstr(k).id(), listed(map).id(), all, user, host));
        CFPreferencesSynchronize(all, user, host);
    }
    // Has macOS read it now. Without this it would at the next login, or when the keyboard is connected again.
    let tool = "/System/Library/PrivateFrameworks/SystemAdministration.framework/Resources/activateSettings";
    if !std::process::Command::new(tool).arg("-u").status().is_ok_and(|s| s.success()) {
        eprintln!("keyhop: log out and in again for all of it to take effect");
    }
}

/// What was taken out of System Settings, a line for each kind of keyboard: its name, then from:to.
fn memory() -> PathBuf {
    ipc::dir().join("system-keys")
}
fn remembered() -> Saved {
    let pair = |p: &str| p.split_once(':').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
    let line = |l: &str| {
        let mut words = l.split(' ');
        Some((words.next()?.to_string(), words.filter_map(pair).collect()))
    };
    std::fs::read_to_string(memory()).unwrap_or_default().lines().filter_map(line).collect()
}
fn remember(entries: &Saved) -> Result<(), String> {
    let file = memory();
    if entries.is_empty() {
        let _ = std::fs::remove_file(file);
        return Ok(());
    }
    let line = |(name, map): &(String, Map)| map.iter().fold(name.clone(), |l, (a, b)| format!("{l} {a}:{b}")) + "\n";
    std::fs::create_dir_all(ipc::dir()).and_then(|()| std::fs::write(&file, entries.iter().map(line).collect::<String>())).map_err(|e| format!("{}: {e}", file.display()))
}

// --- Keyboards that come and go -------------------------------------------------------------

/// Call `f` whenever a keyboard or mouse comes or goes. It has to empty the list with `drain`.
pub fn watch(f: extern "C" fn(Id, u32)) {
    unsafe {
        let port = IONotificationPortCreate(0);
        ffi::on_main_loop(IONotificationPortGetRunLoopSource(port));
        for kind in [c"IOServiceFirstMatch", c"IOServiceTerminate"] {
            let mut list = 0;
            IOServiceAddMatchingNotification(port, kind.as_ptr(), IOServiceMatching(c"IOHIDEventService".as_ptr()), f, NIL, &mut list);
            drain(list);
        }
    }
}

/// macOS sends the next notification only after this.
pub fn drain(list: u32) {
    unsafe {
        loop {
            let o = IOIteratorNext(list);
            if o == 0 {
                return;
            }
            IOObjectRelease(o);
        }
    }
}

/// The keyboards by name, and what they have been told. For `keyhop keyboards`.
pub fn list(cfg: &Config) {
    if are_off() {
        println!("Every key is itself. To change that: keyhop keys on");
    }
    each(|s, id, name| {
        println!("{name}: {} keys changed", told(s).len());
        for (from, _) in in_the_way(&system(id), &wanted(cfg, name, true)) {
            let key = keys::usage_name(from);
            println!("    But System Settings changes {key} first. To end that: keyhop keys on");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::usage;

    #[test]
    fn a_detour_goes_by_what_a_key_is_and_not_where() {
        let k = |n| usage(n).unwrap();
        let code = |n| keys::code(n).unwrap();
        let map = detoured(vec![(k("caps-lock"), k("left-ctrl")), (k("a"), k("b")), (k("b"), k("a")), (k("f1"), k("a"))], &[(code("a"), code("f6"))]);
        let to = |n| map.iter().filter(|p| p.0 == k(n)).map(|p| p.1).collect::<Vec<_>>();
        assert_eq!((to("caps-lock"), to("b"), to("f1")), (vec![k("left-ctrl")], vec![k("f6")], vec![k("f6")]));
        assert_eq!((to("a"), to("c"), to("space")), (vec![7 << 32], vec![7 << 32], vec![]));
    }

    #[test]
    fn one_keyboard_can_differ_and_system_settings_can_be_in_the_way() {
        let k = |n| usage(n).unwrap();
        let cfg = config::parse("[keys]\nchange = { caps-lock = 'left-ctrl', esc = 'f13' }\nwithout-keyhop = { caps-lock = 'esc', right-cmd = 'right-opt' }\n[keys.only]\nOther = { esc = '`' }").0;
        assert_eq!(wanted(&cfg, "Mine", true), [(k("caps-lock"), k("left-ctrl")), (k("esc"), k("f13"))]);
        assert_eq!(wanted(&cfg, "Other", true), [(k("esc"), k("`")), (k("caps-lock"), k("left-ctrl"))]);
        // Without Keyhop, nobody makes Esc out of a short Control. And with Caps Lock as Esc, left Control must be one.
        assert_eq!(wanted(&cfg, "Mine", false), [(k("caps-lock"), k("esc")), (k("right-cmd"), k("right-opt"))]);
        assert_eq!(wanted(&cfg, "Other", false)[0], (k("esc"), k("`")));
        let system = vec![(k("caps-lock"), k("esc")), (k("right-opt"), k("fn"))];
        assert_eq!(in_the_way(&system, &wanted(&cfg, "Mine", true)), [(k("caps-lock"), k("esc"))]);
        let same = vec![(k("caps-lock"), k("caps-lock"))];
        assert!(in_the_way(&same, &wanted(&cfg, "Mine", true)).is_empty() && in_the_way(&system, &vec![]).is_empty());
    }

    #[test]
    fn system_settings_step_aside_and_come_back() {
        let k = |n| usage(n).unwrap();
        let (caps, esc, ctrl, opt, cmd) = (k("caps-lock"), k("esc"), k("left-ctrl"), k("right-opt"), k("right-cmd"));
        let before = vec![(caps, esc), (opt, cmd), (ctrl, ctrl)];
        let mut map = before.clone();
        let took = step_aside(&mut map, &[caps, ctrl, cmd]);
        assert_eq!((&took, &map), (&vec![(caps, esc)], &vec![(caps, caps), (opt, cmd), (ctrl, ctrl)]));
        assert!(step_aside(&mut map, &[caps, ctrl, cmd]).is_empty(), "once is enough");
        put_back(&mut map, &took);
        assert_eq!(map, before);
        // What somebody has chosen there since stays.
        let mut map = vec![(caps, ctrl)];
        put_back(&mut map, &took);
        assert_eq!(map, [(caps, ctrl)]);
    }

    /// `cargo test -- --ignored`. While Karabiner holds the keyboards, this does not disturb anybody.
    #[test]
    #[ignore = "changes the real keyboards for a moment"]
    fn real_keyboards_take_it_and_forget_it() {
        let cfg = config::parse("").0;
        let all = |ok: &dyn Fn(&str, Map) -> bool| {
            let mut n = 0;
            each(|s, _, name| if !name.starts_with("Karabiner") { n += 1; assert!(ok(name, told(s)), "{name}: {:x?}", told(s)) });
            n
        };
        let mut karabiner = false;
        each(|_, _, name| karabiner |= name.starts_with("Karabiner"));
        assert!(karabiner, "not without Karabiner");
        assert!(apply(&cfg, true, None));
        let n = all(&|name, map| same(&wanted(&cfg, name, true), &map));
        assert!(apply(&cfg, false, None));
        assert_eq!(all(&|name, map| same(&wanted(&cfg, name, false), &map)), n);
        clear();
        assert!(all(&|_, map| map.is_empty()) == n && n > 0);
        println!("{n} keyboards");
    }
}
