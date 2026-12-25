// SPDX-License-Identifier: GPL-3.0-only

use crate::code::{Code, Line};
use crate::{Card, Protocol};

/// The last bits of a signal, whoever sent them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Register<Words: ?Sized> {
    /// How many bits came since the last card or the last trouble, up to 255.
    fresh: u8,
    /// The newest bit is the lowest one of the first word.
    words: Words,
}

impl<const COUNT: usize> Register<[u32; COUNT]> {
    pub const EMPTY: Self = Self { fresh: 0, words: [0; COUNT] };
}

impl Register<[u32]> {
    /// Forgets all bits, so that no code is made of two that have something missing between them.
    pub fn clear(&mut self) {
        self.words.fill(0);
        self.fresh = 0;
    }

    pub fn push(&mut self, bit: bool) {
        let mut carry = u32::from(bit);
        for word in &mut self.words {
            (*word, carry) = (*word << 1 | carry, *word >> 31);
        }
        self.fresh = self.fresh.saturating_add(1);
    }

    /// Bits that start this far from the end.
    fn get(&self, back: usize, count: usize) -> u32 {
        let low = back - count;
        let part = |index: usize| self.words.get(index).copied().unwrap_or(0);
        let both = u64::from(part(low / 32 + 1)) << 32 | u64::from(part(low / 32));
        (both >> (low % 32)) as u32 & (u32::MAX >> (32 - count))
    }

    fn get_long(&self, back: usize, count: usize) -> u64 {
        match count {
            ..=32 => self.get(back, count).into(),
            _ => u64::from(self.get(back, 32)) << (count - 32) | u64::from(self.get(back - 32, count - 32)),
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
        // Bits that are split are heard as zeros, and here they are ones.
        let turn = if matches!(shape.line, Line::Biphase { split: true, .. }) { u64::MAX } else { 0 };
        let start = (shape.start ^ turn) & (u64::MAX >> (64 - count));
        if self.fresh < shape.round || self.get_long(round + again + behind, count) != start {
            return None;
        }
        if again > 0 && self.get_long(again + behind, again) != shape.start >> (count - again) {
            return None;
        }
        let mut code = Code::EMPTY;
        for from in (0..round).step_by(32) {
            code.set(from, 32, (self.get(round + again + behind - from, 32) ^ turn as u32).into());
        }
        let card = Card::open(protocol, &code)?;
        self.fresh = 0;
        Some(card)
    }

    /// Takes in as many of the same bit, and gives the card that is over with one of them. The protocols are in their
    /// order.
    pub fn hear(&mut self, bit: bool, count: u32, protocols: &[Protocol]) -> Option<Card> {
        (0..count).fold(None, |found, _| {
            self.push(bit);
            let now = protocols.iter().find_map(|protocol| self.find(*protocol, 0));
            first(found, now)
        })
    }

    pub fn fresh(&self) -> u8 {
        self.fresh
    }

    /// Another register heard a card and has had only this many bits since.
    pub fn limit(&mut self, fresh: u8) {
        self.fresh = self.fresh.min(fresh);
    }
}

/// Of two cards that were heard in the same pulse, the one that comes first in the order of the protocols.
pub(crate) fn first(one: Option<Card>, other: Option<Card>) -> Option<Card> {
    match (one, other) {
        (Some(one), Some(other)) => Some(if other.protocol() < one.protocol() { other } else { one }),
        (one, other) => one.or(other),
    }
}
