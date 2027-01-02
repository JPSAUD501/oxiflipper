// SPDX-License-Identifier: GPL-3.0-only

//! The device is a card of which the app has all. What a reader asks most is ready before it comes, and what it asks besides
//! when it asks again. What a reader writes is in the memory of the app, which may put it in the file.

use core::ops::RangeInclusive;

use oxiflipper_desfire::NumberOnly;
use oxiflipper_kit::{
    Family, News, Nfc, Refusal,
    nfc::{
        Blocks, Bytes, Card, Checksum, Frame, Front, KnownTag, Reply, Technology, Weight, a,
        blocks::{Application, CardA, Message, Work},
    },
};
use oxiflipper_slix::{Model as SlixModel, Nxp};
use oxiflipper_type4::{Place, Tag};
use oxiflipper_ultralight::Emulated;

use crate::{dump::Dump, program::Program, read::has};

/// The card that the device is.
#[expect(clippy::large_enum_variant, reason = "there is one of it, and no heap")]
pub(crate) enum Acts {
    /// One frame is the whole question, and nothing of it depends on the one before.
    Frames,
    Files {
        program: Program,
        place: Place,
    },
}

/// How a tag of type 2 says yes, in four bits.
const YES: u8 = 0xA;

/// Whether the device can be this card.
pub const fn can_be(dump: &Dump) -> bool {
    !matches!(dump, Dump::Nothing | Dump::B(_) | Dump::BlocksB(_) | Dump::St25tb(_) | Dump::Bank { .. })
}

/// Does this with the card.
fn with_card<const FAMILIES: u16, T>(dump: &mut Dump, then: impl FnOnce(Front, &mut dyn Card) -> T) -> Option<T> {
    fn chosen<T>(front: Front, mut card: impl Card, then: impl FnOnce(Front, &mut dyn Card) -> T) -> Option<T> {
        Some(then(front, &mut card))
    }
    match dump {
        Dump::A(card) if has(FAMILIES, Family::TypeA) => chosen(Front::A(*card), a::Chip::new(*card, ()), then),
        Dump::Ultralight(card) if has(FAMILIES, Family::Ultralight) => {
            let identity = card.identity;
            chosen(Front::A(identity), a::Chip::new(identity, Emulated::new(card, 0)), then)
        }
        Dump::Felica(card) if has(FAMILIES, Family::Felica) => {
            let identity = card.identity;
            let chip = oxiflipper_felica::Chip::new(card, 0);
            let system = chip.system().unwrap_or(0xFFFF).to_be_bytes();
            chosen(Front::F { system, number: identity.idm, abilities: identity.pmm }, chip, then)
        }
        Dump::V { card, slix: Some(slix) } if has(FAMILIES, Family::Slix) => {
            let maker = Nxp::new(SlixModel::of(card.uid)?, slix, 0);
            chosen(Front::V, oxiflipper_slix::Chip::with(card, maker), then)
        }
        Dump::V { card, .. } if has(FAMILIES, Family::Iso15693) => {
            chosen(Front::V, oxiflipper_iso15693::Chip::new(card), then)
        }
        _ => None,
    }
}

/// A question of a reader, with its checksum.
fn question(front: &Front, bytes: &[u8]) -> Frame {
    let mut frame = Frame::new();
    if let Front::F { .. } = front {
        frame.push(bytes.len() as u8 + 1);
    }
    frame.extend(bytes);
    frame.push_checksum(match front {
        Front::A(_) => Checksum::A,
        Front::F { .. } => Checksum::F,
        Front::V => Checksum::B,
    });
    frame
}

/// Gets the answer to this ready, when there is one. It says whether there was room for it.
fn prepare(nfc: &mut dyn Nfc, card: &mut dyn Card, question: &Frame) -> Result<bool, Refusal> {
    // One that said no before this sleeps.
    card.chosen();
    let Reply::Send { frame, .. } = card.heard(question) else { return Ok(true) };
    // What it starts with is enough to know it, and takes less room without the checksum.
    let start = question.bytes().split_last_chunk::<2>().map_or(&[][..], |(start, _)| start);
    match nfc.prepare(start, Some(frame)) {
        Err(Refusal::NotPossible) => Ok(false),
        done => done.map(|()| true),
    }
}

/// Every page that a reader may read without a password.
fn prepare_pages(nfc: &mut dyn Nfc, front: &Front, card: &mut dyn Card, total: u16) -> Result<(), Refusal> {
    let mut pages = [0; 4 * 256];
    let mut known = 0;
    // Only the first sector of a tag that has two. Without an answer to the change, a reader hears no.
    let total = usize::from(total.min(256));
    while known < total {
        card.chosen();
        let Reply::Send { frame, .. } = card.heard(&question(front, &[0x30, known as u8])) else { break };
        let Some((four, _)) = frame.bytes().split_first_chunk::<16>().filter(|_| frame.bits() > 8) else { break };
        pages[known * 4..][..16].copy_from_slice(four);
        known += 4;
    }
    nfc.prepare_pages(&pages[..known.min(total) * 4])?;
    nfc.prepare(&[], Some(&Frame::short(0, 4)))
}

/// Every block from this one on that a reader may have, as far as there is room, and how many those are. `start` is what the
/// question has before the number of one.
fn prepare_blocks(
    nfc: &mut dyn Nfc,
    front: &Front,
    card: &mut dyn Card,
    start: &[u8],
    numbers: RangeInclusive<u8>,
    size: u8,
) -> Result<usize, Refusal> {
    let (mut memory, mut known) = ([0; 1024], 0);
    let (mut head, mut question_of_one) = (Bytes::<16>::new(), Bytes::<16>::new());
    let first = *numbers.start();
    for number in numbers {
        question_of_one.clear();
        question_of_one.extend(start);
        question_of_one.push(number);
        let asked = question(front, &question_of_one);
        card.chosen();
        let Reply::Send { frame, .. } = card.heard(&asked) else { break };
        let Some(answer) = frame.bytes().len().checked_sub(2).and_then(|end| frame.bytes().get(..end)) else { break };
        let Some((before, block)) = answer.len().checked_sub(size.into()).and_then(|at| answer.split_at_checked(at))
        else {
            break;
        };
        if number == first {
            head.extend(before);
        }
        let place = memory.get_mut(known..known + block.len()).filter(|_| *before == *head);
        let Some(place) = place else { break };
        place.copy_from_slice(block);
        known += block.len();
    }
    let whole = question(front, &question_of_one);
    let start = whole.bytes().len().checked_sub(3).and_then(|end| whole.bytes().get(..end)).unwrap_or(&[]);
    // Half of it is better than none.
    while known > 0 {
        match nfc.prepare_blocks(Blocks { start, first, head: &head, size, memory: &memory[..known] }) {
            Err(Refusal::NotPossible) => known = known / 2 / usize::from(size) * usize::from(size),
            done => return done.map(|()| known / usize::from(size)),
        }
    }
    Ok(0)
}

impl Acts {
    /// What this card is for a reader.
    pub(crate) fn of<const FAMILIES: u16>(dump: &Dump) -> Self {
        let (identity, ats) = match dump {
            Dump::Blocks(CardA { identity, ats }) | Dump::Desfire { card: CardA { identity, ats }, .. }
                if has(FAMILIES, Family::TypeA) || has(FAMILIES, Family::Desfire) =>
            {
                (*identity, ats.clone())
            }
            Dump::Type4 { rest, .. } if has(FAMILIES, Family::Type4) || has(FAMILIES, Family::Ntag4xx) => {
                (rest.identity, rest.ats.clone())
            }
            _ => return Self::Frames,
        };
        Self::Files { program: Program::new(identity, ats), place: Place::default() }
    }

    /// It begins as [`Nfc::be`] does.
    pub(crate) fn begin<const FAMILIES: u16>(&mut self, nfc: &mut dyn Nfc, dump: &mut Dump) -> Result<(), Refusal> {
        match self {
            Self::Frames => {
                let begun = with_card::<FAMILIES, _>(dump, |front, _| nfc.be(front));
                begun.unwrap_or(Err(Refusal::NotPossible))?;
                get_ready::<FAMILIES>(nfc, dump)
            }
            Self::Files { program, .. } => program.begin(nfc),
        }
    }

    /// Takes what the app hears, all of it.
    pub(crate) fn news<const FAMILIES: u16>(
        &mut self,
        news: &News<'_>,
        nfc: &mut dyn Nfc,
        dump: &mut Dump,
    ) -> Result<(), Refusal> {
        match self {
            Self::Frames => {
                let News::Frame(frame) = news else { return Ok(()) };
                let mut answer = None;
                let writes = with_card::<FAMILIES, _>(dump, |front, card| {
                    let technology = match front {
                        Front::A(_) => Technology::A,
                        Front::F { .. } => Technology::F,
                        Front::V => Technology::V,
                    };
                    card.chosen();
                    if let Reply::Send { frame, .. } = card.heard(frame) {
                        answer = Some(frame.clone());
                    }
                    KnownTag::NONE.weigh(technology, frame) != Weight::Looks
                });
                let Some(answer) = answer else { return Ok(()) };
                // What it wrote, others read from now on.
                if writes == Some(true) && (answer.bits() != 4 || answer == Frame::short(YES, 4)) {
                    get_ready::<FAMILIES>(nfc, dump)?;
                }
                match nfc.prepare_once(frame.bytes(), &answer) {
                    // The ones that are ready have all the room.
                    Err(Refusal::NotPossible) => Ok(()),
                    done => done,
                }
            }
            Self::Files { program, place } => {
                if let News::Chosen = news {
                    *place = Place::default();
                }
                program.news(news, nfc, &mut |command, into| match dump {
                    Dump::Type4 { rest, memory }
                        if rest.container.is_some()
                            && (has(FAMILIES, Family::Type4) || has(FAMILIES, Family::Ntag4xx)) =>
                    {
                        let mut tag = Tag::with(memory, rest.clone());
                        let mut emulated = oxiflipper_type4::Emulated::at(&mut tag, *place);
                        answer(&mut emulated, command, into);
                        *place = emulated.place();
                    }
                    _ => answer(&mut NumberOnly::default(), command, into),
                })
            }
        }
    }
}

/// What most readers ask.
#[inline(never)]
fn get_ready<const FAMILIES: u16>(nfc: &mut dyn Nfc, dump: &mut Dump) -> Result<(), Refusal> {
    /// What of a card is asked for, besides what all of them have.
    enum Asked {
        Nothing,
        Pages { total: u16, password: Option<[u8; 4]> },
        Blocks { number: [u8; 8], total: u16, size: u8 },
        Lite([u8; 8]),
    }
    let asked = match dump {
        Dump::Ultralight(card) => {
            Asked::Pages { total: card.total(), password: card.password().map(|(password, _)| password) }
        }
        Dump::V { card, .. } => Asked::Blocks { number: card.uid, total: card.blocks(), size: card.size() },
        Dump::Felica(card) => Asked::Lite(card.identity.idm),
        _ => Asked::Nothing,
    };
    let done = with_card::<FAMILIES, _>(dump, |front, card| {
        let mut ready = |bytes: &[u8]| prepare(nfc, card, &question(&front, bytes));
        match asked {
            Asked::Nothing => {}
            Asked::Pages { total, password } => {
                ready(&[0x60])?;
                ready(&[0x3C, 0])?;
                for counter in 0..3 {
                    ready(&[0x39, counter])?;
                    ready(&[0x3E, counter])?;
                }
                if let Some([a, b, c, d]) = password {
                    ready(&[0x1B, a, b, c, d])?;
                }
                prepare_pages(nfc, &front, card, total)?;
            }
            Asked::Blocks { mut number, total, size } => {
                number.reverse();
                // To all of them, and to this one by its number.
                let to_one = |flags, command| {
                    let mut start = [flags, command, 0, 0, 0, 0, 0, 0, 0, 0];
                    start[2..].copy_from_slice(&number);
                    start
                };
                ready(&[0x26, 0x01, 0x00])?;
                ready(&[0x02, 0x2B])?;
                ready(&to_one(0x22, 0x2B))?;
                let Some(last) = total.min(256).checked_sub(1) else { return Ok(()) };
                prepare_blocks(nfc, &front, card, &to_one(0x22, 0x20), 0..=last as u8, size)?;
                // Who wants to know whether a block is locked gets that as a byte before it.
                prepare_blocks(nfc, &front, card, &to_one(0x62, 0x20), 0..=last as u8, size + 1)?;
                // This one is last, because there is no room for all three of a tag with many blocks, and then half of it waits for
                // the app.
                prepare_blocks(nfc, &front, card, &[0x02, 0x20], 0..=last as u8, size)?;
            }
            Asked::Lite(number) => {
                let mut read = [0x06, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0x0B, 0x00, 1, 0x80, 0];
                read[1..9].copy_from_slice(&number);
                let start = &read[..read.len() - 1];
                // The radio answers the first search, and not the next ones.
                if let Front::F { system: [high, low], .. } = front {
                    for poll in [[0xFF, 0xFF, 0], [0xFF, 0xFF, 1], [high, low, 0]] {
                        ready(&[0x00, poll[0], poll[1], poll[2], 0])?;
                    }
                }
                let mut ready = 0;
                for block in oxiflipper_felica::LiteBlock::all().map(|block| block.number()) {
                    if block < ready {
                        continue;
                    }
                    let many = prepare_blocks(nfc, &front, card, start, block..=u8::MAX, 16)?;
                    ready = block.saturating_add(many as u8);
                    // It says no, which is an answer too.
                    if many == 0 {
                        let mut one = read;
                        one[14] = block;
                        prepare(nfc, card, &question(&front, &one))?;
                    }
                }
            }
        }
        Ok(())
    });
    done.unwrap_or(Ok(()))
}

fn answer(application: &mut dyn Application, command: &[u8], into: &mut Message) {
    if application.command(command, into) != Work::Done {
        into.clear();
    }
}
