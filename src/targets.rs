//! What can be clicked in the front window, read through macOS's Accessibility functions.
//!
//! Every question to an app costs it about 0.1 ms, so speed is a matter of asking little: nothing out
//! of sight, only the visible rows of a list, and web pages are asked for their visible controls
//! instead of being walked. All of this runs on a thread of its own: an app that is slow to answer
//! must not hold up the keyboard.

use crate::ffi::{Cf, Id, NIL, array, is_array, items, name, whole};
use crate::geom::{Point, Rect};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateSystemWide() -> Id;
    fn AXUIElementCreateApplication(pid: i32) -> Id;
    fn AXUIElementGetPid(e: Id, pid: *mut i32) -> i32;
    fn AXUIElementSetMessagingTimeout(e: Id, secs: f32) -> i32;
    fn AXUIElementCopyAttributeValue(e: Id, name: Id, out: *mut Id) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(e: Id, names: Id, options: u32, out: *mut Id) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(e: Id, name: Id, with: Id, out: *mut Id) -> i32;
    fn AXUIElementSetAttributeValue(e: Id, name: Id, v: Id) -> i32;
    fn AXUIElementCopyActionNames(e: Id, out: *mut Id) -> i32;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetValue(v: Id, kind: u32, out: *mut Point) -> u8;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFGetTypeID(o: Id) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetValueAtIndex(a: Id, i: isize) -> Id;
    fn CFStringGetCString(s: Id, b: *mut u8, n: isize, enc: u32) -> u8;
    static kCFBooleanTrue: Id;
    static kCFBooleanFalse: Id;
}
unsafe extern "C" {
    fn proc_pidpath(pid: i32, b: *mut u8, n: u32) -> i32;
}

/// Longest that reading may take.
const LIMIT: Duration = Duration::from_millis(900);
/// Longest wait for a browser to describe its page for the first time.
const WAKE: Duration = Duration::from_millis(700);
const EVERYWHERE: Rect = Rect::new(-1e6, -1e6, 2e6, 2e6);

fn get(e: Id, name: Id) -> Option<Cf> {
    let mut v = NIL;
    let error = unsafe { AXUIElementCopyAttributeValue(e, name, &mut v) };
    Cf::own(v).filter(|_| error == 0)
}
fn pair(v: Id, kind: u32) -> Option<Point> {
    let mut p = Point::default();
    let fits = !v.is_null() && unsafe { CFGetTypeID(v) == AXValueGetTypeID() && AXValueGetValue(v, kind, &mut p) != 0 };
    fits.then_some(p)
}
/// Whether an app can be woken by name: Chrome describes its pages only once somebody asks.
fn is_chrome(pid: i32) -> bool {
    let mut b = [0u8; 4096];
    let n = unsafe { proc_pidpath(pid, b.as_mut_ptr(), 4096) }.max(0) as usize;
    String::from_utf8_lossy(&b[..n]).contains("Chrom")
}

/// What an element says about itself.
struct Info {
    all: Cf,
}
impl Info {
    fn at(&self, i: isize) -> Id {
        unsafe { CFArrayGetValueAtIndex(self.all.id(), i) }
    }
    fn role<'a>(&self, b: &'a mut [u8; 48]) -> &'a str {
        let r = self.at(0);
        let ok = !r.is_null() && unsafe { CFGetTypeID(r) == CFStringGetTypeID() && CFStringGetCString(r, b.as_mut_ptr(), 48, 0x0800_0100) != 0 };
        let n = if ok { b.iter().position(|c| *c == 0).unwrap_or(0) } else { 0 };
        std::str::from_utf8(&b[..n]).unwrap_or_default()
    }
    fn frame(&self) -> Option<Rect> {
        let (p, s) = (pair(self.at(1), 1)?, pair(self.at(2), 2)?);
        Some(Rect::new(p.x, p.y, s.x, s.y))
    }
    fn enabled(&self) -> bool {
        self.at(3) != unsafe { kCFBooleanFalse }
    }
    fn children(&self) -> Id {
        self.at(4)
    }
}

pub struct Reading {
    pub found: Vec<Rect>,
    /// How many elements were asked.
    pub asked: usize,
    pub web: bool,
    pub took: Duration,
    /// Role, attributes asked of everything, and the same with the children.
    small: Cf,
    whole: Cf,
    end: Instant,
}

/// Read the front window of the app that has the keyboard. `front` is the app to use if macOS does
/// not say which one that is.
pub fn read(front: i32, forced: bool) -> Reading {
    let t = Instant::now();
    let names = [name!("AXRole"), name!("AXPosition"), name!("AXSize"), name!("AXEnabled"), name!("AXChildren")];
    let mut r = Reading { found: vec![], asked: 0, web: false, took: Duration::ZERO, small: array(&names[..4]), whole: array(&names), end: t + LIMIT };
    let all = Cf::own(unsafe { AXUIElementCreateSystemWide() }).expect("the system");
    // For every element from now on.
    unsafe { AXUIElementSetMessagingTimeout(all.id(), 0.4) };
    let focused = if forced { None } else { get(all.id(), name!("AXFocusedApplication")) };
    let app = focused.unwrap_or_else(|| Cf::own(unsafe { AXUIElementCreateApplication(front) }).expect("an app"));
    let mut pid = front;
    unsafe { AXUIElementGetPid(app.id(), &mut pid) };

    // Electron apps are woken by setting this. Others do not know it, and nothing happens.
    let electron = unsafe { AXUIElementSetAttributeValue(app.id(), name!("AXManualAccessibility"), kCFBooleanTrue) } == 0;
    // And Chrome by being asked for this.
    drop(get(app.id(), name!("AXRole")));

    loop {
        r.found.clear();
        let w = window(app.id());
        if let Some(w) = &w {
            r.visit(w.id(), EVERYWHERE, 0, false);
        }
        // Once per app: a window without a page would otherwise be slow every time.
        static AWAKE: Mutex<Vec<i32>> = Mutex::new(vec![]);
        let known = |pid| AWAKE.lock().expect("not poisoned").contains(&pid);
        let wait = w.is_some() && !r.web && t.elapsed() < WAKE && !known(pid) && (electron || is_chrome(pid));
        if !wait {
            if (electron || r.web) && !known(pid) {
                AWAKE.lock().expect("not poisoned").push(pid);
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    r.took = t.elapsed();
    r
}

fn window(app: Id) -> Option<Cf> {
    let any = || items(get(app, name!("AXWindows"))?.id()).next().and_then(Cf::keep);
    get(app, name!("AXFocusedWindow")).or_else(|| get(app, name!("AXMainWindow"))).or_else(any)
}

impl Reading {
    fn ask(&mut self, e: Id, children: bool) -> Option<Info> {
        self.asked += 1;
        let mut v = NIL;
        let names = if children { self.whole.id() } else { self.small.id() };
        let error = unsafe { AXUIElementCopyMultipleAttributeValues(e, names, 0, &mut v) };
        Cf::own(v).filter(|_| error == 0).map(|all| Info { all })
    }

    fn keep(&mut self, at: Rect) {
        if at.w >= 4.0 && at.h >= 4.0 && at.w < 1e5 {
            self.found.push(at);
        }
    }

    /// Collect what can be clicked in `e`. `view` is the part of the screen that it can be seen in.
    fn visit(&mut self, e: Id, view: Rect, depth: usize, in_row: bool) {
        if depth > 80 || Instant::now() > self.end {
            return;
        }
        let Some(i) = self.ask(e, true) else { return };
        let mut b = [0; 48];
        let role = i.role(&mut b);
        let seen = match i.frame() {
            // These reach beyond the window that they belong to.
            Some(f) if matches!(role, "AXSheet" | "AXPopover" | "AXDrawer") => f,
            // Containers without a size of their own may still have something in them.
            Some(f) if f.w > 0.0 && f.h > 0.0 => {
                let s = f.overlap(view);
                if s.w <= 0.0 || s.h <= 0.0 {
                    return;
                }
                s
            }
            _ => view,
        };
        let kids = |a: Id| get(e, a).filter(|v| is_array(v.id()));
        match role {
            "AXButton" | "AXLink" | "AXCheckBox" | "AXRadioButton" | "AXPopUpButton" | "AXMenuButton" | "AXDisclosureTriangle" | "AXSlider" | "AXIncrementor"
            | "AXColorWell" | "AXMenuItem" | "AXMenuBarItem" | "AXDockItem" | "AXTab" => {
                if i.enabled() {
                    self.keep(seen);
                }
            }
            "AXTextField" | "AXTextArea" | "AXComboBox" => {
                // In a list these are names that can be edited, and the row is what to click.
                if !in_row && i.enabled() {
                    self.keep(seen);
                }
            }
            "AXStaticText" | "AXScrollBar" | "AXSplitter" | "AXGrowArea" | "AXRuler" | "AXValueIndicator" | "AXProgressIndicator" | "AXBusyIndicator" | "AXMenuBar" => {}
            "AXWebArea" if self.page(e, seen) => {}
            "AXTable" | "AXOutline" => {
                let rows = kids(name!("AXVisibleRows"));
                items(rows.as_ref().map_or(i.children(), Cf::id)).for_each(|k| self.visit(k, seen, depth + 1, false));
            }
            "AXList" | "AXGrid" => {
                let some = kids(name!("AXVisibleChildren"));
                items(some.as_ref().map_or(i.children(), Cf::id)).for_each(|k| self.visit(k, seen, depth + 1, false));
            }
            _ => {
                if role == "AXRow" || role == "AXCell" && !in_row {
                    self.keep(seen);
                }
                let row = in_row || matches!(role, "AXRow" | "AXCell");
                let mut leaf = true;
                for k in items(i.children()) {
                    leaf = false;
                    self.visit(k, seen, depth + 1, row);
                }
                // Buttons that do not say so.
                if leaf && !row && matches!(role, "AXGroup" | "AXImage" | "AXUnknown") && presses(e) {
                    self.keep(seen);
                }
            }
        }
    }

    /// Ask a web page for its visible controls. `false` if it does not understand the question.
    fn page(&mut self, page: Id, view: Rect) -> bool {
        let keys = ["AXButtonSearchKey", "AXCheckBoxSearchKey", "AXControlSearchKey", "AXLinkSearchKey", "AXRadioGroupSearchKey", "AXTextFieldSearchKey"].map(crate::ffi::cfstr);
        let keys = array(&keys.each_ref().map(Cf::id));
        let most = whole(1500);
        let question = crate::ffi::dictionary(&[
            (name!("AXDirection"), name!("AXDirectionNext")),
            (name!("AXImmediateDescendantsOnly"), unsafe { kCFBooleanFalse }),
            (name!("AXVisibleOnly"), unsafe { kCFBooleanTrue }),
            (name!("AXResultsLimit"), most.id()),
            (name!("AXSearchKey"), keys.id()),
        ]);
        let mut v = NIL;
        let error = unsafe { AXUIElementCopyParameterizedAttributeValue(page, name!("AXUIElementsForSearchPredicate"), question.id(), &mut v) };
        let Some(list) = Cf::own(v).filter(|v| error == 0 && is_array(v.id())) else { return false };
        for e in items(list.id()) {
            if Instant::now() > self.end {
                break;
            }
            self.web = true;
            let Some(i) = self.ask(e, false) else { continue };
            if let Some(f) = i.frame().filter(|_| i.enabled()) {
                self.keep(f.overlap(view));
            }
        }
        true
    }
}

fn presses(e: Id) -> bool {
    let mut v = NIL;
    unsafe { AXUIElementCopyActionNames(e, &mut v) };
    let Some(a) = Cf::own(v) else { return false };
    items(a.id()).any(|n| {
        let mut b = [0u8; 32];
        unsafe { CFStringGetCString(n, b.as_mut_ptr(), 32, 0x0800_0100) != 0 && b.starts_with(b"AXPress\0") }
    })
}
