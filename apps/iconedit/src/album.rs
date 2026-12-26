// SPDX-License-Identifier: GPL-3.0-only

//! The picture with all of its frames.

use core::ops::RangeInclusive;

/// For the frames, for what was there before the last change, and for reading a file beside them. A PNG may point back
/// 32 KB, so with this a small picture is always read. 128 by 64 takes 1 KB a frame.
const POOL: usize = 40 * 1024;

/// A person makes at most 128 by 64, and a file may have more, for as long as its frames fit.
pub const LONGEST_SIDE: u16 = 1024;

/// Frames in a second.
pub const RATES: RangeInclusive<u8> = 1..=15;
pub const FIRST_RATE: u8 = 4;

/// A column and a row, from 0.
pub type Dot = (i32, i32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    pub width: u16,
    pub height: u16,
}

impl Size {
    /// Of the picture that is there as the app opens.
    pub const FIRST: Self = Self { width: 10, height: 10 };

    /// The bytes of a row, which begins with a whole one.
    pub const fn row(self) -> usize {
        self.width.div_ceil(8) as usize
    }

    pub const fn bytes(self) -> usize {
        self.row() * self.height as usize
    }

    /// Whether there is room for this many frames and one for the undo, beside an empty picture of the first size.
    pub const fn fits(self, count: usize) -> bool {
        (count + 1) * self.bytes() + 2 * Self::FIRST.bytes() <= POOL
    }

    pub const fn has(self, (x, y): Dot) -> bool {
        x >= 0 && y >= 0 && x < self.width as i32 && y < self.height as i32
    }
}

/// One frame, as the Flipper's own icons are: row by row, the lowest bit on the left, and 1 is dark. The bits after the
/// end of a row are 0.
#[derive(Clone, Copy)]
pub struct Bitmap<'a> {
    pub size: Size,
    pub bytes: &'a [u8],
}

impl Bitmap<'_> {
    /// Outside of it is light.
    pub fn is_dark(&self, (x, y): Dot) -> bool {
        self.size.has((x, y)) && self.bytes[y as usize * self.size.row() + x as usize / 8] & (1 << (x % 8)) != 0
    }
}

/// Clears what is after the end of each row.
pub fn trim(size: Size, bytes: &mut [u8]) {
    let used = size.width % 8;
    if used != 0 {
        bytes.chunks_exact_mut(size.row()).for_each(|row| row[size.row() - 1] &= (1 << used) - 1);
    }
}

pub struct Album {
    /// The frames one after the other, and then room for one more, which belongs to `undo`.
    pool: [u8; POOL],
    size: Size,
    count: u16,
    open: u16,
    pub rate: u8,
    undo: Option<Undo>,
}

/// What takes back the last change. Doing it gives the one that brings it back. The frame that it needs is the one
/// after the last.
#[derive(Clone, Copy)]
enum Undo {
    Change { at: u16 },
    Insert { at: u16 },
    Remove { at: u16 },
    Carry { from: u16, to: u16 },
}

impl Default for Album {
    fn default() -> Self {
        Self { pool: [0; POOL], size: Size::FIRST, count: 1, open: 0, rate: FIRST_RATE, undo: None }
    }
}

impl Album {
    /// An empty picture in the place of all there is.
    pub fn clear(&mut self, size: Size) {
        self.pool[..size.bytes()].fill(0);
        (self.size, self.count, self.open, self.rate, self.undo) = (size, 1, 0, FIRST_RATE, None);
    }

    pub const fn size(&self) -> Size {
        self.size
    }

    pub const fn count(&self) -> u16 {
        self.count
    }

    pub const fn open(&self) -> u16 {
        self.open
    }

    pub const fn can_undo(&self) -> bool {
        self.undo.is_some()
    }

    /// Where the frame at this place starts.
    const fn start(&self, at: u16) -> usize {
        at as usize * self.size.bytes()
    }

    pub fn frame(&self, at: u16) -> Bitmap<'_> {
        Bitmap { size: self.size, bytes: &self.pool[self.start(at)..self.start(at + 1)] }
    }

    pub fn current(&self) -> Bitmap<'_> {
        self.frame(self.open)
    }

    pub fn go_to(&mut self, at: u16) {
        self.open = at.min(self.count - 1);
    }

    /// Keeps the open frame as it is now, for the undo of all that is drawn until the next call.
    pub fn keep(&mut self) {
        self.copy_after_last();
        self.undo = Some(Undo::Change { at: self.open });
    }

    /// The open frame, to where the undo has its own.
    fn copy_after_last(&mut self) {
        let (open, after) = (self.start(self.open)..self.start(self.open + 1), self.start(self.count));
        self.pool.copy_within(open, after);
    }

    pub fn set(&mut self, dot: Dot, is_dark: bool) {
        if self.size.has(dot) {
            let (x, y) = (dot.0 as usize, dot.1 as usize);
            let byte = &mut self.pool[self.open as usize * self.size.bytes() + y * self.size.row() + x / 8];
            *byte = *byte & !(1 << (x % 8)) | u8::from(is_dark) << (x % 8);
        }
    }

    /// Whether another frame fits, and one more for the undo.
    pub const fn has_room(&self) -> bool {
        self.count < u16::MAX - 2 && self.start(self.count + 2) <= POOL
    }

    /// Puts a copy of the open frame after it, or an empty one, and goes there. There has to be room.
    pub fn add(&mut self, is_copy: bool) {
        if is_copy {
            self.copy_after_last();
        } else {
            let new = self.start(self.count);
            self.pool[new..new + self.size.bytes()].fill(0);
        }
        self.insert(self.open + 1);
        self.undo = Some(Undo::Remove { at: self.open });
    }

    /// Deletes the open frame. The only one stays.
    pub fn delete(&mut self) {
        if self.count > 1 {
            let at = self.open;
            self.remove(at);
            self.undo = Some(Undo::Insert { at });
        }
    }

    /// Takes the open frame to this place, and stays on it.
    pub fn carry(&mut self, to: u16) {
        let (from, bytes) = (self.open, self.size.bytes());
        let frames = self.start(from.min(to))..self.start(from.max(to) + 1);
        if from < to {
            self.pool[frames].rotate_left(bytes);
        } else {
            self.pool[frames].rotate_right(bytes);
        }
        self.open = to;
    }

    /// The person is done with it: the open frame came from this place, in one step or in many.
    pub fn carried(&mut self, from: u16) {
        self.undo = Some(Undo::Carry { from: self.open, to: from });
    }

    /// Takes the last change back, or makes it again.
    pub fn undo(&mut self) {
        let Some(undo) = self.undo else { return };
        self.undo = Some(match undo {
            Undo::Change { at } => {
                let (start, bytes) = (self.start(at), self.size.bytes());
                let (frames, before) = self.pool.split_at_mut(self.count as usize * bytes);
                frames[start..start + bytes].swap_with_slice(&mut before[..bytes]);
                self.open = at;
                undo
            }
            Undo::Insert { at } => {
                self.insert(at);
                Undo::Remove { at }
            }
            Undo::Remove { at } => {
                self.remove(at);
                Undo::Insert { at }
            }
            Undo::Carry { from, to } => {
                self.open = from;
                self.carry(to);
                Undo::Carry { from: to, to: from }
            }
        });
    }

    /// The frame after the last goes to this place.
    fn insert(&mut self, at: u16) {
        let frames = self.start(at)..self.start(self.count + 1);
        self.pool[frames].rotate_right(self.size.bytes());
        (self.count, self.open) = (self.count + 1, at);
    }

    /// The frame at this place becomes the one after the last.
    fn remove(&mut self, at: u16) {
        let frames = self.start(at)..self.start(self.count);
        self.pool[frames].rotate_left(self.size.bytes());
        self.count -= 1;
        self.open = at.min(self.count - 1);
    }

    /// Where a file is read to, with all there is still in its place.
    pub fn free(&mut self) -> &mut [u8] {
        let used = self.start(self.count + 1);
        &mut self.pool[used..]
    }

    /// Takes the frames that are at the start of [`Album::free`], where there was room for one more after them.
    pub fn take(&mut self, size: Size, count: u16, rate: u8) {
        let from = self.start(self.count + 1);
        self.pool.copy_within(from..from + size.bytes() * count as usize, 0);
        (self.size, self.count, self.open, self.rate, self.undo) = (size, count, 0, rate, None);
    }
}
