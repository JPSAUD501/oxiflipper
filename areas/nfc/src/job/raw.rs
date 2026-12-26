// SPDX-License-Identifier: GPL-3.0-only

//! What a program that knows cards asks of one directly: in which ways it answers, one page of it, or bytes just as they are.

use oxiflipper_design::Text;
use oxiflipper_nfc::blocks::{Asking, Introduced, Message, Next, Talk};
use oxiflipper_nfc::{
    Ask, Choosing, Cycles, Dialog, Frame, Protocol, Question, Receive, Scan, Session, Told, Trouble as Loss, a, b,
};
use oxiflipper_ports::Near;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ultralight::{OnePage, Secret, Write};

use super::{
    Air, Trouble,
    copy::Only,
    read::{End, Root, Way, classic},
};
use crate::{
    card::{Hex, Kind, Uid},
    held::Dump,
    said,
    work::{Answers, As, Exchange, How, Lines, Paged, Talked, Written},
};

/// How long a person has to put the card there, in milliseconds.
pub(super) const PATIENCE: u64 = 30_000;
/// It can be the air, but it is not that again and again.
const TRIES: u8 = 3;

/// The five that stand on no other, with the number that the card has there.
type Roots = [Option<(Protocol, Uid)>; 5];

/// Tries every protocol once, in the order that [`Scan`] knows. A card has to come within so many seconds, or whenever it
/// does with 0.
pub(super) async fn scan<N: Near>(
    air: &mut Air<'_, N>,
    seconds: u32,
    dump: &mut Dump,
) -> Result<(Text<320>, Lines), Trouble> {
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
                let root = air.look(way).await?.ok().flatten();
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
                return Err(Trouble::Code(ProblemCode::NotFound));
            }
            air.sleep(20).await?;
        }
    }
    let (mut text, mut lines) = (Text::default(), Lines::default());
    for protocol in scan.found() {
        let Some(uid) = number(&roots, protocol) else { continue };
        let name = protocol.name();
        let label = label(protocol);
        lines.push(oxiflipper_ui::Both(label, label), format_args!("{}", Hex(uid.bytes())));
        if !text.as_str().is_empty() {
            text.push('\n');
        }
        // It has room for all of them.
        let _ = core::fmt::Write::write_fmt(&mut text, format_args!("{name} "));
        for byte in uid.bytes() {
            let _ = core::fmt::Write::write_fmt(&mut text, format_args!("{byte:02X}"));
        }
    }
    Ok((text, lines))
}

/// As the list of the kinds says it, which fits however the device is held.
const fn label(protocol: Protocol) -> &'static str {
    match protocol {
        Protocol::Iso14443_3a => "14443-3A",
        Protocol::Iso14443_3b => "14443-3B",
        Protocol::Iso14443_4a => "14443-4A",
        Protocol::Iso14443_4b => "14443-4B",
        Protocol::Iso15693_3 => "15693-3",
        Protocol::Felica => "FeliCa",
        Protocol::Ultralight => "NTAG",
        Protocol::Classic => "Classic",
        Protocol::Plus => "Plus",
        Protocol::Desfire => "DESFire",
        Protocol::Slix => "SLIX",
        Protocol::St25tb => "ST25TB",
        Protocol::Ntag4xx => "NTAG 4xx",
        Protocol::Type4 => "Type 4",
        Protocol::Emv => "EMV",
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
        let is_read = matches!(self.read_a(card, ways, dump).await?, End::Read(_));
        let is_it = is_read
            && (protocol != Protocol::Ntag4xx
                || said::sum(dump).is_some_and(|hand| matches!(hand.kind, Kind::Ntag4xx(_))));
        *dump = Dump::Nothing;
        Ok(is_it)
    }
}

/// One page of the first tag that comes, or of the one that is named.
pub(super) async fn page<N: Near>(
    air: &mut Air<'_, N>,
    page: u16,
    written: Option<Written>,
) -> Result<(Uid, Paged), Trouble> {
    let mut one = match written {
        None => OnePage::read(page),
        Some(Written { bytes, password, for_good, .. }) => {
            OnePage::write(page, Write { bytes, secret: password.map(Secret::Password), for_good })
        }
    };
    let mut to = written.and_then(|written| written.over);
    let until = air.clock.now() + PATIENCE;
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
            None | Some(Err(Loss::Gone)) if air.clock.now() >= until => return Ok((uid, Paged::Nobody)),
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

impl Course<'_> {
    fn command(&self) -> Option<&[u8]> {
        self.exchange.commands.get(self.answers.count.into())
    }

    fn hear(&mut self, answer: Result<&[u8], Loss>) {
        self.loss = match answer {
            Ok(bytes) if self.answers.push(bytes) => None,
            Ok(_) => Some(Loss::TooLong),
            Err(loss) => Some(loss),
        };
    }
}

/// Each command is a frame.
struct Frames<'a>(Course<'a>);

impl<I> Dialog<I> for Frames<'_> {
    fn chosen(&mut self, _: &I) {}

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if let Some(loss) = self.0.loss {
            return Ask::Fail(loss);
        }
        let Some(command) = self.0.command() else { return Ask::Over };
        question.extend(command);
        let within = Cycles::millis(self.0.exchange.within.into());
        Ask::Send(match self.0.exchange.has_checksum {
            true => Question::new(within),
            false => Question::raw(within, Receive::Checked),
        })
    }

    fn told(&mut self, told: Told<'_>) {
        self.0.hear(match told {
            Told::Checked(bytes) => Ok(bytes),
            Told::Raw(frame) => Ok(frame.bytes()),
            Told::Broken => Err(Loss::Damaged),
            Told::Silence => Err(Loss::Silent),
        });
    }
}

/// Each command goes in as many blocks as it needs.
struct Messages<'a>(Course<'a>);

impl Talk for Messages<'_> {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, command: &mut Message) -> Next {
        match (self.0.loss, self.0.command()) {
            (Some(loss), _) => Next::Fail(loss),
            (None, Some(bytes)) => {
                command.extend(bytes);
                Next::Send
            }
            (None, None) => Next::Over,
        }
    }

    fn told(&mut self, answer: Result<&[u8], Loss>) {
        self.0.hear(answer);
    }
}

/// Says all of it to the first card that comes and talks that way.
pub(super) async fn talk<N: Near>(
    air: &mut Air<'_, N>,
    exchange: &Exchange,
) -> Result<(Uid, Answers, Talked), Trouble> {
    let mut answers = Answers::default();
    let until = air.clock.now() + PATIENCE;
    loop {
        let course = Course { exchange, answers: &mut answers, loss: None };
        let (uid, result) = match exchange.how {
            How::FramesA => air.ask_all::<a::Choosing, _>(Frames(course), |card| Uid::new(card.uid.bytes())).await?,
            How::FramesB => air.ask_all::<b::Choosing, _>(Frames(course), |card| Uid::new(&card.uid)).await?,
            How::FramesV => {
                air.ask_all::<oxiflipper_iso15693::Choosing, _>(Frames(course), |card| Uid::new(&card.uid)).await?
            }
            How::FramesF => {
                air.ask_all::<oxiflipper_felica::Choosing, _>(Frames(course), |card| Uid::new(&card.idm)).await?
            }
            How::Blocks => match (air.look(Way::A).await?, air.look(Way::B).await?) {
                (Ok(Some(Root::A(card))), _) if card.has_blocks() => air.ask_a(course).await?,
                (_, Ok(Some(Root::B(card)))) if card.has_blocks() => air.ask_b(course).await?,
                (Ok(Some(Root::A(card))), _) => (Uid::new(card.uid.bytes()), Err(Loss::OtherKind)),
                (_, Ok(Some(Root::B(card)))) => (Uid::new(&card.uid), Err(Loss::OtherKind)),
                _ => (Uid::default(), Err(Loss::Gone)),
            },
            How::BlocksA => air.ask_a(course).await?,
            How::BlocksB => air.ask_b(course).await?,
        };
        let talked = match result {
            Ok(()) => Talked::All,
            Err(Loss::OtherKind) => Talked::OtherKind,
            Err(Loss::TooLong) => Talked::TooLong,
            // Nothing was said to it yet, so the next one that comes does as well.
            Err(Loss::Gone) if uid.bytes().is_empty() && air.clock.now() < until => {
                air.sleep(50).await?;
                continue;
            }
            Err(Loss::Gone) if uid.bytes().is_empty() => Talked::Nobody,
            Err(Loss::Gone | Loss::Silent | Loss::OtherCard) => Talked::Silence,
            Err(Loss::Damaged | Loss::Unexpected) => Talked::Damaged,
        };
        return Ok((uid, answers, talked));
    }
}

impl<N: Near> Air<'_, N> {
    async fn ask_all<C: Choosing, D: Dialog<C::Identity>>(
        &mut self,
        dialog: D,
        number: impl Fn(&C::Identity) -> Uid,
    ) -> Result<(Uid, Result<(), Loss>), Trouble> {
        let mut reader = Session::<C, D>::new(dialog);
        self.talk(&mut reader).await?;
        Ok((reader.identity().map(number).unwrap_or_default(), reader.result().unwrap_or(Err(Loss::Gone))))
    }

    async fn ask_a(&mut self, course: Course<'_>) -> Result<(Uid, Result<(), Loss>), Trouble> {
        self.ask_all::<a::Choosing, _>(Asking::new(Messages(course)), |card| Uid::new(card.uid.bytes())).await
    }

    async fn ask_b(&mut self, course: Course<'_>) -> Result<(Uid, Result<(), Loss>), Trouble> {
        self.ask_all::<b::Choosing, _>(Asking::new(Messages(course)), |card| Uid::new(&card.uid)).await
    }
}
