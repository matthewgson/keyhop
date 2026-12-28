//! The effects of the grid, as they move.
//!   effects FILE.png KEYS [light]  the same as pictures side by side, 30 ms apart, without anything on screen
//!   effects show KEYS...           on the main display, slowly enough to follow. Nothing is clicked, no key is heard.
#![allow(dead_code, unused_imports, unused_macros, clashing_extern_declarations)]

#[path = "../src/above.rs"]
mod above;
#[path = "../src/board.rs"]
mod board;
#[path = "../src/config.rs"]
mod config;
#[path = "../src/engine.rs"]
mod engine;
#[path = "../src/ffi.rs"]
mod ffi;
#[path = "../src/geom.rs"]
mod geom;
#[path = "../src/hints.rs"]
mod hints;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/layer.rs"]
mod layer;
#[path = "../src/overlay.rs"]
mod overlay;
#[path = "../src/toml.rs"]
mod toml;
mod remap {
    pub fn are_off() -> bool {
        false
    }
}

use board::{Board, Hit};
use config::{Config, N};
use engine::{Button, GridView, View};
use ffi::{Canvas, Cf, Id, NIL, msg, name};
use geom::{Point, Rect, pt};
use layer::{Layer, at_once};
use std::ffi::c_void;

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> Id;
}
unsafe extern "C" {
    fn CGDataProviderCreateWithCFData(d: Id) -> Id;
    fn CGColorSpaceCreateDeviceRGB() -> Id;
    fn CGImageCreate(w: usize, h: usize, bits: usize, pixel: usize, row: usize, space: Id, info: u32, from: Id, decode: *const f64, smooth: bool, intent: i32) -> Id;
    fn CFDataCreate(a: Id, bytes: *const u8, n: isize) -> Id;
    fn CFRunLoopRunInMode(mode: Id, secs: f64, once: bool) -> i32;
    static kCFRunLoopDefaultMode: Id;
}

/// Draws layers with their movements, as the display would at a certain time.
struct Studio {
    renderer: Cf,
    texture: Cf,
    queue: Cf,
    size: (usize, usize),
}
#[repr(C)]
struct Region([usize; 6]);

impl Studio {
    fn new(root: &Layer, size: (usize, usize)) -> Studio {
        let device = unsafe { MTLCreateSystemDefaultDevice() };
        // BGRA; drawn on and read.
        let d = msg!(Id; ffi::class(c"MTLTextureDescriptor"), c"texture2DDescriptorWithPixelFormat:width:height:mipmapped:", u64 = 80, usize = size.0, usize = size.1, bool = false);
        msg!((); d, c"setUsage:", u64 = 5);
        msg!((); d, c"setStorageMode:", u64 = 0);
        let texture = Cf::own(msg!(Id; device, c"newTextureWithDescriptor:", Id = d)).expect("a texture");
        let queue = Cf::own(msg!(Id; device, c"newCommandQueue")).expect("a queue");
        let options = ffi::dictionary(&[(name!("kCARendererMetalCommandQueue"), queue.id())]);
        let renderer = Cf::keep(msg!(Id; ffi::class(c"CARenderer"), c"rendererWithMTLTexture:options:", Id = texture.id(), Id = options.id())).expect("a renderer");
        msg!((); renderer.id(), c"setLayer:", Id = root.0.id());
        msg!((); renderer.id(), c"setBounds:", Rect = Rect::new(0.0, 0.0, size.0 as f64, size.1 as f64));
        Studio { renderer, texture, queue, size }
    }
    fn picture(&self, time: f64) -> Cf {
        let (r, (w, h)) = (self.renderer.id(), self.size);
        msg!((); r, c"beginFrameAtTime:timeStamp:", f64 = time, *const c_void = std::ptr::null());
        msg!((); r, c"addUpdateRect:", Rect = Rect::new(0.0, 0.0, w as f64, h as f64));
        msg!((); r, c"render");
        msg!((); r, c"endFrame");
        let b = msg!(Id; self.queue.id(), c"commandBuffer");
        msg!((); b, c"commit");
        msg!((); b, c"waitUntilCompleted");
        let mut bytes = vec![0u8; w * h * 4];
        msg!((); self.texture.id(), c"getBytes:bytesPerRow:fromRegion:mipmapLevel:", *mut u8 = bytes.as_mut_ptr(), usize = w * 4, Region = Region([0, 0, 0, w, h, 1]), usize = 0);
        // Metal counts lines from the top, Core Animation from the bottom.
        let bytes: Vec<u8> = bytes.chunks(w * 4).rev().flatten().copied().collect();
        unsafe {
            let data = Cf::own(CFDataCreate(NIL, bytes.as_ptr(), bytes.len() as isize)).expect("data");
            let from = Cf::own(CGDataProviderCreateWithCFData(data.id())).expect("a provider");
            let space = Cf::own(CGColorSpaceCreateDeviceRGB()).expect("colors");
            // Alpha is ignored; the blue byte comes first.
            Cf::own(CGImageCreate(w, h, 8, 32, w * 4, space.id(), 6 | 2 << 12, from.id(), std::ptr::null(), false, 0)).expect("a picture")
        }
    }
}

/// The cells of these letters, one per level.
fn path(cfg: &Config, keys: &str) -> Vec<usize> {
    keys.chars().zip(cfg.levels()).map(|(c, l)| l.pick(|k| k.0 == c.to_ascii_uppercase()).unwrap_or_else(|| panic!("no key {c}"))).collect()
}
fn aim(cfg: &Config, frame: Rect, path: &[usize]) -> Point {
    path.iter().zip(cfg.levels()).fold(frame, |r, (i, l)| r.cell(l.cols, l.rows, *i)).center()
}

fn sheet(cfg: &Config, file: &str, keys: &str, light: bool) {
    let (frame, scale) = ffi::screens()[0];
    let p = path(cfg, keys);
    // All of the display, or with ZOOM set, only what is around the place.
    let zoom = std::env::var_os("ZOOM").is_some();
    let small = if zoom { 1.6 } else { 0.4 };
    let b = Board::new(cfg, frame, scale);
    let stage = Layer::new();
    let desk = Canvas::new(frame.w as usize, frame.h as usize);
    let (back, ink) = if light { ([0.96, 0.96, 0.97, 1.0], [0.2, 0.2, 0.25, 1.0]) } else { ([0.11, 0.12, 0.15, 1.0], [0.6, 0.65, 0.7, 1.0]) };
    desk.fill(Rect::new(0.0, 0.0, frame.w, frame.h), back);
    for i in 0..60 {
        // Lines of something like text.
        desk.fill(Rect::new(120.0 + (i % 4) as f64 * 600.0, 60.0 + (i / 4) as f64 * 90.0, 300.0 + (i * 37 % 200) as f64, 9.0), ink);
    }
    let floor = Layer::new();
    floor.picture(&desk.picture(), 1.0);
    let whole = Rect::new(0.0, 0.0, frame.w, frame.h);
    [&floor, &stage].iter().for_each(|l| l.frame(whole));
    let view = Layer::new();
    let (w, h) = ((frame.w * 0.4) as usize, (frame.h * 0.4) as usize);
    view.frame(Rect::new(0.0, 0.0, w as f64, h as f64));
    [&floor, b.root()].iter().for_each(|l| stage.add(l));
    msg!((); stage.0.id(), c"setValue:forKeyPath:", Id = msg!(Id; ffi::class(c"NSNumber"), c"numberWithDouble:", f64 = small), Id = name!("transform.scale"));
    let at = aim(cfg, frame, &p);
    let (x, y) = if zoom { (w as f64 / 2.0 - at.x * small, h as f64 / 2.0 - (frame.h - at.y) * small) } else { (0.0, 0.0) };
    stage.frame(Rect::new(x, y, frame.w * small, frame.h * small));
    view.add(&stage);
    let studio = Studio::new(&view, (w, h));
    let secs = cfg.n(N::Effects) / 1000.0;
    let start = pt(frame.w * 0.3, frame.h * 0.6);
    let mut shots: Vec<Vec<Cf>> = vec![];
    for n in 0..=p.len() {
        let hit = Hit::new();
        let t = ffi::now();
        at_once(|| {
            if n == cfg.levels().len() {
                b.root().hidden(true);
                hit.root().frame(Rect::new(at.x - Hit::SIDE / 2.0, frame.h - at.y - Hit::SIDE / 2.0, Hit::SIDE, Hit::SIDE));
                stage.add(hit.root());
                hit.go(cfg.ring, secs);
            } else {
                b.go(cfg, &p[..n], (n > 0).then(|| aim(cfg, frame, &p[..n])), Some((secs, (n == 0).then_some(start))));
            }
        });
        msg!((); ffi::class(c"CATransaction"), c"flush");
        eprintln!("{n} keys: {:.2} ms", (ffi::now() - t) * 1e3);
        let t = ffi::now();
        shots.push((0..6).map(|i| studio.picture(t + 0.005 + i as f64 * 0.04)).collect());
        std::thread::sleep(std::time::Duration::from_secs_f64((secs * 3.0 - (ffi::now() - t)).max(0.0)));
    }
    // All of them on one picture: a line for each key, two when there are six.
    let (cols, rows) = (3, shots.len() * 2);
    let all = Layer::new();
    all.frame(Rect::new(0.0, 0.0, (cols * (w + 6)) as f64, (rows * (h + 6)) as f64));
    let mut kept = vec![];
    for (i, s) in shots.iter().flatten().enumerate() {
        let l = Layer::new();
        l.picture(s, 1.0);
        l.frame(Rect::new(((i % cols) * (w + 6)) as f64, ((rows - 1 - i / cols) * (h + 6)) as f64, w as f64, h as f64));
        all.add(&l);
        kept.push(l);
    }
    let c = Canvas::new(cols * (w + 6), rows * (h + 6));
    c.layers(all.0.id(), 1.0);
    assert!(ffi::save_png(&c.picture(), file));
}


fn wait(secs: f64) {
    let end = ffi::now() + secs;
    while ffi::now() < end {
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, end - ffi::now(), false) };
    }
}

fn show(cfg: &Config, words: &[String]) {
    let mut screens = ffi::screens();
    screens.truncate(1);
    let mut o = overlay::Overlay::new(cfg, &screens);
    let frame = screens[0].0;
    let mut pointer = ffi::pointer();
    for word in words {
        // "UKJ" is typed and clicks. "J:UIO" goes through the second keys U, I and O and leaves.
        let walk = word.split_once(':').map(|(first, keys)| keys.chars().map(move |k| path(cfg, &format!("{first}{k}"))));
        let p = path(cfg, word.split(':').next().expect("a word"));
        let typed = (0..cfg.levels().len()).take(p.len() + 1).map(|n| (p[..n].to_vec(), if n == 0 { 0.9 } else { 0.7 }));
        let steps: Vec<(Vec<usize>, f64)> = match &walk {
            Some(w) => typed.take(2).chain(w.clone().map(|p| (p, 0.75))).collect(),
            None => typed.collect(),
        };
        for (path, secs) in steps {
            let aim = (!path.is_empty()).then(|| aim(cfg, frame, &path));
            let t = ffi::now();
            o.show(cfg, View { grid: Some(GridView { screen: 0, path, aim }), ..View::default() }, &[], pointer);
            eprintln!("{:.2} ms", (ffi::now() - t) * 1e3);
            wait(secs);
        }
        o.show(cfg, View::default(), &[], pointer);
        if walk.is_some() {
            wait(0.5);
            continue;
        }
        pointer = aim(cfg, frame, &p);
        if let Some(s) = o.hit(cfg, pointer, Button::Left) {
            wait(s);
        }
        o.hit_over();
        wait(0.5);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cfg, wrong) = config::load();
    assert!(wrong.is_empty(), "{wrong:?}");
    msg!(bool; ffi::app(), c"setActivationPolicy:", i64 = 2);
    ffi::pooled(|| match &args[..] {
        [a, words @ ..] if a == "show" => show(&cfg, words),
        [file, keys, rest @ ..] => sheet(&cfg, file, keys, rest.first().is_some_and(|r| r == "light")),
        _ => eprintln!("say what: see the first lines of examples/effects.rs"),
    });
}
