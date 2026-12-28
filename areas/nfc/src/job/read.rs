// SPDX-License-Identifier: GPL-3.0-only

//! Finds a card on the back, and reads it as the kind that gives most, or as the one that the person chose.

use oxiflipper_desfire::Memory;
use oxiflipper_known_cards::{calypso, type4::tmoney};
use oxiflipper_nfc::blocks::{Asking, Ats, CardA, CardB};
use oxiflipper_nfc::{Trouble as Loss, a, b};
use oxiflipper_ports::Near;
use oxiflipper_slix::{Opening, Slix};
use oxiflipper_st25tb as st25tb;
use oxiflipper_tags::Hearing;
use oxiflipper_type4::Tag;

use super::{Air, Trouble};
use crate::{
    card::{Classic, Kind},
    held::{Dump, MESSAGE, ROOM},
    part::{Cards, Family, only, takes},
    said,
    work::{As, Found, Place},
};

/// A reading that is over sooner is not worth a screen of its own.
const SHORT: u64 = 300;
/// For how long something has to be there, and not be understood, before a person hears of it.
const PATIENCE: u64 = 2000;

/// The ways to ask who is there.
#[derive(Clone, Copy)]
pub(super) enum Way {
    A,
    V,
    B,
    F,
    St25tb,
}

/// Who is there, with the number that it has there.
pub(super) enum Root {
    A(a::Identity),
    V([u8; 8]),
    B(b::Identity),
    F([u8; 8]),
    St25tb([u8; 8]),
}

impl Root {
    /// Whose part of the area reads it. Without commands it is most likely a tag.
    fn family(&self) -> Family {
        match self {
            Self::A(card) if card.has_blocks() => Family::Blocks,
            Self::A(_) => Family::Ultralight,
            Self::B(_) => Family::Blocks,
            Self::V(_) => Family::V,
            Self::F(_) => Family::Felica,
            Self::St25tb(_) => Family::St25tb,
        }
    }
}

/// How the talk went, and who was there.
type Looked = (Option<Result<(), Loss>>, Option<Root>);

pub(super) enum End {
    /// All that it gives. The kind is there when the memory does not say it.
    Read(Option<Kind>),
    /// It is a card of another kind.
    NotThis,
    /// It left, or cannot be understood.
    Lost,
}

/// What a person hears while there is nothing to read.
#[derive(Default)]
struct Waiting {
    since: Option<u64>,
    said: Option<bool>,
    /// A reading began, so the card has to come back.
    has_begun: bool,
}

impl Waiting {
    async fn hear<N: Near>(&mut self, is_there: bool, air: &Air<'_, N>) {
        let now = air.clock.now();
        self.since = is_there.then(|| self.since.unwrap_or(now));
        let is_unclear = self.since.is_some_and(|since| now - since >= PATIENCE);
        if self.said.replace(is_unclear) == Some(is_unclear) {
            return;
        }
        air.say(match (self.has_begun, is_unclear) {
            (true, true) => Found::Place(Place::Unclear),
            (true, false) => Found::Place(Place::Away),
            (false, true) => Found::Hearing(Hearing::Something),
            (false, false) => Found::Hearing(Hearing::Nothing),
        })
        .await;
    }
}

/// How it ended to wait for a card.
pub(super) enum Read {
    /// It is in the memory, with what it is when that does not say it.
    Card(Option<Kind>),
    /// Another part reads such a card.
    Near(Family),
    Nobody,
}

/// The cards that this version only knows by name, by what they answer.
pub(super) const fn classic(sak: u8) -> Option<Kind> {
    Some(Kind::Classic(match sak {
        0x09 => Classic::Mini,
        0x08 | 0x28 | 0x88 => Classic::K1,
        0x19 => Classic::K2,
        0x18 | 0x38 => Classic::K4,
        _ => return None,
    }))
}

pub(super) const fn classic_of(card: &a::Identity) -> Kind {
    match classic(card.sak) {
        Some(kind) => kind,
        None => Kind::Classic(Classic::K1),
    }
}

impl<N: Near> Air<'_, N> {
    /// Waits for a card and reads it, until this time when there is one. What was read is in the memory, also when the
    /// person stopped it.
    pub async fn read<C: Cards>(
        &mut self,
        ways: As,
        goes_on: bool,
        until: Option<u64>,
        dump: &mut Dump,
    ) -> Result<Read, Trouble> {
        let all: &[Way] = match ways {
            As::Best => &[Way::A, Way::V, Way::B, Way::F, Way::St25tb],
            As::Ultralight | As::Bank | As::Desfire | As::Plus | As::Ntag4xx | As::Type4 | As::A | As::BlocksA => {
                &[Way::A]
            }
            As::Slix | As::V => &[Way::V],
            As::B | As::BlocksB => &[Way::B],
            As::Felica => &[Way::F],
            As::St25tb => &[Way::St25tb],
        };
        let mut waiting = Waiting { has_begun: goes_on, ..Waiting::default() };
        if goes_on {
            if let End::Read(kind) =
                only!(takes::<C>(Family::Ultralight), self.go_on(dump)).unwrap_or(Ok(End::NotThis))?
            {
                return Ok(Read::Card(kind));
            }
        } else {
            *dump = Dump::Nothing;
        }
        loop {
            let mut is_there = false;
            for way in all {
                let root = self.look::<C>(*way).await?;
                let Some(root) = root.unwrap_or_else(|()| {
                    is_there = true;
                    None
                }) else {
                    continue;
                };
                let family = root.family();
                if ways == As::Best && !C::CARDS.has(family) {
                    return Ok(Read::Near(family));
                }
                match self.read_as::<C>(root, ways, dump).await? {
                    End::Read(kind) => return Ok(Read::Card(kind)),
                    End::NotThis => is_there = true,
                    End::Lost => waiting.has_begun |= !matches!(dump, Dump::Nothing),
                }
            }
            waiting.hear(is_there, self).await;
            if until.is_some_and(|until| self.clock.now() >= until) {
                return Ok(Read::Nobody);
            }
            self.sleep(50).await?;
        }
    }

    /// Who is there. An error is for something that nobody understands.
    pub(super) async fn look<C: Cards>(&mut self, way: Way) -> Result<Result<Option<Root>, ()>, Trouble> {
        let (result, root) = match way {
            Way::A => only!(C::LOOKS.has(Family::Ultralight), self.look_a()).transpose()?.unwrap_or_default(),
            Way::V => only!(C::LOOKS.has(Family::V), self.look_v()).transpose()?.unwrap_or_default(),
            Way::B => only!(C::LOOKS.has(Family::Blocks), self.look_b()).transpose()?.unwrap_or_default(),
            Way::F => only!(C::LOOKS.has(Family::Felica), self.look_f()).transpose()?.unwrap_or_default(),
            Way::St25tb => only!(C::LOOKS.has(Family::St25tb), self.look_st25tb()).transpose()?.unwrap_or_default(),
        };
        Ok(match result {
            Some(Ok(())) => Ok(root),
            None | Some(Err(Loss::Gone)) => Ok(None),
            Some(Err(_)) => Err(()),
        })
    }

    async fn look_a(&mut self) -> Result<Looked, Trouble> {
        let mut reader = a::Reader::new(());
        self.talk(&mut reader).await?;
        Ok((reader.result(), reader.identity().copied().map(Root::A)))
    }

    async fn look_v(&mut self) -> Result<Looked, Trouble> {
        // Without a password it still hears that a hidden tag is there.
        let mut reader = oxiflipper_slix::Reader::looking_for(Opening::default(), ());
        self.talk(&mut reader).await?;
        Ok((reader.result(), reader.identity().map(|card| Root::V(card.tag.uid))))
    }

    async fn look_b(&mut self) -> Result<Looked, Trouble> {
        let mut reader = b::Reader::new(());
        self.talk(&mut reader).await?;
        Ok((reader.result(), reader.identity().copied().map(Root::B)))
    }

    async fn look_f(&mut self) -> Result<Looked, Trouble> {
        let mut reader = oxiflipper_felica::Reader::new(());
        self.talk(&mut reader).await?;
        Ok((reader.result(), reader.identity().map(|card| Root::F(card.idm))))
    }

    async fn look_st25tb(&mut self) -> Result<Looked, Trouble> {
        let mut reader = st25tb::Reader::new(());
        self.talk(&mut reader).await?;
        Ok((reader.result(), reader.identity().map(|card| Root::St25tb(card.uid))))
    }

    async fn read_as<C: Cards>(&mut self, root: Root, ways: As, dump: &mut Dump) -> Result<End, Trouble> {
        Ok(match root {
            Root::A(card) => return self.read_a::<C>(card, ways, dump).await,
            Root::B(card) => match (ways, card.has_blocks()) {
                (As::BlocksB, false) => End::NotThis,
                (As::Best, true) => {
                    only!(takes::<C>(Family::Blocks), self.read_calypso(card, dump)).unwrap_or(Ok(End::NotThis))?
                }
                (As::BlocksB, true) => {
                    *dump = Dump::BlocksB(CardB(card));
                    End::Read(None)
                }
                _ => {
                    *dump = Dump::B(card);
                    End::Read(None)
                }
            },
            Root::V(uid) => {
                let is_slix = ways != As::V && oxiflipper_slix::Model::of(uid).is_some();
                if ways == As::Slix && !is_slix {
                    End::NotThis
                } else {
                    only!(takes::<C>(Family::V), self.read_v(is_slix, dump)).unwrap_or(Ok(End::NotThis))?
                }
            }
            Root::F(_) => only!(takes::<C>(Family::Felica), self.read_felica(dump)).unwrap_or(Ok(End::NotThis))?,
            Root::St25tb(_) => only!(takes::<C>(Family::St25tb), self.read_st25tb(dump)).unwrap_or(Ok(End::NotThis))?,
        })
    }

    pub(super) async fn read_a<C: Cards>(
        &mut self,
        card: a::Identity,
        ways: As,
        dump: &mut Dump,
    ) -> Result<End, Trouble> {
        let is_best = ways == As::Best;
        if ways == As::A {
            *dump = Dump::A(card);
            return Ok(End::Read(None));
        }
        if !card.has_blocks() {
            if card.sak == 0 && (is_best || ways == As::Ultralight) {
                *dump = Dump::Ultralight(oxiflipper_ultralight::Card::new());
                match only!(takes::<C>(Family::Ultralight), self.go_on(dump)).unwrap_or(Ok(End::NotThis))? {
                    End::NotThis if is_best => {}
                    end => return Ok(end),
                }
            }
            if !is_best {
                return Ok(End::NotThis);
            }
            *dump = Dump::A(card);
            return Ok(End::Read(classic(card.sak)));
        }
        // From the one that gives most. The next one starts from nothing, so none is in the way of another.
        for kind in [As::Desfire, As::Bank, As::Type4] {
            if !is_best && ways != kind && !(ways == As::Ntag4xx && kind == As::Type4) {
                continue;
            }
            let end = match kind {
                As::Desfire => {
                    only!(takes::<C>(Family::Desfire), self.read_desfire(card, dump)).unwrap_or(Ok(End::NotThis))?
                }
                As::Bank => only!(takes::<C>(Family::Bank), self.read_bank(card, dump)).unwrap_or(Ok(End::NotThis))?,
                As::Type4 => only!(takes::<C>(Family::Type4), self.read_type_4(dump)).unwrap_or(Ok(End::NotThis))?,
                _ => End::NotThis,
            };
            match end {
                End::NotThis if is_best => {}
                end => return Ok(end),
            }
        }
        only!(takes::<C>(Family::Blocks), self.read_blocks::<C>(card, ways, dump)).unwrap_or_else(|| {
            *dump = Dump::A(card);
            Ok(End::Read(None))
        })
    }

    /// One that takes commands, and of which nobody knows more than how it says that.
    async fn read_blocks<C: Cards>(&mut self, card: a::Identity, ways: As, dump: &mut Dump) -> Result<End, Trouble> {
        let mut reader = a::Reader::new(Asking::new(()));
        self.talk(&mut reader).await?;
        let Some(identity) = reader.identity().copied().filter(|_| reader.result() == Some(Ok(()))) else {
            return Ok(End::Lost);
        };
        let ats = reader.dialog().ats().clone();
        if ways == As::Best && tmoney::is_likely(&ats) {
            return self.read_tmoney(CardA { identity, ats }, dump).await;
        }
        *dump = Dump::Blocks(CardA { identity, ats });
        let is_plus = matches!(said::kind_of::<C>(dump), Kind::Plus(_));
        Ok(match ways {
            As::Best if !is_plus => End::Read(classic(card.sak)),
            As::Plus if !is_plus => End::NotThis,
            As::Best | As::BlocksA | As::Plus => End::Read(None),
            _ => End::NotThis,
        })
    }

    /// Reads what is still missing of the tag in hand, as often as it is put back.
    async fn go_on(&mut self, dump: &mut Dump) -> Result<End, Trouble> {
        let Dump::Ultralight(card) = dump else { return Ok(End::Lost) };
        let mut from = self.clock.now() + SHORT;
        let mut losing = Losing::default();
        loop {
            let mut reader = a::Reader::new(oxiflipper_ultralight::Reading::new(card));
            let mut telling = self.telling(&mut reader, from, |reader| {
                let card = reader.dialog().card();
                reader.identity().map(|_| (card.known().into(), card.total().into()))
            });
            self.talk(&mut telling).await?;
            let loss = match reader.result() {
                Some(Ok(())) => return Ok(End::Read(None)),
                Some(Err(Loss::OtherKind)) => return Ok(End::NotThis),
                Some(Err(loss)) => loss,
                None => Loss::Gone,
            };
            if card.is_empty() {
                return Ok(if loss == Loss::Gone { End::Lost } else { End::NotThis });
            }
            losing.wait(loss, self).await?;
            // The card is back as soon as something comes in.
            from = 0;
        }
    }

    async fn read_desfire(&mut self, card: a::Identity, dump: &mut Dump) -> Result<End, Trouble> {
        *dump = Dump::Desfire { card: CardA { identity: card, ats: Ats::default() }, used: 0, memory: [0; ROOM] };
        let Dump::Desfire { card, used, memory } = dump else { return Ok(End::Lost) };
        let mut reader = a::Reader::new(Asking::new(oxiflipper_desfire::Reading::new(Memory::new(memory))));
        let from = self.clock.now() + SHORT;
        let mut telling = self.telling(&mut reader, from, |reader| {
            // What a DESFire gives shows early, and only then it is worth saying that one is read.
            reader.dialog().talk().memory().version()?.generation().map(|_| (0, 0))
        });
        let talked = self.talk(&mut telling).await;
        if let Some(identity) = reader.identity() {
            *card = CardA { identity: *identity, ats: reader.dialog().ats().clone() };
        }
        let result = reader.result();
        let memory = reader.into_dialog().into_talk().into_memory();
        *used = memory.used();
        let is_one = memory.version().is_some_and(|version| version.generation().is_some());
        if !is_one {
            *dump = Dump::Nothing;
        }
        talked?;
        Ok(match (is_one, result) {
            (_, Some(Err(Loss::Gone)) | None) => End::Lost,
            (true, _) => End::Read(None),
            (false, _) => End::NotThis,
        })
    }

    async fn read_bank(&mut self, card: a::Identity, dump: &mut Dump) -> Result<End, Trouble> {
        *dump = Dump::Nothing;
        let mut reader = a::Reader::new(Asking::new(oxiflipper_emv::Reading::new()));
        let from = self.clock.now() + SHORT;
        let mut telling =
            self.telling(&mut reader, from, |reader| reader.dialog().talk().card().application().map(|_| (0, 0)));
        let talked = self.talk(&mut telling).await;
        let result = reader.result();
        let identity = reader.identity().copied().unwrap_or(card);
        let ats = reader.dialog().ats().clone();
        let data = reader.into_dialog().into_talk().into_card();
        let is_one = data.applications().next().is_some() || data.number().is_some();
        if is_one {
            *dump = Dump::Bank { card: CardA { identity, ats }, data };
        }
        talked?;
        Ok(match (is_one, result) {
            (_, Some(Err(Loss::Gone)) | None) => End::Lost,
            (true, _) => End::Read(None),
            (false, _) => End::NotThis,
        })
    }

    /// It says its balance to whoever asks, and nothing else that anybody knows of.
    async fn read_tmoney(&mut self, card: CardA, dump: &mut Dump) -> Result<End, Trouble> {
        let mut reader = a::Reader::new(Asking::new(tmoney::Reading::default()));
        self.talk(&mut reader).await?;
        *dump = match (reader.dialog().talk().balance(), reader.result()) {
            (Some(balance), _) => Dump::TMoney { card, balance },
            (None, None | Some(Err(Loss::Gone))) => return Ok(End::Lost),
            (None, Some(_)) => Dump::Blocks(card),
        };
        Ok(End::Read(None))
    }

    /// Any card of type B could be one for transport, and only its records say it.
    async fn read_calypso(&mut self, card: b::Identity, dump: &mut Dump) -> Result<End, Trouble> {
        *dump = Dump::Nothing;
        let mut reader = b::Reader::new(Asking::new(calypso::Reading::default()));
        let from = self.clock.now() + SHORT;
        let mut telling =
            self.telling(&mut reader, from, |reader| reader.dialog().talk().memory().network().map(|_| (0, 0)));
        let talked = self.talk(&mut telling).await;
        let result = reader.result();
        let card = CardB(reader.identity().copied().unwrap_or(card));
        let memory = reader.into_dialog().into_talk().into_memory();
        let is_one = memory.network().is_some();
        if is_one {
            *dump = Dump::Calypso { card: CardB(card.0), memory };
        }
        talked?;
        if matches!(result, None | Some(Err(Loss::Gone))) {
            return Ok(End::Lost);
        }
        if !is_one {
            *dump = Dump::BlocksB(card);
        }
        Ok(End::Read(None))
    }

    async fn read_type_4(&mut self, dump: &mut Dump) -> Result<End, Trouble> {
        *dump = Dump::Type4 { rest: Tag::new(&mut []).rest(), memory: [0; MESSAGE] };
        let Dump::Type4 { rest, memory } = dump else { return Ok(End::Lost) };
        let mut tag = Tag::new(memory);
        let mut from = self.clock.now() + SHORT;
        let mut losing = Losing::default();
        let end = loop {
            let mut reader = a::Reader::new(Asking::new(oxiflipper_type4::Reading::new(&mut tag)));
            let mut telling = self.telling(&mut reader, from, |reader| {
                let tag = reader.dialog().talk().tag();
                reader.identity().map(|_| (tag.message().len() as u32, tag.length().into()))
            });
            let talked = self.talk(&mut telling).await;
            let result = reader.result();
            *rest = tag.rest();
            talked?;
            let is_one = tag.container.is_some() || tag.version.is_some_and(|version| version.is_ntag4xx());
            match result {
                Some(Ok(())) if is_one => break End::Read(None),
                None | Some(Err(Loss::Gone)) if !is_one => break End::Lost,
                _ if !is_one => break End::NotThis,
                Some(Err(loss)) => losing.wait(loss, self).await?,
                None | Some(Ok(())) => losing.wait(Loss::Gone, self).await?,
            }
            from = 0;
        };
        if !matches!(end, End::Read(_)) {
            *dump = Dump::Nothing;
        }
        Ok(end)
    }

    async fn read_v(&mut self, is_slix: bool, dump: &mut Dump) -> Result<End, Trouble> {
        *dump = Dump::V { card: oxiflipper_iso15693::Card::new(), slix: is_slix.then(Slix::new) };
        let Dump::V { card, slix } = dump else { return Ok(End::Lost) };
        let from = self.clock.now() + SHORT;
        let count = |card: &oxiflipper_iso15693::Card| {
            (u32::from(card.blocks()) - card.missing().count() as u32, card.blocks().into())
        };
        let result = match slix {
            Some(slix) => {
                let reading = oxiflipper_slix::Reading::new(card, slix);
                let mut reader = oxiflipper_slix::Reader::looking_for(Opening::default(), reading);
                let mut telling =
                    self.telling(&mut reader, from, |reader| reader.identity().map(|_| count(reader.dialog().card())));
                self.talk(&mut telling).await?;
                reader.result()
            }
            None => {
                let mut reader = oxiflipper_iso15693::Reader::new(oxiflipper_iso15693::Reading::new(card));
                let mut telling =
                    self.telling(&mut reader, from, |reader| reader.identity().map(|_| count(reader.dialog().card())));
                self.talk(&mut telling).await?;
                reader.result()
            }
        };
        Ok(if result == Some(Ok(())) { End::Read(None) } else { End::Lost })
    }

    async fn read_felica(&mut self, dump: &mut Dump) -> Result<End, Trouble> {
        *dump = Dump::Felica(oxiflipper_felica::Card::new());
        let Dump::Felica(card) = dump else { return Ok(End::Lost) };
        let from = self.clock.now() + SHORT;
        let mut reader = oxiflipper_felica::Reader::new(oxiflipper_felica::Reading::new(card));
        let mut telling = self.telling(&mut reader, from, |reader| reader.identity().map(|_| (0, 0)));
        self.talk(&mut telling).await?;
        Ok(if reader.result() == Some(Ok(())) { End::Read(None) } else { End::Lost })
    }

    async fn read_st25tb(&mut self, dump: &mut Dump) -> Result<End, Trouble> {
        *dump = Dump::Nothing;
        let mut reader = st25tb::Reader::new(st25tb::Reading::default());
        let talked = self.talk(&mut reader).await;
        let result = reader.result();
        let memory = reader.into_dialog().into_memory();
        let is_one = memory.is_some();
        if let Some(memory) = memory {
            *dump = Dump::St25tb(memory);
        }
        talked?;
        Ok(match (is_one, result) {
            (true, Some(Ok(()))) => End::Read(None),
            (false, Some(Err(Loss::OtherKind) | Ok(()))) => End::NotThis,
            _ => End::Lost,
        })
    }
}

/// A card that has to come back, or that is there and says nothing that makes sense.
#[derive(Default)]
pub(super) struct Losing {
    since: Option<u64>,
    said: Option<Place>,
}

impl Losing {
    /// Says it when there is something new to say, and waits a moment.
    pub async fn wait<N: Near>(&mut self, loss: Loss, air: &Air<'_, N>) -> Result<(), Trouble> {
        let now = air.clock.now();
        let place = match loss {
            Loss::Gone => Place::Away,
            Loss::OtherCard => Place::Another,
            _ => {
                let since = *self.since.get_or_insert(now);
                if now - since < PATIENCE { Place::Here } else { Place::Unclear }
            }
        };
        if matches!(place, Place::Away | Place::Another) {
            self.since = None;
        }
        if self.said.replace(place) != Some(place) {
            air.say(Found::Place(place)).await;
        }
        air.sleep(50).await
    }
}
