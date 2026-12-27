// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use crate::frame::LONGEST_FRAME;
use crate::{Card, Chosen, Cycles, Frame, Reaction, Reply, Tag, Told, a};

/// What the answers and the starts of their questions have together, with [`OF_EACH`] for each of them.
const ROOM: usize = 1024;
/// How long the start of the question is, and how many bits the answer has.
const OF_EACH: usize = 3;
/// In the number of bits: the parity comes after the answer.
const OWN_PARITY: u16 = 1 << 15;

/// When FeliCa and ISO15693 cards start to answer. These are the moments that our own cards of both take.
const AFTER_F: Cycles = Cycles(4096);
const AFTER_V: Cycles = Cycles(4320);

/// Who a card says it is, before a reader asks it anything of its own. There is none of type B, because the chip of the
/// Flipper cannot be one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Front {
    /// It lets itself be chosen, wakes and sleeps as the standard wants. The radio does that, and then says so with
    /// [`Card::chosen`]. It cannot with a number of ten bytes: the card is told every question then.
    A(a::Identity),
    /// The radio answers the search for this system, and then says so in the same way. From then on all that a reader says
    /// is for the card, also the next search.
    F {
        /// As it goes over the air, with the high byte first.
        system: [u8; 2],
        /// The standard calls it IDm.
        number: [u8; 8],
        /// What it can do and how fast, which the standard calls PMm.
        abilities: [u8; 8],
    },
    /// Nothing happens by itself: the search for tags is a question as all others are.
    V,
}

/// A card whose answers are all there before anybody asks.
///
/// A reader waits for less than a tenth of a millisecond in type A, and for a third of one in ISO15693. So whoever has to
/// think first is too late, and gets the answers ready instead.
#[derive(Debug)]
pub struct Prepared {
    front: Front,
    side: Side,
}

#[derive(Debug)]
enum Side {
    A(a::Chip<Answers>),
    Other { answers: Answers, answer: Frame, after: Cycles, is_chosen: bool },
}

/// There is no room for one answer more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoRoom;

impl Prepared {
    /// One that only says who it is.
    pub const fn new(front: Front) -> Self {
        let (after, is_chosen) = match front {
            Front::A(identity) => return Self { front, side: Side::A(a::Chip::new(identity, Answers::new())) },
            Front::F { .. } => (AFTER_F, false),
            Front::V => (AFTER_V, true),
        };
        Self { front, side: Side::Other { answers: Answers::new(), answer: Frame::new(), after, is_chosen } }
    }

    pub const fn front(&self) -> Front {
        self.front
    }

    /// From now on this is the answer to every frame that starts with these bytes, just as it is, so it needs its
    /// checksum. The longest start that fits counts, and nothing at all is the start of every frame. With none the card is
    /// silent there again.
    pub fn prepare(&mut self, start: &[u8], answer: Option<&Frame>) -> Result<(), NoRoom> {
        let answers = match &mut self.side {
            Side::A(chip) => chip.tag_mut(),
            Side::Other { answers, .. } => answers,
        };
        answers.put(start, answer)
    }

    /// Whether what a reader says now is for the answers, and not for whoever finds the card.
    pub fn is_chosen(&self) -> bool {
        match &self.side {
            Side::A(chip) => chip.is_chosen(),
            Side::Other { is_chosen, .. } => *is_chosen,
        }
    }
}

impl Card for Prepared {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        match &mut self.side {
            Side::A(chip) => {
                chip.tag_mut().look_up(frame);
                chip.heard(frame)
            }
            Side::Other { is_chosen: false, .. } => Reply::Silence,
            Side::Other { answers, answer, after, .. } => {
                answers.look_up(frame);
                match answers.write(answer) {
                    true => Reply::Send { frame: answer, after: *after, is_last: false },
                    false => Reply::Silence,
                }
            }
        }
    }

    fn chosen(&mut self) {
        match &mut self.side {
            Side::A(chip) => chip.chosen(),
            Side::Other { is_chosen, .. } => *is_chosen = true,
        }
    }

    fn field_lost(&mut self) {
        match &mut self.side {
            Side::A(chip) => chip.field_lost(),
            Side::Other { is_chosen, .. } => *is_chosen = matches!(self.front, Front::V),
        }
    }
}

/// One after the other: the start of the question, and then the answer.
#[derive(Debug)]
struct Answers {
    bytes: [u8; ROOM],
    length: usize,
    /// The one to the frame that is there now.
    next: Option<usize>,
}

struct Answer<'a> {
    start: &'a [u8],
    bits: usize,
    bytes: &'a [u8],
    /// A bit for each byte, when it is not the odd one everywhere.
    parity: &'a [u8],
}

impl<'a> Answer<'a> {
    /// The first one of these.
    fn first(all: &'a [u8]) -> Option<Self> {
        let (&[start, low, high], rest) = all.split_first_chunk::<OF_EACH>()?;
        let count = u16::from_le_bytes([low, high]);
        let bits = usize::from(count & !OWN_PARITY);
        let (start, rest) = rest.split_at_checked(start.into())?;
        let (bytes, rest) = rest.split_at_checked(bits.div_ceil(8))?;
        let parity = rest.get(..if count & OWN_PARITY != 0 { bytes.len().div_ceil(8) } else { 0 })?;
        Some(Self { start, bits, bytes, parity })
    }

    const fn length(&self) -> usize {
        OF_EACH + self.start.len() + self.bytes.len() + self.parity.len()
    }
}

impl Answers {
    const fn new() -> Self {
        Self { bytes: [0; ROOM], length: 0, next: None }
    }

    fn all(&self) -> impl Iterator<Item = (usize, Answer<'_>)> {
        let mut at = 0;
        core::iter::from_fn(move || {
            let answer = Answer::first(self.bytes.get(at..self.length)?)?;
            let start = at;
            at += answer.length();
            Some((start, answer))
        })
    }

    fn put(&mut self, start: &[u8], answer: Option<&Frame>) -> Result<(), NoRoom> {
        let before = self.all().find(|(_, before)| before.start == start);
        let before: Range<usize> = before.map_or(0..0, |(at, before)| at..at + before.length());
        let has_own_parity = answer.is_some_and(Frame::has_own_parity);
        let needed = answer.map_or(0, |answer| {
            let bytes = answer.bytes().len();
            OF_EACH + start.len() + bytes + if has_own_parity { bytes.div_ceil(8) } else { 0 }
        });
        let is_sound = start.len() <= u8::MAX.into() && !answer.is_some_and(Frame::is_cut);
        if !is_sound || self.length - before.len() + needed > ROOM {
            return Err(NoRoom);
        }
        self.next = None;
        self.bytes.copy_within(before.end..self.length, before.start);
        self.length -= before.len();
        let Some(answer) = answer else { return Ok(()) };
        let [low, high] = (answer.bits() as u16 | if has_own_parity { OWN_PARITY } else { 0 }).to_le_bytes();
        let mut parity = [0; LONGEST_FRAME / 8];
        for at in (0..answer.bytes().len()).filter(|at| answer.parity(*at) == Some(true)) {
            parity[at / 8] |= 1 << (at % 8);
        }
        let parity = if has_own_parity { &parity[..answer.bytes().len().div_ceil(8)] } else { &[] };
        for part in [&[start.len() as u8, low, high], start, answer.bytes(), parity] {
            self.bytes[self.length..self.length + part.len()].copy_from_slice(part);
            self.length += part.len();
        }
        Ok(())
    }

    fn look_up(&mut self, frame: &Frame) {
        let fits = self.all().filter(|(_, answer)| frame.bytes().starts_with(answer.start));
        self.next = fits.max_by_key(|(_, answer)| answer.start.len()).map(|(at, _)| at);
    }

    /// Whether there is one.
    fn write(&self, into: &mut Frame) -> bool {
        into.clear();
        let Some(answer) = self.next.and_then(|at| Answer::first(self.bytes.get(at..self.length)?)) else {
            return false;
        };
        for (at, byte) in answer.bytes.iter().enumerate() {
            match answer.parity.get(at / 8) {
                _ if at * 8 + 8 > answer.bits => into.push_bits(*byte, (answer.bits % 8) as u8),
                Some(parity) => into.push_with_parity(*byte, parity >> (at % 8) & 1 != 0),
                None => into.push(*byte),
            }
        }
        true
    }
}

impl Tag for Answers {
    fn chosen(&mut self, _: Chosen) {}

    fn told(&mut self, _: Told<'_>, answer: &mut Frame) -> Reaction {
        match self.write(answer) {
            true => Reaction::Send { has_checksum: false, is_last: false },
            false => Reaction::Silence,
        }
    }
}
