// SPDX-License-Identifier: GPL-3.0-only

//! Looks for cards, and reads each one as the kind that gives most of those that the app wants.

use core::{convert::Infallible, future::poll_fn};

use oxiflipper_calls::Families;
use oxiflipper_desfire::Memory;
use oxiflipper_kit::{
    Family, News, Part,
    nfc::{
        Choosing, Dialog, Heard, Reader, Session, Step, Trouble, a, b,
        blocks::{Asking, Ats, CardA, CardB},
    },
};
use oxiflipper_ports::{Clock, Near, NearFault};
use oxiflipper_sandbox::apart;
use oxiflipper_slix::{Model, Opening, Slix};
use oxiflipper_type4::Tag;

use crate::{
    dump::{Dump, Held, MESSAGE, ROOM},
    shared::Shared,
};

/// Between two rounds, in milliseconds. A person notices nothing of it, and the field is off for half of the time.
const PAUSE: u64 = 50;
/// Between two looks at a card that was read.
const STAYS: u64 = 300;
/// A card that is only held badly for a moment did not leave.
const MISSES: u8 = 2;

/// The ways to ask who is there, and the families that each finds.
const WAYS: [(Way, Families); 5] = [
    (
        Way::A,
        Families::of(&[
            Family::TypeA,
            Family::Ultralight,
            Family::Desfire,
            Family::Ntag4xx,
            Family::Type4,
            Family::Emv,
        ]),
    ),
    (Way::V, Families::of(&[Family::Iso15693, Family::Slix])),
    (Way::B, Families::of(&[Family::TypeB])),
    (Way::F, Families::of(&[Family::Felica])),
    (Way::St25tb, Families::of(&[Family::St25tb])),
];

#[derive(Clone, Copy)]
enum Way {
    A,
    V,
    B,
    F,
    St25tb,
}

/// Whether anything here can find one of them. None of them is any.
pub(crate) fn can_read(families: Families) -> bool {
    WAYS.iter().any(|(_, found)| is_wanted(families, *found))
}

fn is_wanted(families: Families, found: Families) -> bool {
    families.bits() == 0 || families.bits() & found.bits() != 0
}

/// Who a card says it is, to know it again.
#[derive(Clone, Copy)]
pub(crate) enum Who {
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

/// A reader whose way through a card the app hears of.
pub(crate) struct Telling<'a, R, P> {
    pub reader: &'a mut R,
    /// How much of how much. None is that no card is there yet, or that nobody can say it.
    pub progress: P,
    pub shared: &'a Shared,
    said: Option<u8>,
}

impl<'a, R: Reader, P: Fn(&R) -> Option<(u32, u32)>> Telling<'a, R, P> {
    pub fn new(shared: &'a Shared, reader: &'a mut R, progress: P) -> Self {
        Self { reader, progress, shared, said: None }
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
            self.shared.progress(percent);
        }
    }
}

pub(crate) struct Reads<'a, N> {
    pub near: &'a mut N,
    pub shared: &'a Shared,
    pub clock: &'a dyn Clock,
    pub held: &'a mut Held,
    pub families: Families,
}

impl<N: Near> Reads<'_, N> {
    /// Goes on until the chip fails.
    pub async fn run(&mut self) -> Result<Infallible, NearFault> {
        loop {
            if let Some(who) = self.held.there {
                self.stay(who).await?;
                self.held.there = None;
                self.shared.tell(News::Gone(Part::Nfc));
            }
            // An app that does not listen gets no more cards, and loses none.
            poll_fn(|cx| if self.shared.has_room(cx.waker()) { ().into() } else { core::task::Poll::Pending }).await;
            for (way, found) in WAYS {
                if is_wanted(self.families, found)
                    && let Some(who) = self.look(way).await?
                    && self.take(who).await?
                {
                    break;
                }
            }
            if self.held.there.is_none() {
                self.clock.sleep(PAUSE).await;
            }
        }
    }

    /// Until this card is not there any more.
    async fn stay(&mut self, who: Who) -> Result<(), NearFault> {
        let mut misses = 0;
        while misses < MISSES {
            self.clock.sleep(if misses == 0 { STAYS } else { PAUSE }).await;
            match self.look(who.way()).await? {
                Some(now) if who.is_same(&now) => misses = 0,
                _ => misses += 1,
            }
        }
        Ok(())
    }

    async fn who<C: Choosing>(
        &mut self,
        mut reader: Session<C, ()>,
        who: fn(C::Identity) -> Who,
    ) -> Result<Option<Who>, NearFault> {
        self.near.talk(&mut reader).await?;
        Ok(reader.identity().filter(|_| reader.result() == Some(Ok(()))).cloned().map(who))
    }

    async fn look(&mut self, way: Way) -> Result<Option<Who>, NearFault> {
        match way {
            Way::A => self.who(a::Reader::new(()), Who::A).await,
            Way::V => self.who(oxiflipper_slix::Reader::looking_for(Opening::default(), ()), Who::V).await,
            Way::B => self.who(b::Reader::new(()), Who::B).await,
            Way::F => self.who(oxiflipper_felica::Reader::new(()), Who::F).await,
            Way::St25tb => self.who(oxiflipper_st25tb::Reader::new(()), Who::St25tb).await,
        }
    }

    /// Reads this card and tells the app, or says that it is none for it.
    async fn take(&mut self, who: Who) -> Result<bool, NearFault> {
        self.held.card = None;
        let got = match who {
            Who::A(card) => apart(|| self.read_a(card)).await?,
            Who::V(card) => apart(|| self.read_v(card)).await?,
            Who::B(card) => {
                self.held.dump = if card.has_blocks() { Dump::BlocksB(CardB(card)) } else { Dump::B(card) };
                Got::read(Family::TypeB, true, Some(Ok(())))
            }
            Who::F(_) => apart(|| self.read_felica()).await?,
            Who::St25tb(_) => apart(|| self.read_st25tb()).await?,
        };
        self.shared.forget_progress();
        let Got::Read { family, is_whole, trouble } = got else { return Ok(false) };
        let Some(card) = self.held.dump.card(family) else { return Ok(false) };
        (self.held.card, self.held.there) = (Some(card), Some(who));
        self.shared.tell(match (is_whole, trouble) {
            (true, None) => News::Card(card),
            _ => News::ReadInPart(card, trouble),
        });
        Ok(true)
    }

    fn wants(&self, family: Family) -> bool {
        is_wanted(self.families, Families::of(&[family]))
    }

    async fn talk<C: Choosing, D: Dialog<C::Identity>>(
        &mut self,
        reader: &mut Session<C, D>,
        progress: impl Fn(&Session<C, D>) -> Option<(u32, u32)>,
    ) -> Result<(), NearFault> {
        self.near.talk(&mut Telling::new(self.shared, reader, progress)).await
    }

    async fn read_a(&mut self, card: a::Identity) -> Result<Got, NearFault> {
        // From the one that gives most. The next one starts from nothing, so none is in the way of another.
        if card.sak == 0 && self.wants(Family::Ultralight) {
            let got = apart(|| self.read_ultralight()).await?;
            if !matches!(got, Got::NotThis) {
                return Ok(got);
            }
        }
        if card.has_blocks() {
            if self.wants(Family::Desfire) {
                let got = apart(|| self.read_desfire(card)).await?;
                if !matches!(got, Got::NotThis) {
                    return Ok(got);
                }
            }
            if self.wants(Family::Emv) {
                let got = apart(|| self.read_bank(card)).await?;
                if !matches!(got, Got::NotThis) {
                    return Ok(got);
                }
            }
            if self.wants(Family::Type4) || self.wants(Family::Ntag4xx) {
                let got = apart(|| self.read_type_4()).await?;
                if !matches!(got, Got::NotThis) {
                    return Ok(got);
                }
            }
        }
        if !self.wants(Family::TypeA) {
            return Ok(Got::NotThis);
        }
        if !card.has_blocks() {
            self.held.dump = Dump::A(card);
            return Ok(Got::read(Family::TypeA, true, Some(Ok(()))));
        }
        let mut reader = a::Reader::new(Asking::new(()));
        self.near.talk(&mut reader).await?;
        let result = reader.result();
        let identity = reader.identity().copied().unwrap_or(card);
        self.held.dump = match result {
            Some(Ok(())) => Dump::Blocks(CardA { identity, ats: reader.dialog().ats().clone() }),
            _ => Dump::A(identity),
        };
        Ok(Got::read(Family::TypeA, true, result))
    }

    async fn read_ultralight(&mut self) -> Result<Got, NearFault> {
        let make = || Dump::Ultralight(oxiflipper_ultralight::Card::new());
        let Dump::Ultralight(card) = self.held.dump.renew(make) else { return Ok(Got::Lost) };
        let mut reader = a::Reader::new(oxiflipper_ultralight::Reading::new(card));
        let mut telling = Telling::new(self.shared, &mut reader, |reader: &a::Reader<_>| {
            let card = oxiflipper_ultralight::Reading::card(reader.dialog());
            reader.identity().map(|_| (card.known().into(), card.total().into()))
        });
        self.near.talk(&mut telling).await?;
        let result = reader.result();
        if card.is_empty() || result == Some(Err(Trouble::OtherKind)) {
            return Ok(Got::other(result));
        }
        Ok(Got::read(Family::Ultralight, card.is_whole(), result))
    }

    async fn read_desfire(&mut self, card: a::Identity) -> Result<Got, NearFault> {
        let make = || Dump::Desfire { card: CardA { identity: card, ats: Ats::default() }, used: 0, memory: [0; ROOM] };
        let Dump::Desfire { card, used, memory } = self.held.dump.renew(make) else { return Ok(Got::Lost) };
        let mut reader = a::Reader::new(Asking::new(oxiflipper_desfire::Reading::new(Memory::new(memory))));
        self.near.talk(&mut reader).await?;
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

    async fn read_bank(&mut self, card: a::Identity) -> Result<Got, NearFault> {
        self.held.dump = Dump::Nothing;
        let mut reader = a::Reader::new(Asking::new(oxiflipper_emv::Reading::new()));
        self.near.talk(&mut reader).await?;
        let result = reader.result();
        let identity = reader.identity().copied().unwrap_or(card);
        let ats = reader.dialog().ats().clone();
        let data = reader.into_dialog().into_talk().into_card();
        if data.applications().next().is_none() && data.number().is_none() {
            return Ok(Got::other(result));
        }
        let is_whole = data.is_whole();
        self.held.dump.renew(|| Dump::Bank { card: CardA { identity, ats }, data });
        Ok(Got::read(Family::Emv, is_whole, result))
    }

    async fn read_type_4(&mut self) -> Result<Got, NearFault> {
        let wants = (self.wants(Family::Type4), self.wants(Family::Ntag4xx));
        let make = || Dump::Type4 { rest: Tag::new(&mut []).rest(), memory: [0; MESSAGE] };
        let Dump::Type4 { rest, memory } = self.held.dump.renew(make) else { return Ok(Got::Lost) };
        let mut tag = Tag::new(memory);
        let mut reader = a::Reader::new(Asking::new(oxiflipper_type4::Reading::new(&mut tag)));
        let mut telling = Telling::new(self.shared, &mut reader, |reader: &a::Reader<Asking<_>>| {
            let tag = oxiflipper_type4::Reading::tag(reader.dialog().talk());
            tag.container.map(|_| (tag.message().len() as u32, tag.length().into()))
        });
        self.near.talk(&mut telling).await?;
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

    async fn read_v(&mut self, card: oxiflipper_slix::Identity) -> Result<Got, NearFault> {
        let is_slix = self.wants(Family::Slix) && Model::of(card.tag.uid).is_some();
        if !is_slix && !self.wants(Family::Iso15693) {
            return Ok(Got::NotThis);
        }
        let make = || Dump::V { card: oxiflipper_iso15693::Card::new(), slix: is_slix.then(Slix::new) };
        let Dump::V { card, slix } = self.held.dump.renew(make) else { return Ok(Got::Lost) };
        let count = |card: &oxiflipper_iso15693::Card| {
            (u32::from(card.blocks()) - card.missing().count() as u32, card.blocks().into())
        };
        let (result, has_begun) = match slix {
            Some(slix) => {
                let reading = oxiflipper_slix::Reading::new(card, slix);
                let mut reader = oxiflipper_slix::Reader::looking_for(Opening::default(), reading);
                let mut telling = Telling::new(self.shared, &mut reader, |reader: &oxiflipper_slix::Reader<'_, _>| {
                    reader.identity().map(|_| count(oxiflipper_slix::Reading::card(reader.dialog())))
                });
                self.near.talk(&mut telling).await?;
                (reader.result(), reader.identity().is_some())
            }
            None => {
                let mut reader = oxiflipper_iso15693::Reader::new(oxiflipper_iso15693::Reading::new(card));
                let mut telling = Telling::new(self.shared, &mut reader, |reader: &oxiflipper_iso15693::Reader<_>| {
                    reader.identity().map(|_| count(oxiflipper_iso15693::Reading::card(reader.dialog())))
                });
                self.near.talk(&mut telling).await?;
                (reader.result(), reader.identity().is_some())
            }
        };
        if !has_begun {
            return Ok(Got::Lost);
        }
        let family = if is_slix { Family::Slix } else { Family::Iso15693 };
        Ok(Got::read(family, card.is_whole(), result))
    }

    async fn read_felica(&mut self) -> Result<Got, NearFault> {
        let make = || Dump::Felica(oxiflipper_felica::Card::new());
        let Dump::Felica(card) = self.held.dump.renew(make) else { return Ok(Got::Lost) };
        let mut reader = oxiflipper_felica::Reader::new(oxiflipper_felica::Reading::new(card));
        self.near.talk(&mut reader).await?;
        let (result, has_begun) = (reader.result(), reader.identity().is_some());
        if !has_begun {
            return Ok(Got::Lost);
        }
        Ok(Got::read(Family::Felica, card.is_whole(), result))
    }

    async fn read_st25tb(&mut self) -> Result<Got, NearFault> {
        self.held.dump = Dump::Nothing;
        let mut reader = oxiflipper_st25tb::Reader::new(oxiflipper_st25tb::Reading::default());
        let count = |memory: &oxiflipper_st25tb::Memory| {
            let all = u32::from(memory.model.blocks()) + 1;
            (all - memory.missing().count() as u32, all)
        };
        self.talk(&mut reader, |reader| reader.dialog().memory().map(count)).await?;
        let result = reader.result();
        let Some(memory) = reader.into_dialog().into_memory() else { return Ok(Got::other(result)) };
        let is_whole = memory.missing().next().is_none();
        self.held.dump.renew(|| Dump::St25tb(memory));
        Ok(Got::read(Family::St25tb, is_whole, result))
    }
}
