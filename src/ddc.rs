//! Talking to a monitor over its cable (DDC/CI), which many use for what their own buttons do: brightness
//! is number 0x10, volume 0x62, mute 0x8D.
//!
//! Some monitors and adapters cannot take it: the picture goes black, or the monitor is gone for a moment. So one
//! failed command ends the conversation at once, and `dials.rs` never begins another with that monitor.

pub const BRIGHTNESS: u8 = 0x10;
pub const VOLUME: u8 = 0x62;
pub const MUTE: u8 = 0x8d;

/// The way to one monitor.
pub trait Wire {
    /// False if the command did not get through.
    fn write(&mut self, bytes: &[u8]) -> bool;
    /// `offset` is a matter of taste: some monitors answer at 0, some at 0x51.
    fn read(&mut self, offset: u32) -> Option<[u8; 11]>;
    fn pause(&mut self, ms: u64);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// A command did not get through. Do not try again.
    Refused,
    /// Commands get through, but nothing sensible comes back.
    Silent,
    /// The monitor says that it does not have this.
    Unknown,
}

/// A command as it goes over the wire. The checksum also covers the two addresses, which are not part of it here.
fn packet(body: &[u8]) -> Vec<u8> {
    let mut p = vec![0x80 | body.len() as u8];
    p.extend(body);
    p.push(p.iter().fold(0x6e ^ 0x51, |sum, b| sum ^ b));
    p
}

/// The value of `code` and its highest one, from an answer.
fn answer(code: u8, a: &[u8; 11]) -> Option<Result<(u16, u16), No>> {
    let whole = a[..10].iter().fold(0x50, |sum, b| sum ^ b) == a[10];
    if !whole || a[2] != 2 || a[4] != code {
        return None;
    }
    let (max, now) = (u16::from_be_bytes([a[6], a[7]]), u16::from_be_bytes([a[8], a[9]]));
    Some(if a[3] != 0 || max == 0 { Err(No::Unknown) } else { Ok((now.min(max), max)) })
}

/// What `code` is now, and the highest it can be. Takes about 60 ms.
pub fn get(w: &mut dyn Wire, code: u8) -> Result<(u16, u16), No> {
    // Answers get lost now and then.
    for offset in [0, 0, 0x51, 0] {
        w.pause(10);
        if !w.write(&packet(&[1, code])) {
            return Err(No::Refused);
        }
        w.pause(50);
        if let Some(a) = w.read(offset).and_then(|a| answer(code, &a)) {
            return a;
        }
    }
    Err(No::Silent)
}

/// Twice, because monitors miss a command now and then and do not say so.
pub fn set(w: &mut dyn Wire, code: u8, v: u16) -> Result<(), No> {
    let [hi, lo] = v.to_be_bytes();
    for _ in 0..2 {
        w.pause(10);
        if !w.write(&packet(&[3, code, hi, lo])) {
            return Err(No::Refused);
        }
    }
    Ok(())
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::collections::HashMap;

    /// A monitor made of plain numbers, with the bad habits of real ones.
    pub struct Monitor {
        /// Value and highest value.
        pub has: HashMap<u8, (u16, u16)>,
        /// Takes no commands at all.
        pub refuses: bool,
        /// Takes this many commands and no more.
        pub breaks_after: Option<usize>,
        /// Which answers get lost.
        pub lost: fn(usize) -> bool,
        /// Answers only at this offset.
        pub offset: Option<u32>,
        pub asked: Option<u8>,
        pub writes: usize,
        pub reads: usize,
        pub waited: u64,
        /// Called at every command.
        pub notice: Option<Box<dyn Fn(usize)>>,
        /// Every value that was set.
        pub sets: Vec<(u8, u16)>,
    }
    impl Monitor {
        pub fn with(has: &[(u8, u16, u16)]) -> Monitor {
            Monitor {
                has: has.iter().map(|h| (h.0, (h.1, h.2))).collect(),
                refuses: false,
                breaks_after: None,
                lost: |_| false,
                offset: None,
                asked: None,
                writes: 0,
                reads: 0,
                waited: 0,
                notice: None,
                sets: vec![],
            }
        }
    }
    impl Wire for Monitor {
        fn write(&mut self, b: &[u8]) -> bool {
            self.writes += 1;
            self.notice.iter().for_each(|f| f(self.writes));
            if self.refuses || self.breaks_after.is_some_and(|n| self.writes > n) {
                return false;
            }
            assert_eq!(b.iter().fold(0x6e ^ 0x51, |s, x| s ^ x), 0, "a wrong checksum: {b:02x?}");
            assert_eq!(usize::from(b[0] & 0x7f), b.len() - 2, "a wrong length: {b:02x?}");
            match b[1] {
                1 => self.asked = Some(b[2]),
                3 => {
                    let v = u16::from_be_bytes([b[3], b[4]]);
                    self.sets.push((b[2], v));
                    if let Some(h) = self.has.get_mut(&b[2]) {
                        assert!(v <= h.1, "{v} is more than it can");
                        h.0 = v;
                    }
                }
                x => panic!("an unknown command {x}"),
            }
            true
        }
        fn read(&mut self, offset: u32) -> Option<[u8; 11]> {
            self.reads += 1;
            let code = self.asked.take()?;
            if (self.lost)(self.reads) || self.offset.is_some_and(|o| o != offset) {
                return Some([0x6e, 0x80, 0xbe, 0, 0, 0, 0, 0, 0, 0, 0]);
            }
            let (now, max) = self.has.get(&code).copied().unwrap_or_default();
            let ([mh, ml], [nh, nl]) = (max.to_be_bytes(), now.to_be_bytes());
            let mut a = [0x6e, 0x88, 2, u8::from(!self.has.contains_key(&code)), code, 0, mh, ml, nh, nl, 0];
            a[10] = a[..10].iter().fold(0x50, |s, b| s ^ b);
            Some(a)
        }
        fn pause(&mut self, ms: u64) {
            self.waited += ms;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Monitor;
    use super::*;

    #[test]
    fn commands_are_as_the_standard_has_them() {
        assert_eq!(packet(&[1, BRIGHTNESS]), [0x82, 1, 0x10, 0xac]);
        assert_eq!(packet(&[3, BRIGHTNESS, 0, 50]), [0x84, 3, 0x10, 0, 50, 0x6e ^ 0x51 ^ 0x84 ^ 3 ^ 0x10 ^ 50]);
    }

    #[test]
    fn reads_only_answers_that_are_whole() {
        // 50 of 100, as a Dell sends it.
        let good = [0x6e, 0x88, 2, 0, 0x10, 0, 0, 100, 0, 50, 0x50 ^ 0x6e ^ 0x88 ^ 2 ^ 0x10 ^ 100 ^ 50];
        assert_eq!(answer(BRIGHTNESS, &good), Some(Ok((50, 100))));
        assert_eq!(answer(VOLUME, &good), None, "that was about something else");
        for i in 0..11 {
            for bit in 0..8 {
                let mut bad = good;
                bad[i] ^= 1 << bit;
                assert_eq!(answer(BRIGHTNESS, &bad), None, "byte {i}, bit {bit}");
            }
        }
        assert_eq!(answer(BRIGHTNESS, &[0; 11]), None);
        assert_eq!(answer(BRIGHTNESS, &[0xff; 11]), None);
        let mut none = good;
        (none[3], none[10]) = (1, good[10] ^ 1);
        assert_eq!(answer(BRIGHTNESS, &none), Some(Err(No::Unknown)));
    }

    #[test]
    fn asks_again_when_an_answer_is_lost_but_never_after_a_refusal() {
        let mut m = Monitor::with(&[(BRIGHTNESS, 30, 80)]);
        assert_eq!((get(&mut m, BRIGHTNESS), m.writes, m.waited), (Ok((30, 80)), 1, 60));
        m.lost = |n| n < 4;
        m.reads = 0;
        assert_eq!((get(&mut m, BRIGHTNESS), m.reads), (Ok((30, 80)), 4));
        m.lost = |_| true;
        assert_eq!(get(&mut m, BRIGHTNESS), Err(No::Silent));
        let mut m = Monitor { offset: Some(0x51), ..Monitor::with(&[(VOLUME, 5, 100)]) };
        assert_eq!(get(&mut m, VOLUME), Ok((5, 100)));
        assert_eq!(get(&mut m, MUTE), Err(No::Unknown));
        let mut m = Monitor { refuses: true, ..Monitor::with(&[]) };
        assert_eq!((get(&mut m, BRIGHTNESS), m.writes, m.reads), (Err(No::Refused), 1, 0));
        assert_eq!((set(&mut m, BRIGHTNESS, 1), m.writes), (Err(No::Refused), 2));
    }

    #[test]
    fn sets_a_value() {
        let mut m = Monitor::with(&[(BRIGHTNESS, 30, 300)]);
        assert_eq!(set(&mut m, BRIGHTNESS, 299), Ok(()));
        assert_eq!((m.sets, m.has[&BRIGHTNESS]), (vec![(BRIGHTNESS, 299); 2], (299, 300)));
    }
}
