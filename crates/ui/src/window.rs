// SPDX-License-Identifier: GPL-3.0-only

/// The rows of a long list around the selected one. The others stay with whoever has them, so a list of a thousand opens
/// as fast as one of ten.
///
/// An area has one in its screen and asks for rows in its `work`, for as long as [`Window::wants`] says from which one
/// on. Whoever does that work gives [`ROOM`](Self::ROOM) of them, and at the end how many there are in all.
use oxiflipper_stays::Stays;
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Window<T, const ROOM: usize> {
    rows: [Option<T>; ROOM],
    from: u16,
    /// Whether all that there is from there on was given.
    is_whole: bool,
    count: Option<u16>,
}

/// The most rows that a display shows, held upright with one line of title.
const IN_SIGHT: u16 = 10;

impl<T, const ROOM: usize> Default for Window<T, ROOM> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const ROOM: usize> Window<T, ROOM> {
    /// How many rows to give from the one that it wants on.
    pub const ROOM: u16 = {
        // With fewer than that, the rows around one in the middle do not fit on both sides.
        assert!(ROOM > IN_SIGHT as usize + 1 && ROOM < u16::MAX as usize);
        ROOM as u16
    };

    pub const fn new() -> Self {
        Self { rows: [const { None }; ROOM], from: 0, is_whole: false, count: None }
    }

    /// How many there are in all. None until somebody said so.
    pub const fn count(&self) -> Option<u16> {
        self.count
    }

    /// None while it is on its way, too.
    pub fn get(&self, at: usize) -> Option<&T> {
        self.rows.get(at.checked_sub(self.from.into())?)?.as_ref()
    }

    /// The first of the rows that have to come, while one that can be in sight is not here. It stays the same while they
    /// are on their way, so a person who goes on does not begin the work again with every key.
    pub fn wants(&self, selected: usize) -> Option<u16> {
        let count = self.count.unwrap_or(u16::MAX);
        let selected = u16::try_from(selected).unwrap_or(u16::MAX).min(count.saturating_sub(1));
        // The selected row is in the middle of the display, but for the ends of the list.
        let first = selected.saturating_sub(IN_SIGHT / 2).min(count.saturating_sub(IN_SIGHT));
        let end = selected.saturating_add(IN_SIGHT / 2 + 1).max(IN_SIGHT).min(count);
        if first >= self.from && end <= self.from.saturating_add(Self::ROOM) {
            (!self.is_whole).then_some(self.from)
        } else {
            Some(selected.saturating_sub(Self::ROOM / 2).min(count.saturating_sub(Self::ROOM)))
        }
    }

    /// The rows from here on are about to come. Those that are here already stay in sight until then.
    pub fn begins(&mut self, from: u16) {
        let by = usize::from(from.abs_diff(self.from)).min(ROOM);
        let gone = if from > self.from {
            self.rows.rotate_left(by);
            ROOM - by..ROOM
        } else {
            self.rows.rotate_right(by);
            0..by
        };
        self.rows[gone].iter_mut().for_each(|row| *row = None);
        (self.from, self.is_whole) = (from, false);
    }

    pub fn put(&mut self, at: u16, row: T) {
        let place = at.checked_sub(self.from).and_then(|at| self.rows.get_mut(usize::from(at)));
        if let Some(place) = place {
            *place = Some(row);
        }
    }

    /// All that there is from that one on was given.
    pub fn ends(&mut self, count: u16) {
        (self.count, self.is_whole) = (Some(count), true);
    }

    /// Something changed, and the rows come again.
    pub fn again(&mut self) {
        self.is_whole = false;
    }
}

#[cfg(test)]
mod tests {
    use super::{IN_SIGHT, Window};

    /// Whoever gives the rows, until there is nothing more to give. It says how often that was.
    fn fill(window: &mut Window<u16, 14>, selected: usize, count: u16) -> u32 {
        let mut times = 0;
        while let Some(from) = window.wants(selected) {
            window.begins(from);
            (from..count.min(from + Window::<u16, 14>::ROOM)).for_each(|at| window.put(at, at));
            window.ends(count);
            times += 1;
            assert!(times <= 2, "{selected} of {count}");
        }
        times
    }

    #[test]
    fn every_row_in_sight_is_there_wherever_the_person_goes() {
        for count in [0, 1, 9, 10, 11, 14, 15, 40] {
            for start in 0..count.max(1) {
                let mut window = Window::default();
                for selected in (start..count).chain((0..count).rev()) {
                    fill(&mut window, selected.into(), count);
                    for rows in 1..=IN_SIGHT {
                        let first = selected.saturating_sub(rows / 2).min(count.saturating_sub(rows));
                        for at in first..count.min(first + rows) {
                            assert_eq!(window.get(at.into()), Some(&at), "{selected} of {count}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_key_while_the_rows_are_on_their_way_does_not_begin_again() {
        let mut window = Window::default();
        fill(&mut window, 0, 100);
        let selected = (0..100).find(|at| window.wants(*at).is_some()).expect("it is longer than there is room for");
        let from = window.wants(selected).expect("that one");
        window.begins(from);
        assert_eq!(window.wants(selected + 1), Some(from));
    }

    #[test]
    fn a_row_that_goes_away_leaves_no_hole() {
        let mut window = Window::default();
        fill(&mut window, 39, 40);
        window.again();
        assert_eq!(fill(&mut window, 39, 39), 1);
        assert_eq!(window.get(38), Some(&38));
    }
}
