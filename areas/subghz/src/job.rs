// SPDX-License-Identifier: GPL-3.0-only

//! Does the [`Work`] of the area over the ports of the device.
//!
//! - `air` is what uses the radio, and the look into a recording, which is the same with a file for an ear. What sends is
//!   in a crate of its own, because a script does that too.
//! - `commands` is what a command of a terminal asks for, and `follow` gives it what comes, and keeps nothing.
//! - `teach` is what a new remote needs from the old one.
//! - `find` looks for a frequency, `repeat` sends again what it hears, and `sky` listens to the GPS.
//! - `report` is what is only about weather sensors, tires and pages.
//! - `settle` is what the card has to do with what was heard.
//! - `parts` is which of them each part of the area does.
//! - `card` is what only uses files, `secrets` is the keys of the makers, and `log` is the file of what was heard.

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_files as files;
use oxiflipper_ports::codes::{Cipher, Code, Codes, Needs, Radio as Tuned, Refused, Secret};
use oxiflipper_ports::{Barred, Clock, Files, Gps, NoneLeft, Permit, Radio, Random, Stop, Stopped, Untuned, apart};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_transmit::{
    ASSETS, AUTOSAVE, KEYS, SIGNALS, maker, owner, place, read, read_secrets, secret, table, update,
};
use oxiflipper_ui::{CardTrouble, NewNames, Words, card_code};

use crate::{
    Brand, Changes, Fault, Finding, Found, Given, Held, Learning, ListEdit, Listening, Model, Numbers, Recipe,
    Recording, Remembers, Repeating, Sending, Watching, What, Work, Wrong,
};

mod air;
mod card;
mod commands;
mod find;
mod follow;
mod log;
mod parts;
mod repeat;
mod report;
mod secrets;
mod settle;
mod sky;
mod teach;

pub use commands::*;
pub use parts::*;
use settle::{Hears, Settles, Settling};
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
    pub ears: &'t mut dyn Remembers,
    /// For the numbers of a new remote, which no other one should have.
    pub random: &'t dyn Random,
    /// None for a work that sends nothing.
    pub permit: Option<&'t P>,
    /// How the person wants what is new to be called.
    pub names: NewNames,
    /// What the screen made of the work since this was asked the last time, if it is another value now.
    pub change: &'t dyn Fn() -> Option<Work>,
}

/// What every work needs, whatever it does: the card, what makes sense of a signal, and who hears of what it finds. It goes
/// by one address, because whatever waits has room for all that it was given.
struct Bench<'b> {
    files: Files<'b>,
    clock: &'b dyn Clock,
    cipher: &'b mut dyn Cipher,
    codes: &'b mut dyn Codes,
    tell: &'b Tell<'b, Found>,
}

/// A work that goes on, with all that it was lent.
struct Doing<'w, P> {
    bench: Bench<'w>,
    radio: &'w mut dyn Radio,
    gps: &'w mut dyn Gps,
    ears: &'w mut dyn Remembers,
    random: &'w dyn Random,
    permit: Option<&'w P>,
    names: NewNames,
    change: &'w dyn Fn() -> Option<Work>,
    held: &'w mut Held,
    stop: &'w Stop,
}

type Done = Result<Result<(), Trouble>, Stopped>;

impl<'w, P: Permit> Doing<'w, P> {
    fn new<'t: 'w>(tools: Tools<'t, P>, held: &'w mut Held, stop: &'w Stop, tell: &'w Tell<'w, Found>) -> Self {
        let Tools { files, clock, radio, gps, cipher, codes, ears, random, permit, names, change } = tools;
        let bench = Bench { files, clock, cipher, codes, tell };
        Self { bench, radio, gps, ears, random, permit, names, change, held, stop }
    }

    async fn listen(&mut self, how: &Listening, settling: impl Settling) -> Done {
        let heard = self.stop.race(|| air::listen(how, settling, self)).await;
        heard.map(|heard| heard.map(|_| ()))
    }

    /// Until one comes, which it opens.
    async fn catch(&mut self, how: &Listening) -> Done {
        let stop = self.stop;
        let caught = async || {
            // `catch_to` does it like this too, so the part has it once.
            match apart(|| air::listen(how, Hears, self)).await? {
                Some(at) => card::open_heard(at, &mut self.bench, self.ears.again(), self.held).await,
                None => Ok(()),
            }
        };
        stop.race(caught).await
    }

    async fn catch_to(&mut self, path: &str, how: &Listening) -> Done {
        let caught = self.stop.race(|| air::catch_to(path, how, self)).await;
        card::finish(caught).await
    }

    async fn keep_from(&mut self, to: &str, from: &str, which: u8) -> Done {
        let kept = self.stop.race(|| air::keep_from(to, from, which, self)).await;
        card::finish(kept).await
    }

    async fn settle(&mut self, saves_all: bool) -> Done {
        let Self { bench, names, ears, held, stop, .. } = self;
        stop.race(|| settle::settle(saves_all.then_some(*names), bench, ears.again(), held)).await
    }

    async fn recall(&mut self) -> Done {
        let Self { bench, ears, held, stop, .. } = self;
        stop.race(async || {
            // It is known before anybody listens. A file that does not open says nothing of it, and stops nothing.
            if let Ok(Some(first)) = card::first(&mut bench.files).await {
                bench.tell.fact(Found::First(first)).await;
            }
            log::recall(bench, ears.again(), held).await
        })
        .await
    }

    async fn start_over(&mut self) -> Done {
        let Self { bench, held, stop, .. } = self;
        stop.race(|| log::start_over(&mut bench.files, held)).await
    }

    async fn remove(&mut self, at: u8) -> Done {
        let Self { bench, held, stop, .. } = self;
        stop.race(|| settle::remove(at, bench, held)).await.map(Ok)
    }

    async fn look_back(&mut self) -> Done {
        let Self { bench, stop, .. } = self;
        stop.race(|| log::look_back(bench)).await
    }

    async fn find(&mut self, how: &Finding) -> Done {
        let Self { bench, radio, stop, .. } = self;
        stop.race(|| find::find(how, bench, *radio)).await
    }

    async fn repeat(&mut self, how: &Repeating) -> Done {
        Ok(repeat::repeat(how, self).await)
    }

    async fn watch(&mut self, how: &Watching) -> Done {
        self.stop.race(|| sky::watch(how, self)).await
    }

    /// The same for a program, which also hears what else the radio needs.
    async fn say_all(&mut self, how: &Watching) -> Done {
        let Self { bench, radio, stop, .. } = self;
        let first = async || {
            bench.tell.fact(Found::Region(radio.region())).await;
            let tables = secrets::tables(bench).await;
            bench.tell.fact(Found::Tables(tables)).await;
        };
        stop.race(first).await?;
        self.watch(how).await
    }

    async fn record(&mut self, how: &Recording, path: &str, seconds: Option<u32>) -> Done {
        Ok(air::record(how, path, seconds, self).await)
    }

    async fn decode(&mut self, what: &What) -> Done {
        let found = self.stop.race(|| air::decode(what, None, self)).await;
        found.map(|found| found.map(|_| ()))
    }

    async fn decode_and_open(&mut self, what: &What, which: Option<u8>) -> Done {
        let found = self.stop.race(|| air::decode_and_open(what, which, self)).await;
        found.map(|found| found.map(|_| ()))
    }

    async fn send_heard(&mut self, how: &Sending, at: u8) -> Done {
        Ok(air::send_heard(how, at, self).await)
    }

    async fn send_file(&mut self, how: &Sending) -> Done {
        let Self { bench, radio, permit, change, stop, .. } = self;
        Ok(air::send_file(how, *change, bench, *radio, *permit, stop).await)
    }

    async fn learn(&mut self, how: &Learning) -> Done {
        let Self { bench, radio, held, stop, .. } = self;
        stop.race(|| teach::learn(how, bench, *radio, held)).await
    }

    async fn look_for_others(&mut self, maker: &str, path: &str) -> Done {
        let Self { bench, stop, .. } = self;
        stop.race(|| teach::others(maker, path, bench)).await
    }

    async fn open_heard(&mut self, at: u8) -> Done {
        let Self { bench, ears, held, stop, .. } = self;
        stop.race(|| card::open_heard(at, bench, ears.again(), held)).await
    }

    async fn open_file(&mut self, what: &What) -> Done {
        let Self { bench, stop, .. } = self;
        stop.race(|| card::open_file(path_of(what).unwrap_or_default(), bench)).await
    }

    /// The same where it may also be the file of a sensor or of a page.
    async fn open_any(&mut self, what: &What) -> Done {
        let Self { bench, stop, .. } = self;
        stop.race(|| card::open_any(path_of(what).unwrap_or_default(), bench)).await
    }

    async fn roll(&mut self, model: Model, typed: Option<Numbers>) -> Done {
        let Self { bench, random, stop, .. } = self;
        stop.race(|| card::roll(model, typed, bench, *random)).await
    }

    async fn look_for_names(&mut self, word: &Words, when: Option<Stamp>) -> Done {
        let Self { bench, names, stop, .. } = self;
        stop.race(|| card::look_for_names(word, when, *names, bench)).await
    }

    async fn check_name(&mut self, name: &str) -> Done {
        let Self { bench, stop, .. } = self;
        stop.race(|| card::check_name(name, bench)).await
    }

    async fn save_heard(&mut self, at: u8, name: &str) -> Done {
        if let Err(trouble) = self.check_name(name).await? {
            return Ok(Err(trouble));
        }
        let Self { bench: Bench { files, .. }, ears, held, stop, .. } = self;
        let done = card::finish(stop.race(|| card::save_heard(at, name, files, ears.again(), held)).await).await;
        if let Ok(Ok(())) = done {
            held.saved(at);
            // It is saved in any case, and at worst the list offers it once more.
            let _ = log::keep_name(files, held, at, name).await;
        }
        done
    }

    /// The draft has all of it already, so it only gets its name.
    async fn name_draft(&mut self, name: &str) -> Done {
        if let Err(trouble) = self.check_name(name).await? {
            return Ok(Err(trouble));
        }
        Ok(card::name_draft(name, &mut self.bench.files).await)
    }

    async fn save_new(&mut self, model: Model, numbers: &Numbers, name: &str) -> Done {
        if let Err(trouble) = self.check_name(name).await? {
            return Ok(Err(trouble));
        }
        let Self { bench, stop, .. } = self;
        card::finish(stop.race(|| card::save_new(model, numbers, name, bench)).await).await
    }

    async fn make(&mut self, path: &str, radio: &Tuned, code: &Code) -> Done {
        let Self { bench, stop, .. } = self;
        card::finish(stop.race(|| card::make(path, radio, code, bench)).await).await
    }

    async fn create(&mut self, path: &Line, model: Model, given: &Given, is_numbered: bool) -> Done {
        let mut to = path.clone();
        let Self { bench, random, stop, .. } = self;
        let made = stop.race(|| card::create(&mut to, model, given, is_numbered, bench, *random)).await;
        let done = card::finish(made).await;
        self.look(done, to).await
    }

    async fn change(&mut self, path: &Line, to: &Changes) -> Done {
        let Self { bench, stop, .. } = self;
        let done = card::finish(stop.race(|| card::change(path.as_str(), to, bench)).await).await;
        self.look(done, path.clone()).await
    }

    /// Says how a file is that was just written. It is there in any case, and at worst somebody has to read it again.
    async fn look(&mut self, done: Done, path: Line) -> Done {
        if let Ok(Ok(())) = done {
            let _ = self.open_file(&What::File(path)).await;
        }
        done
    }

    async fn look_for_keys(&mut self, brand: Option<Brand>) -> Done {
        let Self { bench, stop, .. } = self;
        stop.race(|| secrets::known(brand, bench)).await
    }

    async fn encrypt(&mut self, path: &Line, from: &str, start: Option<[u8; 16]>, is_numbered: bool) -> Done {
        let mut to = path.clone();
        let Self { bench, random, stop, .. } = self;
        let made = stop.race(|| secrets::encrypt(from, &mut to, start, is_numbered, bench, *random)).await;
        card::finish(made).await
    }

    async fn list(&mut self, folder: &str) -> Done {
        let Self { bench, stop, .. } = self;
        stop.race(|| card::list(folder, bench)).await
    }

    async fn read_region(&mut self) -> Done {
        let Self { bench, radio, .. } = self;
        let region = radio.region();
        bench.tell.fact(Found::Region(region)).await;
        if let Some(region) = region {
            bench.tell.fact(Found::Waits(sky::waits(&region, *radio))).await;
        }
        Ok(Ok(()))
    }

    async fn read_own(&mut self) -> Done {
        let Self { bench, stop, .. } = self;
        stop.race(|| card::read_own(bench)).await
    }

    async fn read_lists(&mut self) -> Done {
        let Self { bench, stop, .. } = self;
        stop.race(|| card::read_lists(bench)).await
    }

    async fn change_lists(&mut self, edit: ListEdit) -> Done {
        let Self { bench, stop, .. } = self;
        match card::finish(stop.race(|| card::change_lists(edit, &mut bench.files)).await).await {
            Ok(Ok(())) => self.read_lists().await,
            other => other,
        }
    }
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

impl From<oxiflipper_transmit::Trouble> for Trouble {
    fn from(trouble: oxiflipper_transmit::Trouble) -> Self {
        use oxiflipper_transmit::Trouble as Its;
        match trouble {
            Its::Card(error) => Self::Card(error),
            Its::File { error, key } => Self::File(fault(error, key.as_str())),
            Its::Radio(untuned) => Self::Radio(untuned),
            Its::Barred(barred) => Self::Barred(barred),
            Its::Refused(refused) => Self::Refused(refused),
            Its::Unasked => Self::Unasked,
            Its::Late => Self::Late,
            Its::Invalid => Self::Invalid,
        }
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
            Self::Radio(Untuned::BadRegisters) => (Some(Found::BadModulation), ProblemCode::Damaged),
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

/// What a remote of this kind needs, before there is one.
async fn secret_of_new(bench: &mut Bench<'_>, recipe: &Recipe) -> Result<Secret, Trouble> {
    let Bench { files, cipher, codes, .. } = bench;
    let Some(name) = recipe.key else {
        let needs = recipe.protocol.needs();
        return match table(files, *cipher, *codes, needs).await {
            Secret::None if needs != Needs::Nothing => Err(without(files, Refused::NoTable).await),
            secret => Ok(secret),
        };
    };
    match owner(files, *cipher, *codes, name).await {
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

/// The file of something that is not only in memory.
fn path_of(what: &What) -> Option<&str> {
    match what {
        What::Heard(_) | What::New { .. } | What::Told { .. } | What::Wave(_) => None,
        What::File(path) => Some(path.as_str()),
        What::Draft => Some(crate::DRAFT),
    }
}
