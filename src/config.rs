//! Settings. `config/keyhop.toml` is both the documentation and the default of every one of them; the
//! user's file only has to name what is different.

use crate::keys::{self, Mods, Trigger, name_of};
use crate::toml::{self, Table, Value};
use std::path::PathBuf;

pub const DEFAULT: &str = include_str!("../config/keyhop.toml");

/// The settings that are a number, in the order of the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum N {
    Speed,
    Faster,
    Slower,
    Smooth,
    Wheel,
    WheelFaster,
    WheelSmooth,
    OffAfter,
    Tap,
    Twice,
    Again,
    Opacity,
    Dim,
    Tint,
    Lines,
    Border,
    FineLines,
    Text,
    Spread,
    FineText,
    Effects,
    RingSize,
    LabelSize,
    VolumeStep,
    BrightnessStep,
}

pub struct Num {
    pub n: N,
    pub section: &'static str,
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub min: f64,
    pub max: f64,
    /// Smallest change.
    pub step: f64,
}

const fn num(n: N, at: (&'static str, &'static str), label: &'static str, unit: &'static str, range: (f64, f64, f64)) -> Num {
    Num { n, section: at.0, key: at.1, label, unit, min: range.0, max: range.1, step: range.2 }
}

pub const NUMS: [Num; 25] = [
    num(N::Speed, ("free", "speed"), "Pointer speed", "pt/s", (50.0, 2000.0, 10.0)),
    num(N::Faster, ("free", "faster"), "Faster, per key held", "×", (1.0, 8.0, 0.1)),
    num(N::Slower, ("free", "slower"), "Slower", "÷", (1.0, 10.0, 0.1)),
    num(N::Smooth, ("free", "smooth"), "Snappiness", "", (0.05, 1.0, 0.05)),
    num(N::Wheel, ("free", "wheel-speed"), "Scroll speed", "pt/s", (100.0, 5000.0, 20.0)),
    num(N::WheelFaster, ("free", "wheel-faster"), "Faster scroll, per key", "×", (1.0, 8.0, 0.1)),
    num(N::WheelSmooth, ("free", "wheel-smooth"), "Scroll snappiness", "", (0.05, 1.0, 0.01)),
    num(N::OffAfter, ("free", "off-after"), "Turn off when idle for", "s", (0.0, 120.0, 1.0)),
    num(N::Tap, ("timing", "tap"), "Longest tap", "ms", (80.0, 600.0, 10.0)),
    num(N::Twice, ("timing", "twice"), "Double tap within", "ms", (100.0, 600.0, 10.0)),
    num(N::Again, ("timing", "again"), "Double click within", "ms", (0.0, 1000.0, 10.0)),
    num(N::Opacity, ("look", "opacity"), "Grid strength", "", (0.1, 1.0, 0.05)),
    num(N::Dim, ("look", "dim"), "Dim the screen below", "", (0.0, 0.9, 0.05)),
    num(N::Tint, ("look", "tint"), "Column colors", "", (0.0, 1.0, 0.01)),
    num(N::Lines, ("look", "lines"), "Lines", "", (0.0, 1.0, 0.05)),
    num(N::Border, ("look", "border"), "Column borders", "pt", (0.0, 8.0, 0.5)),
    num(N::FineLines, ("look", "fine-lines"), "Fine lines", "", (0.0, 1.0, 0.05)),
    num(N::Text, ("look", "text"), "Letter size", "", (0.15, 0.9, 0.01)),
    num(N::Spread, ("look", "spread"), "Space between letters", "", (0.0, 1.0, 0.05)),
    num(N::FineText, ("look", "fine-text"), "Small letter size", "", (0.2, 1.0, 0.01)),
    num(N::Effects, ("look", "effects"), "Effects of the grid", "ms", (0.0, 600.0, 10.0)),
    num(N::RingSize, ("look", "ring-size"), "Free mode ring", "pt", (0.0, 120.0, 2.0)),
    num(N::LabelSize, ("look", "label-size"), "Hint labels", "pt", (8.0, 24.0, 1.0)),
    num(N::VolumeStep, ("monitor", "volume-step"), "Volume, per press", "%", (0.25, 25.0, 0.25)),
    num(N::BrightnessStep, ("monitor", "brightness-step"), "Brightness, per press", "%", (0.25, 25.0, 0.25)),
];

/// A setting that is a key or several, in the order of the settings window.
pub struct Keys {
    pub section: &'static str,
    pub key: &'static str,
    pub label: &'static str,
}
const fn keys(section: &'static str, key: &'static str, label: &'static str) -> Keys {
    Keys { section, key, label }
}

pub const KEYS: [Keys; 30] = [
    keys("start", "grid", "Grid"),
    keys("start", "free", "Free mode"),
    keys("start", "hints", "Hints"),
    keys("free.keys", "left", "Left"),
    keys("free.keys", "down", "Down"),
    keys("free.keys", "up", "Up"),
    keys("free.keys", "right", "Right"),
    keys("free.keys", "click", "Click, held: drag"),
    keys("free.keys", "right-click", "Right click"),
    keys("free.keys", "middle-click", "Middle click"),
    keys("free.keys", "faster", "Faster"),
    keys("free.keys", "slower", "Slower"),
    keys("free.keys", "wheel-down", "Scroll down"),
    keys("free.keys", "wheel-up", "Scroll up"),
    keys("free.keys", "wheel-left", "Scroll left"),
    keys("free.keys", "wheel-right", "Scroll right"),
    keys("free.keys", "exit", "Leave free mode"),
    keys("grid.keys", "click", "Click the middle"),
    keys("grid.keys", "hold-to-right-click", "Hold for right click"),
    keys("grid.keys", "back", "Take back a key"),
    keys("grid.keys", "hide", "Close"),
    keys("grid.keys", "next-grid", "The next grid"),
    keys("grid.keys", "screen-left", "Display to the left"),
    keys("grid.keys", "screen-right", "Display to the right"),
    keys("hints", "keys", "Labels made of"),
    keys("monitor.keys", "volume-up", "Louder"),
    keys("monitor.keys", "volume-down", "Quieter"),
    keys("monitor.keys", "mute", "Sound off and on"),
    keys("monitor.keys", "brightness-up", "Brighter"),
    keys("monitor.keys", "brightness-down", "Darker"),
];

/// What a key from `[start]` opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Grid,
    Free,
    Hints,
}
const START: [(&str, Start); 3] = [("grid", Start::Grid), ("free", Start::Free), ("hints", Start::Hints)];

/// What a key does in free mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreeAct {
    Left,
    Down,
    Up,
    Right,
    Click,
    RightClick,
    MiddleClick,
    Faster,
    Slower,
    WheelDown,
    WheelUp,
    WheelLeft,
    WheelRight,
    Exit,
}
const FREE: [(&str, FreeAct); 14] = [
    ("left", FreeAct::Left),
    ("down", FreeAct::Down),
    ("up", FreeAct::Up),
    ("right", FreeAct::Right),
    ("click", FreeAct::Click),
    ("right-click", FreeAct::RightClick),
    ("middle-click", FreeAct::MiddleClick),
    ("faster", FreeAct::Faster),
    ("slower", FreeAct::Slower),
    ("wheel-down", FreeAct::WheelDown),
    ("wheel-up", FreeAct::WheelUp),
    ("wheel-left", FreeAct::WheelLeft),
    ("wheel-right", FreeAct::WheelRight),
    ("exit", FreeAct::Exit),
];

/// What a key does while the grid is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridAct {
    Click,
    Back,
    Hide,
    NextGrid,
    ScreenLeft,
    ScreenRight,
}
const GRID: [(&str, GridAct); 6] = [
    ("click", GridAct::Click),
    ("back", GridAct::Back),
    ("hide", GridAct::Hide),
    ("next-grid", GridAct::NextGrid),
    ("screen-left", GridAct::ScreenLeft),
    ("screen-right", GridAct::ScreenRight),
];

/// What a key does to the sound or to the display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    Louder,
    Quieter,
    Mute,
    Brighter,
    Darker,
}
const MONITOR: [(&str, Knob); 5] =
    [("volume-up", Knob::Louder), ("volume-down", Knob::Quieter), ("mute", Knob::Mute), ("brightness-up", Knob::Brighter), ("brightness-down", Knob::Darker)];

/// One level of the grid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Level {
    pub cols: usize,
    pub rows: usize,
    /// One for each cell, or as many for each as there are: `each`.
    pub keys: Vec<(char, u16)>,
}

impl Level {
    /// How many keys share a cell.
    pub fn each(&self) -> usize {
        (self.keys.len() / (self.cols * self.rows).max(1)).max(1)
    }
    /// Whether each cell has one key for either hand.
    pub fn hands(&self) -> bool {
        self.cols > 1 && self.each() == 2
    }
    /// The cell of the first key that is right.
    pub fn pick(&self, right: impl Fn(&(char, u16)) -> bool) -> Option<usize> {
        self.keys.iter().position(right).map(|i| i / self.each())
    }
}

/// The grids to choose from: their names, and where the settings have them.
pub const GRIDS: [(&str, &str); 3] = [("columns", "grid"), ("steps", "grid.steps"), ("stairs", "grid.stairs")];

pub type Color = [f64; 4];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    nums: [f64; NUMS.len()],
    /// Whether the user's own file says how long effects take. If not, macOS's Reduce Motion turns them off.
    moves: bool,
    pub start: Vec<(Trigger, Start)>,
    /// Keys that become others on every keyboard, in the keyboards' own numbers.
    pub change: Vec<(u64, u64)>,
    /// What there is of it while Keyhop cannot do its part.
    pub without: Vec<(u64, u64)>,
    /// More of them for the keyboard with this name.
    pub only: Vec<(String, Vec<(u64, u64)>)>,
    /// Modifiers that are also a key when pressed and let go of alone.
    pub alone: Vec<(Mods, u16)>,
    /// What keys become while Fn is held.
    pub with_fn: Vec<(u16, u16)>,
    /// Shortcuts that do nothing.
    pub off: Vec<Trigger>,
    /// What labels are made of.
    pub hint_keys: Vec<(char, u16)>,
    /// In the order of `GRIDS`, three or four levels each.
    pub grids: Vec<Vec<Level>>,
    /// Which of them is in use. Not a setting: a key changes it, and the app remembers it.
    pub which: usize,
    pub free: Vec<(u16, FreeAct)>,
    pub grid: Vec<(Trigger, GridAct)>,
    pub hold_right: Mods,
    pub monitor: Vec<(Trigger, Knob)>,
    pub font: String,
    pub colors: Vec<Color>,
    pub pick: Color,
    pub dot: Color,
    pub ring: Color,
    pub ring_down: Color,
    pub label: Color,
    pub label_text: Color,
    pub label_font: String,
}

impl Config {
    /// Those of the grid in use.
    pub fn levels(&self) -> &[Level] {
        &self.grids[self.which]
    }
    pub fn n(&self, n: N) -> f64 {
        self.nums[n as usize]
    }
    /// A setting given in milliseconds, in seconds.
    pub fn secs(&self, n: N) -> f64 {
        self.n(n) / 1000.0
    }
    pub fn set(&mut self, n: N, v: f64) {
        let d = &NUMS[n as usize];
        self.nums[n as usize] = v.clamp(d.min, d.max);
    }
    /// With Reduce Motion in macOS, nothing moves unless the user asks for it.
    fn calm(&mut self) {
        if !self.moves && crate::layer::calm() {
            self.set(N::Effects, 0.0);
        }
    }
    pub fn free_act(&self, code: u16) -> Option<FreeAct> {
        self.free.iter().find(|(c, _)| *c == code).map(|(_, a)| *a)
    }
    pub fn grid_key(&self, code: u16) -> Option<GridAct> {
        self.grid.iter().find(|(t, _)| t.plain() == Some(code)).map(|(_, a)| *a)
    }
    /// Every key that means something in the grid, in hints or in free mode.
    pub fn all_keys(&self) -> Vec<u16> {
        let rows = self.grids.iter().flatten().flat_map(|l| &l.keys).chain(&self.hint_keys).map(|k| k.1);
        rows.chain(self.free.iter().map(|f| f.0)).chain(self.grid.iter().filter_map(|g| g.0.plain())).collect()
    }
    pub fn starts(&self, t: Trigger) -> Option<Start> {
        self.start.iter().find(|(x, _)| *x == t).map(|(_, a)| *a)
    }
    pub fn knob(&self, t: Trigger) -> Option<Knob> {
        self.monitor.iter().find(|(x, _)| *x == t).map(|(_, k)| *k)
    }
    /// The keys of a setting from `KEYS`, by the names that the file has for them.
    pub fn names(&self, d: &Keys) -> Vec<String> {
        fn of<K, A: PartialEq>(all: &[(K, A)], acts: &[(&str, A)], key: &str, name: impl Fn(&K) -> String) -> Vec<String> {
            all.iter().filter(|(_, a)| acts.iter().any(|(k, x)| *k == key && x == a)).map(|(k, _)| name(k)).collect()
        }
        let one = |s: String| if s.is_empty() { vec![] } else { vec![s] };
        match (d.section, d.key) {
            ("start", k) => of(&self.start, &START, k, Trigger::to_string),
            ("monitor.keys", k) => of(&self.monitor, &MONITOR, k, Trigger::to_string),
            ("free.keys", k) => of(&self.free, &FREE, k, |c| name_of(*c).to_string()),
            (_, "hold-to-right-click") => one(self.hold_right.name().to_string()),
            ("grid.keys", k) => of(&self.grid, &GRID, k, Trigger::to_string),
            _ => one(self.hint_keys.iter().map(|k| k.0).collect()),
        }
    }
}

pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("KEYHOP_CONFIG") {
        return p.into();
    }
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/keyhop/keyhop.toml")
}

/// The user's settings and what is wrong with them. Never fails: mistakes leave the default in place.
pub fn load() -> (Config, Vec<String>) {
    let (mut c, wrong) = match std::fs::read_to_string(path()) {
        Ok(t) => parse(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => parse(""),
        Err(e) => (parse("").0, vec![format!("{}: {e}", path().display())]),
    };
    c.calm();
    if crate::remap::are_off() {
        (c.change, c.without, c.only, c.alone, c.with_fn, c.off) = Default::default();
    }
    (c, wrong)
}

/// What there is without any settings of the user's.
pub fn defaults() -> Config {
    let mut c = parse("").0;
    c.calm();
    c
}

pub fn parse(text: &str) -> (Config, Vec<String>) {
    let base = toml::parse(DEFAULT).expect("the built-in settings are valid");
    let mut c = Config::default();
    let mut wrong = vec![];
    c.read(&base, &mut wrong);
    debug_assert!(wrong.is_empty(), "{wrong:?}");
    match toml::parse(text) {
        Ok(user) => {
            unknown(&user, &base, "", &mut wrong);
            c.read(&user, &mut wrong);
            c.moves = matches!(user.get("look"), Some(Value::Table(l)) if l.get("effects").is_some());
            for (t, k) in &c.monitor {
                if c.starts(*t).is_some() || c.off.contains(t) {
                    let name = MONITOR.iter().find(|m| m.1 == *k).map_or("", |m| m.0);
                    wrong.push(format!("monitor.keys.{name}: '{t}' does something else already"));
                }
            }
            for (t, a) in &c.grid {
                let letter = |k: &&(char, u16)| Some(k.1) == t.plain();
                if let Some(k) = c.grids.iter().flatten().flat_map(|l| &l.keys).chain(&c.hint_keys).find(letter) {
                    let name = GRID.iter().find(|g| g.1 == *a).map_or("", |g| g.0);
                    wrong.push(format!("grid.keys.{name}: '{}' picks a place already", name_of(k.1)));
                }
            }
        }
        Err(e) => wrong.push(e),
    }
    (c, wrong)
}

/// Report settings that do not exist, most likely misspelled.
fn unknown(user: &Table, base: &Table, at: &str, wrong: &mut Vec<String>) {
    for (k, v) in &user.0 {
        match (v, base.get(k)) {
            // The one setting that has no default: most grids have three levels.
            (_, None) if at.starts_with("grid.") && k == "fourth" => {}
            (_, None) => wrong.push(format!("{at}{k}: there is no such setting")),
            // In here the names are keys and keyboards.
            (Value::Table(_), Some(Value::Table(_))) if at == "keys." => {}
            (Value::Table(u), Some(Value::Table(b))) => unknown(u, b, &format!("{at}{k}."), wrong),
            _ => {}
        }
    }
}

/// The value at a dotted path.
fn at<'a>(t: &'a Table, path: &str) -> Option<&'a Value> {
    match path.split_once('.') {
        Some((head, rest)) => at(t.get(head)?.table()?, rest),
        None => t.get(path),
    }
}

/// One string or a list of them; '' is none.
fn texts(v: &Value) -> Result<Vec<&str>, String> {
    let all = match v {
        Value::Arr(a) => a.iter().map(Value::str).collect::<Option<Vec<_>>>(),
        v => v.str().map(|s| vec![s]),
    };
    all.map(|v| v.into_iter().filter(|s| !s.is_empty()).collect()).ok_or("this should be a text, or a list of texts".into())
}

/// Give these keys to `a`. What a file says comes before what it leaves as it was, so a key given to
/// something new is taken from the old. But a file that gives one key to two things has a mistake.
fn claim<K: PartialEq, A: Copy + PartialEq>(all: &mut Vec<(K, A)>, said: &mut Vec<A>, keys: Vec<K>, a: A, names: &[(&str, A)]) -> Result<(), String> {
    if let Some((_, b)) = all.iter().find(|(k, b)| said.contains(b) && keys.contains(k)) {
        let b = names.iter().find(|n| n.1 == *b).map_or("", |n| n.0);
        return Err(format!("this key is there for '{b}' already"));
    }
    all.retain(|(k, b)| *b != a && !keys.contains(k));
    all.extend(keys.into_iter().map(|k| (k, a)));
    said.push(a);
    Ok(())
}

/// A table of names, like `{ caps-lock = 'left-ctrl' }`.
fn pairs<A, B>(v: &Value, from: impl Fn(&str) -> Option<A>, to: impl Fn(&str) -> Option<B>) -> Result<Vec<(A, B)>, String> {
    let t = v.table().ok_or("this should look like { caps-lock = 'left-ctrl' }")?;
    let one = |(k, v): &(String, Value)| {
        let v = v.str().unwrap_or_default();
        Ok((from(k).ok_or(format!("'{k}' does not work here"))?, to(v).ok_or(format!("{k}: '{v}' does not work here"))?))
    };
    t.0.iter().map(one).collect()
}

fn color(s: &str) -> Result<Color, String> {
    let bad = || format!("'{s}' is not a color such as '#367af2' or '#367af233'");
    let h = s.strip_prefix('#').filter(|h| h.is_ascii() && (h.len() == 6 || h.len() == 8)).ok_or_else(bad)?;
    let mut c = [1.0; 4];
    for (i, x) in c.iter_mut().enumerate().take(h.len() / 2) {
        *x = f64::from(u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).map_err(|_| bad())?) / 255.0;
    }
    Ok(c)
}

impl Config {
    /// Take over everything that `t` sets.
    fn read(&mut self, t: &Table, wrong: &mut Vec<String>) {
        let mut take = |path: &str, f: &mut dyn FnMut(&Value) -> Result<(), String>| {
            if let Some(Err(e)) = at(t, path).map(f) {
                wrong.push(format!("{path}: {e}"));
            }
        };
        for (i, d) in NUMS.iter().enumerate() {
            take(&format!("{}.{}", d.section, d.key), &mut |v| {
                let fits = v.num().filter(|n| (d.min..=d.max).contains(n));
                self.nums[i] = fits.ok_or(format!("this should be a number from {} to {}", d.min, d.max))?;
                Ok(())
            });
        }
        let any = |v: &Value| texts(v)?.into_iter().map(Trigger::parse).collect::<Result<Vec<_>, _>>();
        let triggers = |v: &Value| match any(v)?.iter().find(|t| matches!(t, Trigger::Media(_))) {
            Some(t) => Err(format!("'{t}' works only in [monitor.keys]")),
            None => any(v),
        };
        let mut said = vec![];
        for (name, a) in START {
            take(&format!("start.{name}"), &mut |v| claim(&mut self.start, &mut said, triggers(v)?, a, &START));
        }
        let changes = |v: &Value| pairs(v, keys::usage, keys::usage);
        take("keys.change", &mut |v| changes(v).map(|x| self.change = x));
        take("keys.without-keyhop", &mut |v| changes(v).map(|x| self.without = x));
        take("keys.only", &mut |v| {
            let t = v.table().ok_or("this should be a table")?;
            self.only = t.0.iter().map(|(name, v)| Ok((name.trim().to_string(), changes(v)?))).collect::<Result<_, String>>()?;
            Ok(())
        });
        take("keys.alone", &mut |v| pairs(v, Mods::parse, keys::code).map(|x| self.alone = x));
        take("keys.with-fn", &mut |v| pairs(v, keys::code, keys::code).map(|x| self.with_fn = x));
        take("keys.off", &mut |v| triggers(v).map(|x| self.off = x));
        take("hints.keys", &mut |v| labels(v).map(|x| self.hint_keys = x));
        self.grids.resize(GRIDS.len(), vec![]);
        for (levels, (_, at)) in self.grids.iter_mut().zip(GRIDS) {
            for (i, name) in ["first", "second", "third", "fourth"].iter().enumerate() {
                take(&format!("{at}.{name}"), &mut |v| {
                    let l = level(v)?;
                    levels.resize(levels.len().max(i + 1), Level::default());
                    levels[i] = l;
                    Ok(())
                });
            }
        }
        let mut said = vec![];
        for (name, a) in FREE {
            take(&format!("free.keys.{name}"), &mut |v| {
                let codes = texts(v)?.into_iter().map(|s| keys::code(s).ok_or(format!("'{s}' is not a key"))).collect::<Result<_, _>>()?;
                claim(&mut self.free, &mut said, codes, a, &FREE)
            });
        }
        let mut said = vec![];
        for (name, a) in GRID {
            take(&format!("grid.keys.{name}"), &mut |v| {
                let all = triggers(v)?;
                if all.iter().any(|t| !matches!(t, Trigger::Tap(_) | Trigger::Key { mods: 0, .. })) {
                    return Err("only single keys and taps work here".into());
                }
                claim(&mut self.grid, &mut said, all, a, &GRID)
            });
        }
        let mut said = vec![];
        for (name, k) in MONITOR {
            take(&format!("monitor.keys.{name}"), &mut |v| {
                let all = any(v)?;
                for t in &all {
                    match t {
                        Trigger::Media(_) => {}
                        Trigger::Key { code, mods } if !keys::is_needed(*code) || mods & !keys::carbon::SHIFT != 0 => {}
                        Trigger::Key { .. } => return Err(format!("'{t}' is needed for typing; add cmd, opt or ctrl")),
                        _ => return Err(format!("'{t}': only keys and shortcuts work here")),
                    }
                }
                claim(&mut self.monitor, &mut said, all, k, &MONITOR)
            });
        }
        take("grid.keys.hold-to-right-click", &mut |v| keys::held(v.str().ok_or("this should be a text")?).map(|m| self.hold_right = m));
        take("look.font", &mut |v| v.str().map(|s| self.font = s.into()).ok_or("this should be a text".into()));
        take("look.colors", &mut |v| texts(v)?.into_iter().map(color).collect::<Result<_, _>>().map(|c| self.colors = c));
        take("look.pick", &mut |v| color(v.str().unwrap_or_default()).map(|c| self.pick = c));
        take("look.dot", &mut |v| color(v.str().unwrap_or_default()).map(|c| self.dot = c));
        take("look.ring", &mut |v| color(v.str().unwrap_or_default()).map(|c| self.ring = c));
        take("look.ring-down", &mut |v| color(v.str().unwrap_or_default()).map(|c| self.ring_down = c));
        take("look.label", &mut |v| color(v.str().unwrap_or_default()).map(|c| self.label = c));
        take("look.label-text", &mut |v| color(v.str().unwrap_or_default()).map(|c| self.label_text = c));
        take("look.label-font", &mut |v| v.str().map(|s| self.label_font = s.into()).ok_or("this should be a text".into()));
    }
}

/// Keys that are shown: letters, with spaces wherever they help the eye, or a list of names.
fn row(v: &Value) -> Result<Vec<(char, u16)>, String> {
    Ok(match v {
        Value::Arr(_) => {
            let one = |s: &str| keys::code(s).zip(s.to_ascii_uppercase().chars().last()).map(|(k, c)| (c, k)).ok_or(format!("'{s}' is not a key"));
            let keys: Vec<(char, u16)> = texts(v)?.into_iter().map(one).collect::<Result<_, _>>()?;
            if let Some(i) = (1..keys.len()).find(|&i| keys[..i].iter().any(|k| k.1 == keys[i].1)) {
                return Err(format!("'{}' is there twice", keys::name_of(keys[i].1)));
            }
            keys
        }
        v => keys::row(v.str().unwrap_or_default())?,
    })
}

fn labels(v: &Value) -> Result<Vec<(char, u16)>, String> {
    let keys = row(v)?;
    if keys.len() < 2 { Err("labels need at least 2 keys".into()) } else { Ok(keys) }
}

fn level(v: &Value) -> Result<Level, String> {
    let t = v.table().ok_or("this should look like { cols = 10, rows = 3, keys = '...' }")?;
    let size = |k: &str| t.get(k).and_then(Value::num).filter(|n| (1.0..=60.0).contains(n) && n.fract() == 0.0).ok_or(format!("{k} should be 1 to 60"));
    let l = Level { cols: size("cols")? as usize, rows: size("rows")? as usize, keys: row(t.get("keys").ok_or("there are no keys")?)? };
    let cells = l.cols * l.rows;
    let fits = l.keys.len() >= cells && l.keys.len().is_multiple_of(cells);
    if fits { Ok(l) } else { Err(format!("{cells} cells need {cells} keys, not {} (or more, if each gets as many)", l.keys.len())) }
}

/// Section, key, and the new value as the file has it.
pub type Change = (&'static str, &'static str, String);

/// The text of a settings file with one setting changed, everything else as it was.
fn with(text: &str, (section, key, value): &Change) -> String {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let header = |l: &str| l.trim_start().starts_with('[');
    let start = lines.iter().position(|l| l.trim_start().strip_prefix('[').and_then(|r| r.split(']').next()).is_some_and(|s| s.trim() == *section));
    let Some(start) = start else {
        lines.extend([String::new(), format!("[{section}]"), format!("{key} = {value}")]);
        return lines.join("\n").trim_start().to_string() + "\n";
    };
    let end = lines[start + 1..].iter().position(|l| header(l)).map_or(lines.len(), |i| start + 1 + i);
    let line = (start + 1..end).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == *key));
    match line {
        Some(i) => {
            let (k, old) = lines[i].split_once('=').expect("just found");
            // Numbers and keys contain no '#', so one starts a comment. Keep it in its column.
            lines[i] = match old.split_once('#') {
                Some((o, note)) => format!("{k}={:<w$}#{note}", format!(" {value} "), w = o.len()),
                None => format!("{k}= {value}"),
            };
        }
        None => lines.insert(start + 1, format!("{key} = {value}")),
    }
    lines.join("\n") + "\n"
}

/// A number without needless decimals.
pub fn short(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The change that makes a number `v`.
pub fn number(n: N, v: f64) -> Change {
    let d = &NUMS[n as usize];
    (d.section, d.key, short(v))
}

/// The change that makes a setting these keys, and what it takes them from. `names` is how the window
/// shows them: names with spaces between.
pub fn keys_to(c: &Config, d: &'static Keys, names: &str) -> (Vec<Change>, String) {
    let quoted = |s: &str| if s.contains('\'') { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) } else { format!("'{s}'") };
    let value = |v: &[String]| match v {
        [] => "''".to_string(),
        [one] => quoted(one),
        v => format!("[{}]", v.iter().map(|s| quoted(s)).collect::<Vec<_>>().join(", ")),
    };
    let mut list: Vec<String> = vec![];
    for word in names.to_lowercase().split_whitespace() {
        match list.last_mut() {
            Some(l) if l == "tap" || l == "twice" => *l = format!("{l} {word}"),
            _ => list.push(word.into()),
        }
    }
    if d.section == "hints" {
        list = vec![names.to_uppercase()];
    }
    let (mut changes, mut note) = (vec![(d.section, d.key, value(&list))], String::new());
    // Whatever had one of them has it no more.
    let same = |a: &str, b: &str| Trigger::parse(a).is_ok_and(|a| Trigger::parse(b) == Ok(a));
    for o in KEYS.iter().filter(|o| o.section == d.section && o.key != d.key && o.key != "hold-to-right-click") {
        let (lost, kept): (Vec<_>, Vec<_>) = c.names(o).into_iter().partition(|n| list.iter().any(|m| same(n, m)));
        if !lost.is_empty() {
            note = format!("{} was “{}”, which has {} now.", lost.join(" "), o.label, if kept.is_empty() { "no key".into() } else { kept.join(" ") });
            changes.push((o.section, o.key, value(&kept)));
        }
    }
    (changes, note)
}

/// Write settings into the user's file, starting it if there is none. If that made a new mistake, the
/// file stays as it was.
pub fn save(changes: &[Change]) -> Result<(), String> {
    save_to(path(), changes)
}

fn save_to(p: PathBuf, changes: &[Change]) -> Result<(), String> {
    // A link to somebody's collection of settings must stay one.
    let p = p.canonicalize().unwrap_or(p);
    let fail = |e: std::io::Error| format!("{}: {e}", p.display());
    let old = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DEFAULT.into(),
        Err(e) => return Err(fail(e)),
    };
    let text = changes.iter().fold(old.clone(), |t, c| with(&t, c));
    let before = parse(&old).1;
    if let Some(w) = parse(&text).1.into_iter().find(|w| !before.contains(w)) {
        return Err(w);
    }
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(fail)?;
    }
    // Written beside the file and then swapped in, so a crash cannot leave half a file.
    let new = p.with_extension("toml.new");
    std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, &p)).map_err(fail)
}

/// A person's changed keys, for tests: none are by default.
#[cfg(test)]
pub const CHANGED: &str = "[keys]
change = { caps-lock = 'left-ctrl', left-ctrl = 'fn', right-cmd = 'right-opt' }
alone = { left-ctrl = 'esc' }
with-fn = { h = 'left', j = 'down', k = 'up', l = 'right' }
without-keyhop = { caps-lock = 'esc', right-cmd = 'right-opt' }
off = ['cmd-m', 'cmd-h', 'cmd-opt-h', 'cmd-ctrl-f']
only = { 'My Keyboard' = { esc = '`' } }
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_text_makes_it_panic() {
        let (mut seed, whole) = (1u64, (DEFAULT.to_string() + CHANGED).chars().collect::<Vec<_>>());
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % n
        };
        let odd: Vec<char> = "[]{}'\"=#,.\\\n -0e9äß🙂\t\u{0}".chars().collect();
        for _ in 0..3000 {
            // A piece of the file with some letters changed, gone or added.
            let from = roll(whole.len());
            let mut t = whole[from..(from + roll(1500)).min(whole.len())].to_vec();
            for _ in 0..roll(6) {
                let at = roll(t.len() + 1);
                match roll(3) {
                    0 if at < t.len() => drop(t.remove(at)),
                    1 if at < t.len() => t[at] = odd[roll(odd.len())],
                    _ => t.insert(at, odd[roll(odd.len())]),
                }
            }
            let t: String = t.into_iter().collect();
            parse(&t);
            parse(&with(&t, &number(N::Speed, 700.0)));
        }
    }

    #[test]
    fn a_link_to_the_settings_stays_one() {
        let d = std::env::temp_dir().join(format!("keyhop-link-{}", std::process::id()));
        std::fs::create_dir_all(d.join("dotfiles")).unwrap();
        let (real, link) = (d.join("dotfiles/keyhop.toml"), d.join("keyhop.toml"));
        std::fs::write(&real, "# Mine.\n[free]\nspeed = 900\n").unwrap();
        std::os::unix::fs::symlink("dotfiles/keyhop.toml", &link).unwrap();
        save_to(link.clone(), &[number(N::Speed, 1000.0)]).unwrap();
        let (is_link, text) = (link.is_symlink(), std::fs::read_to_string(&real).unwrap());
        std::fs::remove_dir_all(&d).unwrap();
        assert!(is_link);
        assert_eq!(text, "# Mine.\n[free]\nspeed = 1000\n");
    }

    #[test]
    fn a_key_can_be_only_one_label() {
        for bad in ["[hints]\nkeys = 'aba'", "[hints]\nkeys = ['a', 'b', 'a']", "[grid]\nsecond = { cols = 2, rows = 1, keys = ['f1', 'f1'] }"] {
            assert_eq!(parse(bad).1.len(), 1, "{bad}");
        }
    }

    #[test]
    fn a_fourth_level_and_keys_that_share_a_cell() {
        let rows = "{ cols = 1, rows = 3, keys = 'QWERT YUIOP ASDFG HJKL; ZXCVB NM,./' }";
        let (c, wrong) = parse(&format!("[grid]\nsecond = {rows}\nfourth = {rows}"));
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(c.levels().iter().map(Level::each).collect::<Vec<_>>(), [1, 10, 1, 10]);
        let pick = |level: usize, k: char| c.levels()[level].pick(|x| x.0 == k);
        assert_eq!(['Q', 'P', 'A', ';', 'Z', '/', '1'].map(|k| pick(1, k)), [Some(0), Some(0), Some(1), Some(1), Some(2), Some(2), None]);
        assert_eq!(pick(2, ';'), Some(19));
        for keys in ["QW", "QWER"] {
            let (c, wrong) = parse(&format!("[grid]\nsecond = {{ cols = 1, rows = 3, keys = '{keys}' }}"));
            assert!(wrong.len() == 1 && wrong[0].contains("3 cells need 3 keys"), "{wrong:?}");
            assert_eq!(c.levels().len(), 3);
        }
    }

    #[test]
    fn the_defaults_are_complete() {
        let (c, wrong) = parse("");
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!((c.n(N::Speed), c.n(N::OffAfter)), (300.0, 20.0));
        for (i, d) in NUMS.iter().enumerate() {
            assert_eq!(d.n as usize, i, "{} is out of order", d.key);
            assert!(at(&toml::parse(DEFAULT).unwrap(), &format!("{}.{}", d.section, d.key)).is_some(), "{} has no default", d.key);
        }
        let keys = |i: usize| c.grids[i].iter().map(|l| (l.keys.len(), l.cols * l.rows)).collect::<Vec<_>>();
        assert_eq!([keys(0), keys(1), keys(2)], [[(10, 10), (30, 30), (30, 30)], [(30, 30), (18, 9), (30, 30)], [(30, 30), (30, 30), (10, 10)]]);
        assert_eq!((c.which, c.levels()), (0, &c.grids[0][..]));
        assert_eq!(c.start[0], (Trigger::Tap(Mods::named("left-cmd")), Start::Grid));
        for d in &KEYS {
            assert!(at(&toml::parse(DEFAULT).unwrap(), &format!("{}.{}", d.section, d.key)).is_some(), "{} has no default", d.key);
        }
        assert_eq!(c.free_act(38), Some(FreeAct::Down));
        assert_eq!(c.free.iter().filter(|(_, a)| *a == FreeAct::Faster).count(), 3);
        assert_eq!((c.grid_key(53), c.grid_key(49)), (Some(GridAct::Hide), Some(GridAct::Click)));
        assert_eq!(c.colors.len(), 10);
    }

    #[test]
    fn a_short_file_changes_only_what_it_names() {
        let (c, wrong) = parse("[free]\nspeed = 500\n[free.keys]\nfaster = 'e'\nclick = ['space', 'enter']");
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!((c.n(N::Speed), c.n(N::Faster)), (500.0, 3.0));
        assert_eq!(c.free.iter().filter(|(_, a)| *a == FreeAct::Faster).collect::<Vec<_>>(), [&(14, FreeAct::Faster)]);
        assert_eq!((c.free_act(36), c.free_act(1)), (Some(FreeAct::Click), None));
    }

    #[test]
    fn asking_for_effects_counts_more_than_reduce_motion() {
        assert!(!parse("").0.moves && !parse("[look]\nopacity = 0.5").0.moves);
        let c = parse("[look]\neffects = 300").0;
        assert!(c.moves && c.n(N::Effects) == 300.0);
    }

    #[test]
    fn keys_become_others() {
        let c = parse("").0;
        assert!(c.change.is_empty() && c.alone.is_empty() && c.with_fn.is_empty() && c.off.is_empty(), "unless somebody wants it");
        let (c, wrong) = parse(CHANGED);
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(c.change.len(), 3);
        assert_eq!(c.change[0], (keys::usage("caps-lock").unwrap(), keys::usage("left-ctrl").unwrap()));
        assert_eq!((c.alone[0], c.with_fn[0], c.off.len()), ((Mods::named("left-ctrl"), 53), (4, 123), 4));
        assert_eq!(c.only, [("My Keyboard".to_string(), vec![(7 << 32 | 0x29, 7 << 32 | 0x35)])]);
        let (c, wrong) = parse("[keys]\nalone = { right-ctrl = 'f13' }\n[keys.only]\n'My Keyboard' = { a = 'b' }");
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!((c.only[0].0.as_str(), c.alone.len()), ("My Keyboard", 1));
        let (_, wrong) = parse("[keys]\nchange = { capslock = 'esc' }\nwith-fn = { h = 'west' }\nof = 'cmd-m'");
        assert_eq!(wrong, ["keys.of: there is no such setting", "keys.change: 'capslock' does not work here", "keys.with-fn: h: 'west' does not work here"]);
    }

    #[test]
    fn volume_and_brightness_are_macos_s_unless_somebody_wants_them() {
        let c = parse("").0;
        assert!(c.monitor.is_empty() && [N::VolumeStep, N::BrightnessStep].map(|n| c.n(n)) == [6.25; 2]);
        let all = "[monitor.keys]\nvolume-up = ['volume-up', 'ctrl-opt-=']\nvolume-down = 'volume-down'\nmute = 'mute'\nbrightness-up = ['brightness-up', 'f15']\nbrightness-down = 'brightness-down'";
        let (c, wrong) = parse(all);
        assert!(wrong.is_empty(), "{wrong:?}");
        let knob = |t: &str| c.knob(Trigger::parse(t).unwrap());
        assert_eq!((knob("volume-up"), knob("ctrl-opt-="), knob("f15"), knob("mute"), knob("ctrl-=")), (Some(Knob::Louder), Some(Knob::Louder), Some(Knob::Brighter), Some(Knob::Mute), None));
        let shown = |c: &Config, key: &str| KEYS.iter().filter(|d| d.section == "monitor.keys" && d.key == key).flat_map(|d| c.names(d)).collect::<Vec<_>>();
        assert_eq!((shown(&c, "volume-up"), shown(&c, "brightness-down")), (vec!["volume-up".into(), "ctrl-opt-=".into()], vec!["brightness-down".to_string()]));
        // Typed into the window, a key moves over from where it was.
        let d = KEYS.iter().find(|d| d.section == "monitor.keys" && d.key == "mute").unwrap();
        let (changes, note) = keys_to(&c, d, "volume-down f13");
        assert_eq!((changes.len(), note.as_str()), (2, "volume-down was “Quieter”, which has no key now."));
        let (c, wrong) = parse(&changes.iter().fold(all.to_string(), |t, c| with(&t, c)));
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!((c.knob(Trigger::Media(1)), c.knob(Trigger::Media(7))), (Some(Knob::Mute), None));
        // Whatever would leave somebody without a key.
        for (bad, says) in [("a", "typing"), ("shift-a", "typing"), ("left", "typing"), ("esc", "typing"), ("tap left-cmd", "only keys"), ("louder", "not a key")] {
            let (c, wrong) = parse(&format!("[monitor.keys]\nvolume-up = '{bad}'"));
            assert!(wrong.len() == 1 && wrong[0].contains(says) && c.monitor.is_empty(), "{bad}: {wrong:?}");
        }
        for there in ["[start]\ngrid = 'f13'", "[keys]\noff = 'f13'"] {
            assert_eq!(parse(&format!("{there}\n[monitor.keys]\nmute = 'f13'")).1, ["monitor.keys.mute: 'f13' does something else already"]);
        }
        for bad in ["[start]\ngrid = 'volume-up'", "[keys]\noff = 'mute'"] {
            assert!(parse(bad).1[0].contains("works only in [monitor.keys]"));
        }
    }

    #[test]
    fn a_key_does_one_thing() {
        // Moving over by one key means that each takes the default of its neighbor.
        let (c, wrong) = parse("[free.keys]\nleft = 'j'\ndown = 'k'\nup = 'l'\nright = ';'");
        assert!(wrong.is_empty(), "{wrong:?}");
        let acts = [38, 40, 37, 41, 4].map(|k| c.free_act(k));
        assert_eq!(acts, [Some(FreeAct::Left), Some(FreeAct::Down), Some(FreeAct::Up), Some(FreeAct::Right), None]);
        // What had the key has it no more.
        let c = parse("[free.keys]\nleft = 'j'").0;
        assert_eq!((c.free_act(38), c.free.iter().any(|f| f.1 == FreeAct::Down)), (Some(FreeAct::Left), false));
        let c = parse("[start]\nfree = 'tap left-cmd'").0;
        assert_eq!((c.starts(Trigger::Tap(Mods::named("left-cmd"))), c.start.len()), (Some(Start::Free), 2));
        // The same file cannot mean both.
        assert_eq!(parse("[free.keys]\nleft = 'j'\ndown = ['j', 'n']").1, ["free.keys.down: this key is there for 'left' already"]);
        assert_eq!(parse("[grid.keys]\nclick = 'a'").1, ["grid.keys.click: 'a' picks a place already"]);
    }

    #[test]
    fn the_window_shows_keys_as_they_are_typed() {
        let c = parse("[start]\ngrid = ['ctrl-opt-g', 'f19', 'cmd--']").0;
        let names = |key: &str| KEYS.iter().filter(|d| d.key == key).map(|d| c.names(d).join(" ")).collect::<Vec<_>>();
        assert_eq!(names("grid"), ["ctrl-opt-g f19 cmd--"]);
        assert_eq!(names("hints"), ["twice left-cmd"]);
        assert_eq!(names("click"), ["space", "space"]);
        assert_eq!((names("faster"), names("middle-click"), names("wheel-up")), (vec!["s d f".into()], vec![String::new()], vec![",".into()]));
        assert_eq!((names("hold-to-right-click"), names("keys")), (vec!["right-opt".into()], vec!["ASDFGHJKLXCVBN".into()]));
        // And typed again, they are the same.
        for d in &KEYS {
            let (changes, note) = keys_to(&c, d, &c.names(d).join(" "));
            assert_eq!((changes.len(), note.as_str()), (1, ""), "{}", d.key);
            let (new, wrong) = parse(&with("[start]\ngrid = ['ctrl-opt-g', 'f19', 'cmd--']", &changes[0]));
            assert!(wrong.is_empty() && KEYS.iter().all(|k| new.names(k) == c.names(k)), "{}: {wrong:?}", d.key);
        }
    }

    #[test]
    fn typed_keys_go_into_the_file() {
        let to = |c: &Config, section: &str, key: &str, names: &str| keys_to(c, KEYS.iter().find(|d| d.section == section && d.key == key).unwrap(), names);
        let c = parse("").0;
        // The last one wins, and the other keeps its other keys.
        let (changes, note) = to(&c, "free.keys", "left", " D  '");
        assert_eq!(changes, [("free.keys", "left", "['d', \"'\"]".into()), ("free.keys", "faster", "['s', 'f']".into())]);
        assert_eq!(note, "d was “Faster”, which has s f now.");
        let text = changes.iter().fold(DEFAULT.to_string(), |t, c| with(&t, c));
        assert!(text.contains("faster = ['s', 'f']         # the more of them, the faster"), "comments stay in place");
        let (new, wrong) = parse(&text);
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!([2, 39, 1, 4].map(|k| new.free_act(k)), [Some(FreeAct::Left), Some(FreeAct::Left), Some(FreeAct::Faster), None]);
        let (changes, note) = to(&c, "start", "free", "tap left-cmd f13");
        assert_eq!(changes, [("start", "free", "['tap left-cmd', 'f13']".into()), ("start", "grid", "''".into())]);
        assert_eq!(note, "tap left-cmd was “Grid”, which has no key now.");
        assert_eq!(to(&c, "hints", "keys", "asdf jkl").0, [("hints", "keys", "'ASDF JKL'".into())]);
        // Free mode and the grid are never on together, so they may share keys.
        assert_eq!(to(&c, "grid.keys", "click", "enter").0.len(), 1);
    }

    #[test]
    fn mistakes_are_named_and_harmless() {
        let (c, wrong) = parse("[free]\nspeeed = 1\nspeed = 'fast'\n[grid]\nfirst = { cols = 2, rows = 2, keys = 'ABC' }\nnudge = true\n[look]\ndot = 'red'");
        assert_eq!(wrong.len(), 5, "{wrong:?}");
        assert!(wrong[0].contains("free.speeed") && wrong.iter().any(|w| w.contains("4 cells need 4 keys, not 3")));
        assert_eq!(c, parse("").0);
        assert_eq!(parse("[free").1, ["line 1: expected ']'"]);
    }

    #[test]
    fn saving_changes_one_value_and_keeps_the_rest() {
        let d = &NUMS[N::Speed as usize];
        let with = |t: &str, d: &Num, v: f64| with(t, &number(d.n, v));
        let new = with(DEFAULT, d, 450.0);
        assert_eq!(new.lines().count(), DEFAULT.lines().count());
        let changed: Vec<_> = new.lines().zip(DEFAULT.lines()).filter(|(a, b)| a != b).collect();
        assert_eq!(changed, [("speed = 450                 # points per second", "speed = 300                 # points per second")]);
        assert_eq!(parse(&new).0.n(N::Speed), 450.0);
        assert_eq!(with("", d, 1.0), "[free]\nspeed = 1\n");
        assert_eq!(with("[free]\n\n[look]\ntint = 1", d, 0.5), "[free]\nspeed = 0.5\n\n[look]\ntint = 1\n");
        assert_eq!((short(0.30000001), short(12.0), short(0.25)), ("0.3".into(), "12".into(), "0.25".into()));
    }
}
