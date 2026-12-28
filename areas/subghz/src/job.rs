// SPDX-License-Identifier: GPL-3.0-only

//! Does the [`Work`] of the area over the ports of the device.
//!
//! - `air` is what uses the radio, and the look into a recording, which is the same with a file for an ear.
//! - `follow` gives what comes to a command, and keeps nothing.
//! - `teach` is what a new remote needs from the old one.
//! - `find` looks for a frequency, `repeat` sends again what it hears, and `sky` listens to the GPS.
//! - `report` is what is only about weather sensors, tires and pages.
//! - `card` is what only uses files, `secrets` is the keys of the makers, and `log` is the file of what was heard.

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_files::{self as files, Place, Update};
use oxiflipper_ports::codes::{
    BinRaw, Cipher, Code, Codes, Needs, Owner, Refused, Saved, Search, Secret, SecretReader, Secrets, SubReader,
};
use oxiflipper_ports::ears::Ears;
use oxiflipper_ports::{
    Barred, Clock, Files, Folder, Gps, NoneLeft, Path, Permit, Radio, Random, Saving, Stop, Untuned,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{CardTrouble, NewNames, card_code};

use crate::{Fault, Found, Held, Recipe, What, Work, Wrong};

mod air;
mod card;
mod find;
mod follow;
mod log;
mod repeat;
mod report;
mod secrets;
mod sky;
mod teach;

pub(crate) use teach::said_seed;

/// What the device lends to a work.
pub struct Tools<'t, P> {
    pub files: Files<'t>,
    pub clock: &'t dyn Clock,
    pub radio: &'t mut dyn Radio,
    pub gps: &'t mut dyn Gps,
    /// Reads the keys of the makers, which are on the card and only open with a key of the chip.
    pub cipher: &'t mut dyn Cipher,
    /// How each protocol does it. It hears and says for one work at a time.
    pub codes: &'t mut dyn Codes,
    /// Hears what is no remote, also for one work at a time.
    pub ears: &'t mut dyn Ears,
    /// For the numbers of a new remote, which no other one should have.
    pub random: &'t dyn Random,
    /// None for a work that sends nothing.
    pub permit: Option<&'t P>,
    /// How the person wants what is new to be called.
    pub names: NewNames,
    /// What the screen made of the work since this was asked the last time, if it is another value now.
    pub change: &'t dyn Fn() -> Option<Work>,
}

/// Does it to its end, or until it is told to stop. What there is to say about a failure was told before this gives its
/// code.
pub async fn work<P: Permit>(
    work: &Work,
    tools: Tools<'_, P>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Tools { mut files, clock, radio, gps, cipher, codes, ears, random, permit, names, change } = tools;
    let files = &mut files;
    let done = match work {
        Work::Listen(how) => {
            let heard =
                stop.race(|| air::listen(how, names, files, clock, radio, gps, cipher, codes, ears, held, tell)).await;
            heard.map(|heard| heard.map(|_| ()))
        }
        Work::Recall => stop.race(|| log::recall(files, codes, held, tell)).await,
        Work::LookBack => stop.race(|| log::look_back(files, tell)).await,
        Work::Find(how) => stop.race(|| find::find(how, files, clock, radio, tell)).await,
        Work::Repeat(how) => {
            Ok(repeat::repeat(how, files, clock, radio, cipher, codes, permit, held, stop, tell).await)
        }
        Work::Watch(how) => stop.race(|| sky::watch(how, files, clock, radio, gps, cipher, held, tell)).await,
        Work::Record(how) => {
            Ok(air::record(how, crate::DRAFT, None, names, files, clock, radio, codes, held, stop, tell).await)
        }
        Work::RecordTo { how, path, seconds } => {
            Ok(air::record(how, path.as_str(), Some(*seconds), names, files, clock, radio, codes, held, stop, tell)
                .await)
        }
        Work::Decode { what, opens } => {
            let found = stop.race(|| air::decode(what, *opens, files, cipher, codes, ears, held, tell)).await;
            found.map(|found| found.map(|_| ()))
        }
        Work::Keep { path, from } => {
            let to = path.as_str();
            card::finish(
                stop.race(|| air::keep_to(to, from, names, files, clock, radio, gps, cipher, codes, ears, held, tell))
                    .await,
            )
            .await
        }
        Work::Send(how) => Ok(air::send(how, change, files, radio, cipher, codes, permit, held, stop, tell).await),
        Work::Learn(how) => stop.race(|| teach::learn(how, files, clock, radio, cipher, codes, held, tell)).await,
        Work::Others { maker, path } => {
            stop.race(|| teach::others(maker.key(), path.as_str(), files, cipher, codes, tell)).await
        }
        Work::Open { what } => stop.race(|| card::open(what, files, cipher, codes, held, tell)).await,
        Work::Roll { model, typed } => {
            stop.race(|| card::roll(*model, *typed, files, cipher, codes, random, tell)).await
        }
        Work::LookForNames { word, when } => {
            stop.race(|| card::look_for_names(*word, *when, names, files, clock, tell)).await
        }
        Work::Save { what, name } => match stop.race(|| card::check_name(name.as_str(), files, tell)).await {
            Ok(Ok(())) if *what == What::Draft => Ok(card::name_draft(name.as_str(), files).await),
            Ok(Ok(())) => {
                let done =
                    card::finish(stop.race(|| card::save(what, name.as_str(), files, cipher, codes, held)).await).await;
                if let (What::Heard(at), Ok(Ok(()))) = (what, &done) {
                    held.saved(*at);
                    // It is saved in any case, and at worst the list offers it once more.
                    let _ = log::keep(files, held, *at, None, Some(name.as_str())).await;
                }
                done
            }
            other => other,
        },
        Work::Make { path, radio, code } => {
            card::finish(stop.race(|| card::make(path.as_str(), radio, code, files)).await).await
        }
        Work::Create { path, model, given, is_numbered } => {
            let mut to = path.clone();
            let making =
                stop.race(|| card::create(&mut to, *model, given, *is_numbered, files, cipher, codes, random, tell));
            match card::finish(making.await).await {
                Ok(Ok(())) => {
                    look(to, files, cipher, codes, held, stop, tell).await;
                    Ok(Ok(()))
                }
                other => other,
            }
        }
        Work::Follow { from, gives } => {
            stop.race(|| follow::follow(from, *gives, files, clock, radio, cipher, codes, tell)).await
        }
        Work::LookForMakers => {
            stop.race(async || {
                tell.fact(Found::Makers(secrets::makers(files, cipher).await)).await;
                Ok(())
            })
            .await
        }
        Work::LookForKeys(brand) => stop.race(|| secrets::known(*brand, files, cipher, tell)).await,
        Work::Encrypt { path, from, start, is_numbered } => {
            let mut to = path.clone();
            let (from, start, is_numbered) = (from.as_str(), *start, *is_numbered);
            card::finish(
                stop.race(|| secrets::encrypt(from, &mut to, start, is_numbered, files, cipher, random, tell)).await,
            )
            .await
        }
        Work::Change { path, to } => {
            match card::finish(stop.race(|| card::change(path.as_str(), to, files, cipher, codes)).await).await {
                Ok(Ok(())) => {
                    look(path.clone(), files, cipher, codes, held, stop, tell).await;
                    Ok(Ok(()))
                }
                other => other,
            }
        }
        Work::List { folder } => stop.race(|| card::list(folder.as_str(), files, tell)).await,
        Work::ReadRegion => {
            let region = radio.region();
            tell.fact(Found::Region(region)).await;
            if let Some(region) = region {
                tell.fact(Found::Waits(sky::waits(&region, radio))).await;
            }
            Ok(Ok(()))
        }
        Work::ReadOwn => stop.race(|| card::read_own(files, tell)).await,
        Work::ReadLists => stop.race(|| card::read_lists(files, tell)).await,
        Work::ChangeLists(edit) => match card::finish(stop.race(|| card::change_lists(*edit, files)).await).await {
            Ok(Ok(())) => stop.race(|| card::read_lists(files, tell)).await,
            other => other,
        },
    };
    match done {
        Ok(Err(trouble)) => Err(trouble.tell(tell).await),
        // Stopped, or done.
        _ => Ok(()),
    }
}

/// Says how a file is that was just written. It is there in any case, and at worst somebody has to read it again.
async fn look(
    path: Line,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) {
    let what = What::File(path);
    let _ = stop.race(|| card::open(&what, files, cipher, codes, held, tell)).await;
}

/// Why a work could not be done.
#[derive(Debug)]
enum Trouble {
    Card(Error),
    File(Fault),
    Radio(Untuned),
    Barred(Barred),
    Refused(Refused),
    /// There is no such signal any more, or none that this can be done with.
    Gone,
    /// The person does not have a modulation of this name.
    NoModulation,
    /// Nobody who may send asked for it.
    Unasked,
    /// The card was slower than the signal.
    Late,
    /// No remote of its kind can be so.
    Invalid,
    /// There are no numbers by chance now. More come by themselves.
    NoChance,
}

impl From<NoneLeft> for Trouble {
    fn from(NoneLeft: NoneLeft) -> Self {
        Self::NoChance
    }
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        Self::Card(error)
    }
}

impl From<files::Error> for Trouble {
    fn from(error: files::Error) -> Self {
        Self::File(fault(error, ""))
    }
}

impl From<Untuned> for Trouble {
    fn from(untuned: Untuned) -> Self {
        Self::Radio(untuned)
    }
}

impl From<Barred> for Trouble {
    fn from(barred: Barred) -> Self {
        Self::Barred(barred)
    }
}

impl From<Refused> for Trouble {
    fn from(refused: Refused) -> Self {
        Self::Refused(refused)
    }
}

impl Trouble {
    async fn tell(self, tell: &Tell<'_, Found>) -> ProblemCode {
        let (found, code) = match self {
            Self::Card(error) => (None, card_code(error)),
            Self::File(fault) => {
                let code = match fault.wrong {
                    Wrong::OtherFile | Wrong::Newer | Wrong::Unknown => ProblemCode::Unsupported,
                    Wrong::Missing | Wrong::Count | Wrong::Value => ProblemCode::Damaged,
                };
                (Some(Found::Fault(fault)), code)
            }
            Self::Radio(Untuned::NoModule) => (Some(Found::NoModule), ProblemCode::Unsupported),
            Self::Radio(Untuned::NoRadio) => (Some(Found::NoRadio), ProblemCode::Failed),
            Self::Radio(Untuned::OutOfReach) => (Some(Found::Barred(Barred::OutOfReach)), ProblemCode::Region),
            Self::NoModulation => (Some(Found::NoModulation), ProblemCode::NotFound),
            Self::Barred(barred) => (Some(Found::Barred(barred)), ProblemCode::Region),
            Self::Refused(Refused::NoSuchButton) | Self::Gone => (None, ProblemCode::NotFound),
            Self::Refused(_) => (None, ProblemCode::Unsupported),
            Self::Unasked => (None, ProblemCode::Refused),
            Self::Late => (None, ProblemCode::Failed),
            Self::Invalid => (None, ProblemCode::Invalid),
            Self::NoChance => (None, ProblemCode::Busy),
        };
        if let Some(found) = found {
            tell.fact(found).await;
        }
        code
    }
}

/// `key` is that of the line, or empty.
fn fault(error: files::Error, key: &str) -> Fault {
    let (wrong, field) = match error.fault {
        files::Fault::OtherKind => (Wrong::OtherFile, ""),
        files::Fault::OtherVersion(_) => (Wrong::Newer, ""),
        files::Fault::Missing(field) => (Wrong::Missing, field),
        files::Fault::Unknown => (Wrong::Unknown, key),
        files::Fault::TooFew | files::Fault::TooMany => (Wrong::Count, key),
        _ => (Wrong::Value, key),
    };
    Fault { line: error.line, field: Text::of(field), wrong }
}

const SIGNALS: Folder = Folder::new("subghz");
/// What nobody gave a name.
const AUTOSAVE: Folder = Folder::new("subghz/Autosave");
/// The keys of the makers, those that come with the firmware and those of the person.
const KEYS: [&str; 2] = ["/ext/subghz/assets/keeloq_mfcodes", "/ext/subghz/assets/keeloq_mfcodes_user"];
const ASSETS: Folder = Folder::new("subghz/assets");

/// A path as the screens and programs have it, in the innermost of our folders, so that this one is made when it is
/// missing.
fn place(path: &str) -> Result<Path<'_>, Error> {
    let rest = path.strip_prefix("/ext/").ok_or(Error::BadName)?;
    for (folder, start) in [(AUTOSAVE, "subghz/Autosave/"), (ASSETS, "subghz/assets/"), (SIGNALS, "subghz/")] {
        if let Some(rest) = rest.strip_prefix(start) {
            return folder.path(rest);
        }
    }
    Folder::CARD.path(rest)
}

/// All that a file says, and the file to read a recording on from. `bits` gets those of an unknown signal.
async fn read(files: &mut Files<'_>, path: &str, bits: &mut BinRaw) -> Result<(Saved, File), Trouble> {
    let mut file = files.open(place(path)?).await?;
    let mut reader = SubReader::new(bits);
    let flow = files.read_text(&mut file, Place::START, |part| match reader.read(&part) {
        Ok(false) => ControlFlow::Continue(()),
        Ok(true) => ControlFlow::Break(Ok(())),
        Err(error) => ControlFlow::Break(Err(fault(error, part.field.map_or("", |field| field.key)))),
    });
    if let ControlFlow::Break(Err(fault)) = flow.await? {
        return Err(Trouble::File(fault));
    }
    Ok((reader.finish()?, file))
}

/// Puts what changed into a file. It is there once the answer is finished.
async fn update<'f, const COUNT: usize>(
    files: &'f mut Files<'_>,
    path: &str,
    mut update: Update<'_, COUNT>,
) -> Result<Saving<'f>, Trouble> {
    let path = place(path)?;
    let mut file = files.open(path).await?;
    let _: ControlFlow<()> = files
        .read_text(&mut file, Place::START, |part| {
            update.scan(&part);
            ControlFlow::Continue(())
        })
        .await?;
    let mut saving = files.save(path).await?;
    saving.write_pieces(&mut file, &mut update.pieces()).await?;
    Ok(saving)
}

/// What a protocol needs to read or make its codes, and the code with the name of who made the remote. Without the file
/// it is as if the card did not know that maker.
async fn secret(files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &dyn Codes, code: Code) -> (Code, Secret) {
    match code.protocol().needs() {
        Needs::Maker => {
            let mut search = Search::new(codes, &code);
            for path in KEYS {
                if search.is_over() {
                    break;
                }
                let offer = |secrets| matches!(secrets, Secrets::Key(key) if search.offer(codes, &key));
                read_secrets(files, cipher, path, offer).await;
            }
            search.finish(codes)
        }
        needs => (code, table(files, cipher, needs).await),
    }
}

/// What a remote of this kind needs, before there is one.
async fn secret_of_new(files: &mut Files<'_>, cipher: &mut dyn Cipher, recipe: &Recipe) -> Result<Secret, Trouble> {
    let Some(name) = recipe.key else {
        let needs = recipe.protocol.needs();
        return match table(files, cipher, needs).await {
            Secret::None if needs != Needs::Nothing => Err(without(files, Refused::NoTable).await),
            secret => Ok(secret),
        };
    };
    match owner(files, cipher, name).await {
        Some(owner) => Ok(Secret::Maker(owner)),
        None => Err(without(files, Refused::NoMaker).await),
    }
}

/// Why nobody found a key: the card does not have it, or there is no card.
async fn without(files: &mut Files<'_>, refused: Refused) -> Trouble {
    match files.stat(ASSETS.itself()).await {
        Err(error) if CardTrouble::of(card_code(error)).is_some() => error.into(),
        _ => refused.into(),
    }
}

/// A maker, by the name that its key has on the card.
async fn owner(files: &mut Files<'_>, cipher: &mut dyn Cipher, name: &str) -> Option<Owner> {
    // Two of them encrypt nothing, and need no key.
    let mut owner = [Owner::AN_MOTORS, Owner::HCS101].into_iter().find(|owner| owner.name().as_str() == name);
    for path in KEYS {
        if owner.is_some() {
            break;
        }
        let offer = |secrets| {
            if let Secrets::Key(key) = secrets
                && key.name.as_str() == name
            {
                owner = Owner::of(&key);
            }
            owner.is_some()
        };
        read_secrets(files, cipher, path, offer).await;
    }
    owner
}

/// The table that a protocol needs, if it needs one and the card has it.
async fn table(files: &mut Files<'_>, cipher: &mut dyn Cipher, needs: Needs) -> Secret {
    let table = match needs {
        Needs::Nothing | Needs::Maker => return Secret::None,
        Needs::NiceFlorSTable => "/ext/subghz/assets/nice_flor_s",
        Needs::AlutechAt4nTable => "/ext/subghz/assets/alutech_at_4n",
    };
    let mut secret = Secret::None;
    read_secrets(files, cipher, table, |secrets| {
        if let Secrets::Table(table) = secrets {
            secret = Secret::Table(table);
        }
        true
    })
    .await;
    secret
}

/// Gives each secret of a file, until one was the last that somebody needs.
async fn read_secrets(
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    path: &str,
    mut is_last: impl FnMut(Secrets) -> bool,
) {
    let Ok(path) = place(path) else { return };
    let Ok(mut file) = files.open(path).await else { return };
    let mut reader = SecretReader::default();
    let mut cipher = Chip(cipher);
    // A line that is wrong is only about its own key.
    let _ = files
        .read_text(&mut file, Place::START, |part| match reader.read(&part, &mut cipher) {
            Ok(Some(secrets)) if is_last(secrets) => ControlFlow::Break(()),
            _ => ControlFlow::Continue(()),
        })
        .await;
}

/// The chip, for whoever wants to know what it is.
struct Chip<'c>(&'c mut dyn Cipher);

impl Cipher for Chip<'_> {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        self.0.decrypt(block)
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        self.0.encrypt(block)
    }
}

/// The file of something that is not only in memory.
fn path_of(what: &What) -> Option<&str> {
    match what {
        What::Heard(_) | What::New { .. } | What::Told { .. } | What::Wave(_) => None,
        What::File(path) => Some(path.as_str()),
        What::Draft => Some(crate::DRAFT),
    }
}
