//! Which label goes where. Pure.

use crate::geom::{Point, Rect};

/// A label on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub at: Point,
    /// Which of the label keys to type.
    pub label: Vec<usize>,
}

/// Labels for everything found, given as the parts that can be seen, made of `keys` different keys.
pub fn marks(found: &[Rect], screens: &[Rect], keys: usize) -> Vec<Mark> {
    let mut kept: Vec<Point> = vec![];
    for t in found {
        let at = t.center();
        // A link around a picture, or a button inside a button, is one thing to click.
        if screens.iter().any(|s| s.contains(at)) && !kept.iter().any(|p| p.far(at) < 6.0) {
            kept.push(at);
        }
    }
    let labels = labels(kept.len(), keys);
    kept.into_iter().zip(labels).map(|(at, label)| Mark { at, label }).collect()
}

/// `n` labels, as short as they can be, none of which begins with another. Neighbors differ in the
/// first key, so the eye is not sent to a row of look-alikes. This is Vimium's way of making them.
fn labels(n: usize, keys: usize) -> Vec<Vec<usize>> {
    let mut all = vec![vec![]];
    let mut from = 0;
    while all.len() - from < n || all.len() == 1 {
        // The shortest one makes room for `keys` longer ones.
        let old = all[from].clone();
        from += 1;
        all.extend((0..keys).map(|k| [&[k], &old[..]].concat()));
    }
    let mut v = all[from..from + n].to_vec();
    v.sort();
    v.iter_mut().for_each(|l| l.reverse());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_short_and_never_ambiguous() {
        for (n, longest) in [(0, 0), (1, 1), (14, 1), (15, 2), (145, 2), (196, 2), (197, 3), (900, 3)] {
            let l = labels(n, 14);
            assert_eq!((l.len(), l.iter().map(Vec::len).max().unwrap_or(0)), (n, longest), "{n} labels");
            assert!(l.iter().enumerate().all(|(i, a)| l.iter().enumerate().all(|(j, b)| i == j || !a.starts_with(b))), "{n} labels");
        }
        assert_eq!(labels(3, 2).len(), 3);
    }

    #[test]
    fn one_label_for_one_thing() {
        let t = |x: f64, y: f64, w: f64| Rect::new(x, y, w, 20.0);
        let m = marks(&[t(100.0, 100.0, 60.0), t(102.0, 101.0, 58.0), t(200.0, 100.0, 60.0), t(-500.0, 0.0, 10.0)], &[Rect::new(0.0, 0.0, 1000.0, 800.0)], 14);
        assert_eq!(m.iter().map(|m| (m.at.x, m.label.len())).collect::<Vec<_>>(), [(130.0, 1), (230.0, 1)]);
    }
}
