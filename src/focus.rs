//! Hearing keys in password fields. There macOS gives them only to the app that has the keyboard, not to
//! taps, and hot keys do not work for letters. So Keyhop becomes the one that has it, for as long as the
//! grid, hints or free mode are on: with an invisible panel of the kind that launchers use, which
//! takes the keyboard while the other app stays in front. When it goes, the password field has it again.

use crate::ffi::{self, Cf, Id, NIL, msg};
use crate::geom::Rect;

pub struct Focus {
    panel: Cf,
    /// The panel is there, whether or not it still has the keyboard.
    up: bool,
}

extern "C" fn yes(_: Id, _: Id) -> u8 {
    1
}

impl Focus {
    /// `heard` gets every key event of Keyhop's own windows, and returns what is left of it.
    pub fn new(heard: extern "C" fn(Id, Id) -> Id) -> Focus {
        // Without a title bar, a window has to say that it can have the keyboard.
        let class = ffi::subclass(c"KeyhopKeys", c"NSPanel", &[(c"canBecomeKeyWindow", yes as *const _, c"c@:")]);
        let w = msg!(Id; class, c"alloc");
        let nonactivating = 1 << 7;
        let w = msg!(Id; w, c"initWithContentRect:styleMask:backing:defer:", Rect = Rect::new(0.0, 0.0, 1.0, 1.0), u64 = nonactivating, u64 = 2, bool = false);
        let panel = Cf::own(w).expect("a panel");
        let id = panel.id();
        msg!((); id, c"setReleasedWhenClosed:", bool = false);
        msg!((); id, c"setHidesOnDeactivate:", bool = false);
        msg!((); id, c"setAlphaValue:", f64 = 0.0);
        msg!((); id, c"setIgnoresMouseEvents:", bool = true);
        msg!((); id, c"setLevel:", i64 = crate::overlay::LEVEL);
        msg!((); id, c"setCollectionBehavior:", u64 = 1 | 1 << 4 | 1 << 6 | 1 << 8);
        let keys = 1u64 << ffi::KEY_DOWN | 1 << ffi::KEY_UP;
        msg!(Id; ffi::class(c"NSEvent"), c"addLocalMonitorForEventsMatchingMask:handler:", u64 = keys, Id = ffi::block(heard as *const _));
        Focus { panel, up: false }
    }
    /// Whether keys come here now.
    pub fn has(&self) -> bool {
        self.up && msg!(bool; self.panel.id(), c"isKeyWindow")
    }
    pub fn owns(&self, event: Id) -> bool {
        msg!(Id; event, c"window") == self.panel.id()
    }
    pub fn take(&mut self) {
        self.up = true;
        msg!((); self.panel.id(), c"orderFrontRegardless");
        msg!((); self.panel.id(), c"makeKeyWindow");
    }
    /// Returns whether it was here.
    pub fn give_back(&mut self) -> bool {
        let up = std::mem::take(&mut self.up);
        if up {
            msg!((); self.panel.id(), c"orderOut:", Id = NIL);
        }
        up
    }
}
