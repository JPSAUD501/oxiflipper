// SPDX-License-Identifier: GPL-3.0-only

//! A level, and the files that Momentum's Geometry Flip has for them. Each line is a thing: `2,8,0` is a spike in column
//! 8, on the ground, and `b,10,0,15` a platform of 15 blocks. Whatever a line has that is not that, it reads as Momentum
//! does.

use oxiflipper_kit::{Files, Trouble};

/// What Momentum's app has room for. It leaves out what comes after them.
pub const MOST: usize = 2_000;
/// The longest platform.
const LONGEST: i32 = 100;
/// How many columns are left after the last thing.
const REST: i32 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Block,
    SpikeUp,
    SpikeDown,
    SpikeLeft,
    SpikeRight,
    /// Whoever goes through it is a ship.
    ToShip,
    ToCube,
    /// The ship falls up.
    FallUp,
    FallDown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Thing {
    pub kind: Kind,
    pub x: u16,
    /// From the ground up.
    pub y: u8,
    /// How many of them are side by side.
    pub length: u8,
}

pub struct Level {
    /// Those in one column are in the order of the file.
    things: [Thing; MOST],
    count: usize,
    /// The file has more than there is room for.
    pub is_cut: bool,
    /// The column where it ends.
    pub end: i32,
}

/// The line that is being read. It keeps no text, so a line is as long as it likes.
#[derive(Default)]
struct Reader {
    /// The first letter, which says what it is.
    kind: Option<u8>,
    commas: usize,
    /// The column, the height and the length.
    numbers: [Number; 3],
    /// A zero ends the text of a line in C.
    is_over: bool,
}

/// A number as C reads it: spaces, a sign, and digits up to the first thing that is not one.
#[derive(Clone, Copy, Default)]
struct Number {
    place: Place,
    is_negative: bool,
    value: i32,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Before,
    Digits,
    After,
}

impl Number {
    fn read(&mut self, letter: u8) {
        match (self.place, letter) {
            (Place::Before, b' ') => {}
            (Place::Before, b'-' | b'+') => (self.place, self.is_negative) = (Place::Digits, letter == b'-'),
            (Place::Before | Place::Digits, b'0'..=b'9') => {
                self.place = Place::Digits;
                self.value = self.value.saturating_mul(10).saturating_add(i32::from(letter - b'0'));
            }
            _ => self.place = Place::After,
        }
    }

    const fn value(self) -> i32 {
        if self.is_negative { -self.value } else { self.value }
    }
}

impl Reader {
    fn read(&mut self, letter: u8) {
        match letter {
            _ if self.is_over => {}
            b'\r' => {}
            0 => self.is_over = true,
            _ => {
                let is_first = self.kind.is_none();
                self.kind.get_or_insert(letter);
                if letter == b',' && self.commas < self.numbers.len() {
                    self.commas += 1;
                } else if !is_first && self.commas > 0 {
                    self.numbers[self.commas - 1].read(letter);
                }
            }
        }
    }

    /// What the line says, and the last column that it counts for the end of the level.
    fn thing(&self) -> Option<(Kind, i32, i32, i32, i32)> {
        if self.commas < 2 {
            return None;
        }
        let [x, y, length] = self.numbers.map(Number::value);
        let length = if self.commas == 3 { length.clamp(1, LONGEST) } else { 1 };
        let kind = match self.kind? {
            b'b' => return Some((Kind::Block, x, y, length, x.saturating_add(length - 1))),
            // "w" is called a wall, but Momentum lays it down like the other, and its own example counts on that.
            b'w' => return Some((Kind::Block, x, y, length, x)),
            b'1' => Kind::Block,
            b'2' => Kind::SpikeUp,
            b'3' => Kind::SpikeDown,
            b'4' => Kind::SpikeLeft,
            b'5' => Kind::SpikeRight,
            b'6' => Kind::ToShip,
            b'7' => Kind::ToCube,
            b'8' => Kind::FallUp,
            b'9' => Kind::FallDown,
            _ => return None,
        };
        Some((kind, x, y, 1, x))
    }
}

impl Level {
    pub const fn empty() -> Self {
        let nothing = Thing { kind: Kind::Block, x: 0, y: 0, length: 0 };
        Self { things: [nothing; MOST], count: 0, is_cut: false, end: 0 }
    }

    pub fn things(&self) -> &[Thing] {
        &self.things[..self.count]
    }

    /// Takes the place of what was here. On the way out of an error there is nothing in it.
    pub fn load(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Trouble> {
        self.clear();
        let (mut reader, mut from) = (Reader::default(), 0);
        while !self.is_cut {
            let mut piece = [0; 256];
            let count = files.read(name, from, &mut piece).inspect_err(|_| self.clear())?;
            if count == 0 {
                break;
            }
            from += count as u32;
            self.read(&mut reader, &piece[..count]);
        }
        self.finish(&reader);
        Ok(())
    }

    pub fn load_text(&mut self, text: &str) {
        self.clear();
        let mut reader = Reader::default();
        self.read(&mut reader, text.as_bytes());
        self.finish(&reader);
    }

    const fn clear(&mut self) {
        (self.count, self.is_cut, self.end) = (0, false, 0);
    }

    fn read(&mut self, reader: &mut Reader, text: &[u8]) {
        for letter in text {
            if *letter == b'\n' {
                self.add(&core::mem::take(reader));
            } else {
                reader.read(*letter);
            }
        }
    }

    fn finish(&mut self, reader: &Reader) {
        self.add(reader);
        self.end = self.end.saturating_add(REST);
    }

    fn add(&mut self, reader: &Reader) {
        let Some((kind, x, y, length, last)) = reader.thing() else { return };
        if self.count == MOST {
            self.is_cut = true;
            return;
        }
        self.end = self.end.max(last);
        // One that is under the ground or before the start is never there.
        let (Ok(x), Ok(y)) = (u16::try_from(x), u8::try_from(y)) else { return };
        let at = self.things().partition_point(|thing| thing.x <= x);
        let from_here = &mut self.things[at..=self.count];
        from_here.rotate_right(1);
        from_here[0] = Thing { kind, x, y, length: length as u8 };
        self.count += 1;
    }
}

#[cfg(test)]
mod tests {
    use std::string::String;

    use super::*;

    impl Thing {
        fn as_recorded(&self) -> String {
            format!("{} {} {} {}", self.kind as u8 + 1, self.x, self.y, self.length)
        }
    }

    #[test]
    fn a_level_is_what_momentum_reads_in_it() {
        for case in oxiflipper_golden::open("apps/geometry").cases() {
            let text = String::from_utf8(case.quoted("text")).expect("plain text");
            let mut level = Level::empty();
            level.load_text(&text);
            // Ours are in the order of the columns.
            let mut things: Vec<&str> = case.get("things").split(", ").collect();
            things.sort_by_key(|thing| thing.split(' ').nth(1).and_then(|x| x.parse::<u16>().ok()));
            let ours: Vec<String> = level.things().iter().map(Thing::as_recorded).collect();
            assert_eq!(ours, things, "{}", case.name());
            assert_eq!(level.end.to_string(), case.get("end"), "{}", case.name());
        }
    }
}
