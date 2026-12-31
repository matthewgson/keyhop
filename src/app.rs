//! The main loop: keys come in, the engine decides, and the mouse, the overlay and the taps follow.
//!
//! Asleep, Keyhop hears modifier keys only and never sees what is typed. While the grid, hints or free
//! mode are on, a tap in front of all apps hears every key and can take it away before anyone sees it.
//! macOS hides keys from taps while a password field guards the keyboard; see `focus.rs` for that.

use crate::config::{self, Config, GRIDS, KEYS, Knob, N, NUMS};
use crate::dials::{Dial, Outcome};
use crate::engine::{Act, Button, Engine};
use crate::ffi::{self, Frames, Id, Mouse, NIL, Source, Tap, Timer, msg, name};
use crate::focus::Focus;
use crate::geom::{Point, Rect, pt};
use crate::hints::Target;
use crate::hotkeys::{Combo, HotKeys};
use crate::ipc::{self, Reply};
use crate::keys::{self, Mods, Trigger, carbon, is_function_key, own_flags};
use crate::levels::{self, Job};
use crate::overlay::{Overlay, Sign};
use crate::remap;
use crate::settings::Panel;
use crate::targets;
use std::cell::RefCell;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, SystemTime};

/// From other threads to the main one.
pub enum Event {
    Cli { args: Vec<String>, reply: mpsc::Sender<Reply> },
    Stop,
    /// What can be clicked, for the `Act::Look` of this number.
    Targets(u32, Vec<Target>),
    /// Volume or brightness has changed, or could not be.
    Level(Outcome),
}

static INBOX: Mutex<Vec<Event>> = Mutex::new(vec![]);
static WAKE: OnceLock<Source> = OnceLock::new();

pub fn post(e: Event) {
    INBOX.lock().expect("not poisoned").push(e);
    if let Some(s) = WAKE.get() {
        s.poke();
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run something with the app. `None` before it has started, or from inside another call.
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    ffi::pooled(|| APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)))
}

/// Between a click and taking the keyboard again. Keys pressed meanwhile end up in the password. Clicks arrive
/// even without any: the app hears of the click first and of the lost keyboard second.
const GAP: f64 = 0.004;

/// Taking the keyboard needs 10 ms. After this long, macOS has refused, and Keyhop makes a `Detour`. In macOS's own
/// password boxes it does so without asking: the next key may come 50 ms after the tap.
const REFUSED: f64 = 0.02;

/// Once something has been typed into one of macOS's own password boxes, nobody else gets the keyboard. Hot keys still
/// come, but not from letters. So as long as Keyhop is on there, the keyboards send others in their place, which
/// also type nothing.
struct Detour {
    /// Each key that means something and types, and the one sent for it.
    stand_ins: Vec<(u16, u16)>,
    /// Puts the keys back if Keyhop is killed meanwhile.
    helper: Option<Child>,
}

impl Detour {
    fn guard(&mut self) {
        // In a group of its own, or launchd would end it together with Keyhop.
        let start = |exe| Command::new(exe).arg("restore-keys").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn();
        self.helper = std::env::current_exe().and_then(start).map_err(|e| eprintln!("keyhop: no helper: {e}")).ok();
    }
    fn sent_for(&self, code: u16) -> u16 {
        self.stand_ins.iter().find(|s| s.0 == code).map_or(code, |s| s.1)
    }
    fn meant_by(&self, code: u16) -> u16 {
        self.stand_ins.iter().find(|s| s.1 == code).map_or(code, |s| s.0)
    }
    /// Only after the keys are themselves again.
    fn over(mut self) {
        if let Some(mut h) = self.helper.take() {
            let _ = h.stdin.take().map(|mut i| i.write_all(b"."));
            std::thread::spawn(move || h.wait());
        }
    }
}

struct App {
    engine: Engine,
    overlay: Overlay,
    /// The grid in use, as `last_grid` has it.
    which: usize,
    mouse: Mouse,
    hot: HotKeys,
    held: Vec<Combo>,
    taps: Option<(Tap, Tap)>,
    /// Hears that there was a click or scrolling, while a modifier may be a tap.
    clicks: Option<Tap>,
    watching: bool,
    /// Whether the key tap is on.
    listening: bool,
    timer: Timer,
    frames: Frames,
    focus: Focus,
    /// Not before this time: whatever was clicked needs the keyboard for a moment.
    focus_at: f64,
    /// Until then, look often whether the password field is guarded again.
    alert_until: f64,
    /// Since when Keyhop has been waiting for the keyboard.
    asked_at: Option<f64>,
    detour: Option<Detour>,
    guarded: bool,
    /// The lock screen is on.
    locked: bool,
    /// Keys that were down already when a possible tap of a modifier began.
    down_before: u128,
    /// When the keyboard was last seen guarded.
    guarded_at: f64,
    /// How many keys, clicks and scrolling were heard while a modifier could have been a tap.
    others: u64,
    /// Where the last mouse event put the pointer.
    last: Point,
    /// Keeps macOS from slowing Keyhop's timers while something is on.
    busy: Option<ffi::Cf>,
    /// When the settings file last changed.
    stamp: Option<SystemTime>,
    panel: Option<Panel>,
    unsaved: Vec<(N, f64)>,
    save_at: Option<f64>,
    redraw_at: Option<f64>,
    /// Hears the keys for volume and brightness, if the settings give them to Keyhop.
    media: Option<Tap>,
    /// Those of them that are down and that macOS must not hear of.
    media_down: Vec<u8>,
    levels: mpsc::Sender<Job>,
    /// A shortcut for volume or brightness that is held, and when it repeats.
    held_knob: Option<(u16, Knob, f64)>,
    /// When to dim pictures again: macOS makes them bright when it wakes up or when displays come and go.
    dim_at: Vec<f64>,
    /// When the sign for volume or brightness goes, and whether it is fading already.
    sign_until: Option<(f64, bool)>,
    /// When the ring of the grid's last click is over.
    hit_until: Option<f64>,
    /// When to look at the keyboards again, as some have come or gone.
    remap_at: Vec<f64>,
    /// For tests: say what would happen instead of doing it.
    dry: bool,
    /// Also in tests, if `KEYHOP_DRY` is 'show'.
    show: bool,
}

pub fn run() -> Result<(), String> {
    let app = ffi::app();
    // "Prohibited" apps cannot be activated, so starting Keyhop never takes the keyboard.
    msg!(bool; app, c"setActivationPolicy:", i64 = 2);
    ipc::serve()?;
    crate::permission::wait();
    // Only now: until here a signal should simply end it.
    stop_on_signals();
    let _ = WAKE.set(Source::new(drain));
    watch_displays();
    watch_lock();
    watch_sleep();
    watch_quit();
    remap::watch(keyboards_changed);
    let a = ffi::pooled(App::start)?;
    APP.with(|slot| *slot.borrow_mut() = Some(a));
    with(App::hear_media);
    with(App::settle);
    drain(NIL);
    msg!((); app, c"run");
    Ok(())
}

/// End in good order when macOS or a shell says so. Not with `sigwait`: macOS's own threads, which are there
/// before, would get the signal too, and then it simply kills.
fn stop_on_signals() {
    #[repr(C)]
    struct Kevent {
        ident: usize,
        filter: i16,
        flags: u16,
        fflags: u32,
        data: isize,
        udata: usize,
    }
    unsafe extern "C" {
        fn signal(sig: i32, handler: usize) -> usize;
        fn kqueue() -> i32;
        fn kevent(q: i32, change: *const Kevent, n: i32, event: *mut Kevent, room: i32, timeout: *const u8) -> i32;
    }
    const IGNORE: usize = 1;
    let on = |sig: i32| Kevent { ident: sig as usize, filter: -6, flags: 1, fflags: 0, data: 0, udata: 0 };
    let both = [on(2), on(15)];
    let q = unsafe { kqueue() };
    unsafe {
        kevent(q, both.as_ptr(), 2, std::ptr::null_mut(), 0, std::ptr::null());
        for sig in [2, 15] {
            signal(sig, IGNORE);
        }
    }
    let wait = move || {
        let mut e = on(0);
        while unsafe { kevent(q, std::ptr::null(), 0, &mut e, 1, std::ptr::null()) } != 1 {}
        post(Event::Stop);
    };
    std::thread::Builder::new().name("signals".into()).stack_size(64 << 10).spawn(wait).expect("a thread");
}

fn watch_displays() {
    extern "C" fn changed(_: Id, _: Id) {
        with(|a| {
            // Several come in a row, and the first one before the displays have settled.
            a.redraw_at = Some(ffi::now() + 0.4);
            a.settle();
        });
    }
    let own = msg!(Id; ffi::class(c"NSNotificationCenter"), c"defaultCenter");
    observe(own, "NSApplicationDidChangeScreenParametersNotification", changed);
}

fn observe(center: Id, what: &str, f: extern "C" fn(Id, Id)) {
    msg!(Id; center, c"addObserverForName:object:queue:usingBlock:", Id = ffi::cfstr(what).id(), Id = NIL, Id = NIL, Id = ffi::block(f as *const _));
}

fn watch_sleep() {
    extern "C" fn awake(_: Id, _: Id) {
        with(|a| {
            a.engine.rest_free();
            a.remap_soon();
            a.dim_soon();
            a.settle();
        });
    }
    let shared = msg!(Id; ffi::class(c"NSWorkspace"), c"sharedWorkspace");
    observe(msg!(Id; shared, c"notificationCenter"), "NSWorkspaceDidWakeNotification", awake);
}

/// Another program, such as System Settings, asks Keyhop to quit.
fn watch_quit() {
    extern "C" fn quits(_: Id, _: Id) {
        stop(1);
    }
    let own = msg!(Id; ffi::class(c"NSNotificationCenter"), c"defaultCenter");
    observe(own, "NSApplicationWillTerminateNotification", quits);
}

/// The grid can be above the lock screen, where it has no business.
fn watch_lock() {
    extern "C" fn locked(_: Id, _: Id) {
        with(|a| a.lock(true));
    }
    extern "C" fn unlocked(_: Id, _: Id) {
        with(|a| a.lock(false));
    }
    // The sandbox must not tell every other app that the screen is locked.
    let who = if std::env::var_os("KEYHOP_DRY").is_some() { "keyhop.sandbox" } else { "com.apple" };
    let all = msg!(Id; ffi::class(c"NSDistributedNotificationCenter"), c"defaultCenter");
    observe(all, &format!("{who}.screenIsLocked"), locked);
    observe(all, &format!("{who}.screenIsUnlocked"), unlocked);
    // The same when somebody else logs in beside this user.
    let shared = msg!(Id; ffi::class(c"NSWorkspace"), c"sharedWorkspace");
    let own = msg!(Id; shared, c"notificationCenter");
    observe(own, "NSWorkspaceSessionDidResignActiveNotification", locked);
    observe(own, "NSWorkspaceSessionDidBecomeActiveNotification", unlocked);
}

extern "C" fn keyboards_changed(_: Id, list: u32) {
    remap::drain(list);
    with(|a| {
        // One that went away will not say that its keys were let go of.
        a.engine.rest_free();
        a.remap_soon();
        a.settle();
    });
}

// --- What macOS calls -----------------------------------------------------------------------

extern "C" fn drain(_: Id) {
    let events = std::mem::take(&mut *INBOX.lock().expect("not poisoned"));
    for e in events {
        match e {
            Event::Stop => stop(1),
            Event::Targets(ask, found) => drop(with(|a| {
                a.look();
                a.engine.targets(ask, &found);
                a.settle();
            })),
            Event::Level(o) => drop(with(|a| {
                a.show_level(&o);
                a.settle();
            })),
            // The answer to these comes from another thread.
            Event::Cli { args, reply } if matches!(args.first().map_or("", String::as_str), "volume" | "brightness" | "monitors") => {
                with(|a| a.levels_command(&args, reply));
            }
            Event::Cli { args, reply } => {
                let quit = args.first().is_some_and(|a| a == "quit");
                let _ = reply.send(with(|a| a.command(&args)).unwrap_or_else(|| Err("Keyhop is busy".into())));
                if quit {
                    std::thread::sleep(Duration::from_millis(50)); // For the answer to get out.
                    stop(0);
                }
            }
        }
    }
}

/// `code` 0 is for the user's own `keyhop quit`. After anything else launchd starts Keyhop again, unless it was launchd
/// that ended it: macOS quits an app to give it a permission, and does not always bring it back.
fn stop(code: i32) -> ! {
    with(|a| {
        a.engine.stop();
        a.settle();
        a.focus.give_back();
        a.save();
        a.remap(false);
        if let Some(d) = a.detour.take() {
            d.over();
        }
    });
    std::process::exit(code);
}

extern "C" fn fire(_: Id, _: Id) {
    with(|a| a.tick(ffi::now()));
}

extern "C" fn frame(_: Id, _: Id, link: Id) {
    let t = Frames::time(link);
    with(|a| {
        a.look();
        a.engine.frame(ffi::now(), t);
        a.settle();
    });
}

/// macOS turns a tap off when it was slow to answer, or on its own account. Kinds this high say so.
fn turned_off(kind: u32) -> bool {
    kind > 100
}

extern "C" fn on_modifier(_: Id, kind: u32, e: Id, _: Id) -> Id {
    with(|a| {
        if turned_off(kind) {
            eprintln!("keyhop: macOS turned the modifier tap off (kind {kind:x})");
            a.engine.rest_free();
            a.engine.modifiers_now(ffi::flags_now());
            a.taps.iter().for_each(|t| t.0.enable(true));
            a.settle();
            return;
        }
        if a.locked {
            return;
        }
        let (code, flags, _) = ffi::key_of(e);
        let Some(key) = Mods::of_key(code) else { return };
        let all = Mods::of_flags(flags);
        if all.has(key) && !a.engine.active() {
            a.refresh();
        }
        a.look();
        let others = a.others();
        if a.dry {
            eprintln!("modifier {code} {} others {others}", if all.has(key) { "down" } else { "up" });
        }
        a.engine.modifier(ffi::now(), key, all.has(key), all, others);
        if a.engine.listening_for_tap() {
            a.down_before = keys_down();
        }
        a.settle();
    });
    e
}

/// A click or scrolling while a modifier is down, as in a Cmd-click.
extern "C" fn on_click(_: Id, kind: u32, e: Id, _: Id) -> Id {
    with(|a| {
        if turned_off(kind) {
            // Also sent when Keyhop itself turns it off.
            if a.watching {
                a.clicks.iter().for_each(|t| t.enable(true));
            }
        } else if a.engine.listening_for_tap() {
            a.others += 1;
            a.engine.not_a_tap();
            a.settle();
        }
    });
    e
}

/// A key for volume or brightness, or something else of that kind, of which there is a lot.
extern "C" fn on_media(_: Id, kind: u32, e: Id, _: Id) -> Id {
    if turned_off(kind) {
        with(|a| a.media.iter().for_each(|t| t.enable(true)));
        return e;
    }
    let ours = ffi::pooled(|| ffi::media_of(e)).is_some_and(|(key, down, repeat, flags)| with(|a| a.media_key(key, down, repeat, flags)) == Some(true));
    if ours { NIL } else { e }
}

/// What becomes of a key.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Pass,
    Keep,
    /// The app gets this key instead.
    Become(u16),
}

extern "C" fn on_key(_: Id, kind: u32, e: Id, _: Id) -> Id {
    let (code, flags, repeat) = ffi::key_of(e);
    let down = kind == ffi::KEY_DOWN;
    let fate = with(|a| {
        if turned_off(kind) {
            // Also sent when Keyhop itself turns the tap off. Answering that would go on forever.
            if a.listening {
                a.engine.rest_free();
                a.taps.iter().for_each(|t| t.1.enable(true));
            }
            return Fate::Pass;
        }
        if a.dry && !is_function_key(code) {
            return Fate::Pass; // Somebody may be typing while the sandbox runs.
        }
        a.key(code, down, repeat)
    });
    if fate.is_none() {
        eprintln!("keyhop: a key came while busy and was passed on");
    }
    match fate.unwrap_or(Fate::Pass) {
        Fate::Pass => e,
        Fate::Keep => NIL,
        // A new event, because the old one also knows the letter that it would have typed.
        Fate::Become(to) => ffi::key_event(to, down, repeat, flags | own_flags(to)),
    }
}

/// A key came to one of Keyhop's windows. Those of the panel are all for Keyhop, whatever they are.
extern "C" fn on_own_key(_: Id, e: Id) -> Id {
    let ours = with(|a| {
        let ours = a.focus.owns(e);
        if ours {
            let down = msg!(u64; e, c"type") == u64::from(ffi::KEY_DOWN);
            a.key(msg!(u16; e, c"keyCode"), down, msg!(bool; e, c"isARepeat"));
        }
        ours
    });
    if ours == Some(true) { NIL } else { e }
}

/// A hot key went down or up: a key from `[start]`, one that does nothing, one with Fn in a password field, or
/// any key during a `Detour`.
pub fn hot_key(c: Combo, down: bool) {
    with(|a| {
        if a.locked {
            return;
        }
        a.look();
        let (now, t) = (ffi::now(), Trigger::Key { code: c.0, mods: c.1 });
        if down && a.starts().any(|s| *s == t) {
            a.refresh();
            a.engine.start(now, t);
        } else if down && c.1 == carbon::FN {
            a.engine.press_with_fn(now, c.0);
        } else if let Some(k) = a.engine.cfg.knob(t) {
            a.held_knob = down.then(|| (c.0, k, now + ffi::key_repeat().0));
            if down {
                a.refresh();
                a.turn(k, false);
            }
        } else if let Some(d) = &a.detour {
            a.key(d.meant_by(c.0), down, false);
        }
        a.settle();
    });
}

/// A control in the settings window was moved. Returns the value as it was taken over.
pub fn set(i: usize, v: f64) -> Option<f64> {
    with(|a| {
        let d = &NUMS[i];
        let v = (v / d.step).round() * d.step;
        a.change(d.n, v);
        a.settle();
        a.engine.cfg.n(d.n)
    })
}

/// Keys were typed into the settings window.
pub fn set_keys(i: usize, names: &str) -> Result<(), String> {
    let done = with(|a| {
        let (cfg, d) = (&a.engine.cfg, &KEYS[i]);
        if names == cfg.names(d).join(" ") {
            return Ok(String::new());
        }
        let (changes, note) = config::keys_to(cfg, d, names);
        a.save();
        config::save(&changes).map_err(|e| format!("{}: {}", d.label, e.rsplit(": ").next().unwrap_or_default()))?;
        a.reload();
        a.settle();
        Ok(note)
    });
    let done = done.unwrap_or(Ok(String::new()));
    with(|a| {
        let Some(p) = &a.panel else { return };
        if done.is_ok() {
            p.show_values(&a.engine.cfg);
        }
        p.note(done.as_ref().map(String::as_str).map_err(String::as_str));
    });
    done.map(|_| ())
}

/// Every setting of the window as it is by default. The file as it was stays beside the new one.
pub fn set_defaults() {
    let c = config::defaults();
    let file = config::path();
    let _ = std::fs::copy(&file, file.with_extension("toml.old"));
    let differ = |d: &config::Keys| with(|a| a.engine.cfg.names(d)) != Some(c.names(d));
    let keys: Vec<_> = KEYS.iter().filter(|d| differ(d)).flat_map(|d| config::keys_to(&c, d, &c.names(d).join(" ")).0).collect();
    if !keys.is_empty() {
        with(|a| {
            a.save();
            config::save(&keys).unwrap_or_else(|e| eprintln!("keyhop: the settings were not saved: {e}"));
            a.reload();
        });
    }
    for (i, d) in NUMS.iter().enumerate() {
        if with(|a| a.engine.cfg.n(d.n)) != Some(c.n(d.n)) {
            set(i, c.n(d.n));
        }
    }
    with(|a| a.panel.iter().for_each(|p| p.show_values(&c)));
}

pub fn open_file() {
    with(App::save);
    if !config::path().exists() {
        let _ = config::save(&[]);
    }
    let _ = std::process::Command::new("/usr/bin/open").arg("-t").arg(config::path()).spawn();
}

/// Which keys are down, with the mouse buttons in place of the modifiers.
fn keys_down() -> u128 {
    let keys = (0..128u16).filter(|c| !(54..=63).contains(c) && ffi::key_is_down(*c)).fold(0, |m, c| m | 1 << c);
    (0..3).filter(|b| ffi::button_is_down(*b)).fold(keys, |m, b| m | 1 << (54 + b))
}

/// The displays as the engine orders them, each with its pixels per point.
fn screens() -> Vec<(Rect, f64)> {
    let mut s = ffi::screens();
    s.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)));
    s
}

fn changed_at() -> Option<SystemTime> {
    std::fs::metadata(config::path()).and_then(|m| m.modified()).ok()
}

fn load() -> Config {
    let (mut c, wrong) = config::load();
    wrong.iter().for_each(|w| eprintln!("keyhop: {w}"));
    let last = std::fs::read_to_string(last_grid()).unwrap_or_default();
    c.which = GRIDS.iter().position(|g| g.0 == last.trim()).unwrap_or(0);
    c
}

/// Where the name of the grid that was used last is.
fn last_grid() -> std::path::PathBuf {
    ipc::dir().join("grid")
}

impl App {
    fn start() -> Result<App, String> {
        let stamp = changed_at();
        let (cfg, s) = (load(), screens());
        let modifiers = Tap::new(&[ffi::FLAGS_CHANGED], true, on_modifier);
        let keys = Tap::new(&[ffi::KEY_DOWN, ffi::KEY_UP], false, on_key);
        let taps = modifiers.zip(keys).ok_or("macOS does not let Keyhop hear keys. Turn Keyhop off and on again: keyhop permissions")?;
        taps.1.enable(false);
        // Clicks and scrolling, but no movement.
        let clicks = Tap::new(&[1, 3, 25, 22], true, on_click);
        clicks.iter().for_each(|t| t.enable(false));
        Ok(App {
            overlay: Overlay::new(&cfg, &s),
            which: cfg.which,
            engine: Engine::new(cfg, s.iter().map(|x| x.0).collect()),
            mouse: Mouse::new(),
            hot: HotKeys::new(),
            held: vec![],
            taps: Some(taps),
            clicks,
            watching: false,
            listening: false,
            timer: Timer::new(fire),
            frames: Frames::new(frame),
            focus: Focus::new(on_own_key),
            focus_at: 0.0,
            alert_until: 0.0,
            asked_at: None,
            detour: None,
            guarded: false,
            locked: false,
            down_before: 0,
            guarded_at: f64::MIN,
            others: 0,
            last: ffi::pointer(),
            busy: None,
            stamp,
            panel: None,
            unsaved: vec![],
            save_at: None,
            redraw_at: None,
            media: None,
            media_down: vec![],
            levels: levels::start(std::env::var_os("KEYHOP_DRY").is_some()),
            held_knob: None,
            // A picture that was dimmed before is dimmed again.
            dim_at: vec![0.0],
            sign_until: None,
            hit_until: None,
            remap_at: vec![0.0],
            dry: std::env::var_os("KEYHOP_DRY").is_some(),
            show: std::env::var("KEYHOP_DRY").is_ok_and(|v| v == "show") || std::env::var_os("KEYHOP_DRY").is_none(),
        })
    }

    /// Before the engine hears of anything: where the pointer is, and whether the keyboard is guarded.
    fn look(&mut self) {
        self.engine.pointer_is(ffi::now(), ffi::pointer());
        let g = ffi::guarded();
        if g != self.guarded {
            self.guarded = g;
            if self.dry {
                eprintln!("guarded {g}");
            }
        }
        if g {
            self.guarded_at = ffi::now();
        }
        self.engine.guarded(g);
    }

    /// Whether the keyboard is guarded, or was a moment ago.
    fn late(&self) -> bool {
        ffi::now() - self.guarded_at < 0.6
    }

    /// A number that is the same as before if no other key, click or scrolling came in between. The taps count
    /// them as they come: macOS's own counters are up to half a second late, on macOS 27.3 everywhere. No tap hears keys
    /// while the keyboard is guarded, so then `another_key` finds out.
    fn others(&mut self) -> u64 {
        if self.late() {
            self.another_key();
        }
        self.others
    }

    /// A key or button that went down after the modifier makes it a shortcut, not a tap.
    fn another_key(&mut self) {
        let new = if self.engine.listening_for_tap() { keys_down() & !self.down_before } else { 0 };
        if new != 0 {
            if self.dry {
                eprintln!("no tap: key {} is down, too", new.trailing_zeros());
            }
            self.engine.not_a_tap();
        }
    }

    // --- Volume and brightness ---------------------------------------------------------------

    /// Hear the keys for them only if the settings say so.
    fn hear_media(&mut self) {
        let want = self.engine.cfg.monitor.iter().any(|m| matches!(m.0, Trigger::Media(_)));
        if want && self.media.is_none() {
            self.media = Tap::new(&[ffi::SYSTEM], false, on_media);
        } else if !want && let Some(t) = self.media.take() {
            t.enable(false);
            self.media_down.clear();
        }
    }

    /// Whether this key was for Keyhop, so that macOS must not hear of it.
    fn media_key(&mut self, key: u8, down: bool, repeat: bool, flags: u64) -> bool {
        if !down {
            let ours = self.media_down.contains(&key);
            self.media_down.retain(|k| *k != key);
            return ours;
        }
        let Some((k, fine)) = self.engine.cfg.knob(Trigger::Media(key)).zip(keys::media_step(flags)).filter(|_| !self.locked) else { return false };
        if !self.media_down.contains(&key) {
            self.media_down.push(key);
        }
        // Held, it would go on and off.
        if !(repeat && k == Knob::Mute) {
            self.turn(k, fine);
        }
        true
    }

    fn turn(&mut self, k: Knob, fine: bool) {
        let (dial, turn) = levels::meaning(k, fine);
        if self.dry {
            eprintln!("{dial:?} {turn:?}");
        }
        self.level_job(dial, turn, None);
    }
    fn level_job(&self, dial: Dial, turn: crate::dials::Turn, reply: Option<mpsc::Sender<Reply>>) {
        let step = self.engine.cfg.n(if dial == Dial::Volume { N::VolumeStep } else { N::BrightnessStep });
        let _ = self.levels.send(Job::Turn { dial, turn, step, front: ffi::front_app(), pointer: ffi::pointer(), reply });
    }

    fn show_level(&mut self, o: &Outcome) {
        if self.dry {
            eprintln!("shows {:?} {:?}{} on display {}", o.dial, o.level, if o.muted { " muted" } else { "" }, o.display);
        }
        if self.show && !self.locked {
            let sign = Sign { bright: o.dial == Dial::Brightness, level: o.level.as_ref().map(|v| *v).map_err(String::as_str), muted: o.muted };
            self.overlay.level(&self.engine.cfg, &sign, ffi::bounds(o.display));
            // A sentence takes longer to read than a number.
            self.sign_until = Some((ffi::now() + if o.level.is_ok() { 1.1 } else { 2.6 }, false));
        }
    }

    /// What is due of all this.
    fn tick_levels(&mut self, now: f64) {
        if let Some((key, k, at)) = self.held_knob
            && at <= now
        {
            // Its release can get lost, for example when a password field appears.
            let on = k != Knob::Mute && ffi::key_is_down(key);
            self.held_knob = on.then(|| (key, k, now + ffi::key_repeat().1.max(0.03)));
            if on {
                self.turn(k, false);
            }
        }
        if let Some((at, fading)) = self.sign_until
            && at <= now
        {
            self.overlay.level_out(fading);
            self.sign_until = (!fading).then_some((now + 0.3, true));
        }
        if self.dim_at.iter().any(|t| *t <= now) {
            self.dim_at.retain(|t| *t > now);
            let _ = self.levels.send(Job::Changed);
        }
    }

    fn levels_command(&mut self, args: &[String], reply: mpsc::Sender<Reply>) {
        self.refresh();
        let what = args.get(1).map(String::as_str);
        let dial = if args[0] == "volume" { Dial::Volume } else { Dial::Brightness };
        match (args[0].as_str(), what) {
            ("monitors", None) => drop(self.levels.send(Job::List(reply))),
            ("monitors", Some("ask")) => drop(self.levels.send(Job::AskAgain(reply))),
            ("monitors", Some(w)) => drop(reply.send(Err(format!("'{w}' is not ask")))),
            (_, w) => match levels::asked(dial, w) {
                Ok(t) => self.level_job(dial, t, Some(reply)),
                Err(e) => drop(reply.send(Err(e))),
            },
        }
        self.settle();
    }

    fn lock(&mut self, on: bool) {
        self.held_knob = None;
        self.locked = on;
        self.engine.stop();
        if self.detour.is_some() {
            self.end_detour();
        }
        // There, Keyhop hears no keys, so it cannot make an Esc out of a short Control.
        self.remap(!on);
        self.remap_soon();
        self.dim_soon();
        self.settle();
    }

    fn key(&mut self, code: u16, down: bool, repeat: bool) -> Fate {
        self.look();
        self.others += u64::from(down);
        let now = ffi::now();
        let swapped = self.engine.swap(now, code, down, repeat);
        let kept = self.engine.key(now, swapped.unwrap_or(code), down, repeat);
        if self.focus.has() || self.detour.is_some() {
            // From here on, a release that gets lost will be noticed.
            self.check_held(now);
        }
        let fate = if kept { Fate::Keep } else { swapped.map_or(Fate::Pass, Fate::Become) };
        if self.dry {
            eprintln!("key {code} {} {fate:?}, modifiers {:x}", if down { "down" } else { "up" }, self.engine.modifiers().0);
        }
        self.settle();
        fate
    }

    fn tick(&mut self, now: f64) {
        self.look();
        if self.engine.tap_waits() {
            let others = self.others();
            self.engine.others_are(others);
        } else if self.late() {
            self.another_key();
        }
        self.check_held(now);
        self.engine.tick(now);
        self.tick_levels(now);
        if self.remap_at.iter().any(|t| *t <= now) {
            self.remap_at.retain(|t| *t > now);
            // After sleep, or without a keyboard that was there, a release may be missing.
            self.engine.modifiers_now(ffi::flags_now());
            self.remap(!self.locked);
        }
        if self.redraw_at.is_some_and(|t| t <= now) {
            self.redraw();
        }
        if self.save_at.is_some_and(|t| t <= now) {
            self.save();
        }
        self.settle();
    }

    /// After the engine has heard of something: carry out what it wants.
    fn settle(&mut self) {
        for a in self.engine.take() {
            self.act(a);
        }
        // Listen first and draw second: the next key may be only milliseconds away.
        let (now, wanted) = (ffi::now(), self.engine.wants_keys());
        if self.engine.clicking() {
            self.make_way(now);
        }
        let mut has = self.focus.has();
        if has || !self.guarded {
            self.asked_at = None;
        }
        // Not while a key is down: it would go on as a letter.
        if self.detour.is_some() && !(self.engine.holding() && (self.guarded || self.engine.has_key())) {
            self.end_detour();
        }
        // Not a moment longer than needed: somebody may want to type the password now.
        if !wanted || has && !self.engine.holding() {
            if has && self.dry {
                eprintln!("gives it back");
            }
            self.focus.give_back();
            self.asked_at = None;
            has = false;
        } else if self.detour.is_some() {
            // The keys come another way.
        } else if !has && !self.dry && self.guarded && self.engine.holding() && self.no_use(now) {
            self.focus.give_back();
            self.asked_at = None;
            self.make_detour();
        } else if !has && self.guarded && self.engine.holding() && now >= self.focus_at {
            self.focus.take();
            self.asked_at.get_or_insert(now);
            has = true;
            if self.dry {
                eprintln!("has the keyboard");
            }
        }
        // Keys that the tap took would never get to the panel, nor count as down for macOS.
        if self.listening != (wanted && !has && self.detour.is_none()) {
            self.listening = !self.listening;
            self.taps.iter().for_each(|t| t.1.enable(self.listening));
        }
        if self.watching != self.engine.listening_for_tap() {
            self.watching = !self.watching;
            self.clicks.iter().for_each(|t| t.enable(self.watching));
        }
        let hit = self.engine.hit();
        if self.which != self.engine.cfg.which {
            self.which = self.engine.cfg.which;
            if let Err(e) = std::fs::write(last_grid(), GRIDS[self.which].0) {
                eprintln!("keyhop: which grid it is was not saved: {e}");
            }
        }
        if self.show {
            self.overlay.show(&self.engine.cfg, self.engine.view(), self.engine.marks(), self.engine.pointer());
            if let Some((at, button)) = hit {
                self.hit_until = self.overlay.hit(&self.engine.cfg, at, button).map(|s| now + s);
            } else if self.hit_until.is_some_and(|t| t <= now) {
                self.hit_until = None;
                self.overlay.hit_over();
            }
        }
        self.claim();
        let on = self.engine.active();
        if on != self.busy.is_some() {
            let p = msg!(Id; ffi::class(c"NSProcessInfo"), c"processInfo");
            if let Some(b) = self.busy.take() {
                msg!((); p, c"endActivity:", Id = b.id());
            } else {
                // Started by the user, timing matters, but the display may still go to sleep.
                self.busy = ffi::Cf::keep(msg!(Id; p, c"beginActivityWithOptions:reason:", u64 = 0xff_00ef_ffff, Id = name!("Keyhop is on")));
            }
        }
        self.frames.run(self.engine.moving(now));
        let watch = (self.late() && self.engine.listening_for_tap()).then_some(now + 0.008);
        let focus = if self.asked_at.is_some() {
            self.asked_at.map(|t| (t + REFUSED).max(now + 0.005))
        } else if has || self.detour.is_some() || !self.engine.holding() {
            None
        } else if self.guarded {
            Some(self.focus_at)
        } else {
            (now < self.alert_until).then_some(self.focus_at.max(now + 0.002))
        };
        let remap = self.remap_at.iter().copied().min_by(f64::total_cmp);
        let dim = self.dim_at.iter().copied().min_by(f64::total_cmp);
        let more = [dim, self.held_knob.map(|h| h.2), self.sign_until.map(|s| s.0), self.hit_until];
        let next = [self.engine.next(now), watch, focus, remap, self.save_at, self.redraw_at].into_iter().chain(more).flatten().min_by(f64::total_cmp);
        self.timer.fire_in(next.map(|t| t - now));
    }

    /// Hand back the keyboard for a click: a window without it takes the first one only as a request for it.
    /// Whether macOS does not give up the keyboard here.
    fn no_use(&self, now: f64) -> bool {
        self.asked_at.map_or_else(ffi::asks_for_password, |t| now >= t + REFUSED)
    }
    fn make_detour(&mut self) {
        let knobs = self.engine.cfg.monitor.iter().map(|m| &m.0);
        let own: Vec<u16> = self.starts().chain(&self.engine.cfg.off).chain(knobs).filter_map(|t| t.plain()).collect();
        let stand_ins = keys::stand_ins(&self.engine.cfg.all_keys(), &own);
        // The next key may be only milliseconds away, so the helper comes last.
        self.detour = Some(Detour { stand_ins, helper: None });
        self.claim();
        self.switch_keys();
        self.detour.iter_mut().for_each(Detour::guard);
    }
    fn end_detour(&mut self) {
        let d = self.detour.take();
        self.switch_keys();
        if let Some(d) = d {
            d.over();
        }
    }
    fn switch_keys(&self) {
        remap::detour(&self.engine.cfg, self.detour.as_ref().map(|d| &d.stand_ins[..]));
    }
    fn check_held(&mut self, now: f64) {
        let d = &self.detour;
        self.engine.check_held(now, |c| ffi::key_is_down(d.as_ref().map_or(c, |d| d.sent_for(c))));
    }

    fn make_way(&mut self, now: f64) {
        self.asked_at = None;
        if self.focus.give_back() {
            self.alert_until = now + 0.15;
        }
        self.focus_at = now + GAP;
    }

    /// Everything from `[start]`.
    fn starts(&self) -> impl Iterator<Item = &Trigger> {
        self.engine.cfg.start.iter().map(|s| &s.0)
    }

    /// Hold the hot keys from `[start]` and those that do nothing. In a password field also those with Fn,
    /// unless the panel hears all keys anyway.
    fn claim(&mut self) {
        let combo = |t: &Trigger| if let Trigger::Key { code, mods } = t { Some((*code, *mods)) } else { None };
        let knobs = self.engine.cfg.monitor.iter().map(|m| &m.0);
        let mut want: Vec<Combo> = self.starts().chain(&self.engine.cfg.off).chain(knobs).filter_map(combo).collect();
        if self.guarded && self.engine.with_fn() && !self.engine.active() {
            want.extend(self.engine.cfg.with_fn.iter().map(|k| (k.0, carbon::FN)));
        }
        if self.detour.is_some() {
            // Shift and Option mean something in the grid and in hints.
            want.extend(keys::coming().flat_map(|k| [0, carbon::SHIFT, carbon::OPT].map(|m| (k, m))));
            want.sort_unstable();
            want.dedup();
        }
        if want != self.held {
            self.hot.set(&want);
            self.held = want;
        }
    }

    fn act(&mut self, a: Act) {
        if let Act::Press { .. } = a {
            self.make_way(ffi::now());
        }
        if self.dry {
            eprintln!("{a:?}");
            if let Act::Look(ask) = a {
                // Three places: two keys make labels of one and of two letters.
                let at = |x| Rect::new(x, 100.0, 50.0, 20.0);
                post(Event::Targets(ask, vec![at(100.0).into(), at(200.0).into(), at(300.0).into()]));
            }
            return;
        }
        let number = |b: Button| match b {
            Button::Left => 0,
            Button::Right => 1,
            Button::Middle => 2,
        };
        // macOS has separate event types for the left, the right and any other button.
        let kind = |b: Button, of: [u32; 3]| of[number(b) as usize];
        match a {
            Act::Move { to, flags } => {
                self.mouse.post(5, to, 0, 0, flags, pt(to.x - self.last.x, to.y - self.last.y));
                self.last = to;
            }
            Act::Drag { to, button, flags } => {
                self.mouse.post(kind(button, [6, 7, 27]), to, number(button), 1, flags, pt(to.x - self.last.x, to.y - self.last.y));
                self.last = to;
            }
            Act::Press { at, button, clicks, flags } => {
                self.mouse.post(kind(button, [1, 3, 25]), at, number(button), clicks, flags, Point::default());
            }
            Act::Release { at, button, clicks, flags } => self.mouse.post(kind(button, [2, 4, 26]), at, number(button), clicks, flags, Point::default()),
            Act::Scroll { x, y, flags } => self.mouse.scroll(x, y, flags),
            Act::Key { code, flags } => ffi::press(code, flags),
            Act::KeyUp { code, flags } => ffi::let_go(code, flags),
            Act::Beep => ffi::beep(),
            Act::Look(ask) => {
                let (front, screens) = (ffi::front_app(), self.engine.screens().to_vec());
                let read = move || {
                    let r = ffi::pooled(|| targets::read(front, false, &screens));
                    if r.took > Duration::from_millis(250) {
                        eprintln!("keyhop: finding {} hints took {:?} ({} elements asked)", r.found.len(), r.took, r.asked);
                    }
                    post(Event::Targets(ask, r.found));
                };
                drop(std::thread::Builder::new().name("hints".into()).spawn(read));
            }
        }
    }

    // --- Settings ---------------------------------------------------------------------------

    /// Take over the settings file if it has changed.
    fn refresh(&mut self) {
        let t = changed_at();
        if t != self.stamp && self.unsaved.is_empty() {
            self.reload();
        }
    }

    fn reload(&mut self) {
        self.stamp = changed_at();
        self.engine.cfg = load();
        self.hear_media();
        self.redraw();
        self.remap(!self.locked);
    }

    /// It takes a moment until a new keyboard can be told anything, and longer over Bluetooth.
    fn remap_soon(&mut self) {
        self.remap_at = [0.2, 1.0, 4.0].map(|s| ffi::now() + s).into();
    }

    fn dim_soon(&mut self) {
        self.dim_at = [0.1, 1.5, 5.0].map(|s| ffi::now() + s).into();
    }

    /// `there`: whether Keyhop can do its part of it.
    fn remap(&mut self, there: bool) {
        // The sandbox runs beside the real thing and must not change anybody's keys.
        if !self.dry {
            self.engine.spare = remap::apply(&self.engine.cfg, there, self.detour.as_ref().map(|d| &d.stand_ins[..]));
        }
    }

    fn redraw(&mut self) {
        self.redraw_at = None;
        let s = screens();
        self.engine.set_screens(s.iter().map(|x| x.0).collect());
        self.overlay = Overlay::new(&self.engine.cfg, &s);
        self.frames = Frames::new(frame);
        self.dim_soon();
        self.sign_until = None;
        self.hit_until = None;
    }

    /// A setting changes now, and in the file once it has stayed the same for a moment.
    fn change(&mut self, n: N, v: f64) {
        self.engine.cfg.set(n, v);
        self.unsaved.retain(|(x, _)| *x != n);
        self.unsaved.push((n, self.engine.cfg.n(n)));
        let soon = Some(ffi::now() + 0.4);
        self.save_at = soon;
        match n {
            N::Opacity => self.overlay.strength(&self.engine.cfg),
            _ if NUMS[n as usize].section == "look" => self.redraw_at = soon,
            _ => {}
        }
    }

    fn save(&mut self) {
        self.save_at = None;
        if self.unsaved.is_empty() {
            return;
        }
        // If somebody has edited the file since, `refresh` still has to see that.
        let known = changed_at() == self.stamp;
        let changes: Vec<_> = std::mem::take(&mut self.unsaved).into_iter().map(|(n, v)| config::number(n, v)).collect();
        match config::save(&changes) {
            Ok(()) if known => self.stamp = changed_at(),
            Ok(()) => {}
            Err(e) => eprintln!("keyhop: the settings were not saved: {e}"),
        }
    }

    fn open_settings(&mut self) {
        let p = self.panel.get_or_insert_with(Panel::new);
        p.show_values(&self.engine.cfg);
        p.open(self.dry);
    }

    // --- The command line -------------------------------------------------------------------

    fn command(&mut self, args: &[String]) -> Reply {
        let now = ffi::now();
        self.refresh();
        self.look();
        match args.first().map_or("", String::as_str) {
            "grid" => self.engine.toggle_grid(),
            "free" => self.engine.toggle_free(now),
            "hints" => self.engine.toggle_hints(now),
            "settings" => self.open_settings(),
            "reload" => self.reload(),
            "quit" => {}
            "status" => {
                let v = self.engine.view();
                let yes = |b: bool| if b { "on" } else { "off" };
                return Ok(format!(
                    "grid {}, hints {}, free mode {}, password field guard {}, listening to {}{}, {} hot keys, {} display(s)",
                    yes(v.grid.is_some()),
                    yes(v.hints.is_some()),
                    yes(v.free),
                    yes(self.guarded),
                    if self.listening {
                        "keys"
                    } else if self.detour.is_some() {
                        "stand-ins"
                    } else {
                        "modifiers only"
                    },
                    if self.media.is_some() { " and the keys for volume and brightness" } else { "" },
                    self.hot.len(),
                    self.engine.screens().len()
                ));
            }
            other => return Err(format!("unknown command '{other}'; see keyhop help")),
        }
        self.settle();
        Ok(String::new())
    }
}
