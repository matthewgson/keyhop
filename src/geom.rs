//! Points and rectangles, in global screen points from the top left of the main display.

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub const fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

impl Point {
    pub fn far(&self, o: Point) -> f64 {
        (self.x - o.x).hypot(self.y - o.y)
    }
    /// A share `t` of the way to `o`.
    pub fn toward(&self, o: Point, t: f64) -> Point {
        pt(self.x + (o.x - self.x) * t, self.y + (o.y - self.y) * t)
    }
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    /// The part shared with `o`; its size is zero or less if there is none.
    pub fn overlap(&self, o: Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Rect::new(x, y, self.right().min(o.right()) - x, self.bottom().min(o.bottom()) - y)
    }
    pub fn center(&self) -> Point {
        pt(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }
    /// Cell `i`, counted row by row, of this rectangle divided into `cols` x `rows`.
    pub fn cell(&self, cols: usize, rows: usize, i: usize) -> Rect {
        let (w, h) = (self.w / cols as f64, self.h / rows as f64);
        Rect::new(self.x + w * (i % cols) as f64, self.y + h * (i / cols) as f64, w, h)
    }
    /// Larger by `by` on every side.
    pub fn grown(&self, by: f64) -> Rect {
        Rect::new(self.x - by, self.y - by, self.w + by * 2.0, self.h + by * 2.0)
    }
    /// The nearest point inside. The pointer can reach a display's last point but not its edge.
    pub fn clamp(&self, p: Point) -> Point {
        pt(p.x.min(self.right() - 1.0).max(self.x), p.y.min(self.bottom() - 1.0).max(self.y))
    }
}

/// Where a pointer that wants to go from `a` to `b` ends up: it crosses from display to display where
/// they touch and slides along the other edges.
pub fn travel(screens: &[Rect], a: Point, b: Point) -> Point {
    let on = |p: Point| screens.iter().any(|s| s.contains(p));
    if on(b) || screens.is_empty() {
        return b;
    }
    let home = screens.iter().find(|s| s.contains(a)).unwrap_or(&screens[0]);
    // Slide along the edge onto a neighbor if there is one there, otherwise stay on this display.
    for p in [pt(b.x, home.clamp(b).y), pt(home.clamp(b).x, b.y)] {
        if on(p) {
            return p;
        }
    }
    home.clamp(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_cover_the_rectangle() {
        let r = Rect::new(100.0, 50.0, 1728.0, 1117.0);
        assert_eq!(r.cell(10, 3, 0), Rect::new(100.0, 50.0, 172.8, 1117.0 / 3.0));
        let last = r.cell(10, 3, 29);
        assert!((last.right() - r.right()).abs() < 1e-9 && (last.bottom() - r.bottom()).abs() < 1e-9);
    }

    #[test]
    fn the_pointer_stays_on_the_displays() {
        // A laptop to the right of a big display, lower down.
        let s = [Rect::new(0.0, 0.0, 2560.0, 1440.0), Rect::new(2560.0, 400.0, 1728.0, 1117.0)];
        assert_eq!(travel(&s, pt(2550.0, 700.0), pt(2570.0, 700.0)), pt(2570.0, 700.0), "crosses");
        assert_eq!(travel(&s, pt(2550.0, 100.0), pt(2570.0, 90.0)), pt(2559.0, 90.0), "slides up the edge");
        assert_eq!(travel(&s, pt(5.0, 5.0), pt(-20.0, -20.0)), pt(0.0, 0.0), "corner");
        assert_eq!(travel(&s, pt(2600.0, 405.0), pt(2590.0, 390.0)), pt(2590.0, 400.0), "slides along the top");
        assert_eq!(travel(&[], pt(1.0, 1.0), pt(2.0, 2.0)), pt(2.0, 2.0));
    }
}
