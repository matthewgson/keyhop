//! Layers of Core Animation, and how they move. A layer is always where it belongs at once; a movement
//! only makes it look as if it were still on its way. So nothing ever waits for an effect.

use crate::config::Color;
use crate::ffi::{self, Cf, Id, msg, name};
use crate::geom::{Point, Rect, pt};

pub struct Layer(pub Cf);

/// When a movement starts, how long it takes, and its pace.
#[derive(Clone, Copy)]
pub struct Pace {
    pub after: f64,
    pub secs: f64,
    pub curve: [f32; 4],
}
/// Fast, then slowly to rest.
pub const OUT: [f32; 4] = [0.16, 1.0, 0.3, 1.0];
/// A little too far, and back.
pub const BACK: [f32; 4] = [0.3, 1.6, 0.5, 1.0];
pub const EVEN: [f32; 4] = [0.3, 0.3, 0.7, 0.7];

pub const fn pace(after: f64, secs: f64, curve: [f32; 4]) -> Pace {
    Pace { after, secs, curve }
}

impl Layer {
    pub fn new() -> Layer {
        let l = Layer(Cf::keep(msg!(Id; ffi::class(c"CALayer"), c"layer")).expect("a layer"));
        l.anchor(pt(0.0, 0.0));
        l
    }
    /// One that grows and shrinks around its middle.
    pub fn centered() -> Layer {
        let l = Layer::new();
        l.anchor(pt(0.5, 0.5));
        l
    }
    fn anchor(&self, p: Point) {
        msg!((); self.0.id(), c"setAnchorPoint:", Point = p);
    }
    pub fn add(&self, l: &Layer) {
        msg!((); self.0.id(), c"addSublayer:", Id = l.0.id());
    }
    pub fn frame(&self, r: Rect) {
        msg!((); self.0.id(), c"setFrame:", Rect = r);
    }
    pub fn fill(&self, c: Color) {
        msg!((); self.0.id(), c"setBackgroundColor:", Id = ffi::color(c).id());
    }
    pub fn border(&self, width: f64, c: Color) {
        msg!((); self.0.id(), c"setBorderWidth:", f64 = width);
        msg!((); self.0.id(), c"setBorderColor:", Id = ffi::color(c).id());
    }
    pub fn glow(&self, radius: f64, c: Color) {
        msg!((); self.0.id(), c"setShadowRadius:", f64 = radius);
        msg!((); self.0.id(), c"setShadowOffset:", Point = pt(0.0, 0.0));
        msg!((); self.0.id(), c"setShadowOpacity:", f32 = c[3] as f32);
        msg!((); self.0.id(), c"setShadowColor:", Id = ffi::color([c[0], c[1], c[2], 1.0]).id());
    }
    pub fn picture(&self, img: &Cf, scale: f64) {
        msg!((); self.0.id(), c"setContents:", Id = img.id());
        msg!((); self.0.id(), c"setContentsScale:", f64 = scale);
        // Never stretched: cells differ by a pixel where the display does not divide evenly.
        msg!((); self.0.id(), c"setContentsGravity:", Id = name!("topLeft"));
        msg!((); self.0.id(), c"setMasksToBounds:", bool = true);
    }
    /// Show nothing outside of it.
    pub fn clip(&self) {
        msg!((); self.0.id(), c"setMasksToBounds:", bool = true);
    }
    pub fn hidden(&self, h: bool) {
        msg!((); self.0.id(), c"setHidden:", bool = h);
    }
    pub fn opacity(&self, o: f64) {
        msg!((); self.0.id(), c"setOpacity:", f32 = o as f32);
    }
    pub fn round(&self, r: f64) {
        msg!((); self.0.id(), c"setCornerRadius:", f64 = r);
    }

    // --- Movements --------------------------------------------------------------------------

    fn animate(&self, what: &str, from: Id, to: Id, add: bool, p: Pace) {
        let a = msg!(Id; ffi::class(c"CABasicAnimation"), c"animationWithKeyPath:", Id = ffi::cfstr(what).id());
        msg!((); a, c"setFromValue:", Id = from);
        msg!((); a, c"setToValue:", Id = to);
        msg!((); a, c"setAdditive:", bool = add);
        msg!((); a, c"setDuration:", f64 = p.secs);
        if p.after > 0.0 {
            msg!((); a, c"setBeginTime:", f64 = ffi::now() + p.after);
            msg!((); a, c"setFillMode:", Id = name!("backwards"));
        }
        let [x1, y1, x2, y2] = p.curve;
        let curve = msg!(Id; ffi::class(c"CAMediaTimingFunction"), c"functionWithControlPoints::::", f32 = x1, f32 = y1, f32 = x2, f32 = y2);
        msg!((); a, c"setTimingFunction:", Id = curve);
        // Without a name, a second one of the same kind does not end the first: both add up.
        msg!((); self.0.id(), c"addAnimation:forKey:", Id = a, Id = ffi::NIL);
    }
    /// From one frame to another. Fast typing starts the next while this one still goes on, and they add up smoothly.
    pub fn slide(&self, from: Rect, to: Rect, p: Pace) {
        let value = ffi::class(c"NSValue");
        let zero = msg!(Id; value, c"valueWithPoint:", Point = pt(0.0, 0.0));
        self.animate("position", msg!(Id; value, c"valueWithPoint:", Point = pt(from.x - to.x, from.y - to.y)), zero, true, p);
        let size = |w, h| msg!(Id; value, c"valueWithRect:", Rect = Rect::new(0.0, 0.0, w, h));
        self.animate("bounds", size(from.w - to.w, from.h - to.h), size(0.0, 0.0), true, p);
    }
    pub fn fade(&self, from: f64, to: f64, p: Pace) {
        self.animate("opacity", num(from), num(to), false, p);
    }
    pub fn grow(&self, from: f64, to: f64, p: Pace) {
        self.animate("transform.scale", num(from), num(to), false, p);
    }
}

fn num(v: f64) -> Id {
    msg!(Id; ffi::class(c"NSNumber"), c"numberWithDouble:", f64 = v)
}

/// Whether somebody has asked macOS for less movement on the screen.
pub fn calm() -> bool {
    msg!(bool; msg!(Id; ffi::class(c"NSWorkspace"), c"sharedWorkspace"), c"accessibilityDisplayShouldReduceMotion")
}

/// Change layers without the animations that they would make of it.
pub fn at_once(f: impl FnOnce()) {
    let t = ffi::class(c"CATransaction");
    msg!((); t, c"begin");
    msg!((); t, c"setDisableActions:", bool = true);
    f();
    msg!((); t, c"commit");
}
