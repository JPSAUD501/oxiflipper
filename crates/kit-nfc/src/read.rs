// SPDX-License-Identifier: GPL-3.0-only

//! Looks for cards, and reads each one as the kind that gives most of those that the app wants.

use oxiflipper_desfire::Memory;
use oxiflipper_kit::{
    Family, Nfc, Refusal,
    nfc::{
        Choosing, Cycles, Frame, Heard, Reader, Session, Step, Trouble, a, b,
        blocks::{Asking, Ats, CardA, CardB},
    },
};
use oxiflipper_slix::{Model, Opening, Slix};
use oxiflipper_type4::Tag;

use crate::{
    NfcCard,
    act::Acts,
    dump::{Dump, MESSAGE, ROOM},
};

/// A card that is only held badly for a moment did not leave.
const MISSES: u8 = 2;

/// The ways to ask who is there.
#[derive(Clone, Copy)]
enum Way {
    A,
    V,
    B,
    F,
    St25tb,
}

/// Who a card says it is, to know it again.
#[derive(Clone, Copy)]
enum Who {
    A(a::Identity),
    V(oxiflipper_slix::Identity),
    B(b::Identity),
    F(oxiflipper_felica::Identity),
    St25tb(oxiflipper_st25tb::Identity),
}

impl Who {
    const fn way(&self) -> Way {
        match self {
            Self::A(_) => Way::A,
            Self::V(_) => Way::V,
            Self::B(_) => Way::B,
            Self::F(_) => Way::F,
            Self::St25tb(_) => Way::St25tb,
        }
    }

    /// The field was off in between.
    fn is_same(&self, now: &Self) -> bool {
        match (self, now) {
            (Self::A(before), Self::A(now)) => a::Choosing::is_same(before, now, true),
            (Self::V(before), Self::V(now)) => Opening::is_same(before, now, true),
            (Self::B(before), Self::B(now)) => b::Choosing::is_same(before, now, true),
            (Self::F(before), Self::F(now)) => oxiflipper_felica::Choosing::is_same(before, now, true),
            (Self::St25tb(before), Self::St25tb(now)) => oxiflipper_st25tb::Choosing::is_same(before, now, true),
            _ => false,
        }
    }
}

/// What came of trying to read a card as one kind.
enum Got {
    Read {
        family: Family,
        is_whole: bool,
        trouble: Option<Trouble>,
    },
    /// It is a card of another kind.
    NotThis,
    /// It left before anything was known of it, or nothing of it makes sense.
    Lost,
}

impl Got {
    /// For a card that surely is one of these.
    fn read(family: Family, is_whole: bool, result: Option<Result<(), Trouble>>) -> Self {
        Self::Read { family, is_whole, trouble: result.unwrap_or(Err(Trouble::Gone)).err() }
    }

    /// For one that did not say so.
    const fn other(result: Option<Result<(), Trouble>>) -> Self {
        match result {
            None | Some(Err(Trouble::Gone)) => Self::Lost,
            Some(_) => Self::NotThis,
        }
    }
}

/// How far it is, in percent.
pub(crate) type Tell<'a> = &'a mut dyn FnMut(u8);

/// A reader whose way through a card the app hears of.
pub(crate) struct Telling<'a, R, P> {
    reader: &'a mut R,
    /// How much of how much. None is that no card is there yet, or that nobody can say it.
    progress: P,
    tell: Tell<'a>,
    said: Option<u8>,
}

impl<'a, R: Reader, P: Fn(&R) -> Option<(u32, u32)>> Telling<'a, R, P> {
    pub fn new(tell: Tell<'a>, reader: &'a mut R, progress: P) -> Self {
        Self { reader, progress, tell, said: None }
    }
}

impl<R: Reader, P: Fn(&R) -> Option<(u32, u32)>> Reader for Telling<'_, R, P> {
    fn next(&mut self) -> Step<'_> {
        self.reader.next()
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.reader.heard(heard);
        let Some((done, all)) = (self.progress)(self.reader).filter(|(_, all)| *all > 0) else { return };
        let percent = (done.min(all) * 100 / all) as u8;
        if self.said.is_none_or(|said| said < percent) {
            self.said = Some(percent);
            (self.tell)(percent);
        }
    }
}

/// Lets a reader go on to its end.
pub(crate) fn talk(nfc: &mut dyn Nfc, reader: &mut dyn Reader) -> Result<(), Refusal> {
    while !nfc.run(reader)? {}
    Ok(())
}

/// What a look at the cards brought.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seen {
    /// A card came, and what is known of it is in [`Reads::dump`].
    Card {
        card: NfcCard,
        /// Nothing of it is missing.
        is_whole: bool,
        /// It broke off, or the card did not say all.
        trouble: Option<Trouble>,
    },
    /// The one that was there left.
    Gone,
}

/// What an app has to do with cards, those of the [`families`] that it names. What it does not name is not in its package: a
/// family is 5 to 20 KB, and an app that names them all does not fit in the memory.
pub struct Cards<const FAMILIES: u16> {
    pub dump: Dump,
    /// What the device does while it is this card.
    pub(crate) acts: Option<Acts>,
    there: Option<Who>,
    misses: u8,
}

/// These, for [`Cards`]. A SLIX that is not named is one of ISO 15693, and any other card is one of its type.
pub const fn families(named: &[Family]) -> u16 {
    let (mut all, mut at) = (0, 0);
    while at < named.len() {
        all |= 1 << named[at] as u16;
        at += 1;
    }
    all
}

/// Whether this one is among them. Each place that asks it is there or not when the app is built.
pub(crate) const fn has(families: u16, family: Family) -> bool {
    families & 1 << family as u16 != 0
}

impl<const FAMILIES: u16> Default for Cards<FAMILIES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const FAMILIES: u16> Cards<FAMILIES> {
    pub const fn new() -> Self {
        Self { dump: Dump::Nothing, acts: None, there: None, misses: 0 }
    }

    const fn has(family: Family) -> bool {
        has(FAMILIES, family)
    }

    /// The card that is there now is a new one again.
    pub const fn forget(&mut self) {
        self.there = None;
    }

    /// Looks for a card once, and reads the one that came, after [`Nfc::look`] or [`Nfc::be_reader`]. `tell` hears how far that
    /// is. An app looks again every 50 ms, with [`App::wakes`](oxiflipper_kit::App::wakes), and only the time in which a card
    /// is read is longer.
    pub fn look(&mut self, nfc: &mut dyn Nfc, tell: Tell<'_>) -> Result<Option<Seen>, Refusal> {
        let seen = self.go_round(nfc, tell);
        // Between two looks the field is off.
        nfc.step(Step::Reset(Cycles::millis(1)), &mut Frame::new())?;
        seen
    }

    fn go_round(&mut self, nfc: &mut dyn Nfc, tell: Tell<'_>) -> Result<Option<Seen>, Refusal> {
        if let Some(who) = self.there {
            let is_there = Self::find(nfc, who.way())?.is_some_and(|now| who.is_same(&now));
            self.misses = if is_there { 0 } else { self.misses + 1 };
            if self.misses < MISSES {
                return Ok(None);
            }
            self.there = None;
            return Ok(Some(Seen::Gone));
        }
        for way in [Way::A, Way::V, Way::B, Way::F, Way::St25tb] {
            if let Some(who) = Self::find(nfc, way)?
                && let Got::Read { family, is_whole, trouble } = self.take(nfc, tell, who)?
                && let Some(card) = self.dump.card(family)
            {
                (self.there, self.misses) = (Some(who), 0);
                return Ok(Some(Seen::Card { card, is_whole: is_whole && trouble.is_none(), trouble }));
            }
        }
        Ok(None)
    }

    /// Reads this card, or says that it is none for the app.
    fn take(&mut self, nfc: &mut dyn Nfc, tell: Tell<'_>, who: Who) -> Result<Got, Refusal> {
        match who {
            Who::A(card) => self.read_a(nfc, tell, card),
            Who::V(card) if Self::has(Family::Slix) || Self::has(Family::Iso15693) => self.read_v(nfc, tell, card),
            Who::B(card) if Self::has(Family::TypeB) => {
                self.dump = if card.has_blocks() { Dump::BlocksB(CardB(card)) } else { Dump::B(card) };
                Ok(Got::read(Family::TypeB, true, Some(Ok(()))))
            }
            Who::F(_) if Self::has(Family::Felica) => self.read_felica(nfc),
            Who::St25tb(_) if Self::has(Family::St25tb) => self.read_st25tb(nfc, tell),
            _ => Ok(Got::NotThis),
        }
    }

    fn read_a(&mut self, nfc: &mut dyn Nfc, tell: Tell<'_>, card: a::Identity) -> Result<Got, Refusal> {
        // From the one that gives most. The next one starts from nothing, so none is in the way of another.
        if card.sak == 0 && Self::has(Family::Ultralight) {
            let got = self.read_ultralight(nfc, tell)?;
            if !matches!(got, Got::NotThis) {
                return Ok(got);
            }
        }
        if card.has_blocks() {
            if Self::has(Family::Desfire) {
                let got = self.read_desfire(nfc, card)?;
                if !matches!(got, Got::NotThis) {
                    return Ok(got);
                }
            }
            if Self::has(Family::Emv) {
                let got = self.read_bank(nfc, card)?;
                if !matches!(got, Got::NotThis) {
                    return Ok(got);
                }
            }
            if Self::has(Family::Type4) || Self::has(Family::Ntag4xx) {
                let got = self.read_type_4(nfc, tell)?;
                if !matches!(got, Got::NotThis) {
                    return Ok(got);
                }
            }
        }
        if !Self::has(Family::TypeA) {
            return Ok(Got::NotThis);
        }
        if !card.has_blocks() {
            self.dump = Dump::A(card);
            return Ok(Got::read(Family::TypeA, true, Some(Ok(()))));
        }
        let mut reader = a::Reader::new(Asking::new(()));
        talk(nfc, &mut reader)?;
        let result = reader.result();
        let identity = reader.identity().copied().unwrap_or(card);
        self.dump = match result {
            Some(Ok(())) => Dump::Blocks(CardA { identity, ats: reader.dialog().ats().clone() }),
            _ => Dump::A(identity),
        };
        Ok(Got::read(Family::TypeA, true, result))
    }

    #[inline(never)]
    fn read_ultralight(&mut self, nfc: &mut dyn Nfc, tell: Tell<'_>) -> Result<Got, Refusal> {
        let make = || Dump::Ultralight(oxiflipper_ultralight::Card::new());
        let Dump::Ultralight(card) = self.dump.renew(make) else { return Ok(Got::Lost) };
        let mut reader = a::Reader::new(oxiflipper_ultralight::Reading::new(card));
        let mut telling = Telling::new(tell, &mut reader, |reader: &a::Reader<_>| {
            let card = oxiflipper_ultralight::Reading::card(reader.dialog());
            reader.identity().map(|_| (card.known().into(), card.total().into()))
        });
        talk(nfc, &mut telling)?;
        let result = reader.result();
        if card.is_empty() || result == Some(Err(Trouble::OtherKind)) {
            return Ok(Got::other(result));
        }
        Ok(Got::read(Family::Ultralight, card.is_whole(), result))
    }

    #[inline(never)]
    fn read_desfire(&mut self, nfc: &mut dyn Nfc, card: a::Identity) -> Result<Got, Refusal> {
        let make = || Dump::Desfire { card: CardA { identity: card, ats: Ats::default() }, used: 0, memory: [0; ROOM] };
        let Dump::Desfire { card, used, memory } = self.dump.renew(make) else { return Ok(Got::Lost) };
        let mut reader = a::Reader::new(Asking::new(oxiflipper_desfire::Reading::new(Memory::new(memory))));
        talk(nfc, &mut reader)?;
        if let Some(identity) = reader.identity() {
            *card = CardA { identity: *identity, ats: reader.dialog().ats().clone() };
        }
        let result = reader.result();
        let memory = reader.into_dialog().into_talk().into_memory();
        *used = memory.used();
        if memory.version().and_then(|version| version.generation()).is_none() {
            return Ok(Got::other(result));
        }
        Ok(Got::read(Family::Desfire, memory.is_whole(), result))
    }

    #[inline(never)]
    fn read_bank(&mut self, nfc: &mut dyn Nfc, card: a::Identity) -> Result<Got, Refusal> {
        self.dump = Dump::Nothing;
        let mut reader = a::Reader::new(Asking::new(oxiflipper_emv::Reading::new()));
        talk(nfc, &mut reader)?;
        let result = reader.result();
        let identity = reader.identity().copied().unwrap_or(card);
        let ats = reader.dialog().ats().clone();
        let data = reader.into_dialog().into_talk().into_card();
        if data.applications().next().is_none() && data.number().is_none() {
            return Ok(Got::other(result));
        }
        let is_whole = data.is_whole();
        self.dump.renew(|| Dump::Bank { card: CardA { identity, ats }, data });
        Ok(Got::read(Family::Emv, is_whole, result))
    }

    #[inline(never)]
    fn read_type_4(&mut self, nfc: &mut dyn Nfc, tell: Tell<'_>) -> Result<Got, Refusal> {
        let wants = (Self::has(Family::Type4), Self::has(Family::Ntag4xx));
        let make = || Dump::Type4 { rest: Tag::new(&mut []).rest(), memory: [0; MESSAGE] };
        let Dump::Type4 { rest, memory } = self.dump.renew(make) else { return Ok(Got::Lost) };
        let mut tag = Tag::new(memory);
        let mut reader = a::Reader::new(Asking::new(oxiflipper_type4::Reading::new(&mut tag)));
        let mut telling = Telling::new(tell, &mut reader, |reader: &a::Reader<Asking<_>>| {
            let tag = oxiflipper_type4::Reading::tag(reader.dialog().talk());
            tag.container.map(|_| (tag.message().len() as u32, tag.length().into()))
        });
        talk(nfc, &mut telling)?;
        let result = reader.result();
        *rest = tag.rest();
        let is_ntag = tag.version.is_some_and(|version| version.is_ntag4xx());
        let family = match wants {
            (_, true) if is_ntag => Family::Ntag4xx,
            (true, _) if tag.container.is_some() => Family::Type4,
            _ => return Ok(Got::other(result)),
        };
        Ok(Got::read(family, tag.is_whole(), result))
    }

    #[inline(never)]
    fn read_v(&mut self, nfc: &mut dyn Nfc, tell: Tell<'_>, card: oxiflipper_slix::Identity) -> Result<Got, Refusal> {
        let is_slix = Self::has(Family::Slix) && Model::of(card.tag.uid).is_some();
        if !is_slix && !Self::has(Family::Iso15693) {
            return Ok(Got::NotThis);
        }
        let make = || Dump::V { card: oxiflipper_iso15693::Card::new(), slix: is_slix.then(Slix::new) };
        let Dump::V { card, slix } = self.dump.renew(make) else { return Ok(Got::Lost) };
        let count = |card: &oxiflipper_iso15693::Card| {
            (u32::from(card.blocks()) - card.missing().count() as u32, card.blocks().into())
        };
        let (result, has_begun) = match slix {
            Some(slix) if Self::has(Family::Slix) => {
                let reading = oxiflipper_slix::Reading::new(card, slix);
                let mut reader = oxiflipper_slix::Reader::looking_for(Opening::default(), reading);
                let mut telling = Telling::new(tell, &mut reader, |reader: &oxiflipper_slix::Reader<'_, _>| {
                    reader.identity().map(|_| count(oxiflipper_slix::Reading::card(reader.dialog())))
                });
                talk(nfc, &mut telling)?;
                (reader.result(), reader.identity().is_some())
            }
            _ => {
                let mut reader = oxiflipper_iso15693::Reader::new(oxiflipper_iso15693::Reading::new(card));
                let mut telling = Telling::new(tell, &mut reader, |reader: &oxiflipper_iso15693::Reader<_>| {
                    reader.identity().map(|_| count(oxiflipper_iso15693::Reading::card(reader.dialog())))
                });
                talk(nfc, &mut telling)?;
                (reader.result(), reader.identity().is_some())
            }
        };
        if !has_begun {
            return Ok(Got::Lost);
        }
        let family = if is_slix { Family::Slix } else { Family::Iso15693 };
        Ok(Got::read(family, card.is_whole(), result))
    }

    #[inline(never)]
    fn read_felica(&mut self, nfc: &mut dyn Nfc) -> Result<Got, Refusal> {
        let make = || Dump::Felica(oxiflipper_felica::Card::new());
        let Dump::Felica(card) = self.dump.renew(make) else { return Ok(Got::Lost) };
        let mut reader = oxiflipper_felica::Reader::new(oxiflipper_felica::Reading::new(card));
        talk(nfc, &mut reader)?;
        let (result, has_begun) = (reader.result(), reader.identity().is_some());
        if !has_begun {
            return Ok(Got::Lost);
        }
        Ok(Got::read(Family::Felica, card.is_whole(), result))
    }

    #[inline(never)]
    fn read_st25tb(&mut self, nfc: &mut dyn Nfc, tell: Tell<'_>) -> Result<Got, Refusal> {
        self.dump = Dump::Nothing;
        let mut reader = oxiflipper_st25tb::Reader::new(oxiflipper_st25tb::Reading::default());
        let count = |memory: &oxiflipper_st25tb::Memory| {
            let all = u32::from(memory.model.blocks()) + 1;
            (all - memory.missing().count() as u32, all)
        };
        talk(
            nfc,
            &mut Telling::new(tell, &mut reader, |reader: &oxiflipper_st25tb::Reader<_>| {
                reader.dialog().memory().map(count)
            }),
        )?;
        let result = reader.result();
        let Some(memory) = reader.into_dialog().into_memory() else { return Ok(Got::other(result)) };
        let is_whole = memory.missing().next().is_none();
        self.dump.renew(|| Dump::St25tb(memory));
        Ok(Got::read(Family::St25tb, is_whole, result))
    }

    /// Asks who is there. None is also that the app does not want those.
    fn find(nfc: &mut dyn Nfc, way: Way) -> Result<Option<Who>, Refusal> {
        const { assert!(FAMILIES != 0, "it names no family") };
        let is_a = const {
            families(&[Family::TypeA, Family::Ultralight, Family::Desfire, Family::Ntag4xx, Family::Type4, Family::Emv])
        };
        match way {
            Way::A if FAMILIES & is_a != 0 => who(nfc, a::Reader::new(()), Who::A),
            Way::V if Self::has(Family::Slix) => {
                who(nfc, oxiflipper_slix::Reader::looking_for(Opening::default(), ()), Who::V)
            }
            Way::V if Self::has(Family::Iso15693) => who(nfc, oxiflipper_iso15693::Reader::new(()), |tag| {
                Who::V(oxiflipper_slix::Identity { tag, password: None })
            }),
            Way::B if Self::has(Family::TypeB) => who(nfc, b::Reader::new(()), Who::B),
            Way::F if Self::has(Family::Felica) => who(nfc, oxiflipper_felica::Reader::new(()), Who::F),
            Way::St25tb if Self::has(Family::St25tb) => who(nfc, oxiflipper_st25tb::Reader::new(()), Who::St25tb),
            _ => Ok(None),
        }
    }
}

fn who<C: Choosing>(
    nfc: &mut dyn Nfc,
    mut reader: Session<C, ()>,
    who: fn(C::Identity) -> Who,
) -> Result<Option<Who>, Refusal> {
    talk(nfc, &mut reader)?;
    Ok(reader.identity().filter(|_| reader.result() == Some(Ok(()))).cloned().map(who))
}
