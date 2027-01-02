// SPDX-License-Identifier: GPL-3.0-only

//! What a program that knows cards asks of one directly: in which ways it answers, one page of it, or bytes just as they are.

use oxiflipper_nfc::{Cycles, Heard, Protocol, Reader, Scan, Step, Trouble as Loss, a};
use oxiflipper_ports::Near;
use oxiflipper_ultralight::{OnePage, Secret, Write};

use super::{
    Air, Trouble,
    copy::Only,
    line::{Chosen, Script, Turn},
    read::{End, Root, Way, classic},
};
use crate::{
    card::{Kind, Uid},
    held::Dump,
    part::{Cards, Every, Family, Pages, only, takes},
    said,
    work::{Answers, As, Exchange, Found, How, Paged, Roots, Speaks, Talked, Written, number},
};

/// How long a person has to put the card there, in seconds.
pub(crate) const PATIENCE: u32 = 30;
/// It can be the air, but it is not that again and again.
const TRIES: u8 = 3;

/// Who is there, before anybody asks what stands on that.
struct There {
    speaks: Speaks,
    /// The one of type A.
    card: Option<a::Identity>,
    has_blocks_b: bool,
}

/// Tries every protocol once, in the order that [`Scan`] knows. A card has to come within so many seconds, or whenever it
/// does with 0. What some protocols need is in another part, which goes on with what was scanned.
pub(super) async fn scan<C: Cards, N: Near>(
    air: &mut Air<'_, N>,
    seconds: u32,
    scanned: Option<&Speaks>,
    dump: &mut Dump,
) -> Result<Found, Trouble> {
    let there = match scanned {
        None => only!(takes::<C>(Family::Ultralight), air.who_is_there::<C>(seconds)),
        Some(speaks) => only!(takes::<C>(Family::Blocks), air.still_there(speaks)),
    };
    let Some(There { mut speaks, card, has_blocks_b }) = there.transpose()?.flatten() else {
        return Ok(if scanned.is_some() { Found::Scanned(None) } else { Found::NoCard });
    };
    while let Some(protocol) = speaks.scan.next() {
        let is_there = match (protocol, card) {
            (Protocol::Iso14443_4b, _) => has_blocks_b,
            (Protocol::Slix, _) => number(&speaks.roots, protocol)
                .and_then(|uid| uid.bytes().try_into().ok())
                .is_some_and(|uid| oxiflipper_slix::Model::of(uid).is_some()),
            (_, Some(card)) => match air.speaks::<C>(protocol, card, dump).await? {
                Some(is_there) => is_there,
                None => return Ok(Found::Scanned(Some(speaks))),
            },
            (_, None) => false,
        };
        speaks.scan.tried(is_there);
    }
    Ok(Found::Speaks(speaks))
}

/// How to ask for one that stands on no other.
const fn way_of(protocol: Protocol) -> Option<Way> {
    Some(match protocol {
        Protocol::Iso14443_3a => Way::A,
        Protocol::Iso14443_3b => Way::B,
        Protocol::Iso15693_3 => Way::V,
        Protocol::Felica => Way::F,
        Protocol::St25tb => Way::St25tb,
        _ => return None,
    })
}

/// It has nothing to say, and keeps the field on.
struct Quiet;

impl Reader for Quiet {
    fn next(&mut self) -> Step<'_> {
        Step::Wait(Cycles::millis(500))
    }

    fn heard(&mut self, _: Heard<'_>) {}
}

/// Only the field, until it is stopped.
pub(super) async fn field<N: Near>(air: &mut Air<'_, N>) -> Result<(), Trouble> {
    loop {
        air.talk(&mut Quiet).await?;
    }
}

impl<N: Near> Air<'_, N> {
    /// Asks for every kind in turn until one is there and all others had theirs. None is when none came.
    async fn who_is_there<C: Cards>(&mut self, seconds: u32) -> Result<Option<There>, Trouble> {
        let until = (seconds > 0).then(|| self.clock.now() + u64::from(seconds) * 1000);
        let (mut scan, mut roots) = (Scan::new(), Roots::default());
        let (mut card, mut has_blocks_b) = (None, false);
        while let Some((protocol, way)) = scan.next().and_then(|protocol| Some((protocol, way_of(protocol)?))) {
            let root = self.look::<C>(way).await?.ok().flatten();
            let uid = root.as_ref().map(|root| match root {
                Root::A(identity) => Uid::new(identity.uid.bytes()),
                Root::B(identity) => Uid::new(&identity.uid),
                Root::V(uid) | Root::F(uid) | Root::St25tb(uid) => Uid::new(uid),
            });
            match root {
                Some(Root::A(identity)) => card = Some(identity),
                Some(Root::B(identity)) => has_blocks_b = identity.has_blocks(),
                _ => {}
            }
            if let (Some(uid), Some(place)) = (uid, roots.iter_mut().find(|place| place.is_none())) {
                *place = Some((protocol, uid));
            }
            scan.tried(uid.is_some());
            if roots == Roots::default() {
                if until.is_some_and(|until| self.clock.now() >= until) {
                    return Ok(None);
                }
                self.sleep(20).await?;
            }
        }
        Ok(Some(There { speaks: Speaks { scan, roots }, card, has_blocks_b }))
    }

    /// The card with commands that another part found, or None when it left while this one came. Its number says nothing:
    /// some have a new one each time.
    async fn still_there(&mut self, speaks: &Speaks) -> Result<Option<There>, Trouble> {
        let Ok(Some(Root::A(card))) = self.look::<Pages>(Way::A).await? else { return Ok(None) };
        let there = There { speaks: speaks.clone(), card: Some(card), has_blocks_b: false };
        Ok(card.has_blocks().then_some(there))
    }

    /// Whether this card of type A is also one of these. Some only show it by what they give.
    /// None is when another part knows.
    async fn speaks<C: Cards>(
        &mut self,
        protocol: Protocol,
        card: a::Identity,
        dump: &mut Dump,
    ) -> Result<Option<bool>, Trouble> {
        let ways = match protocol {
            Protocol::Iso14443_4a => return Ok(Some(card.has_blocks())),
            Protocol::Classic => return Ok(Some(classic(card.sak).is_some())),
            // One that takes commands has no pages.
            Protocol::Ultralight if card.has_blocks() => return Ok(Some(false)),
            Protocol::Ultralight => As::Ultralight,
            Protocol::Plus => As::Plus,
            Protocol::Desfire => As::Desfire,
            Protocol::Ntag4xx => As::Ntag4xx,
            Protocol::Type4 => As::Type4,
            Protocol::Emv => As::Bank,
            Protocol::Iso14443_3a
            | Protocol::Iso14443_3b
            | Protocol::Iso14443_4b
            | Protocol::Iso15693_3
            | Protocol::Felica
            | Protocol::Slix
            | Protocol::St25tb => return Ok(Some(false)),
        };
        if !C::CARDS.has(ways.family()) {
            return Ok(None);
        }
        let is_read = matches!(self.read_a::<C>(card, ways, dump).await?, End::Read(_));
        let is_it = is_read && (protocol != Protocol::Ntag4xx || matches!(said::kind_of::<C>(dump), Kind::Ntag4xx(_)));
        *dump = Dump::Nothing;
        Ok(Some(is_it))
    }
}

/// One page of the first tag that comes, or of the one that is named. It has to come within so many seconds, or whenever it
/// does with 0.
pub(super) async fn page<N: Near>(
    air: &mut Air<'_, N>,
    page: u16,
    written: Option<Written>,
    seconds: u32,
) -> Result<(Uid, Paged), Trouble> {
    let mut one = match written {
        None => OnePage::read(page),
        Some(Written { bytes, password, for_good, .. }) => {
            OnePage::write(page, Write { bytes, secret: password.map(Secret::Password), for_good })
        }
    };
    let mut to = written.and_then(|written| written.over);
    let until = (seconds > 0).then(|| air.clock.now() + u64::from(seconds) * 1000);
    let mut tries = 0;
    loop {
        let mut reader = a::Reader::new(Only { uid: to, is_other: false, dialog: &mut one });
        air.talk(&mut reader).await?;
        let there = reader.identity().map(|card| Uid::new(card.uid.bytes()));
        let result = reader.result();
        let uid = there.or(to).unwrap_or_default();
        match result {
            Some(Ok(())) => {}
            Some(Err(Loss::OtherCard)) => return Ok((uid, Paged::Another)),
            Some(Err(Loss::OtherKind)) => return Ok((uid, Paged::OtherKind)),
            None | Some(Err(Loss::Gone)) if until.is_some_and(|until| air.clock.now() >= until) => {
                return Ok((uid, Paged::Nobody));
            }
            None | Some(Err(Loss::Gone)) => {}
            Some(Err(_)) => tries += 1,
        }
        match one.outcome() {
            Some(outcome) => return Ok((uid, Paged::Over(outcome))),
            None if tries == TRIES => return Ok((uid, Paged::Unclear)),
            None => {}
        }
        // What was begun goes on with the same tag only.
        to = to.or(there);
        air.sleep(50).await?;
    }
}

/// The commands that are left, and the answers that came.
struct Course<'a> {
    exchange: &'a Exchange,
    answers: &'a mut Answers,
    loss: Option<Loss>,
}

impl Script for Course<'_> {
    fn ask(&mut self, command: &mut dyn FnMut(&[u8])) -> Turn {
        if let Some(loss) = self.loss {
            return Turn::Fail(loss);
        }
        let Some(bytes) = self.exchange.commands.get(self.answers.count.into()) else { return Turn::Over };
        command(bytes);
        Turn::Say { within: Cycles::millis(self.exchange.within.into()), has_checksum: self.exchange.has_checksum }
    }

    fn hear(&mut self, answer: Result<(&[u8], bool), Loss>) {
        self.loss = match answer {
            Ok((bytes, _)) if self.answers.push(bytes) => None,
            Ok(_) => Some(Loss::TooLong),
            Err(loss) => Some(loss),
        };
    }
}

/// Says all of it to the first card that comes and talks that way.
pub(super) async fn talk<N: Near>(
    air: &mut Air<'_, N>,
    exchange: &Exchange,
) -> Result<(Uid, Answers, Talked), Trouble> {
    let mut answers = Answers::default();
    let until = air.clock.now() + u64::from(PATIENCE) * 1000;
    loop {
        let course = Course { exchange, answers: &mut answers, loss: None };
        let (card, result) = match exchange.how {
            Some(how) => air.say_all(how, true, course).await?,
            None => match (air.look::<Every>(Way::A).await?, air.look::<Every>(Way::B).await?) {
                (Ok(Some(Root::A(card))), _) if card.has_blocks() => air.say_all(How::BlocksA, true, course).await?,
                (_, Ok(Some(Root::B(card)))) if card.has_blocks() => air.say_all(How::BlocksB, true, course).await?,
                (Ok(Some(Root::A(card))), _) => (Some(card.into()), Err(Loss::OtherKind)),
                (_, Ok(Some(Root::B(card)))) => (Some(card.into()), Err(Loss::OtherKind)),
                _ => (None, Err(Loss::Gone)),
            },
        };
        let talked = match result {
            Ok(()) => Talked::All,
            Err(Loss::OtherKind) => Talked::OtherKind,
            Err(Loss::TooLong) => Talked::TooLong,
            // Nothing was said to it yet, so the next one that comes does as well.
            Err(Loss::Gone) if card.is_none() && air.clock.now() < until => {
                air.sleep(50).await?;
                continue;
            }
            Err(Loss::Gone) if card.is_none() => Talked::Nobody,
            Err(Loss::Gone | Loss::Silent | Loss::OtherCard) => Talked::Silence,
            Err(Loss::Damaged | Loss::Unexpected) => Talked::Damaged,
        };
        return Ok((card.map(|card: Chosen| card.uid()).unwrap_or_default(), answers, talked));
    }
}
