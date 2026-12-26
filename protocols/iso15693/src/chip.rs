// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Checksum, Cycles, Frame, Reply};

use crate::command::{
    ADDRESSED, CUSTOM, EXTENDED, HAS_AFI, HAS_APPLICATION, HAS_DSFID, HAS_IC, HAS_LONG_NUMBERS, HAS_MEMORY, INFO,
    INVENTORY, LOCK, LOCK_AFI, LOCK_DSFID, LONG, ONE_SLOT, OPTION, READ, READ_MANY, RESET_TO_READY, SEARCHES, SECURITY,
    SELECT, SELECTED, STAY_QUIET, WRITE, WRITE_AFI, WRITE_DSFID, WRITE_MANY, extend_uid,
};
use crate::{Card, Refusal};

/// When a tag starts to answer. The standard has it at 4352 cycles, 32 more or less, and Momentum takes this.
const ANSWER_AFTER: Cycles = Cycles(4320);

/// The most bytes of an answer, so that its checksum fits after it.
const LONGEST: usize = oxiflipper_nfc::frame::LONGEST_FRAME - 2;

/// A tag that answers readers out of a card, and writes into the card what they tell it to.
///
/// `M` is what the maker of the chip adds. The one for a tag without anything of its own is `()`.
#[derive(Debug)]
pub struct Chip<'a, M = ()> {
    course: Course<'a>,
    maker: M,
}

/// All of a tag but its maker, so that the firmware has this code once.
#[derive(Debug)]
struct Course<'a> {
    card: &'a mut Card,
    state: State,
    /// The answer is ready, and goes out after this many ends of a frame alone: when its slot comes, or when the reader
    /// says that it waited long enough for what was written.
    pending: Option<u8>,
    answer: Frame,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Ready,
    /// It also hears the questions that are for the selected tag.
    Selected,
    /// It only hears what has its number.
    Quiet,
}

/// What a reader wants to do to the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Read(u16),
    /// One of the blocks that it wants to write at once.
    WriteOneOfMany(u16),
    Write(u16),
    Lock(u16),
    WriteAfi,
    LockAfi,
}

/// What the maker of a chip adds to the standard.
pub trait Maker {
    /// Whether the chip hears this command now. It can be in a state that the standard does not have.
    fn hears(&self, command: u8, to: To) -> bool {
        let _ = (command, to);
        true
    }

    /// Whether the chip never says why it refuses, and says nothing at all when the question was for everybody.
    fn is_curt(&self) -> bool {
        false
    }

    /// Whether the reader may do this now.
    fn allows(&self, card: &Card, access: Access) -> Result<(), Refusal> {
        let _ = (card, access);
        Ok(())
    }

    /// Takes a write that means something else than to put the bytes there. None is when it does not.
    fn write(&mut self, card: &mut Card, at: u16, data: &[u8]) -> Option<Result<(), Refusal>> {
        let _ = (card, at, data);
        None
    }

    /// Carries out a command of its own. The answer goes after what is in the frame.
    fn told(&mut self, card: &mut Card, request: &Request<'_>, answer: &mut Frame) -> Reaction {
        let _ = (card, request, answer);
        Reaction::Refuse(Refusal::NotSupported)
    }

    /// The reader selected it, or told it to start over.
    fn ready(&mut self) {}

    /// New random numbers, for a maker whose tags make some up.
    fn stir(&mut self, _random: u64) {}

    fn field_lost(&mut self) {}
}

impl Maker for () {}

/// A command of a maker. The card is not told about those of another maker.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub command: u8,
    pub has_option: bool,
    pub to: To,
    /// What comes after the number of the tag, or after what is searched for.
    pub data: &'a [u8],
}

/// Whom a question is for, when it is for this tag too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    /// This tag alone, by its number or because it was selected.
    One,
    Everybody,
    Searched(Search),
}

/// Which tags a reader looks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Search {
    pub afi: Option<u8>,
    /// How many bits of the end of the number it knows.
    pub known: u8,
    pub mask: u64,
    pub is_one_slot: bool,
    /// One more byte that some commands of NXP have, when the length of the mask says so.
    pub extension: Option<u8>,
}

/// What a tag does about a command.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reaction {
    /// It answers with what is in the frame.
    Answer,
    /// It answers too, and has written something. The reader can want to say when it hears that.
    Written,
    Refuse(Refusal),
    Silence,
    /// It says nothing, and from now on only hears what has its number.
    Quiet,
    /// It answers, and then the same.
    AnswerAndQuiet,
}

impl Search {
    /// Takes it from the start of what comes after the command, and gives the rest.
    fn read(flags: u8, mut bytes: &[u8]) -> Option<(Self, &[u8])> {
        let mut take = |count: usize| {
            let (now, later) = bytes.split_at_checked(count)?;
            bytes = later;
            Some(now)
        };
        let afi = if flags & HAS_AFI != 0 { Some(take(1)?[0]) } else { None };
        let length = take(1)?[0];
        let extension = if length & 0x80 != 0 { Some(take(1)?[0]) } else { None };
        let known = length & 0x7F;
        let is_one_slot = flags & ONE_SLOT != 0;
        if known > if is_one_slot { 64 } else { 60 } {
            return None;
        }
        let mut mask = [0; 8];
        let bytes_of_mask = take(usize::from(known).div_ceil(8))?;
        mask[..bytes_of_mask.len()].copy_from_slice(bytes_of_mask);
        let mask = u64::from_le_bytes(mask) & low(known);
        Some((Self { afi, known, mask, is_one_slot, extension }, bytes))
    }

    fn is_for(&self, card: &Card) -> bool {
        // An application can stand for a whole family of them, or for all.
        let is_right_kind = match self.afi {
            None | Some(0) => true,
            Some(family) if family & 0x0F == 0 => card.afi.is_some_and(|afi| afi & 0xF0 == family),
            wanted => card.afi == wanted,
        };
        is_right_kind && u64::from_be_bytes(card.uid) & low(self.known) == self.mask
    }

    /// When this tag speaks.
    fn slot(&self, uid: [u8; 8]) -> u8 {
        if self.is_one_slot { 0 } else { (u64::from_be_bytes(uid) >> self.known & 0x0F) as u8 }
    }
}

/// The lowest bits of a number.
fn low(count: u8) -> u64 {
    if count < 64 { (1 << count) - 1 } else { u64::MAX }
}

/// A block number, which has two bytes in the longer commands, and what comes after it.
fn place(command: u8, data: &[u8]) -> Option<(u16, &[u8])> {
    match *data {
        [low, high, ref rest @ ..] if command & LONG != 0 => Some((u16::from_le_bytes([low, high]), rest)),
        [at, ref rest @ ..] if command & LONG == 0 => Some((at.into(), rest)),
        _ => None,
    }
}

impl<'a> Chip<'a, ()> {
    pub fn new(card: &'a mut Card) -> Self {
        Self::with(card, ())
    }
}

impl<'a, M: Maker> Chip<'a, M> {
    pub fn with(card: &'a mut Card, maker: M) -> Self {
        Self { course: Course { card, state: State::Ready, pending: None, answer: Frame::new() }, maker }
    }

    pub fn card(&self) -> &Card {
        self.course.card
    }

    pub fn maker(&self) -> &M {
        &self.maker
    }

    pub fn maker_mut(&mut self) -> &mut M {
        &mut self.maker
    }
}

impl<M: Maker> oxiflipper_nfc::Card for Chip<'_, M> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.course.heard(frame, &mut self.maker)
    }

    fn stir(&mut self, random: u64) {
        self.maker.stir(random);
    }

    fn field_lost(&mut self) {
        self.course.state = State::Ready;
        self.course.pending = None;
        self.maker.field_lost();
    }
}

impl Course<'_> {
    fn heard(&mut self, frame: &Frame, maker: &mut dyn Maker) -> Reply<'_> {
        if frame.bits() == 0 {
            self.pending = match self.pending {
                Some(1) => {
                    self.pending = None;
                    return self.send();
                }
                pending => pending.map(|left| left - 1),
            };
            return Reply::Silence;
        }
        let Some(&[flags, command, ref rest @ ..]) = frame.checked(Checksum::B) else { return Reply::Silence };
        self.pending = None;
        self.answer.clear();
        if flags & EXTENDED != 0 {
            return Reply::Silence;
        }
        if flags & SEARCHES != 0 {
            self.search(flags, command, rest, maker)
        } else {
            self.told(flags, command, rest, maker)
        }
    }

    fn send(&mut self) -> Reply<'_> {
        self.answer.push_checksum(Checksum::B);
        match self.answer.is_cut() {
            true => Reply::Silence,
            false => Reply::Send { frame: &self.answer, after: ANSWER_AFTER, is_last: false },
        }
    }

    fn search(&mut self, flags: u8, command: u8, rest: &[u8], maker: &mut dyn Maker) -> Reply<'_> {
        let is_custom = command >= CUSTOM;
        let rest = match rest {
            [number, rest @ ..] if is_custom && *number == self.card.uid[1] => rest,
            rest if command == INVENTORY => rest,
            _ => return Reply::Silence,
        };
        let Some((search, data)) = Search::read(flags, rest) else { return Reply::Silence };
        let to = To::Searched(search);
        if self.state == State::Quiet
            || !maker.hears(command, to)
            || !search.is_for(self.card)
            || search.extension.is_some() && !is_custom
        {
            return Reply::Silence;
        }
        self.answer.push(0);
        if is_custom {
            let has_option = flags & OPTION != 0;
            let request = Request { command, has_option, to, data };
            match maker.told(self.card, &request, &mut self.answer) {
                Reaction::Answer | Reaction::Written => {}
                Reaction::AnswerAndQuiet => self.state = State::Quiet,
                Reaction::Quiet => {
                    self.state = State::Quiet;
                    return Reply::Silence;
                }
                Reaction::Refuse(_) | Reaction::Silence => return Reply::Silence,
            }
        } else {
            self.answer.push(self.card.dsfid.unwrap_or_default());
            extend_uid(&mut self.answer, self.card.uid);
        }
        match search.slot(self.card.uid) {
            0 => self.send(),
            slot => {
                self.pending = Some(slot);
                Reply::Silence
            }
        }
    }

    /// A question that is not a search: for this tag, for the selected one, or for whoever hears it.
    fn told(&mut self, flags: u8, command: u8, mut rest: &[u8], maker: &mut dyn Maker) -> Reply<'_> {
        // These two have something before the number of the tag.
        let mut first = None;
        if command >= CUSTOM || command == INFO | LONG {
            let Some((byte, later)) = rest.split_first() else { return Reply::Silence };
            (first, rest) = (Some(*byte), later);
        }
        let to = match flags & (ADDRESSED | SELECTED) {
            0 if self.state == State::Quiet => return Reply::Silence,
            0 => To::Everybody,
            SELECTED if self.state == State::Selected => To::One,
            ADDRESSED => {
                let Some((uid, later)) = rest.split_first_chunk() else { return Reply::Silence };
                rest = later;
                if u64::from_le_bytes(*uid).to_be_bytes() != self.card.uid {
                    // Only one is selected at a time.
                    if command == SELECT && self.state == State::Selected {
                        self.state = State::Ready;
                    }
                    return Reply::Silence;
                }
                To::One
            }
            _ => return Reply::Silence,
        };
        if !maker.hears(command, to) {
            return Reply::Silence;
        }
        let has_option = flags & OPTION != 0;
        self.answer.push(0);
        let reaction = if command >= CUSTOM {
            if first != Some(self.card.uid[1]) {
                return Reply::Silence;
            }
            let request = Request { command, has_option, to, data: rest };
            maker.told(self.card, &request, &mut self.answer)
        } else {
            self.carry_out(command, has_option, flags & ADDRESSED != 0, first, rest, maker)
                .unwrap_or_else(Reaction::Refuse)
        };
        match reaction {
            Reaction::Answer | Reaction::Written => {}
            Reaction::AnswerAndQuiet => self.state = State::Quiet,
            Reaction::Silence => return Reply::Silence,
            Reaction::Quiet => {
                self.state = State::Quiet;
                return Reply::Silence;
            }
            Reaction::Refuse(refusal) => {
                if maker.is_curt() && to != To::One {
                    return Reply::Silence;
                }
                self.answer.clear();
                self.answer.push(0x01);
                self.answer.push(if maker.is_curt() { Refusal::Unknown } else { refusal }.code());
            }
        }
        if has_option
            && (reaction == Reaction::Written || matches!(command, WRITE..=LOCK | WRITE_MANY | WRITE_AFI..=LOCK_DSFID))
        {
            self.pending = Some(1);
            return Reply::Silence;
        }
        self.send()
    }

    fn carry_out(
        &mut self,
        command: u8,
        has_option: bool,
        is_addressed: bool,
        wanted: Option<u8>,
        data: &[u8],
        maker: &mut dyn Maker,
    ) -> Result<Reaction, Refusal> {
        // Only a tag with that many blocks knows the longer commands.
        let is_large = self.card.blocks() > 256;
        let is_long = command & LONG != 0;
        if is_long && !is_large {
            return Err(Refusal::NotSupported);
        }
        let plain = command & !LONG;
        match plain {
            STAY_QUIET if !is_long => return Ok(if is_addressed { Reaction::Quiet } else { Reaction::Silence }),
            READ | READ_MANY => {
                let (first, rest) = place(command, data).ok_or(Refusal::Malformed)?;
                let more = match plain {
                    READ if rest.is_empty() => 0,
                    READ_MANY => match place(command, rest) {
                        Some((more, [])) => more,
                        _ => return Err(Refusal::Malformed),
                    },
                    _ => return Err(Refusal::Malformed),
                };
                self.read(first, more, has_option, maker)?;
            }
            WRITE => {
                let (at, data) = place(command, data).ok_or(Refusal::Malformed)?;
                self.may_write(at, data.len(), Access::Write(at), maker)?;
                self.write(at, data, maker)?;
            }
            WRITE_MANY => {
                let (first, rest) = place(command, data).ok_or(Refusal::Malformed)?;
                let (more, data) = place(command, rest).ok_or(Refusal::Malformed)?;
                let size = usize::from(self.card.size()).max(1);
                if data.len() != (usize::from(more) + 1) * size {
                    return Err(Refusal::Malformed);
                }
                let blocks = || (0..=more).map(|at| first.saturating_add(at)).zip(data.chunks(size));
                // All or none, so that nobody has to find out which ones.
                for (at, data) in blocks() {
                    self.may_write(at, data.len(), Access::WriteOneOfMany(at), maker)?;
                }
                for (at, data) in blocks() {
                    self.write(at, data, maker)?;
                }
            }
            LOCK => {
                let Some((at, [])) = place(command, data) else { return Err(Refusal::Malformed) };
                let block = self.card.block(at).ok_or(Refusal::NoSuchBlock)?;
                if block.is_locked() {
                    return Err(Refusal::AlreadyLocked);
                }
                maker.allows(self.card, Access::Lock(at))?;
                self.card.lock(at);
            }
            SECURITY => {
                let (first, rest) = place(command, data).ok_or(Refusal::Malformed)?;
                let Some((more, [])) = place(command, rest) else { return Err(Refusal::Malformed) };
                for at in first..=first.saturating_add(more) {
                    self.answer.push(self.card.block(at).ok_or(Refusal::NoSuchBlock)?.security);
                }
            }
            SELECT if !is_long && is_addressed => {
                self.state = State::Selected;
                maker.ready();
            }
            RESET_TO_READY if !is_long => {
                self.state = State::Ready;
                maker.ready();
            }
            WRITE_AFI if !is_long => {
                let &[afi] = data else { return Err(Refusal::Malformed) };
                if self.card.is_afi_locked {
                    return Err(Refusal::Locked);
                }
                maker.allows(self.card, Access::WriteAfi)?;
                self.card.afi = Some(afi);
            }
            LOCK_AFI if !is_long => {
                if self.card.is_afi_locked {
                    return Err(Refusal::AlreadyLocked);
                }
                maker.allows(self.card, Access::LockAfi)?;
                self.card.is_afi_locked = true;
            }
            WRITE_DSFID if !is_long => {
                let &[dsfid] = data else { return Err(Refusal::Malformed) };
                if self.card.is_dsfid_locked {
                    return Err(Refusal::Locked);
                }
                self.card.dsfid = Some(dsfid);
            }
            LOCK_DSFID if !is_long => {
                if self.card.is_dsfid_locked {
                    return Err(Refusal::AlreadyLocked);
                }
                self.card.is_dsfid_locked = true;
            }
            INFO => self.describe(wanted),
            _ => return Err(Refusal::NotSupported),
        }
        Ok(Reaction::Answer)
    }

    /// Adds blocks to the answer, up to the last one that there is.
    fn read(&mut self, first: u16, more: u16, has_security: bool, maker: &dyn Maker) -> Result<(), Refusal> {
        if first >= self.card.blocks() {
            return Err(Refusal::NoSuchBlock);
        }
        let last = first.saturating_add(more).min(self.card.blocks() - 1);
        for at in first..=last {
            maker.allows(self.card, Access::Read(at))?;
            // One that was not read from the real tag is not made up here.
            let block = self.card.block(at).filter(|block| block.is_read).ok_or(Refusal::Unknown)?;
            if self.answer.bytes().len() + usize::from(has_security) + block.data.len() > LONGEST {
                return Err(Refusal::Unknown);
            }
            if has_security {
                self.answer.push(block.security);
            }
            self.answer.extend(block.data);
        }
        Ok(())
    }

    fn may_write(&self, at: u16, length: usize, access: Access, maker: &dyn Maker) -> Result<(), Refusal> {
        let block = self.card.block(at).ok_or(Refusal::NoSuchBlock)?;
        if length != block.data.len() {
            return Err(Refusal::Malformed);
        }
        if block.is_locked() {
            return Err(Refusal::Locked);
        }
        maker.allows(self.card, access)
    }

    fn write(&mut self, at: u16, data: &[u8], maker: &mut dyn Maker) -> Result<(), Refusal> {
        maker.write(self.card, at, data).unwrap_or_else(|| {
            self.card.write(at, data);
            Ok(())
        })
    }

    /// What the tag says about itself. The longer command says what the reader wants to know.
    fn describe(&mut self, wanted: Option<u8>) {
        let card = &*self.card;
        let known = [
            (card.dsfid.is_some(), HAS_DSFID),
            (card.afi.is_some(), HAS_APPLICATION),
            (card.blocks() > 0, HAS_MEMORY),
            (card.ic.is_some(), HAS_IC),
        ];
        let mut has = known.into_iter().filter(|(is_there, _)| *is_there).fold(0, |has, (_, flag)| has | flag);
        let last = card.blocks().saturating_sub(1);
        match wanted {
            Some(wanted) => has &= wanted,
            // The number does not fit, and the tag leaves it out.
            None if last > 0xFF => has &= !HAS_MEMORY,
            None => {}
        }
        self.answer.push(if wanted.is_some() { has | HAS_LONG_NUMBERS } else { has });
        extend_uid(&mut self.answer, card.uid);
        if let (Some(dsfid), true) = (card.dsfid, has & HAS_DSFID != 0) {
            self.answer.push(dsfid);
        }
        if let (Some(afi), true) = (card.afi, has & HAS_APPLICATION != 0) {
            self.answer.push(afi);
        }
        if has & HAS_MEMORY != 0 {
            let last = last.to_le_bytes();
            self.answer.extend(if wanted.is_some() { &last } else { &last[..1] });
            self.answer.push(card.size() - 1);
        }
        if let (Some(ic), true) = (card.ic, has & HAS_IC != 0) {
            self.answer.push(ic);
        }
    }
}
