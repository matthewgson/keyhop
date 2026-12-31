//! `film DIR`: the README's demo, frame by frame, as DIR/MILLISECONDS.png. Keyhop's own engine and drawing
//! code work on a made-up desktop with a clock of its own, so nothing of this Mac is in the pictures and
//! its screen, pointer and keyboard are left alone. `scripts/demo.sh` makes the film out of them.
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

use config::{Config, N};
use engine::{Act, Engine};
use ffi::{Cf, Id, NIL, cfstr};
use geom::{Point, Rect, pt};
use keys::Mods;
use board::Board;
use overlay::Labels;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};

/// The made-up display in points, the strip with the words below it, and pixels per point.
const SCREEN: Rect = Rect::new(0.0, 0.0, 1200.0, 700.0);
const STRIP: f64 = 92.0;
const SCALE: f64 = 1.4;
const PX: (usize, usize) = ((SCREEN.w * SCALE) as usize, ((SCREEN.h + STRIP) * SCALE) as usize);
/// Of the grid and the labels, so that they stay sharp up close.
const FINE: f64 = 3.0;
const FPS: f64 = 25.0;

type Color = [f64; 4];
const fn rgb(c: u32) -> Color {
    [(c >> 16 & 255) as f64 / 255.0, (c >> 8 & 255) as f64 / 255.0, (c & 255) as f64 / 255.0, 1.0]
}
const fn fade(c: Color, a: f64) -> Color {
    [c[0], c[1], c[2], a]
}
const INK: Color = rgb(0xe8edf2);
const GRAY: Color = rgb(0x93a1af);
const PAGE: Color = rgb(0x1a2027);
const CARD: Color = rgb(0x2a333d);
const SIDE: Color = rgb(0x212932);
const WHITE: Color = [1.0; 4];
const BLUE: Color = rgb(0x2a86a8);
const LINK: Color = rgb(0x62bfe0);
const LINE: Color = rgb(0x3a4551);

const PLAIN: &str = "HelveticaNeue";
const MEDIUM: &str = "HelveticaNeue-Medium";
const BOLD: &str = "HelveticaNeue-Bold";

// --- The made-up desktop --------------------------------------------------------------------

const WINDOW: Rect = Rect::new(90.0, 36.0, 1020.0, 624.0);
const PASSWORD: Rect = Rect::new(650.0, 334.0, 340.0, 38.0);
const SIGN_IN: Rect = Rect::new(650.0, 392.0, 340.0, 42.0);
const ALLOW: Rect = Rect::new(620.0, 408.0, 150.0, 34.0);
const DIALOG: Rect = Rect::new(410.0, 214.0, 380.0, 250.0);
const PANEL: Rect = Rect::new(850.0, 76.0, 260.0, 584.0);
const PLACES: [&str; 6] = ["Today", "Tasks", "Moorings", "Crew", "Messages", "Settings"];
const COLUMNS: [&str; 3] = ["To do", "Doing", "Done"];
const LETTERS: [(&str, &str); 14] = [
    ("Ada", "The new sail is here!"),
    ("Noor", "Who has the key to shed 4?"),
    ("Kai", "Low tide at 6:40 tomorrow"),
    ("Mina", "Photos from Sunday"),
    ("Theo", "I can help with the crane"),
    ("Lou", "Lost: one red glove"),
    ("Ravi", "Fuel dock closed on Monday"),
    ("Ines", "Wind 12 knots, all good"),
    ("Sam", "Dinner on board at 7?"),
    ("Yuki", "The varnish needs a day more"),
    ("Omar", "Berth 17 is free again"),
    ("Eva", "Race starts at 10 sharp"),
    ("Finn", "Coffee machine works again"),
    ("Zoe", "See you at the pier"),
];

#[derive(Clone)]
struct Desktop {
    signed_in: bool,
    typing: bool,
    dots: usize,
    place: usize,
    cards: [Vec<&'static str>; 3],
    /// A card on its way: its name and where it is held.
    held: Option<(&'static str, Point)>,
    scroll: f64,
    dialog: bool,
    allowed: bool,
}

impl Desktop {
    fn new() -> Desktop {
        let cards = [vec!["Paint the hull", "Order new rope", "Fix the stern light"], vec!["Check the winch", "Book the crane"], vec!["Renew insurance"]];
        Desktop { signed_in: false, typing: false, dots: 0, place: 1, cards, held: None, scroll: 0.0, dialog: false, allowed: false }
    }
    fn place(i: usize) -> Rect {
        Rect::new(100.0, 128.0 + 38.0 * i as f64, 150.0, 32.0)
    }
    fn column(c: usize) -> Rect {
        Rect::new(280.0 + 186.0 * c as f64, 150.0, 176.0, 490.0)
    }
    fn card(c: usize, i: usize) -> Rect {
        let at = Desktop::column(c);
        Rect::new(at.x + 8.0, at.y + 38.0 + 62.0 * i as f64, at.w - 16.0, 54.0)
    }
    fn letter(&self, i: usize) -> Rect {
        Rect::new(PANEL.x + 10.0, PANEL.y + 48.0 + 54.0 * i as f64 - self.scroll, PANEL.w - 20.0, 50.0)
    }
    /// Everything that hints label.
    fn targets(&self) -> Vec<Rect> {
        let mut v = vec![Rect::new(106.0, 50.0, 14.0, 14.0), Rect::new(126.0, 50.0, 14.0, 14.0), Rect::new(146.0, 50.0, 14.0, 14.0), Rect::new(420.0, 45.0, 360.0, 24.0)];
        v.extend((0..PLACES.len()).map(Desktop::place));
        v.push(Rect::new(722.0, 98.0, 110.0, 30.0));
        v.extend((0..3).flat_map(|c| (0..self.cards[c].len()).map(move |i| Desktop::card(c, i))));
        v
    }

    fn press(&mut self, p: Point) {
        if self.dialog {
            self.allowed |= ALLOW.contains(p);
        } else if !self.signed_in {
            self.typing = PASSWORD.contains(p);
        } else if let Some((c, i)) = (0..3).flat_map(|c| (0..self.cards[c].len()).map(move |i| (c, i))).find(|(c, i)| Desktop::card(*c, *i).contains(p)) {
            let at = Desktop::card(c, i);
            self.held = Some((self.cards[c].remove(i), pt(p.x - at.x, p.y - at.y)));
        }
    }
    fn release(&mut self, p: Point) {
        if self.dialog {
            self.dialog = !(self.allowed && ALLOW.contains(p));
        } else if let Some((card, _)) = self.held.take() {
            let c = (0..3).min_by(|a, b| (Desktop::column(*a).center().x - p.x).abs().total_cmp(&(Desktop::column(*b).center().x - p.x).abs())).unwrap_or(0);
            self.cards[c].push(card);
        } else if !self.signed_in {
            self.signed_in = SIGN_IN.contains(p);
        } else if let Some(i) = (0..PLACES.len()).find(|i| Desktop::place(*i).contains(p)) {
            self.place = i;
        }
    }

    fn draw(&self, c: &Ink, pointer: Point) {
        c.shadow(26.0, 0.35);
        c.round(WINDOW, 11.0, PAGE);
        c.shadow(0.0, 0.0);
        c.clipped(WINDOW, 11.0, || {
            c.fill(Rect::new(WINDOW.x, WINDOW.y, WINDOW.w, 40.0), rgb(0x2b333c));
            c.fill(Rect::new(WINDOW.x, 75.5, WINDOW.w, 1.0), LINE);
            for (i, k) in [0xff5f57, 0xfebc2e, 0x28c840].into_iter().enumerate() {
                c.round(Rect::new(107.0 + 20.0 * i as f64, 51.0, 12.0, 12.0), 6.0, rgb(k));
            }
            c.round(Rect::new(420.0, 45.0, 360.0, 24.0), 7.0, PAGE);
            c.text("harbor-club.example", MEDIUM, 12.0, GRAY, pt(600.0, 61.0), 0.5);
            if self.signed_in { self.board(c, pointer) } else { self.door(c) }
        });
        if self.dialog {
            self.ask(c);
        }
    }

    /// The page to sign in.
    fn door(&self, c: &Ink) {
        c.fill(Rect::new(90.0, 76.0, 440.0, 584.0), rgb(0x1f6f8b));
        for (i, y) in [470.0, 510.0, 555.0].into_iter().enumerate() {
            c.wave(Rect::new(90.0, y, 440.0, 660.0 - y), i as f64 * 1.7, fade(rgb(0x0f3d4f), 0.35 + 0.2 * i as f64));
        }
        c.text("Harbor Club", BOLD, 38.0, WHITE, pt(134.0, 232.0), 0.0);
        c.text("A quiet place for your boat.", PLAIN, 18.0, fade(WHITE, 0.85), pt(136.0, 264.0), 0.0);
        c.text("Welcome back", BOLD, 27.0, INK, pt(650.0, 208.0), 0.0);
        for (r, name, what) in [(Rect::new(650.0, 260.0, 340.0, 38.0), "Email", "robin@harbor-club.example"), (PASSWORD, "Password", "")] {
            c.text(name, MEDIUM, 12.5, GRAY, pt(r.x, r.y - 8.0), 0.0);
            let on = self.typing && r == PASSWORD;
            c.framed(r, 7.0, SIDE, if on { rgb(0x2f8fb3) } else { LINE }, if on { 2.5 } else { 1.0 });
            c.text(what, PLAIN, 15.0, INK, pt(r.x + 12.0, r.y + 24.5), 0.0);
        }
        for i in 0..self.dots {
            c.round(Rect::new(PASSWORD.x + 13.0 + 13.0 * i as f64, PASSWORD.y + 15.0, 8.0, 8.0), 4.0, INK);
        }
        if self.typing {
            c.fill(Rect::new(PASSWORD.x + 13.0 + 13.0 * self.dots as f64, PASSWORD.y + 9.0, 1.5, 20.0), INK);
        }
        c.round(SIGN_IN, 8.0, BLUE);
        c.text("Sign in", MEDIUM, 16.0, WHITE, pt(SIGN_IN.center().x, SIGN_IN.y + 26.5), 0.5);
        c.text("Forgot your password?", PLAIN, 13.5, LINK, pt(650.0, 466.0), 0.0);
        c.text("Join the club", PLAIN, 13.5, LINK, pt(990.0, 466.0), 1.0);
    }

    /// The page behind it.
    fn board(&self, c: &Ink, pointer: Point) {
        c.fill(Rect::new(90.0, 76.0, 170.0, 584.0), SIDE);
        c.text("Harbor Club", BOLD, 15.0, LINK, pt(112.0, 108.0), 0.0);
        for (i, name) in PLACES.iter().enumerate() {
            let r = Desktop::place(i);
            if i == self.place {
                c.round(r, 7.0, BLUE);
            }
            c.text(name, MEDIUM, 14.0, if i == self.place { WHITE } else { INK }, pt(r.x + 12.0, r.y + 21.0), 0.0);
        }
        c.text("Tasks", BOLD, 23.0, INK, pt(282.0, 121.0), 0.0);
        c.round(Rect::new(722.0, 98.0, 110.0, 30.0), 7.0, BLUE);
        c.text("New task", MEDIUM, 13.5, WHITE, pt(777.0, 117.5), 0.5);
        let task = |r: Rect, name: &str, k: usize| {
            c.framed(r, 7.0, CARD, LINE, 1.0);
            c.round(Rect::new(r.x + 10.0, r.y + 12.0, 4.0, 30.0), 2.0, [rgb(0xe08a3c), rgb(0x3c8fe0), rgb(0x4caf6d)][k]);
            c.text(name, MEDIUM, 13.0, INK, pt(r.x + 23.0, r.y + 31.5), 0.0);
        };
        for (k, title) in COLUMNS.iter().enumerate() {
            let r = Desktop::column(k);
            c.round(r, 9.0, SIDE);
            c.text(title, MEDIUM, 13.0, GRAY, pt(r.x + 12.0, r.y + 24.0), 0.0);
            self.cards[k].iter().enumerate().for_each(|(i, name)| task(Desktop::card(k, i), name, k));
        }
        c.fill(PANEL, SIDE);
        c.fill(Rect::new(PANEL.x, PANEL.y, 1.0, PANEL.h), LINE);
        if self.place == 4 {
            c.clipped(Rect::new(PANEL.x + 1.0, PANEL.y + 44.0, PANEL.w, PANEL.h), 0.0, || {
                for (i, (who, what)) in LETTERS.iter().cycle().take(28).enumerate() {
                    let r = self.letter(i);
                    c.round(Rect::new(r.x + 4.0, r.y + 9.0, 32.0, 32.0), 16.0, [rgb(0x7aa6c2), rgb(0xd9a066), rgb(0x8dbb8d), rgb(0xb294c7)][i % 4]);
                    c.text(&who[..1], BOLD, 14.0, WHITE, pt(r.x + 20.0, r.y + 30.0), 0.5);
                    c.text(who, MEDIUM, 13.0, INK, pt(r.x + 46.0, r.y + 21.0), 0.0);
                    c.text(what, PLAIN, 12.0, GRAY, pt(r.x + 46.0, r.y + 38.0), 0.0);
                }
            });
            c.text("Messages", BOLD, 16.0, INK, pt(PANEL.x + 16.0, 106.0), 0.0);
        } else {
            c.text("Nothing selected", PLAIN, 13.5, GRAY, pt(PANEL.center().x, 360.0), 0.5);
        }
        if let Some((name, at)) = self.held {
            let r = Rect::new(pointer.x - at.x, pointer.y - at.y, 160.0, 54.0);
            c.shadow(14.0, 0.3);
            c.round(r, 7.0, CARD);
            c.shadow(0.0, 0.0);
            task(r, name, 0);
        }
    }

    /// A program that wants to be allowed something.
    fn ask(&self, c: &Ink) {
        c.shadow(30.0, 0.45);
        c.round(DIALOG, 14.0, rgb(0x323b45));
        c.shadow(0.0, 0.0);
        let mid = DIALOG.center().x;
        c.framed(Rect::new(mid - 11.0, 232.0, 22.0, 26.0), 11.0, fade(WHITE, 0.0), rgb(0xc9973a), 4.0);
        c.round(Rect::new(mid - 18.0, 247.0, 36.0, 28.0), 5.0, rgb(0xe0b050));
        c.text("Boat Tools wants to make changes.", BOLD, 15.0, INK, pt(mid, 306.0), 0.5);
        c.text("Enter a password to allow this.", PLAIN, 13.0, GRAY, pt(mid, 327.0), 0.5);
        c.framed(Rect::new(430.0, 348.0, 340.0, 32.0), 6.0, PAGE, rgb(0x2f8fb3), 2.0);
        (0..9).for_each(|i| c.round(Rect::new(442.0 + 12.0 * i as f64, 360.0, 7.5, 7.5), 3.75, INK));
        c.round(Rect::new(430.0, 408.0, 150.0, 34.0), 7.0, rgb(0x4b5662));
        c.text("Cancel", MEDIUM, 14.0, INK, pt(505.0, 430.0), 0.5);
        c.round(ALLOW, 7.0, rgb(0x2f7fe0));
        c.text("Allow", MEDIUM, 14.0, WHITE, pt(ALLOW.center().x, 430.0), 0.5);
    }
}

// --- The film -------------------------------------------------------------------------------

/// A key as the strip shows it.
#[derive(Clone)]
struct Cap {
    name: String,
    down: f64,
    up: Option<f64>,
}

type Camera = (Point, f64);

struct Film {
    cfg: Config,
    e: Engine,
    t: f64,
    desk: Desktop,
    pointer: Point,
    pressed: bool,
    clicked: Option<(f64, Point)>,
    free_since: f64,
    was_free: bool,
    caps: Vec<Cap>,
    words: (String, String),
    /// Where the camera is and how close, and where it is going: since when, for how long, from and to.
    camera: Camera,
    going: Option<(f64, f64, Camera, Camera)>,
    board: Board,
    labels: Labels,
    asked: Option<(f64, u32)>,
    /// The grid or the labels as last drawn, and what they showed.
    drawn: Option<(String, Cf)>,
    land: Cf,
    last: Vec<u8>,
    next: f64,
    out: mpsc::SyncSender<(u64, Vec<u8>)>,
    shots: usize,
}

const START: f64 = 100.0;

impl Film {
    fn step(&mut self, to: f64) {
        self.t = to.max(self.t);
        if let Some((at, ask)) = self.asked
            && at <= self.t
        {
            self.asked = None;
            let found = self.desk.targets();
            self.e.targets(ask, &found);
        }
        for a in self.e.take() {
            match a {
                Act::Move { to, .. } | Act::Drag { to, .. } => self.pointer = to,
                Act::Press { at, .. } => {
                    (self.pressed, self.clicked) = (true, Some((self.t, at)));
                    self.desk.press(at);
                }
                Act::Release { at, .. } => {
                    self.pressed = false;
                    self.desk.release(at);
                }
                Act::Scroll { y, .. } => self.desk.scroll = (self.desk.scroll - f64::from(y)).clamp(0.0, 900.0),
                Act::Look(ask) => self.asked = Some((self.t + 0.04, ask)),
                Act::Key { .. } | Act::KeyUp { .. } | Act::Beep => {}
            }
        }
    }
    /// Let time pass as on a Mac with a 60 Hz display.
    fn wait(&mut self, secs: f64) {
        let end = self.t + secs;
        loop {
            let shown = self.e.moving(self.t).then(|| ((self.t * 60.0 + 1e-6).floor() + 1.0) / 60.0);
            let inside = [self.e.next(self.t), shown, self.asked.map(|a| a.0)].into_iter().flatten().fold(f64::MAX, f64::min);
            let next = inside.min(self.next);
            if next > end {
                break;
            }
            if next == self.next {
                self.t = next;
                self.shoot();
                self.next += 1.0 / FPS;
            } else {
                self.t = next.max(self.t + 1e-7);
                if shown == Some(next) { self.e.frame(self.t, self.t + 1.0 / 60.0) } else { self.e.tick(self.t) }
                self.step(self.t);
            }
        }
        self.t = end;
    }
    fn say(&mut self, title: &str, text: &str) {
        self.words = (title.into(), text.into());
    }
    fn look_at(&mut self, p: Point, zoom: f64, secs: f64) {
        self.going = Some((self.t, secs, self.camera, (p, zoom)));
    }
    fn all(&mut self) {
        self.look_at(SCREEN.center(), 1.0, 0.7);
    }

    fn cap(&mut self, name: &str) {
        self.caps.push(Cap { name: name.into(), down: self.t, up: None });
    }
    fn uncap(&mut self, name: &str) {
        let t = self.t;
        self.caps.iter_mut().filter(|c| c.name == name && c.up.is_none()).for_each(|c| c.up = Some(t));
    }
    fn tap(&mut self, modifier: &str, name: &str) {
        let m = Mods::parse(modifier).expect("a modifier");
        self.cap(name);
        self.e.modifier(self.t, m, true, m, 0);
        self.wait(0.09);
        self.e.modifier(self.t, m, false, Mods::NONE, 0);
        self.step(self.t);
        self.uncap(name);
    }
    fn key(&mut self, k: &str, down: bool) {
        let name = if k.len() == 1 { k.to_uppercase() } else { k.to_string() };
        if down { self.cap(&name) } else { self.uncap(&name) }
        self.e.key(self.t, keys::code(k).expect("a key"), down, false);
        self.step(self.t);
    }
    fn press(&mut self, k: &str) {
        self.key(k, true);
        self.wait(0.1);
        self.key(k, false);
    }
    /// Into the page: letters of a password.
    fn type_password(&mut self) {
        for _ in 0..9 {
            self.cap("•");
            self.desk.dots += 1;
            self.wait(0.06);
            self.uncap("•");
            self.wait(0.045);
        }
    }
    /// The letters that lead to a place.
    fn letters(&self, p: Point) -> [String; 3] {
        let mut r = SCREEN;
        [0, 1, 2].map(|n| {
            let l = &self.cfg.levels()[n];
            let i = (0..l.keys.len()).find(|i| r.cell(l.cols, l.rows, *i).contains(p)).expect("on the screen");
            r = r.cell(l.cols, l.rows, i);
            keys::name_of(l.keys[i].1).to_string()
        })
    }
    /// The first two letters for a cell whose middle is in `r`.
    fn cell_in(&self, r: Rect) -> [String; 2] {
        let (a, b) = (&self.cfg.levels()[0], &self.cfg.levels()[1]);
        let middles = (0..a.keys.len()).flat_map(|i| (0..b.keys.len()).map(move |j| SCREEN.cell(a.cols, a.rows, i).cell(b.cols, b.rows, j).center()));
        let p = middles.filter(|p| r.contains(*p)).min_by(|p, q| p.far(r.center()).total_cmp(&q.far(r.center()))).expect("a cell");
        let [a, b, _] = self.letters(p);
        [a, b]
    }
    /// Hold the keys of free mode until the pointer is there.
    fn steer(&mut self, to: Point) {
        let mut held: Vec<&str> = vec![];
        for _ in 0..2000 {
            let d = pt(to.x - self.pointer.x, to.y - self.pointer.y);
            // It rolls on for a moment after the key is up.
            let slack = if held.contains(&"f") { 26.0 } else { 9.0 };
            let mut want = vec![];
            if d.x.abs() > slack { want.push(if d.x < 0.0 { "h" } else { "l" }) }
            if d.y.abs() > slack { want.push(if d.y < 0.0 { "k" } else { "j" }) }
            if d.x.abs().max(d.y.abs()) > if held.contains(&"f") { 90.0 } else { 200.0 } { want.push("f") }
            for k in held.clone().into_iter().filter(|k| !want.contains(k)) {
                self.key(k, false);
            }
            for k in want.iter().filter(|k| !held.contains(k)) {
                self.key(k, true);
            }
            held = want;
            if held.is_empty() {
                break;
            }
            self.wait(1.0 / 60.0);
        }
        self.wait(0.12);
    }

    fn play(&mut self) {
        let title = ("Keyhop", "The mouse, on your keyboard");
        self.say(title.0, title.1);
        self.wait(1.5);

        self.say("The grid", "Tap ⌘, then type a place: it clicks there");
        self.wait(0.7);
        self.tap("left-cmd", "⌘");
        self.wait(1.0);
        // Quickly: moving over the open grid is what makes the file large.
        self.look_at(pt(790.0, 330.0), 2.1, 0.36);
        self.wait(0.9);
        for k in self.letters(pt(PASSWORD.x + 90.0, PASSWORD.center().y)) {
            self.press(&k);
            self.wait(0.42);
        }
        self.wait(0.35);
        self.say("Password fields", "Type your password. The grid still opens");
        self.wait(0.3);
        self.type_password();
        self.wait(0.6);
        self.tap("left-cmd", "⌘");
        self.wait(0.65);
        self.say("Password fields", "Space clicks the middle of what you have typed");
        for k in self.cell_in(SIGN_IN) {
            self.press(&k);
            self.wait(0.45);
        }
        self.wait(0.3);
        self.press("space");
        self.wait(0.35);
        self.all();
        self.wait(0.9);

        self.say("Hints", "Double-tap ⌘: every button and link gets a label");
        self.wait(0.6);
        self.tap("left-cmd", "⌘");
        self.wait(0.09);
        self.tap("left-cmd", "⌘");
        self.look_at(pt(330.0, 230.0), 1.9, 0.8);
        self.wait(1.3);
        self.say("Hints", "Type a label to click it");
        let goal = Desktop::place(4).center();
        let label = self.e.marks().iter().find(|m| m.at.far(goal) < 2.0).expect("a label").label.clone();
        for i in label {
            let k = keys::name_of(self.cfg.hint_keys[i].1);
            self.press(k);
            self.wait(0.4);
        }
        self.wait(0.2);
        self.all();
        self.wait(1.0);

        self.say("Free mode", "Tap the right ⌥. H J K L moves, F makes it faster");
        self.wait(0.5);
        self.tap("right-opt", "⌥");
        self.wait(0.7);
        self.steer(Desktop::card(0, 0).center());
        self.say("Free mode", "Space clicks. Hold it to drag");
        self.wait(0.25);
        self.key("space", true);
        self.wait(0.25);
        self.steer(pt(Desktop::column(2).center().x, Desktop::card(2, 1).center().y));
        self.wait(0.1);
        self.key("space", false);
        self.wait(0.5);
        self.say("Free mode", "M scrolls down, the comma up");
        self.steer(pt(PANEL.center().x, 330.0));
        self.key("m", true);
        self.wait(0.8);
        self.key("m", false);
        self.wait(0.4);
        self.key(",", true);
        self.wait(0.45);
        self.key(",", false);
        self.wait(0.35);
        self.press("esc");
        self.wait(0.5);

        self.desk.dialog = true;
        self.say("System prompts", "The grid is above them, too");
        self.wait(0.7);
        self.look_at(pt(640.0, 380.0), 2.1, 0.8);
        self.wait(1.0);
        self.tap("left-cmd", "⌘");
        self.wait(0.8);
        for k in self.letters(ALLOW.center()) {
            self.press(&k);
            self.wait(0.38);
        }
        self.wait(0.4);
        self.all();
        self.say(title.0, "brew install matthewgson/tap/keyhop");
        self.wait(2.0);
    }

    // --- One picture ------------------------------------------------------------------------

    fn shoot(&mut self) {
        let t = self.t;
        if let Some((from, secs, a, b)) = self.going {
            let x = ((t - from) / secs).clamp(0.0, 1.0);
            let x = x * x * (3.0 - 2.0 * x);
            self.camera = (a.0.toward(b.0, x), (a.1.ln() + (b.1.ln() - a.1.ln()) * x).exp());
            if t >= from + secs {
                self.going = None;
            }
        }
        let v = self.e.view();
        if v.free && !self.was_free {
            self.free_since = t;
        }
        self.was_free = v.free;
        let what = match (&v.grid, &v.hints) {
            (Some(g), _) => format!("{:?}", (&g.path, g.aim)),
            (_, Some(h)) if !self.e.marks().is_empty() => format!("{h:?}"),
            _ => String::new(),
        };
        if self.drawn.as_ref().is_none_or(|d| d.0 != what) {
            self.drawn = if let Some(g) = &v.grid {
                Some((what, self.board.snapshot(&self.cfg, &g.path, g.aim, FINE, [0.0; 4])))
            } else if let Some((_, typed)) = v.hints.as_ref().filter(|_| !what.is_empty()) {
                self.labels.fill(&self.cfg, SCREEN, self.e.marks());
                self.labels.typed(self.e.marks(), typed);
                Some((what, self.labels.snapshot(SCREEN, FINE, &[], [0.0; 4])))
            } else {
                None
            };
        }

        let mut pixels = vec![0; PX.0 * PX.1 * 4];
        let c = Ink::on(&mut pixels);
        let zoom = self.camera.1;
        // Never past the edge of the screen.
        let half = pt(SCREEN.w / 2.0 / zoom, SCREEN.h / 2.0 / zoom);
        let mid = pt(self.camera.0.x.clamp(half.x, SCREEN.w - half.x), self.camera.0.y.clamp(half.y, SCREEN.h - half.y));
        c.clipped(SCREEN, 0.0, || {
            c.zoomed(zoom, mid, || {
                c.image(&self.land, SCREEN);
                self.desk.draw(&c, self.pointer);
                if let Some((_, img)) = &self.drawn {
                    c.image(img, SCREEN);
                }
                if v.free {
                    let size = self.cfg.n(N::RingSize) * (3.0 - 2.0 * ((t - self.free_since) / 0.22).min(1.0));
                    let ink = if v.down { self.cfg.ring_down } else { self.cfg.ring };
                    let width = (size / 13.0).max(2.0);
                    let r = Rect::new(self.pointer.x - size / 2.0 + width / 2.0, self.pointer.y - size / 2.0 + width / 2.0, size - width, size - width);
                    c.framed(r, r.w / 2.0, fade(ink, 0.25), ink, width);
                }
                if let Some((at, p)) = self.clicked.filter(|(at, _)| t - at < 0.4) {
                    let x = (t - at) / 0.4;
                    let size = 14.0 + 34.0 * x;
                    c.framed(Rect::new(p.x - size / 2.0, p.y - size / 2.0, size, size), size / 2.0, fade(WHITE, 0.0), fade(rgb(0x0a84ff), 1.0 - x), 3.0);
                }
                c.arrow(self.pointer);
            });
        });
        self.strip(&c, t);
        drop(c);
        self.shots += 1;
        if pixels != self.last {
            self.last.clone_from(&pixels);
            self.out.send((((t - START) * 1000.0).round() as u64, pixels)).expect("someone saves it");
        }
    }

    fn strip(&mut self, c: &Ink, t: f64) {
        c.fill(Rect::new(0.0, SCREEN.h, SCREEN.w, STRIP), rgb(0x12161c));
        c.text(&self.words.0, BOLD, 25.0, WHITE, pt(34.0, SCREEN.h + 39.0), 0.0);
        c.text(&self.words.1, PLAIN, 20.0, rgb(0xb9c4cf), pt(34.0, SCREEN.h + 68.0), 0.0);
        const STAY: f64 = 1.3;
        self.caps.retain(|k| k.up.is_none_or(|u| t - u < STAY));
        let mut x = SCREEN.w - 30.0;
        for k in self.caps.iter().rev() {
            let w = if k.name.chars().count() > 1 { 92.0 } else { 52.0 };
            x -= w;
            if x < 640.0 {
                break;
            }
            let left = k.up.map_or(1.0, |u| ((STAY - (t - u)) / 0.4).min(1.0));
            let r = Rect::new(x, SCREEN.h + 20.0, w, 52.0);
            let on = k.up.is_none_or(|u| t - u < 0.08);
            c.framed(r, 10.0, fade(if on { rgb(0xff9500) } else { rgb(0x2a323c) }, left), fade(if on { rgb(0xffb84d) } else { rgb(0x4a5663) }, left), 1.5);
            c.text(&k.name, MEDIUM, if w > 60.0 { 18.0 } else { 23.0 }, fade(if on { rgb(0x12161c) } else { WHITE }, left), pt(r.center().x, r.center().y + if w > 60.0 { 6.0 } else { 8.0 }), 0.5);
            x -= 9.0;
        }
    }
}

/// Evening hills. Every value is made up here, so the picture belongs to nobody.
fn landscape() -> Cf {
    let (w, h) = PX;
    let mix = |a: [f64; 3], b: [f64; 3], t: f64| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let sky = [[58.0, 96.0, 128.0], [108.0, 150.0, 170.0], [214.0, 186.0, 160.0], [250.0, 214.0, 168.0]];
    let hills = [(0.70, 0.045, 2.1, 0.3, [96.0, 128.0, 140.0]), (0.80, 0.040, 3.3, 1.9, [58.0, 94.0, 110.0]), (0.90, 0.035, 2.6, 4.2, [28.0, 58.0, 76.0])];
    let mut p = Vec::with_capacity(w * h * 4);
    for j in 0..h {
        for i in 0..w {
            let (x, y) = (i as f64 / w as f64, j as f64 / h as f64);
            let t = (y / 0.75 * 3.0).min(2.999);
            let mut c = mix(sky[t as usize], sky[t as usize + 1], t.fract());
            for (base, height, f, phase, color) in hills {
                let edge = base - height * ((x * f * 3.0 + phase).sin() + 0.5 * (x * f * 7.0 + phase * 2.0).sin());
                c = mix(c, color, (y - edge) * h as f64 + 0.5);
            }
            p.extend([c[0] as u8, c[1] as u8, c[2] as u8, 255]);
        }
    }
    let c = context(&mut p);
    Cf::own(unsafe { CGBitmapContextCreateImage(c.id()) }).expect("a picture")
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("film DIR"));
    let cfg = config::parse("").0;
    let mut e = Engine::new(cfg.clone(), vec![SCREEN]);
    let rest = pt(420.0, 560.0);
    e.pointer_is(0.0, rest);
    // Compressing is slow, so several threads share it.
    let (out, rx) = mpsc::sync_channel::<(u64, Vec<u8>)>(24);
    let rx = Arc::new(Mutex::new(rx));
    std::thread::scope(|s| {
        for _ in 0..6 {
            let (rx, dir) = (rx.clone(), dir.clone());
            s.spawn(move || {
                loop {
                    let next = rx.lock().unwrap().recv();
                    let Ok((ms, mut pixels)) = next else { return };
                    ffi::pooled(|| save(&dir.join(format!("{ms:06}.png")), &mut pixels));
                }
            });
        }
        let mut f = Film {
            board: Board::new(&cfg, SCREEN, FINE),
            labels: Labels::new(&cfg, FINE),
            cfg,
            e,
            t: START,
            desk: Desktop::new(),
            pointer: rest,
            pressed: false,
            clicked: None,
            free_since: 0.0,
            was_free: false,
            caps: vec![],
            words: Default::default(),
            camera: (SCREEN.center(), 1.0),
            going: None,
            asked: None,
            drawn: None,
            land: landscape(),
            last: vec![],
            next: START,
            out,
            shots: 0,
        };
        f.play();
        assert!(f.desk.signed_in && f.desk.place == 4 && f.desk.cards[2].len() == 2 && f.desk.allowed && !f.desk.dialog, "the film did not go as planned");
        println!("{} pictures of {:.1} s", f.shots, f.t - START);
    });
}

// --- Drawing --------------------------------------------------------------------------------

/// A picture to draw on, in points from the top left.
struct Ink(Cf);

impl Ink {
    fn on(pixels: &mut [u8]) -> Ink {
        let c = context(pixels);
        unsafe {
            CGContextTranslateCTM(c.id(), 0.0, PX.1 as f64);
            CGContextScaleCTM(c.id(), SCALE, -SCALE);
            CGContextSetInterpolationQuality(c.id(), 3);
        }
        Ink(c)
    }
    fn color(&self, c: Color) {
        unsafe { CGContextSetRGBFillColor(self.0.id(), c[0], c[1], c[2], c[3]) };
    }
    fn fill(&self, r: Rect, c: Color) {
        self.color(c);
        unsafe { CGContextFillRect(self.0.id(), r) };
    }
    fn path(&self, r: Rect, round: f64) {
        let round = round.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
        let p = Cf::own(unsafe { CGPathCreateWithRoundedRect(r, round, round, NIL) }).expect("a path");
        unsafe { CGContextAddPath(self.0.id(), p.id()) };
    }
    fn round(&self, r: Rect, round: f64, c: Color) {
        self.color(c);
        self.path(r, round);
        unsafe { CGContextFillPath(self.0.id()) };
    }
    fn framed(&self, r: Rect, round: f64, c: Color, line: Color, width: f64) {
        self.round(r, round, c);
        self.path(r, round);
        unsafe {
            CGContextSetRGBStrokeColor(self.0.id(), line[0], line[1], line[2], line[3]);
            CGContextSetLineWidth(self.0.id(), width);
            CGContextStrokePath(self.0.id());
        }
    }
    fn wave(&self, r: Rect, phase: f64, c: Color) {
        self.color(c);
        unsafe {
            CGContextMoveToPoint(self.0.id(), r.x, r.bottom());
            for i in 0..=60 {
                let x = i as f64 / 60.0;
                CGContextAddLineToPoint(self.0.id(), r.x + r.w * x, r.y + 9.0 * (x * 11.0 + phase).sin());
            }
            CGContextAddLineToPoint(self.0.id(), r.right(), r.bottom());
            CGContextClosePath(self.0.id());
            CGContextFillPath(self.0.id());
        }
    }
    fn shadow(&self, blur: f64, dark: f64) {
        let c = ffi::color([0.0, 0.0, 0.0, dark]);
        unsafe { CGContextSetShadowWithColor(self.0.id(), pt(0.0, -blur / 3.0), blur, if blur > 0.0 { c.id() } else { NIL }) };
    }
    fn clipped(&self, r: Rect, round: f64, f: impl FnOnce()) {
        unsafe { CGContextSaveGState(self.0.id()) };
        self.path(r, round);
        unsafe { CGContextClip(self.0.id()) };
        f();
        unsafe { CGContextRestoreGState(self.0.id()) };
    }
    fn zoomed(&self, zoom: f64, mid: Point, f: impl FnOnce()) {
        unsafe {
            CGContextSaveGState(self.0.id());
            CGContextTranslateCTM(self.0.id(), SCREEN.w / 2.0, SCREEN.h / 2.0);
            CGContextScaleCTM(self.0.id(), zoom, zoom);
            CGContextTranslateCTM(self.0.id(), -mid.x, -mid.y);
        }
        f();
        unsafe { CGContextRestoreGState(self.0.id()) };
    }
    fn image(&self, img: &Cf, r: Rect) {
        unsafe {
            CGContextSaveGState(self.0.id());
            CGContextTranslateCTM(self.0.id(), r.x, r.bottom());
            CGContextScaleCTM(self.0.id(), 1.0, -1.0);
            CGContextDrawImage(self.0.id(), Rect::new(0.0, 0.0, r.w, r.h), img.id());
            CGContextRestoreGState(self.0.id());
        }
    }
    /// `at` is on the line that letters stand on; `part` of the text is to its left.
    fn text(&self, s: &str, font: &str, size: f64, c: Color, at: Point, part: f64) {
        if s.is_empty() {
            return;
        }
        unsafe {
            let f = Cf::own(CTFontCreateWithName(cfstr(font).id(), size, std::ptr::null())).expect("a font");
            let attrs = ffi::dictionary(&[(kCTFontAttributeName, f.id()), (kCTForegroundColorAttributeName, ffi::color(c).id())]);
            let s = Cf::own(CFAttributedStringCreate(NIL, cfstr(s).id(), attrs.id())).expect("a text");
            let line = Cf::own(CTLineCreateWithAttributedString(s.id())).expect("a line");
            let w = CTLineGetTypographicBounds(line.id(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            CGContextSaveGState(self.0.id());
            CGContextTranslateCTM(self.0.id(), at.x - w * part, at.y);
            CGContextScaleCTM(self.0.id(), 1.0, -1.0);
            CGContextSetTextPosition(self.0.id(), 0.0, 0.0);
            CTLineDraw(line.id(), self.0.id());
            CGContextRestoreGState(self.0.id());
        }
    }
    fn arrow(&self, p: Point) {
        let shape = [(0.0, 0.0), (0.0, 16.5), (3.9, 12.9), (6.5, 18.9), (9.0, 17.8), (6.4, 11.9), (11.7, 11.9)];
        for fill in [false, true] {
            unsafe {
                CGContextMoveToPoint(self.0.id(), p.x, p.y);
                shape[1..].iter().for_each(|s| CGContextAddLineToPoint(self.0.id(), p.x + s.0 * 1.15, p.y + s.1 * 1.15));
                CGContextClosePath(self.0.id());
                if fill {
                    self.color(rgb(0x0d0d12));
                    CGContextFillPath(self.0.id());
                } else {
                    CGContextSetRGBStrokeColor(self.0.id(), 1.0, 1.0, 1.0, 1.0);
                    CGContextSetLineWidth(self.0.id(), 2.6);
                    CGContextStrokePath(self.0.id());
                }
            }
        }
    }
}

fn context(pixels: &mut [u8]) -> Cf {
    unsafe {
        let space = Cf::own(CGColorSpaceCreateDeviceRGB()).expect("a color space");
        Cf::own(CGBitmapContextCreate(pixels.as_mut_ptr(), PX.0, PX.1, 8, PX.0 * 4, space.id(), 1)).expect("a picture")
    }
}

fn save(path: &Path, pixels: &mut [u8]) {
    let c = context(pixels);
    let img = Cf::own(unsafe { CGBitmapContextCreateImage(c.id()) }).expect("a picture");
    assert!(ffi::save_png(&img, &path.to_string_lossy()), "{} was not saved", path.display());
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> Id;
    fn CGBitmapContextCreate(data: *mut u8, w: usize, h: usize, bits: usize, row: usize, space: Id, info: u32) -> Id;
    fn CGBitmapContextCreateImage(c: Id) -> Id;
    fn CGContextSetInterpolationQuality(c: Id, q: i32);
    fn CGContextDrawImage(c: Id, r: Rect, i: Id);
    fn CGContextTranslateCTM(c: Id, x: f64, y: f64);
    fn CGContextScaleCTM(c: Id, x: f64, y: f64);
    fn CGContextSaveGState(c: Id);
    fn CGContextRestoreGState(c: Id);
    fn CGContextClip(c: Id);
    fn CGContextSetRGBFillColor(c: Id, r: f64, g: f64, b: f64, a: f64);
    fn CGContextSetRGBStrokeColor(c: Id, r: f64, g: f64, b: f64, a: f64);
    fn CGContextSetShadowWithColor(c: Id, offset: Point, blur: f64, color: Id);
    fn CGContextFillRect(c: Id, r: Rect);
    fn CGPathCreateWithRoundedRect(r: Rect, w: f64, h: f64, m: Id) -> Id;
    fn CGContextAddPath(c: Id, p: Id);
    fn CGContextMoveToPoint(c: Id, x: f64, y: f64);
    fn CGContextAddLineToPoint(c: Id, x: f64, y: f64);
    fn CGContextClosePath(c: Id);
    fn CGContextFillPath(c: Id);
    fn CGContextStrokePath(c: Id);
    fn CGContextSetLineWidth(c: Id, w: f64);
    fn CGContextSetTextPosition(c: Id, x: f64, y: f64);
    fn CTFontCreateWithName(n: Id, size: f64, m: *const std::ffi::c_void) -> Id;
    fn CFAttributedStringCreate(a: Id, s: Id, attrs: Id) -> Id;
    fn CTLineCreateWithAttributedString(s: Id) -> Id;
    fn CTLineGetTypographicBounds(l: Id, asc: *mut f64, desc: *mut f64, lead: *mut f64) -> f64;
    fn CTLineDraw(l: Id, c: Id);
    static kCTFontAttributeName: Id;
    static kCTForegroundColorAttributeName: Id;
}
