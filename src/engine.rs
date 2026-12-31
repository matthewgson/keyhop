//! What every key means. Pure: keys and the time go in, mouse actions come out, and `view` says what
//! should be on screen. Times are seconds on any clock that only goes forward.

use crate::config::{Config, FreeAct, GridAct, N, Start};
use crate::geom::{Point, Rect, pt, travel};
use crate::hints::{self, Mark, Target};
use crate::keys::{Mods, Trigger, is_function_key, own_flags};
use std::collections::VecDeque;

/// How far the first step of free mode goes, in seconds. The other steps follow the display.
const STEP: f64 = 1.0 / 120.0;
/// `smooth` is the share of the way to the wanted speed that is covered in this time.
const EASE: f64 = 1.0 / 60.0;
/// Time an app gets to notice the pointer before the button goes down, and between down and up.
const SETTLE: f64 = 0.008;
const PRESS: f64 = 0.02;
/// Movement follows the display, but does not wait for it longer than this.
const WAIT: f64 = 0.022;
/// A mouse or trackpad that has not moved the pointer for this long is at rest.
const LED: f64 = 0.3;
/// Longest press of a modifier that still makes it the key from `keys.alone`.
const ALONE: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Move { to: Point, flags: u64 },
    /// Move with a button down.
    Drag { to: Point, button: Button, flags: u64 },
    Press { at: Point, button: Button, clicks: u32, flags: u64 },
    Release { at: Point, button: Button, clicks: u32, flags: u64 },
    /// Whole points; positive is up and left.
    Scroll { x: i32, y: i32, flags: u64 },
    /// Press a key and let go of it.
    Key { code: u16, flags: u64 },
    /// Let go of a key that an app got in place of another, whose own release will not come.
    KeyUp { code: u16, flags: u64 },
    /// Find out what can be clicked, and answer with `targets` and this number.
    Look(u32),
    /// Nothing there.
    Beep,
}

/// What should be on screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub grid: Option<GridView>,
    /// Which `marks` are up, and how much of a label has been typed.
    pub hints: Option<(u32, Vec<usize>)>,
    pub free: bool,
    /// A button is held in free mode.
    pub down: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct GridView {
    pub screen: usize,
    /// The cells picked so far, one per level.
    pub path: Vec<usize>,
    /// The middle of what has been picked.
    pub aim: Option<Point>,
}

struct Grid {
    screen: usize,
    path: Vec<usize>,
}

struct Hints {
    /// The number of the last `Act::Look`; answers to earlier ones come too late.
    ask: u32,
    since: f64,
    /// `None` until the answer is there.
    marks: Option<Vec<Mark>>,
    typed: Vec<usize>,
    /// Modifiers still down from the shortcut that started this. They mean nothing until let go of.
    old: Mods,
}

struct Free {
    /// Keys that are down and move, scroll or change the speed.
    down: Vec<u16>,
    speed: Point,
    wheel: Point,
    /// Scrolling not yet sent, because only whole points can be.
    rest: Point,
    /// Time of the last step while something moves.
    moving: Option<f64>,
    /// When a mouse or trackpad last moved the pointer.
    led: Option<f64>,
    /// The last time that anything was done.
    used: f64,
    /// The button that is down, its key, and which click in a row it is.
    button: Option<(Button, u16, u32)>,
    last: Option<(Button, u32, f64, Point)>,
}

/// A key whose press was kept from the apps, so its repeats and its release must be too.
struct Eaten {
    code: u16,
    at: f64,
    /// Whether macOS has reported it as down since.
    seen: bool,
}

/// A key that is down as another one.
struct Swapped {
    code: u16,
    to: u16,
    at: f64,
    /// Whether an app got it. `key`, which always comes next, finds out.
    passed: Option<bool>,
}

pub struct Engine {
    pub cfg: Config,
    /// From left to right.
    screens: Vec<Rect>,
    pointer: Point,
    mods: Mods,
    /// A modifier that went down alone, when, and the count of everything else that had happened then.
    armed: Option<(Mods, f64, u64)>,
    /// The last tap, in the same way: the next may make it a double one.
    tapped: Option<(Mods, f64, u64)>,
    /// A tap that waits because a second one would mean something else: which, until when, and that count.
    waiting: Option<(Mods, f64, u64)>,
    /// The same as `armed` for one that is a key when alone. Here others may be down, as in Cmd-Esc.
    alone: Option<(Mods, f64, u64)>,
    /// Another program (Karabiner) already does what `[keys]` says.
    pub spare: bool,
    swapped: Vec<Swapped>,
    grid: Option<Grid>,
    hints: Option<Hints>,
    asked: u32,
    /// The last key of a label that clicked something which opens, where that is, and until when the same key
    /// clicks again.
    twice: Option<(u16, Point, f64)>,
    free: Option<Free>,
    eaten: Vec<Eaten>,
    queue: VecDeque<(f64, Act)>,
    out: Vec<Act>,
    secure: bool,
    /// The click of the grid that is on its way, and the one that has just happened.
    aimed: Option<(Point, Button)>,
    hit: Option<(Point, Button)>,
}

impl Engine {
    pub fn new(cfg: Config, screens: Vec<Rect>) -> Engine {
        let mut e = Engine {
            cfg,
            screens: vec![],
            pointer: Point::default(),
            mods: Mods::NONE,
            armed: None,
            tapped: None,
            waiting: None,
            alone: None,
            spare: false,
            swapped: vec![],
            grid: None,
            hints: None,
            asked: 0,
            twice: None,
            free: None,
            eaten: vec![],
            queue: VecDeque::new(),
            out: vec![],
            secure: false,
            aimed: None,
            hit: None,
        };
        e.set_screens(screens);
        e
    }

    pub fn set_screens(&mut self, mut s: Vec<Rect>) {
        s.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        self.screens = s;
        self.grid = None;
        self.hints = None;
    }
    pub fn screens(&self) -> &[Rect] {
        &self.screens
    }

    /// Where the pointer really is. Ignored while Keyhop moves it: its own count is finer and never late.
    pub fn pointer_is(&mut self, now: f64, p: Point) {
        if self.queue.is_empty() && self.free.as_ref().is_none_or(|f| f.moving.is_none()) {
            if let Some(f) = self.free.as_mut().filter(|_| p != self.pointer) {
                f.led = Some(now);
            }
            self.pointer = p;
        }
    }
    pub fn pointer(&self) -> Point {
        self.pointer
    }
    /// The actions to carry out now.
    pub fn take(&mut self) -> Vec<Act> {
        std::mem::take(&mut self.out)
    }
    pub fn modifiers(&self) -> Mods {
        self.mods
    }
    /// The grid, hints or free mode are on.
    pub fn active(&self) -> bool {
        self.grid.is_some() || self.hints.is_some() || self.free.is_some()
    }
    /// A click is on its way.
    pub fn clicking(&self) -> bool {
        self.queue.iter().any(|(_, a)| matches!(a, Act::Press { .. }))
    }
    /// On, or a key of it is still down. Its repeats must not end up in a password.
    pub fn holding(&self) -> bool {
        self.active() || self.eaten.iter().any(|e| e.seen)
    }
    /// A key that it took is down.
    pub fn has_key(&self) -> bool {
        !self.eaten.is_empty()
    }
    pub fn wants_keys(&self) -> bool {
        self.active() || self.listening_for_tap() || self.twice.is_some() || !self.eaten.is_empty() || !self.swapped.is_empty() || self.with_fn()
    }
    /// Something of free mode is moving, or the ring after a pointer that a hand moves. Then `frame` should come with
    /// every picture of the display.
    pub fn moving(&self, now: f64) -> bool {
        self.free.as_ref().is_some_and(|f| f.moving.is_some() || f.led.is_some_and(|t| now - t < LED))
    }
    /// A modifier is down that may turn out to be a tap, or was one and waits.
    pub fn listening_for_tap(&self) -> bool {
        self.armed.is_some() || self.alone.is_some() || self.waiting.is_some()
    }
    pub fn tap_waits(&self) -> bool {
        self.waiting.is_some()
    }
    /// A tap that waits is none if something else has happened since: Cmd came up a little before Space did.
    pub fn others_are(&mut self, others: u64) {
        if self.waiting.is_some_and(|w| w.2 != others) {
            self.not_a_tap();
        }
    }

    // --- Modifiers --------------------------------------------------------------------------

    /// A modifier key went down or up. `others` counts all other keys, clicks and scrolling so far.
    pub fn modifier(&mut self, now: f64, key: Mods, down: bool, all: Mods, others: u64) {
        self.mods = all;
        if let Some(h) = &mut self.hints {
            h.old = h.old.only(all);
        }
        let (armed, alone, tapped) = (self.armed.take(), self.alone.take(), self.tapped.take());
        self.waiting = None;
        let becomes = self.cfg.alone.iter().find(|(m, _)| *m == key && !self.spare).map(|(_, c)| *c);
        if down {
            self.alone = becomes.map(|_| (key, now, others));
            // Alone: Shift or Fn held for something else does not make the next one a tap.
            if all.without(key).empty() {
                let again = tapped.is_some_and(|(k, at, n)| k == key && n == others && now - at <= self.cfg.secs(N::Twice));
                if !(again && self.start(now, Trigger::Twice(key))) {
                    // Not for the others: nobody has to listen to what is typed with Shift.
                    self.armed = self.tap_means_something(key).then_some((key, now, others));
                } else if let Some(h) = &mut self.hints {
                    h.old = Mods::default(); // Cmd-C right after a tap is still Cmd-C.
                }
            }
        } else if let Some(code) = becomes.filter(|_| alone.is_some_and(|(k, at, n)| k == key && n == others && now - at <= ALONE)) {
            self.send(now, code);
        } else if armed.is_some_and(|(k, at, n)| k == key && n == others && now - at <= self.cfg.secs(N::Tap)) {
            self.tap(now, key, others);
            self.tapped = Some((key, now, others));
        }
        self.flush(now);
    }

    /// What macOS says about the modifiers when a release may have got lost. A stale Fn would turn letters into arrows.
    pub fn modifiers_now(&mut self, flags: u64) {
        let still = self.mods.still(flags);
        if still != self.mods {
            self.mods = still;
            self.not_a_tap();
        }
    }

    /// Something else happened while a modifier was down.
    pub fn not_a_tap(&mut self) {
        (self.armed, self.alone, self.tapped, self.waiting) = (None, None, None, None);
    }

    /// Press a key for the user: for Keyhop itself if it means something here, or else for the app.
    fn send(&mut self, now: f64, code: u16) {
        if self.active() && self.key(now, code, true, false) {
            self.key(now, code, false, false);
        } else {
            self.out.push(Act::Key { code, flags: self.mods.flags() | own_flags(code) });
        }
    }

    /// Fn is down, and turns some keys into others.
    pub fn with_fn(&self) -> bool {
        self.mods.has(Mods::FN) && !self.cfg.with_fn.is_empty()
    }

    /// What a key is instead, because Fn was down when it was pressed.
    pub fn swap(&mut self, now: f64, code: u16, down: bool, repeat: bool) -> Option<u16> {
        if down {
            // Of several keys that are down, only the last one repeats, whether or not it is a changed one.
            self.swapped.iter_mut().for_each(|s| s.at = now);
        }
        if down && !repeat {
            self.let_go_of_swapped(|s| s.code == code); // Its release got lost.
            if self.with_fn() {
                let to = self.cfg.with_fn.iter().find(|k| k.0 == code)?.1;
                self.swapped.push(Swapped { code, to, at: now, passed: None });
            }
        }
        let to = self.swapped.iter().find(|s| s.code == code)?.to;
        if !down {
            self.swapped.retain(|s| s.code != code);
        }
        Some(to)
    }

    /// Forget these changed keys. An app that got one must also get its release, or it would stay down there for good.
    fn let_go_of_swapped(&mut self, which: impl Fn(&Swapped) -> bool) {
        let (gone, kept) = std::mem::take(&mut self.swapped).into_iter().partition(|s| which(s));
        self.swapped = kept;
        let gone: Vec<Swapped> = gone;
        for s in gone.iter().filter(|s| s.passed == Some(true)) {
            self.out.push(Act::KeyUp { code: s.to, flags: self.mods.flags() | own_flags(s.to) });
        }
    }

    /// The same key by way of a hot key, in a password field: it only says that it was pressed.
    pub fn press_with_fn(&mut self, now: f64, code: u16) {
        if let Some((_, to)) = self.cfg.with_fn.iter().find(|k| k.0 == code).copied() {
            self.send(now, to);
        }
    }

    fn tap(&mut self, now: f64, m: Mods, others: u64) {
        let t = Trigger::Tap(m);
        if self.grid.is_some()
            && let Some(a) = self.cfg.grid.iter().find(|(x, _)| *x == t).map(|(_, a)| *a)
        {
            return self.grid_act(now, a);
        }
        // What is open goes away at once.
        if self.grid.is_none() && self.hints.is_none() && self.may_be_two(m) {
            self.waiting = Some((m, now + self.cfg.secs(N::Twice), others));
        } else {
            self.start(now, t);
        }
    }

    fn tap_means_something(&self, m: Mods) -> bool {
        let t = Trigger::Tap(m);
        self.cfg.starts(t).is_some() || self.cfg.starts(Trigger::Twice(m)).is_some() || self.grid.is_some() && self.cfg.grid.iter().any(|(x, _)| *x == t)
    }

    /// Whether one tap of this modifier means something, and two mean something else.
    fn may_be_two(&self, m: Mods) -> bool {
        self.cfg.starts(Trigger::Tap(m)).is_some() && self.cfg.starts(Trigger::Twice(m)).is_some()
    }

    /// Something from `[start]`. Returns whether it was one.
    pub fn start(&mut self, now: f64, t: Trigger) -> bool {
        self.not_a_tap();
        match self.cfg.starts(t) {
            Some(Start::Grid) => self.toggle_grid(),
            Some(Start::Free) => self.toggle_free(now),
            Some(Start::Hints) => self.toggle_hints(now),
            None => return false,
        }
        true
    }

    /// Whether this key, with the modifiers now down, is one from `[start]`.
    fn starts(&self, code: u16) -> bool {
        self.cfg.starts(Trigger::Key { code, mods: self.mods.carbon() }).is_some()
    }

    // --- Keys -------------------------------------------------------------------------------

    /// A key went down or up. Returns whether to keep it from the app.
    pub fn key(&mut self, now: f64, code: u16, down: bool, repeat: bool) -> bool {
        if down {
            self.not_a_tap(); // The release may be that of a letter typed before.
        }
        let known = self.eaten.iter().position(|e| e.code == code);
        let took = if !down {
            let Some(i) = known else { return false };
            self.eaten.remove(i);
            self.key_up(code);
            true
        } else if repeat {
            // A repeat of a key that went down before Keyhop listened belongs to the app.
            let Some(i) = known else { return false };
            self.eaten[i].at = now;
            if self.eaten[i].seen {
                self.go_on(now, code);
            }
            true
        } else {
            if let Some(i) = known {
                self.eaten.remove(i); // Its release got lost.
                self.key_up(code);
            }
            if self.starts(code) {
                return false; // It comes back as a hot key.
            }
            let took = if self.grid.is_some() {
                self.grid_key(now, code)
            } else if self.hints.is_some() {
                self.hint_key(now, code)
            } else {
                self.open(now, code) || self.free_key(now, code)
            };
            if took {
                self.eaten.push(Eaten { code, at: now, seen: false });
            }
            if let Some(s) = self.swapped.iter_mut().find(|s| s.to == code && s.passed.is_none()) {
                s.passed = Some(!took);
            }
            took
        };
        self.flush(now);
        took
    }

    fn key_up(&mut self, code: u16) {
        if let Some(f) = &mut self.free {
            f.down.retain(|c| *c != code);
            if f.button.is_some_and(|b| b.1 == code) {
                self.let_go();
            }
        }
    }

    // --- The grid ---------------------------------------------------------------------------

    pub fn toggle_grid(&mut self) {
        if self.grid.is_some() {
            return self.hide();
        }
        if self.screens.is_empty() {
            return;
        }
        self.hints = None;
        self.rest_free();
        let on = |s: &Rect| s.clamp(self.pointer).far(self.pointer);
        let screen = (0..self.screens.len()).min_by(|a, b| on(&self.screens[*a]).total_cmp(&on(&self.screens[*b]))).expect("there is one");
        self.grid = Some(Grid { screen, path: vec![] });
    }

    fn hide(&mut self) {
        self.grid = None;
        self.hints = None;
    }

    /// The cell that `path` leads to.
    fn region(&self, screen: usize, path: &[usize]) -> Rect {
        path.iter().zip(self.cfg.levels()).fold(self.screens[screen], |r, (i, l)| r.cell(l.cols, l.rows, *i))
    }

    fn grid_key(&mut self, now: f64, code: u16) -> bool {
        if self.is_shortcut(self.mods) {
            self.hide();
            return false;
        }
        let g = self.grid.as_mut().expect("the grid is up");
        let cell = self.cfg.levels()[g.path.len()].pick(|k| k.1 == code);
        if let Some(i) = cell {
            g.path.push(i);
            if g.path.len() == self.cfg.levels().len()
                && let Some(at) = self.aim()
            {
                // At once, while the key is still down: nothing else can come of it.
                self.grid_click(now, at);
            }
        } else if let Some(a) = self.cfg.grid_key(code) {
            // With only the last key missing, leaving means going there without a click.
            let there = self.aim().filter(|_| a == GridAct::Hide && self.picked() + 1 == self.cfg.levels().len());
            self.grid_act(now, a);
            if let Some(to) = there {
                self.later(now, 0.0, Act::Move { to, flags: 0 });
            }
        } else {
            return !is_function_key(code);
        }
        true
    }

    /// With these modifiers a key is not for the grid or hints but a shortcut such as Cmd-Tab. They make
    /// way for it.
    fn is_shortcut(&self, mods: Mods) -> bool {
        mods.without(self.cfg.hold_right).shortcut()
    }

    /// How many keys of a place have been typed.
    fn picked(&self) -> usize {
        self.grid.as_ref().map_or(0, |g| g.path.len())
    }

    /// The middle of what has been picked.
    fn aim(&self) -> Option<Point> {
        let g = self.grid.as_ref().filter(|g| !g.path.is_empty())?;
        Some(self.region(g.screen, &g.path).center())
    }

    fn grid_act(&mut self, now: f64, a: GridAct) {
        let count = self.screens.len();
        let aim = self.aim();
        let Some(g) = &mut self.grid else { return };
        match a {
            // Without a key typed, there is no place to click yet.
            GridAct::Click => {
                if let Some(at) = aim {
                    self.grid_click(now, at);
                }
            }
            GridAct::Back => drop(g.path.pop()),
            GridAct::Hide => self.hide(),
            GridAct::NextGrid => {
                g.path.clear();
                self.cfg.which = (self.cfg.which + 1) % self.cfg.grids.len();
            }
            GridAct::ScreenLeft | GridAct::ScreenRight => {
                g.screen = (g.screen + if a == GridAct::ScreenLeft { count - 1 } else { 1 }) % count;
                g.path.clear();
            }
        }
    }

    fn grid_click(&mut self, now: f64, at: Point) {
        self.grid = None;
        let button = self.click(now, at, self.mods);
        self.aimed = Some((at, button));
    }
    /// Where the grid has clicked, once after each time.
    pub fn hit(&mut self) -> Option<(Point, Button)> {
        self.hit.take()
    }

    /// Go there and click. One modifier makes it a right click; others go along, as in a Shift-click.
    fn click(&mut self, now: f64, at: Point, mods: Mods) -> Button {
        let button = if mods.has(self.cfg.hold_right) { Button::Right } else { Button::Left };
        let flags = mods.without(self.cfg.hold_right).flags();
        self.later(now, 0.0, Act::Move { to: at, flags });
        self.later(now, SETTLE, Act::Press { at, button, clicks: 1, flags });
        self.later(now, PRESS, Act::Release { at, button, clicks: 1, flags });
        button
    }

    // --- Hints ------------------------------------------------------------------------------

    pub fn toggle_hints(&mut self, now: f64) {
        if self.hints.is_some() {
            return self.hide();
        }
        self.grid = None;
        self.rest_free();
        // Until the answer is there, keys are kept from the app.
        self.twice = None;
        self.asked += 1;
        self.hints = Some(Hints { ask: self.asked, since: now, marks: None, typed: vec![], old: self.mods });
        self.out.push(Act::Look(self.asked));
    }

    /// The answer to `Act::Look`.
    pub fn targets<T: Copy + Into<Target>>(&mut self, ask: u32, found: &[T]) {
        let Some(h) = self.hints.as_mut().filter(|h| h.ask == ask && h.marks.is_none()) else { return };
        let marks = hints::marks(found, &self.screens, self.cfg.hint_keys.len());
        if marks.is_empty() {
            self.hide();
            self.out.push(Act::Beep);
        } else {
            h.marks = Some(marks);
        }
    }

    pub fn marks(&self) -> &[Mark] {
        self.hints.as_ref().and_then(|h| h.marks.as_deref()).unwrap_or_default()
    }

    fn hint_key(&mut self, now: f64, code: u16) -> bool {
        let h = self.hints.as_ref().expect("hints are up");
        let mods = self.mods.without(h.old);
        let letter = self.cfg.hint_keys.iter().position(|k| k.1 == code);
        // Modifiers left over from the shortcut that started this do not spoil a letter, only other keys.
        if self.is_shortcut(if letter.is_some() { mods } else { self.mods }) {
            self.hide();
            return false;
        }
        let act = self.cfg.grid_key(code);
        let h = self.hints.as_mut().expect("hints are up");
        if let Some(i) = letter {
            let Some(marks) = &h.marks else { return true };
            h.typed.push(i);
            match marks.iter().find(|m| m.label.starts_with(&h.typed)) {
                None => drop(h.typed.pop()),
                Some(m) if m.label == h.typed => {
                    let (at, opens) = (m.at, m.opens);
                    self.hints = None;
                    // Shift opens a link in a new tab, for which browsers want Cmd.
                    let new_tab = mods.has(Mods::SHIFT);
                    self.click(now, at, if new_tab { mods.without(Mods::SHIFT).with(Mods::CMD) } else { mods });
                    self.twice = (opens && mods == Mods::NONE).then_some((code, at, now + self.cfg.secs(N::Again)));
                }
                Some(_) => {}
            }
            return true;
        }
        match act {
            Some(GridAct::Hide) => self.hide(),
            Some(GridAct::Back) => drop(h.typed.pop()),
            _ => return !is_function_key(code),
        }
        true
    }

    /// The last key of a label once more, right after it clicked a file or a row: that makes it a double click.
    fn open(&mut self, now: f64, code: u16) -> bool {
        let Some((_, at, _)) = self.twice.take().filter(|t| t.0 == code && now <= t.2 && self.mods == Mods::NONE) else { return false };
        self.later(now, 0.0, Act::Press { at, button: Button::Left, clicks: 2, flags: 0 });
        self.later(now, PRESS, Act::Release { at, button: Button::Left, clicks: 2, flags: 0 });
        true
    }

    // --- Mouse actions that take time -------------------------------------------------------

    /// Queue an action `after` seconds from now, but never before those already queued.
    fn later(&mut self, now: f64, after: f64, a: Act) {
        let at = self.queue.back().map_or(now, |(t, _)| t.max(now)) + after;
        self.queue.push_back((at, a));
    }

    /// Hand out what is due.
    fn flush(&mut self, now: f64) {
        while let Some((_, a)) = self.queue.pop_front_if(|(t, _)| *t <= now) {
            if let Act::Move { to, .. } = &a {
                self.pointer = *to;
            }
            if let Act::Release { .. } = &a {
                self.hit = self.aimed.take();
            }
            self.out.push(a);
        }
    }

    // --- Free mode --------------------------------------------------------------------------

    pub fn toggle_free(&mut self, now: f64) {
        self.hide();
        if self.free.is_some() {
            self.rest_free();
            self.free = None;
        } else {
            let zero = Point::default();
            self.free = Some(Free { down: vec![], speed: zero, wheel: zero, rest: zero, moving: None, led: None, used: now, button: None, last: None });
        }
    }

    /// Movement stopped because a prompt took the keyboard, but its key is still down. Now that macOS says
    /// so, it will also say when it no longer is, and the pointer can go on without running away.
    fn go_on(&mut self, now: f64, code: u16) {
        let stopped = self.free.as_ref().is_some_and(|f| !f.down.contains(&code));
        let moves = !matches!(self.cfg.free_act(code), None | Some(FreeAct::Click | FreeAct::RightClick | FreeAct::MiddleClick | FreeAct::Exit));
        if stopped && moves && self.grid.is_none() && self.hints.is_none() {
            self.free_key(now, code);
        }
    }

    /// Stop moving and let go of the button, as if every key had been released. For whenever a release may
    /// have been missed: rather stop for nothing than run away.
    pub fn rest_free(&mut self) {
        self.let_go();
        if let Some(f) = &mut self.free {
            f.down.clear();
            f.moving = None;
            (f.speed, f.wheel, f.rest) = Default::default();
        }
    }

    fn let_go(&mut self) {
        if let Some((button, _, clicks)) = self.free.as_mut().and_then(|f| f.button.take()) {
            self.out.push(Act::Release { at: self.pointer, button, clicks, flags: self.mods.flags() });
        }
    }

    fn free_key(&mut self, now: f64, code: u16) -> bool {
        let (Some(f), Some(a)) = (&mut self.free, self.cfg.free_act(code)) else { return false };
        let button = match a {
            FreeAct::Click => Button::Left,
            FreeAct::RightClick => Button::Right,
            FreeAct::MiddleClick => Button::Middle,
            // Always, even with a modifier still down: nobody should be stuck in here.
            FreeAct::Exit => {
                self.toggle_free(now);
                return true;
            }
            // Cmd-L and the like still reach the app, unless they join something already going on.
            _ if self.mods.shortcut() && f.down.is_empty() && f.button.is_none() => return false,
            _ => {
                f.down.push(code);
                f.used = now;
                if f.moving.is_none() {
                    f.moving = Some(now - STEP); // The first step comes at once.
                }
                self.step(now);
                return true;
            }
        };
        f.used = now;
        if f.button.is_none() {
            let row = f.last.filter(|(b, _, t, p)| *b == button && now - t <= self.cfg.secs(N::Again) && p.far(self.pointer) < 4.0);
            let clicks = row.map_or(1, |l| l.1 % 3 + 1);
            f.button = Some((button, code, clicks));
            f.last = Some((button, clicks, now, self.pointer));
            self.out.push(Act::Press { at: self.pointer, button, clicks, flags: self.mods.flags() });
        }
        true
    }

    /// Move and scroll as far as the time since the last step allows.
    fn step(&mut self, now: f64) {
        let Some(f) = &mut self.free else { return };
        // A step of the display counts until its picture is shown, so other steps may come "before" it.
        let Some(last) = f.moving.filter(|last| now > *last) else { return };
        let dt = (now - last).min(0.05);
        let c = &self.cfg;
        let held = |a: FreeAct| f.down.iter().filter(|k| c.free_act(**k) == Some(a)).count() as i32;
        let way = |plus, minus| f64::from(held(plus).min(1) - held(minus).min(1));
        let slow = held(FreeAct::Slower).min(1);
        let fast = |by: N, less: N| c.n(by).powi(held(FreeAct::Faster)) / c.n(less).powi(slow);
        let go = c.n(N::Speed) * fast(N::Faster, N::Slower);
        let turn = c.n(N::Wheel) * fast(N::WheelFaster, N::WheelFaster);
        let want = pt(way(FreeAct::Right, FreeAct::Left) * go, way(FreeAct::Down, FreeAct::Up) * go);
        let spin = pt(way(FreeAct::WheelLeft, FreeAct::WheelRight) * turn, way(FreeAct::WheelUp, FreeAct::WheelDown) * turn);
        // The new speed, and the way made until then. That is exact, so it does not depend on the display.
        let ease = |v: Point, to: Point, smooth: f64| {
            let rate = -(1.0 - smooth).max(1e-9).ln() / EASE;
            let left = (-rate * dt).exp();
            let part = (1.0 - left) / rate;
            let way = pt(to.x * dt + (v.x - to.x) * part, to.y * dt + (v.y - to.y) * part);
            let v = v.toward(to, 1.0 - left);
            (if to == Point::default() && v.far(to) < 8.0 { to } else { v }, way)
        };
        let (speed, went) = ease(f.speed, want, c.n(N::Smooth));
        let (wheel, spun) = ease(f.wheel, spin, c.n(N::WheelSmooth));
        (f.speed, f.wheel) = (speed, wheel);
        let still = Point::default();
        let going = want != still || spin != still || f.speed != still || f.wheel != still;
        f.moving = going.then_some(now);
        if going {
            f.used = now;
        } else {
            f.rest = still;
        }
        f.rest = pt(f.rest.x + spun.x, f.rest.y + spun.y);
        let (x, y) = (f.rest.x.trunc(), f.rest.y.trunc());
        f.rest = pt(f.rest.x - x, f.rest.y - y);
        let to = travel(&self.screens, self.pointer, pt(self.pointer.x + went.x, self.pointer.y + went.y));
        let (button, flags) = (f.button, self.mods.flags());
        if to != self.pointer {
            self.pointer = to;
            self.out.push(match button {
                Some((button, ..)) => Act::Drag { to, button, flags },
                None => Act::Move { to, flags },
            });
        }
        if x != 0.0 || y != 0.0 {
            self.out.push(Act::Scroll { x: x as i32, y: y as i32, flags });
        }
    }

    // --- Time and password fields -----------------------------------------------------------

    /// The display is about to show a picture, at `then`. Movement goes on.
    pub fn frame(&mut self, now: f64, then: f64) {
        self.step(then);
        self.tick(now);
    }

    /// Let time pass. Call it at `next`.
    pub fn tick(&mut self, now: f64) {
        self.flush(now);
        if self.free.as_ref().and_then(|f| f.moving).is_some_and(|last| now - last >= WAIT) {
            self.step(now);
        }
        self.twice = self.twice.filter(|t| now <= t.2);
        if let Some((m, _, _)) = self.waiting.filter(|w| now >= w.1) {
            self.start(now, Trigger::Tap(m)); // No second one came.
        }
        let idle = self.cfg.n(N::OffAfter);
        if self.hints.as_ref().is_some_and(|h| h.marks.is_none() && now - h.since > 2.0) {
            self.hide(); // No answer.
            self.out.push(Act::Beep);
        }
        if idle > 0.0 && self.grid.is_none() && self.hints.is_none() && self.free.as_ref().is_some_and(|f| f.down.is_empty() && f.button.is_none() && now - f.used >= idle) {
            self.toggle_free(now);
        }
        // A release that never comes must not keep Keyhop listening for good.
        if self.active() {
            self.eaten.iter_mut().for_each(|e| e.at = now);
            self.swapped.iter_mut().filter(|s| s.passed != Some(true)).for_each(|s| s.at = now);
        }
        self.let_go_of_swapped(|s| now - s.at >= 3.0);
        self.eaten.retain(|e| now - e.at < 3.0);
    }

    /// When to call `tick` next.
    pub fn next(&self, now: f64) -> Option<f64> {
        let queue = self.queue.front().map(|(t, _)| *t);
        let free = self.free.as_ref().map(|f| match f.moving {
            Some(last) => last + WAIT + 1e-4,
            // With a button down, watch closely: the click may put the keyboard into a password field.
            None => now + if f.button.is_some() { STEP } else { 1.0 / 30.0 },
        });
        let grid = (self.grid.is_some() || self.hints.is_some()).then_some(now + 0.05);
        let eaten = (!self.eaten.is_empty()).then_some(now + if self.eaten.iter().any(|e| e.seen) { 0.02 } else { 0.5 });
        let swapped = (!self.swapped.is_empty()).then_some(now + 0.5);
        let twice = self.twice.map(|t| t.2 + 1e-3);
        let waiting = self.waiting.map(|w| w.1);
        [queue, free, grid, eaten, swapped, twice, waiting].into_iter().flatten().min_by(f64::total_cmp)
    }

    /// Whether macOS is guarding the keyboard. When that begins, releases of keys that are down may never
    /// be heard. So everything held is let go of, unless `check_held` will notice.
    pub fn guarded(&mut self, on: bool) {
        if std::mem::replace(&mut self.secure, on) != on && on && !self.eaten.iter().all(|e| e.seen) {
            self.rest_free();
        }
    }

    /// Find releases that got lost by asking which keys are down. macOS does not count those that a tap
    /// took, so only keys that it once called down are gone when it no longer does.
    pub fn check_held(&mut self, now: f64, is_down: impl Fn(u16) -> bool) {
        let mut up = vec![];
        for e in self.eaten.iter_mut().filter(|e| e.seen || self.secure) {
            // macOS knows the key by what it was before Keyhop made it another one.
            let code = self.swapped.iter().find(|s| s.to == e.code).map_or(e.code, |s| s.code);
            match is_down(code) {
                true => e.seen = true,
                false if e.seen => up.push(e.code),
                false => {}
            }
        }
        // One that is still held does not get old, also if no key repeats.
        self.swapped.iter_mut().filter(|s| is_down(s.code)).for_each(|s| s.at = now);
        for c in up {
            self.let_go_of_swapped(|s| s.to == c);
            self.key(now, c, false, false);
        }
    }

    pub fn view(&self) -> View {
        let grid = self.grid.as_ref().map(|g| GridView { screen: g.screen, path: g.path.clone(), aim: self.aim() });
        let hints = self.hints.as_ref().filter(|h| h.marks.is_some()).map(|h| (h.ask, h.typed.clone()));
        View { grid, hints, free: self.free.is_some(), down: self.free.as_ref().is_some_and(|f| f.button.is_some()) }
    }

    /// Back to nothing: the button up, the grid and free mode off. No modifier either: behind a locked screen, nobody
    /// hears its release.
    pub fn stop(&mut self) {
        self.hide();
        self.not_a_tap();
        self.rest_free();
        self.free = None;
        self.let_go_of_swapped(|_| true);
        self.eaten.clear();
        self.mods = Mods::NONE;
        let rest: Vec<Act> = self.queue.drain(..).map(|(_, a)| a).filter(|a| matches!(a, Act::Release { .. })).collect();
        self.out.extend(rest);
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
