//! Volume and brightness, for whatever is there: brightness of the display with the window in front, volume of
//! whatever plays the sound. What each of them can do differs, and this decides which way to go:
//!
//! - The Mac's own display, and Apple's: macOS sets the backlight.
//! - Other monitors: a command over the cable, as if somebody had used the monitor's buttons.
//! - Monitors that do not take commands: the picture gets darker instead, and the sound quieter before it gets there.
//!   That works everywhere.
//!
//! A command can make a monitor go black that was not made for it. So before the very first one, Keyhop
//! writes down that this monitor refuses, and takes it back only after all went well for a while. Whatever happens, even if
//! the Mac has to be turned off, a monitor is never asked twice.
//!
//! All of this is pure, and `World` is the hardware. It runs on a thread of its own: a monitor takes up to a tenth of a second.

use crate::ddc::{self, No, Wire};
use crate::geom::{Point, Rect};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dial {
    Brightness,
    Volume,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    /// Up, or down if negative. `fine` steps are a quarter as long.
    Steps { n: i32, fine: bool },
    To(f64),
    Mute,
    /// Leave it as it is, and say how it is.
    Ask,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Display {
    pub id: u32,
    pub name: String,
    /// The same whenever this monitor is connected: maker, model and serial number.
    pub key: String,
    pub frame: Rect,
    /// macOS can set its backlight.
    pub own: bool,
    /// How the names of its sound output begin.
    pub sound: String,
    /// Another number every time that it is connected.
    pub link: u64,
    /// Where it is in the Mac's list of devices.
    pub path: String,
}

/// What plays the sound.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub id: u32,
    pub name: String,
    pub uid: String,
}

/// Why the sound cannot be made quieter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loud {
    /// macOS is asking the user whether that is all right.
    Asking,
    Forbidden,
    /// macOS does not want to.
    Failed,
}

/// What a display makes of each color:
pub type Table = Vec<f32>;

/// The hardware.
pub trait World {
    fn now(&self) -> f64;
    fn displays(&mut self) -> Vec<Display>;
    /// The place in that list of the display that the user is working on.
    fn focused(&mut self, all: &[Display], front: i32, pointer: Point) -> usize;
    fn backlight(&mut self, display: u32) -> Option<f64>;
    fn set_backlight(&mut self, display: u32, v: f64) -> bool;
    /// The way to a monitor, if there is one. Opened when first asked for.
    fn wire(&mut self, d: &Display) -> Option<&mut dyn Wire>;
    fn close_wires(&mut self);
    fn table(&mut self, display: u32) -> Option<Table>;
    fn set_table(&mut self, display: u32, t: &Table) -> bool;
    fn output(&mut self) -> Option<Output>;
    /// Nothing if macOS cannot change it, as with most monitors.
    fn volume(&mut self, output: u32) -> Option<f64>;
    fn set_volume(&mut self, output: u32, v: f64) -> bool;
    fn muted(&mut self, output: u32) -> bool;
    fn set_muted(&mut self, output: u32, on: bool) -> bool;
    /// Make what all apps play there quieter, from 0 to 1, or leave it alone. If it is not there, that is fine, too.
    fn soften(&mut self, uid: &str, v: Option<f64>) -> Result<(), Loud>;
    /// See whether that can pause. True if it has to be asked again soon.
    fn rest(&mut self) -> bool;
    fn remembered(&mut self) -> String;
    fn remember(&mut self, text: &str);
}

/// What came of it, for the sign on the screen and for the command line.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub dial: Dial,
    /// The display to show it on.
    pub display: u32,
    pub level: Result<f64, String>,
    pub muted: bool,
}

/// How a monitor takes commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Manner {
    New,
    Obeys,
    Refuses,
}
const MANNERS: [(&str, Manner); 3] = [("new", Manner::New), ("obeys", Manner::Obeys), ("refuses", Manner::Refuses)];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Known {
    manner: Manner,
    /// How bright its picture is, where that takes the place of the backlight.
    picture: f64,
}

/// The volume of an output that has none itself.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Soft {
    volume: f64,
    muted: bool,
}
const FULL: Soft = Soft { volume: 1.0, muted: false };
impl Soft {
    /// What is left of the sound. At full volume, nothing is done to it.
    fn share(self) -> Option<f64> {
        if self.muted { Some(0.0) } else { Some(self.volume).filter(|v| *v < 1.0) }
    }
}

/// A number of a monitor and the highest that it can be.
type Said = Result<(u16, u16), No>;

/// Since the monitor was connected.
#[derive(Default)]
struct Link {
    /// It does not answer, so leave it alone.
    silent: bool,
    /// What it said about a number, and when that was last of use.
    values: HashMap<u8, (Said, f64)>,
}

/// The monitor that got its first command.
#[derive(Clone)]
struct Trial {
    key: String,
    /// It must still be this connection in the end.
    link: u64,
    until: f64,
    /// What is known about it if all goes well.
    then: Manner,
}
impl Trial {
    fn of(d: &Display, now: f64, then: Manner) -> Option<Trial> {
        Some(Trial { key: d.key.clone(), link: d.link, until: now + TRIAL, then })
    }
    fn holds(&self, all: &[Display]) -> bool {
        all.iter().any(|d| d.key == self.key && d.link == self.link)
    }
}

/// The darkest that a picture gets. Somebody has to find the way back.
const DARKEST: f64 = 0.15;
/// A monitor must have survived its first command for this long.
const TRIAL: f64 = 10.0;
/// After this long, somebody may have used the monitor's own buttons.
const FRESH: f64 = 5.0;

/// The next step from `v`, up or down. Steps are always at the same places.
fn next(v: f64, step: f64, up: bool) -> f64 {
    let k = v / step;
    let k = if up { (k + 0.01).floor() + 1.0 } else { (k - 0.01).ceil() - 1.0 };
    (k * step).clamp(0.0, 1.0)
}

/// Turn what is at `read` now. `set` says what became of it: hardware rounds. So `memo` keeps what was meant, and what
/// it was made into. Without that, a small step might always be rounded back, and the key would do nothing.
pub fn turned(read: f64, memo: &mut Option<(f64, f64)>, turn: Turn, step: f64, mut set: impl FnMut(f64) -> Option<f64>) -> Option<f64> {
    let same = |a: f64, b: f64| (a - b).abs() < 1e-4;
    let from = memo.filter(|m| same(m.1, read)).map_or(read, |m| m.0);
    let (up, step) = match turn {
        Turn::Steps { n, fine } => (n > 0, if fine { step / 4.0 } else { step }),
        _ => (true, step),
    };
    let mut to = match turn {
        Turn::Steps { n, .. } => (0..n.unsigned_abs().min(400)).fold(from, |v, _| next(v, step, up)),
        Turn::To(v) => v.clamp(0.0, 1.0),
        Turn::Mute | Turn::Ask => return Some(from),
    };
    let mut got = set(to)?;
    while matches!(turn, Turn::Steps { n, .. } if n != 0) && same(got, read) && !same(to, if up { 1.0 } else { 0.0 }) {
        to = next(to, step, up);
        got = set(to)?;
    }
    *memo = Some((to, got));
    Some(to)
}

fn dimmed(t: &Table, v: f64) -> Table {
    let by = (DARKEST + (1.0 - DARKEST) * v) as f32;
    t.iter().map(|x| x * by).collect()
}
fn alike(a: &Table, b: &Table) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
}

pub struct Dials<W> {
    pub w: W,
    /// In percent, as the settings have it.
    pub step: f64,
    known: Vec<(String, Known)>,
    /// By the output's `uid`. Those at full volume are left out.
    sounds: Vec<(String, Soft)>,
    /// Some output is being made quieter just now.
    playing: bool,
    links: HashMap<String, Link>,
    memo: HashMap<(Dial, String), Option<(f64, f64)>>,
    /// The table of each display that is dimmed: as it was, and as Keyhop made it. Also of one that is gone for now: it
    /// may come back just as dark, and must not get darker still.
    shades: HashMap<String, (Table, Table)>,
    trial: Option<Trial>,
    /// What to go back to after a mute, for monitors that cannot do that themselves.
    before_mute: HashMap<String, u16>,
}

impl<W: World> Dials<W> {
    pub fn new(mut w: W) -> Dials<W> {
        let text = w.remembered();
        let known = text.lines().filter_map(read_line).collect();
        let sounds = text.lines().filter_map(read_sound).collect();
        let (links, memo, shades, before_mute) = Default::default();
        Dials { w, step: 6.25, known, sounds, playing: false, links, memo, shades, trial: None, before_mute }
    }

    /// Whether some picture is dimmed or some sound made quieter, by what was remembered.
    pub fn has_work(remembered: &str) -> bool {
        remembered.lines().any(|l| read_line(l).is_some_and(|k| k.1.picture < 1.0) || read_sound(l).is_some())
    }

    fn known(&self, key: &str) -> Known {
        self.known.iter().find(|k| k.0 == key).map_or(Known { manner: Manner::New, picture: 1.0 }, |k| k.1)
    }
    fn learn(&mut self, key: &str, f: impl FnOnce(&mut Known)) {
        let old = self.known(key);
        let mut k = old;
        f(&mut k);
        if k == old {
            return;
        }
        self.known.retain(|x| x.0 != key);
        self.known.push((key.to_string(), k));
        self.save();
    }
    fn save(&mut self) {
        let line = |(key, k): &(String, Known)| {
            let manner = MANNERS.iter().find(|m| m.1 == k.manner).map_or("new", |m| m.0);
            format!("{key}\t{manner}\t{:.4}\n", k.picture)
        };
        let sound = |(uid, s): &(String, Soft)| format!("sound\t{:.4}\t{}\t{uid}\n", s.volume, if s.muted { "muted" } else { "on" });
        let text = self.known.iter().map(line).chain(self.sounds.iter().map(sound)).collect::<String>();
        self.w.remember(&text);
    }

    /// Whether something will need doing before the next key.
    pub fn waiting(&self) -> bool {
        self.trial.is_some() || self.playing
    }
    /// The monitor that got its first command has had time to complain, and there may be nothing left to play.
    pub fn idle(&mut self) {
        if self.playing {
            self.resound();
        }
        if let Some(t) = self.trial.clone()
            && self.w.now() >= t.until
        {
            self.trial = None;
            if t.holds(&self.w.displays()) {
                self.learn(&t.key, |k| k.manner = t.then);
            }
        }
    }

    /// Displays have come or gone, or the Mac woke up. macOS has made every picture as bright as it can be.
    pub fn changed(&mut self) {
        self.w.close_wires();
        let all = self.w.displays();
        // If a monitor left because of its first command, that was also the last one.
        self.trial = self.trial.take().filter(|t| t.holds(&all));
        self.links.retain(|key, _| self.trial.as_ref().is_some_and(|t| t.key == *key));
        for d in all.iter().filter(|d| !d.own) {
            let v = self.known(&d.key).picture;
            if v < 1.0 {
                self.picture(d, v);
            }
        }
        self.resound();
    }

    /// Outputs have come or gone, or somebody began to play: make quieter again what was so before.
    pub fn resound(&mut self) {
        let mut again = false;
        for (uid, s) in self.sounds.clone() {
            again |= self.w.soften(&uid, s.share()) == Err(Loud::Failed);
        }
        self.playing = !self.sounds.is_empty() && (self.w.rest() || again);
    }

    /// Let every monitor be asked once more: with another cable or adapter it may work.
    pub fn ask_again(&mut self) {
        self.changed();
        for (key, _) in self.known.clone() {
            self.learn(&key, |k| k.manner = Manner::New);
        }
    }

    /// Talk to a monitor, or find out that this is not possible.
    fn talk<T>(&mut self, d: &Display, f: impl FnOnce(&mut dyn Wire) -> Result<T, No>) -> Result<T, No> {
        let new = !self.links.contains_key(&d.key);
        let manner = self.known(&d.key).manner;
        if new && manner == Manner::Refuses {
            return Err(No::Refused);
        }
        if self.links.entry(d.key.clone()).or_default().silent {
            return Err(No::Silent);
        }
        let first = new && manner == Manner::New;
        if self.w.wire(d).is_none() {
            self.links.entry(d.key.clone()).or_default().silent = true;
            return Err(No::Silent);
        }
        if first {
            self.learn(&d.key, |k| k.manner = Manner::Refuses);
        }
        let r = f(self.w.wire(d).ok_or(No::Silent)?);
        match r {
            Ok(_) | Err(No::Unknown) if first => self.trial = Trial::of(d, self.w.now(), Manner::Obeys),
            // Next time it may be more talkative, if it is still there.
            Err(No::Silent) if first => self.trial = Trial::of(d, self.w.now(), Manner::New),
            Err(No::Refused) if self.trial.as_ref().is_some_and(|t| t.key == d.key) => self.trial = None,
            _ => {}
        }
        if let Err(No::Silent | No::Refused) = r {
            self.links.entry(d.key.clone()).or_default().silent = true;
        }
        r
    }

    /// What a monitor has for `code`, and the highest it can be.
    fn read(&mut self, d: &Display, code: u8) -> Said {
        let now = self.w.now();
        if self.links.get(&d.key).is_some_and(|l| l.silent) {
            return Err(No::Silent);
        }
        let last = self.links.get(&d.key).and_then(|l| l.values.get(&code)).copied();
        if let Some((v, at)) = last
            && (now - at < FRESH || v == Err(No::Unknown))
        {
            self.keep(d, code, v);
            return v;
        }
        let v = match (self.talk(d, |w| ddc::get(w, code)), last) {
            // It has answered before, so this answer got lost.
            (Err(No::Silent), Some((v, _))) => {
                self.links.entry(d.key.clone()).or_default().silent = false;
                v
            }
            (v, _) => v,
        };
        self.keep(d, code, v);
        v
    }
    fn write(&mut self, d: &Display, code: u8, v: u16) -> Result<(), No> {
        self.talk(d, |w| ddc::set(w, code, v))?;
        let max = self.links.get(&d.key).and_then(|l| l.values.get(&code)).and_then(|v| v.0.ok()).map_or(v, |v| v.1);
        self.keep(d, code, Ok((v, max)));
        Ok(())
    }
    fn keep(&mut self, d: &Display, code: u8, v: Said) {
        let now = self.w.now();
        if let Ok(_) | Err(No::Unknown) = v {
            self.links.entry(d.key.clone()).or_default().values.insert(code, (v, now));
        }
    }

    /// Turn a number of a monitor.
    fn command(&mut self, dial: Dial, d: &Display, code: u8, turn: Turn) -> Result<f64, No> {
        let (now, max) = self.read(d, code)?;
        let at = |raw: u16| f64::from(raw) / f64::from(max);
        let memo = (dial, d.key.clone());
        let mut m = self.memo.get(&memo).copied().flatten();
        let mut error = None;
        let step = self.step / 100.0;
        let v = turned(at(now), &mut m, turn, step, |v| {
            let raw = (v * f64::from(max)).round() as u16;
            if raw != now {
                error = self.write(d, code, raw).err();
            }
            error.is_none().then_some(at(raw))
        });
        self.memo.insert(memo, m);
        v.ok_or(error.unwrap_or(No::Silent))
    }

    /// Make the picture of a display darker, all colors alike. False if it does not let itself be.
    fn picture(&mut self, d: &Display, v: f64) -> bool {
        let Some(now) = self.w.table(d.id).filter(|t| !t.is_empty()) else { return false };
        // Somebody else may have changed it: macOS, for another color profile.
        let base = match self.shades.get(&d.key) {
            Some((base, made)) if alike(made, &now) => base.clone(),
            _ => now,
        };
        let new = if v < 1.0 { dimmed(&base, v) } else { base.clone() };
        let done = self.w.set_table(d.id, &new) && self.w.table(d.id).is_some_and(|t| alike(&t, &new));
        if done && v < 1.0 {
            self.shades.insert(d.key.clone(), (base, new));
        } else {
            self.shades.remove(&d.key);
        }
        done
    }

    fn brightness(&mut self, d: &Display, turn: Turn) -> Result<f64, String> {
        let step = self.step / 100.0;
        if d.own {
            let memo = (Dial::Brightness, d.key.clone());
            let mut m = self.memo.get(&memo).copied().flatten();
            let now = self.w.backlight(d.id).unwrap_or(1.0);
            let v = turned(now, &mut m, turn, step, |v| if self.w.set_backlight(d.id, v) { self.w.backlight(d.id) } else { None });
            self.memo.insert(memo, m);
            return v.ok_or(format!("macOS does not change the brightness of {}.", d.name));
        }
        if let Ok(v) = self.command(Dial::Brightness, d, ddc::BRIGHTNESS, turn) {
            // From a time when it did not listen.
            if self.known(&d.key).picture < 1.0 && turn != Turn::Ask {
                self.picture(d, 1.0);
                self.learn(&d.key, |k| k.picture = 1.0);
            }
            return Ok(v);
        }
        let v = turned(self.known(&d.key).picture, &mut None, turn, step, |v| self.picture(d, v).then_some(v));
        let v = v.ok_or(format!("The brightness of {} cannot be changed from here.", d.name))?;
        if turn != Turn::Ask {
            self.learn(&d.key, |k| k.picture = v);
        }
        Ok(v)
    }

    fn volume(&mut self, all: &[Display], here: usize, turn: Turn) -> (Result<f64, String>, bool) {
        let Some(o) = self.w.output() else { return (Err("There is nothing to play sound.".into()), false) };
        let step = self.step / 100.0;
        if let Some(read) = self.w.volume(o.id) {
            let mut muted = self.w.muted(o.id);
            let memo = (Dial::Volume, o.uid.clone());
            let mut m = self.memo.get(&memo).copied().flatten();
            if turn == Turn::Mute || muted && turn != Turn::Ask {
                self.w.set_muted(o.id, !muted);
                muted = self.w.muted(o.id);
            }
            let v = turned(read, &mut m, turn, step, |v| if self.w.set_volume(o.id, v) { self.w.volume(o.id) } else { None });
            self.memo.insert(memo, m);
            return (v.ok_or(format!("macOS does not change the volume of {}.", o.name)), muted);
        }
        // A monitor. Of two that are alike, the one in use.
        let plays = |d: &&Display| !d.own && (!d.sound.is_empty() && o.uid.starts_with(&d.sound) || d.name == o.name);
        let monitor = all.get(here).filter(plays).or_else(|| all.iter().find(plays));
        if let Some(Ok((v, muted))) = monitor.map(|d| self.monitor_volume(d, turn)) {
            // From a time when it did not listen.
            if self.soft(&o.uid) != FULL && turn != Turn::Ask && self.w.soften(&o.uid, None).is_ok() {
                self.keep_soft(&o.uid, FULL);
            }
            return (Ok(v), muted);
        }
        self.soft_volume(&o, turn)
    }

    fn soft(&self, uid: &str) -> Soft {
        self.sounds.iter().find(|s| s.0 == uid).map_or(FULL, |s| s.1)
    }
    fn keep_soft(&mut self, uid: &str, s: Soft) {
        if s != self.soft(uid) {
            self.sounds.retain(|x| x.0 != uid);
            if s != FULL {
                self.sounds.push((uid.to_string(), s));
            }
            self.save();
        }
    }
    /// The volume of an output that nobody else can change.
    fn soft_volume(&mut self, o: &Output, turn: Turn) -> (Result<f64, String>, bool) {
        let old = self.soft(&o.uid);
        if turn == Turn::Ask {
            return (Ok(old.volume), old.muted);
        }
        let volume = turned(old.volume, &mut None, turn, self.step / 100.0, Some).unwrap_or(old.volume);
        let new = Soft { volume, muted: turn == Turn::Mute && !old.muted };
        match self.w.soften(&o.uid, new.share()) {
            Ok(()) => {
                self.keep_soft(&o.uid, new);
                self.playing = self.w.rest();
                (Ok(volume), new.muted)
            }
            Err(Loud::Asking) => (Err("Click Allow in macOS's question, then try again.".into()), false),
            Err(Loud::Forbidden) => (Err("Allow Keyhop in System Settings: Privacy & Security, System Audio Recording.".into()), false),
            Err(Loud::Failed) => (Err(format!("macOS does not change the volume of {}.", o.name)), false),
        }
    }

    fn monitor_volume(&mut self, d: &Display, turn: Turn) -> Result<(f64, bool), No> {
        const MUTED: u16 = 1;
        const NOT: u16 = 2;
        let (now, max) = self.read(d, ddc::VOLUME)?;
        let level = |raw: u16| f64::from(raw) / f64::from(max);
        // Whether it can mute is asked only when somebody wants that.
        let quiet = self.links.get(&d.key).and_then(|l| l.values.get(&ddc::MUTE)).is_some_and(|v| v.0.is_ok_and(|v| v.0 == MUTED));
        match turn {
            Turn::Ask => {}
            Turn::Mute => match self.read(d, ddc::MUTE) {
                Ok((m, _)) => {
                    self.write(d, ddc::MUTE, if m == MUTED { NOT } else { MUTED })?;
                    return Ok((level(now), m != MUTED));
                }
                Err(_) if now > 0 => {
                    self.write(d, ddc::VOLUME, 0)?;
                    self.before_mute.insert(d.key.clone(), now);
                    return Ok((level(now), true));
                }
                Err(_) => {
                    let back = self.before_mute.remove(&d.key).unwrap_or(max / 4).min(max);
                    self.write(d, ddc::VOLUME, back)?;
                    return Ok((level(back), false));
                }
            },
            _ => {
                if quiet {
                    self.write(d, ddc::MUTE, NOT)?;
                }
                if let Some(back) = self.before_mute.remove(&d.key).filter(|_| now == 0) {
                    self.write(d, ddc::VOLUME, back.min(max))?;
                }
            }
        }
        let v = self.command(Dial::Volume, d, ddc::VOLUME, turn)?;
        Ok((v, quiet && turn == Turn::Ask || self.before_mute.contains_key(&d.key) && now == 0))
    }

    /// `front` is the app in front.
    pub fn turn(&mut self, dial: Dial, turn: Turn, front: i32, pointer: Point) -> Outcome {
        self.idle();
        let all = self.w.displays();
        if all.is_empty() {
            return Outcome { dial, display: 0, level: Err("There is no display.".into()), muted: false };
        }
        let here = self.w.focused(&all, front, pointer).min(all.len() - 1);
        let (level, muted) = match dial {
            Dial::Brightness => (self.brightness(&all[here], turn), false),
            Dial::Volume => self.volume(&all, here, turn),
        };
        Outcome { dial, display: all[here].id, level, muted }
    }

    /// Every display and what Keyhop does there. Asks no monitor that has not been asked before.
    pub fn list(&mut self) -> String {
        self.idle();
        let mut lines = vec![];
        let all = self.w.displays();
        for d in &all {
            let k = self.known(&d.key);
            let on_trial = self.trial.as_ref().is_some_and(|t| t.key == d.key);
            let how = match k.manner {
                _ if d.own => "macOS sets its backlight",
                Manner::Obeys => "takes commands over the cable",
                _ if on_trial => "takes commands over the cable, so far",
                Manner::Refuses => "refuses commands over the cable, so its picture is dimmed",
                Manner::New => "not asked yet whether it takes commands",
            };
            lines.push(format!("{}: {how}", d.name));
        }
        if let Some(o) = self.w.output() {
            let obeys = all.iter().any(|d| !d.sound.is_empty() && o.uid.starts_with(&d.sound) && self.known(&d.key).manner == Manner::Obeys);
            let how = match self.w.volume(o.id) {
                Some(_) => "macOS sets its volume",
                None if obeys => "takes commands over the cable",
                None => "has no volume that the Mac can set, so Keyhop makes the sound for it quieter",
            };
            lines.push(format!("Sound, {}: {how}", o.name));
        }
        lines.join("\n")
    }
}

fn read_sound(l: &str) -> Option<(String, Soft)> {
    let mut parts = l.strip_prefix("sound\t")?.splitn(3, '\t');
    let (volume, muted, uid) = (parts.next()?.parse::<f64>().ok()?, parts.next()?, parts.next()?);
    let s = Soft { volume, muted: muted == "muted" };
    ((0.0..=1.0).contains(&volume) && !uid.is_empty() && s != FULL).then(|| (uid.to_string(), s))
}
fn read_line(l: &str) -> Option<(String, Known)> {
    let mut parts = l.split('\t');
    let (key, manner, picture) = (parts.next()?, parts.next()?, parts.next()?.trim().parse::<f64>().ok()?);
    let manner = MANNERS.iter().find(|m| m.0 == manner)?.1;
    (0.0..=1.0).contains(&picture).then(|| (key.to_string(), Known { manner, picture }))
}

#[cfg(test)]
#[path = "dials_tests.rs"]
mod tests;
