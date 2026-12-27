// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Files, Trouble};

/// The card gives whole pieces of this size, so what begins and ends with one is read once.
const PIECE: u32 = 512;

/// A part of a large file, read before it is needed. It only goes forward: to find a place that is behind, the card
/// follows the whole file from its start, so [`Ahead::go_to`] is for what a person asks, and never for playing.
///
/// `ROOM` is a multiple of 512.
pub struct Ahead<const ROOM: usize> {
    bytes: [u8; ROOM],
    first: usize,
    count: usize,
    /// Where in the file the next piece comes from.
    next: u32,
    /// Where the file is over for this app, which may be before its last byte.
    end: u32,
}

impl<const ROOM: usize> Ahead<ROOM> {
    pub const fn new(from: u32, end: u32) -> Self {
        Self { bytes: [0; ROOM], first: 0, count: 0, next: from, end }
    }

    /// Goes on with another file.
    pub fn open(&mut self, from: u32, end: u32) {
        self.end = end;
        self.go_to(from);
    }

    pub fn go_to(&mut self, from: u32) {
        (self.first, self.count, self.next) = (0, 0, from);
    }

    /// Where in the file [`Ahead::take`] goes on.
    pub fn at(&self) -> u32 {
        self.next - self.count as u32
    }

    pub fn is_over(&self) -> bool {
        self.count == 0 && self.next >= self.end
    }

    /// Whether there is room for enough to be worth a call of the card.
    pub fn is_hungry(&self) -> bool {
        self.next < self.end && ROOM - self.count >= ROOM / 2
    }

    /// Asks the card for one piece more, as large as there is room for.
    pub fn read(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Trouble> {
        if self.count == 0 {
            // The place in the buffer goes with the place in the file, so that later pieces are whole ones.
            self.first = (self.next % PIECE) as usize;
        }
        let start = (self.first + self.count) % ROOM;
        let room = (ROOM - self.count).min(ROOM - start);
        let mut length = u32::try_from(room).unwrap_or(u32::MAX).min(self.end.saturating_sub(self.next));
        let past = (self.next + length) % PIECE;
        if length > past && self.next + length < self.end {
            length -= past;
        }
        if length == 0 {
            return Ok(());
        }
        let count = files.read(name, self.next, &mut self.bytes[start..start + length as usize])?;
        if count == 0 {
            // The file is shorter than it says.
            self.end = self.next;
        }
        self.count += count;
        self.next += count as u32;
        Ok(())
    }

    /// Fills `into`, from the card when what is here is not enough, and says how much there was. Fewer is the end.
    pub fn take(&mut self, files: &mut dyn Files, name: &str, into: &mut [u8]) -> Result<usize, Trouble> {
        let mut taken = 0;
        while taken < into.len() {
            if self.count == 0 {
                if self.is_over() {
                    break;
                }
                self.read(files, name)?;
                continue;
            }
            let length = self.count.min(ROOM - self.first).min(into.len() - taken);
            into[taken..taken + length].copy_from_slice(&self.bytes[self.first..self.first + length]);
            self.first = (self.first + length) % ROOM;
            self.count -= length;
            taken += length;
        }
        Ok(taken)
    }

    /// Goes on without this many bytes. The card is not asked for those that are not here yet.
    pub fn skip(&mut self, bytes: u32) {
        let here = self.count.min(bytes as usize);
        self.first = (self.first + here) % ROOM;
        self.count -= here;
        if self.count == 0 {
            self.next = self.next.saturating_add(bytes - here as u32).min(self.end);
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::vec::Vec;

    use oxiflipper_kit::{Entry, Over, Space};

    use super::*;

    /// A card with one file, that writes down where it was asked to read.
    struct One {
        bytes: Vec<u8>,
        reads: Vec<(u32, usize)>,
    }

    impl Files for One {
        fn read(&mut self, _: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
            self.reads.push((from, into.len()));
            let rest = self.bytes.get(from as usize..).unwrap_or(&[]);
            let count = rest.len().min(into.len());
            into[..count].copy_from_slice(&rest[..count]);
            Ok(count)
        }
        fn list(&mut self, _: &str, _: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
            Err(Trouble::Gone)
        }
        fn save(&mut self, _: &str, _: Over, _: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble> {
            Err(Trouble::Gone)
        }
        fn size(&mut self, _: &str) -> Result<u32, Trouble> {
            Err(Trouble::Gone)
        }
        fn write(&mut self, _: &str, _: u32, _: &[u8]) -> Result<usize, Trouble> {
            Err(Trouble::Gone)
        }
        fn add(&mut self, _: &str, _: &[u8]) -> Result<(), Trouble> {
            Err(Trouble::Gone)
        }
        fn lengthen(&mut self, _: &str, _: u32) -> Result<u32, Trouble> {
            Err(Trouble::Gone)
        }
        fn replace(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
            Err(Trouble::Gone)
        }
        fn rename(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
            Err(Trouble::Gone)
        }
        fn delete(&mut self, _: &str) -> Result<(), Trouble> {
            Err(Trouble::Gone)
        }
        fn shorten(&mut self, _: &str, _: u32) -> Result<(), Trouble> {
            Err(Trouble::Gone)
        }
        fn make_folder(&mut self, _: &str) -> Result<(), Trouble> {
            Err(Trouble::Gone)
        }
        fn space(&mut self) -> Result<Space, Trouble> {
            Err(Trouble::Gone)
        }
    }

    /// Whatever is taken, read ahead or left out, the bytes are those of the file, and the card only goes forward.
    #[test]
    fn a_file_comes_whole_and_in_order() {
        let bytes: Vec<u8> = (0..20_000_u32).map(|place| (place * 7 + place / 256) as u8).collect();
        let mut files = One { bytes: bytes.clone(), reads: Vec::new() };
        let (start, end) = (44, 19_001);
        let mut ahead = Ahead::<2048>::new(start, end);
        let mut at = start as usize;
        for step in 0.. {
            let mut into = [0; 700];
            let length = [1, 700, 512, 333, 64][step % 5];
            let count = ahead.take(&mut files, "", &mut into[..length]).expect("the card is there");
            assert_eq!(into[..count], bytes[at..at + count]);
            at += count;
            if count < length {
                break;
            }
            if step % 3 == 0 && ahead.is_hungry() {
                ahead.read(&mut files, "").expect("the card is there");
            }
            if step % 7 == 6 {
                let skipped = [100, 3_000][step % 2];
                ahead.skip(skipped);
                at = (at + skipped as usize).min(end as usize);
            }
            assert_eq!(ahead.at() as usize, at);
        }
        assert_eq!(at, end as usize);
        assert!(ahead.is_over());
        let mut last = 0;
        for (from, length) in files.reads {
            assert!(from >= last && from + length as u32 <= end);
            last = from + length as u32;
        }
    }
}
