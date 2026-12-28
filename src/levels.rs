//! The thread on which volume and brightness change. A monitor takes its time, and the keyboard must not wait for it.

use crate::app::{Event, post};
use crate::config::Knob;
use crate::dials::{Dial, Dials, Outcome, Turn};
use crate::geom::Point;
use crate::ipc::{self, Reply};
use crate::mac::Mac;
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

pub enum Job {
    Turn {
        dial: Dial,
        turn: Turn,
        /// Of one step, in percent.
        step: f64,
        /// The app in front, and where the pointer is.
        front: i32,
        pointer: Point,
        /// For the command line.
        reply: Option<Sender<Reply>>,
    },
    /// Displays came or went, or the Mac woke up.
    Changed,
    /// A sound output came or went, or somebody began to play something.
    Sound,
    List(Sender<Reply>),
    AskAgain(Sender<Reply>),
}

/// What a key does.
pub fn meaning(k: Knob, fine: bool) -> (Dial, Turn) {
    let by = |n| Turn::Steps { n, fine };
    match k {
        Knob::Louder => (Dial::Volume, by(1)),
        Knob::Quieter => (Dial::Volume, by(-1)),
        Knob::Mute => (Dial::Volume, Turn::Mute),
        Knob::Brighter => (Dial::Brightness, by(1)),
        Knob::Darker => (Dial::Brightness, by(-1)),
    }
}

/// What the command line asks for: up, down, mute, or a number of percent. Nothing: how it is.
pub fn asked(dial: Dial, what: Option<&str>) -> Result<Turn, String> {
    Ok(match what {
        None => Turn::Ask,
        Some("up") => Turn::Steps { n: 1, fine: false },
        Some("down") => Turn::Steps { n: -1, fine: false },
        Some("mute") if dial == Dial::Volume => Turn::Mute,
        Some(n) => {
            let v = n.trim_end_matches('%').parse::<f64>().ok().filter(|v| (0.0..=100.0).contains(v));
            Turn::To(v.ok_or(format!("'{n}' is not up, down{} or a number from 0 to 100", if dial == Dial::Volume { ", mute" } else { "" }))? / 100.0)
        }
    })
}

/// In whole percent, as people say it.
pub fn percent(v: f64) -> String {
    format!("{:.0}", v * 100.0)
}

pub fn start(dry: bool) -> Sender<Job> {
    let (tx, rx) = channel();
    let to = tx.clone();
    crate::sound::on_change(move || drop(to.send(Job::Sound)));
    let work = move || work(&rx, dry);
    std::thread::Builder::new().name("levels".into()).stack_size(256 << 10).spawn(work).expect("a thread");
    tx
}

/// Put presses together that came while a monitor was busy. A held key would otherwise go on long after it.
fn together(first: Job, queue: &mut VecDeque<Job>) -> Job {
    let Job::Turn { dial, turn: Turn::Steps { mut n, fine }, step, mut front, mut pointer, reply: None } = first else { return first };
    while let Some(Job::Turn { dial: d, turn: Turn::Steps { n: more, fine: f }, reply: None, front: a, pointer: p, .. }) = queue.front()
        && (*d, *f) == (dial, fine)
    {
        (n, front, pointer) = (n + more, *a, *p);
        queue.pop_front();
    }
    Job::Turn { dial, turn: Turn::Steps { n, fine }, step, front, pointer, reply: None }
}

fn work(rx: &Receiver<Job>, dry: bool) {
    let mut queue = VecDeque::new();
    // Nothing is loaded before it is needed.
    let mut dials: Option<Dials<Mac>> = None;
    let file = ipc::dir().join("monitors");
    loop {
        if queue.is_empty() {
            let waiting = dials.as_ref().is_some_and(Dials::waiting);
            match if waiting { rx.recv_timeout(Duration::from_secs(1)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
                Ok(j) => queue.push_back(j),
                Err(RecvTimeoutError::Timeout) => {
                    dials.iter_mut().for_each(Dials::idle);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        queue.extend(rx.try_iter());
        let Some(job) = queue.pop_front() else { continue };
        let job = together(job, &mut queue);
        if dials.is_none() && matches!(job, Job::Changed) && !std::fs::read_to_string(&file).is_ok_and(|t| Dials::<Mac>::has_work(&t)) {
            continue;
        }
        let d = dials.get_or_insert_with(|| Dials::new(Mac::new(file.clone(), dry)));
        crate::ffi::pooled(|| one(d, job));
    }
}

fn one(d: &mut Dials<Mac>, job: Job) {
    match job {
        Job::Changed => d.changed(),
        Job::Sound => d.resound(),
        Job::List(r) => drop(r.send(Ok(d.list()))),
        Job::AskAgain(r) => {
            d.ask_again();
            let _ = r.send(Ok(d.list()));
        }
        Job::Turn { dial, turn, step, front, pointer, reply } => {
            d.step = step;
            let o = d.turn(dial, turn, front, pointer);
            if let Some(r) = reply {
                let _ = r.send(told(&o));
            }
            if turn != Turn::Ask {
                post(Event::Level(o));
            }
        }
    }
}

fn told(o: &Outcome) -> Reply {
    o.level.as_ref().map(|v| percent(*v) + if o.muted { " muted" } else { "" }).map_err(Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::pt;

    fn press(dial: Dial, turn: Turn) -> Job {
        Job::Turn { dial, turn, step: 5.0, front: 1, pointer: pt(0.0, 0.0), reply: None }
    }
    fn steps(j: &Job) -> Option<(Dial, i32, bool)> {
        if let Job::Turn { dial, turn: Turn::Steps { n, fine }, .. } = j { Some((*dial, *n, *fine)) } else { None }
    }

    #[test]
    fn presses_in_a_row_become_one() {
        let by = |n, fine| Turn::Steps { n, fine };
        let (b, v) = (Dial::Brightness, Dial::Volume);
        let mut q: VecDeque<Job> = [press(b, by(1, false)), press(b, by(1, false)), press(b, by(-1, false)), press(b, by(1, true)), press(v, by(1, true)), press(v, Turn::Mute), press(v, by(1, true))].into();
        let mut all = vec![];
        while let Some(j) = q.pop_front() {
            all.push(steps(&together(j, &mut q)));
        }
        assert_eq!(all, [Some((b, 1, false)), Some((b, 1, true)), Some((v, 1, true)), None, Some((v, 1, true))]);
        // The command line wants an answer to each.
        let (tx, _rx) = channel();
        let mut q: VecDeque<Job> = [Job::Turn { dial: v, turn: by(1, false), step: 5.0, front: 1, pointer: pt(0.0, 0.0), reply: Some(tx) }].into();
        assert_eq!((steps(&together(press(v, by(1, false)), &mut q)), q.len()), (Some((v, 1, false)), 1));
    }

    #[test]
    fn the_command_line_says_what_it_wants() {
        let (b, v) = (Dial::Brightness, Dial::Volume);
        assert_eq!((asked(b, None), asked(v, Some("mute")), asked(b, Some("40%")), asked(v, Some("0"))), (Ok(Turn::Ask), Ok(Turn::Mute), Ok(Turn::To(0.4)), Ok(Turn::To(0.0))));
        for wrong in ["mute", "-1", "101", "NaN", "", "loud"] {
            assert!(asked(b, Some(wrong)).is_err(), "{wrong}");
        }
        let o = |level, muted| told(&Outcome { dial: v, display: 1, level, muted });
        assert_eq!((o(Ok(0.0625), false), o(Ok(0.5), true), o(Err("no".into()), false)), (Ok("6".into()), Ok("50 muted".into()), Err("no".into())));
    }
}
