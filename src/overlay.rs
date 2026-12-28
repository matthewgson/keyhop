//! The grid and the sign of free mode, drawn once by Core Animation and kept ready: showing the grid
//! is a matter of ordering a window in. The windows let clicks through and never take the keyboard.

use crate::board::{Board, Hit, snap};
use crate::config::{Color, Config, N};
use crate::engine::{Button, View};
use crate::ffi::{self, Canvas, Cf, Id, NIL, msg};
use crate::geom::{Point, Rect, pt};
use crate::hints::{Mark, Target};
use crate::layer::{EVEN, Layer, at_once, pace};

/// Above menus, the Dock, and dialogs. What is above permission alerts too is in `above.rs`.
pub const LEVEL: i64 = 1001;
const WHITE: Color = [1.0; 4];

/// A clear, click-through window above everything, on every Space.
pub struct Window(Cf);

impl Window {
    pub fn new(r: Rect, root: &Layer) -> Window {
        let w = msg!(Id; ffi::class(c"NSWindow"), c"alloc");
        let w = msg!(Id; w, c"initWithContentRect:styleMask:backing:defer:", Rect = ffi::to_appkit(r), u64 = 0, u64 = 2, bool = false);
        let w = Window(Cf::own(w).expect("a window"));
        let id = w.0.id();
        msg!((); id, c"setReleasedWhenClosed:", bool = false);
        msg!((); id, c"setOpaque:", bool = false);
        msg!((); id, c"setHasShadow:", bool = false);
        msg!((); id, c"setBackgroundColor:", Id = msg!(Id; ffi::class(c"NSColor"), c"clearColor"));
        msg!((); id, c"setIgnoresMouseEvents:", bool = true);
        msg!((); id, c"setLevel:", i64 = LEVEL);
        msg!((); id, c"setAnimationBehavior:", i64 = 2);
        // On every Space, over full-screen apps, unmoved by Mission Control, out of Cmd-`.
        msg!((); id, c"setCollectionBehavior:", u64 = 1 | 1 << 4 | 1 << 6 | 1 << 8);
        let view = msg!(Id; id, c"contentView");
        msg!((); view, c"setWantsLayer:", bool = true);
        msg!((); msg!(Id; view, c"layer"), c"addSublayer:", Id = root.0.id());
        crate::above::put(id);
        w
    }
    pub fn show(&self, on: bool) {
        if on { msg!((); self.0.id(), c"orderFrontRegardless") } else { msg!((); self.0.id(), c"orderOut:", Id = NIL) }
    }
    fn cover(&self, r: Rect) {
        msg!((); self.0.id(), c"setFrame:display:", Rect = ffi::to_appkit(r), bool = false);
    }
    fn place(&self, r: Rect) {
        msg!((); self.0.id(), c"setFrameOrigin:", Point = pt(ffi::to_appkit(r).x, ffi::to_appkit(r).y));
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        msg!((); self.0.id(), c"orderOut:", Id = NIL);
        msg!((); self.0.id(), c"close");
    }
}

/// A ring around the pointer: free mode is on.
pub struct Ring {
    layer: Layer,
    root: Layer,
    size: f64,
}

/// The ring comes in from this many times its size, which leads the eye to the pointer.
const PULSE: f64 = 3.0;

impl Ring {
    pub fn new(cfg: &Config) -> Ring {
        let size = cfg.n(N::RingSize);
        let (root, layer) = (Layer::new(), Layer::centered());
        let side = size * PULSE;
        root.frame(Rect::new(0.0, 0.0, side, side));
        layer.frame(Rect::new((side - size) / 2.0, (side - size) / 2.0, size, size));
        layer.round(size / 2.0);
        msg!((); layer.0.id(), c"setBorderWidth:", f64 = (size / 13.0).max(2.0));
        root.add(&layer);
        let r = Ring { layer, root, size };
        r.ink(cfg.ring);
        r
    }
    fn ink(&self, c: Color) {
        self.layer.fill([c[0], c[1], c[2], c[3] * 0.25]);
        msg!((); self.layer.0.id(), c"setBorderColor:", Id = ffi::color(c).id());
    }
    fn around(&self, p: Point) -> Rect {
        let side = (self.size * PULSE).max(1.0);
        Rect::new(p.x - side / 2.0, p.y - side / 2.0, side, side)
    }
    fn pulse(&self) {
        self.layer.grow(PULSE, 1.0, pace(0.0, 0.22, EVEN));
    }
    /// The ring over dark and light, free and with a button held.
    pub fn snapshot(&self, cfg: &Config) -> Cf {
        let side = self.size * PULSE;
        let all = Canvas::new((side * 8.0) as usize, (side * 2.0) as usize);
        for (i, (back, c)) in [(0.1, cfg.ring), (1.0, cfg.ring), (0.1, cfg.ring_down), (1.0, cfg.ring_down)].into_iter().enumerate() {
            at_once(|| self.ink(c));
            all.fill(Rect::new(i as f64 * side * 2.0, 0.0, side * 2.0, side * 2.0), [back, back, back, 1.0]);
            at_once(|| self.root.frame(Rect::new(i as f64 * side, 0.0, side, side)));
            all.layer_at(self.root.0.id(), 2.0, pt(i as f64 * side, 0.0));
        }
        all.picture()
    }
}

/// The labels of hints. Layers are kept and used again, because making them is what takes time.
pub struct Labels {
    root: Layer,
    letters: Vec<Cf>,
    tags: Vec<Tag>,
    scale: f64,
    /// Of one letter.
    cell: (f64, f64),
}
struct Tag {
    back: Layer,
    letters: Vec<Layer>,
}

impl Labels {
    pub fn new(cfg: &Config, scale: f64) -> Labels {
        let size = cfg.n(N::LabelSize);
        let (w, h) = ((size * 0.66 * scale).ceil(), (size * 1.3 * scale).ceil());
        let letter = |k: &(char, u16)| {
            let c = Canvas::new(w as usize, h as usize);
            c.letter(&k.0.to_string(), &cfg.label_font, size * scale, pt(w / 2.0, h / 2.0), cfg.label_text, 0.0);
            c.picture()
        };
        Labels { root: Layer::new(), letters: cfg.hint_keys.iter().map(letter).collect(), tags: vec![], scale, cell: (w / scale, h / scale) }
    }

    /// Put a label on every mark. Call inside `at_once`.
    pub fn fill(&mut self, cfg: &Config, screen: Rect, marks: &[Mark]) {
        self.root.frame(Rect::new(0.0, 0.0, screen.w, screen.h));
        let (cw, h) = self.cell;
        while self.tags.len() < marks.len() {
            let back = Layer::new();
            back.fill(cfg.label);
            back.round(3.0);
            msg!((); back.0.id(), c"setBorderWidth:", f64 = 0.5);
            msg!((); back.0.id(), c"setBorderColor:", Id = ffi::color([0.0, 0.0, 0.0, 0.45]).id());
            self.root.add(&back);
            self.tags.push(Tag { back, letters: vec![] });
        }
        for (tag, m) in self.tags.iter_mut().zip(marks) {
            while tag.letters.len() < m.label.len() {
                let l = Layer::new();
                l.frame(Rect::new(3.0 + cw * tag.letters.len() as f64, 0.0, cw, h));
                tag.back.add(&l);
                tag.letters.push(l);
            }
            for (i, l) in tag.letters.iter().enumerate() {
                l.hidden(i >= m.label.len());
                if let Some(k) = m.label.get(i) {
                    l.picture(&self.letters[*k], self.scale);
                }
            }
            let w = cw * m.label.len() as f64 + 6.0;
            // Around the point of the click, but never cut off by the edge of the screen.
            let x = (m.at.x - screen.x - w / 2.0).clamp(0.0, (screen.w - w).max(0.0));
            let y = (screen.h - (m.at.y - screen.y) - h / 2.0).clamp(0.0, (screen.h - h).max(0.0));
            tag.back.frame(snap(Rect::new(x, y, w, h), self.scale));
        }
    }

    /// Leave only the labels that go on from what has been typed. Call inside `at_once`.
    pub fn typed(&self, marks: &[Mark], typed: &[usize]) {
        for (i, tag) in self.tags.iter().enumerate() {
            let on = marks.get(i).is_some_and(|m| m.label.starts_with(typed));
            tag.back.hidden(!on);
            tag.letters.iter().enumerate().for_each(|(i, l)| l.opacity(if i < typed.len() { 0.3 } else { 1.0 }));
        }
    }

    pub fn root(&self) -> &Layer {
        &self.root
    }
    /// The labels over boxes where the targets are.
    pub fn snapshot(&self, screen: Rect, scale: f64, found: &[Target], back: Color) -> Cf {
        let c = Canvas::new((screen.w * scale) as usize, (screen.h * scale) as usize);
        c.fill(Rect::new(0.0, 0.0, screen.w * scale, screen.h * scale), back);
        for t in found.iter().map(|t| t.at) {
            c.fill(Rect::new((t.x - screen.x) * scale, (t.y - screen.y) * scale, t.w * scale, t.h * scale), [0.2, 0.4, 0.7, 0.18]);
        }
        c.layers(self.root().0.id(), scale);
        c.picture()
    }
}

/// What the sign for volume or brightness says.
pub struct Sign<'a> {
    pub bright: bool,
    pub level: Result<f64, &'a str>,
    pub muted: bool,
}

/// How high volume or brightness is: comes up when it changes, and goes by itself.
pub struct Gauge {
    root: Layer,
    panel: Layer,
    icon: Layer,
    track: Layer,
    fill: Layer,
    words: Layer,
}

const GAUGE: (f64, f64) = (250.0, 54.0);
/// From the lower edge of the display.
const GAUGE_UP: f64 = 110.0;

impl Gauge {
    pub fn new(cfg: &Config) -> Gauge {
        let [root, panel, icon, track, fill, words] = [(); 6].map(|()| Layer::new());
        panel.fill([0.07, 0.08, 0.1, 0.96]);
        panel.round(15.0);
        msg!((); panel.0.id(), c"setBorderWidth:", f64 = 1.0);
        msg!((); panel.0.id(), c"setBorderColor:", Id = ffi::color([1.0, 1.0, 1.0, 0.16]).id());
        track.fill([1.0, 1.0, 1.0, 0.2]);
        fill.fill(cfg.ring);
        [&track, &fill].iter().for_each(|l| l.round(3.0));
        [&icon, &track, &fill, &words].iter().for_each(|l| panel.add(l));
        root.add(&panel);
        Gauge { root, panel, icon, track, fill, words }
    }
    /// How wide it has to be. The letters are all 0.6 of their size wide.
    fn width(sign: &Sign) -> f64 {
        sign.level.map_or_else(|why| 62.0 + why.chars().count() as f64 * 13.0 * 0.602 + 20.0, |_| GAUGE.0)
    }
    /// Call inside `at_once`.
    fn update(&self, cfg: &Config, sign: &Sign, scale: f64) {
        let (w, h) = (Self::width(sign), GAUGE.1);
        self.root.frame(Rect::new(0.0, 0.0, w, h));
        self.root.opacity(1.0);
        self.panel.frame(Rect::new(0.0, 0.0, w, h));
        let v = sign.level.unwrap_or(0.0);
        let icon = match (sign.bright, sign.muted, v) {
            (true, ..) if v < 0.5 && sign.level.is_ok() => "sun.min.fill",
            (true, ..) => "sun.max.fill",
            (_, false, v) if v > 0.66 => "speaker.wave.3.fill",
            (_, false, v) if v > 0.33 => "speaker.wave.2.fill",
            (_, false, v) if v > 0.0 => "speaker.wave.1.fill",
            _ => "speaker.slash.fill",
        };
        if let Some((img, size)) = ffi::symbol(icon, 21.0, scale, WHITE) {
            // The waves grow to the right of a speaker that stays where it is.
            let x = if sign.bright { 31.0 - size.x / 2.0 } else { 18.0 };
            self.icon.picture(&img, scale);
            self.icon.frame(snap(Rect::new(x, (h - size.y) / 2.0, size.x, size.y), scale));
        }
        self.track.hidden(sign.level.is_err());
        self.fill.hidden(v <= 0.0);
        let (left, long) = (60.0, w - 60.0 - 56.0);
        self.track.frame(Rect::new(left, h / 2.0 - 3.0, long, 6.0));
        // Never narrower than its two round ends.
        self.fill.frame(Rect::new(left, h / 2.0 - 3.0, (long * v).max(6.0), 6.0));
        // What is muted is still there, but not to be heard.
        self.fill.opacity(if sign.muted { 0.35 } else { 1.0 });
        let (text, area) = match sign.level {
            Ok(v) => (format!("{:.0}", v * 100.0), Rect::new(w - 52.0, 0.0, 44.0, h)),
            Err(why) => (why.to_string(), Rect::new(54.0, 0.0, w - 62.0, h)),
        };
        let c = Canvas::new((area.w * scale) as usize, (area.h * scale) as usize);
        c.letter(&text, &cfg.label_font, 13.0 * scale, pt(area.w * scale / 2.0, area.h * scale / 2.0), WHITE, 0.0);
        self.words.picture(&c.picture(), scale);
        self.words.frame(area);
    }
    fn place(sign: &Sign, screen: Rect) -> Rect {
        let w = Self::width(sign);
        Rect::new(screen.x + ((screen.w - w) / 2.0).round(), screen.bottom() - GAUGE_UP - GAUGE.1, w, GAUGE.1)
    }
    /// Several of them over dark and light.
    pub fn snapshot(cfg: &Config, signs: &[Sign]) -> Cf {
        let (scale, wide) = (2.0, signs.iter().map(Self::width).fold(0.0, f64::max) + 40.0);
        let all = Canvas::new((wide * 2.0 * scale) as usize, (signs.len() as f64 * 80.0 * scale) as usize);
        for (i, back) in [[0.12, 0.13, 0.16, 1.0], [0.97, 0.97, 0.97, 1.0]].into_iter().enumerate() {
            all.fill(Rect::new(i as f64 * wide * scale, 0.0, wide * scale, all.h), back);
            for (j, sign) in signs.iter().enumerate() {
                let g = Gauge::new(cfg);
                at_once(|| g.update(cfg, sign, scale));
                all.layer_at(g.root.0.id(), scale, pt(i as f64 * wide + 20.0, (signs.len() - 1 - j) as f64 * 80.0 + 13.0));
            }
        }
        all.picture()
    }
}

/// How long the effects of the grid take, in seconds.
fn effects(cfg: &Config) -> f64 {
    cfg.n(N::Effects) / 1000.0
}

pub struct Overlay {
    /// Made when first needed.
    gauge: Option<(Gauge, Window)>,
    /// The ring where the grid has clicked. Made when first needed.
    hit: Option<(Hit, Window)>,
    /// In the engine's order of displays.
    boards: Vec<(Board, Window)>,
    ring: (Ring, Window),
    labels: (Labels, Window),
    screens: Vec<(Rect, f64)>,
    /// Which grid the boards show.
    which: usize,
    shown: View,
}

impl Overlay {
    /// `screens` must be sorted as the engine sorts them.
    pub fn new(cfg: &Config, screens: &[(Rect, f64)]) -> Overlay {
        let mut more = None;
        at_once(|| {
            let ring = Ring::new(cfg);
            let labels = Labels::new(cfg, screens.iter().map(|s| s.1).fold(1.0, f64::max));
            let (w, v) = (Window::new(ring.around(Point::default()), &ring.root), Window::new(screens.first().map_or(Rect::new(0.0, 0.0, 1.0, 1.0), |s| s.0), &labels.root));
            more = Some(((ring, w), (labels, v)));
        });
        let (ring, labels) = more.expect("just made");
        let mut o = Overlay { gauge: None, hit: None, boards: vec![], ring, labels, screens: screens.to_vec(), which: cfg.which, shown: View::default() };
        o.make_boards(cfg);
        o
    }

    fn make_boards(&mut self, cfg: &Config) {
        self.which = cfg.which;
        self.boards.clear();
        for (r, scale) in &self.screens {
            at_once(|| {
                let b = Board::new(cfg, *r, *scale);
                let w = Window::new(*r, b.root());
                self.boards.push((b, w));
            });
        }
    }

    pub fn show(&mut self, cfg: &Config, v: View, marks: &[Mark], pointer: Point) {
        let ring = cfg.n(N::RingSize) > 0.0;
        if v.free && ring {
            self.ring.1.place(self.ring.0.around(pointer));
        }
        if cfg.which != self.which {
            self.make_boards(cfg);
            self.shown.grid = None;
        }
        if v == self.shown {
            return;
        }
        let screen = |v: &View| v.grid.as_ref().map(|g| g.screen);
        let (was, is) = (screen(&self.shown), screen(&v));
        if let Some((g, b)) = v.grid.as_ref().and_then(|g| Some((g, self.boards.get(g.screen)?))) {
            at_once(|| b.0.go(cfg, &g.path, g.aim, Some((effects(cfg), (was != is).then_some(pointer)))));
        }
        if was != is {
            [(was, false), (is, true)].iter().filter_map(|(i, on)| Some((self.boards.get((*i)?)?, on))).for_each(|(b, on)| b.1.show(*on));
        }
        if v.hints != self.shown.hints {
            self.hints(cfg, v.hints.as_ref(), marks);
        }
        if v.down != self.shown.down {
            at_once(|| self.ring.0.ink(if v.down { cfg.ring_down } else { cfg.ring }));
        }
        if v.free != self.shown.free {
            if v.free {
                self.ring.0.pulse();
            }
            self.ring.1.show(v.free && ring);
        }
        self.shown = v;
    }

    /// The grid has clicked here. Returns after how many seconds to call `hit_over`.
    pub fn hit(&mut self, cfg: &Config, at: Point, b: Button) -> Option<f64> {
        let secs = effects(cfg);
        if secs <= 0.0 {
            return None;
        }
        let r = Rect::new(at.x, at.y, 0.0, 0.0).grown(Hit::SIDE / 2.0);
        let (h, w) = self.hit.get_or_insert_with(|| {
            let h = Hit::new();
            let w = Window::new(r, h.root());
            (h, w)
        });
        w.place(r);
        at_once(|| h.go(if b == Button::Right { cfg.ring_down } else { cfg.ring }, secs));
        w.show(true);
        Some(Hit::long(secs))
    }
    pub fn hit_over(&self) {
        self.hit.iter().for_each(|h| h.1.show(false));
    }

    /// Show how high volume or brightness is, on this display.
    pub fn level(&mut self, cfg: &Config, sign: &Sign, screen: Rect) {
        let r = Gauge::place(sign, screen);
        let (g, w) = self.gauge.get_or_insert_with(|| {
            let g = Gauge::new(cfg);
            let w = Window::new(r, &g.root);
            (g, w)
        });
        let scale = msg!(f64; w.0.id(), c"backingScaleFactor").max(1.0);
        w.cover(r);
        at_once(|| g.update(cfg, sign, scale));
        w.show(true);
    }
    /// Let it fade away, and once it has (`gone`), take it off the screen.
    pub fn level_out(&self, gone: bool) {
        let Some((g, w)) = &self.gauge else { return };
        if gone { w.show(false) } else { g.root.opacity(0.0) }
    }

    fn hints(&mut self, cfg: &Config, now: Option<&(u32, Vec<usize>)>, marks: &[Mark]) {
        let Some((ask, typed)) = now else { return self.labels.1.show(false) };
        let new = self.shown.hints.as_ref().is_none_or(|(a, _)| a != ask);
        // A window is on one display, or at least mostly.
        let count = |s: &Rect| marks.iter().filter(|m| s.contains(m.at)).count();
        let Some(screen) = self.screens.iter().map(|s| s.0).max_by_key(count) else { return };
        at_once(|| {
            if new {
                self.labels.1.cover(screen);
                self.labels.0.fill(cfg, screen, marks);
            }
            self.labels.0.typed(marks, typed);
        });
        self.labels.1.show(true);
    }

    /// Fade the grid now, as the settings window does while a slider moves.
    pub fn strength(&self, cfg: &Config) {
        at_once(|| self.boards.iter().for_each(|b| b.0.root().opacity(cfg.n(N::Opacity))));
    }
}
