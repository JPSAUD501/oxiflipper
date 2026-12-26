// SPDX-License-Identifier: GPL-3.0-only

//! Where an arrow goes among things that have places in rows and columns, with holes between them or not.

use crate::{canvas::Area, keys::Key};

/// How far one goes to get to the other, and how far it is to the side: 0 when the way is straight.
fn way(from: Area, to: Area, key: Key) -> (i32, i32) {
    let aside = |start: i32, end: i32| if start < end { 0 } else { start - end + 1 };
    let beside = aside(from.y.max(to.y), from.bottom().min(to.bottom()));
    let over = aside(from.x.max(to.x), from.right().min(to.right()));
    match key {
        Key::Left => (from.x - to.right() + 1, beside),
        Key::Right => (to.x - from.right() + 1, beside),
        Key::Up => (from.y - to.bottom() + 1, over),
        _ => (to.y - from.bottom() + 1, over),
    }
}

/// The next one that way, in a straight line if there is one, or the nearest. When there is none at all and
/// `goes_round`, the farthest one the other way in a straight line. `place` counts in columns and rows, and has nothing
/// for what cannot be selected.
pub(crate) fn toward(
    count: usize,
    place: &dyn Fn(usize) -> Option<Area>,
    from: usize,
    key: Key,
    goes_round: bool,
) -> usize {
    let Some(start) = place(from) else { return from };
    let ways = || (0..count).filter_map(|at| Some((at, way(start, place(at)?, key))));
    let ahead = ways().filter(|(_, (far, _))| *far > 0).min_by_key(|(_, (far, aside))| (*aside > 0, *far, *aside));
    let round = || {
        let behind = ways().filter(|(at, (far, aside))| *at != from && *far <= 0 && *aside == 0);
        behind.min_by_key(|(_, (far, _))| *far).filter(|_| goes_round)
    };
    ahead.or_else(round).map_or(from, |(at, _)| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A number pad: "0" has two places side by side, and Enter has two, one over the other.
    #[test]
    fn an_arrow_goes_to_what_is_there() {
        let places = [(0, 0, 1, 1), (1, 0, 1, 1), (2, 0, 1, 1), (3, 0, 1, 2), (0, 1, 2, 1), (2, 1, 1, 1)];
        let place = |at: usize| places.get(at).map(|(x, y, width, height)| Area::new(*x, *y, *width, *height));
        let go = |from, key, goes_round| toward(places.len(), &place, from, key, goes_round);
        assert_eq!([go(0, Key::Down, true), go(1, Key::Down, true), go(4, Key::Up, true)], [4, 4, 0]);
        assert_eq!([go(5, Key::Right, true), go(3, Key::Left, true), go(3, Key::Right, true)], [3, 2, 0]);
        assert_eq!([go(3, Key::Right, false), go(3, Key::Down, true)], [3, 3]);
        // A last column that is not full.
        let columns = |at: usize| (at < 5).then(|| Area::new(at as i32 / 2, at as i32 % 2, 1, 1));
        assert_eq!(toward(5, &columns, 3, Key::Right, true), 4);
    }
}
