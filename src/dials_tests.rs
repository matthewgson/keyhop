use super::*;
use crate::ddc::fake::Monitor;
use crate::ddc::{BRIGHTNESS, MUTE, VOLUME};
use crate::geom::pt;
use std::cell::RefCell;
use std::rc::Rc;

/// Something that plays sound. `rounds` is what the hardware makes of a volume.
struct Speaker {
    uid: &'static str,
    volume: Option<f64>,
    muted: bool,
    rounds: fn(f64) -> f64,
}

/// A Mac with whatever is connected to it.
struct Desk {
    time: f64,
    displays: Vec<Display>,
    here: usize,
    backlight: f64,
    monitors: HashMap<String, Monitor>,
    tables: HashMap<u32, Table>,
    /// Displays that keep their colors, whatever they are told.
    stubborn: Vec<u32>,
    speaker: Option<Speaker>,
    /// What is left of the sound of each output that is made quieter, and why that may not be possible.
    soft: HashMap<String, f64>,
    loud: Option<Loud>,
    file: Rc<RefCell<String>>,
}

const FRESH_TABLE: [f32; 6] = [0.0, 1.0, 0.0, 0.98, 0.0, 0.95];

fn display(id: u32, name: &str) -> Display {
    Display { id, name: name.into(), key: format!("key-{name}"), frame: Rect::new(f64::from(id) * 1000.0, 0.0, 1000.0, 800.0), own: name == "Mac", link: u64::from(id), sound: format!("UID-{name}-"), path: String::new() }
}

impl Desk {
    fn new(names: &[&str]) -> Desk {
        let displays: Vec<_> = names.iter().enumerate().map(|(i, n)| display(i as u32 + 1, n)).collect();
        Desk {
            time: 100.0,
            here: 0,
            backlight: 0.5,
            monitors: HashMap::new(),
            tables: displays.iter().map(|d| (d.id, FRESH_TABLE.to_vec())).collect(),
            stubborn: vec![],
            speaker: None,
            soft: HashMap::new(),
            loud: None,
            file: Rc::default(),
            displays,
        }
    }
    fn plug(mut self, name: &str, m: Monitor) -> Desk {
        self.monitors.insert(format!("key-{name}"), m);
        self
    }
    fn plays(mut self, uid: &'static str, volume: Option<f64>) -> Desk {
        self.speaker = Some(Speaker { uid, volume, muted: false, rounds: |v| v });
        self
    }
}

impl World for Desk {
    fn now(&self) -> f64 {
        self.time
    }
    fn displays(&mut self) -> Vec<Display> {
        self.displays.clone()
    }
    fn focused(&mut self, _: &[Display], _: i32, _: Point) -> usize {
        self.here
    }
    fn backlight(&mut self, id: u32) -> Option<f64> {
        self.displays.iter().any(|d| d.id == id && d.own).then_some(self.backlight)
    }
    fn set_backlight(&mut self, id: u32, v: f64) -> bool {
        assert!((0.0..=1.0).contains(&v) && self.displays.iter().any(|d| d.id == id && d.own));
        self.backlight = v;
        true
    }
    fn wire(&mut self, d: &Display) -> Option<&mut dyn Wire> {
        self.monitors.get_mut(&d.key).map(|m| m as &mut dyn Wire)
    }
    fn close_wires(&mut self) {}
    fn table(&mut self, id: u32) -> Option<Table> {
        self.tables.get(&id).cloned()
    }
    fn set_table(&mut self, id: u32, t: &Table) -> bool {
        if !self.stubborn.contains(&id) {
            self.tables.insert(id, t.clone());
        }
        true
    }
    fn output(&mut self) -> Option<Output> {
        self.speaker.as_ref().map(|s| Output { id: 7, name: "Sound".into(), uid: s.uid.into() })
    }
    fn volume(&mut self, _: u32) -> Option<f64> {
        self.speaker.as_ref().and_then(|s| s.volume)
    }
    fn set_volume(&mut self, _: u32, v: f64) -> bool {
        let s = self.speaker.as_mut().unwrap();
        s.volume = Some((s.rounds)(v));
        true
    }
    fn muted(&mut self, _: u32) -> bool {
        self.speaker.as_ref().is_some_and(|s| s.muted)
    }
    fn set_muted(&mut self, _: u32, on: bool) -> bool {
        self.speaker.as_mut().unwrap().muted = on;
        true
    }
    fn soften(&mut self, uid: &str, v: Option<f64>) -> Result<(), Loud> {
        match (v, self.loud) {
            (None, _) => drop(self.soft.remove(uid)),
            (Some(_), Some(e)) => return Err(e),
            (Some(v), None) => drop(self.soft.insert(uid.into(), v)),
        }
        Ok(())
    }
    fn rest(&mut self) -> bool {
        !self.soft.is_empty()
    }
    fn remembered(&mut self) -> String {
        self.file.borrow().clone()
    }
    fn remember(&mut self, text: &str) {
        *self.file.borrow_mut() = text.into();
    }
}

const UP: Turn = Turn::Steps { n: 1, fine: false };
const DOWN: Turn = Turn::Steps { n: -1, fine: false };

fn press(d: &mut Dials<Desk>, dial: Dial, t: Turn) -> Outcome {
    d.turn(dial, t, 1, pt(0.0, 0.0))
}
fn level(d: &mut Dials<Desk>, dial: Dial, t: Turn) -> f64 {
    press(d, dial, t).level.unwrap()
}
fn dell() -> Monitor {
    Monitor::with(&[(BRIGHTNESS, 75, 100), (VOLUME, 30, 100), (MUTE, 2, 2)])
}

#[test]
fn every_step_goes_somewhere() {
    for step in [1.0, 2.5, 5.0, 6.25, 7.0, 10.0, 25.0, 33.0] {
        for fine in [false, true] {
            for max in [3u16, 10, 32, 50, 100, 255, 1000] {
                for start in 0..=max.min(120) {
                    for n in [1, -1] {
                        let at = |raw: u16| f64::from(raw) / f64::from(max);
                        let (mut raw, mut memo, mut presses) = (start, None, 0);
                        while raw != if n > 0 { max } else { 0 } {
                            let old = raw;
                            let v = turned(at(raw), &mut memo, Turn::Steps { n, fine }, step / 100.0, |v| {
                                raw = (v * f64::from(max)).round() as u16;
                                Some(at(raw))
                            });
                            assert!(if n > 0 { raw > old } else { raw < old }, "step {step} {fine} max {max}: {old} to {raw}");
                            assert!((0.0..=1.0).contains(&v.unwrap()));
                            presses += 1;
                            assert!(presses <= 401, "it never gets there");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn steps_are_at_the_same_places_from_both_sides() {
    let step = 0.0625;
    let up: Vec<_> = (0..16).scan(0.0, |v, _| { *v = next(*v, step, true); Some(*v) }).collect();
    let down: Vec<_> = (0..16).scan(1.0, |v, _| { *v = next(*v, step, false); Some(*v) }).collect();
    assert_eq!((up[15], down[15], up.len()), (1.0, 0.0, 16));
    assert!(up[..15].iter().rev().zip(&down).all(|(a, b)| (a - b).abs() < 1e-12), "{up:?} {down:?}");
    // From in between, to the nearest one that way.
    assert_eq!((next(0.51, step, true), next(0.51, step, false)), (0.5625, 0.5));
    assert_eq!((next(1.0, step, true), next(0.0, step, false)), (1.0, 0.0));
}

#[test]
fn the_macs_own_display() {
    let mut d = Dials::new(Desk::new(&["Mac"]));
    assert_eq!(press(&mut d, Dial::Brightness, UP), Outcome { dial: Dial::Brightness, display: 1, level: Ok(0.5625), muted: false });
    assert_eq!(level(&mut d, Dial::Brightness, Turn::Steps { n: -3, fine: false }), 0.375);
    assert_eq!(level(&mut d, Dial::Brightness, Turn::Steps { n: 1, fine: true }), 0.390625);
    assert_eq!(level(&mut d, Dial::Brightness, Turn::To(3.0)), 1.0);
    assert_eq!((level(&mut d, Dial::Brightness, Turn::Ask), d.w.backlight), (1.0, 1.0));
    // The light in the room changes it, too.
    d.w.backlight = 0.2;
    assert_eq!(level(&mut d, Dial::Brightness, UP), 0.25);
    assert_eq!(*d.w.file.borrow(), "", "nothing to remember");
}

#[test]
fn a_monitor_that_takes_commands() {
    let mut w = Desk::new(&["Mac", "Dell"]);
    w.here = 1;
    let file = w.file.clone();
    let mut m = dell();
    // Whatever the first command does, it is written down before it goes out.
    m.notice = Some(Box::new(move |n| assert!(n > 1 || file.borrow().contains("key-Dell\trefuses"), "not written down")));
    let mut d = Dials::new(w.plug("Dell", m));
    assert_eq!(press(&mut d, Dial::Brightness, UP), Outcome { dial: Dial::Brightness, display: 2, level: Ok(0.8125), muted: false });
    assert_eq!(d.w.monitors["key-Dell"].has[&BRIGHTNESS].0, 81);
    assert!(d.waiting() && d.list().contains("Dell: takes commands over the cable, so far"));
    assert!(d.w.file.borrow().contains("key-Dell\trefuses"));
    // It keeps working while on trial, and the many presses of a held key ask only once.
    for _ in 0..3 {
        d.w.time += 0.1;
        press(&mut d, Dial::Brightness, UP);
    }
    let m = &d.w.monitors["key-Dell"];
    assert_eq!((m.has[&BRIGHTNESS].0, m.reads), (100, 1));
    d.w.time += 10.0;
    d.idle();
    assert_eq!((d.waiting(), d.w.file.borrow().as_str()), (false, "key-Dell\tobeys\t1.0000\n"));
    // Somebody used the monitor's own buttons.
    d.w.monitors.get_mut("key-Dell").unwrap().has.insert(BRIGHTNESS, (20, 100));
    assert_eq!(level(&mut d, Dial::Brightness, DOWN), 0.1875);
    assert_eq!((d.w.backlight, d.w.tables[&2].as_slice()), (0.5, &FRESH_TABLE[..]), "the others are left alone");
    // After it was away.
    d.changed();
    assert_eq!(level(&mut d, Dial::Brightness, Turn::To(0.4)), 0.4);
    assert_eq!(d.w.monitors["key-Dell"].has[&BRIGHTNESS].0, 40);
}

#[test]
fn a_monitor_that_refuses_is_asked_once_in_its_life() {
    let m = Monitor { refuses: true, ..Monitor::with(&[]) };
    let mut d = Dials::new(Desk::new(&["Stubborn"]).plug("Stubborn", m).plays("UID-Stubborn-1", None));
    // Darker at once, with the very same key.
    let v = level(&mut d, Dial::Brightness, DOWN);
    assert_eq!((v, d.w.monitors["key-Stubborn"].writes, d.w.monitors["key-Stubborn"].reads), (0.9375, 1, 0));
    let red = d.w.tables[&1][1];
    assert!((0.9..0.95).contains(&red), "{red}");
    for _ in 0..40 {
        press(&mut d, Dial::Brightness, DOWN);
        d.w.time += 3.0;
        let o = press(&mut d, Dial::Volume, DOWN);
        assert!(o.level.is_ok(), "the sound gets quieter before it gets there");
        d.changed();
        d.idle();
    }
    assert!((d.w.tables[&1][1] - 0.15).abs() < 0.001, "never black: {:?}", d.w.tables[&1]);
    assert_eq!(d.w.monitors["key-Stubborn"].writes, 1);
    // Also after Keyhop was started again. Then the picture comes back as dark as it was.
    let file = d.w.file.clone();
    assert_eq!(*file.borrow(), "key-Stubborn\trefuses\t0.0000\nsound\t0.0000\ton\tUID-Stubborn-1\n");
    let mut w = d.w;
    w.tables.insert(1, FRESH_TABLE.to_vec());
    let mut d = Dials::new(w);
    d.changed();
    assert!((d.w.tables[&1][1] - 0.15).abs() < 0.001);
    assert_eq!(level(&mut d, Dial::Brightness, Turn::To(1.0)), 1.0);
    assert_eq!((d.w.tables[&1].as_slice(), d.w.monitors["key-Stubborn"].writes), (&FRESH_TABLE[..], 1));
    assert!(d.list().contains("Stubborn: refuses commands"));
    // Unless somebody asks for it.
    d.ask_again();
    press(&mut d, Dial::Brightness, DOWN);
    assert_eq!(d.w.monitors["key-Stubborn"].writes, 2);
}

#[test]
fn a_monitor_that_goes_black_is_never_asked_again() {
    // It takes the command and even answers, and then it is gone. As the one that this was made for.
    for answers in [true, false] {
        let m = if answers { dell() } else { Monitor { lost: |_| true, ..dell() } };
        let mut d = Dials::new(Desk::new(&["Mac", "Odd"]).plug("Odd", m));
        d.w.here = 1;
        press(&mut d, Dial::Brightness, DOWN);
        let n = d.w.monitors["key-Odd"].writes;
        let all = d.w.displays.clone();
        d.w.time += 3.0;
        (d.w.displays, d.w.here) = (all[..1].to_vec(), 0);
        d.changed();
        d.w.time += 2.0;
        (d.w.displays, d.w.here) = (all, 1);
        d.w.displays[1].link = 99;
        d.w.tables.insert(2, FRESH_TABLE.to_vec());
        d.changed();
        d.w.time += 60.0;
        press(&mut d, Dial::Brightness, DOWN);
        assert_eq!(d.w.monitors["key-Odd"].writes, n, "answers: {answers}");
        assert!(d.w.file.borrow().contains("key-Odd\trefuses") && d.w.tables[&2][1] < 1.0);
    }
}

#[test]
fn a_quick_dropout_counts_too_but_not_what_other_displays_do() {
    let mut d = Dials::new(Desk::new(&["Dell"]).plug("Dell", dell()));
    press(&mut d, Dial::Brightness, UP);
    // Another display is plugged in, and goes to sleep and so on.
    for i in 0..4 {
        d.w.time += 1.0;
        if i % 2 == 0 { d.w.displays.push(display(9, "Late")) } else { d.w.displays.truncate(1) }
        d.changed();
        assert!(press(&mut d, Dial::Brightness, DOWN).level.is_ok_and(|v| v > 0.0) && d.w.tables[&1] == FRESH_TABLE);
    }
    d.w.time += 7.0;
    d.idle();
    assert_eq!(*d.w.file.borrow(), "key-Dell\tobeys\t1.0000\n");
    // Gone and back so fast that the list never missed it.
    let mut d = Dials::new(Desk::new(&["Dell"]).plug("Dell", dell()));
    press(&mut d, Dial::Brightness, UP);
    d.w.displays[0].link = 50;
    d.w.time += 11.0;
    d.idle();
    let n = d.w.monitors["key-Dell"].writes;
    d.changed();
    press(&mut d, Dial::Brightness, DOWN);
    assert_eq!((d.w.monitors["key-Dell"].writes, d.w.file.borrow().contains("refuses")), (n, true));
}

#[test]
fn a_crash_during_the_first_command_counts_as_a_refusal() {
    let w = Desk::new(&["Odd"]).plug("Odd", dell());
    let mut d = Dials::new(w);
    press(&mut d, Dial::Brightness, DOWN);
    let n = d.w.monitors["key-Odd"].writes;
    // No goodbye: only the file is left.
    let mut d = Dials::new(d.w);
    d.changed();
    d.w.time += 60.0;
    press(&mut d, Dial::Brightness, DOWN);
    assert_eq!(d.w.monitors["key-Odd"].writes, n);
}

#[test]
fn a_silent_monitor_gets_dimmed_and_another_chance() {
    let m = Monitor { lost: |_| true, ..dell() };
    let mut d = Dials::new(Desk::new(&["Quiet"]).plug("Quiet", m));
    assert_eq!(level(&mut d, Dial::Brightness, DOWN), 0.9375);
    let n = d.w.monitors["key-Quiet"].writes;
    d.w.time += 11.0;
    press(&mut d, Dial::Brightness, DOWN);
    assert_eq!((n, d.w.monitors["key-Quiet"].writes), (4, 4), "four questions, then peace");
    assert!(d.w.file.borrow().contains("key-Quiet\tnew\t0.8750"));
    // The next time it is connected, it does answer. No dim picture on top of a dim backlight.
    d.w.monitors.get_mut("key-Quiet").unwrap().lost = |_| false;
    d.changed();
    assert_eq!(level(&mut d, Dial::Brightness, DOWN), 0.6875);
    assert_eq!((d.w.tables[&1].as_slice(), d.w.monitors["key-Quiet"].has[&BRIGHTNESS].0), (&FRESH_TABLE[..], 69));
}

#[test]
fn a_monitor_that_stops_listening_is_left_alone_until_it_is_back() {
    let mut d = Dials::new(Desk::new(&["Dell"]).plug("Dell", dell()));
    press(&mut d, Dial::Brightness, UP);
    d.w.time += 11.0;
    d.idle();
    d.w.monitors.get_mut("key-Dell").unwrap().refuses = true;
    assert_eq!(level(&mut d, Dial::Brightness, DOWN), 0.9375, "the picture, at once");
    let n = d.w.monitors["key-Dell"].writes;
    for _ in 0..9 {
        d.w.time += 7.0;
        press(&mut d, Dial::Brightness, DOWN);
    }
    assert_eq!(d.w.monitors["key-Dell"].writes, n);
    assert!(d.w.file.borrow().contains("obeys"), "it was only asleep");
    d.w.monitors.get_mut("key-Dell").unwrap().refuses = false;
    d.changed();
    assert_eq!(level(&mut d, Dial::Brightness, UP), 0.875);
    assert_eq!(d.w.tables[&1].as_slice(), &FRESH_TABLE);
}

#[test]
fn lost_answers_do_not_matter() {
    let m = Monitor { lost: |n| n % 3 != 0, ..dell() };
    let mut d = Dials::new(Desk::new(&["Dell"]).plug("Dell", m));
    let mut last = 0.75;
    for i in 0..12 {
        d.w.time += 6.0;
        let v = level(&mut d, Dial::Brightness, DOWN);
        assert!(v < last || v == 0.0, "press {i}: {last} to {v}");
        last = v;
    }
    assert_eq!((last, d.w.monitors["key-Dell"].has[&BRIGHTNESS].0), (0.0, 0));
    // Even if all of them are lost, for a monitor that has answered before.
    d.w.monitors.get_mut("key-Dell").unwrap().lost = |_| true;
    d.w.time += 60.0;
    assert_eq!(level(&mut d, Dial::Brightness, UP), 0.0625);
    assert_eq!(d.w.monitors["key-Dell"].has[&BRIGHTNESS].0, 6);
}

#[test]
fn volume_of_the_mac() {
    let mut d = Dials::new(Desk::new(&["Mac", "Dell"]).plug("Dell", dell()).plays("Built-in", Some(0.5)));
    d.w.here = 1;
    // Shown where the user is, whatever plays the sound.
    assert_eq!(press(&mut d, Dial::Volume, UP), Outcome { dial: Dial::Volume, display: 2, level: Ok(0.5625), muted: false });
    let o = press(&mut d, Dial::Volume, Turn::Mute);
    assert_eq!((o.level, o.muted), (Ok(0.5625), true));
    assert!(press(&mut d, Dial::Volume, Turn::Ask).muted);
    let o = press(&mut d, Dial::Volume, DOWN);
    assert_eq!((o.level, o.muted), (Ok(0.5), false));
    press(&mut d, Dial::Volume, Turn::Mute);
    assert!(!press(&mut d, Dial::Volume, Turn::Mute).muted);
    assert_eq!(d.w.monitors["key-Dell"].writes, 0, "the monitor has nothing to do with it");
}

#[test]
fn volume_that_the_hardware_rounds() {
    // As if it had only a few places, which are not where the steps are.
    let rounds: [fn(f64) -> f64; 4] = [|v| (v * 7.0).round() / 7.0, |v| (v * 40.0).ceil() / 40.0, |v| (v * 40.0).floor() / 40.0, |v| (v * 64.0).round() / 64.0];
    for rounds in rounds {
        for fine in [false, true] {
            let mut d = Dials::new(Desk::new(&["Mac"]).plays("Built-in", Some(0.0)));
            d.w.speaker.as_mut().unwrap().rounds = rounds;
            for (n, end) in [(1, 1.0), (-1, 0.0), (1, 1.0)] {
                let mut presses = 0;
                while d.w.speaker.as_ref().unwrap().volume != Some(end) {
                    let old = d.w.speaker.as_ref().unwrap().volume.unwrap();
                    press(&mut d, Dial::Volume, Turn::Steps { n, fine });
                    let new = d.w.speaker.as_ref().unwrap().volume.unwrap();
                    assert!(if n > 0 { new > old } else { new < old }, "{old} to {new}");
                    presses += 1;
                    assert!(presses <= 64);
                }
            }
        }
    }
}

#[test]
fn volume_of_a_monitor() {
    let mut d = Dials::new(Desk::new(&["Mac", "Dell"]).plug("Dell", dell()).plays("UID-Dell-7", None));
    assert_eq!(press(&mut d, Dial::Volume, UP), Outcome { dial: Dial::Volume, display: 1, level: Ok(0.3125), muted: false });
    let has = |d: &Dials<Desk>, c| d.w.monitors["key-Dell"].has[&c].0;
    assert_eq!(has(&d, VOLUME), 31);
    assert!(press(&mut d, Dial::Volume, Turn::Mute).muted);
    assert_eq!((has(&d, MUTE), has(&d, VOLUME)), (1, 31));
    assert!(press(&mut d, Dial::Volume, Turn::Ask).muted);
    let o = press(&mut d, Dial::Volume, UP);
    assert_eq!((o.level, o.muted, has(&d, MUTE)), (Ok(0.375), false, 2));
    press(&mut d, Dial::Volume, Turn::Mute);
    assert!(!press(&mut d, Dial::Volume, Turn::Mute).muted);
    assert_eq!((has(&d, MUTE), d.w.backlight), (2, 0.5));
}

#[test]
fn volume_of_a_monitor_that_cannot_mute() {
    let m = Monitor::with(&[(BRIGHTNESS, 75, 100), (VOLUME, 30, 60)]);
    let mut d = Dials::new(Desk::new(&["Dell"]).plug("Dell", m).plays("UID-Dell-7", None));
    let has = |d: &Dials<Desk>| d.w.monitors["key-Dell"].has[&VOLUME].0;
    assert!(press(&mut d, Dial::Volume, Turn::Mute).muted);
    assert_eq!(has(&d), 0);
    assert!(press(&mut d, Dial::Volume, Turn::Ask).muted);
    let o = press(&mut d, Dial::Volume, Turn::Mute);
    assert_eq!((o.level, o.muted, has(&d)), (Ok(0.5), false, 30));
    press(&mut d, Dial::Volume, Turn::Mute);
    let o = press(&mut d, Dial::Volume, UP);
    assert_eq!((o.level, o.muted, has(&d)), (Ok(0.5625), false, 34));
    // A monitor that has no volume at all.
    let m = Monitor::with(&[(BRIGHTNESS, 75, 100)]);
    let mut d = Dials::new(Desk::new(&["Dell"]).plug("Dell", m).plays("UID-Dell-7", None));
    d.w.loud = Some(Loud::Failed);
    assert_eq!(press(&mut d, Dial::Volume, DOWN).level, Err("macOS does not change the volume of Sound.".into()));
    assert_eq!(level(&mut d, Dial::Brightness, DOWN), 0.6875, "but it has brightness");
}

#[test]
fn of_two_monitors_alike_the_one_in_use() {
    let mut w = Desk::new(&["Dell", "Dell"]);
    w.displays[1].key = "key-second".into();
    let mut d = Dials::new(w.plug("Dell", dell()).plug("second", dell()).plays("UID-Dell-7", None));
    d.w.here = 1;
    press(&mut d, Dial::Volume, UP);
    press(&mut d, Dial::Brightness, UP);
    assert_eq!((d.w.monitors["key-Dell"].writes, d.w.monitors["key-second"].has[&VOLUME].0, d.w.monitors["key-second"].has[&BRIGHTNESS].0), (0, 31, 81));
}

#[test]
fn a_dimmed_picture_keeps_its_colors() {
    let mut d = Dials::new(Desk::new(&["Beamer"]));
    for v in [0.9, 0.3, 0.0, 0.55, 0.05] {
        level(&mut d, Dial::Brightness, Turn::To(v));
        let by = 0.15 + 0.85 * v as f32;
        assert!(d.w.tables[&1].iter().zip(FRESH_TABLE).all(|(a, b)| (a - b * by).abs() < 1e-5), "{v}: {:?}", d.w.tables[&1]);
    }
    // macOS puts another color profile there. That one is what gets dimmed from now on.
    let other = vec![0.0, 0.9, 0.0, 0.8, 0.0, 0.7];
    d.w.tables.insert(1, other.clone());
    level(&mut d, Dial::Brightness, Turn::To(0.5));
    assert!((d.w.tables[&1][1] - 0.9 * 0.575).abs() < 1e-5);
    level(&mut d, Dial::Brightness, Turn::To(1.0));
    assert_eq!(d.w.tables[&1], other);
    // Waking up makes it bright, and Keyhop dark again. More than once does no harm.
    level(&mut d, Dial::Brightness, Turn::To(0.5));
    d.w.tables.insert(1, other.clone());
    for _ in 0..5 {
        d.changed();
        assert!((d.w.tables[&1][1] - 0.9 * 0.575).abs() < 1e-5);
    }
}


#[test]
fn an_output_without_volume_gets_quieter_sound() {
    const UID: &str = "UID-Wall-1";
    let mut d = Dials::new(Desk::new(&["Mac", "Wall"]).plays(UID, None));
    d.step = 1.0;
    let left = |d: &Dials<Desk>| d.w.soft.get(UID).copied();
    // Louder than everything there is nothing, and for that nobody needs to be asked.
    d.w.loud = Some(Loud::Asking);
    assert_eq!((level(&mut d, Dial::Volume, UP), left(&d)), (1.0, None));
    let o = press(&mut d, Dial::Volume, DOWN);
    assert_eq!((o.level, left(&d)), (Err("Click Allow in macOS's question, then try again.".into()), None));
    d.w.loud = Some(Loud::Forbidden);
    let o = press(&mut d, Dial::Volume, Turn::Mute);
    assert_eq!((o.level.unwrap_err().contains("Allow Keyhop in System Settings"), o.muted), (true, false));
    assert_eq!((level(&mut d, Dial::Volume, Turn::Ask), d.w.file.borrow().as_str(), d.waiting()), (1.0, "", false));
    // Allowed.
    d.w.loud = None;
    for i in 1..=30 {
        assert!((level(&mut d, Dial::Volume, DOWN) - (1.0 - f64::from(i) / 100.0)).abs() < 1e-9);
    }
    assert!((left(&d).unwrap() - 0.7).abs() < 1e-9 && d.waiting());
    let o = press(&mut d, Dial::Volume, Turn::Mute);
    assert_eq!((o.muted, left(&d)), (true, Some(0.0)));
    assert!(press(&mut d, Dial::Volume, Turn::Ask).muted);
    assert_eq!(*d.w.file.borrow(), "sound\t0.7000\tmuted\tUID-Wall-1\n");
    let o = press(&mut d, Dial::Volume, Turn::Mute);
    assert!(!o.muted && (left(&d).unwrap() - 0.7).abs() < 1e-9);
    // A louder key ends a mute, too.
    press(&mut d, Dial::Volume, Turn::Mute);
    let o = press(&mut d, Dial::Volume, UP);
    assert!(!o.muted && (left(&d).unwrap() - 0.71).abs() < 1e-9);
    // After a restart, and when the monitor comes back, it is as quiet as it was.
    let mut w = d.w;
    w.soft.clear();
    assert!(Dials::<Desk>::has_work(&w.file.borrow()));
    let mut d = Dials::new(w);
    assert!(!d.waiting());
    d.changed();
    assert!((left(&d).unwrap() - 0.71).abs() < 1e-9 && d.waiting());
    // The Mac's own speakers are not touched by that, and the monitor stays quiet meanwhile.
    d.w.speaker = Some(Speaker { uid: "Built-in", volume: Some(0.5), muted: false, rounds: |v| v });
    assert_eq!((level(&mut d, Dial::Volume, UP), d.w.soft.len()), (0.5625, 1));
    // At full volume, the sound goes its own way again.
    d.w.speaker = Some(Speaker { uid: UID, volume: None, muted: false, rounds: |v| v });
    assert_eq!((level(&mut d, Dial::Volume, Turn::To(1.0)), left(&d)), (1.0, None));
    d.idle();
    assert!(!d.waiting() && d.w.file.borrow().is_empty() && !Dials::<Desk>::has_work(&d.w.file.borrow()));
}

#[test]
fn a_monitor_that_listens_again_is_not_quieted_twice() {
    let mut d = Dials::new(Desk::new(&["Dell"]).plug("Dell", Monitor { lost: |_| true, ..dell() }).plays("UID-Dell-7", None));
    assert_eq!((level(&mut d, Dial::Volume, DOWN), d.w.soft.len()), (0.9375, 1));
    d.w.time += 20.0;
    d.idle();
    d.w.monitors.insert("key-Dell".into(), dell());
    d.w.displays[0].link += 1;
    d.changed();
    assert_eq!((level(&mut d, Dial::Volume, DOWN), d.w.soft.len()), (0.25, 0));
    assert!(!d.w.file.borrow().contains("sound"));
}
#[test]
fn what_cannot_be_changed_says_so() {
    let mut w = Desk::new(&["Wall"]);
    w.stubborn = vec![1];
    let mut d = Dials::new(w);
    assert_eq!(press(&mut d, Dial::Brightness, DOWN).level, Err("The brightness of Wall cannot be changed from here.".into()));
    assert_eq!((press(&mut d, Dial::Volume, DOWN).level, d.w.file.borrow().as_str()), (Err("There is nothing to play sound.".into()), ""));
    let mut d = Dials::new(Desk::new(&["Mac"]).plays("Several", None));
    assert_eq!(level(&mut d, Dial::Volume, DOWN), 0.9375, "any output, not only a monitor's");
    let mut d = Dials::new(Desk::new(&[]));
    assert!(press(&mut d, Dial::Brightness, DOWN).level.is_err() && press(&mut d, Dial::Volume, DOWN).level.is_err());
    d.changed();
}

#[test]
fn what_is_remembered_survives_nonsense() {
    let w = Desk::new(&["Dell"]);
    *w.file.borrow_mut() = "\n\tx\nkey-Dell\tobeys\nkey-Dell\tperhaps\t1\nkey-Dell\tobeys\t7\nkey-Dell\tobeys\tNaN\nkey-Dell\trefuses\t0.5\n".into();
    let d = Dials::new(w);
    assert_eq!(d.known, [("key-Dell".into(), Known { manner: Manner::Refuses, picture: 0.5 })]);
}

/// Hours of pressing, plugging and dropping out, on every kind of monitor. Whatever happens: up is never down, nothing
/// leaves its range, and a monitor that refused is not asked again.
#[test]
fn nothing_goes_wrong_in_a_long_time() {
    let mut seed = 7u64;
    let mut roll = move |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let mut w = Desk::new(&["Mac", "Dell", "Stubborn", "Quiet", "Flaky", "Bare"]);
    w = w.plug("Dell", dell()).plug("Stubborn", Monitor { refuses: true, ..dell() }).plug("Quiet", Monitor { lost: |_| true, ..dell() });
    w = w.plug("Flaky", Monitor { lost: |n| n % 4 < 2, ..Monitor::with(&[(BRIGHTNESS, 3, 17), (VOLUME, 9, 9)]) }).plays("Built-in", Some(0.3));
    let all = w.displays.clone();
    let mut d = Dials::new(w);
    let mut links = 100;
    for _ in 0..60_000 {
        d.w.time += roll(4000) as f64 / 1000.0;
        match roll(40) {
            0 => {
                let was = std::mem::take(&mut d.w.displays);
                d.w.displays = all.iter().filter(|_| roll(4) > 0).cloned().collect();
                for x in &mut d.w.displays {
                    links += 1;
                    x.link = was.iter().find(|w| w.key == x.key).map_or(links, |w| w.link);
                }
                d.changed();
            }
            1 => {
                let uid = ["Built-in", "UID-Dell-1", "UID-Stubborn-1", "UID-Flaky-1", "UID-Quiet-1"][roll(5) as usize];
                d.w.speaker = Some(Speaker { uid, volume: (uid == "Built-in").then_some(0.5), muted: roll(2) == 0, rounds: |v| (v * 50.0).round() / 50.0 });
            }
            2 => d.idle(),
            _ => {}
        }
        if d.w.displays.is_empty() {
            continue;
        }
        d.w.here = roll(d.w.displays.len() as u64) as usize;
        let dial = [Dial::Brightness, Dial::Volume][roll(2) as usize];
        let n = roll(7) as i32 - 3;
        let before = press(&mut d, dial, Turn::Ask);
        let t = Turn::Steps { n, fine: roll(3) == 0 };
        let after = press(&mut d, dial, t);
        if let (Ok(a), Ok(b)) = (&before.level, &after.level) {
            assert!((0.0..=1.0).contains(b));
            // Coming back from a mute by volume 0 is the exception.
            if !before.muted {
                assert!(if n > 0 { b > a || *a == 1.0 } else if n < 0 { b < a || *a == 0.0 } else { (a - b).abs() < 0.02 }, "{dial:?} {t:?} at {}: {a} to {b}", d.w.displays[d.w.here].name);
            }
        }
        assert!(d.w.tables.values().all(|t| t[1] >= 0.149), "too dark: {:?}", d.w.tables);
    }
    assert_eq!(d.w.monitors["key-Stubborn"].writes, 1);
    assert!(d.w.monitors["key-Dell"].sets.len() > 1000);
}
