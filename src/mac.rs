//! The hardware behind `dials.rs`: displays, their backlights and pictures, the cable to a monitor, and sound.
//!
//! macOS has no public functions for the backlight, nor for sending a monitor commands. Those here are private and looked
//! up by name: if a later macOS drops them, monitors get a darker picture instead, which is public.

use crate::ddc::Wire;
use crate::dials::{Display, Loud, Output, Table, World};
use crate::ffi::{self, Cf, Id, NIL, cfstr, find, items, name, number, value};
use crate::geom::{Point, Rect};
use crate::sound::{self, Address, EVERYWHERE, OUTPUT, Quiet, SYSTEM, State, code};
use std::collections::HashMap;
use std::ffi::{CStr, c_char};
use std::path::PathBuf;
use std::time::Duration;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(n: u32, list: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(d: u32) -> Rect;
    fn CGDisplayIsBuiltin(d: u32) -> u32;
    fn CGDisplayVendorNumber(d: u32) -> u32;
    fn CGDisplayModelNumber(d: u32) -> u32;
    fn CGDisplaySerialNumber(d: u32) -> u32;
    fn CGDisplayGammaTableCapacity(d: u32) -> u32;
    fn CGGetDisplayTransferByTable(d: u32, room: u32, r: *mut f32, g: *mut f32, b: *mut f32, count: *mut u32) -> i32;
    fn CGSetDisplayTransferByTable(d: u32, n: u32, r: *const f32, g: *const f32, b: *const f32) -> i32;
    fn CGWindowListCopyWindowInfo(options: u32, beside: u32) -> Id;
    fn CGRectMakeWithDictionaryRepresentation(d: Id, r: *mut Rect) -> bool;
}
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> Id;
    fn IOServiceGetMatchingServices(port: u32, matching: Id, list: *mut u32) -> i32;
    fn IOIteratorNext(list: u32) -> u32;
    fn IOObjectRelease(o: u32) -> i32;
    fn IORegistryEntryGetPath(e: u32, plane: *const c_char, path: *mut c_char) -> i32;
    fn IORegistryEntryGetParentEntry(e: u32, plane: *const c_char, parent: *mut u32) -> i32;
    fn IORegistryEntryGetRegistryEntryID(e: u32, id: *mut u64) -> i32;
    fn IORegistryEntryCreateCFProperty(e: u32, key: Id, a: Id, options: u32) -> Id;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDictionaryGetCount(d: Id) -> isize;
    fn CFDictionaryGetKeysAndValues(d: Id, k: *mut Id, v: *mut Id);
}

const PLANE: &CStr = c"IOService";
const DISPLAY_SERVICES: &CStr = c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";
const CORE_DISPLAY: &CStr = c"/System/Library/Frameworks/CoreDisplay.framework/CoreDisplay";
const IOKIT: &CStr = c"/System/Library/Frameworks/IOKit.framework/IOKit";

type Transfer = unsafe extern "C" fn(Id, u32, u32, *mut u8, u32) -> i32;

struct Private {
    about: Option<unsafe extern "C" fn(u32) -> Id>,
    can: Option<unsafe extern "C" fn(u32) -> u8>,
    get: Option<unsafe extern "C" fn(u32, *mut f32) -> i32>,
    set: Option<unsafe extern "C" fn(u32, f32) -> i32>,
    open: Option<unsafe extern "C" fn(Id, u32) -> Id>,
    write: Option<Transfer>,
    read: Option<Transfer>,
}

impl Private {
    fn new() -> Private {
        Private {
            about: find!(CORE_DISPLAY, c"CoreDisplay_DisplayCreateInfoDictionary", unsafe extern "C" fn(u32) -> Id),
            can: find!(DISPLAY_SERVICES, c"DisplayServicesCanChangeBrightness", unsafe extern "C" fn(u32) -> u8),
            get: find!(DISPLAY_SERVICES, c"DisplayServicesGetBrightness", unsafe extern "C" fn(u32, *mut f32) -> i32),
            set: find!(DISPLAY_SERVICES, c"DisplayServicesSetBrightness", unsafe extern "C" fn(u32, f32) -> i32),
            open: find!(IOKIT, c"IOAVServiceCreateWithService", unsafe extern "C" fn(Id, u32) -> Id),
            write: find!(IOKIT, c"IOAVServiceWriteI2C", Transfer),
            read: find!(IOKIT, c"IOAVServiceReadI2C", Transfer),
        }
    }
}

// --- The registry of devices ----------------------------------------------------------------

/// Something in it, let go of when no longer needed.
struct Entry(u32);
impl Drop for Entry {
    fn drop(&mut self) {
        unsafe { IOObjectRelease(self.0) };
    }
}
impl Entry {
    fn path(&self) -> String {
        let mut b = [0 as c_char; 512];
        unsafe { IORegistryEntryGetPath(self.0, PLANE.as_ptr(), b.as_mut_ptr()) };
        unsafe { CStr::from_ptr(b.as_ptr()) }.to_string_lossy().into_owned()
    }
    fn says(&self, key: &str) -> String {
        Cf::own(unsafe { IORegistryEntryCreateCFProperty(self.0, cfstr(key).id(), NIL, 0) }).and_then(|v| ffi::string(v.id())).unwrap_or_default()
    }
    fn parent(&self) -> Option<Entry> {
        let mut p = 0;
        (unsafe { IORegistryEntryGetParentEntry(self.0, PLANE.as_ptr(), &mut p) } == 0).then(|| Entry(p))
    }
    fn number(&self) -> u64 {
        let mut n = 0;
        unsafe { IORegistryEntryGetRegistryEntryID(self.0, &mut n) };
        n
    }
}

/// The ends of the cables to all external monitors. Finding them sends nothing.
fn plugs() -> Vec<Entry> {
    let mut list = 0;
    // The function takes over the dictionary.
    if unsafe { IOServiceGetMatchingServices(0, IOServiceMatching(c"DCPAVServiceProxy".as_ptr()), &mut list) } != 0 {
        return vec![];
    }
    let list = Entry(list);
    let all = std::iter::from_fn(|| Some(unsafe { IOIteratorNext(list.0) }).filter(|s| *s != 0).map(Entry));
    all.filter(|e| e.says("Location") == "External").collect()
}

/// The name that a display and its plug have in common, such as 'dispext1': in the one path as
/// 'dispext1@14000000', in the other as 'dispext1:dcpav-service-epic:0'.
fn port(path: &str) -> Option<&str> {
    path.split('/').find_map(|p| {
        let (name, _) = p.split_once(['@', ':'])?;
        let digits = name.strip_prefix("dispext").or(name.strip_prefix("disp"))?;
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(name)
    })
}

/// Which plug belongs to the display at `path`. `alone`: it is the only one.
fn plug_of(path: &str, plugs: &[String], alone: bool) -> Option<usize> {
    let same = |p: &String| port(path).is_some() && port(p) == port(path);
    // On a Mac whose names are different there can be no mistake if there is one of each.
    plugs.iter().position(same).or((alone && plugs.len() == 1 && port(&plugs[0]).is_none()).then_some(0))
}

// --- The cable ------------------------------------------------------------------------------

struct Cable {
    service: Cf,
    /// The monitor's address, or that of a converter in between that passes commands on.
    chip: u32,
    write: Transfer,
    read: Transfer,
}

impl Wire for Cable {
    fn write(&mut self, bytes: &[u8]) -> bool {
        let mut b = bytes.to_vec();
        unsafe { (self.write)(self.service.id(), self.chip, 0x51, b.as_mut_ptr(), b.len() as u32) == 0 }
    }
    fn read(&mut self, offset: u32) -> Option<[u8; 11]> {
        let mut b = [0u8; 11];
        (unsafe { (self.read)(self.service.id(), self.chip, offset, b.as_mut_ptr(), 11) } == 0).then_some(b)
    }
    fn pause(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

// --- Sound ----------------------------------------------------------------------------------

/// The volume that can be changed: that of all channels together, or else that of the first two.
fn volumes(output: u32) -> Vec<Address> {
    let can = |a: &Address| sound::settable(output, a);
    let whole = [[code(b"vmvc"), OUTPUT, 0], [code(b"volm"), OUTPUT, 0]].into_iter().find(can);
    whole.map_or_else(|| [1, 2].map(|c| [code(b"volm"), OUTPUT, c]).into_iter().filter(can).collect(), |a| vec![a])
}
const MUTE: Address = [code(b"mute"), OUTPUT, 0];

// --------------------------------------------------------------------------------------------

pub struct Mac {
    private: Private,
    /// The cables that are open, by the display's key.
    cables: HashMap<String, Cable>,
    /// What is remembered about monitors.
    file: PathBuf,
    /// In tests: what was set, instead of setting it.
    pretend: Option<HashMap<String, f64>>,
    pictures: HashMap<u32, Table>,
    /// Outputs that are made quieter, and how often and when that failed for others. By `uid`.
    quiet: HashMap<String, Quiet>,
    failed: HashMap<String, (u32, f64)>,
}

impl Mac {
    pub fn new(file: PathBuf, dry: bool) -> Mac {
        Mac { private: Private::new(), cables: HashMap::new(), file, pretend: dry.then(HashMap::new), pictures: HashMap::new(), quiet: HashMap::new(), failed: HashMap::new() }
    }
    /// In a test, say what would be set and act as if. True if that is so.
    fn pretended(&mut self, what: String, v: f64) -> bool {
        let Some(p) = &mut self.pretend else { return false };
        eprintln!("set {what} {v:.4}");
        p.insert(what, v);
        true
    }
    fn pretends(&self, what: &str) -> Option<f64> {
        self.pretend.as_ref()?.get(what).copied()
    }
    fn about(&self, d: u32) -> Option<Cf> {
        Cf::own(unsafe { self.private.about?(d) })
    }
    /// The new one runs before the old one ends, or the sound would be at full volume in between. If there is none, it
    /// is better at full volume than gone.
    fn replace(&mut self, uid: &str, new: Result<Quiet, Loud>) -> Result<(), Loud> {
        match new {
            Ok(q) => drop((self.failed.remove(uid), self.quiet.insert(uid.into(), q))),
            Err(e) => {
                eprintln!("keyhop: the sound of an output cannot be made quieter: {e:?}");
                self.quiet.remove(uid);
                if e == Loud::Failed {
                    let times = self.failed.get(uid).map_or(0, |f| f.0 + 1);
                    self.failed.insert(uid.into(), (times, ffi::now()));
                }
                return Err(e);
            }
        }
        Ok(())
    }
}

/// Any one value of a dictionary. For names in several languages, of which there is only one.
fn any(d: Id) -> Option<Id> {
    let n = if d.is_null() { 0 } else { unsafe { CFDictionaryGetCount(d) } };
    let (mut k, mut v) = (vec![NIL; n as usize], vec![NIL; n as usize]);
    if n > 0 {
        unsafe { CFDictionaryGetKeysAndValues(d, k.as_mut_ptr(), v.as_mut_ptr()) };
    }
    v.first().copied()
}

impl World for Mac {
    fn now(&self) -> f64 {
        ffi::now()
    }

    fn displays(&mut self) -> Vec<Display> {
        let (mut ids, mut n) = ([0u32; 16], 0);
        if unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) } != 0 {
            return vec![];
        }
        let plugs = plugs();
        let paths: Vec<String> = plugs.iter().map(Entry::path).collect();
        let ids = &ids[..n as usize];
        let external = ids.iter().filter(|d| unsafe { CGDisplayIsBuiltin(**d) } == 0).count();
        let one = |&id: &u32| {
            let (vendor, model, serial) = unsafe { (CGDisplayVendorNumber(id), CGDisplayModelNumber(id), CGDisplaySerialNumber(id)) };
            let builtin = unsafe { CGDisplayIsBuiltin(id) } != 0;
            let about = self.about(id);
            let get = |k: &str| about.as_ref().map_or(NIL, |a| value(a.id(), cfstr(k).id()));
            let path = ffi::string(get("IODisplayLocation")).unwrap_or_default();
            let names = get("DisplayProductName");
            let english = if names.is_null() { NIL } else { value(names, name!("en_US")) };
            let named = ffi::string(english).or_else(|| any(names).and_then(ffi::string)).filter(|n| !n.is_empty() && !builtin);
            Display {
                id,
                name: named.unwrap_or_else(|| if builtin { "the built-in display".into() } else { "this monitor".into() }),
                key: format!("{vendor:04x}-{model:04x}-{serial:x}"),
                frame: unsafe { CGDisplayBounds(id) },
                own: self.private.set.is_some() && self.private.can.is_some_and(|f| unsafe { f(id) } != 0),
                // As the monitor's own description begins, whose numbers have their bytes the other way around.
                sound: format!("{vendor:04X}{:04X}-", (model as u16).swap_bytes()),
                link: plug_of(&path, &paths, external == 1).filter(|_| !builtin).map_or(0, |i| plugs[i].number()),
                path,
            }
        };
        ids.iter().map(one).collect()
    }

    fn focused(&mut self, all: &[Display], front: i32, pointer: Point) -> usize {
        // On the screen, without the desktop, from front to back.
        let list = Cf::own(unsafe { CGWindowListCopyWindowInfo(1 | 16, 0) });
        let own = |w: &Id| number(value(*w, name!("kCGWindowOwnerPID"))) == i64::from(front);
        let frame = |w: Id| {
            let (d, mut r) = (value(w, name!("kCGWindowBounds")), Rect::default());
            (!d.is_null() && unsafe { CGRectMakeWithDictionaryRepresentation(d, &mut r) }).then_some(r)
        };
        // Not a mere speck, as some apps have.
        let real = |r: &Rect| r.w >= 60.0 && r.h >= 60.0;
        let window = list.as_ref().and_then(|l| items(l.id()).filter(own).filter_map(frame).find(real));
        window.and_then(|r| place(all, r)).or_else(|| all.iter().position(|d| d.frame.contains(pointer))).unwrap_or(0)
    }

    fn backlight(&mut self, d: u32) -> Option<f64> {
        if let Some(v) = self.pretends(&format!("backlight {d}")) {
            return Some(v);
        }
        let mut v = 0f32;
        (unsafe { self.private.get?(d, &mut v) } == 0).then_some(f64::from(v))
    }
    fn set_backlight(&mut self, d: u32, v: f64) -> bool {
        self.pretended(format!("backlight {d}"), v) || self.private.set.is_some_and(|f| unsafe { f(d, v as f32) } == 0)
    }

    fn wire(&mut self, d: &Display) -> Option<&mut dyn Wire> {
        // A test must not send anything to anybody's monitor.
        if self.pretend.is_some() || d.link == 0 {
            return None;
        }
        if !self.cables.contains_key(&d.key) {
            let plug = plugs().into_iter().find(|p| p.number() == d.link)?;
            let (open, write, read) = (self.private.open?, self.private.write?, self.private.read?);
            let service = Cf::own(unsafe { open(NIL, plug.0) })?;
            // This one takes commands for the monitor at an address of its own. At the usual one it swallows them.
            let converter = plug.parent().is_some_and(|p| p.says("EPICProviderClass") == "AppleDCPMCDP29XX");
            self.cables.insert(d.key.clone(), Cable { service, chip: if converter { 0xb7 } else { 0x37 }, write, read });
        }
        self.cables.get_mut(&d.key).map(|c| c as &mut dyn Wire)
    }
    fn close_wires(&mut self) {
        self.cables.clear();
        self.quiet.values_mut().for_each(Quiet::doubt);
        self.failed.clear();
    }

    fn table(&mut self, d: u32) -> Option<Table> {
        if let Some(t) = self.pictures.get(&d) {
            return Some(t.clone());
        }
        let room = unsafe { CGDisplayGammaTableCapacity(d) };
        let (mut t, mut n) = (vec![0f32; room as usize * 3], 0);
        let (r, rest) = t.split_at_mut(room as usize);
        let (g, b) = rest.split_at_mut(room as usize);
        let e = unsafe { CGGetDisplayTransferByTable(d, room, r.as_mut_ptr(), g.as_mut_ptr(), b.as_mut_ptr(), &mut n) };
        (e == 0 && n == room).then_some(t)
    }
    fn set_table(&mut self, d: u32, t: &Table) -> bool {
        let n = t.len() / 3;
        if self.pretended(format!("picture {d}"), t.iter().fold(0f32, |m, v| m.max(*v)).into()) {
            self.pictures.insert(d, t.clone());
            return true;
        }
        n > 0 && unsafe { CGSetDisplayTransferByTable(d, n as u32, t.as_ptr(), t[n..].as_ptr(), t[2 * n..].as_ptr()) } == 0
    }

    fn output(&mut self) -> Option<Output> {
        let id = sound::get(SYSTEM, &[code(b"dOut"), EVERYWHERE, 0], 0u32).filter(|d| *d != 0)?;
        let says = |what| sound::get(id, &[code(what), EVERYWHERE, 0], NIL).and_then(Cf::own).and_then(|s| ffi::string(s.id())).unwrap_or_default();
        Some(Output { id, name: says(b"lnam"), uid: says(b"uid ") })
    }
    fn volume(&mut self, o: u32) -> Option<f64> {
        let can = volumes(o);
        let v = sound::get(o, can.first()?, 0f32)?;
        Some(self.pretends(&format!("volume {o}")).unwrap_or(v.into()))
    }
    fn set_volume(&mut self, o: u32, v: f64) -> bool {
        // Every channel, also if one of them does not work.
        self.pretended(format!("volume {o}"), v) || volumes(o).iter().filter(|a| sound::set(o, a, v as f32)).count() > 0
    }
    fn muted(&mut self, o: u32) -> bool {
        self.pretends(&format!("mute {o}")).map_or_else(|| sound::get(o, &MUTE, 0u32) == Some(1), |v| v == 1.0)
    }
    fn set_muted(&mut self, o: u32, on: bool) -> bool {
        self.pretended(format!("mute {o}"), f64::from(u8::from(on))) || sound::set(o, &MUTE, u32::from(on))
    }

    fn soften(&mut self, uid: &str, v: Option<f64>) -> Result<(), Loud> {
        if self.pretended(format!("sound {uid}"), v.unwrap_or(1.0)) {
            return Ok(());
        }
        if v.is_some() {
            sound::listen();
        }
        // One that is gone keeps its volume for when it comes back.
        let Some(v) = v.filter(|_| sound::with_uid(uid).is_some()) else {
            self.quiet.remove(uid);
            return Ok(());
        };
        if let Some(q) = self.quiet.get_mut(uid)
            && q.fits()
        {
            q.set(v);
            return Ok(());
        }
        // Trying interrupts the sound, and makes a device, which is reported as a change, which is a reason to try again.
        if self.failed.get(uid).is_some_and(|f| ffi::now() - f.1 < f64::from(1 << f.0.min(10)) - 0.1) {
            return Err(Loud::Failed);
        }
        self.replace(uid, Quiet::new(uid, v))
    }
    fn rest(&mut self) -> bool {
        let now = ffi::now();
        let all: Vec<_> = self.quiet.iter_mut().map(|(uid, q)| (uid.clone(), q.check(now))).collect();
        for (uid, _) in all.iter().filter(|a| a.1 == State::Broken) {
            let new = self.quiet[uid].anew();
            let _ = self.replace(uid, new);
        }
        all.iter().any(|a| a.1 != State::Waiting)
    }
    fn remembered(&mut self) -> String {
        std::fs::read_to_string(&self.file).unwrap_or_default()
    }
    fn remember(&mut self, what: &str) {
        // On the disk before the command goes out: the Mac may have to be turned off after it.
        let new = self.file.with_extension("new");
        let write = || {
            use std::io::Write;
            let mut f = std::fs::File::create(&new)?;
            f.write_all(what.as_bytes())?;
            f.sync_all()?;
            std::fs::rename(&new, &self.file)
        };
        if let Err(e) = write() {
            eprintln!("keyhop: {}: {e}", self.file.display());
        }
    }
}

/// The display that shows most of a window.
fn place(all: &[Display], window: Rect) -> Option<usize> {
    let shared = |d: &Display| {
        let r = d.frame.overlap(window);
        r.w.max(0.0) * r.h.max(0.0)
    };
    (0..all.len()).filter(|i| shared(&all[*i]) > 0.0).max_by(|a, b| shared(&all[*a]).total_cmp(&shared(&all[*b])))
}

#[cfg(test)]
#[path = "mac_tests.rs"]
mod tests;
