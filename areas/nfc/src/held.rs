// SPDX-License-Identifier: GPL-3.0-only

//! The memory of the card in hand, and what a reader and the device said to each other. The screens never see it: they ask
//! for the part that they show.

use core::fmt::Write as _;

use oxiflipper_design::{Line, Text};
use oxiflipper_known_cards::{Money, calypso};
use oxiflipper_nfc::blocks::{CardA, CardB};
use oxiflipper_nfc::{Cycles, Frame, a, b};
use oxiflipper_slix::Slix;
use oxiflipper_type4::Rest;
use oxiflipper_ui::{Language, Stays};

use crate::work::LogWindow;

/// How much of a DESFire or of a FeliCa there is room for. What a larger one has besides is missing, and the screens say so.
pub(crate) const ROOM: usize = 2880;
/// The longest message of a Type 4 Tag that there is room for.
pub(crate) const MESSAGE: usize = 2560;
/// Of a tag of ISO 15693, with a byte about each of its blocks.
pub(crate) const BLOCKS: usize = 2560;

/// What a work leaves for the next one.
#[derive(Default, Stays)]
pub struct Held {
    pub(crate) dump: Dump,
    pub(crate) log: Log,
    /// The pages of the other tag that the last copy left as they were.
    pub(crate) stayed: Stayed,
    /// The card has something that its file did not get, because the SD card was in the way.
    pub(crate) is_unkept: bool,
    /// The file of the card that the screens have, once it has one.
    path: Option<Line>,
    /// A command of the cable has the rest of the memory.
    is_lent: bool,
}

impl Held {
    /// The next card is that of a command. That of the screens has a file, or a command does not begin.
    pub(crate) fn lend(&mut self) {
        if !self.is_lent {
            *self = Self { path: self.path.take(), is_lent: true, ..Self::default() };
        }
    }

    /// The screens want their card again. It says whether there was one, which has to be opened once more then.
    pub(crate) fn give_back(&mut self) -> bool {
        let has_gone = self.is_lent && self.path.is_some();
        if self.is_lent {
            *self = Self::default();
        }
        has_gone
    }

    /// This file goes. It says whether it was that of the card in hand.
    pub(crate) fn leaves(&mut self, path: &str) -> bool {
        self.path.take_if(|own| own.as_str() == path).is_some()
    }

    pub(crate) fn is_empty(&self) -> bool {
        matches!(self.dump, Dump::Nothing)
    }

    /// The card in hand is this file now, or none.
    pub(crate) fn is_in(&mut self, path: Option<&Line>) {
        if !self.is_lent {
            self.path = path.cloned();
        }
    }
}

/// A card, as it was read, opened or made.
#[derive(Default, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is one of it, in a place with room for the largest")]
pub(crate) enum Dump {
    #[default]
    Nothing,
    A(a::Identity),
    Blocks(CardA),
    B(b::Identity),
    BlocksB(CardB),
    /// A card of type A that says only its balance.
    TMoney {
        card: CardA,
        balance: Money,
    },
    /// A card of type B, with the records that it has for transport.
    Calypso {
        card: CardB,
        memory: calypso::Memory,
    },
    Ultralight(oxiflipper_ultralight::Card),
    Type4 {
        rest: Rest,
        memory: [u8; MESSAGE],
    },
    Desfire {
        card: CardA,
        used: usize,
        memory: [u8; ROOM],
    },
    Bank {
        card: CardA,
        data: oxiflipper_emv::Card,
    },
    St25tb(oxiflipper_st25tb::Memory),
    Felica(oxiflipper_felica::Card<[u8; ROOM]>),
    V {
        card: oxiflipper_iso15693::Card<[u8; BLOCKS]>,
        slix: Option<Slix>,
    },
}

impl Dump {
    /// The number of the card.
    pub fn uid(&self) -> &[u8] {
        match self {
            Self::Nothing => &[],
            Self::A(card) => card.uid.bytes(),
            Self::Blocks(card) | Self::TMoney { card, .. } | Self::Desfire { card, .. } | Self::Bank { card, .. } => {
                card.identity.uid.bytes()
            }
            Self::B(card) | Self::BlocksB(CardB(card)) | Self::Calypso { card: CardB(card), .. } => &card.uid,
            Self::Ultralight(card) => card.identity.uid.bytes(),
            Self::Type4 { rest, .. } => rest.identity.uid.bytes(),
            Self::St25tb(card) => &card.identity.uid,
            Self::Felica(card) => &card.identity.idm,
            Self::V { card, .. } => &card.uid,
        }
    }

    pub fn identity(&self) -> Option<a::Identity> {
        match self {
            Self::A(identity) => Some(*identity),
            Self::Blocks(card) | Self::TMoney { card, .. } | Self::Desfire { card, .. } | Self::Bank { card, .. } => {
                Some(card.identity)
            }
            Self::Ultralight(card) => Some(card.identity),
            Self::Type4 { rest, .. } => Some(rest.identity),
            _ => None,
        }
    }
}

/// Pages next to each other, a few times.
#[derive(Clone, Copy, Default, Stays)]
pub(crate) struct Stayed {
    spans: [(u16, u16); Self::MOST],
    pub count: usize,
}

impl Stayed {
    const MOST: usize = 16;

    pub fn of(pages: impl Iterator<Item = u16>) -> Self {
        let mut stayed = Self::default();
        let mut spans: usize = 0;
        for page in pages {
            stayed.count += 1;
            match spans.checked_sub(1).map(|last| &mut stayed.spans[last]) {
                Some((_, last)) if *last + 1 == page => *last = page,
                _ if spans < Self::MOST => {
                    stayed.spans[spans] = (page, page);
                    spans += 1;
                }
                _ => {}
            }
        }
        stayed
    }

    pub fn spans(&self) -> impl Iterator<Item = (u16, u16)> {
        self.spans.into_iter().filter(|(_, last)| *last > 0)
    }

    /// Whether every page is in one of the spans.
    pub fn is_whole(&self) -> bool {
        self.spans().map(|(first, last)| usize::from(last - first) + 1).sum::<usize>() == self.count
    }
}

/// Who said something.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Side {
    Reader,
    Card,
}

/// The last frames between a reader and the device, in a ring. The oldest go when there is no more room.
///
/// A frame is a byte with its side and how much of it is here, the time since the one before in tenths of a millisecond,
/// and the bytes.
#[derive(Clone, Stays)]
pub(crate) struct Log {
    bytes: [u8; Self::ROOM],
    start: usize,
    used: usize,
    /// The frames that are here.
    pub count: u16,
    /// All that there were, also those that went.
    pub total: u32,
}

impl Default for Log {
    fn default() -> Self {
        Self { bytes: [0; Self::ROOM], start: 0, used: 0, count: 0, total: 0 }
    }
}

impl Log {
    const ROOM: usize = 1500;
    /// Of each frame. The rest of a long one is not here, and its line says so.
    const LONGEST: usize = 40;
    const MOST: u16 = 200;
    const HEAD: usize = 3;
    /// The bits of the first byte.
    const FROM_CARD: u8 = 0x80;
    const IS_CUT: u8 = 0x40;

    fn at(&self, offset: usize) -> u8 {
        self.bytes[(self.start + offset) % Self::ROOM]
    }

    fn put(&mut self, bytes: &[u8]) {
        let mut at = (self.start + self.used) % Self::ROOM;
        for byte in bytes {
            self.bytes[at] = *byte;
            at = if at + 1 == Self::ROOM { 0 } else { at + 1 };
        }
        self.used += bytes.len();
    }

    /// Takes over a piece of a log that somebody else writes to, from this byte on, and says where the next one starts. The
    /// pieces belong together when `total` was the same at each of them.
    pub fn take_over(&mut self, other: &Self, at: usize) -> Option<usize> {
        /// Nothing interrupts the copy of one, not even the card, which has 86 µs for its answer.
        const PIECE: usize = 64;
        let end = Self::ROOM.min(at + PIECE);
        self.bytes[at..end].copy_from_slice(&other.bytes[at..end]);
        (self.start, self.used, self.count, self.total) = (other.start, other.used, other.count, other.total);
        (end < Self::ROOM).then_some(end)
    }

    pub fn push(&mut self, side: Side, since: Tenths, frame: &Frame) {
        let bytes = frame.bytes();
        self.push_start(side, since, bytes, bytes.len());
    }

    pub fn push_kept(&mut self, side: Side, since: Tenths, kept: &Kept) {
        self.push_start(side, since, &kept.bytes[..kept.length.min(Self::LONGEST)], kept.length);
    }

    /// A frame of which the start is there, and how long all of it is.
    fn push_start(&mut self, side: Side, since: Tenths, bytes: &[u8], length: usize) {
        let kept = bytes.len().min(Self::LONGEST);
        while self.used + Self::HEAD + kept > Self::ROOM || self.count == Self::MOST {
            let length = Self::HEAD + usize::from(self.at(0) & 0x3F);
            (self.start, self.used) = ((self.start + length) % Self::ROOM, self.used - length);
            self.count -= 1;
        }
        let side = if side == Side::Card { Self::FROM_CARD } else { 0 };
        let cut = if kept < length { Self::IS_CUT } else { 0 };
        let [high, low] = since.0.to_be_bytes();
        self.put(&[side | cut | kept as u8, high, low]);
        self.put(&bytes[..kept]);
        self.count += 1;
        self.total += 1;
    }

    /// Each line of it, as [`Page`](oxiflipper_design::Page) shows it and a file has it.
    pub fn lines(&self, language: Language) -> impl Iterator<Item = Text<144>> {
        let mut at = 0;
        core::iter::from_fn(move || {
            if at >= self.used {
                return None;
            }
            let first = self.at(at);
            let length = usize::from(first & 0x3F);
            let since = u16::from_be_bytes([self.at(at + 1), self.at(at + 2)]);
            let side = if first & Self::FROM_CARD != 0 { 'C' } else { 'R' };
            let point = if language == Language::Portuguese { ',' } else { '.' };
            let mut line = Text::from_format(format_args!("{side} {}{point}{} ms", since / 10, since % 10));
            for byte in 0..length {
                // It has room for the longest.
                let _ = write!(line, " {:02X}", self.at(at + Self::HEAD + byte));
            }
            if first & Self::IS_CUT != 0 {
                line.push('…');
            }
            line.push('\n');
            at += Self::HEAD + length;
            Some(line)
        })
    }

    /// The whole lines around this byte of the text. One beyond its end is the end.
    pub fn window(&self, from: u32, language: Language) -> LogWindow {
        /// Of what comes before the byte, so that a step back is still in it. It is more than a line.
        const BEFORE: u32 = 200;
        let total: u32 = self.lines(language).map(|line| line.as_str().len() as u32).sum();
        let start = from.saturating_sub(BEFORE).min(total.saturating_sub(LogWindow::ROOM as u32));
        let mut window = LogWindow { frames: self.total, before: 0, after: 0, text: Text::default() };
        let mut length = 0;
        for line in self.lines(language) {
            let line = line.as_str();
            if window.before < start {
                window.before += line.len() as u32;
            } else if length + line.len() <= LogWindow::ROOM {
                line.chars().for_each(|letter| {
                    window.text.push(letter);
                });
                length += line.len();
            } else {
                break;
            }
        }
        window.after = total - window.before - length as u32;
        window
    }
}

/// As much of a frame as a [`Log`] has of it, for whoever cannot write it down yet.
pub(crate) struct Kept {
    bytes: [u8; Log::LONGEST],
    /// Of the whole frame.
    length: usize,
}

impl Kept {
    pub const NONE: Self = Self { bytes: [0; Log::LONGEST], length: 0 };

    pub fn keep(&mut self, frame: &Frame) {
        let bytes = frame.bytes();
        self.length = bytes.len();
        let start = bytes.len().min(Log::LONGEST);
        self.bytes[..start].copy_from_slice(&bytes[..start]);
    }
}

/// Tenths of a millisecond.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) struct Tenths(pub u16);

impl Tenths {
    pub fn of_milliseconds(milliseconds: u64) -> Self {
        Self(u16::try_from(milliseconds.saturating_mul(10)).unwrap_or(u16::MAX))
    }

    pub fn of(cycles: Cycles) -> Self {
        Self((cycles.0 / (Cycles::millis(1).0 / 10)) as u16)
    }
}
