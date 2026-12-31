//! Names of keys and modifiers, and what a binding means.

/// The Mac's number for each key, by its place on a US keyboard.
const NAMES: [(&str, u16); 86] = [
    ("a", 0), ("s", 1), ("d", 2), ("f", 3), ("h", 4), ("g", 5), ("z", 6), ("x", 7), ("c", 8), ("v", 9), ("b", 11), ("q", 12),
    ("w", 13), ("e", 14), ("r", 15), ("y", 16), ("t", 17), ("1", 18), ("2", 19), ("3", 20), ("4", 21), ("6", 22), ("5", 23),
    ("=", 24), ("9", 25), ("7", 26), ("-", 27), ("8", 28), ("0", 29), ("]", 30), ("o", 31), ("u", 32), ("[", 33), ("i", 34),
    ("p", 35), ("enter", 36), ("l", 37), ("j", 38), ("'", 39), ("k", 40), (";", 41), ("\\", 42), (",", 43), ("/", 44),
    ("n", 45), ("m", 46), (".", 47), ("tab", 48), ("space", 49), ("`", 50), ("backspace", 51), ("esc", 53), ("f17", 64),
    ("f18", 79), ("f19", 80), ("f20", 90), ("f5", 96), ("f6", 97), ("f7", 98), ("f3", 99), ("f8", 100), ("f9", 101),
    ("f11", 103), ("f13", 105), ("f16", 106), ("f14", 107), ("f10", 109), ("f12", 111), ("f15", 113), ("home", 115),
    ("pageup", 116), ("delete", 117), ("f4", 118), ("end", 119), ("f2", 120), ("pagedown", 121), ("f1", 122), ("left", 123),
    ("right", 124), ("down", 125), ("up", 126), ("escape", 53), ("return", 36), ("comma", 43), ("period", 47), ("slash", 44),
];

pub fn code(name: &str) -> Option<u16> {
    let n = name.to_lowercase();
    NAMES.iter().find(|(k, _)| *k == n).map(|(_, c)| *c)
}

/// Which finger column of the keyboard a letter key is in, 0 to 9 from left to right.
pub fn column(code: u16) -> Option<usize> {
    place(code).map(|p| p.0)
}

/// The column and the row of a letter key.
pub fn place(code: u16) -> Option<(usize, usize)> {
    const ROWS: [[u16; 10]; 3] = [[12, 13, 14, 15, 17, 16, 32, 34, 31, 35], [0, 1, 2, 3, 5, 4, 38, 40, 37, 41], [6, 7, 8, 9, 11, 45, 46, 43, 47, 44]];
    ROWS.iter().enumerate().find_map(|(y, r)| r.iter().position(|c| *c == code).map(|x| (x, y)))
}

pub fn name_of(code: u16) -> &'static str {
    NAMES.iter().find(|(_, c)| *c == code).map_or("", |(n, _)| n)
}

/// Keys that are no letters for macOS but orders, by its numbers for them.
const MEDIA: [(&str, u8); 5] = [("volume-up", 0), ("volume-down", 1), ("brightness-up", 2), ("brightness-down", 3), ("mute", 7)];

/// Caps Lock, which other programs must not see and `code` does not know.
const CAPS_LOCK: u64 = 0x39;

/// The name of a key that `usage` knows.
pub fn usage_name(u: u64) -> &'static str {
    let names = NAMES.iter().map(|n| n.0).chain(MODS.iter().map(|m| m.0)).chain(["caps-lock"]);
    names.into_iter().find(|n| usage(n) == Some(u)).unwrap_or("a key")
}

/// The number of a key or modifier in the language of keyboards themselves (USB), page included.
pub fn usage(name: &str) -> Option<u64> {
    const KEYBOARD: u64 = 7 << 32;
    const REST: [(&str, u64); 27] = [
        ("enter", 0x28), ("esc", 0x29), ("backspace", 0x2a), ("tab", 0x2b), ("space", 0x2c), ("-", 0x2d), ("=", 0x2e), ("[", 0x2f), ("]", 0x30),
        ("\\", 0x31), (";", 0x33), ("'", 0x34), ("`", 0x35), (",", 0x36), (".", 0x37), ("/", 0x38), ("caps-lock", CAPS_LOCK), ("home", 0x4a),
        ("pageup", 0x4b), ("delete", 0x4c), ("end", 0x4d), ("pagedown", 0x4e), ("right", 0x4f), ("left", 0x50), ("down", 0x51), ("up", 0x52), ("0", 0x27),
    ];
    const MODIFIERS: [&str; 8] = ["left-ctrl", "left-shift", "left-opt", "left-cmd", "right-ctrl", "right-shift", "right-opt", "right-cmd"];
    let n = name.to_lowercase();
    if n == "fn" {
        return Some(0xff << 32 | 3); // Apple's own page.
    }
    let one = || n.bytes().next().filter(|_| n.len() == 1).map(u64::from);
    let letter = || one().filter(|b| (97..=122).contains(b)).map(|b| b - 97 + 4);
    let digit = || one().filter(|b| (49..=57).contains(b)).map(|b| b - 49 + 0x1e);
    let function = || n.strip_prefix('f')?.parse::<u64>().ok().filter(|f| (1..=20).contains(f)).map(|f| if f < 13 { 0x39 + f } else { 0x5b + f });
    let modifier = || MODIFIERS.iter().position(|m| *m == n).map(|i| 0xe0 + i as u64);
    let rest = || REST.iter().find(|r| r.0 == n).map(|r| r.1);
    letter().or_else(digit).or_else(function).or_else(modifier).or_else(rest).map(|u| KEYBOARD | u)
}

/// Keys that type nothing, by their numbers for keyboards and for the Mac. In password fields, hot keys work with
/// them alone, or with Shift or Option. F11, F14 and F15 do something in macOS, and F20 does not come.
const SILENT: [(u64, u16); 31] = [
    (0x6c, 64), (0x6d, 79), (0x6e, 80), (0x68, 105), (0x6b, 106), (0x3a, 122), (0x3b, 120), (0x3c, 99), (0x3d, 118), (0x3e, 96), (0x3f, 97),
    (0x40, 98), (0x41, 100), (0x42, 101), (0x43, 109), (0x45, 111), (0x4a, 115), (0x4b, 116), (0x4c, 117), (0x4d, 119), (0x4e, 121),
    (0x49, 114), (0x58, 76), (0x85, 95), (0x87, 94), (0x89, 93), (0x65, 110), (0x50, 123), (0x4f, 124), (0x51, 125), (0x52, 126),
];
/// Enter, Tab, Space, Backspace and Esc: they type something or act, but come as hot keys as well.
const COMING: [u16; 5] = [36, 48, 49, 51, 53];

/// Whether a key for volume or brightness was pressed with modifiers that leave it to Keyhop, and if so, whether it asks for a
/// small step. With Option alone, macOS opens a page of System Settings, and with Control or Cmd it does yet other things.
pub fn media_step(flags: u64) -> Option<bool> {
    // The kinds of modifiers, not the single keys: not every keyboard says which one it was.
    let [shift, ctrl, opt, cmd] = [17, 18, 19, 20].map(|b| flags >> b & 1 != 0);
    (!ctrl && !cmd && (!opt || shift)).then_some(opt)
}

/// Whether this key types or does something in every app, so that it cannot be a hot key all by itself.
pub fn is_needed(code: u16) -> bool {
    code <= 53 || matches!(code, 115..=117 | 119 | 121 | 123..=126)
}

/// Whether hot keys do not get this key in a password field.
pub fn types(code: u16) -> bool {
    code <= 50 && !COMING.contains(&code)
}

/// A silent key in place of each of `wanted` that types. Not one that means something itself (`taken`).
pub fn stand_ins(wanted: &[u16], taken: &[u16]) -> Vec<(u16, u16)> {
    let mut typing: Vec<u16> = vec![];
    wanted.iter().filter(|c| types(**c)).for_each(|c| if !typing.contains(c) { typing.push(*c) });
    typing.into_iter().zip(SILENT.iter().map(|s| s.1).filter(|c| !wanted.contains(c) && !taken.contains(c))).collect()
}

/// All keys that come as hot keys in password fields.
pub fn coming() -> impl Iterator<Item = u16> {
    COMING.into_iter().chain(SILENT.iter().map(|s| s.1))
}

/// Every key that types, as keyboards call it, and what it is with these stand-ins: nothing at all without one.
pub fn silenced(stand_ins: &[(u16, u16)]) -> Vec<(u64, u64)> {
    let silent = |c: u16| SILENT.iter().find(|s| s.1 == c).map(|s| 7 << 32 | s.0);
    let to = |c: u16| stand_ins.iter().find(|s| s.0 == c).and_then(|s| silent(s.1)).unwrap_or(7 << 32);
    (0..=50).filter(|c| types(*c)).filter_map(|c| Some((usage(name_of(c))?, to(c)))).collect()
}

/// The flags that macOS itself puts on some keys: arrows, F-keys and the like. Hot keys do not match without them.
pub fn own_flags(code: u16) -> u64 {
    match code {
        123..=126 => 0xa0_0000,
        114..=117 | 119 | 121 => 0x80_0000,
        c if is_function_key(c) => 0x80_0000,
        _ => 0,
    }
}

/// F1 to F20.
pub fn is_function_key(code: u16) -> bool {
    NAMES.iter().any(|(n, c)| *c == code && n.len() > 1 && n.starts_with('f'))
}

/// A set of modifier keys, one bit each, left and right apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods(pub u16);

/// Name, key number, the bit macOS sets in an event's flags for this very key, and the bit for its kind.
const MODS: [(&str, u16, u64, u64); 9] = [
    ("left-cmd", 55, 0x08, 1 << 20),
    ("right-cmd", 54, 0x10, 1 << 20),
    ("left-opt", 58, 0x20, 1 << 19),
    ("right-opt", 61, 0x40, 1 << 19),
    ("left-ctrl", 59, 0x01, 1 << 18),
    ("right-ctrl", 62, 0x2000, 1 << 18),
    ("left-shift", 56, 0x02, 1 << 17),
    ("right-shift", 60, 0x04, 1 << 17),
    ("fn", 63, 1 << 23, 1 << 23),
];

impl Mods {
    pub const NONE: Mods = Mods(0);
    pub const FN: Mods = Mods(1 << 8);
    pub const CMD: Mods = Mods(0b1);
    /// Either one.
    pub const SHIFT: Mods = Mods(0b1100_0000);
    #[cfg(test)]
    pub fn named(name: &str) -> Mods {
        Mods::parse(name).expect("a modifier")
    }
    pub fn parse(name: &str) -> Option<Mods> {
        MODS.iter().position(|m| m.0 == name).map(|i| Mods(1 << i))
    }
    /// The name of a single one.
    pub fn name(self) -> &'static str {
        MODS.iter().enumerate().find(|(i, _)| self.0 == 1 << i).map_or("", |(_, m)| m.0)
    }
    /// The modifier with this key number.
    pub fn of_key(code: u16) -> Option<Mods> {
        MODS.iter().position(|m| m.1 == code).map(|i| Mods(1 << i))
    }
    /// Which modifier keys are down, from the flags of an event.
    pub fn of_flags(flags: u64) -> Mods {
        let bit = |(i, m): (usize, &(&str, u16, u64, u64))| if flags & m.2 != 0 { 1 << i } else { 0 };
        Mods(MODS.iter().enumerate().map(bit).sum())
    }
    /// These without the ones of whose kind, left or right, none is down according to the flags.
    pub fn still(self, flags: u64) -> Mods {
        let gone = |(i, m): (usize, &(&str, u16, u64, u64))| if flags & m.3 == 0 { 1 << i } else { 0 };
        self.without(Mods(MODS.iter().enumerate().map(gone).sum()))
    }
    /// The flags of an event made while these are down.
    pub fn flags(self) -> u64 {
        MODS.iter().enumerate().filter(|(i, _)| self.0 & 1 << i != 0).fold(0, |f, (_, m)| f | m.2 | m.3)
    }
    /// As hot keys count them.
    pub fn carbon(self) -> u32 {
        let kinds = [(0b11, carbon::CMD), (0b1100, carbon::OPT), (0b11_0000, carbon::CTRL), (0b1100_0000, carbon::SHIFT)];
        kinds.iter().filter(|(m, _)| self.0 & m != 0).fold(0, |f, (_, c)| f | c)
    }
    pub fn has(self, o: Mods) -> bool {
        self.0 & o.0 != 0
    }
    pub fn with(self, o: Mods) -> Mods {
        Mods(self.0 | o.0)
    }
    pub fn without(self, o: Mods) -> Mods {
        Mods(self.0 & !o.0)
    }
    pub fn only(self, o: Mods) -> Mods {
        Mods(self.0 & o.0)
    }
    pub fn empty(self) -> bool {
        self.0 == 0
    }
    /// Cmd, Option or Control: with one of these, a key is a shortcut and not a letter.
    pub fn shortcut(self) -> bool {
        self.0 & 0b11_1111 != 0
    }
}

/// The modifiers of a hot key as Carbon counts them: Cmd, Shift, Option and Control of either side.
pub mod carbon {
    pub const CMD: u32 = 1 << 8;
    pub const SHIFT: u32 = 1 << 9;
    pub const OPT: u32 = 1 << 11;
    pub const CTRL: u32 = 1 << 12;
    pub const FN: u32 = 1 << 17;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// A modifier pressed and let go of alone.
    Tap(Mods),
    /// The same modifier once more, right after a tap. It counts as soon as it goes down.
    Twice(Mods),
    /// A key of its own for volume or brightness, as on Apple's keyboards. It works with Shift and Option, too.
    Media(u8),
    /// A key, for `[start]` with Carbon modifiers.
    Key { code: u16, mods: u32 },
}

impl Trigger {
    pub fn parse(text: &str) -> Result<Trigger, String> {
        let t = text.trim().to_lowercase();
        for (word, kind) in [("tap ", Trigger::Tap as fn(Mods) -> Trigger), ("twice ", Trigger::Twice)] {
            if let Some(m) = t.strip_prefix(word) {
                return Mods::parse(m.trim()).map(kind).ok_or(format!("'{}' is not a modifier such as left-cmd", m.trim()));
            }
        }
        if let Some(m) = MEDIA.iter().find(|m| m.0 == t) {
            return Ok(Trigger::Media(m.1));
        }
        let (mut rest, mut mods) = (t.as_str(), 0);
        while let Some((first, more)) = rest.split_once('-').filter(|(f, m)| !f.is_empty() && !m.is_empty()) {
            mods |= match first {
                "cmd" => carbon::CMD,
                "shift" => carbon::SHIFT,
                "opt" | "alt" => carbon::OPT,
                "ctrl" => carbon::CTRL,
                _ => return Err(format!("'{text}': '{first}' is not cmd, opt, ctrl or shift")),
            };
            rest = more;
        }
        code(rest).map(|code| Trigger::Key { code, mods }).ok_or(format!("'{text}' is not a key"))
    }
    /// The number of a plain key.
    pub fn plain(self) -> Option<u16> {
        if let Trigger::Key { code, mods: 0 } = self { Some(code) } else { None }
    }
}

/// As `parse` reads it.
impl std::fmt::Display for Trigger {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Trigger::Media(n) => f.write_str(MEDIA.iter().find(|m| m.1 == *n).map_or("", |m| m.0)),
            Trigger::Tap(m) => write!(f, "tap {}", m.name()),
            Trigger::Twice(m) => write!(f, "twice {}", m.name()),
            Trigger::Key { code, mods } => {
                for (bit, name) in [(carbon::CTRL, "ctrl-"), (carbon::OPT, "opt-"), (carbon::SHIFT, "shift-"), (carbon::CMD, "cmd-")] {
                    f.write_str(if mods & bit == 0 { "" } else { name })?;
                }
                f.write_str(name_of(*code))
            }
        }
    }
}

/// A modifier to hold, or none.
pub fn held(text: &str) -> Result<Mods, String> {
    if text.is_empty() { Ok(Mods::NONE) } else { Mods::parse(text).ok_or(format!("'{text}' is not a modifier such as left-opt")) }
}

/// The keys of a grid level: letters, with spaces wherever they help the eye.
pub fn row(text: &str) -> Result<Vec<(char, u16)>, String> {
    let mut v: Vec<(char, u16)> = vec![];
    for c in text.chars().filter(|c| !c.is_whitespace()) {
        let k = code(&c.to_string()).ok_or(format!("'{c}' is not a key"))?;
        if v.iter().any(|(_, x)| *x == k) {
            return Err(format!("'{c}' is there twice"));
        }
        v.push((c.to_ascii_uppercase(), k));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_keys_stand_in_for_those_that_type() {
        let c = |n| code(n).unwrap();
        // Every key of the settings that types gets one of its own, and none that means something already.
        let mut all = crate::config::parse("").0.all_keys();
        all.push(c("right"));
        let s = stand_ins(&all, &[c("f5")]);
        let typing: std::collections::HashSet<u16> = all.iter().copied().filter(|c| types(*c)).collect();
        assert_eq!((typing.len(), s.len()), (30, 29), "29 of the 31 were free");
        let s = stand_ins(&all[..all.len() - 1], &[]);
        assert_eq!(s.len(), 30);
        assert!(s.iter().all(|(a, b)| types(*a) && !types(*b) && coming().any(|k| k == *b)));
        assert_eq!(s.iter().map(|x| x.1).collect::<std::collections::HashSet<_>>().len(), 30);
        // The rest types nothing either. Space, Esc and the like stay.
        let m = silenced(&s[..1]);
        assert_eq!(m.iter().filter(|p| p.1 == 7 << 32).count(), m.len() - 1);
        assert!(m.iter().any(|p| p.0 == usage("1").unwrap()) && !m.iter().any(|p| p.0 == usage("space").unwrap() || p.0 == usage("esc").unwrap()));
        assert_eq!(SILENT.iter().filter(|(u, c)| !name_of(*c).is_empty() && usage(name_of(*c)) != Some(7 << 32 | u)).count(), 0);
    }

    #[test]
    fn reads_triggers() {
        assert_eq!(Trigger::parse("tap left-cmd"), Ok(Trigger::Tap(Mods(1))));
        assert_eq!(Trigger::parse("twice left-cmd"), Ok(Trigger::Twice(Mods(1))));
        assert_eq!(Trigger::parse("F19"), Ok(Trigger::Key { code: 80, mods: 0 }));
        assert_eq!(Trigger::parse("ctrl-opt-g"), Ok(Trigger::Key { code: 5, mods: carbon::CTRL | carbon::OPT }));
        assert_eq!(Trigger::parse("-"), Ok(Trigger::Key { code: 27, mods: 0 }));
        assert_eq!(Trigger::parse("cmd--"), Ok(Trigger::Key { code: 27, mods: carbon::CMD }));
        assert!(Trigger::parse("tap g").is_err() && Trigger::parse("twice g").is_err() && Trigger::parse("hyper-g").is_err() && Trigger::parse("wat").is_err());
    }

    #[test]
    fn keys_for_volume_and_brightness() {
        assert_eq!((Trigger::parse("Volume-Up"), Trigger::parse("mute")), (Ok(Trigger::Media(0)), Ok(Trigger::Media(7))));
        assert!(MEDIA.iter().all(|m| Trigger::parse(m.0).unwrap().to_string() == m.0 && Trigger::Media(m.1).plain().is_none()));
        let (shift, ctrl, opt, cmd) = (1 << 17, 1 << 18, 1 << 19, 1 << 20);
        assert_eq!([0, 1 << 23, 1 << 16, shift, shift | opt].map(media_step), [Some(false), Some(false), Some(false), Some(false), Some(true)]);
        assert_eq!([opt, ctrl, cmd, ctrl | shift, cmd | opt | shift].map(media_step), [None; 5]);
        assert!(is_needed(0) && is_needed(53) && is_needed(123) && is_needed(36) && !is_needed(105) && !is_needed(122));
    }

    #[test]
    fn tells_left_from_right() {
        // Right Option as macOS reports it.
        let m = Mods::of_flags(0x80140);
        assert_eq!(m, Mods::named("right-opt"));
        assert_eq!(m.flags(), 0x80040);
        assert!(m.shortcut() && !Mods::named("left-shift").shortcut() && !Mods::named("fn").shortcut());
        assert_eq!(Mods::of_key(61), Some(m));
        assert_eq!(m.with(Mods::named("left-shift")).carbon(), carbon::OPT | carbon::SHIFT);
    }

    #[test]
    fn knows_what_keyboards_call_their_keys() {
        let all = ["a", "z", "1", "9", "0", "esc", "`", "caps-lock", "f1", "f12", "f13", "f20", "left-ctrl", "right-opt", "right-cmd"];
        let want = [4, 0x1d, 0x1e, 0x26, 0x27, 0x29, 0x35, 0x39, 0x3a, 0x45, 0x68, 0x6f, 0xe0, 0xe6, 0xe7];
        assert_eq!(all.map(|n| usage(n).expect(n)), want.map(|u| 7 << 32 | u));
        assert_eq!((usage("fn"), usage("caps"), usage("f21"), usage("é")), (Some(0xff_0000_0003), None, None, None));
        // Everything that has a number on the Mac has one on the keyboard, except the second names.
        let missing: Vec<_> = NAMES.iter().filter(|(n, _)| usage(n).is_none()).map(|(n, _)| *n).collect();
        assert_eq!(missing, ["escape", "return", "comma", "period", "slash"]);
        assert_eq!((own_flags(123), own_flags(105), own_flags(4)), (0xa0_0000, 0x80_0000, 0));
    }

    #[test]
    fn reads_rows() {
        let r = row("ASDFG HJKL;").unwrap();
        assert_eq!((r.len(), r[0], r[9]), (10, ('A', 0), (';', 41)));
        assert!(row("AA").is_err() && row("é").is_err());
        assert!(is_function_key(80) && !is_function_key(3));
    }
}
