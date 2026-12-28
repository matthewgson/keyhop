use super::*;
use crate::dials::{Dial, Dials, Turn};

const M2_MAX: [&str; 3] = [
    "IOService:/AppleARMPE/arm-io/AppleT602xIO/dispext1@14000000/IOMobileFramebufferShim",
    "IOService:/AppleARMPE/arm-io/AppleT602xIO/dcpext1@15C00000/AppleASCWrapV4/iop-dcpext1-nub/RTBuddy(DCPEXT1)/DCPEXT1Endpoint9/AFKDCPEXT1Endpoint9/AFKEPInterfaceServiceKextV2/dispext1:dcpav-service-epic:0/DCPAVServiceProxy",
    "IOService:/AppleARMPE/arm-io/AppleT602xIO/disp0@88000000/IOMobileFramebufferShim",
];

#[test]
fn finds_the_plug_of_each_display() {
    assert_eq!(M2_MAX.map(port), [Some("dispext1"), Some("dispext1"), Some("disp0")]);
    assert_eq!((port("a/display@1/b"), port("dispext@0"), port("")), (None, None, None));
    let plug = |n: u32| M2_MAX[1].replace("dispext1:", &format!("dispext{n}:"));
    let all = [plug(0), plug(2), plug(1)];
    let at = |n: u32| M2_MAX[0].replace("dispext1@", &format!("dispext{n}@"));
    assert_eq!([0, 1, 2, 3].map(|n| plug_of(&at(n), &all, false)), [Some(0), Some(2), Some(1), None]);
    // Never somebody else's.
    assert_eq!((plug_of(&at(3), &all[..1], true), plug_of("", &all[..1], true)), (None, None));
    assert_eq!((plug_of("other", &["names".into()], true), plug_of("other", &["names".into()], false)), (Some(0), None));
}

#[test]
fn a_window_is_where_most_of_it_is() {
    let d = |x: f64| Display { frame: Rect::new(x, 0.0, 1000.0, 800.0), ..Default::default() };
    let all = [d(0.0), d(1000.0)];
    assert_eq!(place(&all, Rect::new(900.0, 100.0, 500.0, 300.0)), Some(1));
    assert_eq!(place(&all, Rect::new(500.0, 100.0, 700.0, 300.0)), Some(0));
    assert_eq!((place(&all, Rect::new(5000.0, 0.0, 9.0, 9.0)), place(&[], Rect::new(0.0, 0.0, 9.0, 9.0))), (None, None));
}

fn mac(dry: bool) -> Mac {
    Mac::new(std::env::temp_dir().join(format!("keyhop-test-{}-{dry}", std::process::id())), dry)
}

/// Only reads. Safe on anybody's Mac.
#[test]
fn reads_what_is_there() {
    let mut m = mac(true);
    let all = m.displays();
    for d in &all {
        assert!(!d.key.is_empty() && !d.name.is_empty() && d.frame.w > 0.0);
        assert!(!d.own || m.backlight(d.id).is_some_and(|v| (0.0..=1.0).contains(&v)));
        assert!(m.wire(d).is_none(), "a test must not send anything");
    }
    if !all.is_empty() {
        assert!(m.focused(&all, ffi::front_app(), ffi::pointer()) < all.len());
    }
    if let Some(o) = m.output() {
        assert!(!o.uid.is_empty() && m.volume(o.id).is_none_or(|v| (0.0..=1.0).contains(&v)));
    }
}

#[test]
fn a_dry_run_changes_nothing() {
    let mut m = mac(false);
    let all = m.displays();
    let before: Vec<_> = all.iter().map(|d| (m.backlight(d.id), m.table(d.id))).collect();
    let mut d = Dials::new(mac(true));
    for turn in [Turn::Steps { n: -4, fine: false }, Turn::To(0.3), Turn::Mute] {
        for dial in [Dial::Brightness, Dial::Volume] {
            d.turn(dial, turn, ffi::front_app(), ffi::pointer());
        }
    }
    let after: Vec<_> = all.iter().map(|d| (m.backlight(d.id), m.table(d.id))).collect();
    let near = |a: Option<f64>, b: Option<f64>| a.zip(b).is_none_or(|(a, b)| (a - b).abs() < 0.03);
    assert!(before.iter().zip(&after).all(|(a, b)| near(a.0, b.0) && a.1 == b.1));
}

// --- On the real hardware ---------------------------------------------------------------------
// `cargo test really_ -- --ignored --test-threads 1 --nocapture`. For about a second, the displays flicker. No monitor
// gets a command: all count as having refused before.

/// Dials for this Mac that send nothing.
fn real(name: &str) -> Dials<Mac> {
    let file = std::env::temp_dir().join(format!("keyhop-real-{}-{name}", std::process::id()));
    let refused: String = mac(true).displays().iter().map(|d| format!("{}\trefuses\t1.0\n", d.key)).collect();
    std::fs::write(&file, refused).unwrap();
    Dials::new(Mac::new(file, false))
}
const NOBODY: i32 = -1;

#[test]
#[ignore = "changes the brightness for a moment"]
fn really_the_backlight() {
    let mut d = real("backlight");
    let Some(own) = d.w.displays().into_iter().find(|d| d.own) else { return println!("no display of its own") };
    let at = own.frame.center();
    let before = d.w.backlight(own.id).unwrap();
    let mut slowest = 0.0f64;
    let mut press = |d: &mut Dials<Mac>, n: i32, fine: bool| {
        let t = ffi::now();
        let o = d.turn(Dial::Brightness, Turn::Steps { n, fine }, NOBODY, at);
        slowest = slowest.max(ffi::now() - t);
        assert_eq!(o.display, own.id);
        (o.level.unwrap(), d.w.backlight(own.id).unwrap())
    };
    let mut last = before;
    for (n, fine, times) in [(-1, false, 5), (1, true, 8), (1, false, 5), (-1, true, 8)] {
        for _ in 0..times {
            let (said, is) = press(&mut d, n, fine);
            assert!((said - is).abs() < 0.01, "said {said}, is {is}");
            assert!(if n > 0 { is > last || is > 0.999 } else { is < last || is < 0.001 }, "{last} to {is}");
            last = is;
        }
    }
    assert!(d.w.set_backlight(own.id, before));
    println!("{}: {before:.3}, and back at {:.3}; slowest press {:.1} ms", own.name, d.w.backlight(own.id).unwrap(), slowest * 1e3);
}

#[test]
#[ignore = "changes the picture for a moment"]
fn really_the_picture() {
    let mut d = real("picture");
    for x in d.w.displays().into_iter().filter(|x| !x.own) {
        let before = d.w.table(x.id).unwrap();
        let top = |d: &mut Dials<Mac>| d.w.table(x.id).unwrap().into_iter().fold(0f32, f32::max);
        let was = top(&mut d);
        let (mut last, mut slowest) = (was, 0.0f64);
        for i in 0..16 {
            let t = ffi::now();
            let o = d.turn(Dial::Brightness, Turn::Steps { n: -1, fine: false }, NOBODY, x.frame.center());
            slowest = slowest.max(ffi::now() - t);
            assert_eq!((o.display, o.level), (x.id, Ok(1.0 - 0.0625 * f64::from(i + 1))));
            let now = top(&mut d);
            assert!(now < last, "{last} to {now}");
            last = now;
        }
        assert!((last / was - 0.15).abs() < 0.01, "darkest is {last} of {was}");
        // Displays come and go: it stays as dark, and gets no darker.
        d.changed();
        d.changed();
        assert!((top(&mut d) - last).abs() < 0.01);
        assert_eq!(d.turn(Dial::Brightness, Turn::To(1.0), NOBODY, x.frame.center()).level, Ok(1.0));
        let after = d.w.table(x.id).unwrap();
        let off = before.iter().zip(&after).fold(0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(off < 0.005, "the colors are not as before: {off}");
        println!("{}: down to {:.2} of its light and back; {} values off by {off:.5} at most; slowest press {:.1} ms", x.name, last / was, after.len(), slowest * 1e3);
    }
}

/// Not a test: dims every monitor and waits to be killed.
#[test]
#[ignore = "only for the next one"]
fn child_that_dims() {
    if std::env::var_os("KEYHOP_CHILD").is_none() {
        return;
    }
    let mut d = real("child");
    for x in d.w.displays().into_iter().filter(|x| !x.own) {
        d.turn(Dial::Brightness, Turn::To(0.5), NOBODY, x.frame.center());
    }
    println!("dimmed");
    std::thread::sleep(Duration::from_secs(20));
}

#[test]
#[ignore = "changes the picture for a moment"]
fn really_bright_again_when_killed() {
    let mut m = mac(false);
    let external: Vec<_> = m.displays().into_iter().filter(|x| !x.own).collect();
    let before: Vec<_> = external.iter().map(|x| m.table(x.id).unwrap()).collect();
    let exe = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(exe).args(["--ignored", "--exact", "mac::tests::child_that_dims"]).env("KEYHOP_CHILD", "1").stdout(std::process::Stdio::null()).spawn().unwrap();
    let mut top = |i: usize| m.table(external[i].id).unwrap().into_iter().fold(0f32, f32::max);
    let start = ffi::now();
    while (0..external.len()).any(|i| top(i) > 0.7) && ffi::now() - start < 5.0 {
        std::thread::sleep(Duration::from_millis(10));
    }
    let dark: Vec<_> = (0..external.len()).map(&mut top).collect();
    child.kill().unwrap();
    child.wait().unwrap();
    let killed = ffi::now();
    let alike = |m: &mut Mac| external.iter().zip(&before).all(|(x, b)| m.table(x.id).unwrap().iter().zip(b).all(|(a, b)| (a - b).abs() < 0.005));
    while !alike(&mut m) && ffi::now() - killed < 5.0 {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(alike(&mut m), "still dark after 5 s");
    println!("dimmed to {dark:?}, then killed: bright again after {:.0} ms", (ffi::now() - killed) * 1e3);
}

/// Of every output that is not in use, so that nobody hears anything.
#[test]
#[ignore = "changes the volume of outputs that are not in use"]
fn really_the_volume() {
    let mut m = mac(false);
    let used = m.output().map_or(0, |o| o.id);
    let a = [code(b"dev#"), EVERYWHERE, 0];
    let list = sound::get(1, &a, [0u32; 64]).unwrap();
    for o in list.into_iter().filter(|o| *o != 0 && *o != used) {
        let Some(before) = m.volume(o) else { continue };
        let muted = m.muted(o);
        for (step, times) in [(0.0625, 17), (0.01, 101)] {
            let mut memo = None;
            m.set_volume(o, 0.0);
            for n in [1, -1] {
                for _ in 0..times {
                    let was = m.volume(o).unwrap();
                    let turn = Turn::Steps { n, fine: false };
                    crate::dials::turned(was, &mut memo, turn, step, |v| if m.set_volume(o, v) { m.volume(o) } else { None }).unwrap();
                    let is = m.volume(o).unwrap();
                    assert!(if n > 0 { is > was || is > 0.999 } else { is < was || is < 0.001 }, "output {o}, step {step}: {was} to {is}");
                }
                assert!((m.volume(o).unwrap() - if n > 0 { 1.0 } else { 0.0 }).abs() < 0.001, "it does not get to the end");
            }
        }
        for on in [true, false, true, false] {
            assert!(m.set_muted(o, on) && m.muted(o) == on);
        }
        m.set_volume(o, before);
        m.set_muted(o, muted);
        assert!((m.volume(o).unwrap() - before).abs() < 0.01 && m.muted(o) == muted);
        println!("output {o}: every step from 0 to 100 and back, muted and not; now at {before:.3} as before");
    }
}
