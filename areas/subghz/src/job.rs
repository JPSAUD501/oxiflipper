// SPDX-License-Identifier: GPL-3.0-only

//! Does the [`Work`] of the area over the ports of the device.
//!
//! - `air` is what uses the radio, and the look into a recording, which is the same with a file for an ear.
//! - `teach` is what a new remote needs from the old one.
//! - `find` looks for a frequency, `repeat` sends again what it hears, and `sky` listens to the GPS.
//! - `settle` is what the card has to do with what was heard.
//! - `card` is what only uses files, `secrets` is the keys of the makers, and `log` is the file of what was heard.

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_files::{self as files, Place, Update};
use oxiflipper_ports::codes::{
    BinRaw, Cipher, Code, Codes, Needs, Owner, Refused, Saved, Search, Secret, SecretReader, Secrets, SubReader,
};
use oxiflipper_ports::{
    Barred, Clock, Files, Folder, Gps, Path, Permit, Radio, Random, Saving, Stop, Stopped, Untuned,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{CardTrouble, Language, card_code};

use crate::{Fault, Found, Held, Model, Numbers, Recipe, What, Work, Wrong};

mod air;
mod card;
mod find;
mod log;
mod repeat;
mod secrets;
mod settle;
mod sky;
mod teach;

use settle::WithCard;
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
    /// For the numbers of a new remote, which no other one should have.
    pub random: &'t dyn Random,
    /// None for a work that sends nothing.
    pub permit: Option<&'t P>,
    /// In which the names that the device proposes are looked for.
    pub language: Language,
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
    let Tools { mut files, clock, radio, gps, cipher, codes, random, permit, language, change } = tools;
    let files = &mut files;
    let done = match work {
        Work::Listen(how) => {
            let heard =
                stop.race(|| air::listen::<WithCard>(how, files, clock, radio, gps, cipher, codes, held, tell)).await;
            heard.map(|heard| heard.map(|_| ()))
        }
        Work::Settle { saves_all } => stop.race(|| settle::settle(*saves_all, files, cipher, codes, held, tell)).await,
        Work::Recall => stop.race(|| log::recall(files, codes, held, tell)).await,
        Work::LookBack => stop.race(|| log::look_back(files, tell)).await,
        Work::Find(how) => stop.race(|| find::find(how, files, clock, radio, tell)).await,
        Work::Repeat(how) => {
            Ok(repeat::repeat(how, files, clock, radio, cipher, codes, permit, held, stop, tell).await)
        }
        Work::Watch(how) => stop.race(|| sky::watch(how, files, clock, radio, gps, cipher, held, tell)).await,
        Work::Record(how) => {
            Ok(air::record(how, crate::DRAFT, None, files, clock, radio, codes, held, stop, tell).await)
        }
        Work::RecordTo { how, path, seconds } => {
            Ok(air::record(how, path.as_str(), Some(*seconds), files, clock, radio, codes, held, stop, tell).await)
        }
        Work::Decode { what, opens } => {
            let found = stop.race(|| air::decode(what, *opens, files, cipher, codes, held, tell)).await;
            found.map(|found| found.map(|_| ()))
        }
        Work::Keep { path, from } => {
            let to = path.as_str();
            card::finish(
                stop.race(|| air::keep_to::<WithCard>(to, from, files, clock, radio, gps, cipher, codes, held, tell))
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
        Work::LookForNames => stop.race(|| card::look_for_names(files, language, tell)).await,
        Work::Save { what: What::New { model, numbers }, name } => {
            save_new(*model, numbers, name.as_str(), files, cipher, codes, stop, tell).await
        }
        Work::Save { what, name } => save(what, name.as_str(), files, held, stop, tell).await,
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

type Done = Result<Result<(), Trouble>, Stopped>;

/// Gives something that is there already a name.
async fn save(
    what: &What,
    name: &str,
    files: &mut Files<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Done {
    if let Err(trouble) = stop.race(|| card::check_name(name, files, tell)).await? {
        return Ok(Err(trouble));
    }
    if *what == What::Draft {
        return Ok(card::name_draft(name, files).await);
    }
    let done = card::finish(stop.race(|| card::save(what, name, files, held)).await).await;
    if let (What::Heard(at), Ok(Ok(()))) = (what, &done) {
        held.saved(*at);
        // It is saved in any case, and at worst the list offers it once more.
        let _ = log::keep(files, held, *at, Some(name)).await;
    }
    done
}

#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send`")]
async fn save_new(
    model: Model,
    numbers: &Numbers,
    name: &str,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Done {
    if let Err(trouble) = stop.race(|| card::check_name(name, files, tell)).await? {
        return Ok(Err(trouble));
    }
    card::finish(stop.race(|| card::save_new(model, numbers, name, files, cipher, codes)).await).await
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
    File(files::Error),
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
            Self::File(error) => {
                let fault = fault(error);
                let code = match fault.wrong {
                    Wrong::OtherFile | Wrong::Newer | Wrong::Unknown => ProblemCode::Unsupported,
                    Wrong::Missing | Wrong::Value => ProblemCode::Damaged,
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
        };
        if let Some(found) = found {
            tell.fact(found).await;
        }
        code
    }
}

fn fault(error: files::Error) -> Fault {
    let (wrong, field) = match error.fault {
        files::Fault::OtherKind => (Wrong::OtherFile, ""),
        files::Fault::OtherVersion(_) => (Wrong::Newer, ""),
        files::Fault::Missing(field) => (Wrong::Missing, field),
        files::Fault::Unknown => (Wrong::Unknown, ""),
        _ => (Wrong::Value, ""),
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
        Err(error) => ControlFlow::Break(Err(error)),
    });
    if let ControlFlow::Break(Err(error)) = flow.await? {
        return Err(error.into());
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
        Needs::Maker => maker(files, cipher, codes, code).await,
        needs => (code, table(files, cipher, needs).await),
    }
}

/// The same for a protocol whose makers each have a key.
async fn maker(files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &dyn Codes, code: Code) -> (Code, Secret) {
    let mut search = Search::new(codes, &code);
    for path in KEYS {
        if search.is_over() {
            break;
        }
        let mut offer = |secrets| matches!(secrets, Secrets::Key(key) if search.offer(codes, &key));
        read_secrets(files, cipher, path, &mut offer).await;
    }
    search.finish(codes)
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
        let mut offer = |secrets| {
            if let Secrets::Key(key) = secrets
                && key.name.as_str() == name
            {
                owner = Owner::of(&key);
            }
            owner.is_some()
        };
        read_secrets(files, cipher, path, &mut offer).await;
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
    read_secrets(files, cipher, table, &mut |secrets| {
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
    is_last: &mut dyn FnMut(Secrets) -> bool,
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
        What::Heard(_) | What::New { .. } | What::Told { .. } => None,
        What::File(path) => Some(path.as_str()),
        What::Draft => Some(crate::DRAFT),
    }
}
