// SPDX-License-Identifier: GPL-3.0-only

use crate::Moment;

/// Puts together what a reader of doors says on its two wires. Both are high, and each short fall is a bit: a zero on D0
/// and a one on D1. Nothing says where a code ends but the silence after it.
///
/// It goes by when each fall was, and not by when somebody tells it. So whoever tells it may be late.
#[derive(Clone, Debug)]
pub struct Wiegand {
    bits: u64,
    count: usize,
    /// Between a bit and the next one, in microseconds.
    gaps: [u16; MOST - 1],
    /// None while there is no code.
    last: Option<Moment>,
    unread: Option<Unread>,
}

/// What came, whatever it means.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bits {
    /// The last bit is the lowest.
    pub value: u64,
    pub count: u8,
}

/// Why something came and there is no code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unread {
    /// Bits are missing in the middle.
    Lost,
    /// Two spoke at once.
    Mixed,
    /// More bits than any code has.
    TooMany,
    /// No card and no keypad has this many.
    Length(u8),
}

const MOST: usize = 64;

impl Wiegand {
    /// A code is over after this many microseconds. It is upstream's limit, and a reader leaves at most 20 ms between two
    /// bits.
    pub const SILENCE: u64 = 25_000;
    /// A reader leaves at least 200 us between two bits, so two falls that are closer than this are not of the same one.
    const CLOSEST: u64 = 100;

    pub const fn new() -> Self {
        Self { bits: 0, count: 0, gaps: [0; _], last: None, unread: None }
    }

    /// One of the wires fell. Gives the code before this bit, if that one was over by then.
    pub fn fell(&mut self, is_one: bool, at: Moment) -> Option<Result<Bits, Unread>> {
        let before = self.quiet(at);
        let gap = self.last.replace(at).map(|last| at.since(last));
        if let Some(gap) = gap {
            if gap < Self::CLOSEST {
                self.unread.get_or_insert(Unread::Mixed);
            }
            if let Some(place) = self.gaps.get_mut(self.count - 1) {
                *place = gap as u16;
            }
        }
        if self.count == MOST {
            self.unread.get_or_insert(Unread::TooMany);
            return before;
        }
        self.bits = self.bits << 1 | u64::from(is_one);
        self.count += 1;
        before
    }

    /// Falls came until now that nobody saw, so what they belonged to is no code any more.
    pub fn missed(&mut self, now: Moment) {
        self.unread = Some(Unread::Lost);
        self.last = Some(now);
        self.count = self.count.max(1);
    }

    /// Asks whether a code is over by now. Every fall until now has to be told before.
    pub fn quiet(&mut self, now: Moment) -> Option<Result<Bits, Unread>> {
        if self.wait(now)? > 0 {
            return None;
        }
        let code = core::mem::take(self);
        Some(match (code.unread, code.count as u8) {
            (Some(unread), _) => Err(unread),
            (None, _) if code.is_of_two() => Err(Unread::Mixed),
            (None, _) if code.has_a_hole() => Err(Unread::Lost),
            (None, count) if is_known(count) => Ok(Bits { value: code.bits, count }),
            (None, count) => Err(Unread::Length(count)),
        })
    }

    /// In how many microseconds to ask again, while there is a code that is not over.
    pub const fn wait(&self, now: Moment) -> Option<u64> {
        match self.last {
            Some(last) => Some(Self::SILENCE.saturating_sub(now.since(last))),
            None => None,
        }
    }

    fn gaps(&self) -> &[u16] {
        self.gaps.get(..self.count.saturating_sub(1)).unwrap_or_default()
    }

    /// Whether two readers spoke at once, each at its own beat. Then a short gap and a long one take turns, and each comes
    /// back the same. When they are half a beat apart, only the length of the code can tell.
    fn is_of_two(&self) -> bool {
        let gaps = self.gaps();
        let takes_turns = |gaps: &&[u16]| {
            let &[first, other, next] = *gaps else { return false };
            let differ = |one: u16, two: u16, part: u16| one.abs_diff(two) > one.min(two) / part;
            !differ(first, next, 16) && differ(first, other, 4)
        };
        gaps.len() > 6 && gaps.windows(3).filter(takes_turns).count() * 2 > gaps.len()
    }

    /// Whether a reader that keeps its time left a few times longer than that between two bits. Then it said more, or it
    /// said two codes with a short silence between them. One that does not keep its time tells nothing by it.
    fn has_a_hole(&self) -> bool {
        let gaps = self.gaps();
        let Some(usual) = gaps.iter().min().copied().map(u32::from) else { return false };
        let is_usual = |gap: &&u16| u32::from(**gap) * 4 <= usual * 5;
        let is_long = |gap: &&u16| u32::from(**gap) * 4 >= usual * 7;
        let long = gaps.iter().filter(is_long).count();
        long > 0 && long * 8 <= gaps.len() && gaps.iter().filter(is_usual).count() + long == gaps.len()
    }
}

impl Default for Wiegand {
    fn default() -> Self {
        Self::new()
    }
}

/// A keypad has 4 or 8, and the shortest cards have 24. 25 is what is left of 26, which most cards have, when the first or
/// the last one is lost: no format has that many.
const fn is_known(count: u8) -> bool {
    matches!(count, 4 | 8 | 24 | 26..=64)
}
