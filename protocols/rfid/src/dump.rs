// SPDX-License-Identifier: GPL-3.0-only

//! What is written on a blank, block by block, as its chip says it. A question changes nothing on a chip.
//!
//! Upstream only names the commands for it (`lib/lfrfid/tools/t5577.h`, `lib/lfrfid/tools/em4305.h`), so all of this
//! rests on the data sheets, and no chip was asked yet.

use oxiflipper_signal::Pulse;

use crate::Card;
use crate::code::{Code, Line};
use crate::decoder::Bits;
use crate::em4305;
use crate::t5577::{Image, Page, is_for_same};

/// What a T5577 said when it was asked for a block.
///
/// It says the 32 bits again and again, and nothing marks the first one. So where a block begins is known only from what
/// else is known of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    Exact(u32),
    /// This, when the card begins where every writer begins it. Another beginning would be heard the same way.
    Likely(u32),
    /// These bits in this order, but it may begin with any of them.
    Turned(u32),
    /// 32 zeros or 32 ones: in this card's way to send, one looks as the other.
    Alike,
}

/// Hears the blocks of a T5577 without a password. One that has a password goes on with its card, and nothing is heard.
#[derive(Clone, Debug)]
pub struct TBlocks {
    line: Line,
    image: Image,
    /// What the chip sends by itself, and how many bits that is.
    code: Code,
    round: u8,
    bits: Bits,
    first: [Option<u32>; Page::First.blocks() as usize],
    second: [Option<u32>; Page::Second.blocks() as usize],
}

impl TBlocks {
    /// `card` is what the chip sends by itself. None for a card that no reader hears, for those that mark where their
    /// code starts, and for those in whose way to send nobody knows which bit is a one.
    pub fn new(card: &Card) -> Option<Self> {
        let (image, shape) = (card.t5577()?, card.protocol().shape());
        let is_clear = !matches!(shape.line, Line::Psk | Line::Direct { .. });
        (is_clear && !image.has_mark()).then(|| Self {
            line: shape.line,
            image,
            code: card.corrected().code(),
            round: card.round(),
            bits: Bits::new(shape.line),
            first: [None; _],
            second: [None; _],
        })
    }

    /// All that is worth asking for. Block 0 of the second page is that of the first.
    pub fn questions() -> impl Iterator<Item = (Page, u8)> {
        let of = |page: Page, from: u8| (from..page.blocks()).map(move |at| (page, at));
        of(Page::First, 0).chain(of(Page::Second, 1))
    }

    /// The next pulses come after [`ask_for`](crate::t5577::ask_for) this block.
    pub fn begin(&mut self, page: Page, at: u8) {
        self.bits = Bits::new(self.line);
        if let Some(block) = self.heard(page, at) {
            *block = None;
        }
    }

    /// Whether the chip has said this block, which is the one that it was asked for.
    pub fn feed(&mut self, page: Page, at: u8, pulse: Pulse) -> bool {
        let Some(said) = self.bits.feed(pulse, |register| register.again()) else { return false };
        // Bits that are split are heard as zeros, and here they are ones.
        let turn = if matches!(self.line, Line::Biphase { split: true, .. }) { u32::MAX } else { 0 };
        if let Some(block) = self.heard(page, at) {
            *block = Some(said ^ turn);
        }
        true
    }

    /// None while it was not heard. That is also so for a block of the same bits on a card that sends with waves of two
    /// lengths, because then nothing changes that could be counted.
    pub fn block(&self, page: Page, at: u8) -> Option<Said> {
        let heard = match page {
            Page::First => self.first.get(usize::from(at)).copied()?,
            Page::Second => self.second.get(usize::from(at)).copied()?,
        }?;
        let known = match (page, at) {
            (Page::First, 0) => self.config(heard),
            (Page::First, at) => match only(self.starts().map(|start| self.sent(start, at))) {
                Some(sent) => sent,
                None if self.starts().next() == Some(0) => return self.sent(0, at).map(Said::Likely),
                None => None,
            },
            // It starts with the class and the maker by which ISO 15963 numbers chips. Copies of the chip may have others.
            (Page::Second, 1) => only((0..32).map(|turn| heard.rotate_left(turn)).filter(|bits| bits >> 16 == 0xE015)),
            (Page::Second, _) => None,
        };
        let is_same = heard == heard.rotate_left(1);
        Some(match known {
            Some(block) => Said::Exact(block),
            None if is_same && matches!(self.line, Line::Manchester { .. }) => Said::Alike,
            None if is_same => Said::Exact(heard),
            None => Said::Turned(heard),
        })
    }

    fn heard(&mut self, page: Page, at: u8) -> Option<&mut Option<u32>> {
        match page {
            Page::First => self.first.get_mut(usize::from(at)),
            Page::Second => self.second.get_mut(usize::from(at)),
        }
    }

    /// The first block says how the card sends, and that is known.
    fn config(&self, heard: u32) -> Option<u32> {
        let ours = *self.image.blocks().first()?;
        let turns = (0..32).map(|turn| heard.rotate_left(turn));
        turns.clone().find(|bits| *bits == ours).or_else(|| only(turns.filter(|bits| is_for_same(*bits, ours))))
    }

    /// With which bits of the card block 1 can begin. The blocks come one after the other in it, so few places are left
    /// where all of them fit, but a bit further fits too when no block changes by that.
    fn starts(&self) -> impl Iterator<Item = u8> {
        let count = self.image.blocks().len() as u8;
        let fits = move |start: u8| {
            (1..count).all(|at| {
                let (Some(Some(heard)), Some(sent)) = (self.first.get(usize::from(at)), self.sent(start, at)) else {
                    return false;
                };
                let is_same = |bits: u32| bits == 0 || bits == u32::MAX;
                is_same(*heard) && is_same(sent) || (0..32).any(|turn| heard.rotate_left(turn) == sent)
            })
        };
        (0..self.round).filter(move |start| fits(*start))
    }

    /// What the card sends in the place of this block. None for one that it does not send.
    fn sent(&self, start: u8, at: u8) -> Option<u32> {
        (usize::from(at) < self.image.blocks().len()).then(|| {
            let from = usize::from(start) + 32 * (usize::from(at) - 1);
            let bit = |at: usize| u32::from(self.code.is_set((from + at) % usize::from(self.round)));
            (0..32).fold(0, |bits, at| bits << 1 | bit(at))
        })
    }
}

/// The one that there is, when there is no other.
fn only<T: PartialEq>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let one = all.next()?;
    all.all(|other| other == one).then_some(one)
}

/// Hears the words of an EM4305 or an EM4205. It says each one once, with marks and parities, so what is heard is exact.
#[derive(Clone, Debug)]
pub struct EmWords {
    line: Line,
    bits: Bits,
}

impl EmWords {
    /// `card` is what the chip sends by itself. None for a card that the chip does not send.
    pub fn new(card: &Card) -> Option<Self> {
        let line = card.protocol().shape().line;
        card.em4305().map(|_| Self { line, bits: Bits::new(line) })
    }

    /// All that it can be asked for.
    pub fn questions() -> impl Iterator<Item = u8> {
        (0..em4305::WORDS).filter(|at| em4305::ask_for(*at).is_some())
    }

    /// The next pulses come after [`ask_for`](em4305::ask_for) a word.
    pub fn begin(&mut self) {
        self.bits = Bits::new(self.line);
    }

    /// The word, once the chip has said it. A chip that wants its password first says none.
    pub fn feed(&mut self, pulse: Pulse) -> Option<u32> {
        self.bits.feed(pulse, em4305::answered)
    }
}
