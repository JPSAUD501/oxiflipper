// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

/// Keeps account of a ring of `SIZE` bytes that DMA fills round and round, whether anybody reads or not.
///
/// The interrupts tell what happened: [`round`](Self::round), [`wrong`](Self::wrong) and [`quiet`](Self::quiet). The reader
/// asks for the [`next`](Self::next) thing, copies the bytes, and says that it [`took`](Self::took) them. `left` is what
/// the DMA says: how many bytes fit before it starts over.
///
/// The places are counted from the first byte that ever came, and go round after 4 GB.
#[derive(Debug)]
pub struct Ear<const SIZE: usize> {
    /// How many bytes came in the rounds that are over.
    rounds: u32,
    read: u32,
    marks: [(u32, Wrong); MARKS],
    marked: usize,
    /// Nothing followed the byte before this place for a while. Only the last one is kept.
    quiet: Option<u32>,
}

/// What a reader finds, in the order in which it was on the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// At these places of the ring.
    Bytes(Range<usize>),
    /// The reader came too late for this many bytes.
    Late(u32),
    /// A byte is missing here, and this is why.
    Wrong(Wrong),
    /// The line went quiet here. A reader that comes after several of these hears only the last one.
    Quiet,
}

/// Why a byte is not among the others. DMA never gets a damaged one: see docs/architecture/hardware.md. On a line so fast
/// that others follow before the interrupt runs, those come first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    Parity,
    /// There was no stop bit. The other side speaks at another speed, or holds the line down.
    Frame,
    Noise,
    /// The port had no place for a byte, because nobody took the one before.
    Missed,
}

/// How many places can be wrong at once. After that the line is no good anyway, and the first ones say it.
const MARKS: usize = 8;

impl<const SIZE: usize> Ear<SIZE> {
    const CHECK: () = assert!(SIZE.is_power_of_two() && SIZE <= 1 << 15, "the places have to go round with the ring");

    pub const fn new() -> Self {
        let () = Self::CHECK;
        Self { rounds: 0, read: 0, marks: [(0, Wrong::Parity); MARKS], marked: 0, quiet: None }
    }

    /// The DMA started over.
    pub const fn round(&mut self) {
        self.rounds = self.rounds.wrapping_add(SIZE as u32);
    }

    pub fn wrong(&mut self, what: Wrong, left: usize) {
        let place = self.place(left);
        if let Some(mark) = self.marks.get_mut(self.marked) {
            *mark = (place, what);
            self.marked += 1;
        }
    }

    pub const fn quiet(&mut self, left: usize) {
        self.quiet = Some(self.place(left));
    }

    /// Where the next byte goes.
    const fn place(&self, left: usize) -> u32 {
        self.rounds.wrapping_add((SIZE - left) as u32)
    }

    /// How many bytes came that nobody read.
    const fn come(&self, left: usize) -> u32 {
        self.place(left).wrapping_sub(self.read)
    }

    pub fn next(&mut self, left: usize) -> Option<Heard> {
        let come = self.come(left);
        if come > SIZE as u32 {
            // Half of the ring, so that the next ones do not run over these again at once.
            let late = come - SIZE as u32 / 2;
            self.go_on(late);
            return Some(Heard::Late(late));
        }
        let mut count = come;
        if self.marked > 0 {
            let (place, what) = self.marks[0];
            let until = self.until(place);
            if until == 0 {
                self.marks.rotate_left(1);
                self.marked -= 1;
                return Some(Heard::Wrong(what));
            }
            count = count.min(until);
        }
        if let Some(place) = self.quiet {
            let until = self.until(place);
            if until == 0 {
                self.quiet = None;
                return Some(Heard::Quiet);
            }
            count = count.min(until);
        }
        if count == 0 {
            return None;
        }
        let from = self.read as usize % SIZE;
        Some(Heard::Bytes(from..(from + count as usize).min(SIZE)))
    }

    /// Whether [`next`](Self::next) has something.
    pub const fn has_more(&self, left: usize) -> bool {
        self.come(left) > 0 || self.marked > 0 || self.quiet.is_some()
    }

    /// Whether there is no reason to gather more before somebody is told: the line went quiet, something went wrong on
    /// it, or half of the ring is full.
    pub const fn is_due(&self, left: usize) -> bool {
        self.quiet.is_some() || self.marked > 0 || self.come(left) >= SIZE as u32 / 2
    }

    /// The reader has a copy of these many. It is no good when the DMA ran over them meanwhile, and then the next thing to
    /// hear is that it was late.
    #[must_use]
    pub fn took(&mut self, count: usize, left: usize) -> bool {
        let is_good = self.come(left) <= SIZE as u32;
        if is_good {
            self.go_on(count as u32);
        }
        is_good
    }

    /// How many bytes there are before this place. One that was passed is as good as here.
    fn until(&self, place: u32) -> u32 {
        let until = place.wrapping_sub(self.read);
        if until > u32::MAX / 2 { 0 } else { until }
    }

    fn go_on(&mut self, count: u32) {
        self.read = self.read.wrapping_add(count);
    }
}

impl<const SIZE: usize> Default for Ear<SIZE> {
    fn default() -> Self {
        Self::new()
    }
}
