use super::*;
use crate::config;
use crate::keys::code;

const MAIN: Rect = Rect::new(0.0, 0.0, 2560.0, 1440.0);
const LAPTOP: Rect = Rect::new(2560.0, 323.0, 1728.0, 1117.0);

/// An engine with a clock, and shorthands for a person at the keyboard.
struct Desk {
    e: Engine,
    t: f64,
    others: u64,
    acts: Vec<Act>,
    /// Off: the display is asleep, or does not say when it shows something.
    display: bool,
}

impl Desk {
    fn new(settings: &str) -> Desk {
        let (mut cfg, wrong) = config::parse(settings);
        cfg.set(N::Speed, 300.0);
        cfg.set(N::Smooth, 0.9);
        assert!(wrong.is_empty(), "{wrong:?}");
        let mut e = Engine::new(cfg, vec![LAPTOP, MAIN]);
        e.pointer_is(0.0, pt(1000.0, 700.0));
        Desk { e, t: 100.0, others: 0, acts: vec![], display: true }
    }
    /// Let time pass the way the app does: tick whenever the engine asks for it, and with a 60 Hz display.
    fn wait(&mut self, secs: f64) -> &mut Desk {
        let end = self.t + secs;
        let shown = |t: f64| (t * 60.0 + 1e-6).floor() / 60.0 + 1.0 / 60.0;
        loop {
            let frame = (self.e.moving(self.t) && self.display).then_some(shown(self.t));
            let Some(n) = [self.e.next(self.t), frame].into_iter().flatten().min_by(f64::total_cmp).filter(|n| *n <= end) else { break };
            self.t = n.max(self.t + 1e-7);
            if frame == Some(n) { self.e.frame(self.t, self.t + 1.0 / 60.0) } else { self.e.tick(self.t) }
            self.acts.extend(self.e.take());
        }
        self.t = end;
        self
    }
    fn modifier(&mut self, name: &str, down: bool) -> &mut Desk {
        let m = Mods::named(name);
        let all = if down { self.e.mods.with(m) } else { self.e.mods.without(m) };
        self.e.modifier(self.t, m, down, all, self.others);
        self.acts.extend(self.e.take());
        self.wait(0.03)
    }
    /// A tap, and a look at what it opens, which may have to wait for a second one.
    fn tap(&mut self, name: &str) -> &mut Desk {
        self.quick_tap(name);
        if self.e.tap_waits() { self.wait(0.25) } else { self }
    }
    fn quick_tap(&mut self, name: &str) -> &mut Desk {
        self.modifier(name, true).modifier(name, false)
    }
    /// Returns whether the key was kept from the app.
    fn down(&mut self, k: &str) -> bool {
        let took = self.e.key(self.t, code(k).unwrap(), true, false);
        self.acts.extend(self.e.take());
        self.wait(0.03);
        took
    }
    fn up(&mut self, k: &str) -> bool {
        let took = self.e.key(self.t, code(k).unwrap(), false, false);
        self.acts.extend(self.e.take());
        self.wait(0.03);
        took
    }
    fn press(&mut self, keys: &str) -> &mut Desk {
        for k in keys.split(' ') {
            let (d, u) = (self.down(k), self.up(k));
            assert_eq!(d, u, "a press and its release go the same way ({k})");
        }
        self
    }
    /// What happened to the mouse, without the plain movements in between.
    fn did(&mut self) -> String {
        self.wait(0.2);
        let at = |p: &Point| format!("{:.0},{:.0}", p.x, p.y);
        let mut s: Vec<String> = vec![];
        for a in std::mem::take(&mut self.acts) {
            match a {
                Act::Press { at: p, button, clicks, flags } => s.push(format!("{button:?}{clicks}{} {}", if flags == 0 { String::new() } else { format!("+{flags:x}") }, at(&p))),
                Act::Release { at: p, .. } => s.push(format!("up {}", at(&p))),
                Act::Key { code, flags } => s.push(format!("key {code}{}", if flags == 0 { String::new() } else { format!("+{flags:x}") })),
                _ => {}
            }
        }
        s.join(" | ")
    }
    fn path(&self) -> Option<Vec<usize>> {
        self.e.view().grid.map(|g| g.path)
    }
    fn free(&self) -> bool {
        self.e.view().free
    }
}

#[test]
fn tap_type_click() {
    let mut d = Desk::new("");
    assert!(!d.e.wants_keys(), "asleep, Keyhop does not listen to keys");
    d.tap("left-cmd");
    assert_eq!(d.path(), Some(vec![]));
    // A: first column. A: 11th row. Q: first small cell, 25.6 x 16 points.
    d.press("a a");
    assert_eq!(d.path(), Some(vec![0, 10]));
    assert_eq!(d.e.view().grid.unwrap().aim, Some(pt(128.0, 504.0)));
    d.press("q");
    assert_eq!(d.did(), "Left1 13,488 | up 13,488");
    assert_eq!(d.path(), None);
    d.wait(1.0);
    assert!(!d.e.wants_keys(), "asleep again");
}

#[test]
fn only_a_real_tap_counts() {
    let mut d = Desk::new("");
    // Cmd-V: another key was pressed meanwhile.
    d.modifier("left-cmd", true);
    d.others += 1;
    d.modifier("left-cmd", false);
    assert_eq!(d.path(), None);
    // Held too long.
    d.modifier("left-cmd", true).wait(0.4).modifier("left-cmd", false);
    assert_eq!(d.path(), None);
    // With Shift, in both orders.
    d.modifier("left-shift", true).tap("left-cmd").modifier("left-shift", false);
    d.modifier("left-cmd", true).tap("left-shift").modifier("left-cmd", false);
    assert_eq!(d.path(), None);
    // Seen in a password field by looking at the keys.
    d.modifier("left-cmd", true);
    d.e.not_a_tap();
    d.modifier("left-cmd", false);
    assert_eq!(d.path(), None);
    // The other Cmd key means nothing.
    d.tap("right-cmd");
    assert_eq!(d.path(), None);
}

#[test]
fn the_last_key_clicks_at_once_and_only_once() {
    let mut d = Desk::new("");
    d.tap("left-cmd").press("a a").down("q");
    assert_eq!(d.did(), "Left1 13,488 | up 13,488", "while the key is still down");
    // Its repeats and its release are not for the app, the next press is.
    assert!(d.e.key(d.t, code("q").unwrap(), true, true) && d.up("q"));
    assert!(!d.down("q") && !d.up("q"));
    assert_eq!(d.did(), "");
}

#[test]
fn right_option_makes_it_a_right_click() {
    let mut d = Desk::new("");
    d.tap("left-cmd").press("a a").modifier("right-opt", true).press("q").modifier("right-opt", false);
    assert_eq!(d.did(), "Right1 13,488 | up 13,488");
    assert!(!d.free(), "that was no tap");
    // Shift goes along with the click.
    d.wait(1.0).tap("left-cmd").press("a a").modifier("left-shift", true).press("q").modifier("left-shift", false);
    assert_eq!(d.did(), "Left1+20002 13,488 | up 13,488");
}

#[test]
fn space_clicks_the_middle_of_what_is_typed() {
    let mut d = Desk::new("");
    d.tap("left-cmd").press("a a").down("space");
    assert_eq!((d.did().as_str(), d.path()), ("Left1 128,504 | up 128,504", None), "while the key is still down");
    // Its repeats and its release are not for the app, the next press is.
    assert!(d.e.key(d.t, code("space").unwrap(), true, true) && d.up("space"));
    assert!(!d.down("space") && !d.up("space"));
    // After one key it is the middle of the column.
    d.wait(1.0).tap("left-cmd").press("; space");
    assert_eq!((d.did().as_str(), d.path()), ("Left1 2432,720 | up 2432,720", None));
    d.wait(1.0).tap("left-cmd").press("a a").modifier("right-opt", true).press("space").modifier("right-opt", false);
    assert_eq!((d.did().as_str(), d.path(), d.free()), ("Right1 128,504 | up 128,504", None, false));
    // In free mode too, where Space is the button: one click, and nothing stays held.
    d.wait(1.0).tap("right-opt").tap("left-cmd").press("a a space");
    assert_eq!((d.did().as_str(), d.path(), d.free()), ("Left1 128,504 | up 128,504", None, true));
    d.wait(1.0);
    run(&mut d, &["l"], 0.2);
    assert!(!d.acts.iter().any(|a| matches!(a, Act::Drag { .. })));
}

#[test]
fn the_burst_comes_with_the_click() {
    let mut d = Desk::new("");
    d.tap("left-cmd").press("a q");
    assert_eq!(d.e.hit(), None);
    d.press("q").wait(0.1);
    let at = d.e.pointer();
    assert_eq!(d.e.hit(), Some((at, Button::Left)));
    assert_eq!(d.e.hit(), None, "once");
    // Not for hints, free mode or going there without a click.
    d.hints().answer(3).press("a").wait(0.1);
    d.tap("right-opt").press("space").wait(0.1).tap("right-opt");
    d.tap("left-cmd").press("a q esc").wait(0.1);
    assert_eq!(d.e.hit(), None);
    d.tap("left-cmd").press("a").modifier("right-opt", true).press("space").modifier("right-opt", false).wait(0.1);
    assert_eq!(d.e.hit().map(|h| h.1), Some(Button::Right));
}

#[test]
fn four_keys_and_rows_that_pick_together() {
    let row = "{ cols = 1, rows = 3, keys = 'QWERT YUIOP ASDFG HJKL; ZXCVB NM,./' }";
    let all = "{ cols = 10, rows = 3, keys = 'QWERT YUIOP ASDFG HJKL; ZXCVB NM,./' }";
    let mut d = Desk::new(&format!("[grid]\nfirst = {all}\nsecond = {row}\nthird = {row}\nfourth = {all}\n"));
    // Any key of a row will do. Nothing happens before the fourth.
    for keys in ["u q z", "u p m", "u u /"] {
        d.tap("left-cmd").press(keys);
        assert_eq!((d.did().as_str(), d.path()), ("", Some(vec![6, 0, 2])), "{keys}");
        d.press("a").wait(0.1);
        assert_eq!((d.path(), d.e.pointer()), (None, pt(1548.8, 1440.0 / 9.0 - 1440.0 / 54.0)), "{keys}");
        assert_eq!(d.did(), "Left1 1549,133 | up 1549,133", "{keys}");
    }
    // A step back takes one key back, and Esc goes there only with three keys typed.
    d.tap("left-cmd").press("u j backspace");
    assert_eq!(d.path(), Some(vec![6]));
    d.press("j esc");
    assert_eq!((d.path(), d.e.pointer().x), (None, 1548.8));
    d.tap("left-cmd").press("u j j esc");
    assert_eq!((d.did().as_str(), d.path(), d.e.pointer()), ("", None, pt(1664.0, 240.0)));
}

#[test]
fn escape_after_two_keys_only_moves() {
    let mut d = Desk::new(config::CHANGED);
    d.tap("left-cmd").press("a a esc");
    assert_eq!((d.did().as_str(), d.path(), d.e.pointer()), ("", None, pt(128.0, 504.0)));
    // So does Caps Lock. Earlier, or with left Cmd, the pointer stays.
    d.tap("left-cmd").press("; a").tap("left-ctrl");
    assert_eq!((d.did().as_str(), d.path(), d.e.pointer()), ("", None, pt(2432.0, 504.0)));
    d.tap("left-cmd").press("a esc").tap("left-cmd").press("esc").tap("left-cmd").press("a a").tap("left-cmd");
    assert_eq!((d.did().as_str(), d.path(), d.e.pointer()), ("", None, pt(2432.0, 504.0)));
}

#[test]
fn other_grid_keys() {
    let mut d = Desk::new("");
    d.tap("left-cmd").press("a q");
    assert_eq!(d.path(), Some(vec![0, 0]));
    d.press("backspace");
    assert_eq!(d.path(), Some(vec![0]));
    d.press("backspace backspace");
    assert_eq!(d.path(), Some(vec![]));
    assert_eq!(d.e.view().grid.unwrap().screen, 0);
    d.tap("right-shift");
    assert_eq!(d.e.view().grid.unwrap().screen, 1);
    d.tap("right-shift").tap("left-shift");
    assert_eq!(d.e.view().grid.unwrap().screen, 1);
    d.press("a a q");
    assert_eq!(d.did(), "Left1 2569,702 | up 2569,702");

    // Keys without a meaning stay here, function keys and shortcuts do not.
    d.wait(1.0).tap("left-cmd");
    assert!(d.down("space") && d.up("space") && d.down("1") && d.up("1"));
    assert!(!d.down("f5"));
    assert_eq!((d.did().as_str(), d.path()), ("", Some(vec![])));
    for (held, key) in [("left-cmd", "tab"), ("left-cmd", "a"), ("left-opt", "h"), ("left-ctrl", "c")] {
        d.e.stop();
        d.tap("left-cmd").modifier(held, true);
        assert!(!d.down(key) && d.path().is_none(), "{held} {key} is for the app");
        d.modifier(held, false);
    }
    d.e.stop();
    d.tap("left-cmd").tap("left-cmd");
    assert_eq!(d.path(), None);
}

/// How far the pointer moved.
fn run(d: &mut Desk, keys: &[&str], secs: f64) -> Point {
    let a = d.e.pointer();
    keys.iter().for_each(|k| assert!(d.down(k)));
    d.wait(secs - 0.03 * keys.len() as f64);
    let b = d.e.pointer();
    keys.iter().for_each(|k| assert!(d.up(k)));
    d.wait(0.5);
    pt(b.x - a.x, b.y - a.y)
}

#[test]
fn free_mode_moves() {
    let mut d = Desk::new("");
    d.tap("right-opt");
    assert!(d.free());
    let p = run(&mut d, &["l"], 1.0);
    assert!((p.x - 300.0).abs() < 8.0 && p.y == 0.0, "{p:?}");
    let p = run(&mut d, &["h", "k"], 0.5);
    assert!((p.x + 150.0).abs() < 8.0 && p.y < -130.0, "{p:?}");
    let p = run(&mut d, &["s", "j"], 0.5);
    assert!((p.y - 435.0).abs() < 30.0, "{p:?}");
    let p = run(&mut d, &["a", "j"], 1.0);
    assert!((p.y - 98.0).abs() < 5.0, "{p:?}");
    // One quick press still moves a little, at once.
    d.e.key(d.t, code("l").unwrap(), true, false);
    assert!(matches!(d.e.take()[..], [Act::Move { .. }]));
    d.up("l");
    d.press("esc");
    assert!(!d.free());
    assert!(!d.down("l"));
}

#[test]
fn free_mode_buttons_drag_and_double_click() {
    let mut d = Desk::new("");
    d.tap("right-opt").press("space space g");
    assert_eq!(d.did(), "Left1 1000,700 | up 1000,700 | Left2 1000,700 | up 1000,700 | Right1 1000,700 | up 1000,700");
    d.down("space");
    let p = run(&mut d, &["l"], 0.5);
    assert!(p.x > 100.0 && d.acts.iter().any(|a| matches!(a, Act::Drag { button: Button::Left, .. })));
    assert!(!d.acts.iter().any(|a| matches!(a, Act::Release { .. } | Act::Move { .. })));
    d.up("space");
    assert!(d.did().contains("up"));
    // Cmd-click, and shortcuts that go through.
    d.wait(1.0).modifier("left-cmd", true).press("space");
    assert!(d.did().starts_with("Left1+100008"));
    assert!(!d.down("l"), "Cmd-L is for the browser");
    d.modifier("left-cmd", false);
    assert!(d.free() && !d.down("enter") && !d.down("t"));
}

#[test]
fn free_mode_scrolls_smoothly() {
    let mut d = Desk::new("");
    d.tap("right-opt");
    let mut total = |keys: &[&str]| {
        run(&mut d, keys, 1.0);
        std::mem::take(&mut d.acts).iter().fold((0, 0), |s, a| if let Act::Scroll { x, y, .. } = a { (s.0 + x, s.1 + y) } else { s })
    };
    let (x, y) = total(&["m"]);
    assert!(x == 0 && (-840..-740).contains(&y), "{y}");
    let (_, y) = total(&["d", ","]);
    assert!((3300..3600).contains(&y), "{y}");
    let (x, y) = total(&["."]);
    assert!(y == 0 && x < -740, "{x}");
}

#[test]
fn the_display_sets_the_pace_but_not_the_distance() {
    let far = |display| {
        let mut d = Desk::new("");
        d.tap("right-opt").acts.clear();
        d.display = display;
        let p = run(&mut d, &["l"], 1.0);
        let moves = d.acts.iter().filter(|a| matches!(a, Act::Move { .. })).count();
        (p.x, moves)
    };
    let ((with, n), (without, m)) = (far(true), far(false));
    assert!((58..=68).contains(&n) && (42..=52).contains(&m), "{n} and {m} steps");
    assert!((with - without).abs() < 13.0, "{with} and {without}");
}

/// The ring stays with a pointer that a hand moves: a look with every picture, but only as long as it moves.
#[test]
fn free_mode_follows_a_hand() {
    let mut d = Desk::new("");
    d.e.pointer_is(d.t, pt(900.0, 700.0));
    assert!(!d.e.moving(d.t), "not without free mode");
    d.tap("right-opt").wait(1.0);
    assert!(!d.e.moving(d.t), "nothing moves");
    d.e.pointer_is(d.t, pt(900.0, 700.0));
    assert!(!d.e.moving(d.t), "it is where it was");
    for x in 0..30 {
        d.e.pointer_is(d.t, pt(901.0 + f64::from(x), 700.0));
        assert!(d.e.moving(d.t));
        d.wait(1.0 / 60.0);
    }
    assert_eq!(d.e.pointer(), pt(930.0, 700.0));
    d.wait(LED);
    assert!(!d.e.moving(d.t), "at rest again");
    assert!(d.acts.is_empty(), "looking moves nothing: {:?}", d.acts);
}

#[test]
fn free_mode_ends_when_idle() {
    let mut d = Desk::new("");
    d.tap("right-opt").wait(15.0);
    run(&mut d, &["l"], 0.2);
    d.wait(19.0);
    assert!(d.free());
    d.down("l");
    d.wait(30.0);
    assert!(d.free(), "held is not idle");
    d.up("l");
    d.wait(21.0);
    assert!(!d.free());
    d.wait(5.0);
    assert!(!d.e.wants_keys() && d.e.next(d.t).is_none(), "nothing left to do");
    let mut d = Desk::new("[free]\noff-after = 0");
    d.tap("right-opt").wait(500.0);
    assert!(d.free());
}

#[test]
fn free_mode_survives_the_grid() {
    let mut d = Desk::new("");
    d.tap("right-opt").tap("left-cmd").press("a a q");
    assert_eq!(d.did(), "Left1 13,488 | up 13,488");
    assert!(d.free() && d.path().is_none());
    d.wait(0.5);
    run(&mut d, &["l"], 0.2);
    assert!(d.e.pointer().x > 50.0);
    d.tap("left-cmd").tap("right-opt");
    assert!(!d.free() && d.path().is_none());
}

/// Clicking into a password field turns the guard on while the key is still down. Its release never
/// arrives, and nothing may stay stuck.
#[test]
fn a_password_field_does_not_leave_anything_stuck() {
    let mut d = Desk::new("");
    d.tap("right-opt");
    d.down("space");
    assert!(d.e.next(d.t).unwrap() < d.t + 0.01, "watches closely");
    d.e.guarded(true);
    assert_eq!(d.did(), "Left1 1000,700 | up 1000,700");
    // The next press comes to the panel and works as ever.
    d.wait(1.0).down("space");
    assert_eq!(d.did(), "Left1 1000,700");
    assert!(d.up("space"));
    assert_eq!(d.did(), "up 1000,700");

    // The panel keeps the keyboard when the guard ends, so movement goes on.
    d.down("l");
    d.e.guarded(false);
    let x = d.e.pointer().x;
    d.wait(1.0);
    assert!(d.e.pointer().x > x + 200.0);
    d.up("l");
    d.wait(1.0);
    // When it begins, movement stops.
    d.down("l");
    d.e.guarded(true);
    let x = d.e.pointer().x;
    d.wait(1.0);
    assert_eq!(d.e.pointer().x, x);
    d.up("l");
    // The last key of the grid is still down after its click, and the panel hears of its repeats.
    d.wait(1.0).tap("right-opt").tap("left-cmd").press("a a").down("q");
    assert!(!d.e.active() && !d.e.holding());
    d.e.check_held(d.t, |_| true);
    assert!(d.e.holding());
    d.e.check_held(d.t, |_| false);
    assert!(!d.e.holding() && !d.e.wants_keys());
}

#[test]
fn a_changed_key_whose_release_is_lost_is_forgotten() {
    let (h, left) = (code("h").unwrap(), code("left").unwrap());
    let mut d = Desk::new(&(config::CHANGED.to_string() + "[free.keys]\nleft = 'left'"));
    d.tap("right-opt");
    d.e.guarded(true);
    let press = |d: &mut Desk| {
        d.modifier("fn", true);
        assert_eq!(d.e.swap(d.t, h, true, false), Some(left));
        d.e.key(d.t, left, true, false);
        d.modifier("fn", false);
    };
    // macOS knows it as H.
    press(&mut d);
    d.e.check_held(d.t, |c| c == h);
    d.e.stop();
    assert!(!d.e.wants_keys());
    d.tap("right-opt");
    press(&mut d);
    d.e.check_held(d.t, |c| c == h);
    d.e.check_held(d.t, |_| false);
    d.tap("right-opt");
    assert!(!d.e.holding() && !d.e.wants_keys());
    // And if nothing is ever heard of it, time does it.
    d.tap("right-opt");
    press(&mut d);
    d.tap("right-opt").wait(4.0);
    assert!(!d.e.wants_keys());
}

#[test]
fn a_prompt_does_not_make_the_pointer_run_away() {
    let mut d = Desk::new("");
    let l = code("l").unwrap();
    d.tap("right-opt").down("l");
    d.wait(0.5);
    // A password prompt comes up. The pointer stops, and nothing goes on without a word from macOS.
    d.e.guarded(true);
    d.wait(0.1);
    let x = d.e.pointer().x;
    d.e.key(d.t, l, true, true);
    d.wait(1.0);
    assert_eq!(d.e.pointer().x, x);
    // The key is still down: it repeats, macOS says so, and the pointer goes on.
    d.e.check_held(d.t, |c| c == l);
    d.e.key(d.t, l, true, true);
    d.wait(0.5);
    let y = d.e.pointer().x;
    assert!(y > x + 100.0);
    // Its release may get lost, but macOS knows.
    d.e.check_held(d.t, |_| false);
    d.wait(0.3);
    let z = d.e.pointer().x;
    d.wait(3.0);
    assert!(d.e.pointer().x == z && z < y + 20.0 && d.free());
}

#[test]
fn a_prompt_lets_go_of_the_button() {
    let mut d = Desk::new("");
    d.tap("right-opt").down("space");
    d.e.guarded(true);
    d.e.check_held(d.t, |_| true);
    d.e.key(d.t, code("space").unwrap(), true, true);
    assert_eq!(d.did(), "Left1 1000,700 | up 1000,700", "and does not press it again");
}

#[test]
fn a_lost_release_is_found_by_asking() {
    let mut d = Desk::new("");
    d.tap("right-opt");
    d.e.guarded(true);
    d.down("l");
    d.e.check_held(d.t, |_| true);
    d.wait(0.1);
    d.e.check_held(d.t, |_| false);
    d.wait(0.3);
    let x = d.e.pointer().x;
    d.wait(1.0);
    assert_eq!(d.e.pointer().x, x);
    // macOS that never reports the key as down is not believed.
    d.down("l");
    d.e.check_held(d.t, |_| false);
    d.wait(1.0);
    assert!(d.e.pointer().x > x + 100.0);
}

#[test]
fn stopping_lets_go() {
    let mut d = Desk::new("");
    d.tap("right-opt").down("space");
    d.e.stop();
    d.acts.extend(d.e.take());
    assert_eq!(d.did(), "Left1 1000,700 | up 1000,700");
    // In the middle of a click.
    d.tap("left-cmd").press("a a");
    d.e.key(d.t, code("q").unwrap(), true, false);
    let press = d.e.next(d.t).unwrap();
    d.e.tick(press);
    d.e.stop();
    d.acts.extend(d.e.take());
    assert_eq!(d.did(), "Left1 13,488 | up 13,488");
    assert!(!d.e.wants_keys() && d.e.next(d.t).is_none());
}

#[test]
fn free_mode_always_lets_you_out() {
    for m in ["right-opt", "left-cmd", "left-ctrl", "left-shift"] {
        let mut d = Desk::new("");
        d.tap("right-opt").modifier(m, true);
        assert!(d.down("esc") && !d.free(), "with {m} still down");
    }
}

// --- Keys that become others ----------------------------------------------------------------

#[test]
fn caps_lock_alone_is_escape() {
    let mut d = Desk::new(config::CHANGED);
    d.tap("left-ctrl");
    assert_eq!(d.did(), "key 53");
    // Held for long, or with another key, it is Control.
    d.modifier("left-ctrl", true).wait(1.2).modifier("left-ctrl", false);
    d.modifier("left-ctrl", true);
    d.e.not_a_tap();
    d.modifier("left-ctrl", false);
    d.modifier("left-ctrl", true);
    d.others += 1;
    d.modifier("left-ctrl", false);
    assert_eq!(d.did(), "");
    // Together with Cmd it is Cmd-Esc, unless Cmd came later.
    d.modifier("left-cmd", true).tap("left-ctrl").modifier("left-cmd", false);
    assert!(d.did().starts_with("key 53+10"));
    d.modifier("left-ctrl", true).tap("left-shift").modifier("left-ctrl", false);
    assert_eq!(d.did(), "");
    // Karabiner does it already.
    d.e.spare = true;
    d.tap("left-ctrl");
    assert_eq!(d.did(), "");
}

#[test]
fn caps_lock_also_closes_what_is_open() {
    let mut d = Desk::new(config::CHANGED);
    d.tap("right-opt").tap("left-ctrl");
    assert!(!d.free());
    d.tap("left-cmd").press("a").tap("left-ctrl");
    assert_eq!((d.path(), d.did().as_str()), (None, ""), "and the app hears nothing of it");
}

#[test]
fn arrows_under_the_fingers() {
    let mut d = Desk::new(config::CHANGED);
    let swap = |d: &mut Desk, k: &str, down, repeat| d.e.swap(d.t, code(k).unwrap(), down, repeat);
    assert_eq!(swap(&mut d, "h", true, false), None);
    assert!(!d.e.wants_keys());
    d.modifier("fn", true);
    assert!(d.e.wants_keys());
    assert_eq!(["h", "j", "k", "l", "a"].map(|k| swap(&mut d, k, true, false)), [Some(123), Some(125), Some(126), Some(124), None]);
    assert_eq!(swap(&mut d, "h", true, true), Some(123));
    // They stay arrows until they are let go of, even without Fn.
    d.modifier("fn", false);
    assert!(d.e.wants_keys());
    assert_eq!(["h", "j", "k", "l"].map(|k| swap(&mut d, k, false, false)), [Some(123), Some(125), Some(126), Some(124)]);
    assert!(!d.e.wants_keys());
    // In a password field.
    d.e.press_with_fn(d.t, 4);
    d.acts.extend(d.e.take());
    assert_eq!(d.did(), "key 123+a00000");
}

// --- Hints ----------------------------------------------------------------------------------

impl Desk {
    /// Answer the engine's question with `n` buttons in a row, 40 points apart, from 120,110 on.
    fn answer(&mut self, n: usize) -> &mut Desk {
        self.acts.extend(self.e.take());
        let ask = self.acts.iter().rev().find_map(|a| if let Act::Look(i) = a { Some(*i) } else { None }).expect("a question");
        let at = |i: usize| Rect::new(100.0 + 40.0 * i as f64, 100.0, 40.0, 20.0);
        self.e.targets(ask, &(0..n).map(at).collect::<Vec<_>>());
        self
    }
    fn hints(&mut self) -> &mut Desk {
        self.e.toggle_hints(self.t);
        self
    }
    fn hinting(&self) -> bool {
        self.e.view().hints.is_some()
    }
    fn beeps(&mut self) -> usize {
        self.acts.extend(self.e.take());
        self.acts.iter().filter(|a| **a == Act::Beep).count()
    }
}

#[test]
fn a_double_tap_shows_hints() {
    let looks = |d: &Desk| d.acts.iter().filter(|a| matches!(a, Act::Look(_))).count();
    let mut d = Desk::new("");
    // The grid is not there in between. Hints begin when the key goes down again, not when it comes up.
    d.quick_tap("left-cmd");
    assert!(!d.e.active() && d.e.tap_waits() && looks(&d) == 0);
    d.modifier("left-cmd", true);
    assert!(d.path().is_none() && looks(&d) == 1);
    d.modifier("left-cmd", false).answer(3);
    assert!(d.hinting() && d.path().is_none());
    d.wait(1.0);
    assert!(d.path().is_none(), "nor does it come afterwards");
    // A single tap puts the grid in their place at once.
    d.press("esc").tap("left-cmd");
    assert!(!d.hinting() && d.path().is_some());
    d.press("esc");
    // Two slow taps, two different keys, or one with something in between are no double tap.
    d.wait(1.0).quick_tap("left-cmd").wait(0.4);
    assert!(d.path().is_some());
    d.quick_tap("left-cmd");
    assert!(looks(&d) == 1 && !d.e.active());
    d.wait(1.0).quick_tap("left-cmd").quick_tap("right-cmd").wait(1.0);
    assert!(looks(&d) == 1 && !d.e.active());
    d.wait(1.0).quick_tap("left-cmd");
    d.others += 1;
    d.quick_tap("left-cmd");
    assert!(looks(&d) == 1);
    d.wait(1.0).press("esc");
    // Cmd-C right after a tap is for the app.
    d.wait(1.0).quick_tap("left-cmd").modifier("left-cmd", true).answer(3);
    assert!(!d.down("c") && !d.e.active());
}

#[test]
fn a_shortcut_let_go_of_too_early_opens_nothing() {
    let mut d = Desk::new("");
    // Cmd-Space, but Cmd comes up just before Space goes down.
    d.quick_tap("left-cmd");
    d.others += 1;
    let n = d.others;
    d.e.others_are(n); // As the app does before every tick.
    d.wait(1.0);
    assert!(!d.e.active() && !d.e.tap_waits());
    // The same if it is a key that Keyhop hears, or another modifier.
    d.quick_tap("left-cmd").press("a").wait(1.0);
    assert!(!d.e.active());
    d.quick_tap("left-cmd").modifier("left-shift", true).wait(1.0).modifier("left-shift", false);
    assert!(!d.e.active());
    // Nothing else happened: a tap.
    d.quick_tap("left-cmd");
    d.e.others_are(n);
    d.wait(1.0);
    assert!(d.path().is_some());
    d.press("esc").wait(1.0).quick_tap("left-cmd").e.stop();
    d.wait(1.0);
    assert!(!d.e.active(), "the screen was locked meanwhile");
}

#[test]
fn it_listens_while_a_modifier_may_be_a_tap() {
    let mut d = Desk::new("");
    // Cmd-Space, with nothing but the key itself to say so.
    d.modifier("left-cmd", true);
    assert!(d.e.wants_keys());
    assert!(!d.down("space") && !d.e.wants_keys(), "it is for the app, and no other key is of interest");
    d.up("space");
    d.modifier("left-cmd", false).wait(1.0);
    assert!(!d.e.active());
    // After a tap, until it is clear what it was.
    d.quick_tap("left-cmd");
    assert!(d.e.wants_keys() && !d.down("space"));
    d.wait(1.0);
    assert!(!d.e.active() && !d.e.wants_keys());
    // A letter typed just before may come up during the tap.
    d.down("a");
    d.modifier("left-cmd", true).up("a");
    d.modifier("left-cmd", false).wait(1.0);
    assert!(d.path().is_some());
    d.press("esc").wait(1.0);
    // What is typed with Shift is nobody's business.
    d.modifier("left-shift", true);
    assert!(!d.e.wants_keys());
    d.modifier("left-shift", false).modifier("right-cmd", true);
    assert!(!d.e.wants_keys());
}

#[test]
fn a_tap_that_can_only_be_one_does_not_wait() {
    let mut d = Desk::new("[start]\nhints = 'f13'");
    d.quick_tap("left-cmd");
    assert!(d.path().is_some());
    // And what is open closes at once.
    let mut d = Desk::new("");
    d.tap("left-cmd").quick_tap("left-cmd");
    assert!(d.path().is_none() && !d.e.tap_waits());
    d.quick_tap("right-opt");
    assert!(d.e.active());
}

#[test]
fn hints_click_what_is_typed() {
    let mut d = Desk::new("");
    d.hints();
    assert!(d.down("a") && d.up("a") && !d.hinting(), "keys are kept from the app before the labels are there");
    d.answer(3);
    assert!(d.hinting());
    // Q is no label. S is the second one.
    d.press("q s");
    assert_eq!(d.did(), "Left1 160,110 | up 160,110");
    assert!(!d.hinting());
    assert!(!d.down("s"), "the next one is typed text");
    assert!(!d.e.wants_keys(), "asleep again");
}

#[test]
fn one_key_changes_the_grid() {
    let mut d = Desk::new("");
    let kind = |d: &Desk| (d.e.cfg.which, d.e.view().grid.map(|g| g.path));
    d.tap("left-cmd").press("d");
    assert_eq!(kind(&d), (0, Some(vec![2])));
    // What has been typed means something else in the next one, so it is gone.
    d.press("tab");
    assert_eq!(kind(&d), (1, Some(vec![])));
    // Steps: the block of D, its first step with either hand, and the first place in it.
    d.press("d").press("u").press("q");
    assert_eq!(kind(&d), (1, None));
    let first = d.did();
    d.tap("left-cmd").press("d").press("w").press("q");
    assert!(first.starts_with("Left1 "), "{first}");
    assert_eq!(d.did(), first);
    // It stays that one until the key comes again, and after the last comes the first.
    d.tap("left-cmd").press("tab");
    assert_eq!(kind(&d), (2, Some(vec![])));
    d.press("d").press("p").press("a").tap("left-cmd").press("tab");
    assert_eq!(kind(&d), (0, Some(vec![])));
    // Without an open grid, the key is for the app.
    d.press("esc");
    assert!(!d.down("tab"));
}

#[test]
fn the_same_key_again_opens() {
    let file = |x: f64| hints::Target { at: Rect::new(x, 100.0, 100.0, 100.0), opens: true };
    let show = |d: &mut Desk| {
        d.hints();
        d.acts.extend(d.e.take());
        let ask = d.acts.iter().rev().find_map(|a| if let Act::Look(i) = a { Some(*i) } else { None }).unwrap();
        d.e.targets(ask, &[file(100.0), file(300.0)]);
    };
    let mut d = Desk::new("");
    show(&mut d);
    d.press("s").wait(0.1).press("s");
    assert_eq!(d.did(), "Left1 350,150 | up 350,150 | Left2 350,150 | up 350,150");
    assert!(!d.e.active() && !d.down("s"), "only once");
    // Another key, a shortcut, or the same one later is for the app, and Keyhop stops listening.
    show(&mut d);
    d.press("s").wait(0.1);
    assert!(d.e.wants_keys() && !d.down("a"));
    assert!(!d.down("s"), "too late after another key");
    show(&mut d);
    d.press("s").wait(0.6);
    assert!(!d.e.wants_keys() && !d.down("s"));
    show(&mut d);
    d.press("s").wait(0.1).modifier("left-cmd", true);
    assert!(!d.down("s"));
}

#[test]
fn longer_labels_narrow_down() {
    let mut d = Desk::new("");
    d.hints().answer(40);
    let label = d.e.marks().iter().find(|m| m.label.len() == 2).unwrap().clone();
    let name = |i: usize| d.e.cfg.hint_keys[i].0.to_lowercase().to_string();
    let (a, b) = (name(label.label[0]), name(label.label[1]));
    d.press(&a);
    assert_eq!(d.e.view().hints.unwrap().1, label.label[..1]);
    d.press("backspace");
    assert_eq!(d.e.view().hints.unwrap().1, []);
    d.press(&format!("{a} {b}"));
    assert_eq!(d.did(), format!("Left1 {0:.0},110 | up {0:.0},110", label.at.x));
}

#[test]
fn modifiers_change_the_click() {
    for (held, did) in [("right-opt", "Right1 120,110 | up 120,110"), ("left-shift", "Left1+100008 120,110 | up 120,110")] {
        let mut d = Desk::new("");
        d.hints().answer(3).modifier(held, true).press("a");
        assert_eq!(d.did(), did, "{held}");
        assert!(!d.hinting() && d.e.pointer().far(pt(120.0, 110.0)) < 1.0);
    }
    // With any other it is a shortcut.
    let mut d = Desk::new("");
    d.hints().answer(3).modifier("left-cmd", true);
    assert!(!d.down("a") && !d.hinting());
}

#[test]
fn hints_end() {
    let mut d = Desk::new("");
    // Esc, the same key again, a shortcut, nothing found, no answer.
    d.hints().answer(3).press("esc");
    assert!(!d.hinting());
    d.hints().answer(3).hints();
    assert!(!d.e.active());
    d.hints().answer(3).modifier("left-cmd", true);
    assert!(!d.down("tab") && !d.e.active());
    d.modifier("left-cmd", false).hints().answer(0);
    assert!(!d.e.active() && d.beeps() == 1);
    d.hints().wait(3.0);
    assert!(!d.e.active() && d.beeps() == 2);
    // An answer that comes too late does nothing.
    d.answer(3);
    assert!(!d.e.active());
}

#[test]
fn hints_start_from_free_mode_and_grid() {
    let mut d = Desk::new("[start]\nhints = 'cmd-shift-space'");
    d.tap("right-opt").modifier("left-cmd", true).modifier("left-shift", true);
    assert!(!d.down("space") && d.did().is_empty(), "it comes back as a hot key and does not click");
    d.hints().modifier("left-shift", false).modifier("left-cmd", false).answer(3);
    assert!(d.hinting() && d.path().is_none(), "letting go of Cmd is no tap");
    d.press("a");
    assert!(d.free() && !d.hinting());
    d.tap("left-cmd").hints();
    assert!(d.path().is_none() && d.e.active());
}

#[test]
fn modifiers_of_the_shortcut_do_not_count() {
    // Still holding Cmd and Shift while typing the label: a plain click.
    let mut d = Desk::new("");
    d.modifier("left-cmd", true).modifier("left-shift", true).hints().answer(3);
    d.press("s");
    assert_eq!(d.did(), "Left1 160,110 | up 160,110");
    // Pressed anew, they do.
    d.wait(1.0).hints().answer(3).modifier("left-shift", false).modifier("left-shift", true).press("s");
    assert_eq!(d.did(), "Left1+100008 160,110 | up 160,110");
}

#[test]
fn a_modifier_that_is_a_key_when_alone_still_works_when_held() {
    let mut d = Desk::new("[keys]\nchange = { caps-lock = 'left-ctrl' }\nalone = { left-ctrl = 'esc' }");
    let escs = |d: &Desk| d.acts.iter().filter(|a| matches!(a, Act::Key { .. })).count();
    // Held for a shortcut, at once or after a while, and more than one of them.
    for before in [0.02, 0.3, 2.0] {
        d.modifier("left-ctrl", true).wait(before);
        for k in ["c", "a"] {
            assert!(!d.down(k), "the app gets it");
            assert!(!d.up(k));
        }
        d.modifier("left-ctrl", false).wait(0.5);
        assert_eq!(escs(&d), 0);
    }
    // Only by itself is it Esc.
    d.modifier("left-ctrl", true).wait(0.1);
    d.modifier("left-ctrl", false).wait(0.5);
    assert_eq!(escs(&d), 1);
}

#[test]
fn an_arrow_made_with_fn_is_let_go_of() {
    // Fn+H, and another key that repeats instead of it. Its own release comes as that of the arrow.
    let mut d = Desk::new(config::CHANGED);
    d.modifier("fn", true);
    assert_eq!(d.e.swap(d.t, 4, true, false), code("left"));
    assert!(!d.e.key(d.t, 123, true, false));
    for _ in 0..100 {
        d.wait(0.09).down("a");
        d.e.swap(d.t, 0, true, true);
    }
    assert_eq!(d.e.swap(d.t, 4, false, false), code("left"), "still known after nine seconds");
    assert!(!d.e.key(d.t, 123, false, false));
    d.up("a");
    // The release that nobody hears, because macOS turned the tap off or the keyboard is gone.
    d.e.swap(d.t, 4, true, false);
    d.e.key(d.t, 123, true, false);
    d.modifier("fn", false).wait(5.0);
    let ups = |d: &mut Desk| std::mem::take(&mut d.acts).iter().filter(|a| matches!(a, Act::KeyUp { code: 123, .. })).count();
    assert_eq!(ups(&mut d), 1);
    // While it is held it stays, also with key repeat turned off.
    d.modifier("fn", true);
    d.e.swap(d.t, 4, true, false);
    d.e.key(d.t, 123, true, false);
    for _ in 0..20 {
        d.e.check_held(d.t, |c| c == 4);
        d.wait(0.6);
    }
    assert_eq!(ups(&mut d), 0);
    d.e.stop();
    d.acts.extend(d.e.take());
    assert_eq!(ups(&mut d), 1);
}

#[test]
fn a_modifier_whose_release_got_lost_does_not_stay() {
    let mut d = Desk::new(config::CHANGED);
    d.modifier("fn", true).modifier("left-cmd", true);
    // The screen is locked, and both are let go of there.
    d.e.stop();
    assert!(!d.e.with_fn() && !d.e.wants_keys() && d.e.modifiers().empty());
    assert_eq!(d.e.swap(d.t, 4, true, false), None, "an H, not an arrow");
    // macOS says that only a Shift is down.
    d.modifier("fn", true).modifier("right-shift", true);
    d.e.modifiers_now(Mods::named("left-shift").flags());
    assert_eq!(d.e.modifiers(), Mods::named("right-shift"));
    assert!(!d.e.wants_keys());
}

// --- Whatever happens, nothing stays down ------------------------------------------------------

/// A keyboard, an app and the engine between them, wired as `app.rs` does it. `held` is what fingers hold, `app` what
/// the app believes to be down, and `buttons` the same of the mouse.
struct Wild {
    d: Desk,
    seed: u64,
    held: Vec<u16>,
    app: Vec<u16>,
    buttons: Vec<Button>,
    /// What the last steps were, to find out how it came to this.
    log: Vec<String>,
}

impl Wild {
    fn new(settings: &str, seed: u64) -> Wild {
        Wild { d: Desk::new(settings), seed: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, held: vec![], app: vec![], buttons: vec![], log: vec![] }
    }
    fn roll(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 20) as usize % n
    }
    fn gets(&mut self, code: u16, down: bool) {
        self.app.retain(|c| *c != code);
        if down {
            self.app.push(code);
        }
    }
    /// Carry out what the engine wants.
    fn act(&mut self) {
        self.d.acts.extend(self.d.e.take());
        for a in std::mem::take(&mut self.d.acts) {
            match a {
                Act::Press { button, .. } => {
                    self.buttons.retain(|b| *b != button);
                    self.buttons.push(button);
                }
                Act::Release { button, .. } => self.buttons.retain(|b| *b != button),
                Act::KeyUp { code, .. } => self.gets(code, false),
                Act::Look(ask) => self.d.e.targets(ask, &[Rect::new(100.0, 100.0, 40.0, 20.0), Rect::new(300.0, 100.0, 40.0, 20.0)]),
                _ => {}
            }
        }
    }
    /// A key as the tap hands it on. Without the tap, the app gets it as it is.
    fn key(&mut self, code: u16, down: bool, repeat: bool) {
        if !self.d.e.wants_keys() {
            return self.gets(code, down);
        }
        let to = self.d.e.swap(self.d.t, code, down, repeat);
        if !self.d.e.key(self.d.t, to.unwrap_or(code), down, repeat) {
            self.gets(to.unwrap_or(code), down);
        }
        self.act();
    }
    fn wait(&mut self, secs: f64) {
        if self.held.is_empty() {
            self.d.wait(secs);
            return self.act();
        }
        // The key pressed last repeats.
        let end = self.d.t + secs;
        while self.d.t < end {
            let step = (end - self.d.t).min(0.09);
            self.d.wait(step);
            self.act();
            if let Some(k) = self.held.last().copied().filter(|_| step > 0.08) {
                self.key(k, true, true);
            }
        }
    }
    fn step(&mut self, keys: &[u16], lost: bool) {
        const MODIFIERS: [&str; 6] = ["left-cmd", "right-opt", "left-shift", "left-ctrl", "fn", "right-shift"];
        match self.roll(20) {
            0..=6 => {
                let k = keys[self.roll(keys.len())];
                if !self.held.contains(&k) {
                    self.log.push(format!("{:.2} {} down", self.d.t, crate::keys::name_of(k)));
                    self.held.push(k);
                    self.key(k, true, false);
                }
            }
            7..=11 if !self.held.is_empty() => {
                let k = self.roll(self.held.len());
                self.up(k, lost);
            }
            12..=15 => {
                let m = Mods::named(MODIFIERS[self.roll(6)]);
                let down = !self.d.e.mods.has(m);
                self.log.push(format!("{:.2} {} {}", self.d.t, m.name(), if down { "down" } else { "up" }));
                let all = if down { self.d.e.mods.with(m) } else { self.d.e.mods.without(m) };
                self.d.e.modifier(self.d.t, m, down, all, self.d.others);
                self.act();
            }
            16 => {
                let what = self.roll(7);
                self.log.push(format!("{:.2} event {what}", self.d.t));
                match what {
                    0 => self.d.e.set_screens(vec![MAIN]),
                    1 => self.d.e.set_screens(vec![Rect::new(-1728.0, -300.0, 1728.0, 1117.0), MAIN]),
                    2 => self.d.e.rest_free(),
                    // Locked: the modifiers are let go of there.
                    3 => {
                        self.d.e.stop();
                        assert!(!self.d.e.wants_keys(), "after the lock: {:?}", self.log);
                    }
                    6 => self.d.e.set_screens(vec![]),
                    4 => self.d.e.toggle_hints(self.d.t),
                    _ => self.d.e.toggle_free(self.d.t),
                }
                self.act();
            }
            _ => {
                let secs = [0.01, 0.05, 0.3, 4.0][self.roll(4)];
                self.log.push(format!("{:.2} wait {secs}", self.d.t));
                self.wait(secs);
            }
        }
    }
    /// Let go of one key. `lost`: now and then, Keyhop does not hear of it.
    fn up(&mut self, i: usize, lost: bool) {
        let k = self.held.remove(i);
        let gone = lost && self.d.e.wants_keys() && self.roll(4) == 0;
        self.log.push(format!("{:.2} {} up{}", self.d.t, crate::keys::name_of(k), if gone { ", lost" } else { "" }));
        if gone {
            // As when macOS turns the tap off: the app gets it as it is.
            self.gets(k, false);
            self.d.e.rest_free();
            self.act();
        } else {
            self.key(k, false, false);
        }
    }
}

#[test]
fn nothing_stays_down_after_every_key_is_up() {
    // Not both Fn+H and the arrow that it stands for: which of the two was let go of is not known.
    let keys: Vec<u16> = ["h", "j", "l", "a", "s", "q", "space", "esc", "tab", "backspace", "up", "f5"].map(|k| code(k).unwrap()).into();
    let arrows = config::CHANGED.to_string() + "[free.keys]\nup = ['k', 'up']";
    for (settings, lost) in [("", false), (config::CHANGED, false), (&arrows, false), (config::CHANGED, true), (&arrows, true)] {
        for seed in 1..=400 {
            let mut w = Wild::new(settings, seed);
            for _ in 0..60 {
                w.step(&keys, lost);
            }
            while !w.held.is_empty() {
                w.up(0, lost);
            }
            let left = w.d.e.mods;
            w.d.e.modifier(w.d.t, left, false, Mods::NONE, 0);
            w.wait(4.0);
            let story = || format!("seed {seed}, lost {lost}: {:#?}", &w.log[w.log.len().saturating_sub(25)..]);
            assert!(w.app.is_empty(), "the app still holds {:?}: {}", w.app.iter().map(|c| crate::keys::name_of(*c)).collect::<Vec<_>>(), story());
            assert!(w.buttons.is_empty(), "a mouse button is down: {}", story());
            assert!(!w.d.e.moving(w.d.t) && w.d.e.free.as_ref().is_none_or(|f| f.down.is_empty()), "the pointer runs away: {}", story());
            assert!(w.d.e.active() || !w.d.e.wants_keys(), "it still listens: {}", story());
        }
    }
}
