// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use crate::frame::LONGEST_FRAME;
use crate::{Card, Checksum, Chosen, Cycles, Frame, Reaction, Reply, Tag, Told, a};

/// What the answers and the starts of their questions have together, with [`OF_EACH`] for each of them.
const ROOM: usize = 1216;
/// What of that only an answer for once may take, or a card with much to get ready could say nothing else.
const FOR_ONCE: usize = 64;
/// How long the start of the question is, and how many bits the answer has.
const OF_EACH: usize = 3;
/// In the number of bits: the parity comes after the answer.
const OWN_PARITY: u16 = 1 << 15;
/// The same: it goes out once, and before the one that stays.
const ONCE: u16 = 1 << 14;
/// How many of those there are at most. The next one takes the place of the oldest: a reader asks for what it wants again at
/// once, and every answer more takes time from the others.
const MOST_ONCE: usize = 4;
/// The start of none of the answers: what comes after it are the pages of a tag.
const PAGES: u8 = u8::MAX;
/// The same for [`Blocks`]: the number of the first one, how large each is, how long the start and the head are, and then
/// those and the memory.
const BLOCKS: u8 = PAGES - 1;
const OF_BLOCKS: usize = 4;
/// How a tag of type 2 is asked for four pages, and for some of them.
const READ: u8 = 0x30;
const FAST_READ: u8 = 0x3A;
/// How a card of ISO14443-4 asks for more time, with and without a number for the card, and how it says goodbye.
const WAIT: u8 = 0xF2;
const HAS_NUMBER: u8 = 0x08;
const END: u8 = 0xC2;

/// A reader is asked to wait again and again until an answer is there, and this is when it is asked. Each time takes so long
/// that nothing else notices it, and stays well under what a card may say that it needs.
const AGAIN: Cycles = Cycles::millis(20);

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

/// A memory that a reader asks for block by block. The last byte of its question is the number of one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Blocks<'a> {
    /// What is before the number.
    pub start: &'a [u8],
    /// The number of the first one that is here.
    pub first: u8,
    /// What the answer has before the block.
    pub head: &'a [u8],
    /// How many bytes each has.
    pub size: u8,
    pub memory: &'a [u8],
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
        let (checksum, after, is_chosen) = match front {
            Front::A(identity) => {
                return Self { front, side: Side::A(a::Chip::new(identity, Answers::new(Checksum::A))) };
            }
            Front::F { .. } => (Checksum::F, AFTER_F, false),
            Front::V => (Checksum::B, AFTER_V, true),
        };
        Self { front, side: Side::Other { answers: Answers::new(checksum), answer: Frame::new(), after, is_chosen } }
    }

    pub const fn front(&self) -> Front {
        self.front
    }

    /// From now on this is the answer to every frame that starts with these bytes, just as it is, so it needs its
    /// checksum. The longest start that fits counts, and nothing at all is the start of every frame. With none the card is
    /// silent there again.
    pub fn prepare(&mut self, start: &[u8], answer: Option<&Frame>) -> Result<(), NoRoom> {
        self.answers().put(start, answer, false)
    }

    /// The same for the next of these frames, before any other answer to it. After four of them the oldest goes.
    pub fn prepare_once(&mut self, start: &[u8], answer: &Frame) -> Result<(), NoRoom> {
        self.answers().put(start, Some(answer), true)
    }

    /// From now on a tag of type 2 with this memory answers whoever reads it. There is one memory, and it takes the room of
    /// answers.
    pub fn prepare_pages(&mut self, pages: &[u8]) -> Result<(), NoRoom> {
        self.answers().put_pages(pages)
    }

    /// From now on whoever asks for a block of this memory gets it, with the checksum.
    pub fn prepare_blocks(&mut self, blocks: Blocks<'_>) -> Result<(), NoRoom> {
        self.answers().put_blocks(blocks)
    }

    /// Whether the last question was for a memory that is ready.
    pub fn was_for_memory(&self) -> bool {
        let answers = match &self.side {
            Side::A(chip) => chip.tag(),
            Side::Other { answers, .. } => answers,
        };
        matches!(answers.next, Some(Next::Pages { .. } | Next::Block { .. }))
    }

    fn answers(&mut self) -> &mut Answers {
        match &mut self.side {
            Side::A(chip) => chip.tag_mut(),
            Side::Other { answers, .. } => answers,
        }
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
                match chip.heard(frame) {
                    Reply::Send { frame, after, is_last } if matches!(frame.bytes(), [first, ..] if first & !HAS_NUMBER == WAIT) => {
                        Reply::Send { frame, after: after.max(AGAIN), is_last }
                    }
                    reply => reply,
                }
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
    /// Of this kind of card.
    checksum: Checksum,
    bytes: [u8; ROOM],
    length: usize,
    /// The one to the frame that is there now.
    next: Option<Next>,
}

#[derive(Clone, Debug)]
enum Next {
    /// The answer that is here.
    At(Range<usize>),
    /// From this page on so many, of the memory that is here.
    Pages { memory: Range<usize>, first: usize, count: usize },
    /// This one of the blocks that begin here, without the number of the first.
    Block { at: usize, number: usize },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Said,
    Pages,
    Blocks,
}

struct Answer<'a> {
    kind: Kind,
    start: &'a [u8],
    is_once: bool,
    bits: usize,
    bytes: &'a [u8],
    /// A bit for each byte, when it is not the odd one everywhere.
    parity: &'a [u8],
}

/// The bytes before an answer, which are enough to go on to the next one.
struct Head {
    kind: Kind,
    /// How many bytes the start has, the answer, and its parity.
    start: usize,
    bits: usize,
    parity: usize,
    is_once: bool,
}

impl Head {
    fn of([start, low, high]: [u8; OF_EACH]) -> Self {
        let count = u16::from_le_bytes([low, high]);
        if start >= BLOCKS {
            let kind = if start == PAGES { Kind::Pages } else { Kind::Blocks };
            return Self { kind, start: 0, bits: usize::from(count) * 8, parity: 0, is_once: false };
        }
        let bits = usize::from(count & !(OWN_PARITY | ONCE));
        let parity = if count & OWN_PARITY != 0 { bits.div_ceil(8).div_ceil(8) } else { 0 };
        Self { kind: Kind::Said, start: start.into(), bits, parity, is_once: count & ONCE != 0 }
    }

    const fn length(&self) -> usize {
        OF_EACH + self.start + self.bits.div_ceil(8) + self.parity
    }
}

impl<'a> Answer<'a> {
    /// The first one of these.
    fn first(all: &'a [u8]) -> Option<Self> {
        let (&head, rest) = all.split_first_chunk()?;
        let Head { kind, start, bits, parity, is_once } = Head::of(head);
        let (start, rest) = rest.split_at_checked(start)?;
        let (bytes, rest) = rest.split_at_checked(bits.div_ceil(8))?;
        let start = if kind == Kind::Blocks { blocks_of(bytes)?.start } else { start };
        Some(Self { kind, start, is_once, bits, bytes, parity: rest.get(..parity)? })
    }
}

fn blocks_of(bytes: &[u8]) -> Option<Blocks<'_>> {
    let (&[first, size, start, head], rest) = bytes.split_first_chunk::<OF_BLOCKS>()?;
    let (start, rest) = rest.split_at_checked(start.into())?;
    let (head, memory) = rest.split_at_checked(head.into())?;
    Some(Blocks { start, first, head, size, memory })
}

/// The part of the memory that this asks for. What is not there is no answer, or the one to every frame.
fn pages(memory: Range<usize>, asked: &[u8]) -> Option<Next> {
    let all = memory.len() / 4;
    let (first, count) = match *asked {
        [READ, first] => (first.into(), 4),
        [FAST_READ, first, last] => (first.into(), (usize::from(last) + 1).checked_sub(first.into())?),
        _ => return None,
    };
    let is_there = first < all && count > 0 && (count == 4 || first + count <= all);
    (is_there && count * 4 + 2 <= LONGEST_FRAME).then_some(Next::Pages { memory, first, count })
}

fn block(at: usize, answer: Answer<'_>, asked: &[u8]) -> Option<Next> {
    let (&number, start) = asked.split_last()?;
    let blocks = blocks_of(answer.bytes).filter(|blocks| blocks.start == start)?;
    let number = usize::from(number.checked_sub(blocks.first)?);
    (number < blocks.memory.len() / usize::from(blocks.size)).then_some(Next::Block { at, number })
}

impl Answers {
    const fn new(checksum: Checksum) -> Self {
        Self { checksum, bytes: [0; ROOM], length: 0, next: None }
    }

    /// Where each begins. A reader waits while this goes through them.
    fn all(&self) -> impl Iterator<Item = (usize, Head)> {
        let mut at = 0;
        core::iter::from_fn(move || {
            let head = Head::of(*self.bytes.get(at..self.length)?.first_chunk()?);
            let start = at;
            at += head.length();
            Some((start, head))
        })
    }

    /// The one that begins here.
    fn at(&self, at: usize) -> Option<Answer<'_>> {
        self.bytes.get(at..self.length).and_then(Answer::first)
    }

    fn find(&self, is_it: impl Fn(&Answer<'_>) -> bool) -> Option<Range<usize>> {
        let (at, head) = self.all().find(|(at, _)| self.at(*at).is_some_and(|answer| is_it(&answer)))?;
        Some(at..at + head.length())
    }

    /// Makes room for so many bytes in the place of an answer, at the end of all.
    fn make_room(&mut self, before: Option<Range<usize>>, needed: usize, room: usize) -> Result<(), NoRoom> {
        let before = before.unwrap_or(0..0);
        if self.length - before.len() + needed > room {
            return Err(NoRoom);
        }
        self.cut(before);
        Ok(())
    }

    fn cut(&mut self, place: Range<usize>) {
        self.next = None;
        self.bytes.copy_within(place.end..self.length, place.start);
        self.length -= place.len();
    }

    fn add(&mut self, parts: &[&[u8]]) {
        for part in parts {
            self.bytes[self.length..self.length + part.len()].copy_from_slice(part);
            self.length += part.len();
        }
    }

    fn put(&mut self, start: &[u8], answer: Option<&Frame>, is_once: bool) -> Result<(), NoRoom> {
        let mut before =
            self.find(|before| before.kind == Kind::Said && before.start == start && before.is_once == is_once);
        if before.is_none() && is_once && self.all().filter(|(_, answer)| answer.is_once).count() == MOST_ONCE {
            before = self.find(|before| before.is_once);
        }
        let has_own_parity = answer.is_some_and(Frame::has_own_parity);
        let needed = answer.map_or(0, |answer| {
            let bytes = answer.bytes().len();
            OF_EACH + start.len() + bytes + if has_own_parity { bytes.div_ceil(8) } else { 0 }
        });
        if start.len() >= BLOCKS.into() || answer.is_some_and(Frame::is_cut) {
            return Err(NoRoom);
        }
        self.make_room(before, needed, if is_once { ROOM } else { ROOM - FOR_ONCE })?;
        let Some(answer) = answer else { return Ok(()) };
        let marks = if has_own_parity { OWN_PARITY } else { 0 } | if is_once { ONCE } else { 0 };
        let [low, high] = (answer.bits() as u16 | marks).to_le_bytes();
        let mut parity = [0; LONGEST_FRAME / 8];
        for at in (0..answer.bytes().len()).filter(|at| answer.parity(*at) == Some(true)) {
            parity[at / 8] |= 1 << (at % 8);
        }
        let parity = if has_own_parity { &parity[..answer.bytes().len().div_ceil(8)] } else { &[] };
        self.add(&[&[start.len() as u8, low, high], start, answer.bytes(), parity]);
        Ok(())
    }

    fn put_pages(&mut self, pages: &[u8]) -> Result<(), NoRoom> {
        let before = self.find(|before| before.kind == Kind::Pages);
        if pages.is_empty() || !pages.len().is_multiple_of(4) {
            return Err(NoRoom);
        }
        self.make_room(before, OF_EACH + pages.len(), ROOM - FOR_ONCE)?;
        let [low, high] = (pages.len() as u16).to_le_bytes();
        self.add(&[&[PAGES, low, high], pages]);
        Ok(())
    }

    fn put_blocks(&mut self, Blocks { start, first, head, size, memory }: Blocks<'_>) -> Result<(), NoRoom> {
        let needed = OF_BLOCKS + start.len() + head.len() + memory.len();
        let (Ok(start_length), Ok(head_length)) = (start.len().try_into(), head.len().try_into()) else {
            return Err(NoRoom);
        };
        let is_even = memory.len().checked_rem(size.into()) == Some(0);
        if memory.is_empty() || !is_even || head.len() + usize::from(size) + 2 > LONGEST_FRAME {
            return Err(NoRoom);
        }
        let before = self.find(|before| {
            blocks_of(before.bytes)
                .is_some_and(|blocks| before.kind == Kind::Blocks && blocks.start == start && blocks.first == first)
        });
        self.make_room(before, OF_EACH + needed, ROOM - FOR_ONCE)?;
        let [low, high] = (needed as u16).to_le_bytes();
        self.add(&[&[BLOCKS, low, high, first, size, start_length, head_length], start, head, memory]);
        Ok(())
    }

    /// Goes through all of them only once, because the reader waits.
    fn look_up(&mut self, frame: &Frame) {
        let asked = frame.checked(self.checksum);
        // How long the start of the best one is, and then the one that goes out once.
        let (mut best, mut memory) = (None, None);
        let question = frame.bytes();
        for (at, head) in self.all() {
            let start = at + OF_EACH;
            let found = match (head.kind, asked) {
                (Kind::Said, _) => {
                    let own = &self.bytes[start..start + head.start];
                    // Most differ in the first byte, and to see that takes the least time.
                    if own.is_empty() || own.first() == question.first() && question.starts_with(own) {
                        best = best.max(Some((head.start, head.is_once, at, at + head.length())));
                    }
                    continue;
                }
                (_, None) => None,
                (Kind::Pages, Some(asked)) => pages(start..at + head.length(), asked),
                (Kind::Blocks, Some(asked)) => self.at(at).and_then(|answer| block(at, answer, asked)),
            };
            memory = found.or(memory);
        }
        self.next = match best {
            // The one to every frame is for those that nothing else knows.
            Some((1.., _, at, end)) => Some(Next::At(at..end)),
            _ => memory.or(best.map(|(.., at, end)| Next::At(at..end))),
        };
    }

    /// Whether there is one. One that is for once is not there any more.
    fn write(&mut self, into: &mut Frame) -> bool {
        into.clear();
        let Range { start: at, end } = match self.next.clone() {
            None => return false,
            Some(Next::Pages { memory: Range { start, end }, first, count }) => {
                let (mut from, mut left) = (start + first * 4, count * 4);
                while left > 0 {
                    let now = left.min(end - from);
                    into.extend(&self.bytes[from..from + now]);
                    // A tag goes on from its start after the last page.
                    (from, left) = (start, left - now);
                }
                into.push_checksum(Checksum::A);
                return true;
            }
            Some(Next::Block { at, number }) => {
                let Some(blocks) = self.at(at).and_then(|answer| blocks_of(answer.bytes)) else { return false };
                let size = usize::from(blocks.size);
                into.extend(blocks.head);
                into.extend(blocks.memory.get(number * size..(number + 1) * size).unwrap_or(&[]));
                into.push_checksum(self.checksum);
                return true;
            }
            Some(Next::At(place)) => place,
        };
        let Some(answer) = self.at(at) else { return false };
        if answer.parity.is_empty() && answer.bits.is_multiple_of(8) {
            into.extend(answer.bytes);
        } else {
            for (at, byte) in answer.bytes.iter().enumerate() {
                match answer.parity.get(at / 8) {
                    _ if at * 8 + 8 > answer.bits => into.push_bits(*byte, (answer.bits % 8) as u8),
                    Some(parity) => into.push_with_parity(*byte, parity >> (at % 8) & 1 != 0),
                    None => into.push(*byte),
                }
            }
        }
        if answer.is_once {
            self.cut(at..end);
        }
        true
    }
}

impl Tag for Answers {
    fn chosen(&mut self, _: Chosen) {}

    fn told(&mut self, _: Told<'_>, answer: &mut Frame) -> Reaction {
        match self.write(answer) {
            true => {
                let is_last = matches!(answer.bytes(), [first, ..] if first & !HAS_NUMBER == END);
                Reaction::Send { has_checksum: false, is_last }
            }
            false => Reaction::Silence,
        }
    }
}
