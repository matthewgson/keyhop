//! The settings window: a slider for every number in the settings file, a text field for every key. A
//! change works at once and is written to the file, whose comments and other lines stay as they are.

use crate::app;
use crate::config::{Config, KEYS, NUMS, Num, short};
use crate::ffi::{self, Cf, Id, NIL, cfstr, msg};
use crate::geom::Rect;
use std::cell::{Cell, RefCell};

const WIDTH: f64 = 860.0;
/// Where the keys begin.
const HALF: f64 = 510.0;
const ROW: f64 = 23.0;
const HEAD: f64 = 30.0;
const FOOT: f64 = 100.0;
/// Its keys are on the left, right below its numbers. The others are on the right.
const BELOW: &str = "monitor.keys";

const HELP: &str = "A key is its name: h, 5, space, esc, left, f13, volume-up. Put a space between several of them. “tap left-cmd” is a modifier \
    pressed alone, “twice left-cmd” a double tap, “ctrl-opt-g” a shortcut.";

pub struct Panel {
    window: Cf,
    /// One control and one value text per setting.
    rows: Vec<(Cf, Option<Cf>)>,
    /// The text fields of `KEYS`.
    keys: Vec<Cf>,
    note: Cf,
}

thread_local! {
    /// The value texts again, for the controls' callbacks, which run outside the app.
    static TEXTS: RefCell<Vec<Option<Cf>>> = const { RefCell::new(vec![]) };
    /// Whether the last keys typed were a mistake.
    static WRONG: Cell<bool> = const { Cell::new(false) };
}

fn title(section: &str) -> &str {
    match section {
        "free" => "Free mode",
        "grid" => "Grid",
        "timing" => "Timing",
        "start" => "Keys that open",
        "free.keys" => "Free mode keys",
        "grid.keys" => "Grid keys",
        "hints" => "Hint keys",
        "monitor" | "monitor.keys" => "Volume and brightness",
        _ => "Looks",
    }
}

fn told(d: &Num, v: f64) -> String {
    match (d.key, v == 0.0) {
        ("off-after", true) => "never".into(),
        ("ring-size", true) => "hidden".into(),
        _ if d.unit.is_empty() => short(v),
        _ if "×÷".contains(d.unit) => format!("{}{}", d.unit, short(v)),
        _ => format!("{} {}", short(v), d.unit),
    }
}

fn write(text: &Option<Cf>, d: &Num, v: f64) {
    if let Some(t) = text {
        msg!((); t.id(), c"setStringValue:", Id = cfstr(&told(d, v)).id());
    }
}

extern "C" fn moved(_: Id, _: Id, control: Id) {
    let i = msg!(isize; control, c"tag") as usize;
    let Some(d) = NUMS.get(i) else { return };
    let v = msg!(f64; control, c"doubleValue");
    if let Some(v) = app::set(i, v) {
        TEXTS.with(|t| t.borrow().get(i).into_iter().for_each(|t| write(t, d, v)));
    }
}
/// Enter, Tab, or a click somewhere else.
extern "C" fn typed(_: Id, _: Id, field: Id) {
    let text = ffi::text(msg!(Id; field, c"stringValue")).unwrap_or_default();
    WRONG.set(app::set_keys(msg!(isize; field, c"tag") as usize, text.trim()).is_err());
}
/// Whatever is still being typed counts, too. If it is a mistake, stay and say so.
extern "C" fn done(_: Id, _: Id, button: Id) {
    let window = msg!(Id; button, c"window");
    WRONG.set(false);
    msg!(bool; window, c"makeFirstResponder:", Id = NIL);
    if !WRONG.get() {
        msg!((); window, c"performClose:", Id = NIL);
    }
}
extern "C" fn defaults(_: Id, _: Id, _: Id) {
    app::set_defaults();
}
extern "C" fn file(_: Id, _: Id, _: Id) {
    app::open_file();
}

impl Panel {
    pub fn new() -> Panel {
        fn tall(sections: &[&str]) -> f64 {
            sections.len() as f64 * ROW + sections.chunk_by(|a, b| a == b).count() as f64 * HEAD
        }
        let (below, right): (Vec<_>, Vec<_>) = KEYS.iter().map(|d| d.section).partition(|s| *s == BELOW);
        let height = (tall(&NUMS.map(|d| d.section)) + below.len() as f64 * ROW).max(tall(&right)) + FOOT + 10.0;
        let size = Rect::new(0.0, 0.0, WIDTH, height);
        let w = msg!(Id; ffi::class(c"NSWindow"), c"alloc");
        // Titled and closable.
        let w = msg!(Id; w, c"initWithContentRect:styleMask:backing:defer:", Rect = size, u64 = 1 | 2, u64 = 2, bool = false);
        let window = Cf::own(w).expect("a window");
        msg!((); w, c"setReleasedWhenClosed:", bool = false);
        msg!((); w, c"setTitle:", Id = cfstr("Keyhop").id());
        // Follow the user to the current Space.
        msg!((); w, c"setCollectionBehavior:", u64 = 1 << 1);
        let view = msg!(Id; w, c"contentView");
        let target = ffi::object(
            c"KeyhopTarget",
            &[
                (c"moved:", moved as *const _, c"v@:@"),
                (c"typed:", typed as *const _, c"v@:@"),
                (c"done:", done as *const _, c"v@:@"),
                (c"defaults:", defaults as *const _, c"v@:@"),
                (c"file:", file as *const _, c"v@:@"),
            ],
        );
        let t = target.id();
        std::mem::forget(target); // Controls do not keep their target alive.

        let label = |s: &str, r: Rect, right: bool, bold: bool| {
            let l = msg!(Id; ffi::class(c"NSTextField"), c"labelWithString:", Id = cfstr(s).id());
            msg!((); l, c"setFrame:", Rect = r);
            if right {
                msg!((); l, c"setAlignment:", i64 = 2);
            }
            let font = if bold {
                msg!(Id; ffi::class(c"NSFont"), c"boldSystemFontOfSize:", f64 = 13.0)
            } else {
                msg!(Id; ffi::class(c"NSFont"), c"monospacedDigitSystemFontOfSize:weight:", f64 = 12.0, f64 = 0.0)
            };
            msg!((); l, c"setFont:", Id = font);
            msg!((); view, c"addSubview:", Id = l);
            Cf::keep(l)
        };
        let mut rows = vec![];
        let (mut y, mut section) = (height - 4.0, "");
        for (i, d) in NUMS.iter().enumerate() {
            if d.section != section {
                section = d.section;
                y -= HEAD;
                label(title(section), Rect::new(20.0, y + 4.0, 300.0, 18.0), false, true);
            }
            y -= ROW;
            label(d.label, Rect::new(20.0, y + 4.0, 180.0, 17.0), true, false);
            let at = Rect::new(212.0, y + 2.0, 210.0, 21.0);
            let sel = ffi::sel(c"moved:");
            let control = msg!(Id; ffi::class(c"NSSlider"), c"sliderWithTarget:action:", Id = t, Id = sel);
            msg!((); control, c"setMinValue:", f64 = d.min);
            msg!((); control, c"setMaxValue:", f64 = d.max);
            msg!((); control, c"setContinuous:", bool = true);
            msg!((); control, c"setFrame:", Rect = at);
            msg!((); control, c"setTag:", isize = i as isize);
            msg!((); control, c"setAccessibilityLabel:", Id = cfstr(d.label).id());
            msg!((); view, c"addSubview:", Id = control);
            let text = label("", Rect::new(432.0, y + 4.0, 76.0, 17.0), false, false);
            rows.push((Cf::keep(control).expect("a control"), text));
        }
        let mut keys = vec![];
        // Where the left column has come to.
        let mut below = y;
        (y, section) = (height - 4.0, "");
        for (i, d) in KEYS.iter().enumerate() {
            // Its label, its field, and how wide that is.
            let (x, field, wide) = if d.section == BELOW { (20.0, 212.0, 270.0) } else { (HALF, HALF + 150.0, WIDTH - HALF - 170.0) };
            let y = if d.section == BELOW { &mut below } else { &mut y };
            if d.section != section && d.section != BELOW {
                section = d.section;
                *y -= HEAD;
                label(title(section), Rect::new(HALF, *y + 4.0, 300.0, 18.0), false, true);
            }
            *y -= ROW;
            label(d.label, Rect::new(x, *y + 4.0, field - x - 12.0, 17.0), true, false);
            let f = msg!(Id; ffi::class(c"NSTextField"), c"textFieldWithString:", Id = cfstr("").id());
            msg!((); f, c"setFrame:", Rect = Rect::new(field, *y + 2.0, wide, 22.0));
            msg!((); f, c"setFont:", Id = msg!(Id; ffi::class(c"NSFont"), c"monospacedSystemFontOfSize:weight:", f64 = 12.0, f64 = 0.0));
            msg!((); f, c"setTarget:", Id = t);
            msg!((); f, c"setAction:", Id = ffi::sel(c"typed:"));
            msg!((); msg!(Id; f, c"cell"), c"setSendsActionOnEndEditing:", bool = true);
            msg!((); msg!(Id; f, c"cell"), c"setScrollable:", bool = true);
            msg!((); f, c"setTag:", isize = i as isize);
            msg!((); f, c"setAccessibilityLabel:", Id = cfstr(&format!("{}: {}", title(section), d.label)).id());
            msg!((); view, c"addSubview:", Id = f);
            keys.push(Cf::keep(f).expect("a field"));
        }
        let note = msg!(Id; ffi::class(c"NSTextField"), c"wrappingLabelWithString:", Id = cfstr("").id());
        msg!((); note, c"setFrame:", Rect = Rect::new(20.0, 52.0, WIDTH - 40.0, 34.0));
        msg!((); note, c"setFont:", Id = msg!(Id; ffi::class(c"NSFont"), c"systemFontOfSize:", f64 = 12.0));
        msg!((); view, c"addSubview:", Id = note);
        let note = Cf::keep(note).expect("a label");
        let button = |s: &str, x: f64, w: f64, target: Id, action: &std::ffi::CStr| {
            let b = msg!(Id; ffi::class(c"NSButton"), c"buttonWithTitle:target:action:", Id = cfstr(s).id(), Id = target, Id = ffi::sel(action));
            msg!((); b, c"setFrame:", Rect = Rect::new(x, 14.0, w, 28.0));
            msg!((); view, c"addSubview:", Id = b);
            b
        };
        button("More in the File…", 16.0, 140.0, t, c"file:");
        button("Defaults", 160.0, 90.0, t, c"defaults:");
        // Escape closes: nobody here wants to reach for the red button.
        let done = button("Done", WIDTH - 96.0, 80.0, t, c"done:");
        msg!((); done, c"setKeyEquivalent:", Id = cfstr("\u{1b}").id());
        TEXTS.with(|t| *t.borrow_mut() = rows.iter().map(|r| r.1.clone()).collect());
        msg!((); w, c"center");
        let p = Panel { window, rows, keys, note };
        p.note(Ok(""));
        p
    }

    /// What came of the last keys typed, or how to type them.
    pub fn note(&self, what: Result<&str, &str>) {
        let (text, color) = match what {
            Ok("") => (HELP, c"secondaryLabelColor"),
            Ok(s) => (s, c"labelColor"),
            Err(s) => (s, c"systemRedColor"),
        };
        msg!((); self.note.id(), c"setStringValue:", Id = cfstr(text).id());
        msg!((); self.note.id(), c"setTextColor:", Id = msg!(Id; ffi::class(c"NSColor"), color));
    }

    pub fn show_values(&self, cfg: &Config) {
        for (d, (control, text)) in NUMS.iter().zip(&self.rows) {
            let v = cfg.n(d.n);
            msg!((); control.id(), c"setDoubleValue:", f64 = v);
            write(text, d, v);
        }
        for (d, field) in KEYS.iter().zip(&self.keys) {
            msg!((); field.id(), c"setStringValue:", Id = cfstr(&cfg.names(d).join(" ")).id());
        }
    }

    /// Bring the window up and give it the keyboard. In a test, only be there: unseen, and out of the way.
    pub fn open(&self, test: bool) {
        let app = ffi::app();
        msg!(bool; app, c"setActivationPolicy:", i64 = 1);
        if test {
            msg!((); self.window.id(), c"setAlphaValue:", f64 = 0.0);
            return msg!((); self.window.id(), c"orderFrontRegardless");
        }
        msg!((); app, c"activateIgnoringOtherApps:", bool = true);
        msg!((); self.window.id(), c"makeKeyAndOrderFront:", Id = NIL);
    }

    /// A picture of the window's contents, for looking at it without showing it.
    pub fn snapshot(&self) -> Cf {
        // Without its background the text of dark mode would be white on white.
        let light = msg!(Id; ffi::class(c"NSAppearance"), c"appearanceNamed:", Id = cfstr("NSAppearanceNameAqua").id());
        msg!((); self.window.id(), c"setAppearance:", Id = light);
        let view = msg!(Id; self.window.id(), c"contentView");
        let r = msg!(Rect; view, c"bounds");
        let rep = msg!(Id; view, c"bitmapImageRepForCachingDisplayInRect:", Rect = r);
        msg!((); view, c"cacheDisplayInRect:toBitmapImageRep:", Rect = r, Id = rep);
        Cf::keep(msg!(Id; rep, c"CGImage")).expect("a picture")
    }
}
