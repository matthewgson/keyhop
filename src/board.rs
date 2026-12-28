//! The grid of one display, and what makes it easy to follow: everything but the picked place gets darker,
//! brackets lock on to it, and the letters of the next key pop up inside.

use crate::config::{Color, Config, Level, N};
use crate::ffi::{Canvas, Cf};
use crate::geom::{Point, Rect, pt};
use crate::keys::{column, place};
use crate::layer::{BACK, EVEN, Layer, OUT, at_once, pace};
use std::cell::RefCell;

const WHITE: Color = [1.0; 4];

/// How dark it gets around the first pick, and then around those after it.
const DARK: [f64; 2] = [0.5, 0.42];

/// The first level is drawn in one of two ways. Areas that are columns or rows are long, so
/// each one names itself on every cell. Blocks do it once, large, in the middle.
struct Area {
    layer: Layer,
    /// The large letter of a block, or one for either hand.
    big: Vec<Layer>,
    /// Bright, for whatever moves when it is picked.
    color: Color,
}

/// A small grid with its letters: what the next key can pick.
struct Sheet {
    layer: Layer,
    letters: Vec<Layer>,
    /// How many letters share a cell.
    each: usize,
    /// They are those of either hand, and only one is shown: that of the hand on whose side the place is.
    hands: bool,
}

pub struct Board {
    frame: Rect,
    root: Layer,
    /// Columns and rows of the levels.
    shape: Vec<(usize, usize)>,
    areas: Vec<Area>,
    /// The lines of an area without letters, and with them.
    plain: Cf,
    named: Cf,
    scale: f64,
    /// Both letters of every cell of the second level, area by area. Empty with blocks.
    names: Vec<[Layer; 2]>,
    /// The second level and those after it, each for whichever cell gets picked. Without blocks, the second is in `names`.
    sheets: Vec<Option<Sheet>>,
    /// The color of the picked area or cell.
    pick: Layer,
    veils: Vec<Layer>,
    brackets: [Layer; 8],
    /// Lines from the picked cell to the edges of the display.
    beams: [Layer; 4],
    wave: Layer,
    dot: Layer,
    shown: RefCell<Vec<usize>>,
}

/// To whole pixels, so that lines are sharp.
pub fn snap(r: Rect, scale: f64) -> Rect {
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

/// The picture of one letter, `size` pixels high.
fn glyph(cfg: &Config, k: char, size: f64, (w, h): (f64, f64), ink: Color, glow: f64) -> Cf {
    let c = Canvas::new(w as usize, h as usize);
    c.letter(&k.to_string(), &cfg.font, size, pt(w / 2.0, h / 2.0), ink, glow);
    c.picture()
}

/// Core Animation counts from the bottom left.
fn flip(r: Rect, h: f64) -> Rect {
    Rect::new(r.x, h - r.y - r.h, r.w, r.h)
}

/// The lines of a sheet, and weaker ones for the level after it.
fn net(cfg: &Config, cell: Rect, l: &Level, next: Option<&Level>, scale: f64) -> Cf {
    let px = Rect::new(0.0, 0.0, cell.w * scale, cell.h * scale);
    let c = Canvas::new(px.w.ceil() as usize + 1, px.h.ceil() as usize + 1);
    let at = |long: f64, n: usize, each: usize| -> Vec<(f64, f64)> {
        (0..=n * each).map(|i| (long * i as f64 / (n * each) as f64, cfg.n(if i % each == 0 { N::Lines } else { N::FineLines }))).collect()
    };
    let (cols, rows) = next.map_or((1, 1), |n| (n.cols, n.rows));
    let mut ys = at(px.h, l.rows, rows);
    // Where several keys of one row of the keyboard stand below each other, they are seen as a group.
    let row = |i: usize| l.keys.get(i * l.cols * l.each()).and_then(|k| place(k.1)).map(|p| p.1);
    let joined = |i: &usize| row(*i).is_some() && row(*i) == row(*i - 1);
    if rows == 1 && (1..l.rows).any(|i| !joined(&i)) {
        (1..l.rows).filter(joined).for_each(|i| ys[i].1 = cfg.n(N::FineLines));
    }
    mesh(&c, px, &at(px.w, l.cols, cols), &ys, scale);
    c.picture()
}

/// Where the letter of a cell goes: into its middle, or if it is very long, to its left end, where the large
/// letter of the area does not cover it.
fn letter_at(cell: Rect) -> Point {
    if cell.w > cell.h * 4.0 { pt(cell.x + cell.h * 0.5, cell.center().y) } else { cell.center() }
}

/// Where the letter of key `i` goes when `cell` is divided. In a wide row it stands as far left or right as its
/// key does on the keyboard. Otherwise, keys that share a cell stand side by side in it.
fn spot(l: &Level, cell: Rect, i: usize) -> Point {
    let (n, own) = (l.each(), cell.cell(l.cols, l.rows, i / l.each()));
    let wide = l.cols == 1 && (n > 1 || own.w > own.h * 4.0);
    match column(l.keys[i].1).filter(|_| wide) {
        _ if l.hands() => own.center(),
        Some(c) => own.cell(10, 1, c).center(),
        None if n > 1 => own.cell(n, 1, i % n).center(),
        None => letter_at(own),
    }
}

impl Sheet {
    /// `cell` in points: what is divided. `size` of the letters in pixels.
    fn new(cfg: &Config, cell: Rect, l: &Level, scale: f64, size: f64, ink: Color, glow: f64) -> Sheet {
        let layer = Layer::centered();
        let side = ((size * 0.7 + glow * 2.0).ceil(), (size * 1.1 + glow * 2.0).ceil());
        let letters = l.keys.iter().enumerate().map(|(i, k)| {
            let g = Layer::centered();
            g.picture(&glyph(cfg, k.0, size, side, ink, glow), scale);
            g.frame(flip(around(spot(l, cell, i), side, scale), cell.h));
            layer.add(&g);
            g
        });
        let letters = letters.collect();
        layer.hidden(true);
        Sheet { layer, letters, each: l.each(), hands: l.hands() }
    }
}

/// A frame of `side` pixels with this middle.
fn around(mid: Point, side: (f64, f64), scale: f64) -> Rect {
    let (w, h) = (side.0 / scale, side.1 / scale);
    snap(Rect::new(mid.x - w / 2.0, mid.y - h / 2.0, w, h), scale)
}

/// Corner brackets around `r`, but within `all`: for each corner one part along and one down.
fn brackets(r: Rect, all: Rect) -> [Rect; 8] {
    let thick = if r.w.min(r.h) > 120.0 { 4.0 } else { 2.5 };
    let r = r.grown(thick + 2.0).overlap(all);
    let long = (r.w.min(r.h) * 0.28).clamp(7.0, 44.0);
    let (right, bottom) = (r.right() - thick, r.bottom() - thick);
    [
        Rect::new(r.x, r.y, long, thick),
        Rect::new(r.x, r.y, thick, long),
        Rect::new(r.right() - long, r.y, long, thick),
        Rect::new(right, r.y, thick, long),
        Rect::new(r.x, bottom, long, thick),
        Rect::new(r.x, r.bottom() - long, thick, long),
        Rect::new(r.right() - long, bottom, long, thick),
        Rect::new(right, r.bottom() - long, thick, long),
    ]
}

/// From the sides of `r` to the edges of `all`.
fn beams(r: Rect, all: Rect) -> [Rect; 4] {
    let (m, near) = (r.center(), r.grown(12.0).overlap(all));
    let (x, y) = (m.x - 0.5, m.y - 0.5);
    [
        Rect::new(all.x, y, near.x - all.x, 1.0),
        Rect::new(near.right(), y, (all.right() - near.right()).max(0.0), 1.0),
        Rect::new(x, all.y, 1.0, near.y - all.y),
        Rect::new(x, near.bottom(), 1.0, (all.bottom() - near.bottom()).max(0.0)),
    ]
}

/// The same beams with no length, at the edges.
fn drawn_back(r: Rect, all: Rect) -> [Rect; 4] {
    let m = r.center();
    let (x, y) = (m.x - 0.5, m.y - 0.5);
    [Rect::new(all.x, y, 0.0, 1.0), Rect::new(all.right(), y, 0.0, 1.0), Rect::new(x, all.y, 1.0, 0.0), Rect::new(x, all.bottom(), 1.0, 0.0)]
}

/// A sheet comes in from `from` times its size.
fn zoom(s: &Sheet, from: f64, secs: f64) {
    s.layer.grow(from, 1.0, pace(0.0, secs * 0.8, OUT));
    s.layer.fade(0.0, 1.0, pace(0.0, secs * 0.3, EVEN));
}

/// Letters pop up one after the other, from `mid` outward, within `secs`.
fn pop<'a>(letters: impl Iterator<Item = (&'a Layer, Point)>, mid: Point, from: f64, secs: f64) {
    let all: Vec<(&Layer, f64)> = letters.map(|(l, p)| (l, p.far(mid))).collect();
    let far = all.iter().map(|l| l.1).fold(1.0, f64::max);
    for (l, d) in all {
        let after = d / far * secs * 0.25;
        l.grow(from, 1.0, pace(after, secs * 0.6, BACK));
        if from < 1.0 {
            l.fade(0.0, 1.0, pace(after, secs * 0.15, EVEN));
        }
    }
}

impl Board {
    pub fn new(cfg: &Config, frame: Rect, scale: f64) -> Board {
        let (l1, l2, l3) = (&cfg.levels()[0], &cfg.levels()[1], &cfg.levels()[2]);
        let whole = Rect::new(0.0, 0.0, frame.w, frame.h);
        let blocks = l1.cols > 1 && l1.rows > 1;
        let root = Layer::new();
        root.frame(whole);
        root.clip();
        // Whatever is on the screen steps back a little, so that letters and lines stand out.
        let dim = Layer::new();
        dim.fill([0.0, 0.0, 0.0, cfg.n(N::Dim)]);
        dim.frame(whole);
        root.add(&dim);
        // Below everything else: the colors, lines and letters of what has been picked stay as they are.
        let pick = Layer::new();
        pick.fill(cfg.pick);
        pick.hidden(true);
        root.add(&pick);

        // Lines are the same in every area: one picture for all.
        let area = whole.cell(l1.cols, l1.rows, 0);
        let px = Rect::new(0.0, 0.0, area.w * scale, area.h * scale);
        let c = Canvas::new(px.w.ceil() as usize, px.h.ceil() as usize);
        let white = |a: f64| [1.0, 1.0, 1.0, a];
        // The border goes around, half of it on either side of the edge.
        let edge = (cfg.n(N::Border) * scale / 2.0).round();
        let inside = Rect::new(edge, edge, (px.w - edge * 2.0).max(0.0), (px.h - edge * 2.0).max(0.0));
        // In blocks the last level is too small for lines of its own, until its turn comes.
        let (bold, fine) = (cfg.n(N::Lines), cfg.n(N::FineLines));
        let lines = |long: f64, n: usize, each: usize| -> Vec<(f64, f64)> {
            let each = if blocks { 1 } else { each };
            let strong = if blocks { fine } else { bold };
            (1..n * each).map(|i| (long * i as f64 / (n * each) as f64, if i % each == 0 { strong } else { fine })).collect()
        };
        // Thirty lines in every block would hide what is below.
        let tight = blocks && area.h / (l2.rows as f64) < 24.0;
        mesh(&c, inside, &lines(px.w, l2.cols, l3.cols), &lines(px.h, if tight { 3 } else { l2.rows }, l3.rows), scale);
        if edge > 0.0 {
            c.fill(Rect::new(0.0, 0.0, px.w, edge), white(bold));
            c.fill(Rect::new(0.0, px.h - edge, px.w, edge), white(bold));
            c.fill(Rect::new(0.0, edge, edge, inside.h), white(bold));
            c.fill(Rect::new(px.w - edge, edge, edge, inside.h), white(bold));
        }
        // The picked block gets those of the second level instead.
        let plain = if blocks { Canvas::new(1, 1).picture() } else { c.picture() };
        let first = px.cell(l2.cols, l2.rows, 0);
        let size = (first.h * cfg.n(N::Text)).min(first.w * 0.45);
        let glow = 4.0 * scale;
        let large = (px.h * 0.3).min(px.w * 0.45);
        // Where a block has a stack of boxes, each can carry its whole name from the start: two keys in one look.
        let stack = blocks && l2.cols == 1 && l2.each() <= 2 && area.h / l2.rows as f64 >= 28.0;
        if blocks && l2.each() == 1 && !tight && !stack {
            // What the second key will be can be read before the first is typed, but does not shout.
            for (i, k) in l2.keys.iter().enumerate() {
                let at = spot(l2, px, i);
                c.letter(&k.0.to_string(), &cfg.font, size * 0.8, at, white(0.6), 2.0 * scale);
            }
        }
        let named = c.picture();

        let side = ((size * 0.7 + glow * 2.0).ceil(), (size * 1.1 + glow * 2.0).ceil());
        let letter = |k: &(char, u16)| glyph(cfg, k.0, size, side, WHITE, glow);
        let rows: Vec<Cf> = if blocks { vec![] } else { l2.keys.iter().step_by(l2.each()).map(letter).collect() };
        // From the middle of one letter to that of the other. A letter of these fonts is 0.6 of its size wide.
        let wide = size * 0.6 / scale;
        // Letters look centered a touch above and to the right of the middle.
        let nudge = pt(0.5, -1.0);
        let apart = wide + ((first.w / scale / 2.0 - wide) * cfg.n(N::Spread)).max(0.0);


        let (mut names, mut areas) = (vec![], vec![]);
        for (i, k) in l1.keys.iter().step_by(l1.each()).enumerate() {
            let at = snap(whole.cell(l1.cols, l1.rows, i), scale);
            let l = Layer::centered();
            l.frame(flip(at, frame.h));
            // The color belongs to the finger, however the keys are arranged.
            let color = column(k.1).unwrap_or(i) % cfg.colors.len().max(1);
            let tint = cfg.colors.get(color).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
            l.fill([tint[0], tint[1], tint[2], tint[3] * cfg.n(N::Tint)]);
            l.picture(&named, scale);
            let mut big = vec![];
            if stack {
                // One layer for all of them, to hide together. The second letter is one for the other hand.
                let (all, small) = (Layer::centered(), size * 0.8);
                let side = ((small * 0.7 + glow * 2.0).ceil(), (small * 1.1 + glow * 2.0).ceil());
                all.frame(Rect::new(0.0, 0.0, at.w, at.h));
                let own = glyph(cfg, k.0, small, side, WHITE, glow);
                let other = usize::from(i % l1.cols * 2 < l1.cols);
                for (j, keys) in l2.keys.chunks(l2.each()).enumerate() {
                    let cell = Rect::new(0.0, 0.0, at.w, at.h).cell(1, l2.rows, j).center();
                    let key = keys.get(other).unwrap_or(&keys[0]);
                    for (g, x) in [(&own, -0.5), (&glyph(cfg, key.0, small, side, WHITE, glow), 0.5)] {
                        let letter = Layer::centered();
                        letter.picture(g, scale);
                        letter.frame(flip(around(pt(cell.x + small * 0.9 / scale * x, cell.y), side, scale), at.h));
                        all.add(&letter);
                    }
                }
                l.add(&all);
                big.push(all);
            } else if blocks {
                let side = ((large * 0.7).ceil() + glow * 4.0, (large * 1.1).ceil() + glow * 4.0);
                let n = l1.each().min(2);
                for (j, k) in l1.keys[i * l1.each()..].iter().take(n).enumerate() {
                    let b = Layer::centered();
                    b.picture(&glyph(cfg, k.0, large, side, WHITE, glow * 2.0), scale);
                    // Two of them stand close together, as one name.
                    let aside = (j as f64 - (n - 1) as f64 / 2.0) * large / scale;
                    b.frame(flip(around(pt(at.w / 2.0 + aside, at.h / 2.0), side, scale), at.h));
                    l.add(&b);
                    big.push(b);
                }
            } else {
                // This area's own letter on every cell, and beside it the cell's.
                let own = letter(k);
                for (j, row) in rows.iter().enumerate() {
                    let cell = Rect::new(0.0, 0.0, at.w, at.h).cell(l2.cols, l2.rows, j).center();
                    names.push([(&own, -0.5), (row, 0.5)].map(|(g, x)| {
                        let letter = Layer::centered();
                        letter.picture(g, scale);
                        letter.frame(flip(around(pt(cell.x + nudge.x + apart * x, cell.y + nudge.y), side, scale), at.h));
                        l.add(&letter);
                        letter
                    }));
                }
            }
            root.add(&l);
            areas.push(Area { layer: l, big, color: [0, 1, 2, 3].map(|c| if c == 3 { 1.0 } else { tint[c] * 0.6 + 0.4 }) });
        }

        let (mut sheets, mut cell) = (vec![], area);
        for (i, l) in cfg.levels().iter().enumerate().skip(1) {
            let (next, inner) = (cfg.levels().get(i + 1), cell.cell(l.cols, l.rows, 0));
            let one = if l.hands() { inner } else { inner.cell(l.each(), 1, 0) };
            sheets.push((blocks || i > 1).then(|| {
                let fits = |high: f64, wide: f64| (one.h * high).min(one.w * wide) * scale;
                // One key for each low row: they stand at their fingers' columns, like stairs, so there is room beside them.
                let stairs = l.cols == 1 && l.each() == 1 && inner.w > inner.h * 4.0;
                let s = match next {
                    Some(_) if stairs => Sheet::new(cfg, cell, l, scale, (inner.h * 1.25).min(inner.w * 0.14) * scale, WHITE, glow),
                    Some(_) => Sheet::new(cfg, cell, l, scale, fits(cfg.n(N::Text), if l.each() > 1 { 0.7 } else { 0.45 }), WHITE, glow),
                    None if blocks => Sheet::new(cfg, cell, l, scale, fits(cfg.n(N::FineText), 1.15), WHITE, scale),
                    None => Sheet::new(cfg, cell, l, scale, fits(cfg.n(N::FineText), 0.9), WHITE, scale),
                };
                // What the key after this one can pick shows already, unless it is too small for lines. Where a whole
                // row of keys picks the same, more lines would look like more to choose from.
                let next = next.filter(|n| (l.each() == 1 || l.hands()) && inner.w / n.cols as f64 >= 16.0 && inner.h >= 24.0);
                s.layer.picture(&net(cfg, cell, l, next, scale), scale);
                root.add(&s.layer);
                s
            }));
            cell = inner;
        }

        let veils = (1..cfg.levels().len()).map(|i| {
            // A border so wide that it covers the display, with a hole of any size in it.
            let v = Layer::new();
            v.border(whole.w.max(whole.h) * 1.5, [0.0, 0.01, 0.03, DARK[usize::from(i > 1)]]);
            root.add(&v);
            v
        });
        let veils = veils.collect();
        let (beams, brackets) = ([(); 4].map(|()| Layer::new()), [(); 8].map(|()| Layer::new()));
        let (wave, dot) = (Layer::centered(), Layer::new());
        beams.iter().chain([&wave]).chain(&brackets).chain([&dot]).for_each(|l| root.add(l));
        wave.opacity(0.0);
        wave.round(8.0);
        brackets.iter().for_each(|b| b.round(1.0));
        dot.fill(cfg.dot);
        dot.hidden(true);

        let shape = cfg.levels().iter().map(|l| (l.cols, l.rows)).collect();
        let b = Board { frame, root, shape, areas, plain, named, scale, names, sheets, pick, veils, brackets, beams, wave, dot, shown: RefCell::default() };
        b.go(cfg, &[], None, None);
        b
    }

    pub fn root(&self) -> &Layer {
        &self.root
    }
    fn whole(&self) -> Rect {
        Rect::new(0.0, 0.0, self.frame.w, self.frame.h)
    }
    /// The cell that `path` leads to.
    fn region(&self, path: &[usize]) -> Rect {
        path.iter().zip(&self.shape).fold(self.whole(), |r, (i, (cols, rows))| r.cell(*cols, *rows, *i))
    }

    /// Show how far the picking has come. `effects`: how long they take, and where the pointer is if the grid
    /// has just been opened. Call inside `at_once`.
    pub fn go(&self, cfg: &Config, path: &[usize], aim: Option<Point>, effects: Option<(f64, Option<Point>)>) {
        // The last key clicks: nothing is drawn for it.
        let last = self.shape.len() - 1;
        let path = &path[..path.len().min(last)];
        let was = self.shown.replace(path.to_vec());
        let l2 = self.shape[1];
        let place = |r: Rect| flip(r, self.frame.h);
        let (from, to) = (self.region(&was), self.region(path));
        self.root.opacity(cfg.n(N::Opacity));

        // What there is to see.
        self.pick.hidden(path.is_empty());
        self.pick.frame(place(to));
        for (p, on) in [(&was[..], false), (path, true)] {
            if let Some(a) = p.first().and_then(|a| self.areas.get(*a)) {
                a.layer.picture(if on { &self.plain } else { &self.named }, self.scale);
                a.big.iter().for_each(|b| b.opacity(if on { 0.0 } else { 1.0 }));
            }
            // The letters of the picked cell would shine through the small ones.
            if let [a, b, ..] = p {
                self.names.get(a * l2.0 * l2.1 + b).into_iter().flatten().for_each(|l| l.hidden(on));
            }
            for (s, i) in self.sheets.iter().zip(p.iter().skip(1)) {
                s.iter().flat_map(|s| s.letters.chunks(s.each).nth(*i)).flatten().for_each(|l| l.hidden(on));
            }
        }
        let right = path.first().is_some_and(|a| a % self.shape[0].0 * 2 >= self.shape[0].0);
        for (i, s) in self.sheets.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|s| (i, s))) {
            s.layer.hidden(path.len() <= i);
            if path.len() > i {
                s.layer.frame(place(snap(self.region(&path[..=i]), self.scale)));
                for (n, l) in s.letters.iter().enumerate().filter(|_| s.hands) {
                    l.hidden((n % 2 == 1) != right || path.get(i + 1) == Some(&(n / 2)));
                }
            }
        }
        // With a letter right in the middle, that shows where it is.
        let l = &cfg.levels()[path.len()];
        let taken = l.cols % 2 == 1 && l.rows % 2 == 1 && (l.each() == 1 || l.hands());
        self.dot.hidden(aim.is_none() || taken);
        if let Some(p) = aim {
            // Not larger than the letters beside it.
            let d = if path.len() == last { (to.w / self.shape[last].0 as f64 * 0.5).clamp(3.0, 7.0) } else { 7.0 };
            self.dot.round(d / 2.0);
            self.dot.frame(Rect::new(p.x - self.frame.x - d / 2.0, self.frame.h - (p.y - self.frame.y) - d / 2.0, d, d));
        }
        let ink = path.first().or(was.first()).and_then(|a| self.areas.get(*a)).map_or(WHITE, |a| a.color);
        self.brackets.iter().for_each(|b| {
            b.fill(WHITE);
            b.glow(6.0, ink);
        });
        self.beams.iter().for_each(|b| b.fill([ink[0], ink[1], ink[2], 0.75]));

        // The hole in a veil, or all of the display. Brackets wait outside of it.
        let hole = |p: &[usize], n: usize| {
            let r = if p.len() >= n { self.region(&p[..n]) } else { self.whole() };
            place(r.grown(self.frame.w.max(self.frame.h) * 1.5))
        };
        let marks = |p: &[usize]| if p.is_empty() { brackets(self.whole().grown(60.0), self.whole().grown(99.0)) } else { brackets(self.region(p), self.whole()) };
        // With no cell to point at, the beams are drawn back to the edges, at the height of the last or the next one.
        let near = if path.len() < was.len() { from } else { to };
        let rays = |p: &[usize]| if p.len() < last { drawn_back(near, self.whole()) } else { beams(self.region(p), self.whole()) };
        let secs = effects.map_or(0.0, |e| e.0);
        let slide = |l: &Layer, a: Rect, b: Rect, p| {
            l.frame(b);
            if secs > 0.0 && a != b {
                l.slide(a, b, p);
            }
        };
        for (i, v) in self.veils.iter().enumerate() {
            slide(v, hole(&was, i + 1), hole(path, i + 1), pace(0.0, secs, OUT));
        }
        for (b, (r, s)) in self.brackets.iter().zip(marks(&was).into_iter().zip(marks(path))) {
            slide(b, place(r), place(s), pace(0.0, secs * 0.8, OUT));
        }
        if secs > 0.0 && !path.is_empty() && was != path {
            // They close in a little too far. A share of the whole way would be much too far.
            let wide = brackets(to.grown((to.w.min(to.h) * 0.3).min(40.0)), self.whole());
            for (b, (r, s)) in self.brackets.iter().zip(wide.into_iter().zip(marks(path))) {
                b.slide(place(r), place(s), pace(0.0, secs * 1.5, BACK));
            }
        }
        for (b, (r, s)) in self.beams.iter().zip(rays(&was).into_iter().zip(rays(path))) {
            slide(b, place(r), place(s), pace(0.0, secs, OUT));
        }
        let Some((secs, opened)) = effects.filter(|e| e.0 > 0.0) else { return };
        if let Some(p) = opened {
            return self.open(pt(p.x - self.frame.x, p.y - self.frame.y), secs);
        }
        if path.len() <= was.len() {
            return; // A step back only slides.
        }

        // What just happened.

        let out = to.grown((to.w.min(to.h) * 0.4).clamp(16.0, 60.0));
        self.wave.border(2.0, ink);
        self.wave.frame(place(out));
        self.wave.grow((to.w / out.w).max(to.h / out.h), 1.0, pace(0.0, secs * 1.4, OUT));
        self.wave.fade(0.7, 0.0, pace(0.0, secs * 1.4, EVEN));
        for b in self.areas.get(path[0]).iter().flat_map(|a| &a.big).filter(|_| path.len() == 1) {
            b.grow(1.0, 2.6, pace(0.0, secs * 1.2, OUT));
            b.fade(0.9, 0.0, pace(0.0, secs * 1.2, OUT));
        }
        let (cols, rows) = self.shape[path.len()];
        if let Some(s) = &self.sheets[path.len() - 1] {
            zoom(s, if path.len() == 1 { 1.5 } else { 1.9 }, secs);
            let l = &cfg.levels()[path.len()];
            pop(s.letters.iter().enumerate().map(|(i, g)| (g, spot(l, to, i))), to.center(), 0.3, secs);
        } else {
            let n = cols * rows;
            let own = self.names.iter().skip(path[0] * n).take(n).enumerate();
            pop(own.flat_map(|(i, both)| both.iter().map(move |l| (l, to.cell(cols, rows, i).center()))), to.center(), 1.7, secs * 1.3);
        }
    }

    /// The areas fall into place, those near the pointer first. All can be read from the first picture on.
    fn open(&self, pointer: Point, secs: f64) {
        let mid = |i| self.region(&[i]).center();
        let far = (0..self.areas.len()).map(|i| mid(i).far(pointer)).fold(1.0, f64::max);
        for (i, a) in self.areas.iter().enumerate() {
            let after = mid(i).far(pointer) / far * secs * 0.4;
            a.layer.grow(0.82, 1.0, pace(after, secs * 0.7, BACK));
            a.layer.fade(0.5, 1.0, pace(after, secs * 0.3, EVEN));
        }
    }

    /// A picture of the board over a plain background, for looking at it without showing it.
    pub fn snapshot(&self, cfg: &Config, path: &[usize], aim: Option<Point>, scale: f64, back: Color) -> Cf {
        at_once(|| self.go(cfg, path, aim, None));
        let c = Canvas::new((self.frame.w * scale) as usize, (self.frame.h * scale) as usize);
        c.fill(Rect::new(0.0, 0.0, self.frame.w * scale, self.frame.h * scale), back);
        c.layers(self.root.0.id(), scale);
        c.picture()
    }
}

/// Where the grid clicks: a small ring, once it has.
pub struct Hit {
    root: Layer,
    ring: Layer,
}

impl Hit {
    /// Of its window, in points.
    pub const SIDE: f64 = 60.0;

    pub fn new() -> Hit {
        let (root, ring) = (Layer::new(), Layer::centered());
        let whole = Rect::new(0.0, 0.0, Hit::SIDE, Hit::SIDE);
        root.frame(whole);
        ring.frame(whole.grown(-10.0));
        ring.round(whole.grown(-10.0).w / 2.0);
        ring.opacity(0.0);
        root.add(&ring);
        Hit { root, ring }
    }
    pub fn root(&self) -> &Layer {
        &self.root
    }
    /// How long it takes, if effects take `secs`.
    pub fn long(secs: f64) -> f64 {
        secs * 1.2
    }
    /// Call inside `at_once`.
    pub fn go(&self, ink: Color, secs: f64) {
        self.ring.border(2.5, ink);
        self.ring.grow(0.3, 1.0, pace(0.0, secs * 1.2, OUT));
        self.ring.fade(0.9, 0.0, pace(0.0, secs * 1.2, EVEN));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    const KEYBOARD: &str = "QWERT YUIOP ASDFG HJKL; ZXCVB NM,./";

    fn bytes(b: &Board, cfg: &Config, path: &[usize]) -> Vec<u8> {
        let aim = (!path.is_empty()).then(|| b.region(path).center());
        let c = Canvas::new(b.frame.w as usize, b.frame.h as usize);
        at_once(|| b.go(cfg, path, aim, Some((0.2, None))));
        c.layers(b.root.0.id(), 1.0);
        c.bytes()
    }

    #[test]
    fn nothing_is_left_behind() {
        let blocks = format!("[grid]\nfirst = {{ cols = 10, rows = 3, keys = '{KEYBOARD}' }}\nsecond = {{ cols = 3, rows = 10, keys = '{KEYBOARD}' }}\n");
        let rows = format!("{{ cols = 1, rows = 3, keys = '{KEYBOARD}' }}");
        let four = format!("[grid]\nfirst = {{ cols = 10, rows = 3, keys = '{KEYBOARD}' }}\nsecond = {rows}\nthird = {rows}\nfourth = {{ cols = 10, rows = 3, keys = '{KEYBOARD}' }}\n");
        let pad = "{ cols = 3, rows = 3, keys = 'WU EI RO SJ DK FL XM C, V.' }";
        let pads = format!("[grid]\nfirst = {{ cols = 6, rows = 3, keys = 'WER UIO SDF JKL XCV M,.' }}\nsecond = {pad}\nthird = {pad}\nfourth = {pad}\n");
        let whole = format!("[grid]\nfirst = {{ cols = 10, rows = 3, keys = '{KEYBOARD}' }}\n");
        let steps = format!("{whole}second = {{ cols = 1, rows = 9, keys = 'WU EI RO SJ DK FL XM C, V.' }}\n");
        let stairs = format!("{whole}second = {{ cols = 1, rows = 30, keys = '{KEYBOARD}' }}\nthird = {{ cols = 10, rows = 1, keys = 'ASDFGHJKL;' }}\n");
        for settings in ["", &blocks, &four, &pads, &steps, &stairs] {
            let (cfg, wrong) = parse(settings);
            assert!(wrong.is_empty(), "{wrong:?}");
            let new = || Board::new(&cfg, Rect::new(0.0, 0.0, 600.0, 360.0), 1.0);
            let used = new();
            // Typing, going back, starting over somewhere else, and leaving with everything typed.
            let way: [&[usize]; 11] = [&[], &[3], &[3, 0], &[3], &[3, 1], &[], &[4], &[4, 2], &[], &[9, 0], &[2]];
            let deep: [&[usize]; 6] = [&[3], &[3, 1], &[3, 1, 2], &[3, 1], &[3, 1, 0], &[5, 2]];
            let way = way.iter().chain(deep.iter().filter(|_| cfg.levels().len() == 4)).copied();
            let mut seen = vec![];
            for path in way {
                let is = bytes(&used, &cfg, path);
                assert!(is == bytes(&new(), &cfg, path), "{path:?} looks different after other places");
                seen.push(is);
            }
            assert!(seen[0] != seen[1] && seen[1] != seen[2] && seen[2] != seen[4], "every step shows");
        }
    }

    #[test]
    fn letters_stand_where_their_keys_do() {
        let at = |level: &str, k: char| {
            let (cfg, wrong) = parse(&format!("[grid]\nsecond = {level}"));
            assert!(wrong.is_empty(), "{wrong:?}");
            let l = &cfg.levels()[1];
            spot(l, Rect::new(0.0, 0.0, 1000.0, 900.0), l.keys.iter().position(|x| x.0 == k).unwrap())
        };
        // Rows of the keyboard, and steps of three with either hand.
        let rows = format!("{{ cols = 1, rows = 3, keys = '{KEYBOARD}' }}");
        assert_eq!(['Q', 'P', 'J'].map(|k| at(&rows, k)), [pt(50.0, 150.0), pt(950.0, 150.0), pt(650.0, 450.0)]);
        let steps = "{ cols = 1, rows = 9, keys = 'WU EI RO SJ DK FL XM C, V.' }";
        assert_eq!(['W', 'U', 'R', '.'].map(|k| at(steps, k)), [pt(150.0, 50.0), pt(650.0, 50.0), pt(350.0, 250.0), pt(850.0, 850.0)]);
        // Numbers are no letters: they begin the row, like a list. With two columns, everything is in the middle.
        assert_eq!(at("{ cols = 1, rows = 10, keys = '1234567890' }", '3'), pt(45.0, 225.0));
        assert_eq!(at("{ cols = 2, rows = 1, keys = 'AS' }", 'S'), pt(750.0, 450.0));
    }

    #[test]
    fn brackets_and_beams_stay_on_the_display() {
        let all = Rect::new(0.0, 0.0, 1000.0, 600.0);
        let on = |r: &Rect| r.x > -1e-6 && r.y > -1e-6 && r.right() < 1000.0 + 1e-6 && r.bottom() < 600.0 + 1e-6 && r.w >= 0.0 && r.h >= 0.0;
        for i in 0..30 {
            let area = all.cell(10, 3, i);
            let cell = area.cell(3, 10, 29 - i);
            for r in [area, cell] {
                assert!(brackets(r, all).iter().chain(&beams(r, all)).chain(&drawn_back(r, all)).all(on), "{i}");
            }
            // The beams leave the cell itself alone.
            assert!(beams(cell, all).iter().all(|b| b.overlap(cell).w <= 0.0 || b.overlap(cell).h <= 0.0));
        }
    }
}
