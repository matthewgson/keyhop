//! Different grids on a made-up screen, to be typed on: which one hits best? Takes the keyboard until Esc. Clicks nothing.
//!   tryout [NUMBERS]          for example `tryout 1 3`; without numbers, all of them
//!   tryout show [NUMBERS]     plays itself on the main display, without the keyboard
//!   tryout slow [NUMBERS]     the same with longer pauses, more to hit and the keys written below
//!   tryout check [show]       the same without a window or the keyboard, with keys that are always right
//!   tryout picture FILE.png NUMBER KEYS
#![allow(dead_code, unused_imports, unused_macros, clashing_extern_declarations)]

#[path = "../src/above.rs"]
mod above;
#[path = "../src/board.rs"]
mod board;
#[path = "../src/config.rs"]
mod config;
#[path = "../src/engine.rs"]
mod engine;
#[path = "../src/ffi.rs"]
mod ffi;
#[path = "../src/focus.rs"]
mod focus;
#[path = "../src/geom.rs"]
mod geom;
#[path = "../src/hints.rs"]
mod hints;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/layer.rs"]
mod layer;
#[path = "../src/overlay.rs"]
mod overlay;
#[path = "../src/toml.rs"]
mod toml;
mod remap {
    pub fn are_off() -> bool {
        false
    }
}

use config::Config;
use engine::{Button, GridView, View};
use ffi::{Canvas, Cf, Id, NIL, msg, name};
use focus::Focus;
use geom::{Point, Rect, pt};
use hints::Mark;
use layer::{Layer, at_once};
use overlay::{Overlay, Window};
use std::cell::RefCell;
use std::collections::VecDeque;

const FULL: &str = "{ cols = 10, rows = 3, keys = 'QWERT YUIOP ASDFG HJKL; ZXCVB NM,./' }";
const STEPS: &str = "{ cols = 1, rows = 9, keys = 'WU EI RO SJ DK FL XM C, V.' }";
const COLUMN: &str = "{ cols = 10, rows = 1, keys = 'ASDFG HJKL;' }";
const ALPHABET: &str = "{ cols = 1, rows = 26, keys = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ' }";
const FINGERS: &str = "{ cols = 1, rows = 30, keys = 'QAZ WSX EDC RFV TGB YHN UJM IK, OL. P;/' }";
const LONG: &str = "{ cols = 1, rows = 30, keys = 'QWERT YUIOP ASDFG HJKL; ZXCVB NM,./' }";

/// Name, how it works, and what each key divides.
const GRIDS: [(&str, &str, &[&str]); 7] = [
    ("Column grid", "Column on the home row, row, place", &[COLUMN, LONG, FULL]),
    ("Steps", "Whole keyboard, then nine steps down, then whole keyboard. Two keys to read at one look", &[FULL, STEPS, FULL]),
    ("Stairs", "Whole keyboard, then all 30 keys as three stairs down, then the home row", &[FULL, LONG, COLUMN]),
    ("Things", "The whole name is on the thing itself, and its first letter says where on the screen", &[]),
    ("Columns, A to Z", "Column on the home row, then the rows from A at the top to Z at the bottom", &[COLUMN, ALPHABET, FULL]),
    ("Columns, finger by finger", "Column on the home row, then each finger has three rows: its upper, home and lower key", &[COLUMN, FINGERS, FULL]),
    ("Block, A to Z", "Whole keyboard, then the lines from A to Z, then the home row", &[FULL, ALPHABET, COLUMN]),
];
const KINDS: [&str; 5] = ["icon", "link", "row", "button", "box"];
/// What to hit with each grid.
const ROUND: [usize; 8] = [3, 0, 1, 2, 4, 1, 0, 2];
const BACK: [f64; 4] = [0.12, 0.13, 0.16, 1.0];
const ORANGE: [f64; 4] = [1.0, 0.6, 0.1, 1.0];
const GREEN: [f64; 4] = [0.3, 0.85, 0.4, 1.0];
const RED: [f64; 4] = [1.0, 0.3, 0.3, 1.0];

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n.max(1)
    }
}

/// Something like an app: a toolbar, a list, text with links, boxes to tick, buttons. In points.
fn scene(w: f64, h: f64) -> Vec<(usize, Rect)> {
    let mut all = vec![];
    for i in 0..((w - 200.0) / 46.0) as usize {
        all.push((0, Rect::new(90.0 + i as f64 * 46.0, 44.0, 28.0, 28.0)));
    }
    for i in 0..((h - 260.0) / 26.0) as usize {
        all.push((2, Rect::new(30.0, 110.0 + i as f64 * 26.0, w * 0.17, 24.0)));
    }
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    for i in 0..((h - 300.0) / 24.0) as usize {
        let x = w * 0.24 + r.below((w * 0.42) as usize) as f64;
        all.push((1, Rect::new(x, 112.0 + i as f64 * 24.0, 50.0 + r.below(70) as f64, 17.0)));
    }
    for i in 0..((h - 420.0) / 32.0) as usize {
        all.push((4, Rect::new(w * 0.77, 114.0 + i as f64 * 32.0, 16.0, 16.0)));
    }
    for i in 0..(w * 0.7 / 120.0) as usize {
        all.push((3, Rect::new(w * 0.24 + i as f64 * 120.0, h - 90.0, 94.0, 30.0)));
    }
    all
}

/// The made-up screen with the thing to hit, under the grid.
struct Stage {
    root: Layer,
    mark: Layer,
    blocks: Layer,
    words: Layer,
    size: (f64, f64),
    font: String,
}
impl Stage {
    fn new(w: f64, h: f64, font: &str) -> Stage {
        let c = Canvas::new(w as usize * 2, h as usize * 2);
        let fill = |r: Rect, ink| c.fill(Rect::new(r.x * 2.0, r.y * 2.0, r.w * 2.0, r.h * 2.0), ink);
        fill(Rect::new(0.0, 0.0, w, h), BACK);
        fill(Rect::new(w * 0.22, 96.0, 1.0, h - 210.0), [1.0, 1.0, 1.0, 0.12]);
        fill(Rect::new(w * 0.75, 96.0, 1.0, h - 210.0), [1.0, 1.0, 1.0, 0.12]);
        for i in 0..((h - 300.0) / 24.0) as usize {
            fill(Rect::new(w * 0.24, 118.0 + i as f64 * 24.0, w * 0.49, 5.0), [1.0, 1.0, 1.0, 0.13]);
        }
        for (kind, r) in scene(w, h) {
            fill(r, if kind == 1 { BACK } else { [1.0, 1.0, 1.0, 0.14] });
            match kind {
                1 => fill(Rect::new(r.x, r.y + 5.0, r.w, 7.0), [0.45, 0.65, 0.95, 0.9]),
                2 => fill(Rect::new(r.x + 10.0, r.y + 9.0, r.w * 0.5, 6.0), [1.0, 1.0, 1.0, 0.35]),
                4 => fill(Rect::new(r.x + 28.0, r.y + 5.0, w * 0.12, 6.0), [1.0, 1.0, 1.0, 0.3]),
                _ => {}
            }
        }
        let (root, mark, words) = (Layer::new(), Layer::new(), Layer::new());
        let floor = Layer::new();
        floor.picture(&c.picture(), 2.0);
        [&root, &floor].iter().for_each(|l| l.frame(Rect::new(0.0, 0.0, w, h)));
        // The blocks that the first letters of things stand for.
        let blocks = Layer::new();
        let c = Canvas::new(w as usize * 2, h as usize * 2);
        for (i, k) in config(&[FULL, LONG, COLUMN]).levels()[0].keys.iter().enumerate() {
            let r = Rect::new(0.0, 0.0, w * 2.0, h * 2.0).cell(10, 3, i);
            c.fill(Rect::new(r.x, r.y, 2.0, r.h), [1.0, 1.0, 1.0, 0.3]);
            c.fill(Rect::new(r.x, r.y, r.w, 2.0), [1.0, 1.0, 1.0, 0.3]);
            c.letter(&k.0.to_string(), font, 300.0, r.center(), [1.0, 1.0, 1.0, 0.09], 0.0);
        }
        blocks.picture(&c.picture(), 2.0);
        blocks.frame(Rect::new(0.0, 0.0, w, h));
        blocks.hidden(true);
        [&floor, &blocks, &mark, &words].iter().for_each(|l| root.add(l));
        mark.round(3.0);
        Stage { root, mark, blocks, words, size: (w, h), font: font.to_string() }
    }
    fn mark(&self, at: Option<Rect>, ink: [f64; 4]) {
        self.mark.hidden(at.is_none());
        if let Some(r) = at {
            self.mark.fill(ink);
            self.mark.glow(14.0, ink);
            self.mark.frame(Rect::new(r.x, self.size.1 - r.y - r.h, r.w, r.h));
        }
    }
    /// Move the words to the lower edge.
    fn low(&self) {
        self.words.frame(Rect::new(self.size.0 / 2.0 - 450.0, 6.0, 900.0, 76.0));
    }
    /// Lines of text: small at the lower edge, or a card in the middle.
    fn say(&self, lines: &[String], card: bool) {
        let (size, step) = if card { (26.0, 46.0) } else { (17.0, 26.0) };
        let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
        // A single line has one width, so that it does not jump while it grows.
        let wide = if card && lines.len() == 1 { 900.0 } else { longest * size * 0.62 + 60.0 };
        let (w, h) = (wide.min(self.size.0), lines.len() as f64 * step + 30.0);
        let c = Canvas::new((w * 2.0) as usize, (h * 2.0) as usize);
        c.fill(Rect::new(0.0, 0.0, w * 2.0, h * 2.0), [0.05, 0.06, 0.08, 0.95]);
        for (i, l) in lines.iter().enumerate() {
            let ink = if card && i == 0 { ORANGE } else { [1.0, 1.0, 1.0, 0.92] };
            c.letter(l, &self.font, size * 2.0, pt(w, (15.0 + step * (i as f64 + 0.5)) * 2.0), ink, 0.0);
        }
        self.words.picture(&c.picture(), 2.0);
        let y = if card { (self.size.1 - h) / 2.0 } else { 6.0 };
        self.words.frame(Rect::new((self.size.0 - w) / 2.0, y, w, h));
    }
}

thread_local! {
    static KEYS: RefCell<VecDeque<u16>> = const { RefCell::new(VecDeque::new()) };
}
extern "C" fn heard(_: Id, e: Id) -> Id {
    if msg!(u64; e, c"type") == u64::from(ffi::KEY_DOWN) && !msg!(bool; e, c"isARepeat") {
        KEYS.with(|k| k.borrow_mut().push_back(msg!(u16; e, c"keyCode")));
    }
    NIL
}
/// Let macOS hand out what has happened, for `secs`, or until there is a key.
fn wait(secs: f64, for_key: bool) -> Option<u16> {
    let end = ffi::now() + secs;
    loop {
        if let Some(k) = KEYS.with(|k| k.borrow_mut().pop_front()).filter(|_| for_key) {
            return Some(k);
        }
        let left = end - ffi::now();
        if left <= 0.0 {
            return None;
        }
        ffi::pooled(|| {
            let until = msg!(Id; ffi::class(c"NSDate"), c"dateWithTimeIntervalSinceNow:", f64 = left.min(0.05));
            let e = msg!(Id; ffi::app(), c"nextEventMatchingMask:untilDate:inMode:dequeue:", u64 = u64::MAX, Id = until, Id = name!("kCFRunLoopDefaultMode"), bool = true);
            if !e.is_null() {
                msg!((); ffi::app(), c"sendEvent:", Id = e);
            }
        });
    }
}

const ESC: u16 = 53;
const TAB: u16 = 48;
const RETURN: u16 = 36;
const SPACE: u16 = 49;
const BACKSPACE: u16 = 51;

fn config(levels: &[&str]) -> Config {
    let own = std::fs::read_to_string(config::path()).unwrap_or_default();
    let own = own.split("\n[grid]").next().unwrap_or_default().to_string();
    let names = ["first", "second", "third", "fourth"];
    let grid: Vec<String> = names.iter().zip(levels).map(|(n, l)| format!("{n} = {l}")).collect();
    let look = if own.contains("[look]") { "" } else { "[look]\neffects = 160\n" };
    let (cfg, wrong) = config::parse(&format!("{own}\n{look}[grid]\n{}\n", grid.join("\n")));
    assert!(wrong.is_empty(), "{wrong:?}");
    cfg
}
fn setup(g: usize) -> Config {
    let levels = GRIDS[g].2;
    let mut cfg = config(if levels.is_empty() { &[FULL, LONG, COLUMN] } else { levels });
    if levels.is_empty() {
        cfg.hint_keys = cfg.levels()[0].keys.clone();
    }
    cfg
}

/// Names for things: the block they are in, as on the keyboard, then a key near the place they have in it.
fn names(all: Rect, things: &[(usize, Rect)]) -> Vec<Mark> {
    let mut marks = vec![];
    for block in 0..30 {
        let b = all.cell(10, 3, block);
        let mut free = [true; 30];
        let mut left: Vec<Point> = vec![];
        for row in 0..3 {
            let mut here: Vec<Point> = things.iter().map(|t| t.1.center()).filter(|p| b.cell(1, 3, row).contains(*p)).collect();
            // What stands in one column goes down from finger to finger.
            here.sort_by(|a, b| ((a.x / 12.0).round(), a.y).partial_cmp(&((b.x / 12.0).round(), b.y)).expect("numbers"));
            left.extend(here.drain(here.len().min(10)..));
            let n = here.len();
            let mut at = 0;
            for (i, p) in here.into_iter().enumerate() {
                let col = (((p.x - b.x) / b.w * 10.0) as usize).max(at).min(10 - (n - i));
                at = col + 1;
                free[row * 10 + col] = false;
                marks.push(Mark { at: p, opens: false, label: vec![block, row * 10 + col] });
            }
        }
        for (p, k) in left.into_iter().zip((0..30).filter(|k| free[*k])) {
            marks.push(Mark { at: p, opens: false, label: vec![block, k] });
        }
    }
    marks
}

fn region(cfg: &Config, all: Rect, path: &[usize]) -> Rect {
    path.iter().zip(cfg.levels()).fold(all, |r, (i, l)| r.cell(l.cols, l.rows, *i))
}
/// The key that leads on to `p`.
fn right_key(cfg: &Config, all: Rect, path: &[usize], p: Point) -> u16 {
    let (r, l) = (region(cfg, all, path), &cfg.levels()[path.len()]);
    let cell = (0..l.cols * l.rows).find(|i| r.cell(l.cols, l.rows, *i).contains(p)).expect("on the screen");
    l.keys[cell * l.each()].1
}

#[derive(Default)]
struct Score {
    hits: usize,
    tries: usize,
    keys: usize,
    secs: Vec<f64>,
}
impl Score {
    fn line(&self, name: &str) -> String {
        let mut s = self.secs.clone();
        s.sort_by(f64::total_cmp);
        let mid = s.get(s.len() / 2).copied().unwrap_or(0.0);
        format!("{name:<28} {:>2} of {:<2} hit   {:.1} keys   {mid:.1} s each", self.hits, self.tries, self.keys as f64 / self.tries.max(1) as f64)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Typed,
    Shown,
    Slow,
    Checked,
}

fn run(which: &[usize], mode: Mode, few: bool) {
    let (check, slow) = (mode == Mode::Checked, mode == Mode::Slow);
    let shown = slow || mode == Mode::Shown;
    let pause = if slow { 2.0 } else { 1.0 };
    let (frame, scale) = ffi::screens()[0];
    let all = Rect::new(0.0, 0.0, frame.w, frame.h);
    let things = scene(frame.w, frame.h);
    let first = config(GRIDS[0].2);
    let stage = Stage::new(frame.w, frame.h, &first.font);
    let window = (!check).then(|| Window::new(frame, &stage.root));
    let mut focus = (mode == Mode::Typed).then(|| Focus::new(heard));
    window.iter().for_each(|w| w.show(true));
    if let Some(f) = &mut focus {
        f.take();
        wait(0.2, false);
        if !f.has() {
            println!("The try-out could not get the keyboard. Nothing was changed.");
            return;
        }
    }
    // Without the keyboard, or left alone, it must not stay in the way.
    let next = |focus: &Option<Focus>| -> u16 {
        let since = ffi::now();
        loop {
            if let Some(k) = wait(0.5, true) {
                return k;
            }
            if focus.as_ref().is_none_or(|f| !f.has()) || ffi::now() - since > 90.0 {
                return ESC;
            }
        }
    };
    let mut scores: Vec<(usize, Score)> = vec![];
    'grids: for (n, &g) in which.iter().enumerate() {
        let (name, how, levels) = GRIDS[g];
        let cfg = setup(g);
        let marks = names(frame, &things);
        let many = if levels.is_empty() { 2 } else { levels.len() };
        let mut o = (!check).then(|| Overlay::new(&cfg, &[(frame, scale)]));
        at_once(|| {
            stage.mark(None, ORANGE);
            stage.blocks.hidden(!levels.is_empty());
            stage.say(&[format!("{} of {}: {name}", n + 1, which.len()), how.into(), format!("{many} keys, the last one clicks. Hit what is orange."), "Space clicks the middle of what you have so far, Backspace goes a step back.".into(), "Return: start    Tab: skip    Esc: leave".into()], true);
        });
        if shown {
            wait(3.0, false);
        } else if !check {
            loop {
                match next(&focus) {
                    ESC => break 'grids,
                    TAB => continue 'grids,
                    RETURN | SPACE => break,
                    _ => {}
                }
            }
        }
        let mut score = Score::default();
        let mut r = Rng(0x1234_5678_9ABC_DEF1 ^ ((g as u64 + 1) << 40));
        // An icon, a link and a row are enough to see how it goes.
        for (i, kind) in ROUND.iter().enumerate().filter(|(i, _)| !few || if slow { *i < 6 } else { (1..4).contains(i) }) {
            let some: Vec<Rect> = things.iter().filter(|t| t.0 == *kind).map(|t| t.1).collect();
            let target = some[r.below(some.len())];
            at_once(|| {
                stage.mark(Some(target), ORANGE);
                stage.say(&[format!("{name}   {} of {}   Tab: next grid   Esc: leave", i + 1, ROUND.len())], false);
            });
            let mut path: Vec<usize> = vec![];
            let started = ffi::now();
            let mut keys = 0;
            let right = marks.iter().find(|m| target.contains(m.at)).filter(|_| levels.is_empty());
            let at = loop {
                if let Some(right) = right {
                    // Names on the things themselves, instead of a grid.
                    if let Some(o) = &mut o {
                        o.show(&cfg, View { hints: Some((1, path.clone())), ..View::default() }, &marks, frame.center());
                    }
                    if let Some(m) = marks.iter().find(|m| m.label == path) {
                        break pt(m.at.x - frame.x, m.at.y - frame.y);
                    }
                    if slow {
                        let typed: Vec<String> = path.iter().map(|k| cfg.hint_keys[*k].0.to_string()).collect();
                        at_once(|| stage.say(&[format!("{name}, {} of 6     typed:  {}", i + 1, typed.join("  "))], true));
                        at_once(|| stage.low());
                    }
                    if shown {
                        wait(if path.is_empty() { 0.9 } else { 0.65 } * pause, false);
                    }
                    match if mode == Mode::Typed { next(&focus) } else { cfg.hint_keys[right.label[path.len()]].1 } {
                        ESC => break 'grids,
                        BACKSPACE => drop(path.pop()),
                        k => {
                            let more = cfg.hint_keys.iter().position(|x| x.1 == k).map(|k| [&path[..], &[k]].concat());
                            if let Some(p) = more.filter(|p| marks.iter().any(|m| m.label.starts_with(p))) {
                                keys += 1;
                                path = p;
                            }
                        }
                    }
                    continue;
                }
                let aim = (!path.is_empty()).then(|| region(&cfg, frame, &path).center());
                if let Some(o) = &mut o {
                    o.show(&cfg, View { grid: Some(GridView { screen: 0, path: path.clone(), aim }), ..View::default() }, &[], frame.center());
                }
                if path.len() == cfg.levels().len() {
                    break region(&cfg, all, &path).center();
                }
                if slow {
                    let typed = path.iter().zip(cfg.levels()).enumerate().map(|(n, (c, l))| {
                        // Of two keys, the one for the other hand, as it is written on the box.
                        let other = n == 1 && l.each() == 2 && path[0] % cfg.levels()[0].cols * 2 < cfg.levels()[0].cols;
                        l.keys[c * l.each() + usize::from(other)].0.to_string()
                    });
                    let typed: Vec<String> = typed.collect();
                    at_once(|| stage.say(&[format!("{name}, {} of 6     typed:  {}", i + 1, typed.join("  "))], true));
                    at_once(|| stage.low());
                }
                if shown {
                    wait(if path.is_empty() { 0.9 } else { 0.65 } * pause, false);
                }
                let key = if mode == Mode::Typed { next(&focus) } else { right_key(&cfg, all, &path, target.center()) };
                match key {
                    ESC => break 'grids,
                    TAB => {
                        if let Some(o) = &mut o {
                            o.show(&cfg, View::default(), &[], frame.center());
                        }
                        if score.tries > 0 {
                            scores.push((g, score));
                        }
                        continue 'grids;
                    }
                    BACKSPACE => drop(path.pop()),
                    SPACE if !path.is_empty() => {
                        keys += 1;
                        break region(&cfg, all, &path).center();
                    }
                    k => {
                        if let Some(c) = cfg.levels()[path.len()].pick(|x| x.1 == k) {
                            keys += 1;
                            path.push(c);
                        }
                    }
                }
            };
            let hit = target.contains(at);
            if !hit {
                let off = |p: f64, from: f64, to: f64| (from - p).max(p - to).max(0.0);
                println!("{name}: missed a {} ({:.0} x {:.0}) by {:.1} points", KINDS[*kind], target.w, target.h, off(at.x, target.x, target.right()).max(off(at.y, target.y, target.bottom())));
            }
            score.tries += 1;
            score.hits += usize::from(hit);
            score.keys += keys;
            score.secs.push(ffi::now() - started);
            at_once(|| stage.mark(Some(target), if hit { GREEN } else { RED }));
            if let Some(o) = &mut o {
                o.show(&cfg, View::default(), &[], frame.center());
                o.hit(&cfg, pt(frame.x + at.x, frame.y + at.y), Button::Left);
                wait(if shown { pause } else { 0.6 }, false);
                o.hit_over();
            }
        }
        scores.push((g, score));
    }
    let lines: Vec<String> = scores.iter().map(|(g, s)| s.line(GRIDS[*g].0)).collect();
    lines.iter().for_each(|l| println!("{l}"));
    if mode == Mode::Typed && !lines.is_empty() && focus.as_ref().is_some_and(Focus::has) {
        let card: Vec<String> = [vec!["Your results".to_string()], lines, vec!["Return or Esc: close".into()]].concat();
        at_once(|| {
            stage.mark(None, ORANGE);
            stage.say(&card, true);
        });
        while !matches!(next(&focus), ESC | RETURN | SPACE) {}
    }
    window.iter().for_each(|w| w.show(false));
    if let Some(f) = &mut focus {
        f.give_back();
    }
}

/// Go from grid to grid with real windows, hardly to be seen, and say how long it takes and what is on the screen.
fn switch() {
    let (mut cfg, _) = config::parse("[look]\nopacity = 0.1\neffects = 160");
    let mut screens = ffi::screens();
    screens.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let me = std::process::id() as i32;
    let mut o = Overlay::new(&cfg, &screens);
    let grid = |path: &[usize]| View { grid: Some(GridView { screen: 0, path: path.to_vec(), aim: None }), ..View::default() };
    for (which, view) in [(0, grid(&[])), (0, grid(&[3])), (1, grid(&[])), (1, grid(&[4])), (2, grid(&[])), (0, grid(&[])), (0, View::default())] {
        cfg.which = which;
        let t = ffi::now();
        o.show(&cfg, view.clone(), &[], Point::default());
        let took = (ffi::now() - t) * 1000.0;
        wait(0.1, false);
        let mine = ffi::windows().iter().filter(|w| w.0 == me).count();
        println!("{} {:?}: {took:.1} ms, {mine} window(s)", config::GRIDS[which].0, view.grid.map(|g| g.path));
    }
}

/// Whether keys that macOS hands to this program are heard. Posted only to itself; no window is shown.
fn hears() -> bool {
    let _focus = Focus::new(heard);
    for code in [38u16, 53] {
        let k = ffi::cfstr("j");
        let e = msg!(Id; ffi::class(c"NSEvent"), c"keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:",
            u64 = u64::from(ffi::KEY_DOWN), Point = Point::default(), u64 = 0, f64 = 0.0, i64 = 0, Id = NIL, Id = k.id(), Id = k.id(), bool = false, u16 = code);
        msg!((); ffi::app(), c"postEvent:atStart:", Id = e, bool = false);
    }
    (wait(1.0, true), wait(1.0, true)) == (Some(38), Some(53)) && wait(0.1, true).is_none()
}

fn picture(file: &str, g: usize, keys: &str) {
    let (frame, scale) = ffi::screens()[0];
    let (name, how, levels) = GRIDS[g];
    let cfg = setup(g);
    let stage = Stage::new(frame.w, frame.h, &cfg.font);
    if levels.is_empty() {
        let c = Canvas::new((frame.w * scale) as usize, (frame.h * scale) as usize);
        let marks = names(frame, &scene(frame.w, frame.h));
        let typed: Vec<usize> = keys.trim_matches('-').chars().filter_map(|c| cfg.hint_keys.iter().position(|k| k.0 == c)).collect();
        let mut l = overlay::Labels::new(&cfg, scale);
        at_once(|| {
            stage.blocks.hidden(false);
            stage.mark(Some(scene(frame.w, frame.h).into_iter().filter(|t| t.0 == 1).nth(12).expect("a link").1), ORANGE);
            l.fill(&cfg, frame, &marks);
            l.typed(&marks, &typed);
        });
        c.layers(stage.root.0.id(), scale);
        c.layers(l.root().0.id(), scale);
        assert!(ffi::save_png(&c.picture(), file));
        return;
    }
    let target = scene(frame.w, frame.h).into_iter().filter(|t| t.0 == 1).nth(12).expect("a link").1;
    // "-" is the grid before the first key.
    let path: Vec<usize> = keys.trim_matches('-').chars().zip(cfg.levels()).map(|(c, l)| l.pick(|k| k.0 == c).expect("a key")).collect();
    let c = Canvas::new((frame.w * scale) as usize, (frame.h * scale) as usize);
    at_once(|| {
        if keys.is_empty() {
            stage.say(&[format!("{} of {}: {name}", g + 1, GRIDS.len()), how.into(), "Return: start    Tab: skip    Esc: leave".into()], true);
        } else {
            stage.say(&[format!("{name}   3 of 8   Esc: leave")], false);
        }
        stage.mark(Some(target), ORANGE);
    });
    c.layers(stage.root.0.id(), scale);
    let b = board::Board::new(&cfg, frame, scale);
    if !keys.is_empty() {
        at_once(|| b.go(&cfg, &path, (!path.is_empty()).then(|| region(&cfg, frame, &path).center()), None));
        c.layers(b.root().0.id(), scale);
    }
    assert!(ffi::save_png(&c.picture(), file));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    msg!(bool; ffi::app(), c"setActivationPolicy:", i64 = 2);
    msg!((); ffi::app(), c"finishLaunching");
    let number = |a: &String| a.parse::<usize>().ok().filter(|n| (1..=GRIDS.len()).contains(n)).map(|n| n - 1);
    ffi::pooled(|| match &args[..] {
        [a] if a == "switch" => switch(),
        [a] if a == "hears" => println!("keys are heard: {}", hears()),
        [a, rest @ ..] if a == "check" => run(&(0..GRIDS.len()).collect::<Vec<_>>(), Mode::Checked, !rest.is_empty()),
        [a, file, n, rest @ ..] if a == "picture" => picture(file, number(n).expect("a number from 1"), rest.first().map_or("", String::as_str)),
        some => {
            let mut which: Vec<usize> = some.iter().filter_map(number).collect();
            if which.is_empty() {
                which = (0..GRIDS.len()).collect();
            }
            let mode = some.first().map_or(Mode::Typed, |a| match &a[..] {
                "show" => Mode::Shown,
                "slow" => Mode::Slow,
                _ => Mode::Typed,
            });
            run(&which, mode, mode != Mode::Typed);
        }
    });
}
