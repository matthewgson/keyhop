//! Sound outputs, and a volume for those that have none, as most monitors.
//!
//! For such an output, macOS hands Keyhop what all apps play there and keeps it from the output itself (a "tap", public since
//! macOS 14.4). Keyhop plays it there, quieter. Nothing is kept: every piece is multiplied and passed on at once.
//! At full volume there is no tap at all. When Keyhop ends, however that happens, macOS removes the tap and the sound goes its own
//! way again, at full volume.

use crate::dials::Loud;
use crate::ffi::{self, Id, NIL, array, cfstr, class, dictionary, find, msg, whole};
use std::ffi::{CStr, c_void};
use std::ptr::null;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// An address in CoreAudio: what, whose, and which channel.
pub type Address = [u32; 3];
type Listener = extern "C" fn(u32, u32, *const Address, Id) -> i32;
type Play = extern "C" fn(u32, Id, *const Buffers, Id, *mut Buffers, Id, Id) -> i32;

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectHasProperty(o: u32, a: *const Address) -> u8;
    fn AudioObjectIsPropertySettable(o: u32, a: *const Address, out: *mut u8) -> i32;
    fn AudioObjectGetPropertyDataSize(o: u32, a: *const Address, nq: u32, q: *const c_void, size: *mut u32) -> i32;
    fn AudioObjectGetPropertyData(o: u32, a: *const Address, nq: u32, q: *const c_void, size: *mut u32, out: *mut c_void) -> i32;
    fn AudioObjectSetPropertyData(o: u32, a: *const Address, nq: u32, q: *const c_void, size: u32, v: *const c_void) -> i32;
    fn AudioObjectAddPropertyListener(o: u32, a: *const Address, f: Listener, with: Id) -> i32;
    fn AudioObjectRemovePropertyListener(o: u32, a: *const Address, f: Listener, with: Id) -> i32;
    fn AudioHardwareCreateProcessTap(what: Id, tap: *mut u32) -> i32;
    fn AudioHardwareDestroyProcessTap(tap: u32) -> i32;
    fn AudioHardwareCreateAggregateDevice(what: Id, device: *mut u32) -> i32;
    fn AudioHardwareDestroyAggregateDevice(device: u32) -> i32;
    fn AudioDeviceCreateIOProcID(device: u32, f: Play, with: Id, run: *mut Id) -> i32;
    fn AudioDeviceDestroyIOProcID(device: u32, run: Id) -> i32;
    fn AudioDeviceStart(device: u32, run: Id) -> i32;
    fn AudioDeviceStop(device: u32, run: Id) -> i32;
}

pub const fn code(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}
pub const EVERYWHERE: u32 = code(b"glob");
pub const OUTPUT: u32 = code(b"outp");
const INPUT: u32 = code(b"inpt");
/// CoreAudio itself.
pub const SYSTEM: u32 = 1;

const fn of(what: &[u8; 4]) -> Address {
    [code(what), EVERYWHERE, 0]
}

pub fn get<T: Copy>(object: u32, a: &Address, v: T) -> Option<T> {
    let there = unsafe { AudioObjectHasProperty(object, a) != 0 };
    if there { ask(object, a, (0, null()), v) } else { None }
}
/// With a question that needs more than an address: its size, and where it is.
fn ask<T: Copy>(object: u32, a: &Address, q: (u32, *const c_void), mut v: T) -> Option<T> {
    let mut size = size_of::<T>() as u32;
    (unsafe { AudioObjectGetPropertyData(object, a, q.0, q.1, &mut size, (&raw mut v).cast()) } == 0).then_some(v)
}
pub fn set<T: Copy>(object: u32, a: &Address, v: T) -> bool {
    unsafe { AudioObjectSetPropertyData(object, a, 0, null(), size_of::<T>() as u32, (&raw const v).cast()) == 0 }
}
pub fn settable(object: u32, a: &Address) -> bool {
    let mut yes = 0;
    unsafe { AudioObjectHasProperty(object, a) != 0 && AudioObjectIsPropertySettable(object, a, &mut yes) == 0 && yes != 0 }
}
fn list(object: u32, a: &Address) -> Vec<u32> {
    let mut size = 0;
    if unsafe { AudioObjectGetPropertyDataSize(object, a, 0, null(), &mut size) } != 0 {
        return vec![];
    }
    let mut v = vec![0u32; size as usize / 4];
    let done = unsafe { AudioObjectGetPropertyData(object, a, 0, null(), &mut size, v.as_mut_ptr().cast()) } == 0;
    v.truncate(if done { size as usize / 4 } else { 0 });
    v
}
pub fn with_uid(uid: &str) -> Option<u32> {
    let (uid, v) = (cfstr(uid), 0u32);
    let id = uid.id();
    ask(SYSTEM, &of(b"uidd"), (size_of::<Id>() as u32, (&raw const id).cast()), v).filter(|d| *d != 0)
}
/// This process, as CoreAudio has it.
fn myself() -> Option<u32> {
    let pid = std::process::id();
    ask(SYSTEM, &of(b"id2p"), (4, (&raw const pid).cast()), 0u32).filter(|p| *p != 0)
}
/// Whether another process plays something there, if only silence.
fn others_play(device: u32, me: u32) -> bool {
    let plays = |p: &u32| *p != me && get(*p, &of(b"piro"), 0u32) == Some(1) && list(*p, &[code(b"pdv#"), OUTPUT, 0]).contains(&device);
    list(SYSTEM, &of(b"prs#")).iter().any(plays)
}

// --- The permission -------------------------------------------------------------------------

const TCC: &CStr = c"/System/Library/PrivateFrameworks/TCC.framework/TCC";

/// Without the permission, macOS hands over silence and says that all is well. So somebody would hear nothing at all. There is
/// no public way to ask for it beforehand.
fn permission() -> Result<(), Loud> {
    let service = cfstr("kTCCServiceAudioCapture");
    let state = find!(TCC, c"TCCAccessPreflight", unsafe extern "C" fn(Id, Id) -> i32).ok_or(Loud::Failed)?;
    match unsafe { state(service.id(), NIL) } {
        0 => Ok(()),
        1 => Err(Loud::Forbidden),
        _ => {
            extern "C" fn answered(_: Id, _: bool) {}
            static ASKED: OnceLock<()> = OnceLock::new();
            if let Some(request) = find!(TCC, c"TCCAccessRequest", unsafe extern "C" fn(Id, Id, Id)) {
                // One question on the screen is enough.
                ASKED.get_or_init(|| unsafe { request(service.id(), NIL, ffi::block(answered as *const c_void)) });
            }
            Err(Loud::Asking)
        }
    }
}

// --- What runs for every piece of sound -----------------------------------------------------

#[repr(C)]
struct Buffer {
    channels: u32,
    bytes: u32,
    data: *mut f32,
}
#[repr(C)]
struct Buffers {
    n: u32,
    first: Buffer,
}
unsafe fn all<'a>(b: *const Buffers) -> &'a [Buffer] {
    if b.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(&raw const (*b).first, (*b).n as usize) } }
}

/// What both threads know. Numbers with a point are stored as their bits.
struct Flow {
    target: AtomicU32,
    now: AtomicU32,
    /// How far the volume may move with each sample, or it would click.
    step: f32,
    /// Counts up while it runs.
    turns: AtomicU32,
    /// Something other than silence has come.
    heard: AtomicBool,
}
/// From one volume to the other end of the scale, in seconds.
const GLIDE: f32 = 0.03;

/// How loud a volume is. To the ear, equal steps of this are about equally far apart, those of the plain number are not.
fn loudness(v: f64) -> f32 {
    v.clamp(0.0, 1.0).powi(3) as f32
}

/// Play `from` on `to`, both with their numbers of channels, gliding from volume `now` to `target`. Where it ended.
fn quieter(from: (&[f32], usize), to: (&mut [f32], usize), mut now: f32, target: f32, step: f32) -> f32 {
    let mut pieces = from.0.chunks_exact(from.1.max(1));
    for out in to.0.chunks_mut(to.1.max(1)) {
        now = if now < target { (now + step).min(target) } else { (now - step).max(target) };
        let piece = pieces.next().unwrap_or(&[]);
        for (c, o) in out.iter_mut().enumerate() {
            // One channel is played on all.
            *o = piece.get(if from.1 == 1 { 0 } else { c }).map_or(0.0, |s| s * now);
        }
    }
    now
}

/// Called about a hundred times a second, on a thread that must never wait.
extern "C" fn play(_: u32, _: Id, heard: *const Buffers, _: Id, out: *mut Buffers, _: Id, flow: Id) -> i32 {
    let flow = unsafe { &*flow.cast::<Flow>() };
    flow.turns.fetch_add(1, Relaxed);
    let value = |b: &AtomicU32| f32::from_bits(b.load(Relaxed));
    // An output with a microphone has that first. What the apps play comes last.
    let from = unsafe { all(heard) }.last().filter(|b| !b.data.is_null());
    let from = from.map_or((&[][..], 1), |b| (unsafe { std::slice::from_raw_parts(b.data, b.bytes as usize / 4) }, b.channels as usize));
    if !flow.heard.load(Relaxed) && from.0.iter().any(|s| *s != 0.0) {
        flow.heard.store(true, Relaxed);
    }
    for (i, b) in unsafe { all(out) }.iter().enumerate().filter(|b| !b.1.data.is_null()) {
        let to = unsafe { std::slice::from_raw_parts_mut(b.data, b.bytes as usize / 4) };
        if i == 0 {
            let now = quieter(from, (to, b.channels as usize), value(&flow.now), value(&flow.target), flow.step);
            flow.now.store(now.to_bits(), Relaxed);
        } else {
            to.fill(0.0);
        }
    }
    0
}

// --- Setting it up --------------------------------------------------------------------------

/// Called when something about an output changes: it is gone or back, or somebody begins to play.
static CHANGED: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
extern "C" fn changed(_: u32, _: u32, _: *const Address, _: Id) -> i32 {
    if let Some(f) = CHANGED.get() {
        f();
    }
    0
}
/// Say what to call then. It must not wait.
pub fn on_change(f: impl Fn() + Send + Sync + 'static) {
    let _ = CHANGED.set(Box::new(f));
}
/// Hear of outputs that come and go, and of CoreAudio itself starting anew. Before looking for an output: it may come later.
pub fn listen() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        for what in [b"dev#", b"srst"] {
            unsafe { AudioObjectAddPropertyListener(SYSTEM, &of(what), changed, NIL) };
        }
    });
}
/// Somebody starts or stops to play there, its speed changes, or it goes away.
const WATCHED: [Address; 3] = [of(b"gone"), of(b"nsrt"), of(b"livn")];

/// An output whose sound is being made quieter.
pub struct Quiet {
    uid: String,
    device: u32,
    me: u32,
    rate: f64,
    tap: u32,
    /// The output and the tap as one device, so that both keep the same time.
    pair: u32,
    run: Id,
    flow: Box<Flow>,
    volume: f64,
    /// Since when nobody plays, since when it does not run although somebody plays, and since when only silence came.
    idle: Option<f64>,
    stuck: Option<f64>,
    silent: Option<f64>,
    /// Silence is no reason to make it anew. It was just done.
    trusted: bool,
    turns: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Nobody plays. macOS wakes it up when somebody does.
    Waiting,
    Playing,
    /// It has to be made anew.
    Broken,
}

/// In seconds. A pause between two songs is not the end of the music.
const IDLE: f64 = 5.0;
const STUCK: f64 = 2.5;
const SILENT: f64 = 2.5;

/// How long something has been so.
fn lasts(since: &mut Option<f64>, so: bool, now: f64) -> f64 {
    *since = if so { since.or(Some(now)) } else { None };
    since.map_or(0.0, |t| now - t)
}

impl Quiet {
    pub fn new(uid: &str, v: f64) -> Result<Quiet, Loud> {
        permission()?;
        // Or Keyhop would keep the Mac awake for as long as this runs.
        set(SYSTEM, &of(b"slep"), 1u32);
        Quiet::make(uid, v).ok_or(Loud::Failed)
    }

    fn make(uid: &str, v: f64) -> Option<Quiet> {
        let device = with_uid(uid)?;
        // Several outputs that somebody made into one cannot be part of another. macOS does not say so, and there would be silence.
        if [Some(code(b"grup")), Some(code(b"fgrp"))].contains(&get(device, &of(b"tran"), 0u32)) {
            return None;
        }
        // Without knowing itself, it would hear and repeat itself forever.
        let me = myself()?;
        let rate = get(device, &of(b"nsrt"), 0f64).filter(|r| *r > 0.0)?;
        let bits = loudness(v).to_bits();
        let flow = Flow { target: bits.into(), now: bits.into(), step: 1.0 / (GLIDE * rate as f32), turns: 0.into(), heard: false.into() };
        let zero = Quiet { uid: uid.into(), device, me, rate, tap: 0, pair: 0, run: NIL, flow: Box::new(flow), volume: v, idle: None, stuck: None, silent: None, trusted: false, turns: 0 };
        // Whatever fails from here on, dropping it cleans up.
        let mut q = zero;
        let (name, output) = (cfstr("Keyhop"), cfstr(uid));

        let except = whole(me.into());
        let except = array(&[except.id()]);
        let what = msg!(Id; class(c"CATapDescription"), c"alloc");
        let what = msg!(Id; what, c"initExcludingProcesses:andDeviceUID:withStream:", Id = except.id(), Id = output.id(), isize = 0);
        let what = ffi::Cf::own(what)?;
        msg!((); what.id(), c"setName:", Id = name.id());
        msg!((); what.id(), c"setPrivate:", bool = true);
        // Always, not only while Keyhop reads: each time somebody begins to play, the first moment would be at full volume.
        const MUTED: isize = 1;
        msg!((); what.id(), c"setMuteBehavior:", isize = MUTED);
        let ok = unsafe { AudioHardwareCreateProcessTap(what.id(), &mut q.tap) } == 0;
        let tap = ffi::text(msg!(Id; msg!(Id; what.id(), c"UUID"), c"UUIDString")).filter(|_| ok && q.tap != 0)?;

        let part = |uid: &str, drift: i64| {
            let (k, uid, k2, drift) = (cfstr("uid"), cfstr(uid), cfstr("drift"), whole(drift));
            dictionary(&[(k.id(), uid.id()), (k2.id(), drift.id())])
        };
        // The tap has a clock of its own.
        let (outputs, taps) = (part(uid, 0), part(&tap, 1));
        let (outputs, taps) = (array(&[outputs.id()]), array(&[taps.id()]));
        let own = cfstr(&format!("app.keyhop.Keyhop.{}.{tap}", std::process::id()));
        let (yes, no) = (whole(1), whole(0));
        let says = [
            ("uid", &own),
            ("name", &name),
            ("master", &output),
            ("clock", &output),
            // Nobody else sees it.
            ("private", &yes),
            ("stacked", &no),
            // Nothing runs until somebody plays.
            ("tapautostart", &yes),
            ("subdevices", &outputs),
            ("taps", &taps),
        ];
        let keys = says.map(|s| cfstr(s.0));
        let pairs: Vec<_> = keys.iter().zip(says).map(|(k, s)| (k.id(), s.1.id())).collect();
        if unsafe { AudioHardwareCreateAggregateDevice(dictionary(&pairs).id(), &mut q.pair) } != 0 || q.pair == 0 {
            return None;
        }
        // The sound comes from somewhere and has somewhere to go.
        if [INPUT, OUTPUT].iter().any(|way| list(q.pair, &[code(b"stm#"), *way, 0]).is_empty()) {
            return None;
        }
        let flow = (&raw const *q.flow).cast_mut().cast();
        if unsafe { AudioDeviceCreateIOProcID(q.pair, play, flow, &mut q.run) } != 0 || q.run.is_null() {
            return None;
        }
        q.without_microphone();
        for a in &WATCHED {
            unsafe { AudioObjectAddPropertyListener(q.device, a, changed, NIL) };
        }
        (unsafe { AudioDeviceStart(q.pair, q.run) } == 0).then_some(q)
    }

    /// If the output has inputs too, leave them off.
    fn without_microphone(&self) {
        let n = list(self.pair, &[code(b"stm#"), INPUT, 0]).len();
        if n > 1 {
            // The function, how many streams, and for each whether it is needed.
            let mut b = vec![0u32; 3 + n];
            b[..2].copy_from_slice(&[self.run as usize as u32, (self.run as usize >> 32) as u32]);
            b[2] = n as u32;
            b[2 + n] = 1;
            unsafe { AudioObjectSetPropertyData(self.pair, &[code(b"suse"), INPUT, 0], 0, null(), b.len() as u32 * 4, b.as_ptr().cast()) };
        }
    }

    pub fn set(&mut self, v: f64) {
        self.volume = v;
        self.flow.target.store(loudness(v).to_bits(), Relaxed);
    }

    /// It is still what it was made for.
    pub fn fits(&self) -> bool {
        let alive = get(self.pair, &of(b"livn"), 0u32) == Some(1);
        alive && myself() == Some(self.me) && with_uid(&self.uid) == Some(self.device) && get(self.device, &of(b"nsrt"), 0f64) == Some(self.rate)
    }

    /// How it is doing. To be called about once a second while it plays.
    pub fn check(&mut self, now: f64) -> State {
        let runs = get(self.pair, &of(b"goin"), 0u32) == Some(1);
        let wanted = others_play(self.device, self.me);
        let turns = self.flow.turns.load(Relaxed);
        let moves = turns != std::mem::replace(&mut self.turns, turns);
        let silent = wanted && !self.trusted && !self.flow.heard.load(Relaxed);
        if lasts(&mut self.stuck, wanted && !(runs && moves), now) > STUCK || lasts(&mut self.silent, silent, now) > SILENT {
            return State::Broken;
        }
        if lasts(&mut self.idle, runs && !wanted, now) > IDLE {
            self.idle = None;
            unsafe { AudioDeviceStop(self.pair, self.run) };
            return if unsafe { AudioDeviceStart(self.pair, self.run) } == 0 { State::Waiting } else { State::Broken };
        }
        if runs || wanted { State::Playing } else { State::Waiting }
    }
    /// After sleep, a tap may hand over nothing but silence from then on. So watch what comes.
    pub fn doubt(&mut self) {
        self.trusted = false;
        self.flow.heard.store(false, Relaxed);
    }
    /// The same once more. If it was silent, that may just be what is played, and is no reason to do this again.
    pub fn anew(&self) -> Result<Quiet, Loud> {
        let mut q = Quiet::new(&self.uid, self.volume)?;
        q.trusted = self.silent.is_some();
        Ok(q)
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        unsafe {
            for a in &WATCHED {
                AudioObjectRemovePropertyListener(self.device, a, changed, NIL);
            }
            if !self.run.is_null() {
                AudioDeviceStop(self.pair, self.run);
                AudioDeviceDestroyIOProcID(self.pair, self.run);
            }
            if self.pair != 0 {
                AudioHardwareDestroyAggregateDevice(self.pair);
            }
            if self.tap != 0 {
                AudioHardwareDestroyProcessTap(self.tap);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_every_sample_quieter() {
        let from = [1.0, -1.0, 0.5, 0.25];
        let mut to = [9.0; 4];
        assert_eq!((quieter((&from, 2), (&mut to, 2), 0.5, 0.5, 0.1), to), (0.5, [0.5, -0.5, 0.25, 0.125]));
        // Fewer channels, more channels, and too little of it: never what was there before.
        let mut to = [9.0; 6];
        quieter((&from, 1), (&mut to, 2), 1.0, 1.0, 0.1);
        assert_eq!(to, [1.0, 1.0, -1.0, -1.0, 0.5, 0.5]);
        quieter((&from, 2), (&mut to, 3), 1.0, 1.0, 0.1);
        assert_eq!(to, [1.0, -1.0, 0.0, 0.5, 0.25, 0.0]);
        quieter((&[], 1), (&mut to, 2), 1.0, 1.0, 0.1);
        assert_eq!(to, [0.0; 6]);
        assert_eq!(quieter((&[], 0), (&mut [], 0), 0.2, 1.0, 0.1), 0.2);
    }

    #[test]
    fn glides_to_the_new_volume() {
        let (mut to, step) = ([0.0; 100], 0.02);
        let now = quieter((&[1.0; 100], 1), (&mut to, 1), 1.0, 0.0, step);
        assert!(now == 0.0 && to.windows(2).all(|w| (0.0..=step + 1e-6).contains(&(w[0] - w[1]))) && to[99] == 0.0);
        let now = quieter((&[1.0; 10], 1), (&mut to[..10], 1), now, 0.3, step);
        assert!((now - 0.2).abs() < 1e-6 && to[0] > 0.0);
        assert!((quieter((&[1.0; 10], 1), (&mut to[..10], 1), now, 0.3, step) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn a_volume_is_as_loud_as_it_sounds() {
        assert_eq!((loudness(0.0), loudness(0.5), loudness(1.0), loudness(7.0), loudness(-1.0)), (0.0, 0.125, 1.0, 1.0, 0.0));
        assert!((1..=100).all(|i| loudness(f64::from(i) / 100.0) > loudness(f64::from(i - 1) / 100.0)));
    }

    /// Only reads. Safe on anybody's Mac.
    #[test]
    fn finds_outputs_by_their_name() {
        assert_eq!((with_uid("nothing has this name"), list(SYSTEM, &of(b"none")).len()), (None, 0));
        for d in list(SYSTEM, &of(b"dev#")) {
            let uid = get(d, &of(b"uid "), NIL).and_then(ffi::Cf::own).and_then(|s| ffi::string(s.id())).unwrap();
            assert_eq!(with_uid(&uid), Some(d), "{uid}");
        }
        // Not allowed to a test, so nothing may be muted.
        assert!(others_play(u32::MAX, 0) || Quiet::make("nothing has this name", 0.5).is_none());
    }
}
