// SPDX-License-Identifier: GPL-3.0-only

//! What a program that knows cards asks of one directly: in which ways it answers, one page of it, or bytes just as they are.

use oxiflipper_design::Text;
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
    card::{Hex, Kind, Uid},
    held::Dump,
    part::Every,
    said,
    terms::Term,
    work::{Answers, As, Exchange, How, Lines, Paged, Talked, Written},
};

/// How long a person has to put the card there, in seconds.
pub(crate) const PATIENCE: u32 = 30;
/// It can be the air, but it is not that again and again.
const TRIES: u8 = 3;

/// The five that stand on no other, with the number that the card has there.
type Roots = [Option<(Protocol, Uid)>; 5];

/// Tries every protocol once, in the order that [`Scan`] knows. A card has to come within so many seconds, or whenever it
/// does with 0. None is when none came.
pub(super) async fn scan<N: Near>(
    air: &mut Air<'_, N>,
    seconds: u32,
    dump: &mut Dump,
) -> Result<Option<(Text<320>, Lines, Scan)>, Trouble> {
    let until = (seconds > 0).then(|| air.clock.now() + u64::from(seconds) * 1000);
    let (mut scan, mut roots) = (Scan::new(), Roots::default());
    let (mut card, mut has_blocks_b) = (None, false);
    while let Some(protocol) = scan.next() {
        let way = match protocol {
            Protocol::Iso14443_3a => Some(Way::A),
            Protocol::Iso14443_3b => Some(Way::B),
            Protocol::Iso15693_3 => Some(Way::V),
            Protocol::Felica => Some(Way::F),
            Protocol::St25tb => Some(Way::St25tb),
            _ => None,
        };
        let is_there = match way {
            Some(way) => {
                let root = air.look::<Every>(way).await?.ok().flatten();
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
                uid.is_some()
            }
            None => match (protocol, card) {
                (Protocol::Iso14443_4b, _) => has_blocks_b,
                (Protocol::Slix, _) => number(&roots, protocol)
                    .and_then(|uid| uid.bytes().try_into().ok())
                    .is_some_and(|uid| oxiflipper_slix::Model::of(uid).is_some()),
                (_, Some(card)) => air.speaks(protocol, card, dump).await?,
                (_, None) => false,
            },
        };
        scan.tried(is_there);
        if roots == Roots::default() {
            if until.is_some_and(|until| air.clock.now() >= until) {
                return Ok(None);
            }
            air.sleep(20).await?;
        }
    }
    let (mut text, mut lines) = (Text::default(), Lines::default());
    for protocol in scan.found() {
        let Some(uid) = number(&roots, protocol) else { continue };
        let name = protocol.name();
        lines.push(label(protocol), format_args!("{}", Hex(uid.bytes())));
        if !text.as_str().is_empty() {
            text.push('\n');
        }
        // It has room for all of them.
        let _ = core::fmt::Write::write_fmt(&mut text, format_args!("{name} "));
        for byte in uid.bytes() {
            let _ = core::fmt::Write::write_fmt(&mut text, format_args!("{byte:02X}"));
        }
    }
    Ok(Some((text, lines, scan)))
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

/// As the list of the kinds says it, which fits however the device is held.
const fn label(protocol: Protocol) -> Term {
    match protocol {
        Protocol::Iso14443_3a => Term::IsoA3,
        Protocol::Iso14443_3b => Term::IsoB3,
        Protocol::Iso14443_4a => Term::IsoA4,
        Protocol::Iso14443_4b => Term::IsoB4,
        Protocol::Iso15693_3 => Term::IsoV,
        Protocol::Felica => Term::Felica,
        Protocol::Ultralight => Term::Ntag,
        Protocol::Classic => Term::Classic,
        Protocol::Plus => Term::Plus,
        Protocol::Desfire => Term::Desfire,
        Protocol::Slix => Term::Slix,
        Protocol::St25tb => Term::St25tb,
        Protocol::Ntag4xx => Term::Ntag4xx,
        Protocol::Type4 => Term::Type4,
        Protocol::Emv => Term::Emv,
    }
}

/// The number that a card has in this protocol, which is that of the one at the bottom.
fn number(roots: &Roots, protocol: Protocol) -> Option<Uid> {
    roots.iter().flatten().find(|(root, _)| *root == protocol || protocol.is_above(*root)).map(|(_, uid)| *uid)
}

impl<N: Near> Air<'_, N> {
    /// Whether this card of type A is also one of these. Some only show it by what they give.
    async fn speaks(&mut self, protocol: Protocol, card: a::Identity, dump: &mut Dump) -> Result<bool, Trouble> {
        let ways = match protocol {
            Protocol::Iso14443_4a => return Ok(card.has_blocks()),
            Protocol::Classic => return Ok(classic(card.sak).is_some()),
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
            | Protocol::St25tb => return Ok(false),
        };
        let is_read = matches!(self.read_a::<Every>(card, ways, dump).await?, End::Read(_));
        let is_it =
            is_read && (protocol != Protocol::Ntag4xx || matches!(said::kind_of::<Every>(dump), Kind::Ntag4xx(_)));
        *dump = Dump::Nothing;
        Ok(is_it)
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
