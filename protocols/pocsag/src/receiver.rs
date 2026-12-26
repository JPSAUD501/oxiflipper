// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Decoder, Level, Pulse};

use crate::word::{Content, IDLE, SYNC, corrected, is_sync};
use crate::{Call, Function, Heard, Speed};

/// Hears the pages in what comes out of [`Debounce`](oxiflipper_subghz::Debounce) or of a recording, at any speed.
///
/// A page is given once the next one, an idle word or the end of the signal says that it is over. Whoever listens calls
/// `silence` as for the other protocols, after [`SILENCE`](oxiflipper_subghz::SILENCE), but there seldom is any: a radio
/// that tells two frequencies apart hears noise when nobody sends, and that ends a page as well.
#[derive(Clone, Debug)]
pub struct Receiver {
    state: State,
    speed: Speed,
    level: Option<Level>,
    /// The last 32.
    bits: u32,
    /// How many of them belong to the word that comes, or to the start of the signal.
    count: u8,
    page: Option<Heard>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// Nothing is there, or the ones and zeros by turns with which a signal begins.
    Start,
    /// The first word of a batch may be over with any bit.
    Sync,
    /// In a batch, before the word with this number. After the last one comes the next batch.
    Word(u8),
}

/// So many bits by turns are the start of a signal, as in the app. The standard sends 576.
const START: u8 = 24;
const WORDS: u8 = 16;

impl Speed {
    /// Two words. More equal bits in a row are only in a page of nothing but `(`.
    const MOST_EQUAL: u32 = 64;

    /// How many bits it lasts, when it is at most a quarter of a bit away from that. Of a signal that is as fast as it
    /// should be, the app takes less, by a different measure for each speed.
    fn bits_in(self, pulse: Pulse) -> Option<u32> {
        const BIT: u32 = 1_000_000;
        // At the slowest, so many last 125 ms. A longer pulse would not fit in the numbers below.
        if pulse.length() > 130_000 {
            return None;
        }
        let length = pulse.length() * self.bits_per_second();
        let bits = (length + BIT / 2) / BIT;
        ((1..=Self::MOST_EQUAL).contains(&bits) && length.abs_diff(bits * BIT) <= BIT / 4).then_some(bits)
    }
}

impl Default for Receiver {
    fn default() -> Self {
        Self::new()
    }
}

impl Receiver {
    pub const fn new() -> Self {
        Self { state: State::Start, speed: Speed::Baud1200, level: None, bits: 0, count: 0, page: None }
    }

    /// The signal is over, and with it the page that it did not finish.
    fn end(&mut self) -> Option<Heard> {
        self.state = State::Start;
        self.count = 0;
        let mut page = self.page.take()?;
        page.cut();
        Some(page)
    }

    /// The higher of the two frequencies is a zero, and the radio gives it as high.
    fn push(&mut self, level: Level) {
        self.bits = self.bits << 1 | u32::from(level == Level::Low);
    }

    fn start(&mut self, pulse: Pulse) {
        // No pulse is one bit at two speeds.
        let Some(speed) = Speed::ALL.into_iter().find(|speed| speed.bits_in(pulse) == Some(1)) else {
            self.count = 0;
            return;
        };
        if speed != self.speed {
            self.speed = speed;
            self.count = 0;
        }
        self.push(pulse.level());
        self.count += 1;
        if self.count == START {
            self.state = State::Sync;
        }
    }

    /// Takes one bit, and gives the page that it ends.
    fn bit(&mut self, level: Level) -> Option<Heard> {
        self.push(level);
        match self.state {
            State::Start => None,
            State::Sync => {
                if is_sync(self.bits) {
                    self.state = State::Word(0);
                    self.count = 0;
                }
                None
            }
            State::Word(at) => {
                self.count += 1;
                if self.count < 32 {
                    return None;
                }
                self.count = 0;
                self.word(at)
            }
        }
    }

    fn word(&mut self, at: u8) -> Option<Heard> {
        if self.bits == SYNC || (at == WORDS && is_sync(self.bits)) {
            self.state = State::Word(0);
            return None;
        }
        if at == WORDS {
            // No batch follows. Another signal may, without a pause between them.
            let page = self.end();
            self.state = State::Sync;
            return page;
        }
        self.state = State::Word(at + 1);
        let word = corrected(self.bits);
        let is_content = word.unwrap_or(self.bits) >> 31 == 1;
        match (word, &mut self.page) {
            (Some(IDLE), page) => page.take(),
            (Some(word), page) if !is_content => {
                // The last three bits of an address are not sent. They are where in the batch it comes.
                let address = word >> 13 << 3 | u32::from(at / 2);
                let function = Function::ALL[(word >> 11 & 3) as usize];
                page.replace(Heard::start(Call { speed: self.speed, address, function, is_cut: false }))
            }
            // A damaged word may have been no content. One too many hurts less than a rest of the page out of step.
            (word, Some(page)) => {
                page.add(Content::new(word.unwrap_or(self.bits) >> 11, word.is_none()));
                None
            }
            // Nobody heard who it is for.
            (_, None) => None,
        }
    }
}

impl Decoder for Receiver {
    type Found = Heard;

    fn feed(&mut self, pulse: Pulse) -> Option<Heard> {
        let is_next = self.level.replace(pulse.level()) != Some(pulse.level());
        if is_next
            && self.state != State::Start
            && let Some(bits) = self.speed.bits_in(pulse)
        {
            // Two words can end within one pulse. Only 32 zeros in a row could end a second page there, and they would
            // be an address that no pager has.
            return (0..bits).fold(None, |page, _| page.or(self.bit(pulse.level())));
        }
        let page = if is_next && self.state == State::Start { None } else { self.end() };
        self.start(pulse);
        page
    }

    fn silence(&mut self) -> Option<Heard> {
        self.level = None;
        self.end()
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}
