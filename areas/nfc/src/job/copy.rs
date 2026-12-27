// SPDX-License-Identifier: GPL-3.0-only

//! Puts the card in hand on another tag of the same kind: first says which one is there, and then writes to that one and to
//! no other.

use oxiflipper_nfc::blocks::Asking;
use oxiflipper_nfc::{Ask, Cycles, Dialog, Frame, Question, Told, Trouble as Loss, a};
use oxiflipper_ports::Near;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_type4::{Stop, Tag};
use oxiflipper_ultralight::{Login, Model, Secret};

use super::{Air, Trouble, raw::PATIENCE, read::Losing};
use crate::{
    card::{Lacks, Uid},
    held::{Dump, Held, Stayed},
    part::Copies,
    said::lacks,
    work::{Copied, Found, There},
};

/// As the data sheets of NXP have it.
const GET_VERSION: u8 = 0x60;

/// Asks a tag which model it is, and nothing more.
#[derive(Default)]
struct Probe {
    model: Option<Model>,
    is_over: bool,
}

impl Dialog<a::Identity> for Probe {
    fn chosen(&mut self, card: &a::Identity) {
        self.is_over = card.sak != 0;
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if self.is_over {
            return Ask::Over;
        }
        self.is_over = true;
        question.push(GET_VERSION);
        // Momentum waits this long for any answer of such a tag.
        Ask::Send(Question::new(Cycles(60_000)))
    }

    fn told(&mut self, told: Told<'_>) {
        if let Told::Checked(version) = told {
            self.model = version.try_into().ok().map(Model::from_version);
        }
    }
}

/// The tag that is on the back, and whether it takes what is in the memory. None when there is none.
async fn seen<N: Near>(air: &mut Air<'_, N>, dump: &Dump) -> Result<Option<There>, Trouble> {
    let mut reader = a::Reader::new(Probe::default());
    air.talk(&mut reader).await?;
    Ok(reader.identity().filter(|_| reader.result() == Some(Ok(()))).map(|card| {
        let fits = match dump {
            Dump::Ultralight(wanted) => {
                let model = reader.dialog().model;
                // The oldest ones do not say which they are, and the writing finds that out before it begins.
                card.sak == 0 && model.map_or(!wanted.model().has_version(), |model| model == wanted.model())
            }
            Dump::Type4 { .. } => card.has_blocks(),
            _ => false,
        };
        There { uid: Uid::new(card.uid.bytes()), fits }
    }))
}

/// Copies to the first tag that comes, for a program. It says no more than that one is there when it is not the one that
/// was named, or of another kind.
pub(super) async fn copy_to<N: Near>(
    air: &mut Air<'_, N>,
    over: Option<Uid>,
    password: Option<[u8; 4]>,
    held: &mut Held,
) -> Result<Copied, Trouble> {
    // Half a message is none.
    let is_cut = matches!(held.dump, Dump::Type4 { .. }) && lacks::<Copies>(&mut held.dump) != Lacks::Nothing;
    if is_cut || !matches!(held.dump, Dump::Ultralight(_) | Dump::Type4 { .. }) {
        return Err(Trouble::Code(ProblemCode::Unsupported));
    }
    let until = air.clock.now() + u64::from(PATIENCE) * 1000;
    let there = loop {
        if let Some(there) = seen(air, &held.dump).await? {
            break there;
        }
        if air.clock.now() >= until {
            return Ok(Copied::Nobody);
        }
        air.sleep(100).await?;
    };
    air.say(Found::There(Some(there))).await;
    if !there.fits || over.is_some_and(|over| over != there.uid) {
        return Ok(Copied::Another);
    }
    copy(air, there.uid, password, false, held).await
}

/// Says which tag is there each time that it is another one, until somebody stops it.
pub(super) async fn look<N: Near>(air: &mut Air<'_, N>, dump: &Dump) -> Result<(), Trouble> {
    /// A tag that is only held badly is not gone at once.
    const MISSES: u8 = 3;
    let mut said = None;
    let mut misses = 0;
    loop {
        let there = seen(air, dump).await?;
        misses = if there.is_some() { 0 } else { misses + 1 };
        if said != there && (there.is_some() || misses >= MISSES) {
            said = there;
            air.say(Found::There(there)).await;
        }
        misses = misses.min(MISSES);
        air.sleep(100).await?;
    }
}

/// A dialog with the tag that somebody said yes to, and with no other. None is for any.
pub(super) struct Only<'a, D> {
    pub uid: Option<Uid>,
    pub is_other: bool,
    pub dialog: &'a mut D,
}

impl<D: Dialog<a::Identity>> Dialog<a::Identity> for Only<'_, D> {
    fn chosen(&mut self, card: &a::Identity) {
        self.is_other = self.uid.is_some_and(|uid| uid != Uid::new(card.uid.bytes()));
        if !self.is_other {
            self.dialog.chosen(card);
        }
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if self.is_other { Ask::Fail(Loss::OtherCard) } else { self.dialog.ask(question) }
    }

    fn told(&mut self, told: Told<'_>) {
        self.dialog.told(told);
    }
}

/// Goes on with the same writing until it is over, as often as the tag is put back.
async fn insist<N: Near, D: Dialog<a::Identity>>(
    air: &mut Air<'_, N>,
    to: Uid,
    dialog: &mut D,
    count: impl Fn(&D) -> (u32, u32),
) -> Result<Result<(), Loss>, Trouble> {
    /// It can be the air, but it is not that again and again.
    const TRIES: u8 = 3;
    let mut losing = Losing::default();
    let mut tries = 0;
    loop {
        let mut reader = a::Reader::new(Only { uid: Some(to), is_other: false, dialog });
        let far = |reader: &a::Reader<Only<'_, D>>| {
            let only = reader.dialog();
            reader.identity().filter(|_| !only.is_other).map(|_| count(only.dialog))
        };
        let talked = air.talk(&mut air.telling(&mut reader, 0, far)).await;
        // However it ended, also when somebody stopped it, this is how far it came.
        if let Some((done, total)) = far(&reader) {
            air.tell.progress(done, total);
        }
        talked?;
        let loss = match reader.result() {
            Some(Err(loss @ (Loss::Gone | Loss::OtherCard))) => loss,
            Some(Err(Loss::OtherKind)) => return Ok(Err(Loss::OtherKind)),
            Some(Err(loss)) => {
                tries += 1;
                if tries == TRIES {
                    return Ok(Err(loss));
                }
                loss
            }
            Some(Ok(())) => return Ok(Ok(())),
            None => Loss::Gone,
        };
        losing.wait(loss, air).await?;
    }
}

pub(super) async fn copy<N: Near>(
    air: &mut Air<'_, N>,
    to: Uid,
    password: Option<[u8; 4]>,
    prepares: bool,
    held: &mut Held,
) -> Result<Copied, Trouble> {
    held.stayed = Stayed::default();
    match &mut held.dump {
        Dump::Ultralight(card) => {
            let own = card.password().map(|(password, _)| password);
            let secret = password.or(own).map(Secret::Password);
            let pages = card.model().user_pages().iter().map(|pages| pages.len() as u32).sum();
            let mut writing = oxiflipper_ultralight::Writing::new(card, secret);
            let result =
                insist(air, to, &mut writing, |writing| (Copied::done(writing.at()).min(pages), pages)).await?;
            let (stayed, written) = (Stayed::of(writing.stayed()), writing.written());
            let has_password = card.model().settings().is_some();
            let copied = match result {
                Err(Loss::OtherKind) => Copied::Another,
                Err(_) if Copied::done(writing.at()) > 0 => Copied::Cut(Some(Copied::last(Copied::done(writing.at())))),
                Err(_) => Copied::NotTaken,
                Ok(()) => match (stayed.count, written) {
                    (0, 0) => Copied::Same,
                    (0, _) => Copied::Done,
                    (_, 0) if has_password && writing.login() != Login::Right => Copied::Password,
                    (_, 0) => Copied::Locked,
                    (count, _) => Copied::Partly(count as u16),
                },
            };
            held.stayed = stayed;
            Ok(copied)
        }
        Dump::Type4 { rest, memory } => {
            let tag = Tag::with(memory, rest.clone());
            let total = u32::from(tag.length()).max(1);
            let mut writing = Asking::new(oxiflipper_type4::Writing::new(tag.message(), prepares));
            let result = insist(air, to, &mut writing, |writing| (writing.talk().written().into(), total)).await?;
            Ok(match (result, writing.talk().stop()) {
                (Err(Loss::OtherKind), _) => Copied::Another,
                (Err(_), _) if writing.talk().written() > 0 => Copied::Cut(None),
                (Err(_), _) => Copied::NotTaken,
                (Ok(()), None) => Copied::Done,
                (Ok(()), Some(Stop::Locked)) => Copied::Locked,
                (Ok(()), Some(Stop::NoApplication)) if prepares => Copied::NotTaken,
                (Ok(()), Some(Stop::NoApplication)) if writing.talk().can_format() => Copied::NoPlace,
                (Ok(()), Some(Stop::NoApplication)) => Copied::Another,
                (Ok(()), Some(Stop::NoContainer | Stop::NoFile | Stop::TooLong | Stop::NotWritten)) => Copied::NotTaken,
            })
        }
        _ => Err(Trouble::Code(ProblemCode::Unsupported)),
    }
}
