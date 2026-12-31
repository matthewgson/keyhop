//! Keyhop: the pointer, from the keyboard. See README.md.

/// Like println!, which panics when the reader (`| head`) has gone.
macro_rules! say {
    ($($t:tt)*) => {
        drop(std::io::Write::write_fmt(&mut std::io::stdout(), format_args!("{}\n", format_args!($($t)*))))
    };
}

mod above;
mod app;
mod board;
mod config;
mod ddc;
mod dials;
mod engine;
mod ffi;
mod focus;
mod geom;
mod hints;
mod hotkeys;
mod ipc;
mod keys;
mod layer;
mod levels;
mod mac;
mod overlay;
mod permission;
mod remap;
mod settings;
mod sound;
mod targets;
mod toml;

const HELP: &str = "\
Keyhop: the mouse, on your keyboard

  keyhop daemon              run it (Keyhop.app does this)
  keyhop grid | free | hints show or hide the grid or hints; turn free mode on or off
  keyhop targets [PID]       time how long finding the front window's hints takes
  keyhop keys on | off       change keys as `[keys]` says, on every keyboard; or have the original ones back
  keyhop keyboards           the keyboards by name, for `[keys.only]`
  keyhop volume [WHAT]       say how loud it is, or: up, down, mute, 0 to 100
  keyhop brightness [WHAT]   the same for the display in use: up, down, 0 to 100
  keyhop monitors [ask]      how each one is controlled; or ask those again that refused commands
  keyhop settings            open the settings window
  keyhop status              what is on, and whether a password field guards the keyboard
  keyhop quit                stop it
  keyhop check-config [FILE] look for mistakes in the settings
  keyhop defaults            print the settings file with every default
  keyhop permissions         show how to give Keyhop the permission it needs, and wait for it";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str);
    // Opening Keyhop.app passes no arguments and no terminal.
    let from_finder = first.is_none() && !std::io::IsTerminal::is_terminal(&std::io::stdin());
    let code = match first {
        _ if from_finder => daemon(),
        Some("daemon") => daemon(),
        Some("permissions") => permission::help(),
        // Not for people: whether macOS allows Keyhop what it needs. See `permission::wait`.
        Some("trusted") => i32::from(!ffi::trusted(false)),
        Some("check-config") => check(args.get(1)),
        Some("defaults") => {
            say!("{}", config::DEFAULT.trim_end());
            0
        }
        Some("keyboards") => {
            remap::list(&config::load().0);
            0
        }
        // Not for people: started during a detour, to end it if Keyhop is killed. See `Detour`.
        Some("restore-keys") => {
            if !matches!(std::io::Read::read(&mut std::io::stdin(), &mut [0]), Ok(1)) {
                remap::restore();
            }
            0
        }
        Some("keys") => change_keys(args.get(1).map(String::as_str)),
        Some("targets") => measure(args.get(1)),
        Some("draw") => draw(&args[1..]),
        Some("--version" | "version") => {
            say!("keyhop {}", env!("CARGO_PKG_VERSION"));
            0
        }
        None | Some("help" | "--help" | "-h") => {
            say!("{HELP}");
            0
        }
        Some(_) => ipc::ask(&args),
    };
    std::process::exit(code);
}

fn daemon() -> i32 {
    match app::run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("keyhop: {e}");
            1
        }
    }
}

/// Works whether or not Keyhop is running.
fn change_keys(what: Option<&str>) -> i32 {
    let done = match what {
        Some("on") => remap::on(),
        Some("off") => remap::off(),
        _ => Err("say on or off".into()),
    };
    if let Err(e) = done {
        eprintln!("keyhop: {e}");
        return 1;
    }
    if ipc::send(&["reload".into()]).is_none_or(|r| r.0 == ipc::WAITS) && what == Some("on") {
        remap::apply(&config::load().0, false, None);
        say!("Keyhop is not running. Until it is, only the changes of `without-keyhop` are there.");
    }
    0
}

/// How fast hints are for an app. Prints numbers only, nothing of what the window says.
fn measure(pid: Option<&String>) -> i32 {
    let pid = pid.and_then(|p| p.parse().ok());
    for _ in 0..3 {
        let screens: Vec<_> = ffi::screens().iter().map(|s| s.0).collect();
        let r = targets::read(pid.unwrap_or_else(ffi::front_app), pid.is_some(), &screens);
        say!("{} targets, {} elements asked, web page {}, {:.1} ms", r.found.len(), r.asked, if r.web { "yes" } else { "no" }, r.took.as_secs_f64() * 1e3);
    }
    0
}

fn check(file: Option<&String>) -> i32 {
    let wrong = match file.map(std::fs::read_to_string) {
        Some(Ok(t)) => config::parse(&t).1,
        Some(Err(e)) => vec![e.to_string()],
        None => config::load().1,
    };
    wrong.iter().for_each(|w| say!("{w}"));
    say!("{}: {} problem(s)", file.map_or_else(|| config::path().display().to_string(), Clone::clone), wrong.len());
    i32::from(!wrong.is_empty())
}

/// For checking the looks without anything on screen: `draw FILE.png DISPLAY LETTERS`, `draw FILE.png settings`.
fn draw(args: &[String]) -> i32 {
    let [file, what, rest @ ..] = args else { return 2 };
    let (mut cfg, _) = config::load();
    msg_policy();
    let img = ffi::pooled(|| {
        if what == "settings" {
            let p = settings::Panel::new();
            p.show_values(&cfg);
            return Some(p.snapshot());
        }
        if what == "ring" {
            return Some(overlay::Ring::new(&cfg).snapshot(&cfg));
        }
        if what == "levels" {
            let sign = |bright, level, muted| overlay::Sign { bright, level, muted };
            let ask = "Click Allow in macOS's question, then try again.";
            let no = "Allow Keyhop in System Settings: Privacy & Security, System Audio Recording.";
            let some = [(true, Ok(0.0), false), (true, Ok(0.6875), false), (true, Ok(1.0), false), (false, Ok(0.0625), false), (false, Ok(0.5), false), (false, Ok(1.0), false), (false, Ok(0.5), true), (false, Err(ask), false), (false, Err(no), false)];
            return Some(overlay::Gauge::snapshot(&cfg, &some.map(|(b, l, m)| sign(b, l, m))));
        }
        let screens = ffi::screens();
        if what == "hints" {
            let r = targets::read(rest.first()?.parse().ok()?, true, &screens.iter().map(|s| s.0).collect::<Vec<_>>());
            let marks = hints::marks(&r.found, &screens.iter().map(|s| s.0).collect::<Vec<_>>(), cfg.hint_keys.len());
            let t = std::time::Instant::now();
            let mut l = overlay::Labels::new(&cfg, screens[0].1);
            l.fill(&cfg, screens[0].0, &marks);
            eprintln!("{} labels made in {:?}", marks.len(), t.elapsed());
            l.typed(&marks, &rest.get(1).map_or("", String::as_str).chars().filter_map(|c| cfg.hint_keys.iter().position(|k| k.0 == c)).collect::<Vec<_>>());
            return Some(l.snapshot(screens[0].0, screens[0].1, &r.found, [0.93, 0.94, 0.95, 1.0]));
        }
        // `1` or `1:steps`.
        let (display, grid) = what.split_once(':').unwrap_or((what, ""));
        cfg.which = config::GRIDS.iter().position(|g| g.0 == grid).unwrap_or(0);
        let (frame, scale) = *screens.get(display.parse::<usize>().ok()?)?;
        let t = std::time::Instant::now();
        let b = board::Board::new(&cfg, frame, scale);
        eprintln!("{} x {} at {scale}: made in {:?}", frame.w, frame.h, t.elapsed());
        let mut path = vec![];
        for (c, l) in rest.first().map_or("", String::as_str).chars().zip(cfg.levels()) {
            path.push(l.pick(|k| k.0 == c.to_ascii_uppercase())?);
        }
        let cell = path.iter().zip(cfg.levels()).fold(frame, |r, (i, l)| r.cell(l.cols, l.rows, *i));
        let back = if rest.get(1).is_some_and(|b| b == "light") { [0.97, 0.97, 0.97, 1.0] } else { [0.12, 0.13, 0.16, 1.0] };
        Some(b.snapshot(&cfg, &path, (!path.is_empty()).then(|| cell.center()), scale, back))
    });
    i32::from(!img.is_some_and(|i| ffi::save_png(&i, file)))
}

/// Never come to the front, whatever is drawn.
fn msg_policy() {
    ffi::msg!(bool; ffi::app(), c"setActivationPolicy:", i64 = 2);
}
