//! The grid and the sign of free mode, drawn once by Core Animation and kept ready: showing the grid
//! is a matter of ordering a window in. The windows let clicks through and never take the keyboard.

use crate::config::{Color, Config, N};
use crate::engine::View;
use crate::ffi::{self, Canvas, Cf, Id, NIL, msg, name};
use crate::geom::{Point, Rect, pt};
use crate::hints::Mark;
use std::cell::Cell;

/// Above menus, the Dock, and dialogs. What is above permission alerts too is in `above.rs`.
pub const LEVEL: i64 = 1001;
const WHITE: [f64; 4] = [1.0; 4];
/// Drawn twice, as letters are, this is half transparent.
const FAINT: [f64; 4] = [1.0, 1.0, 1.0, 0.5];

struct Layer(Cf);

impl Layer {
    fn new() -> Layer {
        let l = Layer(Cf::keep(msg!(Id; ffi::class(c"CALayer"), c"layer")).expect("a layer"));
        msg!((); l.0.id(), c"setAnchorPoint:", Point = pt(0.0, 0.0));
        l
    }
    fn add(&self, l: &Layer) {
        msg!((); self.0.id(), c"addSublayer:", Id = l.0.id());
    }
    fn frame(&self, r: Rect) {
        msg!((); self.0.id(), c"setFrame:", Rect = r);
    }
    fn fill(&self, c: Color) {
        msg!((); self.0.id(), c"setBackgroundColor:", Id = ffi::color(c).id());
    }
    fn picture(&self, img: &Cf, scale: f64) {
        msg!((); self.0.id(), c"setContents:", Id = img.id());
        msg!((); self.0.id(), c"setContentsScale:", f64 = scale);
        // Never stretched: cells differ by a pixel where the display does not divide evenly.
        msg!((); self.0.id(), c"setContentsGravity:", Id = name!("topLeft"));
        msg!((); self.0.id(), c"setMasksToBounds:", bool = true);
    }
    fn hidden(&self, h: bool) {
        msg!((); self.0.id(), c"setHidden:", bool = h);
    }
    fn opacity(&self, o: f64) {
        msg!((); self.0.id(), c"setOpacity:", f32 = o as f32);
    }
    fn round(&self, r: f64) {
        msg!((); self.0.id(), c"setCornerRadius:", f64 = r);
    }
}

/// Change layers without the animations that they would make of it.
fn at_once(f: impl FnOnce()) {
    let t = ffi::class(c"CATransaction");
    msg!((); t, c"begin");
    msg!((); t, c"setDisableActions:", bool = true);
    f();
    msg!((); t, c"commit");
}

/// A clear, click-through window above everything, on every Space.
struct Window(Cf);

impl Window {
    fn new(r: Rect, root: &Layer) -> Window {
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
    fn show(&self, on: bool) {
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

/// The grid of one display.
pub struct Board {
    frame: Rect,
    root: Layer,
    /// The two letters of every second-level cell, column by column.
    names: Vec<[Layer; 2]>,
    /// The color of the picked column or cell.
    pick: Layer,
    /// Marks the picked second-level cell and names the cells inside it.
    fine: Layer,
    dot: Layer,
    /// Whose letters are hidden, because those of `fine` are in their place.
    bare: Cell<Option<usize>>,
}

/// To whole pixels, so that lines are sharp.
fn snap(r: Rect, scale: f64) -> Rect {
    let s = |v: f64| (v * scale).round() / scale;
    let (x, y) = (s(r.x), s(r.y));
    Rect::new(x, y, s(r.right()) - x, s(r.bottom()) - y)
}

/// White lines across `area`, each at its place and as strong as it says. They do not cross but stop at
/// each other: where they crossed, they would be brighter.
fn mesh(c: &Canvas, area: Rect, xs: &[(f64, f64)], ys: &[(f64, f64)], width: f64) {
    let half = width / 2.0;
    let line = |r: Rect, a: f64| c.fill(snap(r, 1.0), [1.0, 1.0, 1.0, a]);
    for (y, a) in ys {
        line(Rect::new(area.x, y - half, area.w, width), *a);
    }
    for (x, a) in xs {
        let mut top = area.y;
        for end in ys.iter().map(|y| y.0 - half).chain([area.bottom()]) {
            if end > top {
                line(Rect::new(x - half, top, width, end - top), *a);
            }
            top = end + width;
        }
    }
}

impl Board {
    pub fn new(cfg: &Config, frame: Rect, scale: f64) -> Board {
        let [l1, l2, l3] = &cfg.levels;
        let whole = Rect::new(0.0, 0.0, frame.w, frame.h);
        // Core Animation counts from the bottom left.
        let flip = |r: Rect, h: f64| Rect::new(r.x, h - r.y - r.h, r.w, r.h);
        let root = Layer::new();
        root.frame(whole);
        // Below everything else: the colors, lines and letters of what has been picked stay as they are.
        let pick = Layer::new();
        pick.fill(cfg.pick);
        pick.hidden(true);
        root.add(&pick);

        // Lines are the same in every column: one picture for all.
        let column = whole.cell(l1.cols, l1.rows, 0);
        let (pw, ph) = ((column.w * scale).ceil(), (column.h * scale).ceil());
        let px = Rect::new(0.0, 0.0, column.w * scale, column.h * scale);
        let c = Canvas::new(pw as usize, ph as usize);
        let white = |a: f64| [1.0, 1.0, 1.0, a];
        // The border goes around, half of it on either side of the edge.
        let edge = (cfg.n(N::Border) * scale / 2.0).round();
        let inside = Rect::new(edge, edge, (px.w - edge * 2.0).max(0.0), (px.h - edge * 2.0).max(0.0));
        let (bold, fine) = (cfg.n(N::Lines), cfg.n(N::FineLines));
        let lines = |long: f64, n: usize, each: usize| -> Vec<(f64, f64)> {
            (1..n * each).map(|i| (long * i as f64 / (n * each) as f64, if i % each == 0 { bold } else { fine })).collect()
        };
        mesh(&c, inside, &lines(px.w, l2.cols, l3.cols), &lines(px.h, l2.rows, l3.rows), scale);
        if edge > 0.0 {
            c.fill(Rect::new(0.0, 0.0, px.w, edge), white(bold));
            c.fill(Rect::new(0.0, px.h - edge, px.w, edge), white(bold));
            c.fill(Rect::new(0.0, edge, edge, inside.h), white(bold));
            c.fill(Rect::new(px.w - edge, edge, edge, inside.h), white(bold));
        }
        let first = px.cell(l2.cols, l2.rows, 0);
        let size = (first.h * cfg.n(N::Text)).min(first.w * 0.45);
        let shared = c.picture();
        let side = (size * 2.0).ceil();
        let letter = |k: &(char, u16)| {
            let g = Canvas::new(side as usize, side as usize);
            g.letter(&k.0.to_string(), &cfg.font, size, pt(side / 2.0, side / 2.0), WHITE, 4.0 * scale);
            g.picture()
        };
        let second: Vec<Cf> = l2.keys.iter().map(letter).collect();
        // From the middle of one letter to that of the other. A letter of these fonts is 0.6 of its size wide.
        let wide = size * 0.6 / scale;
        // Letters look centered a touch above and to the right of the middle.
        let nudge = pt(0.5, -1.0);
        let apart = wide + ((first.w / scale / 2.0 - wide) * cfg.n(N::Spread)).max(0.0);

        let mut names = vec![];
        for (i, k) in l1.keys.iter().enumerate() {
            let at = snap(whole.cell(l1.cols, l1.rows, i), scale);
            let l = Layer::new();
            l.frame(flip(at, frame.h));
            let tint = cfg.colors.get(i % cfg.colors.len().max(1)).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
            l.fill([tint[0], tint[1], tint[2], tint[3] * cfg.n(N::Tint)]);
            l.picture(&shared, scale);
            // This column's own letter on every row, and beside it the row's.
            let own = letter(k);
            for (j, row) in second.iter().enumerate() {
                let cell = Rect::new(0.0, 0.0, at.w, at.h).cell(l2.cols, l2.rows, j);
                let s = side / scale;
                names.push([(&own, -0.5), (row, 0.5)].map(|(g, x)| {
                    let letter = Layer::new();
                    letter.picture(g, scale);
                    letter.frame(flip(snap(Rect::new(cell.center().x + nudge.x + apart * x - s / 2.0, cell.center().y + nudge.y - s / 2.0, s, s), scale), at.h));
                    l.add(&letter);
                    letter
                }));
            }
            root.add(&l);
        }

        // The last level, for whichever cell gets picked.
        let c = Canvas::new(first.w.ceil() as usize + 1, first.h.ceil() as usize + 1);
        let cell = Rect::new(0.0, 0.0, first.w, first.h);
        let lines = |long: f64, n: usize| -> Vec<(f64, f64)> { (0..=n).map(|i| (long * i as f64 / n as f64, bold)).collect() };
        mesh(&c, cell, &lines(cell.w, l3.cols), &lines(cell.h, l3.rows), scale);
        for (i, k) in l3.keys.iter().enumerate() {
            let r = cell.cell(l3.cols, l3.rows, i);
            let size = (r.h * cfg.n(N::FineText)).min(r.w * 0.9);
            c.letter(&k.0.to_string(), &cfg.font, size, r.center(), FAINT, 0.0);
        }
        let fine = Layer::new();
        fine.picture(&c.picture(), scale);
        fine.hidden(true);
        root.add(&fine);

        let dot = Layer::new();
        dot.round(3.5);
        dot.fill(cfg.dot);
        dot.hidden(true);
        root.add(&dot);
        Board { frame, root, names, pick, fine, dot, bare: Cell::new(None) }
    }

    /// Show how far the picking has come. Call inside `at_once`.
    fn update(&self, cfg: &Config, path: &[usize], aim: Option<Point>) {
        let whole = Rect::new(0.0, 0.0, self.frame.w, self.frame.h);
        let [l1, l2, _] = &cfg.levels;
        self.root.opacity(cfg.n(N::Opacity));
        let place = |l: &Layer, r: Rect| l.frame(Rect::new(r.x, self.frame.h - r.y - r.h, r.w, r.h));
        self.pick.hidden(path.is_empty());
        self.fine.hidden(path.len() < 2);
        // The letters of the picked cell would shine through the small ones.
        let bare = if let [a, b, ..] = path { Some(a * l2.cols * l2.rows + b) } else { None };
        let was = self.bare.replace(bare);
        if was != bare {
            let hide = |i: Option<usize>, h| i.and_then(|i| self.names.get(i)).into_iter().flatten().for_each(|l| l.hidden(h));
            hide(was, false);
            hide(bare, true);
        }
        match path {
            [] => {}
            [a] => place(&self.pick, whole.cell(l1.cols, l1.rows, *a)),
            [a, b, ..] => {
                let cell = whole.cell(l1.cols, l1.rows, *a).cell(l2.cols, l2.rows, *b);
                place(&self.pick, cell);
                place(&self.fine, cell);
            }
        }
        self.dot.hidden(aim.is_none());
        if let Some(p) = aim {
            self.dot.frame(Rect::new(p.x - self.frame.x - 3.5, self.frame.h - (p.y - self.frame.y) - 3.5, 7.0, 7.0));
        }
    }

    /// A picture of the board over a plain background, for looking at it without showing it.
    pub fn snapshot(&self, cfg: &Config, path: &[usize], aim: Option<Point>, scale: f64, back: Color) -> Cf {
        at_once(|| self.update(cfg, path, aim));
        let c = Canvas::new((self.frame.w * scale) as usize, (self.frame.h * scale) as usize);
        c.fill(Rect::new(0.0, 0.0, self.frame.w * scale, self.frame.h * scale), back);
        c.layers(self.root.0.id(), scale);
        c.picture()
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
        let (root, layer) = (Layer::new(), Layer::new());
        let side = size * PULSE;
        root.frame(Rect::new(0.0, 0.0, side, side));
        msg!((); layer.0.id(), c"setAnchorPoint:", Point = pt(0.5, 0.5));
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
        let a = msg!(Id; ffi::class(c"CABasicAnimation"), c"animationWithKeyPath:", Id = name!("transform.scale"));
        let n = |v: f64| msg!(Id; ffi::class(c"NSNumber"), c"numberWithDouble:", f64 = v);
        msg!((); a, c"setFromValue:", Id = n(PULSE));
        msg!((); a, c"setToValue:", Id = n(1.0));
        msg!((); a, c"setDuration:", f64 = 0.22);
        msg!((); self.layer.0.id(), c"addAnimation:forKey:", Id = a, Id = name!("pulse"));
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

    /// The labels over boxes where the targets are.
    pub fn snapshot(&self, screen: Rect, scale: f64, found: &[Rect], back: Color) -> Cf {
        let c = Canvas::new((screen.w * scale) as usize, (screen.h * scale) as usize);
        c.fill(Rect::new(0.0, 0.0, screen.w * scale, screen.h * scale), back);
        for t in found {
            c.fill(Rect::new((t.x - screen.x) * scale, (t.y - screen.y) * scale, t.w * scale, t.h * scale), [0.2, 0.4, 0.7, 0.18]);
        }
        c.layers(self.root.0.id(), scale);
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

pub struct Overlay {
    /// Made when first needed.
    gauge: Option<(Gauge, Window)>,
    /// In the engine's order of displays.
    boards: Vec<(Board, Window)>,
    ring: (Ring, Window),
    labels: (Labels, Window),
    screens: Vec<Rect>,
    shown: View,
}

impl Overlay {
    /// `screens` must be sorted as the engine sorts them.
    pub fn new(cfg: &Config, screens: &[(Rect, f64)]) -> Overlay {
        let mut boards = vec![];
        for (r, scale) in screens {
            at_once(|| {
                let b = Board::new(cfg, *r, *scale);
                let w = Window::new(*r, &b.root);
                boards.push((b, w));
            });
        }
        let mut more = None;
        at_once(|| {
            let ring = Ring::new(cfg);
            let labels = Labels::new(cfg, screens.iter().map(|s| s.1).fold(1.0, f64::max));
            let (w, v) = (Window::new(ring.around(Point::default()), &ring.root), Window::new(screens.first().map_or(Rect::new(0.0, 0.0, 1.0, 1.0), |s| s.0), &labels.root));
            more = Some(((ring, w), (labels, v)));
        });
        let (ring, labels) = more.expect("just made");
        Overlay { gauge: None, boards, ring, labels, screens: screens.iter().map(|s| s.0).collect(), shown: View::default() }
    }

    pub fn show(&mut self, cfg: &Config, v: View, marks: &[Mark], pointer: Point) {
        let ring = cfg.n(N::RingSize) > 0.0;
        if v.free && ring {
            self.ring.1.place(self.ring.0.around(pointer));
        }
        if v == self.shown {
            return;
        }
        let screen = |v: &View| v.grid.as_ref().map(|g| g.screen);
        let (was, is) = (screen(&self.shown), screen(&v));
        if let Some((g, b)) = v.grid.as_ref().and_then(|g| Some((g, self.boards.get(g.screen)?))) {
            at_once(|| b.0.update(cfg, &g.path, g.aim));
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
        let count = |s: &&Rect| marks.iter().filter(|m| s.contains(m.at)).count();
        let Some(screen) = self.screens.iter().max_by_key(count).copied() else { return };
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
        at_once(|| self.boards.iter().for_each(|b| b.0.root.opacity(cfg.n(N::Opacity))));
    }
}
