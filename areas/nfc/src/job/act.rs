// SPDX-License-Identifier: GPL-3.0-only

//! The device is the card in hand, for whatever reader is there.

use core::cell::{Cell, RefCell};

use embassy_sync::blocking_mutex::CriticalSectionMutex;
use oxiflipper_desfire::NumberOnly;
use oxiflipper_design::Line;
use oxiflipper_nfc::blocks::Answering;
use oxiflipper_nfc::{Card, Cycles, Frame, Reply, a};
use oxiflipper_ports::{Files, Guise, Near, NearFault, Ticks};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_slix::{Model, Nxp};
use oxiflipper_type4::Tag;
use oxiflipper_ui::{Language, Permit};
use oxiflipper_ultralight::Emulated;

use super::{Air, Either, Trouble, either, file};
use crate::{
    held::{Dump, Held, Kept, Log, Side, Tenths},
    part::{Cards, Family, only, takes},
    work::Found,
};

/// How often a person hears what a reader says.
const TICK: u64 = 250;
/// After a reader was quiet for so long, what it wrote is kept.
const QUIET: u64 = 1000;

/// What the card gets for its random numbers until the port stirs it, which is before any reader comes.
const UNSTIRRED: u32 = 1;

/// The card runs in an interrupt, and the job reads this meanwhile. So each looks at it only for a moment.
type Shared<T> = CriticalSectionMutex<T>;

/// What a reader and the card said, and when the last of it was.
struct Talk<'l> {
    log: RefCell<&'l mut Log>,
    last: Cell<Option<u64>>,
}

/// The log as it is now. Nothing is when more was said meanwhile.
fn copied(talk: &Shared<Talk<'_>>) -> Option<Log> {
    let mut copy = Log::default();
    let mut next = Some(0);
    while let Some(at) = next {
        let before = copy.total;
        next = talk.lock(|talk| copy.take_over(&talk.log.borrow(), at));
        if at > 0 && copy.total != before {
            return None;
        }
    }
    Some(copy)
}

/// A card with somebody who listens to it. The reader waits for the answer, so all is written down after that.
struct Overheard<'a, 'l> {
    card: &'a mut (dyn Card + Send),
    talk: &'a Shared<Talk<'l>>,
    ticks: &'a dyn Ticks,
    /// When the question came.
    asked: u64,
    /// How long after it the answer goes out, when there is one.
    after: Option<Cycles>,
    answer: Kept,
}

impl Card for Overheard<'_, '_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.asked = self.ticks.now();
        self.after = None;
        let reply = self.card.heard(frame);
        if let Reply::Send { frame, after, .. } = reply {
            self.after = Some(after);
            self.answer.keep(frame);
        }
        reply
    }

    fn answered(&mut self, question: &Frame) {
        self.talk.lock(|talk| {
            let since = self.asked - talk.last.replace(Some(self.asked)).unwrap_or(self.asked);
            talk.log.borrow_mut().push(Side::Reader, Tenths::of_milliseconds(since), question);
        });
        if let Some(after) = self.after {
            self.talk.lock(|talk| talk.log.borrow_mut().push_kept(Side::Card, Tenths::of(after), &self.answer));
        }
        self.card.answered(question);
    }

    fn chosen(&mut self) {
        self.card.chosen();
    }

    fn stir(&mut self, random: u64) {
        self.card.stir(random);
    }

    fn field_lost(&mut self) {
        self.card.field_lost();
    }
}

/// How a time as a card ended.
enum End {
    /// A reader said something, and then nothing more.
    Quiet,
    Fault(NearFault),
    Stopped,
}

impl<N: Near> Air<'_, N> {
    async fn act(
        &mut self,
        permit: &Permit,
        guise: Guise,
        card: &mut (dyn Card + Send),
        log: &mut Log,
        say: Say,
    ) -> End {
        let (language, until) = say;
        let before = log.total;
        let talk = Shared::new(Talk { log: RefCell::new(log), last: Cell::new(None) });
        let (clock, tell) = (self.clock, self.tell);
        let mut card = Overheard { card, talk: &talk, ticks: self.ticks, asked: 0, after: None, answer: Kept::NONE };
        let watch = || async {
            let mut told = before;
            loop {
                clock.sleep(TICK).await;
                let (total, last) = talk.lock(|talk| (talk.log.borrow().total, talk.last.get()));
                if total != told {
                    tell.fact(Found::Spoke(total)).await;
                    // What a reader says while it is copied is told the next time, with the rest. The copy is gone before
                    // anything waits, or the job would have room for it all the time.
                    if let Some(window) = copied(&talk).map(|log| log.window(u32::MAX, language)) {
                        told = window.frames;
                        tell.fact(Found::Log(window)).await;
                    }
                } else if last.is_some_and(|last| clock.now() - last >= QUIET) {
                    return;
                }
                if until.is_some_and(|until| clock.now() >= until) {
                    return;
                }
            }
        };
        match self.stop.race(|| either(|| self.near.act(permit, &guise, &mut card), watch)).await {
            Ok(Either::First(fault)) => End::Fault(fault),
            Ok(Either::Second(())) => End::Quiet,
            Err(_) => End::Stopped,
        }
    }
}

/// In what language to say it, and until when.
type Say = (Language, Option<u64>);

impl<N: Near> Air<'_, N> {
    /// A card of type A that says who it is, and refuses all the rest.
    async fn be_number(&mut self, permit: &Permit, dump: &mut Dump, log: &mut Log, say: Say) -> Option<End> {
        let (identity, ats) = match dump {
            Dump::A(card) => {
                let mut chip = a::Chip::new(*card, ());
                return Some(self.act(permit, Guise::A(*card), &mut chip, log, say).await);
            }
            Dump::Blocks(card) | Dump::TMoney { card, .. } | Dump::Desfire { card, .. } => {
                (card.identity, card.ats.clone())
            }
            Dump::Type4 { rest, .. } => (rest.identity, rest.ats.clone()),
            _ => return None,
        };
        let mut chip = a::Chip::new(identity, Answering::new(ats, NumberOnly::default()));
        Some(self.act(permit, Guise::A(identity), &mut chip, log, say).await)
    }

    async fn be_type_4(&mut self, permit: &Permit, dump: &mut Dump, log: &mut Log, say: Say) -> Option<End> {
        let Dump::Type4 { rest, memory } = dump else { return None };
        let mut tag = Tag::with(memory, rest.clone());
        let application = oxiflipper_type4::Emulated::new(&mut tag);
        let mut chip = a::Chip::new(rest.identity, Answering::new(rest.ats.clone(), application));
        let end = self.act(permit, Guise::A(rest.identity), &mut chip, log, say).await;
        *rest = tag.rest();
        Some(end)
    }

    async fn be_ultralight(&mut self, permit: &Permit, dump: &mut Dump, log: &mut Log, say: Say) -> Option<End> {
        let Dump::Ultralight(card) = dump else { return None };
        let identity = card.identity;
        let mut chip = a::Chip::new(identity, Emulated::new(card, UNSTIRRED.into()));
        Some(self.act(permit, Guise::A(identity), &mut chip, log, say).await)
    }

    async fn be_felica(&mut self, permit: &Permit, dump: &mut Dump, log: &mut Log, say: Say) -> Option<End> {
        let Dump::Felica(card) = dump else { return None };
        let identity = card.identity;
        let mut chip = oxiflipper_felica::Chip::new(card, UNSTIRRED);
        let system = chip.system().unwrap_or(0xFFFF).to_be_bytes();
        let guise = Guise::F { system, number: identity.idm, abilities: identity.pmm };
        Some(self.act(permit, guise, &mut chip, log, say).await)
    }

    async fn be_v(&mut self, permit: &Permit, dump: &mut Dump, log: &mut Log, say: Say) -> Option<End> {
        let Dump::V { card, slix } = dump else { return None };
        Some(match (Model::of(card.uid), slix) {
            (Some(model), Some(slix)) => {
                let mut chip = oxiflipper_slix::Chip::with(card, Nxp::new(model, slix, UNSTIRRED));
                self.act(permit, Guise::V, &mut chip, log, say).await
            }
            _ => {
                let mut chip = oxiflipper_iso15693::Chip::new(card);
                self.act(permit, Guise::V, &mut chip, log, say).await
            }
        })
    }
}

/// It goes on until somebody stops it, or until this time. What a reader writes is kept whenever that is quiet.
pub(super) async fn be_it<C: Cards, N: Near>(
    air: &mut Air<'_, N>,
    permit: &Permit,
    files: &mut Files<'_>,
    path: Option<&Line>,
    held: &mut Held,
    say: Say,
) -> Result<(), Trouble> {
    // What a reader wrote the last time may be nowhere but here. Without an SD card it goes on being so.
    if let Some(path) = path
        && held.is_unkept
        && file::keep::<C>(files, path, held).await.is_ok()
    {
        air.say(Found::Wrote { is_kept: true }).await;
    }
    let mut before = file::sum::<C>(&mut held.dump);
    loop {
        let Held { dump, log, .. } = &mut *held;
        let end = match dump {
            Dump::A(_) | Dump::Blocks(_) | Dump::TMoney { .. } | Dump::Desfire { .. } => {
                only!(takes::<C>(Family::Plain) || takes::<C>(Family::Blocks), air.be_number(permit, dump, log, say))
                    .flatten()
            }
            Dump::Type4 { rest, .. } if rest.container.is_none() => {
                only!(takes::<C>(Family::Plain) || takes::<C>(Family::Blocks), air.be_number(permit, dump, log, say))
                    .flatten()
            }
            Dump::Type4 { .. } => only!(takes::<C>(Family::Type4), air.be_type_4(permit, dump, log, say)).flatten(),
            Dump::Ultralight(_) => {
                only!(takes::<C>(Family::Ultralight), air.be_ultralight(permit, dump, log, say)).flatten()
            }
            Dump::Felica(_) => only!(takes::<C>(Family::Felica), air.be_felica(permit, dump, log, say)).flatten(),
            Dump::V { .. } => only!(takes::<C>(Family::V), air.be_v(permit, dump, log, say)).flatten(),
            Dump::Nothing
            | Dump::B(_)
            | Dump::BlocksB(_)
            | Dump::Calypso { .. }
            | Dump::St25tb(_)
            | Dump::Bank { .. } => None,
        };
        let end = end.ok_or(Trouble::Code(ProblemCode::Unsupported))?;
        let now = file::sum::<C>(dump);
        if now != before {
            before = now;
            let kept = match path {
                Some(path) => file::keep::<C>(files, path, held).await,
                None => Ok(()),
            };
            air.say(Found::Wrote { is_kept: kept.is_ok() }).await;
            kept?;
        }
        match end {
            End::Quiet if say.1.is_some_and(|until| air.clock.now() >= until) => return Ok(()),
            End::Quiet => {}
            End::Fault(fault) => return Err(Trouble::Near(fault)),
            End::Stopped => return Err(Trouble::Stopped),
        }
    }
}

/// A tag that only waits for the password.
struct Listening<'a> {
    chip: a::Chip<Emulated<'a>>,
    ticks: &'a dyn Ticks,
    heard: &'a Shared<Cell<Heard>>,
}

#[derive(Clone, Copy, Default)]
struct Heard {
    password: Option<[u8; 4]>,
    /// When the reader said its first word.
    first: Option<u64>,
}

impl Card for Listening<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.chip.heard(frame)
    }

    fn answered(&mut self, question: &Frame) {
        self.heard.lock(|heard| {
            let Heard { password, first } = heard.get();
            let first = first.or_else(|| Some(self.ticks.now()));
            heard.set(Heard { password: password_in(question).or(password), first });
        });
        self.chip.answered(question);
    }

    fn chosen(&mut self) {
        self.chip.chosen();
    }

    fn stir(&mut self, random: u64) {
        self.chip.stir(random);
    }

    fn field_lost(&mut self) {
        self.chip.field_lost();
    }
}

/// The password in a question of PWD_AUTH, when it came through whole.
fn password_in(frame: &Frame) -> Option<[u8; 4]> {
    const PWD_AUTH: u8 = 0x1B;
    match frame.checked(oxiflipper_nfc::Checksum::A)? {
        [PWD_AUTH, password @ ..] => password.try_into().ok(),
        _ => None,
    }
}

/// Waits until the reader of the tag in hand says its password, for so many seconds or with 0 for as long as it takes.
pub(super) async fn listen<N: Near>(
    air: &mut Air<'_, N>,
    permit: &Permit,
    dump: &mut Dump,
    seconds: u32,
) -> Result<[u8; 4], Trouble> {
    /// A reader that says nothing for so long will not say it later.
    const PATIENCE: u64 = 10_000;
    let Dump::Ultralight(card) = dump else { return Err(Trouble::Code(ProblemCode::Unsupported)) };
    if card.model().settings().is_none() {
        return Err(Trouble::Code(ProblemCode::Unsupported));
    }
    let heard = Shared::new(Cell::default());
    let guise = Guise::A(card.identity);
    let (clock, tell) = (air.clock, air.tell);
    let chip = a::Chip::new(card.identity, Emulated::new(card, UNSTIRRED.into()));
    let mut card = Listening { chip, ticks: air.ticks, heard: &heard };
    let until = (seconds > 0).then(|| clock.now() + u64::from(seconds) * 1000);
    let watch = || async {
        let mut is_told = false;
        loop {
            clock.sleep(50).await;
            let Heard { password, first } = heard.lock(|heard| heard.get());
            if password.is_some() {
                return password;
            }
            if until.is_some_and(|until| clock.now() >= until) {
                return None;
            }
            if !is_told && first.is_some_and(|first| clock.now() - first >= PATIENCE) {
                is_told = true;
                tell.fact(Found::SaysNothing).await;
            }
        }
    };
    match air.stop.race(|| either(|| air.near.act(permit, &guise, &mut card), watch)).await? {
        Either::First(fault) => Err(Trouble::Near(fault)),
        Either::Second(password) => password.ok_or(Trouble::Code(ProblemCode::NotFound)),
    }
}
