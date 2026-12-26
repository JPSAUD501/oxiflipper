// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Key, ROW, Touch, Turn, Weight};

use crate::signs::write;

/// One key of a keypad, and what is written on it.
#[derive(Clone, Copy)]
pub struct Cap<K> {
    key: K,
    face: &'static str,
    /// In columns.
    width: u8,
}

impl<K> Cap<K> {
    pub const fn new(key: K, face: &'static str) -> Self {
        Self::wide(key, face, 1)
    }

    pub const fn wide(key: K, face: &'static str, columns: u8) -> Self {
        Self { key, face, width: columns }
    }
}

/// Every row has the same number of columns.
pub struct Layout<K: 'static> {
    pub columns: u8,
    pub rows: &'static [&'static [Cap<K>]],
}

/// The same keys for each way to hold the device.
pub struct Pad<K: 'static> {
    pub wide: Layout<K>,
    pub tall: Layout<K>,
}

/// How a key is right now.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// With its own face.
    Plain,
    Says(&'static str),
    /// It has nothing to do here. A dot is in its place, and the selection goes over it.
    Away,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pressed<K> {
    /// OK, short or long: a slow press is still one.
    Key(K),
    /// Another key is selected.
    Moved,
    Nothing,
}

/// Which key is selected. It is the same one after the device is turned.
#[derive(Clone, Copy)]
pub struct Keypad<K> {
    pub at: K,
}

impl<K: Copy + PartialEq + 'static> Pad<K> {
    fn layout(&self, is_portrait: bool) -> &Layout<K> {
        if is_portrait { &self.tall } else { &self.wide }
    }

    /// What is written on a key, for who does not see the picture.
    pub fn face(&self, key: K) -> &'static str {
        self.wide.find(key).map_or("", |(_, _, cap)| cap.face)
    }

    pub fn has(&self, key: K) -> bool {
        self.wide.find(key).is_some()
    }

    /// How tall it is, with the line over it.
    pub fn height(&self, is_portrait: bool) -> i32 {
        self.layout(is_portrait).rows.len() as i32 * ROW + 1
    }
}

impl<K: Copy + PartialEq + 'static> Layout<K> {
    /// The keys of a row, each with the column where it starts.
    fn row(&self, row: usize) -> impl Iterator<Item = (i32, &'static Cap<K>)> + Clone + use<K> {
        let caps = self.rows.get(row).copied().unwrap_or_default();
        caps.iter().scan(0, |next, cap| {
            let at = *next;
            *next += i32::from(cap.width);
            Some((at, cap))
        })
    }

    fn find(&self, key: K) -> Option<(usize, i32, &'static Cap<K>)> {
        (0..self.rows.len()).find_map(|row| {
            let (at, cap) = self.row(row).find(|(_, cap)| cap.key == key)?;
            Some((row, at, cap))
        })
    }

    /// Goes round at the edges, unless the key stays down.
    fn go(&self, from: K, key: Key, goes_round: bool, look: &dyn Fn(K) -> Look) -> Option<K> {
        let is_there = |cap: &Cap<K>| look(cap.key) != Look::Away;
        let (row, at, cap) = self.find(from)?;
        // Twice the middle, so that it is a whole number.
        let middle = |at: i32, cap: &Cap<K>| 2 * at + i32::from(cap.width);
        if matches!(key, Key::Left | Key::Right) {
            let others = self.row(row).filter(|(_, other)| is_there(other) && other.key != from);
            let (before, after) = (others.clone().filter(|other| other.0 < at), others.filter(|other| other.0 > at));
            let next = if key == Key::Right {
                after.clone().next().or_else(|| before.clone().next().filter(|_| goes_round))
            } else {
                before.last().or_else(|| after.last().filter(|_| goes_round))
            };
            return next.map(|(_, cap)| cap.key);
        }
        let count = self.rows.len();
        let rows = (1..count).map(|step| match key {
            Key::Up if step <= row => Some(row - step),
            Key::Down if row + step < count => Some(row + step),
            Key::Up => goes_round.then_some(row + count - step),
            _ => goes_round.then(|| row + step - count),
        });
        let from = middle(at, cap);
        rows.map_while(|row| row).find_map(|row| {
            let caps = self.row(row).filter(|(_, cap)| is_there(cap));
            // The one right over or under it, or else the nearest.
            let far = |(at, cap): &(i32, &Cap<K>)| {
                let far = (middle(*at, cap) - from).abs();
                ((far - i32::from(cap.width)).max(0), far)
            };
            caps.min_by_key(far).map(|(_, cap)| cap.key)
        })
    }
}

impl<K: Copy + PartialEq + 'static> Keypad<K> {
    pub const fn new(at: K) -> Self {
        Self { at }
    }

    pub fn touch(&mut self, pad: &Pad<K>, turn: Turn, touch: Touch, look: &dyn Fn(K) -> Look) -> Pressed<K> {
        let (key, goes_round) = match touch {
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) => return Pressed::Key(self.at),
            Touch::Press(key) => (key, true),
            Touch::Repeat(key) => (key, false),
            _ => return Pressed::Nothing,
        };
        match pad.layout(turn == Turn::Portrait).go(self.at, key, goes_round, look) {
            Some(next) => {
                self.at = next;
                Pressed::Moved
            }
            None => Pressed::Nothing,
        }
    }

    /// Draws it at the foot of the canvas, and gives the room over it.
    pub fn draw(&self, canvas: &mut Canvas<'_>, pad: &Pad<K>, look: &dyn Fn(K) -> Look) -> Area {
        let layout = pad.layout(canvas.is_portrait());
        let mut room = canvas.area();
        let place = room.take_bottom(pad.height(canvas.is_portrait()));
        canvas.rule(place.y);
        let width = place.width / i32::from(layout.columns);
        let left = place.x + (place.width - width * i32::from(layout.columns)) / 2;
        for (row, y) in (0..layout.rows.len()).zip((place.y + 1..).step_by(ROW as usize)) {
            for (at, cap) in layout.row(row) {
                let area = Area::new(left + at * width, y, i32::from(cap.width) * width, ROW);
                let face = match look(cap.key) {
                    Look::Plain => cap.face,
                    Look::Says(face) => face,
                    Look::Away => "·",
                };
                write(canvas, face, area.x + area.width / 2, y + 2, Align::Center, Weight::Regular);
                if cap.key == self.at {
                    canvas.select(area);
                }
            }
        }
        room
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two rows of four, and a wide one under them.
    const PAD: Pad<u8> = Pad { wide: LAYOUT, tall: LAYOUT };
    const LAYOUT: Layout<u8> = Layout {
        columns: 4,
        rows: &[
            &[Cap::new(1, "1"), Cap::new(2, "2"), Cap::new(3, "3"), Cap::new(4, "4")],
            &[Cap::new(5, "5"), Cap::new(6, "6"), Cap::new(7, "7"), Cap::new(8, "8")],
            &[Cap::new(9, "9"), Cap::wide(10, "10", 3)],
        ],
    };

    fn go(from: u8, touch: Touch, away: &[u8]) -> u8 {
        let mut keypad = Keypad::new(from);
        let look = |key: u8| if away.contains(&key) { Look::Away } else { Look::Plain };
        keypad.touch(&PAD, Turn::Landscape, touch, &look);
        keypad.at
    }

    #[test]
    fn a_press_goes_round_and_a_held_key_stops_at_the_edge() {
        use Touch::{Press, Repeat};
        for (from, key, press, held) in [
            (4, Key::Right, 1, 4),
            (1, Key::Left, 4, 1),
            (2, Key::Up, 10, 2),
            (10, Key::Down, 3, 10),
            (10, Key::Up, 7, 7),
            (5, Key::Down, 9, 9),
            (9, Key::Right, 10, 10),
        ] {
            assert_eq!([go(from, Press(key), &[]), go(from, Repeat(key), &[])], [press, held], "{from} {key:?}");
        }
    }

    #[test]
    fn the_selection_goes_over_what_is_away() {
        let away = [2, 3, 5, 6, 7, 8];
        assert_eq!(go(1, Touch::Press(Key::Right), &away), 4);
        assert_eq!(go(1, Touch::Press(Key::Down), &away), 9);
        assert_eq!(go(4, Touch::Press(Key::Down), &away), 10);
        assert_eq!(go(10, Touch::Press(Key::Up), &[5, 6, 7, 8]), 3);
        // The nearest one that is there.
        assert_eq!(go(8, Touch::Press(Key::Up), &[4]), 3);
    }
}
