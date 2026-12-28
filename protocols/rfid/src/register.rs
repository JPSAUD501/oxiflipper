// SPDX-License-Identifier: GPL-3.0-only

use crate::code::{Code, Line};
use crate::{Card, Protocol};

/// The last bits of a signal, whoever sent them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Register<Words: ?Sized> {
    /// How many of them count, up to 255. A card takes those that it was made of, and trouble takes all.
    fresh: u8,
    /// The newest bit is the lowest one of the first word.
    words: Words,
}

impl<const COUNT: usize> Register<[u32; COUNT]> {
    pub const EMPTY: Self = Self { fresh: 0, words: [0; COUNT] };
}

impl Register<[u32; 2]> {
    /// As if these bits had come twice.
    pub const fn twice(bits: u32) -> Self {
        Self { fresh: 64, words: [bits; 2] }
    }
}

impl Register<[u32]> {
    /// Forgets all bits, so that no code is made of two that have something missing between them. This happens at almost
    /// every pulse of a card that is not for this register, so it has to cost nothing.
    pub fn clear(&mut self) {
        self.fresh = 0;
    }

    pub fn push(&mut self, bit: bool) {
        let mut carry = u32::from(bit);
        for word in &mut self.words {
            (*word, carry) = (*word << 1 | carry, *word >> 31);
        }
        self.fresh = self.fresh.saturating_add(1);
    }

    /// The newest bits, up to 64 of them, with the newest one lowest.
    pub fn last(&self, count: usize) -> Option<u64> {
        let high = if count > 32 { u64::from(self.get(count, count - 32)) << 32 } else { 0 };
        (usize::from(self.fresh) >= count).then(|| high | u64::from(self.get(count.min(32), count.min(32))))
    }

    /// The last 32 bits, when the 32 before them were the same.
    pub fn again(&self) -> Option<u32> {
        self.last(64).filter(|bits| bits >> 32 == bits & 0xFFFF_FFFF).map(|bits| bits as u32)
    }

    /// Bits that start this far from the end.
    fn get(&self, back: usize, count: usize) -> u32 {
        let low = back - count;
        let part = |index: usize| self.words.get(index).copied().unwrap_or(0);
        let (word, shift) = (low / 32, low as u32 % 32);
        (part(word) >> shift | part(word + 1).checked_shl(32 - shift).unwrap_or(0)) & (u32::MAX >> (32 - count))
    }

    /// Whether these bits are there, this far from the end. Almost always the first ones say that they are not.
    fn has(&self, back: usize, bits: u64, count: usize) -> bool {
        match count {
            ..=32 => self.get(back, count) == bits as u32,
            _ => {
                let rest = count - 32;
                self.get(back, 32) == (bits >> rest) as u32
                    && self.get(back - 32, rest) == bits as u32 & (u32::MAX >> (32 - rest))
            }
        }
    }

    /// The card of this protocol whose round is over with the newest bit. `behind` are bits that came after it.
    ///
    /// No bit is part of two cards, so that one that is heard twice was sent twice. Upstream is stricter: it forgets
    /// everything with each card, also the start of the next round that it had already heard, and so misses most second
    /// rounds.
    pub fn find(&mut self, protocol: Protocol, behind: usize) -> Option<Card> {
        let shape = protocol.shape();
        let (round, count, again) = (usize::from(shape.round), shape.start_bits.into(), usize::from(shape.again));
        let whole = round + again + behind;
        if usize::from(self.fresh) < whole {
            return None;
        }
        // Bits that are split are heard as zeros, and here they are ones.
        let turn = if matches!(shape.line, Line::Biphase { split: true, .. }) { u64::MAX } else { 0 };
        let start = (shape.start ^ turn) & (u64::MAX >> (64 - count));
        if !self.has(whole, start, count) {
            return None;
        }
        if again > 0 && !self.has(again + behind, start >> (count - again), again) {
            return None;
        }
        let mut code = Code::EMPTY;
        for from in (0..round).step_by(32) {
            code.set(from, 32, (self.get(whole - from, 32) ^ turn as u32).into());
        }
        let card = Card::open(protocol, &code)?;
        // The next round may have started with the bits that came again.
        self.fresh = shape.again;
        Some(card)
    }

    /// Takes in as many of the same bit, and gives the card that is over with one of them. The protocols are in their
    /// order.
    pub fn hear(&mut self, bit: bool, count: u32, protocols: &[Protocol]) -> Option<Card> {
        let mut found = None;
        for _ in 0..count {
            self.push(bit);
            for protocol in protocols {
                if let Some(card) = self.find(*protocol, 0) {
                    take_first(&mut found, Some(card));
                    break;
                }
            }
        }
        found
    }

    pub fn fresh(&self) -> u8 {
        self.fresh
    }

    /// Another register heard a card and has had only this many bits since.
    pub fn limit(&mut self, fresh: u8) {
        self.fresh = self.fresh.min(fresh);
    }
}

/// Of the cards that were heard in the same pulse, keeps the one that comes first in the order of the protocols.
pub(crate) fn take_first(found: &mut Option<Card>, other: Option<Card>) {
    if let Some(other) = other
        && found.as_ref().is_none_or(|found| other.protocol() < found.protocol())
    {
        *found = Some(other);
    }
}
