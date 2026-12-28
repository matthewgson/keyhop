//! `hush soften|play|hear DEVICE SECONDS ...`: measure what `src/sound.rs` makes of the sound. `scripts/sound.sh` runs all three
//! on an output that is its own input, so that nobody hears anything.
//!
//! - `soften DEVICE SECONDS V...`: make it quieter, with each of the volumes for an equal time (`-` is: leave it alone). It
//!   needs the permission, and so has to run as Keyhop.
//! - `follow UID SECONDS V`: as Keyhop does it with a volume from before, also if the output comes later, or comes back.
//! - `flaky DEVICE SECONDS`: another output in front of that one, named and with the UID "keyhop-flaky", that is gone in the middle third.
//! - `play DEVICE SECONDS LOUDNESS [beeps]`: a tone, that loud on every channel.
//! - `hear DEVICE SECONDS`: what arrives, and for how long.
#![allow(dead_code, unused_imports, unused_macros, clashing_extern_declarations)]

#[path = "../src/ddc.rs"]
mod ddc;
#[path = "../src/dials.rs"]
mod dials;
#[path = "../src/ffi.rs"]
mod ffi;
#[path = "../src/geom.rs"]
mod geom;
#[path = "../src/mac.rs"]
mod mac;
#[path = "../src/sound.rs"]
mod sound;

use dials::World;
use ffi::{Cf, Id, NIL};
use sound::{EVERYWHERE, SYSTEM, code, get};
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};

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
type Run = extern "C" fn(u32, Id, *const Buffers, Id, *mut Buffers, Id, Id) -> i32;
#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioDeviceCreateIOProcID(device: u32, f: Run, with: Id, run: *mut Id) -> i32;
    fn AudioDeviceStart(device: u32, run: Id) -> i32;
    fn AudioDeviceStop(device: u32, run: Id) -> i32;
    fn AudioHardwareCreateAggregateDevice(what: Id, device: *mut u32) -> i32;
    fn AudioHardwareDestroyAggregateDevice(device: u32) -> i32;
}

fn pieces<'a>(b: *const Buffers) -> &'a [Buffer] {
    if b.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(&raw const (*b).first, (*b).n as usize) } }
}
fn samples<'a>(b: &Buffer) -> &'a mut [f32] {
    if b.data.is_null() { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(b.data, b.bytes as usize / 4) } }
}
/// In milliseconds of the day's clock, so that several processes can be compared.
fn clock() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64 % 1_000_000
}

static BEEPS: AtomicU32 = AtomicU32::new(0);
static LOUD: AtomicU32 = AtomicU32::new(0);
static RATE: AtomicU32 = AtomicU32::new(48000);
static AT: AtomicU64 = AtomicU64::new(0);
extern "C" fn tone(_: u32, _: Id, _: *const Buffers, _: Id, out: *mut Buffers, _: Id, _: Id) -> i32 {
    let (loud, rate, at) = (f32::from_bits(LOUD.load(Relaxed)), f64::from(RATE.load(Relaxed)), AT.load(Relaxed));
    // Beeps begin at every half second of the clock, so that it can be seen how late they arrive.
    let loud = if BEEPS.load(Relaxed) == 1 && clock() % 500 >= 100 { 0.0 } else { loud };
    let mut n = 0;
    for b in pieces(out) {
        let channels = b.channels as usize;
        for (i, frame) in samples(b).chunks_mut(channels).enumerate() {
            frame.fill((((at + i as u64) as f64 * 1000.0 / rate).fract() * std::f64::consts::TAU).sin() as f32 * loud);
        }
        n = samples(b).len() / channels;
    }
    AT.fetch_add(n as u64, Relaxed);
    0
}
static WAS: Mutex<(f64, f64)> = Mutex::new((0.0, 0.0));
static CLICKS: AtomicU32 = AtomicU32::new(0);
/// How far a sample was from where it should be, in millionths of the loudness.
static WORST: AtomicU32 = AtomicU32::new(0);
static HEARD: Mutex<Vec<(u64, f32)>> = Mutex::new(vec![]);
extern "C" fn listen(_: u32, _: Id, input: *const Buffers, _: Id, out: *mut Buffers, _: Id, _: Id) -> i32 {
    pieces(out).iter().for_each(|b| samples(b).fill(0.0));
    let top = pieces(input).iter().flat_map(|b| samples(b).iter()).fold(0f32, |m, s| m.max(s.abs()));
    // In a pure tone, each sample follows from the two before. Where it does not, there is a click.
    if let (Some(b), Ok(mut w)) = (pieces(input).first(), WAS.try_lock()) {
        let turn = 2.0 * (std::f64::consts::TAU * 1000.0 / f64::from(RATE.load(Relaxed))).cos();
        for s in samples(b).iter().step_by(b.channels as usize) {
            let s = f64::from(*s);
            let off = (s - turn * w.1 + w.0).abs() as f32 / top.max(1e-3);
            WORST.fetch_max((off * 1e6) as u32, Relaxed);
            if off > 0.02 {
                CLICKS.fetch_add(1, Relaxed);
            }
            *w = (w.1, s);
        }
    }
    if let Ok(mut h) = HEARD.try_lock() {
        h.push((clock(), top));
    }
    0
}
fn run(device: u32, f: Run, secs: f64) {
    let mut id = NIL;
    assert_eq!(unsafe { AudioDeviceCreateIOProcID(device, f, NIL, &mut id) }, 0);
    assert_eq!(unsafe { AudioDeviceStart(device, id) }, 0);
    std::thread::sleep(Duration::from_secs_f64(secs));
    unsafe { AudioDeviceStop(device, id) };
}

/// An output that passes on to another, visible to all apps.
fn output_before(uid: &str) -> u32 {
    use ffi::{array, cfstr, dictionary, whole};
    let (k, u, name) = (["uid", "name", "master", "subdevices"].map(cfstr), cfstr(uid), cfstr("keyhop-flaky"));
    let part = dictionary(&[(k[0].id(), u.id())]);
    let parts = array(&[part.id()]);
    let mut d = 0;
    let what = dictionary(&[(k[0].id(), name.id()), (k[1].id(), name.id()), (k[2].id(), u.id()), (k[3].id(), parts.id())]);
    assert_eq!(unsafe { AudioHardwareCreateAggregateDevice(what.id(), &mut d) }, 0);
    d
}

/// The part of `levels.rs` that waits, without the keys.
fn follow(uid: &str, secs: f64, v: &str) {
    let file = std::env::temp_dir().join(format!("keyhop-hush-{}", std::process::id()));
    std::fs::write(&file, format!("sound\t{v}\ton\t{uid}\n")).unwrap();
    let mut d = dials::Dials::new(mac::Mac::new(file.clone(), false));
    let (tx, rx) = std::sync::mpsc::channel();
    sound::on_change(move || _ = tx.send(()));
    d.changed();
    let (start, mut was, mut events) = (Instant::now(), None, 0);
    while start.elapsed().as_secs_f64() < secs {
        // It must sleep without end while nobody plays, but this has to end some time.
        let wait = Duration::from_secs_f64(if d.waiting() { 1.0 } else { secs - start.elapsed().as_secs_f64() }.max(0.0));
        match rx.recv_timeout(wait) {
            Ok(()) => {
                events += 1 + rx.try_iter().count();
                d.resound();
            }
            Err(_) => d.idle(),
        }
        if was.replace(d.waiting()) != Some(d.waiting()) {
            println!("{} busy: {}, after {events} changes", clock(), d.waiting());
        }
    }
    println!("{} done after {events} changes", clock());
    let _ = std::fs::remove_file(file);
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [what, name, secs, rest @ ..] = &a[..] else { return eprintln!("hush soften|play|hear DEVICE SECONDS ...") };
    if what == "follow" {
        return follow(name, secs.parse().unwrap(), &rest[0]);
    }
    let all = get(SYSTEM, &[code(b"dev#"), EVERYWHERE, 0], [0u32; 64]).unwrap();
    let says = |d: u32, w| get(d, &[code(w), EVERYWHERE, 0], NIL).and_then(Cf::own).and_then(|s| ffi::string(s.id())).unwrap_or_default();
    let device = all.into_iter().find(|d| *d != 0 && says(*d, b"lnam") == *name).expect("no such device");
    let (uid, secs) = (says(device, b"uid "), secs.parse::<f64>().unwrap());
    RATE.store(get(device, &[code(b"nsrt"), EVERYWHERE, 0], 0f64).unwrap() as u32, Relaxed);
    match what.as_str() {
        "play" => {
            LOUD.store(rest[0].parse::<f32>().unwrap().to_bits(), Relaxed);
            BEEPS.store(u32::from(rest.len() > 1), Relaxed);
            // Apps hand over their sound in pieces of very different sizes.
            if let Some(n) = std::env::var("PIECE").ok().and_then(|n| n.parse::<u32>().ok()) {
                assert!(sound::set(device, &[code(b"fsiz"), EVERYWHERE, 0], n));
            }
            println!("{} plays", clock());
            run(device, tone, secs);
            println!("{} ends", clock());
        }
        "flaky" => {
            for there in [true, false, true] {
                println!("{} there: {there}", clock());
                let d = if there { output_before(&uid) } else { 0 };
                std::thread::sleep(Duration::from_secs_f64(secs / 3.0));
                if there {
                    unsafe { AudioHardwareDestroyAggregateDevice(d) };
                }
            }
            println!("{} gone", clock());
        }
        "hear" => {
            HEARD.lock().unwrap().reserve(100_000);
            run(device, listen, secs);
            let heard = HEARD.lock().unwrap();
            // Pieces that are about as loud as the one before belong together.
            let mut parts: Vec<(u64, u64, f32)> = vec![];
            for (t, v) in heard.iter() {
                match parts.last_mut() {
                    Some(p) if (p.2 - v).abs() <= p.2.max(*v) * 0.02 => p.1 = *t,
                    _ => parts.push((*t, *t, *v)),
                }
            }
            parts.iter().for_each(|p| println!("{} {:.4} for {} ms", p.0, p.2, p.1 - p.0 + 10));
            println!("clicks: {}, the worst {:.2}% of the loudness", CLICKS.load(Relaxed), f64::from(WORST.load(Relaxed)) / 1e4);
        }
        _ => {
            let mut m = mac::Mac::new("/nonexistent".into(), false);
            sound::on_change(|| ());
            let start = Instant::now();
            let mut was = None;
            for v in rest {
                let v = v.parse::<f64>().ok();
                let t = Instant::now();
                let r = m.soften(&uid, v);
                println!("{} volume {v:?}: {r:?} after {:.1} ms", clock(), t.elapsed().as_secs_f64() * 1e3);
                let until = Instant::now() + Duration::from_secs_f64(secs / rest.len() as f64);
                while Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(250));
                    let t = Instant::now();
                    let busy = m.rest();
                    if was.replace(busy) != Some(busy) {
                        println!("{} busy: {busy} (found out in {:.1} ms)", clock(), t.elapsed().as_secs_f64() * 1e3);
                    }
                }
            }
            println!("{} done after {:.1} s", clock(), start.elapsed().as_secs_f64());
        }
    }
}
