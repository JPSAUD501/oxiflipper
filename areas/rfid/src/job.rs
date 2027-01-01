// SPDX-License-Identifier: GPL-3.0-only

//! Does the [`Work`] of the area over the coil and the files of the device.
//!
//! - `draft` keeps the card that was read and not saved.
//! - `files_group` is what only reads and writes the SD card: a card file, the countries, the names, the recordings.
//! - `hearing` raises the field to listen: a card is read, looked for, recorded or found in a recording.
//! - `sending` makes the device a card for a reader, from a card in hand or a recording.
//! - `blank` writes a T5577 or an EM4305 and reads it back: a copy, a password, an unlock.

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{self as files, Fault, Field, Header, Place};
use oxiflipper_ports::{Clock, Coil, Files, Folder, NoneLeft, Path, Random, Saving, Stop, Stopped};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_rfid::{Card, CardReader, KINDS, t5577::Password};
use oxiflipper_storage::Error;
use oxiflipper_tags::{Broken, Wrong};
use oxiflipper_ui::{Permit, Work as _, card_code};

use crate::{Found, Work, screen::Part};

mod blank;
mod draft;
mod files_group;
mod hearing;
mod sending;

/// What the device lends to a work.
pub struct Ports<'t> {
    pub files: Files<'t>,
    pub coil: &'t mut dyn Coil,
    pub clock: &'t dyn Clock,
    pub random: &'t dyn Random,
    /// None for a work that at most listens.
    pub permit: Option<&'t Permit>,
}

/// Does a work of this part of the area, for whoever has the code of all of them.
pub async fn work(
    part: u8,
    work: &Work,
    ports: Ports<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    const KEEPING: u8 = Part::Keeping as u8;
    const COPYING: u8 = Part::Copying as u8;
    const UNLOCKING: u8 = Part::Unlocking as u8;
    const TYPING: u8 = Part::Typing as u8;
    const RECORDINGS: u8 = Part::Recordings as u8;
    match part {
        KEEPING => keep(work, ports, stop, tell).await,
        COPYING => copy(work, ports, stop, tell).await,
        UNLOCKING => unlock(work, ports, stop, tell).await,
        TYPING => type_in(work, ports, stop, tell).await,
        RECORDINGS => record(work, ports, stop, tell).await,
        _ => read(work, ports, stop, tell).await,
    }
}

/// Does a work of the first part to its end, or until it is told to stop. What there is to say about a failure was told
/// before this gives its code, and a stop ends as if it was done.
pub async fn read(work: &Work, ports: Ports<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let Ports { mut files, coil, clock, permit, .. } = ports;
    permit_for(work, permit)?;
    let files = &mut files;
    let done = match work {
        Work::Waits => stop.race(|| draft::look(files, tell)).await,
        Work::Draft { draft } => finish(stop.race(|| draft::keep(*draft, files)).await).await,
        Work::Kinds => Ok(Ok(())),
        Work::Listen { way } => stop.race(|| hearing::listen(*way, coil, clock, tell)).await,
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// The same for the part with one card.
pub async fn keep(work: &Work, ports: Ports<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let Ports { mut files, coil, clock, permit, .. } = ports;
    let permit = permit_for(work, permit)?;
    let files = &mut files;
    let done = match work {
        Work::Open { path } => stop.race(|| files_group::open(path.as_str(), files, tell)).await,
        Work::Waits => stop.race(|| draft::look(files, tell)).await,
        Work::Draft { draft } => finish(stop.race(|| draft::keep(*draft, files)).await).await,
        Work::Country { code } => stop.race(|| files_group::country(*code, files, tell)).await,
        Work::Tell => Ok(Ok(())),
        Work::Use { what, seconds } => {
            stop.while_wanted(|| sending::use_card(what, *seconds, coil, clock, files, permit, tell)).await
        }
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// The same for the part that writes to a blank.
pub async fn copy(work: &Work, ports: Ports<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let Ports { mut files, coil, clock, random, permit } = ports;
    let permit = permit_for(work, permit)?;
    let files = &mut files;
    let done = match work {
        Work::Open { path } => stop.race(|| files_group::open(path.as_str(), files, tell)).await,
        Work::Look => stop.race(|| hearing::look(coil, clock, tell)).await,
        Work::Suggest => stop.race(|| blank::suggest(random, tell)).await,
        Work::Copy { card, there, old, new, path, from } => {
            let from = from.as_ref();
            Ok(blank::copy(card, *there, *old, *new, path.as_ref(), from, coil, clock, files, permit, stop, tell).await)
        }
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// The same for the part that takes a password off a card.
pub async fn unlock(work: &Work, ports: Ports<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let Ports { mut files, coil, clock, permit, .. } = ports;
    let permit = permit_for(work, permit)?;
    let done = match work {
        Work::Look => stop.race(|| hearing::look(coil, clock, tell)).await,
        Work::Unlock { there, first, and_known } => {
            Ok(blank::unlock(*there, *first, *and_known, coil, clock, &mut files, permit, stop, tell).await)
        }
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// The same for the part where the numbers of a card and its name are typed.
pub async fn type_in(work: &Work, ports: Ports<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let Ports { mut files, clock, permit, .. } = ports;
    permit_for(work, permit)?;
    let files = &mut files;
    let done = match work {
        Work::Keep { path, card } => finish(stop.race(|| files_group::keep(path.as_str(), card, files)).await).await,
        Work::Names { wanted } => stop.race(|| files_group::names(wanted, files, clock, tell)).await,
        Work::Save { name, card, password, by } => {
            let save = stop.race(|| files_group::save(name.as_str(), card, *password, *by, files, tell)).await;
            let done = saved(save, tell).await;
            if let Ok(Ok(true)) = done {
                draft::is_saved(card, files).await;
            }
            done.map(|done| done.map(drop))
        }
        Work::Edit { path, revision, number, as_typed } => {
            stop.race(|| files_group::edit(path.as_str(), *revision, number, *as_typed, files, tell)).await
        }
        Work::Waits => stop.race(|| draft::look(files, tell)).await,
        Work::Draft { draft } => finish(stop.race(|| draft::keep(*draft, files)).await).await,
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// The same for the part with the recordings.
pub async fn record(work: &Work, ports: Ports<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let Ports { mut files, coil, clock, permit, .. } = ports;
    let permit = permit_for(work, permit)?;
    let files = &mut files;
    let done = match work {
        Work::Open { path } => stop.race(|| files_group::open_recording(path.as_str(), files, tell)).await,
        Work::Recordings { first } => stop.race(|| files_group::recordings(*first, files, tell)).await,
        Work::Record { stem, seconds, ways } => {
            Ok(hearing::record(stem, *seconds, *ways, coil, clock, files, stop, tell).await)
        }
        Work::Analyze { recording } => stop.race(|| hearing::analyze(recording, files, tell)).await,
        Work::Send { path, seconds } => {
            Ok(sending::send(path.as_str(), *seconds, coil, clock, files, permit, stop, tell).await)
        }
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// The same for what the command of a terminal asks for that reads a tag. It has no screen.
pub async fn work_commands(
    work: &Work,
    ports: Ports<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Ports { mut files, coil, clock, .. } = ports;
    let files = &mut files;
    let done = match work {
        Work::Country { code } => stop.race(|| files_group::country(*code, files, tell)).await,
        Work::Listen { way } => stop.race(|| hearing::listen(*way, coil, clock, tell)).await,
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// For the one that acts as a tag.
pub async fn work_act_commands(
    work: &Work,
    ports: Ports<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Ports { mut files, coil, clock, permit, .. } = ports;
    let permit = permit_for(work, permit)?;
    let files = &mut files;
    let done = match work {
        Work::Use { what, seconds } => {
            stop.race(|| sending::use_card(what, *seconds, coil, clock, files, permit, tell)).await
        }
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// For the one that writes one.
pub async fn work_write_commands(
    work: &Work,
    ports: Ports<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Ports { mut files, coil, clock, permit, .. } = ports;
    let permit = permit_for(work, permit)?;
    let files = &mut files;
    let done = match work {
        Work::Copy { card, there, old, new, path, from } => {
            let from = from.as_ref();
            Ok(blank::copy(card, *there, *old, *new, path.as_ref(), from, coil, clock, files, permit, stop, tell).await)
        }
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// And for those that are about the pulses of a tag, in files.
pub async fn work_raw_commands(
    work: &Work,
    ports: Ports<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Ports { mut files, coil, clock, permit, .. } = ports;
    let permit = permit_for(work, permit)?;
    let files = &mut files;
    let done = match work {
        Work::Country { code } => stop.race(|| files_group::country(*code, files, tell)).await,
        Work::Send { path, seconds } => {
            Ok(sending::send(path.as_str(), *seconds, coil, clock, files, permit, stop, tell).await)
        }
        Work::Follow { way, path } => Ok(hearing::follow(*way, path.as_str(), coil, clock, files, stop, tell).await),
        Work::Waves { path } => stop.race(|| hearing::waves(path.as_str(), files, tell)).await,
        _ => return Err(ProblemCode::Unsupported),
    };
    ended(done, tell).await
}

/// The permit when it is for this work, or the refusal of a work that needs one.
fn permit_for<'p>(work: &Work, permit: Option<&'p Permit>) -> Result<Option<&'p Permit>, ProblemCode> {
    let permit = permit.filter(|permit| permit.effect() == work.effect());
    if work.effect() > Effect::Listens && permit.is_none() {
        return Err(ProblemCode::Refused);
    }
    Ok(permit)
}

async fn ended(done: Result<Result<(), Trouble>, Stopped>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    match done {
        Ok(Err(trouble)) => Err(trouble.tell(tell).await),
        // Stopped, or done.
        _ => Ok(()),
    }
}

/// A work that is over once its file is, and does nothing when it is stopped before that. `None` is a work that had
/// nothing to save, such as a card whose numbers did not change.
async fn finish(ready: Result<Result<Option<Saving<'_>>, Trouble>, Stopped>) -> Result<Result<(), Trouble>, Stopped> {
    Ok(match ready? {
        Ok(Some(saving)) => saving.finish().await.map_err(Trouble::Card),
        Ok(None) => Ok(()),
        Err(trouble) => Err(trouble),
    })
}

/// A save that says where the new file is only once it is whole: a stop before that leaves the card as it was and tells
/// nothing. `None` is a name that was taken, which already told the number that frees it. Whether it was saved is what
/// it gives.
async fn saved(
    ready: Result<Result<Option<(Saving<'_>, Line)>, Trouble>, Stopped>,
    tell: &Tell<'_, Found>,
) -> Result<Result<bool, Trouble>, Stopped> {
    Ok(match ready? {
        Ok(Some((saving, path))) => match saving.finish().await {
            Ok(()) => {
                tell.fact(Found::Saved(path)).await;
                Ok(true)
            }
            Err(error) => Err(Trouble::Card(error)),
        },
        Ok(None) => Ok(false),
        Err(trouble) => Err(trouble),
    })
}

/// Why a work could not be done.
#[derive(Debug)]
pub(crate) enum Trouble {
    Card(Error),
    File(files::Error),
    /// Nobody who may write asked for it.
    Unasked,
    /// The file is not what a program read before it asked to change it.
    Stale,
    /// What a program gave is not a card that its kind can have.
    Bad,
    /// A recording that ends too soon or makes no sense.
    Damaged,
    /// The card was slower than the field.
    Late,
    /// The SD card could not keep up with a recording.
    Slow,
    /// Nobody has a random number to give yet.
    NoNumber,
}

impl From<NoneLeft> for Trouble {
    fn from(NoneLeft: NoneLeft) -> Self {
        Self::NoNumber
    }
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        Self::Card(error)
    }
}

impl From<files::Error> for Trouble {
    fn from(error: files::Error) -> Self {
        Self::File(error)
    }
}

impl Trouble {
    async fn tell(self, tell: &Tell<'_, Found>) -> ProblemCode {
        match self {
            Self::Card(error) => card_code(error),
            Self::File(error) => {
                // The screen shows where the file is wrong, and then that it did not open.
                let wrong = Wrong::from(error);
                tell.fact(Found::Broken(wrong.clone())).await;
                Broken::Inside(wrong).code()
            }
            Self::Unasked => ProblemCode::Refused,
            Self::NoNumber => ProblemCode::Busy,
            Self::Stale => ProblemCode::Changed,
            Self::Bad => ProblemCode::Invalid,
            Self::Damaged => ProblemCode::Damaged,
            Self::Late => ProblemCode::Failed,
            Self::Slow => ProblemCode::TooLong,
        }
    }
}

/// Where cards and recordings are kept, here and in Momentum.
pub(crate) const CARDS: Folder = Folder::new("lfrfid");
/// The list of countries lives here.
pub(crate) const ASSETS: Folder = Folder::new("lfrfid/assets");

/// A path as the screens have it, in the innermost of our folders, so that it is made when it is missing.
pub(crate) fn place(path: &str) -> Result<Path<'_>, Error> {
    let rest = path.strip_prefix("/ext/").ok_or(Error::BadName)?;
    for (folder, start) in [(ASSETS, "lfrfid/assets/"), (CARDS, "lfrfid/")] {
        if let Some(rest) = rest.strip_prefix(start) {
            return folder.path(rest);
        }
    }
    Folder::CARD.path(rest)
}

/// Another number for whatever a saved card says: its kind and its bytes. Never 0, which is any of them. A program reads
/// it with the card and gives it back to change the card only while nothing else has.
pub(crate) fn revision(card: &Card) -> u32 {
    let all = card.protocol().name().bytes().chain(card.data().iter().copied());
    all.fold(0x811C_9DC5u32, |sum, byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193)).max(1)
}

/// Eight hex digits, or none.
pub(crate) fn password_of(text: &str) -> Password {
    (text.len() == 8).then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

/// The field our files keep a password in, which Momentum passes over.
pub(crate) const PASSWORD_FIELD: &str = "Oxiflipper password";

/// Reads the card of a `.rfid` file, and the password that our files keep beside it.
pub(crate) async fn read_card(files: &mut Files<'_>, path: Path<'_>) -> Result<(Card, Password), Trouble> {
    let mut file = files.open(path).await?;
    let mut header = Header::new(KINDS);
    let mut reader = CardReader::new();
    let mut card = None;
    let mut password = None;
    let mut wrong = None;
    let flow = files.read_text(&mut file, Place::START, |part| {
        if let Err(error) = header.read(&part) {
            wrong = Some(error);
            return ControlFlow::Break(());
        }
        match reader.read(&part) {
            Ok(found) => card = card.or(found),
            Err(error) => {
                wrong = Some(error);
                return ControlFlow::Break(());
            }
        }
        if let Some(Field { key: PASSWORD_FIELD, value }) = part.field
            && let Ok(text) = value.text()
        {
            password = password.or(password_of(text));
        }
        ControlFlow::Continue(())
    });
    let _: ControlFlow<()> = flow.await?;
    if let Some(error) = wrong {
        return Err(error.into());
    }
    if let Some(fault) = header.missing() {
        return Err(files::Error { line: 0, fault }.into());
    }
    let card =
        card.ok_or_else(|| reader.finish().unwrap_or(files::Error { line: 0, fault: Fault::Missing("Data") }))?;
    Ok((card, password))
}
