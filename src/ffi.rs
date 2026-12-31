//! Hand-written bindings to the system frameworks, and thin safe wrappers around them. Public
//! functions only: private ones are in `above.rs` and `mac.rs`. Apple silicon only: `msg!` relies on its calling convention.

#![allow(non_upper_case_globals)]

use crate::geom::{Point, Rect, pt};
use std::ffi::{CStr, c_char, c_void};
use std::ptr::null_mut;

pub type Id = *mut c_void;
pub const NIL: Id = null_mut();

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    fn NSBeep();
}
#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {
    pub fn CACurrentMediaTime() -> f64;
}
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFRetain(o: Id) -> Id;
    fn CFRelease(o: Id);
    fn CFStringCreateWithBytes(a: Id, b: *const u8, n: isize, enc: u32, ext: u8) -> Id;
    fn CFDictionaryCreate(a: Id, k: *const Id, v: *const Id, n: isize, kc: *const c_void, vc: *const c_void) -> Id;
    fn CFAttributedStringCreate(a: Id, s: Id, attrs: Id) -> Id;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFTypeArrayCallBacks: c_void;
    fn CFArrayCreate(a: Id, v: *const Id, n: isize, c: *const c_void) -> Id;
    fn CFDictionaryGetValue(d: Id, k: Id) -> Id;
    fn CFGetTypeID(o: Id) -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetCount(a: Id) -> isize;
    fn CFArrayGetValueAtIndex(a: Id, i: isize) -> Id;
    fn CFNumberCreate(a: Id, kind: isize, v: *const c_void) -> Id;
    fn CGWindowListCopyWindowInfo(options: u32, beside: u32) -> Id;
    fn CGRectMakeWithDictionaryRepresentation(d: Id, r: *mut Rect) -> bool;
    fn CFNumberGetValue(n: Id, kind: isize, v: *mut c_void) -> u8;
    fn CFStringGetCString(s: Id, b: *mut u8, n: isize, enc: u32) -> u8;
    static kCFBooleanTrue: Id;
    static kCFBooleanFalse: Id;
    static kCFRunLoopCommonModes: Id;
    fn CFRunLoopGetMain() -> Id;
    fn CFRunLoopWakeUp(rl: Id);
    fn CFRunLoopAddSource(rl: Id, src: Id, mode: Id);
    fn CFRunLoopSourceCreate(a: Id, order: isize, ctx: *mut SourceContext) -> Id;
    fn CFRunLoopSourceSignal(src: Id);
    fn CFRunLoopTimerCreate(a: Id, at: f64, every: f64, flags: usize, order: isize, f: extern "C" fn(Id, Id), ctx: Id) -> Id;
    fn CFRunLoopAddTimer(rl: Id, t: Id, mode: Id);
    fn CFRunLoopTimerSetNextFireDate(t: Id, at: f64);
    fn CFAbsoluteTimeGetCurrent() -> f64;
    fn CFMachPortCreateRunLoopSource(a: Id, port: Id, order: isize) -> Id;
    fn CFURLCreateFromFileSystemRepresentation(a: Id, b: *const u8, n: isize, dir: u8) -> Id;
}

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {}
#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {}
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrustedWithOptions(o: Id) -> u8;
    fn CGDisplayBounds(d: u32) -> Rect;
    fn CGMainDisplayID() -> u32;
    fn CGEventCreate(src: Id) -> Id;
    fn CGEventGetLocation(e: Id) -> Point;
    fn CGEventSourceCreate(state: i32) -> Id;
    fn CGEventSourceSetLocalEventsSuppressionInterval(src: Id, secs: f64);
    fn CGEventSourceButtonState(s: i32, button: u32) -> bool;
    fn CGEventSourceFlagsState(s: i32) -> u64;
    fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
    fn CGEventCreateKeyboardEvent(src: Id, key: u16, down: bool) -> Id;
    fn CGEventCreateMouseEvent(src: Id, kind: u32, at: Point, button: u32) -> Id;
    fn CGEventCreateScrollWheelEvent2(src: Id, unit: u32, n: u32, w1: i32, w2: i32, w3: i32) -> Id;
    fn CGEventSetFlags(e: Id, f: u64);
    fn CGEventGetFlags(e: Id) -> u64;
    fn CGEventSetIntegerValueField(e: Id, f: u32, v: i64);
    fn CGEventGetIntegerValueField(e: Id, f: u32) -> i64;
    fn CGEventPost(at: u32, e: Id);
    fn CGEventTapCreate(at: u32, place: u32, opts: u32, mask: u64, f: TapFn, ctx: Id) -> Id;
    fn CGEventTapEnable(t: Id, on: bool);
    fn CGColorCreateSRGB(r: f64, g: f64, b: f64, a: f64) -> Id;
    fn CGColorSpaceCreateWithName(n: Id) -> Id;
    static kCGColorSpaceSRGB: Id;
    fn CGBitmapContextCreate(data: *mut u8, w: usize, h: usize, bits: usize, row: usize, space: Id, info: u32) -> Id;
    fn CGBitmapContextCreateImage(c: Id) -> Id;
    #[cfg(test)]
    fn CGBitmapContextGetData(c: Id) -> *const u8;
    #[cfg(test)]
    fn CGBitmapContextGetBytesPerRow(c: Id) -> usize;
    fn CGContextSetFillColorWithColor(c: Id, color: Id);
    fn CGContextFillRect(c: Id, r: Rect);
    fn CGContextSetShadowWithColor(c: Id, offset: Point, blur: f64, color: Id);
    fn CGContextSetTextPosition(c: Id, x: f64, y: f64);
    fn CGContextTranslateCTM(c: Id, x: f64, y: f64);
    fn CGContextScaleCTM(c: Id, x: f64, y: f64);
    fn CTFontCreateWithName(n: Id, size: f64, m: *const c_void) -> Id;
    fn CTFontCopyFamilyName(f: Id) -> Id;
    fn CTFontGetCapHeight(f: Id) -> f64;
    fn CTLineCreateWithAttributedString(s: Id) -> Id;
    fn CTLineGetTypographicBounds(l: Id, asc: *mut f64, desc: *mut f64, lead: *mut f64) -> f64;
    fn CTLineDraw(l: Id, c: Id);
    static kCTFontAttributeName: Id;
    static kCTForegroundColorAttributeName: Id;
    fn CGImageDestinationCreateWithURL(url: Id, kind: Id, n: usize, o: Id) -> Id;
    fn CGImageDestinationAddImage(d: Id, i: Id, o: Id);
    fn CGImageDestinationFinalize(d: Id) -> bool;
}

unsafe extern "C" {
    fn objc_getClass(n: *const c_char) -> Id;
    fn sel_registerName(n: *const c_char) -> Id;
    pub fn objc_msgSend();
    fn objc_allocateClassPair(sup: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(c: Id);
    fn class_addMethod(c: Id, sel: Id, imp: *const c_void, types: *const c_char) -> u8;
    fn objc_autoreleasePoolPush() -> Id;
    fn objc_autoreleasePoolPop(p: Id);
    static _NSConcreteGlobalBlock: c_void;
}

// --- Core Foundation ------------------------------------------------------------------------

/// An owned Core Foundation or Objective-C object.
#[derive(Debug)]
pub struct Cf(Id);

unsafe impl Send for Cf {}
unsafe impl Sync for Cf {}

impl Cf {
    /// Take over a reference that a Create/Copy function returned.
    pub fn own(o: Id) -> Option<Cf> {
        // Not `then_some`: that would make a `Cf` of null just to drop it, and releasing null is fatal.
        if o.is_null() { None } else { Some(Cf(o)) }
    }
    /// Keep an object that someone else owns.
    pub fn keep(o: Id) -> Option<Cf> {
        if o.is_null() { None } else { Some(Cf(unsafe { CFRetain(o) })) }
    }
    pub fn id(&self) -> Id {
        self.0
    }
}
impl Clone for Cf {
    fn clone(&self) -> Cf {
        Cf(unsafe { CFRetain(self.0) })
    }
}
impl Drop for Cf {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

const UTF8: u32 = 0x0800_0100;

pub fn cfstr(s: &str) -> Cf {
    Cf::own(unsafe { CFStringCreateWithBytes(NIL, s.as_ptr(), s.len() as isize, UTF8, 0) }).expect("a string")
}

/// A constant string, created once.
macro_rules! name {
    ($s:expr) => {{
        static S: std::sync::OnceLock<$crate::ffi::Cf> = std::sync::OnceLock::new();
        S.get_or_init(|| $crate::ffi::cfstr($s)).id()
    }};
}
pub(crate) use name;

unsafe extern "C" {
    pub fn dlopen(path: *const c_char, mode: i32) -> Id;
    pub fn dlsym(library: isize, name: *const c_char) -> Id;
}
/// A function of a library of macOS, if it is there.
macro_rules! find {
    ($library:expr, $name:expr, $kind:ty) => {{
        let f = unsafe { $crate::ffi::dlsym($crate::ffi::dlopen(std::ffi::CStr::as_ptr($library), 1) as isize, std::ffi::CStr::as_ptr($name)) };
        // The `transmute` of a null pointer to a function would be wrong.
        if f.is_null() { None } else { Some(unsafe { std::mem::transmute::<$crate::ffi::Id, $kind>(f) }) }
    }};
}
pub(crate) use find;

pub fn dictionary(pairs: &[(Id, Id)]) -> Cf {
    let (k, v): (Vec<Id>, Vec<Id>) = pairs.iter().copied().unzip();
    let made = unsafe { CFDictionaryCreate(NIL, k.as_ptr(), v.as_ptr(), k.len() as isize, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks) };
    Cf::own(made).expect("a dictionary")
}

pub fn array(v: &[Id]) -> Cf {
    Cf::own(unsafe { CFArrayCreate(NIL, v.as_ptr(), v.len() as isize, &raw const kCFTypeArrayCallBacks) }).expect("a list")
}
pub fn is_array(o: Id) -> bool {
    !o.is_null() && unsafe { CFGetTypeID(o) == CFArrayGetTypeID() }
}
/// What is in a list, if it is one. Good for as long as the list is.
pub fn items(a: Id) -> impl Iterator<Item = Id> {
    let n = if is_array(a) { unsafe { CFArrayGetCount(a) } } else { 0 };
    (0..n).map(move |i| unsafe { CFArrayGetValueAtIndex(a, i) })
}
/// What a dictionary has under a name. Good for as long as the dictionary is.
pub fn value(d: Id, k: Id) -> Id {
    unsafe { CFDictionaryGetValue(d, k) }
}
const INT64: isize = 4;
pub fn whole(v: i64) -> Cf {
    Cf::own(unsafe { CFNumberCreate(NIL, INT64, (&raw const v).cast()) }).expect("a number")
}
pub fn number(n: Id) -> i64 {
    let mut v = 0i64;
    if !n.is_null() {
        unsafe { CFNumberGetValue(n, INT64, (&raw mut v).cast()) };
    }
    v
}
/// The windows on the screen but not the desktop, from front to back: whose they are, their level and place.
pub fn windows() -> Vec<(i32, i64, Rect)> {
    let list = Cf::own(unsafe { CGWindowListCopyWindowInfo(1 | 16, 0) });
    let one = |w: Id| {
        let (d, mut r) = (value(w, name!("kCGWindowBounds")), Rect::default());
        let known = !d.is_null() && unsafe { CGRectMakeWithDictionaryRepresentation(d, &mut r) };
        known.then(|| (number(value(w, name!("kCGWindowOwnerPID"))) as i32, number(value(w, name!("kCGWindowLayer"))), r))
    };
    list.iter().flat_map(|l| items(l.id())).filter_map(one).collect()
}
/// A text, if that is what it is.
pub fn string(o: Id) -> Option<String> {
    if o.is_null() || unsafe { CFGetTypeID(o) != CFStringGetTypeID() } { None } else { text(o) }
}
pub fn text(s: Id) -> Option<String> {
    // Most are short. For the others, there has to be more room.
    [1 << 8, 1 << 12, 1 << 16, 1 << 20].into_iter().find_map(|n| {
        let mut b = vec![0u8; n];
        let ok = unsafe { CFStringGetCString(s, b.as_mut_ptr(), n as isize, UTF8) } != 0;
        ok.then(|| CStr::from_bytes_until_nul(&b).ok().map(|c| c.to_string_lossy().into_owned())).flatten()
    })
}

// --- The main run loop ----------------------------------------------------------------------

#[repr(C)]
struct SourceContext {
    version: isize,
    info: Id,
    unused: [Id; 7],
    perform: extern "C" fn(Id),
}

/// Something other threads can poke to have a function run on the main thread.
pub struct Source(Cf);

impl Source {
    pub fn new(perform: extern "C" fn(Id)) -> Source {
        let mut c = SourceContext { version: 0, info: NIL, unused: [NIL; 7], perform };
        let s = Cf::own(unsafe { CFRunLoopSourceCreate(NIL, 0, &mut c) }).expect("a run loop source");
        unsafe { CFRunLoopAddSource(CFRunLoopGetMain(), s.0, kCFRunLoopCommonModes) };
        Source(s)
    }
    pub fn poke(&self) {
        unsafe {
            CFRunLoopSourceSignal(self.0.0);
            CFRunLoopWakeUp(CFRunLoopGetMain());
        }
    }
}

/// Let someone else's source run functions on the main thread.
pub fn on_main_loop(source: Id) {
    unsafe { CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes) }
}

/// Calls a function once for every picture that the display shows, just after it did. Anything that
/// moves is smooth only in this rhythm, and nothing is computed that nobody would see.
pub struct Frames {
    link: Option<Cf>,
    on: bool,
}

impl Frames {
    /// The function's third argument is for `Frames::time`.
    pub fn new(f: extern "C" fn(Id, Id, Id)) -> Frames {
        // With several displays, follow the fastest: the pointer may be on any.
        let list = msg!(Id; class(c"NSScreen"), c"screens");
        let rate = |s: &Id| msg!(i64; *s, c"maximumFramesPerSecond");
        let screen = items(list).max_by_key(rate);
        let target = FRAME_TARGET.get_or_init(|| object(c"KeyhopFrames", &[(c"frame:", f as *const c_void, c"v@:@")]));
        let link = screen.and_then(|s| Cf::keep(msg!(Id; s, c"displayLinkWithTarget:selector:", Id = target.0, Id = sel(c"frame:"))));
        if let Some(l) = &link {
            msg!((); l.0, c"setPaused:", bool = true);
            msg!((); l.0, c"addToRunLoop:forMode:", Id = msg!(Id; class(c"NSRunLoop"), c"mainRunLoop"), Id = unsafe { kCFRunLoopCommonModes });
        }
        Frames { link, on: false }
    }
    pub fn run(&mut self, on: bool) {
        if self.on != on {
            self.on = on;
            self.link.iter().for_each(|l| msg!((); l.0, c"setPaused:", bool = !on));
        }
    }
    /// When the picture will be shown that can still be changed, on the clock of `now`.
    pub fn time(link: Id) -> f64 {
        msg!(f64; link, c"targetTimestamp")
    }
}
impl Drop for Frames {
    fn drop(&mut self) {
        self.link.iter().for_each(|l| msg!((); l.0, c"invalidate"));
    }
}
static FRAME_TARGET: std::sync::OnceLock<Cf> = std::sync::OnceLock::new();

/// A timer on the main run loop that fires when told to.
pub struct Timer(Cf);

impl Timer {
    pub fn new(f: extern "C" fn(Id, Id)) -> Timer {
        unsafe {
            let t = Cf::own(CFRunLoopTimerCreate(NIL, 1e12, 1e9, 0, 0, f, NIL)).expect("a timer");
            CFRunLoopAddTimer(CFRunLoopGetMain(), t.0, kCFRunLoopCommonModes);
            Timer(t)
        }
    }
    pub fn fire_in(&self, secs: Option<f64>) {
        unsafe { CFRunLoopTimerSetNextFireDate(self.0.0, secs.map_or(1e12, |s| CFAbsoluteTimeGetCurrent() + s.max(0.0))) }
    }
}

/// Seconds since the Mac started, asleep time left out.
pub fn now() -> f64 {
    unsafe { CACurrentMediaTime() }
}

// --- Objective-C ----------------------------------------------------------------------------

pub fn class(n: &CStr) -> Id {
    unsafe { objc_getClass(n.as_ptr()) }
}
pub fn sel(n: &CStr) -> Id {
    unsafe { sel_registerName(n.as_ptr()) }
}

/// `msg!(Return; object, c"selector:", Type = argument)`.
macro_rules! msg {
    ($r:ty; $o:expr, $s:expr $(, $t:ty = $a:expr)*) => {{
        type F = unsafe extern "C" fn($crate::ffi::Id, $crate::ffi::Id $(, $t)*) -> $r;
        #[allow(unused_unsafe, clippy::macro_metavars_in_unsafe)]
        let r: $r = unsafe {
            let f = std::mem::transmute::<*const (), F>($crate::ffi::objc_msgSend as *const ());
            f($o, $crate::ffi::sel($s) $(, $a)*)
        };
        r
    }};
}
pub(crate) use msg;

pub fn pooled<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let p = objc_autoreleasePoolPush();
        let r = f();
        objc_autoreleasePoolPop(p);
        r
    }
}

/// A class made of plain functions: `(selector, function, type encoding)`. Once per name.
pub fn subclass(name: &CStr, of: &CStr, methods: &[(&CStr, *const c_void, &CStr)]) -> Id {
    unsafe {
        let c = objc_allocateClassPair(class(of), name.as_ptr(), 0);
        for (s, f, t) in methods {
            class_addMethod(c, sel(s), *f, t.as_ptr());
        }
        objc_registerClassPair(c);
        c
    }
}

/// A new object of such a class.
pub fn object(name: &CStr, methods: &[(&CStr, *const c_void, &CStr)]) -> Cf {
    Cf::own(msg!(Id; subclass(name, c"NSObject", methods), c"new")).expect("an object")
}

#[repr(C)]
struct Block {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: *const c_void,
    desc: *const [usize; 2],
}

/// A block around a plain function whose first argument is the block itself. Never freed: Keyhop
/// makes a handful of these at startup.
pub fn block(f: *const c_void) -> Id {
    static DESC: [usize; 2] = [0, size_of::<Block>()];
    let b = Block { isa: &raw const _NSConcreteGlobalBlock, flags: 1 << 28, reserved: 0, invoke: f, desc: &raw const DESC };
    Box::into_raw(Box::new(b)).cast()
}

pub fn app() -> Id {
    msg!(Id; class(c"NSApplication"), c"sharedApplication")
}

pub fn beep() {
    unsafe { NSBeep() }
}

/// The app in front.
pub fn front_app() -> i32 {
    let w = msg!(Id; class(c"NSWorkspace"), c"sharedWorkspace");
    msg!(i32; msg!(Id; w, c"frontmostApplication"), c"processIdentifier")
}
/// Whether that is macOS asking for a password: for an administrator, or for the keychain.
pub fn asks_for_password() -> bool {
    let w = msg!(Id; class(c"NSWorkspace"), c"sharedWorkspace");
    let id = msg!(Id; msg!(Id; w, c"frontmostApplication"), c"bundleIdentifier");
    !id.is_null() && text(id).is_some_and(|t| t == "com.apple.SecurityAgent")
}

/// Whether Keyhop may use Accessibility; `ask` shows the system prompt.
pub fn trusted(ask: bool) -> bool {
    unsafe { AXIsProcessTrustedWithOptions(dictionary(&[(name!("AXTrustedCheckOptionPrompt"), if ask { kCFBooleanTrue } else { kCFBooleanFalse })]).0) != 0 }
}

// --- Keyboard -------------------------------------------------------------------------------

type TapFn = extern "C" fn(Id, u32, Id, Id) -> Id;

pub const KEY_DOWN: u32 = 10;
pub const KEY_UP: u32 = 11;
pub const FLAGS_CHANGED: u32 = 12;
/// Everything that is no key, no click and no scrolling, such as the keys for volume and brightness.
pub const SYSTEM: u32 = 14;

/// A tap at the point where events enter the system, ahead of everything else.
pub struct Tap(Cf);

impl Tap {
    /// `None` without the Accessibility permission.
    pub fn new(kinds: &[u32], listen_only: bool, f: TapFn) -> Option<Tap> {
        unsafe {
            let mask = kinds.iter().fold(0, |m, k| m | 1u64 << k);
            let t = Cf::own(CGEventTapCreate(0, 0, u32::from(listen_only), mask, f, NIL))?;
            let s = Cf::own(CFMachPortCreateRunLoopSource(NIL, t.0, 0))?;
            CFRunLoopAddSource(CFRunLoopGetMain(), s.0, kCFRunLoopCommonModes);
            Some(Tap(t))
        }
    }
    pub fn enable(&self, on: bool) {
        unsafe { CGEventTapEnable(self.0.0, on) }
    }
}

/// Key number, flags, and whether it is a repeat.
pub fn key_of(e: Id) -> (u16, u64, bool) {
    unsafe { (CGEventGetIntegerValueField(e, 9) as u16, CGEventGetFlags(e), CGEventGetIntegerValueField(e, 8) != 0) }
}

/// The number of a key for volume, brightness and the like, whether it is down, or repeats, and the flags. Nothing for other events
/// of the kind `SYSTEM`.
pub fn media_of(e: Id) -> Option<(u8, bool, bool, u64)> {
    let n = msg!(Id; class(c"NSEvent"), c"eventWithCGEvent:", Id = e);
    if n.is_null() || msg!(i16; n, c"subtype") != 8 {
        return None;
    }
    let data = msg!(isize; n, c"data1");
    let state = data >> 8 & 0xff;
    (state == 0xa || state == 0xb).then(|| ((data >> 16 & 0xff) as u8, state == 0xa, data & 1 != 0, unsafe { CGEventGetFlags(e) }))
}
/// How long macOS waits until a key that is held repeats, and between two of those.
pub fn key_repeat() -> (f64, f64) {
    (msg!(f64; class(c"NSEvent"), c"keyRepeatDelay"), msg!(f64; class(c"NSEvent"), c"keyRepeatInterval"))
}

/// A key event as a keyboard would make it, already owned by whoever gets it.
pub fn key_event(code: u16, down: bool, repeat: bool, flags: u64) -> Id {
    unsafe {
        let e = CGEventCreateKeyboardEvent(NIL, code, down);
        CGEventSetFlags(e, flags);
        CGEventSetIntegerValueField(e, 8, repeat.into());
        e
    }
}

/// Press a key and let go of it.
pub fn press(code: u16, flags: u64) {
    post_key(code, true, flags);
    let_go(code, flags);
}
/// Only the second half of that.
pub fn let_go(code: u16, flags: u64) {
    post_key(code, false, flags);
}
fn post_key(code: u16, down: bool, flags: u64) {
    if let Some(e) = Cf::own(key_event(code, down, false, flags)) {
        unsafe { CGEventPost(0, e.0) };
    }
}

/// Whether an app has asked macOS to guard the keyboard, as password fields do.
pub fn guarded() -> bool {
    unsafe { IsSecureEventInputEnabled() != 0 }
}

pub fn button_is_down(b: u32) -> bool {
    unsafe { CGEventSourceButtonState(1, b) }
}
pub fn flags_now() -> u64 {
    unsafe { CGEventSourceFlagsState(1) }
}
pub fn key_is_down(code: u16) -> bool {
    unsafe { CGEventSourceKeyState(1, code) }
}

// --- Mouse ----------------------------------------------------------------------------------

pub fn pointer() -> Point {
    Cf::own(unsafe { CGEventCreate(NIL) }).map_or(Point::default(), |e| unsafe { CGEventGetLocation(e.0) })
}

/// Makes mouse events whose modifiers are only those that Keyhop gives them.
pub struct Mouse(Cf);

impl Mouse {
    pub fn new() -> Mouse {
        let s = Cf::own(unsafe { CGEventSourceCreate(-1) }).expect("an event source");
        // Otherwise a real mouse or trackpad would be ignored for a moment after each event.
        unsafe { CGEventSourceSetLocalEventsSuppressionInterval(s.0, 0.0) };
        Mouse(s)
    }
    /// `kind` is macOS's event type; `moved` how far this is from the last place.
    pub fn post(&self, kind: u32, at: Point, button: u32, clicks: u32, flags: u64, moved: Point) {
        unsafe {
            let Some(e) = Cf::own(CGEventCreateMouseEvent(self.0.0, kind, at, button)) else { return };
            CGEventSetFlags(e.0, flags);
            if clicks > 0 {
                CGEventSetIntegerValueField(e.0, 1, clicks.into());
            }
            CGEventSetIntegerValueField(e.0, 4, moved.x.round() as i64);
            CGEventSetIntegerValueField(e.0, 5, moved.y.round() as i64);
            CGEventPost(0, e.0);
        }
    }
    pub fn scroll(&self, x: i32, y: i32, flags: u64) {
        unsafe {
            let Some(e) = Cf::own(CGEventCreateScrollWheelEvent2(self.0.0, 0, 2, y, x, 0)) else { return };
            CGEventSetFlags(e.0, flags);
            CGEventPost(0, e.0);
        }
    }
}

// --- Displays -------------------------------------------------------------------------------

/// The displays in use: frame in global points, and pixels per point.
pub fn screens() -> Vec<(Rect, f64)> {
    pooled(|| {
        let list = msg!(Id; class(c"NSScreen"), c"screens");
        let one = |i: usize| {
            let s = msg!(Id; list, c"objectAtIndex:", usize = i);
            let n = msg!(Id; msg!(Id; s, c"deviceDescription"), c"objectForKey:", Id = name!("NSScreenNumber"));
            (unsafe { CGDisplayBounds(msg!(u32; n, c"unsignedIntValue")) }, msg!(f64; s, c"backingScaleFactor"))
        };
        (0..msg!(usize; list, c"count")).map(one).collect()
    })
}

/// Where a display is.
pub fn bounds(display: u32) -> Rect {
    unsafe { CGDisplayBounds(display) }
}

/// The same rectangle as AppKit counts: from the bottom left of the main display.
pub fn to_appkit(r: Rect) -> Rect {
    let h = unsafe { CGDisplayBounds(CGMainDisplayID()) }.h;
    Rect::new(r.x, h - r.y - r.h, r.w, r.h)
}

// --- Drawing --------------------------------------------------------------------------------

pub fn color(c: [f64; 4]) -> Cf {
    Cf::own(unsafe { CGColorCreateSRGB(c[0], c[1], c[2], c[3]) }).expect("a color")
}

/// A picture being drawn, in pixels from the bottom left.
pub struct Canvas {
    cg: Cf,
    pub h: f64,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        unsafe {
            let space = Cf::own(CGColorSpaceCreateWithName(kCGColorSpaceSRGB)).expect("sRGB");
            let cg = Cf::own(CGBitmapContextCreate(null_mut(), w.max(1), h.max(1), 8, 0, space.0, 1)).expect("a bitmap");
            Canvas { cg, h: h as f64 }
        }
    }
    /// Fill a rectangle given from the top left.
    pub fn fill(&self, r: Rect, c: [f64; 4]) {
        unsafe {
            CGContextSetFillColorWithColor(self.cg.0, color(c).0);
            CGContextFillRect(self.cg.0, Rect::new(r.x, self.h - r.y - r.h, r.w, r.h));
        }
    }
    /// A letter centered on a point given from the top left, with a dark glow that keeps it readable.
    pub fn letter(&self, text: &str, font: &str, size: f64, mid: Point, ink: [f64; 4], glow: f64) {
        unsafe {
            let f = typeface(font, size);
            let attrs = dictionary(&[(kCTFontAttributeName, f.0), (kCTForegroundColorAttributeName, color(ink).0)]);
            let s = Cf::own(CFAttributedStringCreate(NIL, cfstr(text).0, attrs.0)).expect("a text");
            let line = Cf::own(CTLineCreateWithAttributedString(s.0)).expect("a line");
            let w = CTLineGetTypographicBounds(line.0, null_mut(), null_mut(), null_mut());
            CGContextSetShadowWithColor(self.cg.0, pt(0.0, 0.0), glow, color([0.02, 0.04, 0.06, 1.0]).0);
            CGContextSetTextPosition(self.cg.0, mid.x - w / 2.0, self.h - mid.y - CTFontGetCapHeight(f.0) / 2.0);
            CTLineDraw(line.0, self.cg.0);
            CGContextSetShadowWithColor(self.cg.0, pt(0.0, 0.0), 0.0, NIL);
        }
    }
    pub fn picture(&self) -> Cf {
        Cf::own(unsafe { CGBitmapContextCreateImage(self.cg.0) }).expect("a picture")
    }
    #[cfg(test)]
    pub fn bytes(&self) -> Vec<u8> {
        unsafe { std::slice::from_raw_parts(CGBitmapContextGetData(self.cg.0), CGBitmapContextGetBytesPerRow(self.cg.0) * self.h as usize).to_vec() }
    }
    /// The same, moved to the right by `to`, which counts in points.
    pub fn layer_at(&self, root: Id, scale: f64, to: Point) {
        unsafe {
            CGContextScaleCTM(self.cg.0, scale, scale);
            CGContextTranslateCTM(self.cg.0, to.x, to.y);
        }
        msg!((); root, c"renderInContext:", Id = self.cg.0);
        unsafe {
            CGContextTranslateCTM(self.cg.0, -to.x, -to.y);
            CGContextScaleCTM(self.cg.0, 1.0 / scale, 1.0 / scale);
        }
    }
    /// Draw a tree of layers, which count in points of `scale` pixels.
    pub fn layers(&self, root: Id, scale: f64) {
        unsafe { CGContextScaleCTM(self.cg.0, scale, scale) };
        msg!((); root, c"renderInContext:", Id = self.cg.0);
        unsafe { CGContextScaleCTM(self.cg.0, 1.0 / scale, 1.0 / scale) };
    }
}

/// One of macOS's own symbols as a picture, `size` points high as a letter would be, and its size in points.
pub fn symbol(name: &str, size: f64, scale: f64, ink: [f64; 4]) -> Option<(Cf, Point)> {
    let img = msg!(Id; class(c"NSImage"), c"imageWithSystemSymbolName:accessibilityDescription:", Id = cfstr(name).0, Id = NIL);
    if img.is_null() {
        return None;
    }
    let kind = class(c"NSImageSymbolConfiguration");
    let color = msg!(Id; class(c"NSColor"), c"colorWithSRGBRed:green:blue:alpha:", f64 = ink[0], f64 = ink[1], f64 = ink[2], f64 = ink[3]);
    // As many points as there will be pixels.
    let how = msg!(Id; kind, c"configurationWithPointSize:weight:", f64 = size * scale, f64 = 0.0);
    let how = msg!(Id; how, c"configurationByApplyingConfiguration:", Id = msg!(Id; kind, c"configurationWithHierarchicalColor:", Id = color));
    let img = msg!(Id; img, c"imageWithSymbolConfiguration:", Id = how);
    let r = msg!(Point; img, c"size");
    let c = Canvas::new(r.x.ceil() as usize, r.y.ceil() as usize);
    let context = class(c"NSGraphicsContext");
    let cg = msg!(Id; context, c"graphicsContextWithCGContext:flipped:", Id = c.cg.0, bool = false);
    msg!((); context, c"saveGraphicsState");
    msg!((); context, c"setCurrentContext:", Id = cg);
    msg!((); img, c"drawInRect:", Rect = Rect::new(0.0, 0.0, r.x, r.y));
    msg!((); context, c"restoreGraphicsState");
    Some((c.picture(), pt(r.x.ceil() / scale, r.y.ceil() / scale)))
}

/// For a font that is not installed, macOS takes Helvetica, whose letters all differ in width.
fn typeface(name: &str, size: f64) -> Cf {
    let get = |n: &str| Cf::own(unsafe { CTFontCreateWithName(cfstr(n).0, size, null_mut()) }).expect("a font");
    let f = get(name);
    let family = Cf::own(unsafe { CTFontCopyFamilyName(f.0) }).and_then(|n| text(n.0)).unwrap_or_default();
    if family == "Helvetica" && !name.starts_with("Helvetica") { get("Menlo-Regular") } else { f }
}

/// Save a picture as PNG.
pub fn save_png(img: &Cf, path: &str) -> bool {
    unsafe {
        let Some(url) = Cf::own(CFURLCreateFromFileSystemRepresentation(NIL, path.as_ptr(), path.len() as isize, 0)) else { return false };
        let Some(d) = Cf::own(CGImageDestinationCreateWithURL(url.0, name!("public.png"), 1, NIL)) else { return false };
        CGImageDestinationAddImage(d.0, img.0, NIL);
        CGImageDestinationFinalize(d.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_not_released() {
        assert!(Cf::own(NIL).is_none() && Cf::keep(NIL).is_none());
    }

    #[test]
    fn a_long_text_is_not_an_empty_one() {
        for n in [0, 255, 256, 5000] {
            assert_eq!(text(cfstr(&"ä".repeat(n)).id()).map(|t| t.chars().count()), Some(n));
        }
    }
}
